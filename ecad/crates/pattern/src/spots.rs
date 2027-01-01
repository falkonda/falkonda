//! The places of a pattern on a board of a given shape. All lengths are in millimetres, y goes down.

use crate::even::{Even, nearest};
use crate::strings::angle_of;
use crate::words::{Kind, Pattern};
use ecad_geom::{MM, Vec2, pt};
use ecad_poly::{Corners, PolySet, Ring, ring_area};
use std::f64::consts::{PI, TAU};

/// A place of a pattern, and which way the string runs there, in degrees counterclockwise from the right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub at: Vec2,
    pub way: f64,
}

/// What is to be spread, and where.
#[derive(Clone, Debug)]
pub struct Ask<'a> {
    pub area: &'a PolySet,
    /// How many are in each string, in the order of the places.
    pub strings: &'a [usize],
    /// The length of a part along its string and across it.
    pub size: [f64; 2],
    /// How far a part has to be from the edge.
    pub margin: f64,
    /// The square millimetres that all other parts need, and the longest side of the largest of them.
    pub others: f64,
    pub longest: f64,
    /// Screws need so much of each corner of a board with corners. 0 if there are none.
    pub corner: f64,
    /// Which try this is: each one leaves more room for the other parts.
    pub round: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Laid {
    /// One for each part, string after string.
    pub spots: Vec<Spot>,
    /// The same pattern with everything said that was open.
    pub pattern: Pattern,
    pub even: Even,
}

/// Around other parts there has to be room for tracks and names.
const ROOM: f64 = 1.6;
/// And so much more with each round.
const MORE: f64 = 1.45;
/// A pattern may be this much less even if each string stays together in it.
const WHOLE: f64 = 0.8;
/// So many times as long as wide, and a board is a strip.
const STRIP: f64 = 4.0;
const MOST_RINGS: usize = 6;
/// In the middle of a lamp there are corners between round and square, and the drivers stand around the plug. So that takes
/// so many times as much room.
const CORE: f64 = 2.2;

impl Ask<'_> {
    fn count(&self) -> usize {
        self.strings.iter().sum()
    }

    fn needs(&self) -> f64 {
        self.others * ROOM * MORE.powi(self.round as i32)
    }

    /// Whether some parts one after the other are made of whole strings.
    fn is_whole(&self, counts: &[usize]) -> bool {
        let mut left = self.strings.iter().copied();
        counts.iter().all(|&c| {
            let mut sum = 0;
            while sum < c {
                let Some(s) = left.next() else { return false };
                sum += s;
            }
            sum == c
        })
    }
}

/// A round board: its middle, how far it reaches, and how large a hole is in its middle.
struct Disc {
    middle: Vec2,
    outside: f64,
    inside: f64,
}

fn mm(p: ecad_geom::Pt) -> Vec2 {
    p.vec().scaled(1.0 / f64::from(MM))
}

fn disc(area: &PolySet) -> Option<Disc> {
    let [p] = &area.polygons[..] else { return None };
    let (radius, middle) = round(&p.outline)?;
    // Holes for screws are not the hole of a ring.
    let hole = p.holes.iter().filter_map(|h| round(h)).filter(|(_, at)| (*at - middle).length() < 0.05 * radius);
    Some(Disc { middle, outside: radius, inside: hole.map(|h| h.0).fold(0.0, f64::max) })
}

/// The radius and the middle of a line that is round all over.
pub fn round(ring: &Ring) -> Option<(f64, Vec2)> {
    let b = ecad_geom::Rect::of(ring.iter().copied());
    let middle = (mm(b.min) + mm(b.max)).scaled(0.5);
    let radius = (mm(b.max).x - mm(b.min).x) / 2.0;
    let full = PI * radius * radius * f64::from(MM).powi(2);
    let is_far = |p: &ecad_geom::Pt| ((mm(*p) - middle).length() / radius - 1.0).abs() < 0.03;
    (ring.len() >= 8 && ring.iter().all(is_far) && (ring_area(ring).abs() / full - 1.0).abs() < 0.05).then_some((radius, middle))
}

