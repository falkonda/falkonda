//! Lays measured curves over simulated ones. Nobody says when the instrument was started, which input was at which
//! net, or how the probe was set: all of that is found by how much the curves are alike.

use crate::curve::{Curve, Measured, Unit};
use rayon::prelude::*;
use std::f64::consts::TAU;

/// Pieces of time that the first look cuts a measurement into, and a simulation at most.
const PIECES: usize = 1 << 13;
const MOST: usize = 1 << 19;
/// What of the movement of a curve has to be left in those pieces.
const LEFT: f64 = 0.6;
/// The part of the shorter one that has to lie over the other.
const OVER: f64 = 0.4;
/// Two that are so much alike are taken for the same signal without being told, and with a name.
const ALIKE: f64 = 0.75;
const NAMED: f64 = 0.4;
/// Places that are as good as the best one, if a signal repeats.
const EQUAL: f64 = 0.002;
/// Those that are looked at closely: so near to the best one at the first look, and so many.
const CLOSE: f64 = 0.1;
const TRIED: usize = 24;
/// What it costs if a gain is off by a factor of 2.7 from what probes do.
const ODD: f64 = 0.05;
/// Points of each curve that the exact place is found with.
const POINTS: usize = 40_000;
/// A curve that moves less than this many volts, and this part of its height, stands still.
const STILL: f64 = 0.02;
/// Another pace is only told if it makes the rest that is left so much smaller.
const BETTER: f64 = 0.97;
/// How far the clock of a board may be off, and by how many pieces the ends may be apart when a pace is tried.
const OFF: f64 = 0.06;
const SLIP: f64 = 4.0;

/// A simulated signal.
#[derive(Clone, Debug)]
pub struct Simulated {
    pub name: String,
    pub curve: Curve,
}

/// A channel and the simulated signal under it: `measured = gain * simulated + offset`, and noise on top.
#[derive(Clone, PartialEq, Debug)]
pub struct Pair {
    pub channel: usize,
    pub signal: usize,
    pub gain: f64,
    pub offset: f64,
    /// What is left of the difference, as its effective value.
    pub noise: f64,
    /// From -1 to 1. `None` if nothing moves.
    pub alike: Option<f64>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Fit {
    /// The simulated time is `shift + pace * measured time`.
    pub shift: f64,
    /// More than 1 if the real one runs faster than the simulated one.
    pub pace: f64,
    pub pairs: Vec<Pair>,
    /// Channels for which nothing was found.
    pub left: Vec<usize>,
    /// The signal repeats, so that it could lie as well so many seconds beside.
    pub repeats: Option<f64>,
}

impl Fit {
    /// The part of simulated time over which both are known.
    pub fn along(&self, measured: &Measured, signals: &[Simulated]) -> (f64, f64) {
        let both = self.pairs.iter().map(|p| {
            let (a, b) = measured.channels[p.channel].curve.span();
            let (c, d) = signals[p.signal].curve.span();
            ((self.shift + self.pace * a).max(c), (self.shift + self.pace * b).min(d))
        });
        both.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or_default()
    }
}

/// Whether anything happens on a curve.
pub fn moves(curve: &Curve) -> bool {
    let (low, high) = curve.values.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(*v), r.1.max(*v)));
    let (low, high) = (f64::from(low), f64::from(high));
    high - low > STILL.max(STILL * high.abs().max(low.abs()))
}

/// Whether a channel is called like a net. `SCL`, `/bus/SCL` and `V(/bus/SCL)` are the same.
pub fn same_name(channel: &str, signal: &str) -> bool {
    let bare = |t: &str| {
        let t = t.trim().trim_start_matches("V(").trim_end_matches(')');
        t.rsplit('/').next().unwrap_or(t).to_lowercase()
    };
    bare(channel) == bare(signal) && !bare(channel).is_empty()
}

fn mean(all: &[f64]) -> f64 {
    all.iter().sum::<f64>() / all.len().max(1) as f64
}

fn spread(all: &[f64]) -> f64 {
    let m = mean(all);
    all.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / all.len().max(1) as f64
}

