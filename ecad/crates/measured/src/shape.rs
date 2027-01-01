//! What a person reads off an oscilloscope: how high, how low, how fast, how often.

use crate::curve::Curve;

/// Pieces of the height in which values are counted.
const BINS: usize = 200;
/// Edges that are looked at.
const EDGES: usize = 2_000;
/// Between these parts of its height an edge is timed, as is usual.
const LOW: f64 = 0.1;
const HIGH: f64 = 0.9;
/// Where it counts as an edge.
const DOWN: f64 = 0.35;
const UP: f64 = 0.65;
/// How much a turn may differ from the others in something that repeats.
const REGULAR: f64 = 0.03;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shape {
    /// The height at which it stays when it is low and high.
    pub low: f64,
    pub high: f64,
    /// The furthest that it goes.
    pub least: f64,
    pub most: f64,
    pub mean: f64,
    /// Seconds from 10 % to 90 %, and back. The middle one of all edges.
    pub rise: Option<f64>,
    pub fall: Option<f64>,
    /// When it goes through its middle, and whether upwards.
    pub edges: Vec<(f64, bool)>,
    /// How often a second, and the part of the time in which it is high. Only if it repeats evenly.
    pub beat: Option<(f64, f64)>,
}

fn middle(mut all: Vec<f64>) -> Option<f64> {
    if all.is_empty() {
        return None;
    }
    let at = all.len() / 2;
    Some(*all.select_nth_unstable_by(at, f64::total_cmp).1)
}

impl Shape {
    /// Looks at a part of a curve.
    pub fn of(curve: &Curve, from: f64, to: f64) -> Shape {
        let part = curve.cut(from, to);
        if part.is_empty() {
            return Shape::default();
        }
        let values: Vec<f64> = part.values.iter().map(|v| f64::from(*v)).collect();
        let (least, most) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, v| (r.0.min(*v), r.1.max(*v)));
        let (from, to) = (from.max(part.time(0)), to.min(part.time(part.len() - 1)));
        let mean = if to > from { part.means(from, to - from, 1)[0] } else { values[0] };
        let mut shape = Shape { low: least, high: most, least, most, mean, ..Shape::default() };
        if most <= least {
            return shape;
        }
        // Where it stays the longest, below and above the middle.
        let mut stays = [0.0; BINS];
        let even = part.means(from, (to - from) / 65536.0, if to > from { 65536 } else { 0 });
        let bin = |v: f64| (((v - least) / (most - least) * BINS as f64) as usize).min(BINS - 1);
        even.iter().for_each(|v| stays[bin(*v)] += 1.0);
        let top = |bins: std::ops::Range<usize>| {
            let smooth = |i: usize| stays[i.saturating_sub(2)..(i + 3).min(BINS)].iter().sum::<f64>();
            let best = bins.clone().fold(bins.start, |b, i| if smooth(i) > smooth(b) { i } else { b });
            let near = best.saturating_sub(3)..(best + 4).min(BINS);
            let (sum, count) = near.fold((0.0, 0.0), |(s, n), i| (s + stays[i] * (i as f64 + 0.5), n + stays[i]));
            (count > 0.02 * even.len() as f64).then(|| least + sum / f64::max(count, 1.0) / BINS as f64 * (most - least))
        };
        shape.low = top(0..BINS * 2 / 5).unwrap_or(least);
        shape.high = top(BINS * 3 / 5..BINS).unwrap_or(most);
        let height = shape.high - shape.low;
        let level = |p: f64| shape.low + p * height;
        // Edges, with some way between up and down so that noise makes none.
        let mut is_high = values[0] > level(0.5);
        let mut from_low = 0;
        let (mut rises, mut falls) = (Vec::new(), Vec::new());
        let cross = |i: usize, v: f64| {
            // Where the way to the point `i` goes through this height.
            if i == 0 || part.holds {
                return part.time(i);
            }
            let (a, b) = (values[i - 1], values[i]);
            let share = if a == b { 1.0 } else { ((v - a) / (b - a)).clamp(0.0, 1.0) };
            part.time(i - 1) + share * (part.time(i) - part.time(i - 1))
        };
        for i in 1..values.len() {
            let v = values[i];
            let is_new = if is_high { v < level(DOWN) } else { v > level(UP) };
            if !is_new {
                continue;
            }
            is_high = !is_high;
            let is_past = |v: f64, p: f64| if is_high { v >= level(p) } else { v <= level(1.0 - p) };
            let half = (from_low..=i).rev().find(|k| *k == 0 || !is_past(values[k - 1], 0.5)).unwrap_or(i);
            shape.edges.push((cross(half, level(0.5)), is_high));
            if rises.len() + falls.len() < EDGES && !part.holds {
                // Back to where it left, and on to where it comes to rest.
                let begin = (1..=half).rev().take_while(|k| *k >= from_low.max(1)).find(|k| !is_past(values[k - 1], LOW));
                let end = (i..values.len()).take_while(|k| is_past(values[*k], 0.5)).find(|k| is_past(values[*k], HIGH));
                if let (Some(a), Some(b)) = (begin, end) {
                    let p = |p: f64| level(if is_high { p } else { 1.0 - p });
                    let time = cross(b, p(HIGH)) - cross(a, p(LOW));
                    if is_high { rises.push(time) } else { falls.push(time) }
                }
            }
            from_low = i;
        }
        (shape.rise, shape.fall) = (middle(rises), middle(falls));
        let ups: Vec<f64> = shape.edges.iter().filter(|e| e.1).map(|e| e.0).collect();
        if ups.len() > 2 {
            let turn = (ups[ups.len() - 1] - ups[0]) / (ups.len() - 1) as f64;
            if ups.windows(2).all(|w| ((w[1] - w[0]) / turn - 1.0).abs() < REGULAR) {
                let highs = shape.edges.windows(2).filter(|e| e[0].1 && e[1].0 <= ups[ups.len() - 1]);
                let high: f64 = highs.map(|e| e[1].0 - e[0].0).sum();
                shape.beat = Some((1.0 / turn, high / (ups[ups.len() - 1] - ups[0])));
            }
        }
        shape
    }

    pub fn height(&self) -> f64 {
        self.high - self.low
    }

    /// How far it goes beyond its height, as a part of it.
    pub fn over(&self) -> f64 {
        if self.height() > 0.0 { (self.most - self.high) / self.height() } else { 0.0 }
    }
}