/// Spreads parts over a board. `None` if there is no room for them, however close they stand.
pub fn lay(pattern: &Pattern, ask: &Ask) -> Option<Laid> {
    if ask.count() == 0 || ask.area.is_empty() {
        return None;
    }
    let bounds = ask.area.bounds();
    let (w, h) = (bounds.size().0 as f64 / f64::from(MM), bounds.size().1 as f64 / f64::from(MM));
    let is_box = ask.area.area().abs() / f64::from(MM).powi(2) > 0.9 * w * h;
    let found = match &pattern.kind {
        Kind::Free => None,
        Kind::Rings(counts) => rings(pattern, ask, counts),
        Kind::Grid { size, is_staggered } => grid(pattern, ask, *size, *is_staggered),
        Kind::Edge(inset) => edge(pattern, ask, *inset),
        Kind::Row => grid(pattern, ask, Some(if w >= h { [ask.count(), 1] } else { [1, ask.count()] }), false),
        Kind::Even => even(pattern, ask),
        Kind::Auto => match () {
            () if disc(ask.area).is_some() => rings(pattern, ask, &[]),
            () if !is_box => even(pattern, ask),
            () if w.max(h) >= STRIP * w.min(h) => {
                let row = Some(if w >= h { [ask.count(), 1] } else { [1, ask.count()] });
                grid(pattern, ask, row, false).filter(|l| l.even.next[0] >= ask.size[0]).or_else(|| grid(pattern, ask, None, false))
            }
            () => grid(pattern, ask, None, false).or_else(|| even(pattern, ask)),
        },
    }?;
    is_on(&found.spots, ask).then_some(found)
}

/// Whether all lie on the board and none on another one.
fn is_on(spots: &[Spot], ask: &Ask) -> bool {
    let least = ask.size[0].min(ask.size[1]);
    let at: Vec<Vec2> = spots.iter().map(|s| s.at).collect();
    let is_inside = |p: &Vec2| ask.area.contains(p.scaled(f64::from(MM)).round());
    at.iter().all(is_inside) && nearest(&at).iter().all(|d| *d >= least)
}

fn laid(spots: Vec<Spot>, pattern: Pattern) -> Laid {
    let at: Vec<Vec2> = spots.iter().map(|s| s.at).collect();
    Laid { even: Even::of(&at), spots, pattern }
}

/// A place on a ring, at an angle counterclockwise from the right.
fn on_ring(middle: Vec2, radius: f64, angle: f64) -> Vec2 {
    middle + Vec2::new(radius * angle.cos(), -radius * angle.sin())
}

/// How far each ring is from the middle, the outer one first, so that each part has the same share of the board
/// between `inside` and `outside`: the same light and the same metal for its heat.
fn radii(counts: &[usize], inside: f64, outside: f64) -> Vec<f64> {
    let all: usize = counts.iter().sum();
    let per = (outside * outside - inside * inside) / all as f64;
    let mut edge = outside * outside;
    counts.iter().map(|&n| {
        let next = edge - per * n as f64;
        let radius = ((edge + next) / 2.0).max(0.0).sqrt();
        edge = next;
        // A single one stands in the middle.
        if n == 1 && inside == 0.0 && next.abs() < 1e-6 { 0.0 } else { radius }
    }).collect()
}