/// The transform of Fourier, for a power of two.
fn fourier(re: &mut [f64], im: &mut [f64], is_back: bool) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let sign = if is_back { 1.0 } else { -1.0 };
    let turns: Vec<(f64, f64)> = (0..n / 2).map(|k| (TAU * k as f64 / n as f64).sin_cos()).collect();
    let mut half = 1;
    while half < n {
        let jump = n / (2 * half);
        for begin in (0..n).step_by(2 * half) {
            for k in 0..half {
                let (s, c) = turns[k * jump];
                let s = s * sign;
                let (i, j) = (begin + k, begin + k + half);
                let (x, y) = (re[j] * c - im[j] * s, re[j] * s + im[j] * c);
                (re[j], im[j]) = (re[i] - x, im[i] - y);
                (re[i], im[i]) = (re[i] + x, im[i] + y);
            }
        }
        half *= 2;
    }
}

/// Sums of all before each place, plain and squared.
fn sums(all: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let run = |of: &dyn Fn(f64) -> f64| {
        let mut sum = 0.0;
        std::iter::once(0.0).chain(all.iter().map(|v| { sum += of(*v); sum })).collect()
    };
    (run(&|v| v), run(&|v| v * v))
}

/// How much `b` is like `a` for each place that it can lie at, from `1 - b.len()` on.
fn likeness(a: &[f64], bs: &[Vec<f64>]) -> Vec<Vec<f32>> {
    let zero = |all: &[f64]| { let m = mean(all); all.iter().map(|v| v - m).collect::<Vec<f64>>() };
    let a = zero(a);
    let longest = bs.iter().map(Vec::len).max().unwrap_or(1);
    let size = (a.len() + longest).next_power_of_two();
    let wide = |all: &[f64]| { let mut out = all.to_vec(); out.resize(size, 0.0); out };
    let (mut ar, mut ai) = (wide(&a), vec![0.0; size]);
    fourier(&mut ar, &mut ai, false);
    let (sa, qa) = sums(&a);
    let one = |b: &Vec<f64>| {
        let b = zero(b);
        let (sb, qb) = sums(&b);
        let (mut re, mut im) = (wide(&b), vec![0.0; size]);
        fourier(&mut re, &mut im, false);
        for k in 0..size {
            let (x, y) = (re[k], -im[k]);
            (re[k], im[k]) = (ar[k] * x - ai[k] * y, ar[k] * y + ai[k] * x);
        }
        fourier(&mut re, &mut im, true);
        let need = (OVER * a.len().min(b.len()) as f64).max(8.0) as usize;
        let (whole_a, whole_b) = (qa[a.len()] / a.len() as f64, qb[b.len()] / b.len() as f64);
        let at = |place: usize| {
            let lag = place as isize - (b.len() as isize - 1);
            let from = lag.max(0) as usize;
            let to = (lag + b.len() as isize).min(a.len() as isize) as usize;
            if to < from + need {
                return 0.0;
            }
            let n = (to - from) as f64;
            let (c, d) = ((from as isize - lag) as usize, (to as isize - lag) as usize);
            let (ma, mb) = (sa[to] - sa[from], sb[d] - sb[c]);
            let (va, vb) = (qa[to] - qa[from] - ma * ma / n, qb[d] - qb[c] - mb * mb / n);
            // Where one of them stands still, noise would be like anything.
            if va < 0.02 * whole_a * n || vb < 0.02 * whole_b * n {
                return 0.0;
            }
            let both = re[lag.rem_euclid(size as isize) as usize] / size as f64 - ma * mb / n;
            (both / (va * vb).sqrt()) as f32
        };
        (0..a.len() + b.len() - 1).map(at).collect()
    };
    bs.iter().map(one).collect()
}

/// The places that are better than all around them, the best first.
fn peaks(all: &[f32], count: usize) -> Vec<(f32, usize)> {
    let is_peak = |i: &usize| {
        let (v, near) = (all[*i], |k: usize| all.get(k).copied().unwrap_or(0.0));
        v > 0.1 && v >= near(i + 1) && v > near(i.wrapping_sub(1))
    };
    let mut own: Vec<(f32, usize)> = (0..all.len()).filter(is_peak).map(|i| (all[i], i)).collect();
    own.sort_by(|a, b| b.0.total_cmp(&a.0));
    own.truncate(count);
    own
}

/// How far a curve lies from a line through another one, for a shift and a pace.
struct Close<'a> {
    pairs: Vec<(Vec<(f64, f64)>, &'a Curve)>,
}

