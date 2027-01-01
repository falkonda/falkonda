//! What readings tell: which faults fit, and where the next reading tells the most.

use super::{Hunt, Seen, Take, Wrong};
use rayon::prelude::*;

/// So often a reading is simply wrong: the tip slipped, the wrong pad, the wrong range.
const SLIPS: f64 = 0.03;
/// More ohms than this are as good as none joined. Cheap meters end there.
pub(super) const OPEN: f64 = 2e6;
/// What is likelier than this after all others is told as found.
const SURE: f64 = 0.9;
/// Less than this is not worth another measurement, in bits.
const LITTLE: f64 = 0.001;

/// What a meter can show at a place, on a scale on which equal steps count alike.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Axis {
    low: f64,
    high: f64,
    is_ohms: bool,
}

impl Axis {
    pub const OHMS: Axis = Axis { low: 0.0, high: 18.42, is_ohms: true };
    pub const DIODE: Axis = Axis { low: 0.0, high: 3.05, is_ohms: false };

    pub fn volts(low: f64, high: f64) -> Axis {
        Axis { low, high, is_ohms: false }
    }

    fn of(&self, read: f64) -> f64 {
        let x = if self.is_ohms { ohms_as(read) } else { read };
        x.clamp(self.low, self.high)
    }
}

fn ohms_as(ohms: f64) -> f64 {
    (1.0 + ohms.clamp(0.0, 1e8)).ln()
}

/// What a meter shows at a place, as far as that is known: anything between two values, and a bit beyond.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Expect {
    low: f32,
    high: f32,
    sigma: f32,
    /// How likely it is something else altogether.
    vague: f32,
    /// Half of all is here, if it is told.
    most: f32,
}

fn bell(x: f64) -> f64 {
    (-0.5 * x * x).exp() * 0.398_942_280_4
}

/// The part of all that lies below, for what is spread like a bell.
fn below(x: f64) -> f64 {
    if x.abs() > 6.0 {
        return if x > 0.0 { 1.0 } else { 0.0 };
    }
    // Abramowitz and Stegun, 26.2.17.
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let tail = bell(x) * t * (0.319_381_530 + t * (-0.356_563_782 + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    if x > 0.0 { 1.0 - tail } else { tail }
}

impl Expect {
    pub fn between(low: f64, high: f64, sigma: f64, vague: f64) -> Expect {
        Expect { low: low.min(high) as f32, high: high.max(low) as f32, sigma: sigma.max(1e-3) as f32, vague: vague.clamp(0.0, 1.0) as f32, most: f32::NAN }
    }

    /// Half of all readings are around this one.
    pub fn mostly(self, x: f64) -> Expect {
        if self.high - self.low > 4.0 * self.sigma { Expect { most: x as f32, ..self } } else { self }
    }

    pub fn ohms((low, high): (f64, f64)) -> Expect {
        // The leads have some tenths of an ohm, and each press of the tips another one.
        let sigma = 0.03 + 0.25 / (1.0 + low);
        Expect::between(ohms_as(low), ohms_as(high), sigma, 0.0)
    }

    fn is_narrow(&self) -> bool {
        self.high - self.low < 0.1 * self.sigma
    }

    /// The part of all readings below `x`, if it is not something else altogether.
    fn part(&self, x: f64) -> f64 {
        let (low, high, sigma) = (f64::from(self.low), f64::from(self.high), f64::from(self.sigma));
        if self.is_narrow() {
            return below((x - (low + high) / 2.0) / sigma);
        }
        let (a, b) = ((x - low) / sigma, (x - high) / sigma);
        let even = (sigma * (a * below(a) + bell(a) - b * below(b) - bell(b)) / (high - low)).clamp(0.0, 1.0);
        if self.most.is_nan() { even } else { 0.5 * (even + below((x - f64::from(self.most)) / sigma)) }
    }

    /// How dense readings are at `x`.
    fn density(&self, x: f64, axis: &Axis) -> f64 {
        // A meter shows the same for all that is too much for it.
        if axis.is_ohms && x >= ohms_as(OPEN) {
            return (1.0 - self.part(ohms_as(OPEN))).max(0.0) / (axis.high - ohms_as(OPEN));
        }
        let (low, high, sigma) = (f64::from(self.low), f64::from(self.high), f64::from(self.sigma));
        let own = if self.is_narrow() {
            bell((x - (low + high) / 2.0) / sigma) / sigma
        } else {
            let even = (below((x - low) / sigma) - below((x - high) / sigma)) / (high - low);
            if self.most.is_nan() { even } else { 0.5 * (even + bell((x - f64::from(self.most)) / sigma) / sigma) }
        };
        let vague = f64::from(self.vague);
        own * (1.0 - vague) + vague / (axis.high - axis.low)
    }

    pub fn differs(&self, other: &Expect) -> bool {
        let far = 0.4 * self.sigma.min(other.sigma);
        (self.low - other.low).abs() > far || (self.high - other.high).abs() > far
            || (self.vague - other.vague).abs() > 0.1 || self.sigma > 1.5 * other.sigma || other.sigma > 1.5 * self.sigma
    }

    /// The usual range, in volts or ohms.
    pub fn range(&self, axis: &Axis) -> (f64, f64) {
        let (low, high) = (f64::from(self.low - 2.5 * self.sigma), f64::from(self.high + 2.5 * self.sigma));
        if !axis.is_ohms {
            return (low, high);
        }
        let back = |x: f64| if x >= ohms_as(OPEN) { f64::INFINITY } else { (x.exp() - 1.0).max(0.0) };
        (back(low), back(high))
    }

    pub fn is_vague(&self) -> bool {
        self.vague > 0.4
    }
}

/// Something that may be wrong, after all readings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Suspect {
    /// By its place in [`Hunt::entries`].
    pub entry: usize,
    /// How likely it is, of 1.
    pub share: f64,
}

/// What one looks at together: all that can be wrong with one part itself, or a joint, or solder between two nets.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// By their places in [`Hunt::entries`], the likeliest first.
    pub entries: Vec<usize>,
    /// How likely it is one of them, of 1.
    pub share: f64,
}