fn rings(pattern: &Pattern, ask: &Ask, wanted: &[usize]) -> Option<Laid> {
    let d = disc(ask.area).unwrap_or_else(|| {
        // The largest circle around the middle of any other board.
        let b = ask.area.bounds();
        let middle = (mm(b.min) + mm(b.max)).scaled(0.5);
        let at = middle.scaled(f64::from(MM)).round();
        let to = ask.area.rings().flat_map(|r| ecad_poly::edges(r)).map(|e| e.distance_to(at));
        Disc { middle, outside: f64::from(to.min().unwrap_or(0)) / f64::from(MM), inside: 0.0 }
    });
    let n = ask.count();
    let half = ask.size[1] / 2.0;
    // What is in the middle needs a disc of its own, with room for the largest part.
    let core = match ask.others > 0.0 {
        true => (CORE * ask.needs() / PI + d.inside * d.inside).sqrt().max(ask.longest / 2.0 + d.inside),
        false => d.inside,
    };
    let most = d.outside - ask.margin - half;
    let place = |counts: &[usize], keeps_core: bool| -> Vec<f64> {
        if let Some(across) = pattern.across {
            // A person said how large it is: smaller rings share what is inside.
            let outer = across / 2.0;
            let k = counts.len() as f64;
            let step = if keeps_core { (outer - core - half).max(0.0) / (k - 1.0).max(1.0) } else { outer / k };
            return (0..counts.len()).map(|i| outer - step * i as f64).collect();
        }
        if let Some(pitch) = pattern.pitch {
            return counts.iter().map(|&c| if c == 1 { 0.0 } else { pitch / 2.0 / (PI / c as f64).sin() }).collect();
        }
        let least = if keeps_core { core + half } else { 0.0 };
        let mut inside = d.inside;
        let mut found = radii(counts, inside, d.outside);
        // The inner ring gives way until the middle has room.
        while found.last().is_some_and(|r| *r < least) && inside < d.outside {
            inside += 0.25;
            found = radii(counts, inside, d.outside);
        }
        found[0] = found[0].min(most);
        found
    };
    let gap = |counts: &[usize], r: &[f64]| -> f64 {
        let along = counts.iter().zip(r).map(|(&c, r)| if c == 1 { f64::INFINITY } else { 2.0 * r * (PI / c as f64).sin() });
        let across = r.windows(2).map(|w| w[0] - w[1]);
        along.chain(across).fold(f64::INFINITY, f64::min)
    };
    let choose = |keeps_core: bool| -> Option<Vec<usize>> {
        let mut best: Option<(f64, Vec<usize>)> = None;
        for counts in shares(n, ask.strings) {
            let r = place(&counts, keeps_core);
            if r.iter().any(|r| *r > most + 1e-6) {
                continue;
            }
            // With a sector for each string, all supply comes from the middle and crosses nothing.
            let whole = if in_sectors(&counts, ask.strings) { 1.0 } else if ask.is_whole(&counts) { WHOLE } else { WHOLE * WHOLE };
            let good = gap(&counts, &r) * whole;
            if best.as_ref().is_none_or(|b| good > b.0 * 1.001) {
                best = Some((good, counts));
            }
        }
        best.map(|b| b.1)
    };
    let said: usize = wanted.iter().sum();
    let counts = match wanted {
        [] => choose(true).or_else(|| choose(false))?,
        [0] => vec![n],
        // Rings that a person numbered, for as many parts as there are now.
        _ if said == n => wanted.to_vec(),
        _ => shared(n, &wanted.iter().map(|w| *w as f64).collect::<Vec<f64>>()),
    };
    let r = place(&counts, true);
    let mut spots = Vec::with_capacity(n);
    let first = |c: usize| {
        // The first gap is at the top. A person may turn it.
        let step = TAU / c as f64;
        (pattern.starts.map_or(PI / 2.0 + step / 2.0, f64::to_radians), step)
    };
    let spot = |radius: f64, angle: f64, runs_back: bool| {
        let way = angle.to_degrees() + if runs_back { -90.0 } else { 90.0 };
        Spot { at: on_ring(d.middle, radius, angle), way: way.rem_euclid(360.0) }
    };
    if in_sectors(&counts, ask.strings) {
        // Each string has the same sector of all rings: out on the outer one, back on the next. So all of them look the
        // same from the middle, and what drives them can stand there, at the inner end of each.
        let all = ask.strings.len();
        for s in 0..all {
            for (line, (&c, &radius)) in counts.iter().zip(&r).enumerate() {
                let ((first, step), own, runs_back) = (first(c), c / all, line % 2 == 1);
                spots.extend((0..own).map(|k| {
                    let k = s * own + if runs_back { own - 1 - k } else { k };
                    spot(radius, first + step * k as f64, runs_back)
                }));
            }
        }
        return Some(laid(spots, Pattern { kind: Kind::Rings(counts), ..pattern.clone() }));
    }
    // Strings run to and fro, so that two of them begin side by side and need one track for that.
    let mut string = ask.strings.iter().copied().enumerate().flat_map(|(s, n)| (0..n).map(move |k| (s, k, n)));
    for (&c, &radius) in counts.iter().zip(&r) {
        let (first, step) = first(c);
        for k in 0..c {
            let (s, at, long) = string.next()?;
            // Within a string that runs back, its last one comes first on the ring. Only for strings that lie on one
            // ring as a whole.
            let runs_back = s % 2 == 1 && at <= k && k - at + long <= c;
            let k = if runs_back { k - at + (long - 1 - at) } else { k };
            spots.push(spot(radius, first + step * k as f64, runs_back));
        }
    }
    let kind = Kind::Rings(counts);
    Some(laid(spots, Pattern { kind, ..pattern.clone() }))
}

