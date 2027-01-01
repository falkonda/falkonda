//! How much a board bends below its parts when its screws are shaken, or hit the ground.

use super::plate::{G, Mode, Plate};
use std::f64::consts::PI;

/// What the screws do.
#[derive(Clone, PartialEq, Debug)]
pub enum Shake {
    /// To and fro so often a second, with this many g at its most.
    Sine { hertz: f64, g: f64 },
    /// All at once: g² per Hz at some frequencies, and straight lines between them on paper with two logarithmic axes.
    Random(Vec<(f64, f64)>),
}

/// How much there is at a frequency, in g² per Hz.
pub fn density(points: &[(f64, f64)], hertz: f64) -> f64 {
    let is_in = |w: &&[(f64, f64)]| w[0].0 <= hertz && hertz <= w[1].0;
    let Some([a, b]) = points.windows(2).find(is_in).and_then(|w| w.first_chunk()) else { return 0.0 };
    if a.1 <= 0.0 || b.1 <= 0.0 || a.0 == b.0 {
        return 0.0;
    }
    a.1 * (hertz / a.0).powf((b.1 / a.1).ln() / (b.0 / a.0).ln())
}

/// All of it together, in g.
pub fn strength(points: &[(f64, f64)]) -> f64 {
    let many = 4000;
    let (Some(a), Some(b)) = (points.first(), points.last()) else { return 0.0 };
    let at = |i: usize| a.0 * (b.0 / a.0).powf(i as f64 / many as f64);
    (0..many).map(|i| (at(i + 1) - at(i)) * density(points, (at(i) * at(i + 1)).sqrt())).sum::<f64>().sqrt()
}

/// How often a second a place bends, and how much its surface is stretched, as a part of 1: at the most with a sine,
/// three times the mean with all at once.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Swing {
    pub hertz: f64,
    pub stretch: f64,
}

/// What each mode stretches there, in one direction.
pub fn each(plate: &Plate, rectangle: usize, along: f64) -> Vec<f64> {
    let half = plate.stuff.thick * 1e-3 / 2.0;
    plate.modes.iter().map(|m| super::plate::stretch(plate.bend(m, rectangle), half, Some(along))).collect()
}

fn round(hertz: f64) -> f64 {
    2.0 * PI * hertz
}

/// `each` is what each mode stretches, and `rings` how many times a board at rest is outdone where it swings by itself.
pub fn swing(modes: &[Mode], each: &[f64], shake: &Shake, rings: &dyn Fn(f64) -> f64) -> Swing {
    match shake {
        Shake::Sine { hertz, g } => {
            let w = round(*hertz);
            let sum = modes.iter().zip(each).fold([0.0; 2], |[re, im], (m, s)| {
                let own = round(m.hertz);
                let (a, b) = (own * own - w * w, own * w / rings(m.hertz));
                let by = s * m.taken * g * G / (a * a + b * b);
                [re + by * a, im - by * b]
            });
            Swing { hertz: *hertz, stretch: sum[0].hypot(sum[1]) }
        }
        Shake::Random(points) => {
            // After Miles, each mode by itself.
            let of = |(m, s): (&Mode, &f64)| {
                let by = s * m.taken * G / round(m.hertz).powi(2);
                by * by * PI / 2.0 * m.hertz * rings(m.hertz) * density(points, m.hertz)
            };
            let all: f64 = modes.iter().zip(each).map(of).sum();
            let quick: f64 = modes.iter().zip(each).map(|p| of(p) * p.0.hertz.powi(2)).sum();
            Swing { hertz: if all > 0.0 { (quick / all).sqrt() } else { 0.0 }, stretch: 3.0 * all.sqrt() }
        }
    }
}

/// How each mode follows a hit: half a sine of `g` at its most, `ms` long. For each moment, by how much it is moved for a
/// `taken` of 1.
pub fn hit(modes: &[Mode], g: f64, ms: f64, rings: &dyn Fn(f64) -> f64) -> Vec<Vec<f64>> {
    let long = ms * 1e-3;
    let slowest = modes.iter().map(|m| m.hertz).fold(f64::INFINITY, f64::min).max(5.0);
    let quickest = modes.iter().map(|m| m.hertz).fold(0.0, f64::max);
    let step = (long / 40.0).min(1.0 / quickest.max(1.0) / 24.0);
    let many = (((long + 1.5 / slowest) / step) as usize).min(40_000);
    modes.iter().map(|m| {
        let w = round(m.hertz);
        let damp = 1.0 / (2.0 * rings(m.hertz));
        let (mut x, mut v) = (0.0, 0.0);
        (0..many).map(|i| {
            let t = (i as f64 + 0.5) * step;
            let push = if t < long { -g * G * (PI * t / long).sin() } else { 0.0 };
            // Half a step at a time, so that nothing is gained or lost.
            let a = push - 2.0 * damp * w * v - w * w * x;
            v += a * step;
            x += v * step;
            x
        }).collect()
    }).collect()
}

/// The most that a place is stretched by a hit.
pub fn hardest(modes: &[Mode], each: &[f64], moved: &[Vec<f64>]) -> f64 {
    let many = moved.first().map_or(0, Vec::len);
    let by: Vec<f64> = modes.iter().zip(each).map(|(m, s)| m.taken * s).collect();
    (0..many).map(|i| moved.iter().zip(&by).map(|(m, b)| m[i] * b).sum::<f64>().abs()).fold(0.0, f64::max)
}