/// What readings tell so far.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Outcome {
    /// The likeliest first.
    pub suspects: Vec<Suspect>,
    /// The same by where to look, the likeliest first.
    pub lines: Vec<Line>,
    /// How much of what is left is at a part, the most first. With one fault of 80 joints of a chip no joint is likely, but the chip is.
    pub parts: Vec<(u32, f64)>,
    /// Where to measure next, by its place in [`Hunt::places`]. None if nothing would tell much more.
    pub next: Option<usize>,
    /// Readings that don't fit the likeliest, by their places. They may be slips of the hand.
    pub doubted: Vec<usize>,
    /// Whether one place to look is left that is much likelier than all others together.
    pub is_found: bool,
}

/// So many steps a scale is cut into.
const BINS: usize = 160;

impl Hunt {
    /// How well each guess fits what was read.
    fn fits(&self, seen: &[Seen], read: &[(usize, f64)]) -> Vec<f64> {
        let count = self.can_fail.len();
        let mut out: Vec<f64> = self.guesses.iter().map(|g| g.weight.max(0.0).ln() + seen.iter().map(|s| g.stops.fits(*s, count).ln()).sum::<f64>()).collect();
        let mut done: Vec<usize> = Vec::new();
        for &(place, _) in read {
            if done.contains(&place) {
                continue;
            }
            done.push(place);
            let Some(p) = self.places.get(place) else { continue };
            let all: Vec<f64> = read.iter().filter(|r| r.0 == place).map(|r| p.axis.of(r.1)).collect();
            let even = 1.0 / (p.axis.high - p.axis.low);
            let of = |e: &Expect| {
                let sigma = f64::from(e.sigma);
                // Two readings that agree are no slip, and no more exact than one.
                let agreed = all.iter().enumerate().find_map(|(i, a)| all[i + 1..].iter().find(|b| (*a - **b).abs() < 2.0 * sigma.max(0.03)).map(|b| (a + b) / 2.0));
                match agreed {
                    Some(x) => (1.0 - SLIPS * SLIPS) * e.density(x, &p.axis) + SLIPS * SLIPS * even,
                    None => all.iter().map(|x| (1.0 - SLIPS) * e.density(*x, &p.axis) + SLIPS * even).product(),
                }.max(1e-300).ln()
            };
            let good = of(&p.good);
            out.iter_mut().for_each(|o| *o += good);
            for (g, e) in &self.changed[place] {
                out[*g as usize] += of(e) - good;
            }
        }
        let most = out.iter().copied().fold(f64::MIN, f64::max);
        let sum: f64 = out.iter().map(|o| (o - most).exp()).sum();
        out.into_iter().map(|o| (o - most).exp() / sum).collect()
    }