/// Whether each of some equal strings can have the same sector of all rings.
fn in_sectors(counts: &[usize], strings: &[usize]) -> bool {
    let long = strings[0];
    long > 1 && strings.iter().all(|s| *s == long) && counts.iter().all(|c| c.is_multiple_of(strings.len()))
}

/// So many parts shared out by weight, none left over.
pub(crate) fn shared(n: usize, weights: &[f64]) -> Vec<usize> {
    let all: f64 = weights.iter().sum();
    let mut out: Vec<usize> = weights.iter().map(|w| (n as f64 * w / all).floor() as usize).collect();
    let mut by_rest: Vec<usize> = (0..weights.len()).collect();
    let rest = |i: &usize| (n as f64 * weights[*i] / all).fract();
    by_rest.sort_by(|a, b| rest(b).total_cmp(&rest(a)));
    let left = n - out.iter().sum::<usize>();
    by_rest.into_iter().cycle().take(left).for_each(|i| out[i] += 1);
    out.retain(|c| *c > 0);
    out
}

/// Ways to share parts out to rings, the outer one first: by the length of the rings, and by whole strings.
fn shares(n: usize, strings: &[usize]) -> Vec<Vec<usize>> {
    let mut out = vec![vec![n]];
    for k in 2..=MOST_RINGS.min(n) {
        for inner in [0.0, 0.5, 1.0, 1.5, 2.0, 3.0] {
            // Rings at even steps from the middle, the inner one more or less far out.
            let weights: Vec<f64> = (0..k).rev().map(|i| i as f64 + inner + 0.01).collect();
            let counts = shared(n, &weights);
            if counts.windows(2).all(|w| w[0] >= w[1]) {
                out.push(counts);
            }
        }
    }
    let first = strings[0];
    if strings.len() > 1 && strings.iter().all(|s| *s == first) {
        let whole: Vec<Vec<usize>> = parts_of(strings.len(), MOST_RINGS).into_iter().map(|p| p.iter().map(|s| s * first).collect()).collect();
        out.extend(whole);
        // Or each string has as many as all others on each ring.
        out.extend(parts_of(first, MOST_RINGS).into_iter().map(|p| p.iter().map(|s| s * strings.len()).collect()));
    }
    out.sort();
    out.dedup();
    out
}

/// All ways to write a number as a sum that never grows, of at most so many parts. Large numbers only get some.
fn parts_of(n: usize, most: usize) -> Vec<Vec<usize>> {
    fn go(n: usize, top: usize, most: usize, own: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if n == 0 {
            out.push(own.clone());
        }
        if n == 0 || most == 0 || out.len() > 5000 {
            return;
        }
        for k in (n.div_ceil(most)..=top.min(n)).rev() {
            own.push(k);
            go(n - k, k, most - 1, own, out);
            own.pop();
        }
    }
    let mut out = Vec::new();
    go(n, n, most, &mut Vec::new(), &mut out);
    out
}