/// The sums that a straight line through points needs.
#[derive(Clone, Copy, Default)]
struct Line {
    n: f64,
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}

impl Line {
    fn add(&mut self, x: f64, y: f64) {
        self.n += 1.0;
        let (dx, dy) = (x - self.x, y - self.y);
        self.x += dx / self.n;
        self.y += dy / self.n;
        self.xx += dx * (x - self.x);
        self.yy += dy * (y - self.y);
        self.xy += dx * (y - self.y);
    }

    fn alike(&self) -> f64 {
        if self.xx <= 0.0 || self.yy <= 0.0 { 0.0 } else { self.xy / (self.xx * self.yy).sqrt() }
    }

    /// Gain, offset and what is left.
    fn solve(&self) -> (f64, f64, f64) {
        let gain = if self.xx > 0.0 { self.xy / self.xx } else { 1.0 };
        let left = (self.yy - gain * self.xy).max(0.0) / (self.n - 2.0).max(1.0);
        (gain, self.y - gain * self.x, left.sqrt())
    }
}

fn line(points: &[(f64, f64)], signal: &Curve, shift: f64, pace: f64) -> Line {
    let (from, to) = signal.span();
    let mut line = Line::default();
    for (t, v) in points {
        let t = shift + pace * t;
        if t >= from && t <= to {
            line.add(signal.at(t), *v);
        }
    }
    line
}

impl Close<'_> {
    /// The part of all movement that the simulated curves don't explain, within a part of the measured time.
    fn rest(&self, shift: f64, pace: f64, within: (f64, f64)) -> f64 {
        let mut sum = 0.0;
        for (points, signal) in &self.pairs {
            let a = points.partition_point(|p| p.0 < within.0);
            let b = points.partition_point(|p| p.0 <= within.1);
            let line = line(&points[a..b], signal, shift, pace);
            let r = line.alike();
            // What lies beside the simulated time counts as unlike.
            let over = line.n / (b - a).max(1) as f64;
            sum += 1.0 - r * r * over.min(1.0).powf(0.1);
        }
        sum
    }
}

/// The least of a function around a place: first in steps, then by the golden section.
pub(crate) fn least(at: f64, wide: f64, steps: i32, of: &(dyn Fn(f64) -> f64 + Sync)) -> f64 {
    let places: Vec<f64> = (-steps..=steps).map(|i| at + wide * f64::from(i) / f64::from(steps)).collect();
    let values: Vec<f64> = places.par_iter().map(|x| of(*x)).collect();
    // Of equal ones the one that is nearest.
    let best = (0..places.len()).min_by(|a, b| values[*a].total_cmp(&values[*b]).then((places[*a] - at).abs().total_cmp(&(places[*b] - at).abs())));
    let middle = best.map_or(at, |i| places[i]);
    const GOLD: f64 = 0.618_033_988_749_895;
    let step = wide / f64::from(steps);
    let (mut a, mut b) = (middle - step, middle + step);
    let (mut x, mut y) = (b - GOLD * (b - a), a + GOLD * (b - a));
    let (mut fx, mut fy) = (of(x), of(y));
    for _ in 0..36 {
        if fx < fy {
            (b, y, fy) = (y, x, fx);
            x = b - GOLD * (b - a);
            fx = of(x);
        } else {
            (a, x, fx) = (x, y, fy);
            y = a + GOLD * (b - a);
            fy = of(y);
        }
    }
    let found = (a + b) / 2.0;
    if of(found) <= of(middle) { found } else { middle }
}

/// Points of a curve, few enough to be compared many times. If there are too many, whole pieces of them are taken,
/// as edges have to be seen in full.
fn points(curve: &Curve, within: (f64, f64)) -> Vec<(f64, f64)> {
    let (a, b) = (curve.before(within.0), (curve.before(within.1) + 1).min(curve.len()));
    let of = |i: usize| (curve.time(i), f64::from(curve.values[i]));
    if curve.holds && curve.len() < POINTS {
        // Edges only: look at it in even steps.
        let step = (within.1 - within.0) / POINTS as f64;
        return (0..POINTS).map(|i| within.0 + step * (i as f64 + 0.5)).map(|t| (t, curve.at(t))).collect();
    }
    if b - a <= POINTS {
        return (a..b).map(of).collect();
    }
    const RUN: usize = 200;
    let runs = POINTS / RUN;
    (0..runs).flat_map(|r| { let from = a + r * (b - a - RUN) / (runs - 1); (from..from + RUN).map(of) }).collect()
}

