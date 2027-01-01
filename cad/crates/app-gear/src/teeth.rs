//! Counting teeth: a line that goes up and down again and again at the same distance.

/// Teeth all around an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teeth {
    /// How many go on a full circle, also where some are left out.
    pub n: f64,
    /// The middle of one of them, in degrees.
    pub at: f64,
    /// From the axis to the ground between them and to their tips.
    pub root: f64,
    pub tip: f64,
}
/// Teeth along a straight line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row { /** From one to the next, in mm. */ pub pitch: f64, /** The middle of one of them. */ pub at: f64, pub root: f64, pub tip: f64 }

/// The heights at which teeth are looked for, the middle first. More than one, for a rim or a hub may reach further than they do.
const LEVELS: [f64; 9] = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.1, 0.9];

fn reach(v: &[f64]) -> Option<(f64, f64)> { let s = v.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(*v), s.1.max(*v))); (s.0 < s.1).then_some(s) }
/// Where the line goes up through a level and comes down again: the middles in between, by place in the list. `ring`: it closes.
fn bumps(v: &[f64], level: f64, slack: f64, ring: bool) -> Vec<f64> {
    let n = v.len();
    let is = |i: usize| { let x = v[i % n]; if x.is_finite() { x } else { f64::NEG_INFINITY } };
    // from somewhere below
    let Some(start) = (0..n).find(|i| is(*i) < level - slack) else { return vec![] };
    if !ring && start > 0 { return bumps(&v[start..], level, slack, false).into_iter().map(|x| x + start as f64).collect(); }
    let (mut out, mut up, mut high) = (vec![], None, false);
    for i in start..if ring { start + n } else { n - 1 } {
        let (a, b) = (is(i), is(i + 1));
        let cross = |a: f64, b: f64| i as f64 + if a.is_finite() && b.is_finite() { ((level - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
        if a < level && b >= level && up.is_none() { up = Some(cross(a, b)); high = false; }
        if b > level + slack { high = true; }
        if a >= level && b < level && let Some(u) = up { if high { out.push((u + cross(a, b)) / 2.0); } up = None; }
    }
    out
}
/// How well places repeat with a step: 1 for exactly. And where.
fn beat(at: &[f64], step: f64) -> (f64, f64) {
    let t = std::f64::consts::TAU / step;
    let (s, c) = at.iter().fold((0.0, 0.0), |(s, c), x| { let (a, b) = (x * t).sin_cos(); (s + a, c + b) });
    (s.hypot(c) / at.len() as f64, s.atan2(c) / t)
}
fn middle(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

/// Teeth of a wheel from how far it reaches all around, or of a ring from where it begins, then `inside`. `least`: how many there have to be.
pub fn around(far: &[f64], inside: bool, least: usize) -> Option<Teeth> {
    let v: Vec<f64> = if inside { far.iter().map(|r| -r).collect() } else { far.to_vec() };
    let (lo, hi) = reach(&v)?;
    let deg = 360.0 / v.len() as f64;
    for l in LEVELS {
        let b = bumps(&v, lo + (hi - lo) * l, (hi - lo) * 0.04, true);
        if b.len() < least { continue; }
        let gaps = |n: usize| middle((0..n).map(|i| if i + 1 < n { b[i + 1] - b[i] } else { b[0] + v.len() as f64 - b[i] }).collect());
        // all around, or a wheel that has teeth only on a part of it
        let part = (v.len() as f64 / gaps(b.len())).round();
        for n in [b.len() as f64, part] {
            if n < b.len() as f64 || n > v.len() as f64 / 8.0 { continue; }
            let (fit, at) = beat(&b, v.len() as f64 / n);
            if fit < 0.985 { continue; }
            // how high these teeth are where they are: from the ground between them
            let depth = (hi - lo) / hi.abs().max(lo.abs());
            // a hexagon has six corners, but no teeth
            if least > 3 && depth < 1.0 / (n + 1.0) { continue; }
            return Some(Teeth { n, at: at * deg, root: lo.abs(), tip: hi.abs() });
        }
    }
    None
}
/// Teeth along a line, from how high it stands at places `step` mm apart.
pub fn along(high: &[f64], step: f64) -> Option<Row> {
    let (lo, hi) = reach(high)?;
    if hi - lo < 0.05 { return None; }
    for l in LEVELS {
        let b = bumps(high, lo + (hi - lo) * l, (hi - lo) * 0.04, false);
        if b.len() < 3 { continue; }
        let mut pitch = middle(b.windows(2).map(|w| w[1] - w[0]).collect());
        // the best straight line through them, each with its number
        let mut at = b[0];
        for _ in 0..3 {
            let n: Vec<f64> = b.iter().map(|x| ((x - at) / pitch).round()).collect();
            let m = b.len() as f64;
            let (mn, mb) = (n.iter().sum::<f64>() / m, b.iter().sum::<f64>() / m);
            let q = n.iter().map(|n| (n - mn).powi(2)).sum::<f64>();
            if q < 0.5 { return None; }
            pitch = n.iter().zip(&b).map(|(n, b)| (n - mn) * (b - mb)).sum::<f64>() / q;
            at = mb - mn * pitch;
        }
        if !(pitch > 4.0) || beat(&b.iter().map(|x| x - at).collect::<Vec<_>>(), pitch).0 < 0.985 { continue; }
        return Some(Row { pitch: pitch * step, at: at * step, root: lo, tip: hi });
    }
    None
}