fn grid(pattern: &Pattern, ask: &Ask, wanted: Option<[usize; 2]>, is_staggered: bool) -> Option<Laid> {
    let b = ask.area.bounds();
    let (from, to) = (mm(b.min), mm(b.max));
    let n = ask.count();
    let (mut wide, mut high) = (to.x - from.x, to.y - from.y);
    let steps = |[c, r]: [usize; 2], [wide, high]: [f64; 2]| pattern.pitch.map_or([wide / c as f64, high / r as f64], |p| {
        // Rows of a staggered grid are nearer to each other, so that all neighbours are equally far.
        [p, if is_staggered { p * 0.75f64.sqrt() } else { p }]
    });
    let next = |size: [usize; 2], room: [f64; 2]| {
        let [x, y] = steps(size, room);
        let along = if size[0] > 1 { x } else { f64::INFINITY };
        let across = if size[1] > 1 { if is_staggered { y.hypot(x / 2.0) } else { y } } else { f64::INFINITY };
        along.min(across)
    };
    let choose = |room: [f64; 2]| Some(match wanted {
        Some([c, r]) if c * r == n => [c, r],
        // For another number of parts the rows stay as long as they are, or as many as they are.
        Some([c, _]) if n.is_multiple_of(c) => [c, n / c],
        Some([_, r]) if n.is_multiple_of(r) => [n / r, r],
        _ => {
            let long = ask.strings[0];
            let is_whole = |[c, r]: [usize; 2]| [c, r].iter().any(|s| long.is_multiple_of(*s) || s.is_multiple_of(long));
            let good = |s: &[usize; 2]| next(*s, room) * if is_whole(*s) { 1.0 } else { WHOLE };
            let all = (1..=n).filter(|c| n.is_multiple_of(*c)).map(|c| [c, n / c]);
            let best = all.max_by(|a, b| good(a).total_cmp(&good(b)))?;
            // A prime number makes one long row, and that is not even at all on a square board.
            let ideal = (room[0] * room[1] / n as f64).sqrt();
            if next(best, room) < 0.5 * ideal && wanted.is_none() && pattern.pitch.is_none() {
                return None;
            }
            best
        }
    });
    let size = choose([wide, high])?;
    let mut ends_low = false;
    if ask.others > 0.0 && pattern.pitch.is_none() {
        // The other parts stand where the strings end, in a lane of their own. The plug has to fit there, too, or the
        // supply would have to go between the lights.
        let order = best_order(ask.strings, size[0], size[1]);
        let is_turned = order.iter().any(|p| [90.0, 270.0].contains(&p.2));
        let place = |k: usize| if is_turned { order[k].1 } else { order[k].0 };
        // Strings that go to and fro end where they began.
        ends_low = ask.strings[0] > 1 && place(ask.strings[0] - 1) <= place(0);
        let (long, short, count) = if is_turned { (&mut high, wide, size[1]) } else { (&mut wide, high, size[0]) };
        let lane = (ask.needs() / MORE.powi(ask.round.min(1) as i32) / short).max(ask.longest + 1.0);
        // There is some room anyway, half as much as between two lights.
        let half = 0.5 / count as f64;
        *long -= if ask.round > 0 { lane } else { ((lane + ask.size[0] / 2.0 - *long * half) / (1.0 - half)).max(0.0) };
        if *long <= 0.0 {
            return None;
        }
    }
    let from = if ends_low { to - Vec2::new(wide, high) } else { from };
    let middle = from + Vec2::new(wide, high).scaled(0.5);
    // Lights that would stand where a screw goes all move inwards a little, the way that takes less.
    let beside = |long: f64, count: usize, size: f64| ask.corner - (long / count as f64 - size) / 2.0;
    let along = if order_is_level(ask.strings, size) { ask.size } else { [ask.size[1], ask.size[0]] };
    let (x, y) = (beside(wide, size[0], along[0]), beside(high, size[1], along[1]));
    if ask.corner > 0.0 && pattern.pitch.is_none() && x > 0.0 && y > 0.0 {
        let less = |long: f64, count: usize, by: f64| long - if count > 1 { 2.0 * by * count as f64 / (count - 1) as f64 } else { f64::INFINITY };
        let (new_wide, new_high) = (less(wide, size[0], x), less(high, size[1], y));
        if new_wide / wide > new_high / high { wide = new_wide } else { high = new_high }
        if wide <= 0.0 || high <= 0.0 {
            return None;
        }
    }
    let [step_x, step_y] = steps(size, [wide, high]);
    let [columns, rows] = size;
    let all = Vec2::new(step_x * columns as f64, step_y * rows as f64);
    let start = middle - all.scaled(0.5);
    let at = |c: usize, r: usize| {
        let shift = if !is_staggered || rows == 1 { 0.0 } else if r % 2 == 0 { -0.25 } else { 0.25 };
        start + Vec2::new((c as f64 + 0.5 + shift) * step_x, (r as f64 + 0.5) * step_y)
    };
    let spots = best_order(ask.strings, columns, rows).into_iter().map(|(c, r, way)| Spot { at: at(c, r), way }).collect();
    let kind = if wanted.is_some() && rows.min(columns) == 1 && pattern.kind == Kind::Row { Kind::Row } else { Kind::Grid { size: Some(size), is_staggered } };
    Some(laid(spots, Pattern { kind, ..pattern.clone() }))
}

/// Whether strings run along the rows.
fn order_is_level(strings: &[usize], [columns, rows]: [usize; 2]) -> bool {
    best_order(strings, columns, rows).iter().all(|p| [0.0, 180.0].contains(&p.2))
}