/// Lines up what was measured with what was simulated. `told` says which channel is at which signal, as far as
/// somebody said it.
pub fn line_up(measured: &Measured, signals: &[Simulated], told: &[(usize, usize)]) -> Result<Fit, String> {
    let channels = &measured.channels;
    if signals.iter().all(|s| s.curve.len() < 2) {
        return Err("Nothing was simulated that it could be compared with.".into());
    }
    let lively = |i: &usize| moves(&channels[*i].curve);
    let live: Vec<usize> = (0..channels.len()).filter(lively).collect();
    let live_signals: Vec<usize> = (0..signals.len()).filter(|i| signals[*i].curve.len() > 1 && moves(&signals[*i].curve)).collect();
    let may = |c: usize, s: usize| match told.iter().find(|t| t.0 == c) {
        Some(t) => t.1 == s,
        None => !told.iter().any(|t| t.1 == s) && {
            // A name that fits leaves no choice.
            let named = signals.iter().any(|x| same_name(&channels[c].name, &x.name));
            !named || same_name(&channels[c].name, &signals[s].name)
        },
    };
    let is_sure = |c: usize, s: usize| told.contains(&(c, s)) || same_name(&channels[c].name, &signals[s].name);
    let mut fit = Fit { shift: 0.0, pace: 1.0, pairs: Vec::new(), left: Vec::new(), repeats: None };
    let mut found: Vec<(usize, usize)> = Vec::new();
    if let Some(rough) = rough(measured, signals, &live, &live_signals, &may, &is_sure) {
        found.clone_from(&rough.pairs);
        (fit.shift, fit.repeats) = (rough.shift, rough.repeats);
        (fit.shift, fit.pace) = exact(measured, signals, &rough);
    } else {
        // Nothing moves, so only the heights count: the end of both, when all has settled.
        let end = signals.iter().map(|s| s.curve.span().1).fold(f64::NEG_INFINITY, f64::max);
        fit.shift = end - measured.span().1;
    }
    for (c, channel) in channels.iter().enumerate() {
        let own = found.iter().find(|p| p.0 == c).map(|p| p.1);
        // One that stands still tells nothing by its shape.
        let own = own.or_else(|| (0..signals.len()).find(|s| signals[*s].curve.len() > 1 && is_sure(c, *s) && may(c, *s)));
        let Some(s) = own else {
            fit.left.push(c);
            continue;
        };
        let signal = &signals[s].curve;
        let (from, to) = signal.span();
        let within = ((from - fit.shift) / fit.pace, (to - fit.shift) / fit.pace);
        let (a, b) = channel.curve.span();
        let within = (within.0.max(a), within.1.min(b));
        let line = line(&points(&channel.curve, within), signal, fit.shift, fit.pace);
        if line.n < 2.0 {
            fit.left.push(c);
            continue;
        }
        let is_live = lively(&c) && moves(signal) && line.xx > 0.0;
        let (gain, offset, noise) = match is_live && line.alike().abs() > 0.2 {
            true => line.solve(),
            false => (1.0, line.y - line.x, (line.yy / line.n).sqrt()),
        };
        let alike = is_live.then(|| line.alike());
        fit.pairs.push(Pair { channel: c, signal: s, gain, offset, noise, alike });
    }
    if fit.pairs.is_empty() {
        return Err(match live.is_empty() {
            true => "Nothing moves on any channel, so it can't be found by itself which signals these are. Say it, such as CH1=/OUT.".into(),
            false => "None of the channels looks like a simulated signal. Say which signal each one is, such as CH1=/OUT, and check that the board does the same in both.".to_owned(),
        });
    }
    Ok(fit)
}

struct Place {
    sum: f64,
    /// Pieces that both have in common.
    over: f64,
    place: usize,
    taken: Vec<(usize, usize)>,
}

fn thinned(all: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let step = all.len().div_ceil(8_000).max(1);
    all.into_iter().step_by(step).collect()
}

struct Rough {
    shift: f64,
    pace: f64,
    /// How exact the shift is.
    step: f64,
    pairs: Vec<(usize, usize)>,
    repeats: Option<f64>,
    /// The part of the measurement that was looked at.
    within: (f64, f64),
}