    /// By entry.
    fn shares(&self, fits: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.entries.len()];
        for (g, p) in self.guesses.iter().zip(fits) {
            out[g.entry as usize] += p;
        }
        out
    }

    /// By line.
    fn by_line(&self, shares: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.lines.last().map_or(0, |l| *l as usize + 1)];
        for (line, p) in self.lines.iter().zip(shares) {
            out[*line as usize] += p;
        }
        out
    }

    /// How much a reading at a place is expected to tell, in bits.
    fn tells(&self, place: usize, fits: &[f64], shares: &[f64]) -> f64 {
        let p = &self.places[place];
        let own: Vec<&(u32, Expect)> = self.changed[place].iter().filter(|(g, _)| fits[*g as usize] > 1e-5).collect();
        if own.is_empty() {
            return 0.0;
        }
        let step = (p.axis.high - p.axis.low) / BINS as f64;
        let spread = |e: &Expect| -> [f64; BINS] {
            let mut out = [0.0; BINS];
            let even = (SLIPS + f64::from(e.vague) * (1.0 - SLIPS)) / BINS as f64;
            let most = (1.0 - SLIPS) * (1.0 - f64::from(e.vague));
            let reach = 4.0 * f64::from(e.sigma);
            let at = |x: f64| ((x - p.axis.low) / step).floor().clamp(0.0, BINS as f64 - 1.0) as usize;
            let (from, to) = (at(f64::from(e.low) - reach), at(f64::from(e.high) + reach));
            // All that a meter can't show counts as one.
            let open = if p.axis.is_ohms { at(ohms_as(OPEN)) } else { BINS };
            let mut last = 0.0;
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = even;
                if (from..=to).contains(&i) {
                    let next = if i == to { 1.0 } else { e.part(p.axis.low + (i + 1) as f64 * step) };
                    *slot += most * (next - last);
                    last = next;
                }
            }
            if open < BINS {
                let all: f64 = out[open..].iter().sum();
                out[open..].fill(0.0);
                out[open] = all;
            }
            out
        };
        let chaos = |all: &[f64; BINS], sum: f64| -> f64 {
            all.iter().filter(|v| **v > 0.0).map(|v| { let v = v / sum; -v * v.log2() }).sum()
        };
        let good = spread(&p.good);
        let calm = chaos(&good, 1.0);
        let mut total = [0.0; BINS];
        let mut used = 0.0;
        let mut inside = 0.0;
        let mut i = 0;
        // Guesses of one line stand beside each other.
        let line_of = |g: u32| self.lines[self.guesses[g as usize].entry as usize];
        while i < own.len() {
            let line = line_of(own[i].0);
            let mut here = [0.0; BINS];
            let mut sum = 0.0;
            while i < own.len() && line_of(own[i].0) == line {
                let fit = fits[own[i].0 as usize];
                let one = spread(&own[i].1);
                here.iter_mut().zip(&one).for_each(|(h, o)| *h += fit * o);
                sum += fit;
                i += 1;
            }
            let rest = (shares[line as usize] - sum).max(0.0);
            here.iter_mut().zip(&good).for_each(|(h, g)| *h += rest * g);
            let all = sum + rest;
            inside += all * chaos(&here, all);
            total.iter_mut().zip(&here).for_each(|(t, h)| *t += h);
            used += all;
        }
        let rest = (1.0 - used).max(0.0);
        total.iter_mut().zip(&good).for_each(|(t, g)| *t += rest * g);
        (chaos(&total, used + rest) - inside - rest * calm).max(0.0)
    }

    /// The part that most of what is left is at, if that says more than the likeliest line.
    pub fn around(&self, now: &Outcome) -> Option<(u32, f64)> {
        let most = now.lines.first().map_or(0.0, |l| l.share);
        now.parts.first().copied().filter(|p| !now.is_found && p.1 > 0.3 && p.1 > 1.5 * most)
    }

    /// What was read at places, by their places in [`Hunt::places`]. `skips` are places that nobody can get at.
    pub fn judge(&self, seen: &[Seen], read: &[(usize, f64)], skips: &[usize]) -> Outcome {
        let fits = self.fits(seen, read);
        let shares = self.shares(&fits);
        let mut suspects: Vec<Suspect> = shares.iter().enumerate().filter(|s| *s.1 > 1e-4).map(|(entry, share)| Suspect { entry, share: *share }).collect();
        suspects.sort_by(|a, b| b.share.total_cmp(&a.share).then(a.entry.cmp(&b.entry)));
        let by_line = self.by_line(&shares);
        let mut lines: Vec<Line> = Vec::new();
        let mut places: std::collections::HashMap<u32, usize> = Default::default();
        for s in &suspects {
            let line = self.lines[s.entry];
            let place = *places.entry(line).or_insert_with(|| {
                lines.push(Line { entries: Vec::new(), share: by_line[line as usize] });
                lines.len() - 1
            });
            lines[place].entries.push(s.entry);
        }
        lines.sort_by(|a, b| b.share.total_cmp(&a.share));
        let mut parts: Vec<(u32, f64)> = Vec::new();
        for s in &suspects {
            for p in self.entries[s.entry].parts.iter().take(2) {
                match parts.iter_mut().find(|o| o.0 == *p) {
                    Some(own) => own.1 += s.share,
                    None => parts.push((*p, s.share)),
                }
            }
        }
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let doubted = self.doubted(read, &fits, suspects.first());
        let has_power = read.last().and_then(|r| self.places.get(r.0)).map(|p| p.take.has_power());
        let score = |place: usize| {
            let take = self.places[place].take;
            let times = read.iter().filter(|r| r.0 == place).count();
            if times > 1 || skips.contains(&place) {
                return 0.0;
            }
            // The same again tells only whether the first was a slip.
            let gain = if times == 1 { self.slipped(seen, place, read, &fits) } else { self.tells(place, &fits, &by_line) };
            // Legs are hard to touch, and the power isn't switched for nothing.
            let ease = if matches!(take, Take::Joint(_)) { 0.9 } else { 1.0 };
            let stays = if has_power.is_none_or(|p| p == take.has_power()) { 1.0 } else { 0.95 };
            gain * ease * stays
        };
        let best = (0..self.places.len()).into_par_iter().map(|p| (score(p), p)).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let is_found = lines.first().is_some_and(|s| s.share > SURE);
        Outcome { suspects, lines, parts, next: best.filter(|b| b.0 > LITTLE).map(|b| b.1), doubted, is_found }
    }

    /// What is told by reading the same once more, in bits: whether the first one was a slip.
    fn slipped(&self, seen: &[Seen], place: usize, read: &[(usize, f64)], fits: &[f64]) -> f64 {
        let p = &self.places[place];
        let Some(x) = read.iter().find(|r| r.0 == place).map(|r| p.axis.of(r.1)) else { return 0.0 };
        let even = SLIPS / (p.axis.high - p.axis.low);
        let of = |e: &Expect| even / (even + (1.0 - SLIPS) * e.density(x, &p.axis));
        let good = of(&p.good);
        let share: f64 = good + self.changed[place].iter().map(|(g, e)| fits[*g as usize] * (of(e) - good)).sum::<f64>();
        let share = share.clamp(1e-9, 1.0 - 1e-9);
        // What would be thought then, and how far that is from now.
        let others: Vec<(usize, f64)> = read.iter().filter(|r| r.0 != place).copied().collect();
        let (now, then) = (self.shares(fits), self.shares(&self.fits(seen, &others)));
        let far: f64 = now.iter().zip(&then).map(|(a, b)| (a - b).abs()).sum::<f64>() / 2.0;
        far * -(share * share.log2() + (1.0 - share) * (1.0 - share).log2())
    }

    fn doubted(&self, read: &[(usize, f64)], fits: &[f64], best: Option<&Suspect>) -> Vec<usize> {
        let Some(best) = best.filter(|b| b.share > 0.3) else { return Vec::new() };
        let own = self.guesses.iter().enumerate().filter(|(_, g)| g.entry as usize == best.entry);
        let Some((guess, _)) = own.max_by(|a, b| fits[a.0].total_cmp(&fits[b.0])) else { return Vec::new() };
        let is_odd = |(place, volts): &(usize, f64)| {
            let Some(p) = self.places.get(*place) else { return false };
            let e = self.changed[*place].iter().find(|c| c.0 as usize == guess).map_or(&p.good, |c| &c.1);
            e.density(p.axis.of(*volts), &p.axis) < 0.1 / (p.axis.high - p.axis.low)
        };
        read.iter().enumerate().filter(|(_, r)| is_odd(r)).map(|(i, _)| i).collect()
    }

    /// What a good board shows at a place, at least and at most, in volts or ohms. None where nobody knows.
    pub fn range(&self, place: usize) -> Option<(f64, f64)> {
        let p = &self.places[place];
        (!p.good.is_vague()).then(|| p.good.range(&p.axis))
    }

    /// What it would show with one of the suspects, at least and at most.
    pub fn range_with(&self, place: usize, entry: usize, seen: &[Seen], read: &[(usize, f64)]) -> Option<(f64, f64)> {
        let fits = self.fits(seen, read);
        let own = self.guesses.iter().enumerate().filter(|(_, g)| g.entry as usize == entry);
        let guess = own.max_by(|a, b| fits[a.0].total_cmp(&fits[b.0]))?.0;
        let p = &self.places[place];
        let e = self.changed[place].iter().find(|c| c.0 as usize == guess).map_or(&p.good, |c| &c.1);
        (!e.is_vague()).then(|| e.range(&p.axis))
    }

    /// The place where one takes this, if it tells anything.
    pub fn place(&self, take: Take) -> Option<usize> {
        self.places.iter().position(|p| p.take == take)
    }

    /// The place of something that is wrong, among all that can be.
    pub fn entry_of(&self, wrong: Wrong) -> Option<usize> {
        self.entries.iter().position(|e| e.wrong == wrong)
    }
}