/// The way of all strings through the columns and rows, with the direction at each place. Each string is as short as
/// it can be, and where there is a choice all begin at the same side of the board.
fn best_order(strings: &[usize], columns: usize, rows: usize) -> Vec<(usize, usize, f64)> {
    let along = order(strings, columns, rows, false);
    let down = order(strings, columns, rows, true);
    let cost = |o: &[(usize, usize, f64)]| {
        let (mut sum, mut i) = (0.0, 0);
        for s in strings {
            let own = &o[i..i + s];
            sum += own.windows(2).map(|w| {
                let (x, y) = (w[0].0.abs_diff(w[1].0) as f64, w[0].1.abs_diff(w[1].1) as f64);
                x.hypot(y)
            }).sum::<f64>();
            i += s;
        }
        sum
    };
    if cost(&down) < cost(&along) - 1e-9 || (cost(&down) - cost(&along)).abs() < 1e-9 && rows > columns { down } else { along }
}

fn order(strings: &[usize], columns: usize, rows: usize, is_turned: bool) -> Vec<(usize, usize, f64)> {
    let (long, lines) = if is_turned { (rows, columns) } else { (columns, rows) };
    let first = strings[0];
    // Each string may begin a line of its own at the same side. Otherwise one line runs back after the other.
    let is_equal = strings.iter().all(|s| *s == first);
    let own_lines = (is_equal && first.is_multiple_of(long)).then_some(first / long);
    let shares_line = is_equal && first > 1 && long.is_multiple_of(first);
    let mut out = Vec::with_capacity(long * lines);
    for line in 0..lines {
        let runs_back = match own_lines {
            Some(n) => line % n % 2 == 1,
            None if shares_line => false,
            None => line % 2 == 1,
        };
        for k in 0..long {
            let k = if runs_back { long - 1 - k } else { k };
            let way = match (is_turned, runs_back) {
                (false, false) => 0.0,
                (false, true) => 180.0,
                (true, false) => 270.0,
                (true, true) => 90.0,
            };
            out.push(if is_turned { (line, k, way) } else { (k, line, way) });
        }
    }
    out
}

/// One after the other along a line that runs inside of the edge.
fn edge(pattern: &Pattern, ask: &Ask, inset: Option<f64>) -> Option<Laid> {
    let n = ask.count();
    let least = ask.margin + ask.size[1] / 2.0;
    let far = inset.unwrap_or_else(|| {
        // Not at the very edge, but no nearer to the middle than a fifth of the board.
        let b = ask.area.bounds();
        let short = b.size().0.min(b.size().1) as f64 / f64::from(MM);
        least.max(0.08 * short)
    });
    let mut inner = PolySet::from(ask.area.polygons.first()?.outline.clone());
    inner.inflate(-(far * f64::from(MM)) as i32, Corners::RoundAll, 5_000);
    let ring: Vec<Vec2> = inner.polygons.iter().map(|p| &p.outline).max_by(|a, b| ring_area(a).abs().total_cmp(&ring_area(b).abs()))?.iter().map(|p| mm(*p)).collect();
    let all: f64 = (0..ring.len()).map(|i| (ring[(i + 1) % ring.len()] - ring[i]).length()).sum();
    // It begins in the middle of the upper side, with a gap there.
    let top = ring.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let middle = (mm(ask.area.bounds().min).x + mm(ask.area.bounds().max).x) / 2.0;
    let mut start = 0.0;
    let (mut gone, mut nearest) = (0.0, f64::INFINITY);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let long = (b - a).length();
        if long > 0.0 {
            let t = ((Vec2::new(middle, top) - a).dot(b - a) / (long * long)).clamp(0.0, 1.0);
            let away = (a + (b - a).scaled(t) - Vec2::new(middle, top)).length();
            if away < nearest - 1e-9 {
                (nearest, start) = (away, gone + t * long);
            }
        }
        gone += long;
    }
    let step = pattern.pitch.filter(|p| p * n as f64 <= all).unwrap_or(all / n as f64);
    let at = |along: f64| -> Spot {
        let mut left = along.rem_euclid(all);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let long = (b - a).length();
            if left <= long && long > 0.0 {
                return Spot { at: a + (b - a).scaled(left / long), way: angle_of(b - a) };
            }
            left -= long;
        }
        Spot { at: ring[0], way: 0.0 }
    };
    let spots = (0..n).map(|k| at(start + step * (k as f64 + 0.5))).collect();
    Some(laid(spots, Pattern { kind: Kind::Edge(Some(far)), ..pattern.clone() }))
}