/// The length of a piece of time in which what a curve does can still be seen.
fn grain(curve: &Curve, span: f64) -> f64 {
    let raw: Vec<f64> = curve.means(curve.span().0, span / 65536.0, 65536);
    // Too fast even for that: as its samples are.
    let whole = {
        let own: Vec<f64> = curve.values.iter().step_by((curve.len() / 200_000).max(1)).map(|v| f64::from(*v)).collect();
        if curve.holds { spread(&raw) } else { spread(&own) }
    };
    let mut count = PIECES;
    while count < 1 << 24 {
        let step = span / count as f64;
        // A part of it is enough to see that.
        let looked = count.min(1 << 17);
        let part = curve.means(curve.span().0 + (count - looked) as f64 / 2.0 * step, step, looked);
        if spread(&part) >= LEFT * whole {
            return step;
        }
        count *= 2;
    }
    span / count as f64
}

/// Where it lies, to a piece of time.
fn rough(
    measured: &Measured, signals: &[Simulated], live: &[usize], live_signals: &[usize], may: &(dyn Fn(usize, usize) -> bool + Sync),
    is_sure: &dyn Fn(usize, usize) -> bool,
) -> Option<Rough> {
    let live: Vec<usize> = live.iter().copied().filter(|c| live_signals.iter().any(|s| may(*c, *s))).collect();
    let (a, b) = live.iter().map(|c| measured.channels[*c].curve.span()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let (from, to) = live_signals.iter().map(|s| signals[*s].curve.span()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    if b <= a || to <= from {
        return None;
    }
    let grain = live.iter().map(|c| grain(&measured.channels[*c].curve, b - a)).fold(f64::INFINITY, f64::min);
    let step = grain.min((to - from) / 256.0).max((to - from) / MOST as f64);
    let whole = (((b - a) / step).ceil() as usize).clamp(16, 1 << 22);
    // The simulation in the same pieces.
    let pieces = (((to - from) / step) as usize).clamp(16, MOST);
    let mut best: Option<(f64, Rough)> = None;
    // The whole measurement, and shorter parts of it in case that the clock of the board goes at another pace.
    let all: Vec<Vec<f64>> = live.iter().map(|c| measured.channels[*c].curve.means(a, step, whole)).collect();
    let most = whole.min(4 * PIECES.max(pieces));
    let short = (most / 8).clamp(256.min(most), 2048);
    let other = (OFF * short as f64 / SLIP) as i32;
    let paces = (1..=other).flat_map(|i| [i, -i]).map(|i| (short, 1.0 + f64::from(i) * SLIP / short as f64));
    for (count, pace) in [(most, 1.0), (short, 1.0)].into_iter().chain(paces) {
        let begin = busiest(&all, count);
        let first = a + step * begin as f64;
        let own: Vec<Vec<f64>> = live.iter().map(|c| measured.channels[*c].curve.means(first, step / pace, count)).collect();
        // A candidate: how alike, the channel, the signal, the place.
        let mut all: Vec<(f32, usize, usize, usize)> = live_signals.par_iter().flat_map_iter(|s| {
            let bs: Vec<usize> = (0..live.len()).filter(|i| may(live[*i], *s)).collect();
            let wanted: Vec<Vec<f64>> = bs.iter().map(|i| own[*i].clone()).collect();
            let like = if wanted.is_empty() { Vec::new() } else { likeness(&signals[*s].curve.means(from, step, pieces), &wanted) };
            bs.into_iter().zip(like).flat_map(|(i, l)| peaks(&l, 40).into_iter().map(move |(r, at)| (r, i, *s, at))).collect::<Vec<_>>()
        }).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Each place that is good for one, looked at with all channels together.
        let mut places: Vec<usize> = Vec::new();
        for c in &all {
            if places.len() < 48 && !places.iter().any(|p| p.abs_diff(c.3) < 2) {
                places.push(c.3);
            }
        }
        let shift_of = |place: usize| from + (place as f64 - (count as f64 - 1.0)) * step - pace * first;
        let judged: Vec<Place> = places.par_iter().flat_map_iter(|place| {
            let shift = shift_of(*place);
            let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
            let mut over = 0.0;
            for s in live_signals.iter().filter(|s| (0..live.len()).any(|i| may(live[i], **s))) {
                let (x, y) = ((pace * first + shift).max(from), (pace * first + shift + step * count as f64).min(to));
                over = (y - x) / step;
                let n = over as usize;
                if n < 8 {
                    continue;
                }
                let signal = signals[*s].curve.means(x, step, n);
                let skip = ((x - shift - pace * first) / step).round().max(0.0) as usize;
                for i in (0..live.len()).filter(|i| may(live[*i], *s)) {
                    let mut line = Line::default();
                    signal.iter().zip(own[i].iter().skip(skip)).for_each(|(x, y)| line.add(*x, *y));
                    pairs.push((line.alike(), live[i], *s));
                }
            }
            // The best pairs first, each channel and each signal once.
            pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
            let choose = |not: Option<(usize, usize)>| {
                let mut taken: Vec<(usize, usize)> = Vec::new();
                let mut sum = 0.0;
                for (r, c, s) in pairs.iter().filter(|p| Some((p.1, p.2)) != not) {
                    if *r > NAMED && taken.iter().all(|t| t.0 != *c && t.1 != *s) {
                        taken.push((*c, *s));
                        sum += r;
                    }
                }
                Place { sum, over, place: *place, taken }
            };
            // Signals of one circuit are often alike, so each is tried with its next best one as well.
            let first = choose(None);
            let others: Vec<Place> = first.taken.iter().map(|t| choose(Some(*t))).collect();
            std::iter::once(first).chain(others).collect::<Vec<_>>()
        }).collect();
        let top = judged.iter().map(|j| j.sum).fold(0.0, f64::max);
        if top <= 0.0 {
            continue;
        }
        let mut good: Vec<&Place> = judged.iter().filter(|j| j.sum > top * (1.0 - CLOSE)).collect();
        good.sort_by(|a, b| b.sum.total_cmp(&a.sum));
        let latest = good.iter().max_by_key(|g| g.place).copied();
        good.truncate(TRIED);
        good.extend(latest);
        let within = (first, first + step / pace * count as f64);
        // Looked at closely: what each leaves unexplained, and whether the heights make sense.
        let costs: Vec<f64> = good.par_iter().map(|g| {
            let near = Close { pairs: g.taken.iter().map(|(c, s)| (thinned(points(&measured.channels[*c].curve, within)), &signals[*s].curve)).collect() };
            let shift = least(shift_of(g.place), 1.5 * step, 12, &|x| near.rest(x, pace, within));
            let odd = |((points, signal), (c, _)): (&(Vec<(f64, f64)>, &Curve), &(usize, usize))| {
                let gain = line(points, signal, shift, pace).solve().0;
                let from = |probe: f64| (gain / probe).max(1e-9).ln().abs();
                let off = [0.01, 0.1, 1.0, 10.0, 100.0].into_iter().map(from).fold(f64::INFINITY, f64::min);
                if measured.channels[*c].unit == Unit::Volts { ODD * off.min(1.0) } else { 0.0 }
            };
            let missing = (live.len() - g.taken.len()) as f64;
            near.rest(shift, pace, within) + missing + near.pairs.iter().zip(&g.taken).map(odd).sum::<f64>()
        }).collect();
        let least_cost = costs.iter().copied().fold(f64::INFINITY, f64::min);
        // Of equally good ones that with the most in common, then the last one, when all has settled.
        let equal: Vec<&Place> = good.iter().zip(&costs).filter(|(_, c)| **c < 1.1 * least_cost + EQUAL).map(|(g, _)| *g).collect();
        let most = equal.iter().map(|j| j.over).fold(0.0, f64::max);
        let Some(chosen) = equal.iter().filter(|j| j.over > 0.98 * most).max_by_key(|j| j.place) else { continue };
        let mut near: Vec<usize> = equal.iter().map(|j| j.place.abs_diff(chosen.place)).filter(|d| *d > 2).collect();
        near.sort_unstable();
        let score = top / live.len() as f64;
        let rough = Rough {
            shift: shift_of(chosen.place),
            step,
            pairs: chosen.taken.clone(),
            repeats: near.first().map(|d| *d as f64 * step),
            within,
            pace,
        };
        if best.as_ref().is_none_or(|b| score > b.0 + 0.1) {
            best = Some((score, rough));
        }
        if score > 0.9 {
            break;
        }
    }
    let (_, mut rough) = best?;
    // What is only a little alike is no proof, unless somebody said what it is.
    let is_good = |c: usize, s: usize| {
        let within = rough.within;
        let line = line(&points(&measured.channels[c].curve, within), &signals[s].curve, rough.shift, rough.pace);
        line.alike() > if is_sure(c, s) { 0.3 * NAMED } else { 0.8 * ALIKE }
    };
    let pairs: Vec<(usize, usize)> = rough.pairs.iter().copied().filter(|(c, s)| is_good(*c, *s)).collect();
    rough.pairs = pairs;
    (!rough.pairs.is_empty()).then_some(rough)
}

/// Where the most happens for so many pieces.
fn busiest(all: &[Vec<f64>], count: usize) -> usize {
    let whole = all.first().map_or(0, Vec::len);
    if whole <= count {
        return 0;
    }
    let mut moved = vec![0.0; whole + 1];
    for own in all {
        let range = spread(own).sqrt().max(1e-12);
        for i in 1..whole {
            moved[i + 1] += (own[i] - own[i - 1]).abs() / range;
        }
    }
    let mut sum = 0.0;
    moved.iter_mut().for_each(|v| { sum += *v; *v = sum });
    let by = |i: &usize| moved[i + count] - moved[*i];
    let most = (0..=whole - count).map(|i| by(&i)).fold(0.0, f64::max);
    // The first of nearly equal ones.
    (0..=whole - count).find(|i| by(i) >= 0.95 * most).unwrap_or(0)
}

/// The exact shift, and the pace if the clock of the board isn't that of the simulation.
fn exact(measured: &Measured, signals: &[Simulated], rough: &Rough) -> (f64, f64) {
    let (a, b) = measured.span();
    let (mut from, mut to) = rough.within;
    let near = |within| Close { pairs: rough.pairs.iter().map(|(c, s)| (points(&measured.channels[*c].curve, within), &signals[*s].curve)).collect() };
    let mut close = near((from, to));
    let mut pace = rough.pace;
    let mut shift = least(rough.shift, 1.5 * rough.step, 24, &|x| close.rest(x, pace, (from, to)));
    shift = least(shift, 0.1 * rough.step, 10, &|x| close.rest(x, pace, (from, to)));
    // The simulated time, seen from the measured one.
    let ends = rough.pairs.iter().map(|(_, s)| signals[*s].curve.span()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or((a, b));
    loop {
        // The place in the middle stays, and the ends move by some pieces.
        let middle = (from + to) / 2.0;
        let held = shift + pace * middle;
        let free = 1.5 * SLIP * rough.step / (to - from).max(rough.step);
        let by = |p: f64| close.rest(held - p * middle, p, (from, to));
        let other = least(pace, free, 40, &by);
        if by(other) < BETTER * by(pace) {
            pace = other;
            shift = held - pace * middle;
            shift = least(shift, 0.2 * rough.step, 10, &|x| close.rest(x, pace, (from, to)));
        }
        let all = (a.max((ends.0 - shift) / pace), b.min((ends.1 - shift) / pace));
        if from <= all.0 && to >= all.1 {
            break;
        }
        let long = to - from;
        (from, to) = ((from - long / 2.0).max(all.0), (to + long / 2.0).min(all.1));
        close = near((from, to));
        if to - from <= 1.01 * long {
            break;
        }
    }
    // Once more, finely, both in turns.
    for _ in 0..2 {
        shift = least(shift, 0.05 * rough.step, 8, &|x| close.rest(x, pace, (from, to)));
        if pace != 1.0 {
            let middle = (from + to) / 2.0;
            let held = shift + pace * middle;
            pace = least(pace, 0.1 * rough.step / (to - from), 8, &|p| close.rest(held - p * middle, p, (from, to)));
            shift = held - pace * middle;
        }
    }
    (shift, pace)
}

/// How a channel is to be drawn over its signal: logic has no volts of its own.
pub fn drawn_as(pair: &Pair, unit: Unit) -> (f64, f64) {
    match unit {
        Unit::Logic | Unit::Unknown if pair.gain != 0.0 => (1.0 / pair.gain, -pair.offset / pair.gain),
        _ => (1.0, 0.0),
    }
}