/// Each part goes to the middle of its own share of the board until nothing moves any more (Lloyd's way). Works for
/// any shape and any number.
fn even(pattern: &Pattern, ask: &Ask) -> Option<Laid> {
    let n = ask.count();
    let mut inner = ask.area.clone();
    let least = ask.margin + ask.size[0].hypot(ask.size[1]) / 2.0;
    inner.inflate(-(least * f64::from(MM)) as i32, Corners::RoundAll, 10_000);
    let b = ask.area.bounds();
    let (from, to) = (mm(b.min), mm(b.max));
    let cells = (400.0 * n as f64).clamp(4_000.0, 60_000.0);
    let step = ((to.x - from.x) * (to.y - from.y) / cells).sqrt();
    let mut dots = Vec::new();
    let mut y = from.y + step / 2.0;
    while y < to.y {
        let mut x = from.x + step / 2.0;
        while x < to.x {
            let p = Vec2::new(x, y);
            if ask.area.contains(p.scaled(f64::from(MM)).round()) {
                dots.push(p);
            }
            x += step;
        }
        y += step;
    }
    if dots.len() < n {
        return None;
    }
    // Rows that run to and fro are a good start.
    let row = (dots.len() as f64 / n as f64).sqrt();
    let line = |p: &Vec2| ((p.y - from.y) / step / row) as i64;
    dots.sort_by(|a, b| {
        let (la, lb) = (line(a), line(b));
        la.cmp(&lb).then(if la % 2 == 0 { a.x.total_cmp(&b.x) } else { b.x.total_cmp(&a.x) }).then(a.y.total_cmp(&b.y))
    });
    let mut at: Vec<Vec2> = (0..n).map(|i| dots[(i * dots.len() + dots.len() / 2) / n]).collect();
    for _ in 0..200 {
        let mut sums = vec![(Vec2::default(), 0.0); n];
        for d in &dots {
            let i = (0..n).min_by(|&a, &b| (at[a] - *d).length().total_cmp(&(at[b] - *d).length())).unwrap_or(0);
            sums[i] = (sums[i].0 + *d, sums[i].1 + 1.0);
        }
        let mut moved: f64 = 0.0;
        for (p, (sum, count)) in at.iter_mut().zip(&sums).filter(|(_, s)| s.1 > 0.0) {
            let to = sum.scaled(1.0 / count);
            moved = moved.max((to - *p).length());
            *p = to;
        }
        if moved < 0.01 {
            break;
        }
    }
    let is_free = |p: &Vec2| inner.contains(p.scaled(f64::from(MM)).round());
    for p in &mut at {
        if !is_free(p) {
            *p = *dots.iter().filter(|d| is_free(d)).min_by(|a, b| (**a - *p).length().total_cmp(&(**b - *p).length()))?;
        }
    }
    let at = shortest(at, ask.strings);
    let mut spots = Vec::with_capacity(n);
    let mut i = 0;
    for &s in ask.strings {
        for k in 0..s {
            let (a, b) = (at[i + k.saturating_sub(1)], at[i + (k + 1).min(s - 1)]);
            let way = if s == 1 { 0.0 } else { angle_of(b - a) };
            spots.push(Spot { at: at[i + k], way });
        }
        i += s;
    }
    Some(laid(spots, Pattern { kind: Kind::Even, ..pattern.clone() }))
}

/// Puts places into an order in which all strings are short, and so don't cross themselves or each other.
fn shortest(mut at: Vec<Vec2>, strings: &[usize]) -> Vec<Vec2> {
    let n = at.len();
    let mut ends = vec![false; n];
    let mut i = 0;
    for s in strings {
        i += s;
        ends[i - 1] = true;
    }
    let long = |at: &[Vec2], i: usize| if i + 1 >= n || ends[i] { 0.0 } else { (at[i + 1] - at[i]).length() };
    let around = |at: &[Vec2], a: usize, b: usize| (a.saturating_sub(1)..=b.min(n - 1)).map(|i| long(at, i)).sum::<f64>();
    for _ in 0..200 {
        let mut is_better = false;
        for a in 0..n {
            for b in a + 1..n {
                // Turn a piece round, which takes a crossing out.
                let old = around(&at, a, b);
                at[a..=b].reverse();
                if around(&at, a, b) < old - 1e-9 {
                    is_better = true;
                } else {
                    at[a..=b].reverse();
                }
                // Or two change their places.
                let sum = |at: &[Vec2]| {
                    let mut all = vec![a.saturating_sub(1), a, b - 1, b];
                    all.sort_unstable();
                    all.dedup();
                    all.into_iter().map(|i| long(at, i)).sum::<f64>()
                };
                let old = sum(&at);
                at.swap(a, b);
                if sum(&at) < old - 1e-9 { is_better = true } else { at.swap(a, b) }
                // Or one goes over to the other place, and those between move up.
                let old = around(&at, a, b);
                at[a..=b].rotate_left(1);
                if around(&at, a, b) < old - 1e-9 { is_better = true } else { at[a..=b].rotate_right(1) }
                let old = around(&at, a, b);
                at[a..=b].rotate_right(1);
                if around(&at, a, b) < old - 1e-9 { is_better = true } else { at[a..=b].rotate_left(1) }
            }
        }
        if !is_better {
            break;
        }
    }
    at
}

/// The pairs of steps from one part to the next that cross each other.
pub fn crossings(spots: &[Spot], strings: &[usize]) -> usize {
    let mut steps = Vec::new();
    let mut i = 0;
    for &s in strings {
        steps.extend((i..i + s - 1).map(|k| (k, [spots[k].at, spots[k + 1].at])));
        i += s;
    }
    let side = |a: Vec2, b: Vec2, p: Vec2| (b - a).cross(p - a);
    let cross = |[a, b]: [Vec2; 2], [c, d]: [Vec2; 2]| side(a, b, c) * side(a, b, d) < -1e-9 && side(c, d, a) * side(c, d, b) < -1e-9;
    let mut found = 0;
    for (k, a) in steps.iter().enumerate() {
        found += steps[k + 1..].iter().filter(|b| b.0 != a.0 + 1 && cross(a.1, b.1)).count();
    }
    found
}

/// A new board for a pattern: its width and height, or its diameter twice if it is round. `pitch` is how far the
/// parts are to be apart if the pattern doesn't say it.
pub fn size(pattern: &Pattern, ask: &Ask, is_round: bool, pitch: f64) -> [f64; 2] {
    let n = ask.count() as f64;
    let pitch = pattern.pitch.unwrap_or(pitch);
    let whole = |v: f64| (v - 1e-6).ceil();
    let long = |k: usize| (k as f64 * pitch).max(ask.size[0] + 2.0 * ask.margin);
    if is_round {
        let area = n * pitch * pitch + ask.needs();
        let across = (2.0 * (area / PI).sqrt()).max(pattern.across.unwrap_or(0.0) + ask.size[1] + 2.0 * ask.margin + 2.0);
        return [whole(across); 2];
    }
    let row = |k: usize| {
        let wide = whole(long(k));
        // Other parts stand between the LEDs, or beside them where these are close.
        let gaps = wide - k as f64 * ask.size[0];
        let beside = if ask.others == 0.0 { 0.0 } else { (ask.needs() / wide).max(if gaps / (k as f64) < ask.longest + 1.0 { 2.0 * (ask.longest + 0.5) } else { ask.longest }) };
        [wide, whole((ask.size[1] + 2.0 * ask.margin).max(beside).max(4.0))]
    };
    match &pattern.kind {
        Kind::Row => row(ask.count()),
        Kind::Grid { size: Some([c, r]), .. } if c * r == ask.count() => [whole(long(*c)), whole(long(*r))],
        _ => {
            let all = ask.count();
            let long_side = |c: &usize| (c.max(&(all / c))).abs_diff(*c.min(&(all / c)));
            let columns = (1..=all).filter(|c| all.is_multiple_of(*c)).min_by_key(long_side).unwrap_or(all);
            let (c, r) = (columns.max(all / columns), columns.min(all / columns));
            if c > 3 * r {
                // No grid for this number, so a square board and even shares.
                let side = whole((n * pitch * pitch + ask.needs()).sqrt());
                return [side; 2];
            }
            let extra = (ask.needs() - 0.3 * n * pitch * pitch).max(0.0);
            let (w, h) = (long(c), long(r));
            let more = ((w * h + extra) / (w * h)).sqrt();
            [whole(w * more), whole(h * more)]
        }
    }
}

/// A round line as the board has it, for tests and for new boards.
pub fn circle(middle: Vec2, radius: f64) -> Ring {
    (0..180).map(|i| {
        let p = on_ring(middle, radius, TAU * f64::from(i) / 180.0).scaled(f64::from(MM)).round();
        pt(p.x, p.y)
    }).collect()
}
