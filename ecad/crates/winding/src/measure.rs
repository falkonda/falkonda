//! What a coil does: inductance, losses, its own resonance and how warm it gets.

use crate::{Coil, draw};
use ecad_fields::{Turns, WARMER};
use ecad_sim::Complex;
use std::f64::consts::PI;

/// What it is used for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Work {
    pub hertz: f64,
    /// Steady current, and alternating current at that frequency. Both as what warms.
    pub amps: f64,
    pub alternating: f64,
    /// Of the air around it.
    pub ambient: f64,
}

impl Default for Work {
    fn default() -> Work {
        Work { hertz: 100e3, amps: 0.0, alternating: 0.0, ambient: 25.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Values {
    pub henries: f64,
    /// At 20 °C: for steady current, and at the frequency it is used at.
    pub ohms: f64,
    pub ohms_there: f64,
    pub quality: f64,
    /// Where it stops being a coil, in hertz.
    pub resonance: f64,
    /// As one capacitor across it that gives this resonance.
    pub farads: f64,
    /// Lost in it once it is warm, in watts.
    pub watts: f64,
    /// Warmer than the air, in degrees. Beyond [`Values::HOTTEST`] it is not worked out any further.
    pub warmer: f64,
}

const COPPER: f64 = 1.724e-5;
const EMPTY: f64 = 8.854e-15;
/// What a bare board of 1.6 mm carries sideways, in watts for each degree: 0.4 W/mK in the glass.
const SPREAD: f64 = 0.4e-3 * 1.6;
/// Copper inside the hole, in millimetres.
const PLATING: f64 = 0.02;

impl Values {
    pub const HOTTEST: f64 = 200.0;
}

impl Coil {
    /// `None` if there is no room for so many turns.
    pub fn values(&self, work: Work) -> Option<Values> {
        self.worked_out(work, false)
    }

    /// The same within a few percent, for comparing many and for a coil that is being dragged.
    pub fn quick_values(&self, work: Work) -> Option<Values> {
        self.worked_out(work, true)
    }

    fn worked_out(&self, work: Work, quick: bool) -> Option<Values> {
        let drawing = draw(self)?;
        let turns = Turns { quick, ..self.windings()? };
        let ohms = turns.impedance(work.hertz);
        let (branches, groups) = self.branches(0, 0);
        let sum = joined(&ohms, &branches, &groups).iter().flatten().fold(Complex::from(0.0), |s, &v| s + v);
        let whirl = 2.0 * PI * work.hertz;
        let steady = self.steady(&turns);
        let thinnest = self.layers.iter().flatten().chain(&self.bridge).map(|&l| self.stack.thickness[l]).fold(f64::MAX, f64::min);
        let leads = COPPER * drawing.extra / thinnest;
        let between = drawing.holes.iter().filter(|h| h.pad.is_none()).count() as f64;
        let deep = self.stack.heights.iter().fold(0.0f64, |m, h| m.max(*h));
        let holes = between * COPPER * deep / (PI * PLATING * (self.hole[1] - PLATING).max(PLATING));
        let (ohms_dc, ohms_there) = (steady + leads + holes, sum.re + leads + holes);
        let henries = sum.im / whirl;
        // Layers side by side swing as one, with the mean of their fields.
        let n = self.turns;
        let fields: Vec<Vec<f64>> = (0..self.all_turns())
            .map(|a| {
                let to = |b: usize| {
                    let pairs: Vec<f64> = (0..groups.len()).filter(|&g| groups[g] == a / n).flat_map(|g| (0..groups.len()).filter(|&h| groups[h] == b / n).map(move |h| (g, h))).map(|(g, h)| ohms[g * n + a % n][h * n + b % n].im).collect();
                    pairs.iter().sum::<f64>() / pairs.len() as f64 / whirl
                };
                (0..self.all_turns()).map(to).collect()
            })
            .collect();
        let resonance = resonance(&fields, &capacitors(&turns, self), &around(&turns, self));
        let lost = |warm: f64| {
            let more = 1.0 + WARMER * (work.ambient + warm - 20.0);
            // Where the current crowds together warm copper lets it spread, so that part grows with the root only.
            work.amps.powi(2) * ohms_dc * more + work.alternating.powi(2) * (ohms_dc * more + (ohms_there - ohms_dc).max(0.0) * more.sqrt())
        };
        let warmer = self.warmth(lost);
        Some(Values {
            henries,
            ohms: ohms_dc,
            ohms_there,
            quality: whirl * henries / ohms_there,
            resonance,
            farads: 1.0 / ((2.0 * PI * resonance).powi(2) * henries),
            watts: lost(warmer),
            warmer,
        })
    }

    /// Ohms of the turns alone for a steady current, at 20 °C. Takes next to no time.
    pub fn ohms(&self) -> f64 {
        self.windings().map_or(f64::MAX, |t| self.steady(&t))
    }

    fn steady(&self, turns: &Turns) -> f64 {
        let (branches, groups) = self.branches(0, 0);
        let mut flows = vec![0.0; self.layers.len()];
        for (b, g) in branches.into_iter().zip(groups) {
            flows[g] += 1.0 / turns.turns[b].iter().map(|t| COPPER * t.outline.copper(t.width) / (t.width * t.thickness)).sum::<f64>();
        }
        flows.iter().map(|f| 1.0 / f).sum()
    }

    /// Degrees above the air, if so many watts are lost when it is that much warmer.
    pub(crate) fn warmth(&self, lost: impl Fn(f64) -> f64) -> f64 {
        // Half of each step, as air takes more the warmer it gets.
        (0..80).fold(10.0, |warm, _| 0.5 * (warm + (lost(warm) / self.cooling(warm)).min(Values::HOTTEST)))
    }

    /// Watts for each degree, from both faces of the coil and a rim of bare board around it.
    fn cooling(&self, warm: f64) -> f64 {
        let [a, b] = self.form.size();
        // Air that rises by itself along something this large, and what a dull face radiates at room temperature.
        let air = 1.42 * (warm.max(1.0) / (1e-3 * a.min(b))).powf(0.25) + 5.1 * (1.0 + warm / 196.0);
        let each = 1e-6 * air;
        let reach = (SPREAD / (2.0 * each)).sqrt();
        2.0 * each * (self.form.area() + 2.0 * (a + b) * reach)
    }
}

/// Farads between each two turns that face each other, in one layer or in the next.
fn capacitors(turns: &Turns, coil: &Coil) -> Vec<(usize, usize, f64)> {
    let (n, w, pitch) = (coil.turns, coil.width, coil.pitch());
    // All turns count from the outside here. Layers side by side have the same volts, so they are one.
    let place = |at: usize, t: usize| at * n + if coil.goes_out(at) { n - 1 - t } else { t };
    let length = |t: usize| turns.turns[if coil.goes_out(0) { n - 1 - t } else { t }].outline.length();
    // Two strips side by side, half in the board and half in the air.
    let k = coil.gap / (coil.gap + 2.0 * w);
    let beside = EMPTY * 0.5 * (1.0 + coil.stack.permittivity) * half((1.0 - k * k).sqrt()) / half(k);
    let mut layers: Vec<(f64, f64, usize)> = Vec::new();
    for (at, on) in coil.layers.iter().enumerate() {
        layers.extend(on.iter().map(|&l| (coil.stack.heights[l], coil.stack.thickness[l], at)));
    }
    layers.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut all = Vec::new();
    for (i, &(height, thick, at)) in layers.iter().enumerate() {
        for t in 0..n.saturating_sub(1) {
            let edges = EMPTY * thick / coil.gap;
            all.push((place(at, t), place(at, t + 1), (beside + edges) * 0.5 * (length(t) + length(t + 1))));
        }
        if let Some(&(below, other, b)) = layers.get(i + 1).filter(|l| l.2 != at) {
            let away = (height - below - 0.5 * (thick + other)).max(0.02);
            // The field spreads at the edges, until that of the next turn meets it.
            let wide = (w + 0.9 * away).min(pitch);
            for t in 0..n {
                all.push((place(at, t), place(b, t), EMPTY * coil.stack.permittivity * wide / away * length(t)));
            }
        }
    }
    all
}

/// From ohms between turns to ohms between groups of branches. A branch is a row of turns one after the other, a group
/// is branches side by side.
pub(crate) fn joined(ohms: &[Vec<Complex>], branches: &[std::ops::Range<usize>], groups: &[usize]) -> Vec<Vec<Complex>> {
    let zero = Complex::from(0.0);
    let n = branches.len();
    let sum = |a: &std::ops::Range<usize>, b: &std::ops::Range<usize>| a.clone().fold(zero, |s, i| b.clone().fold(s, |s, j| s + ohms[i][j]));
    let between: Vec<Vec<Complex>> = branches.iter().map(|a| branches.iter().map(|b| sum(a, b)).collect()).collect();
    let count = groups.iter().max().map_or(0, |g| g + 1);
    if count == n {
        return between;
    }
    let flows = inverse(between);
    let mut all = vec![vec![zero; count]; count];
    for i in 0..n {
        for j in 0..n {
            all[groups[i]][groups[j]] += flows[i][j];
        }
    }
    inverse(all)
}

pub(crate) fn inverse(mut a: Vec<Vec<Complex>>) -> Vec<Vec<Complex>> {
    let n = a.len();
    for (i, row) in a.iter_mut().enumerate() {
        row.extend((0..n).map(|j| Complex::from(if i == j { 1.0 } else { 0.0 })));
    }
    for i in 0..n {
        let pivot = a[i][i];
        a[i].iter_mut().for_each(|v| *v = *v / pivot);
        let row = a[i].clone();
        for (_, other) in a.iter_mut().enumerate().filter(|(k, _)| *k != i) {
            let f = other[i];
            other.iter_mut().zip(&row).for_each(|(v, r)| *v -= f * *r);
        }
    }
    a.into_iter().map(|row| row[n..].to_vec()).collect()
}

impl Coil {
    /// The branches of its turns, beginning at this number, and to which group each belongs.
    pub(crate) fn branches(&self, from: usize, group: usize) -> (Vec<std::ops::Range<usize>>, Vec<usize>) {
        let groups: Vec<usize> = self.layers.iter().enumerate().flat_map(|(i, on)| on.iter().map(move |_| group + i)).collect();
        ((0..groups.len()).map(|b| from + b * self.turns..from + (b + 1) * self.turns).collect(), groups)
    }
}

/// Farads from each turn to what stands still: the surroundings, as one end of a coil mostly lies at a supply or ground, and the
/// track below that brings the inner end back.
fn around(turns: &Turns, coil: &Coil) -> Vec<f64> {
    let lengths: Vec<f64> = turns.turns[..coil.turns].iter().map(|t| t.outline.length()).collect();
    // A plate as large as the coil, far from everything.
    let plate = 8.0 * EMPTY * (coil.form.area() / PI).sqrt();
    let all = lengths.iter().sum::<f64>() * coil.layers.len() as f64;
    let crossed = coil.bridge.map_or(0.0, |b| {
        let on = *coil.layers.last().and_then(|l| l.first()).unwrap_or(&0);
        let away = (coil.stack.heights[on] - coil.stack.heights[b]).abs().max(0.02);
        EMPTY * coil.stack.permittivity * (coil.width + 0.9 * away) * (coil.lead() + 0.9 * away) / away
    });
    let (n, last) = (coil.turns, coil.layers.len() - 1);
    (0..coil.all_turns()).map(|i| plate * lengths[i % n] / all + if i / n == last { crossed } else { 0.0 }).collect()
}

/// The first frequency at which the turns and what lies between them swing by themselves, the far end held still.
fn resonance(fields: &[Vec<f64>], between: &[(usize, usize, f64)], around: &[f64]) -> f64 {
    let n = fields.len();
    let mut shape = vec![1.0; n + 1];
    shape[n] = 0.0;
    let mut slow = 0.0;
    for _ in 0..200 {
        // Charge that flows from each turn to others, for these volts at the places between the turns.
        let volts: Vec<f64> = (0..n).map(|k| 0.5 * (shape[k] + shape[k + 1])).collect();
        let mut flow = vec![0.0; n + 1];
        for &(i, j, farads) in between {
            let moved = 0.5 * farads * (volts[i] - volts[j]);
            flow[i] += moved;
            flow[i + 1] += moved;
            flow[j] -= moved;
            flow[j + 1] -= moved;
        }
        for (i, farads) in around.iter().enumerate() {
            let moved = 0.5 * farads * volts[i];
            flow[i] += moved;
            flow[i + 1] += moved;
        }
        let mut so_far = 0.0;
        let amps: Vec<f64> = flow[..n].iter().map(|f| { so_far += f; so_far }).collect();
        let push: Vec<f64> = fields.iter().map(|row| row.iter().zip(&amps).map(|(l, a)| l * a).sum()).collect();
        let mut next = vec![0.0; n + 1];
        (0..n).rev().for_each(|k| next[k] = next[k + 1] + push[k]);
        let most = next.iter().fold(0.0f64, |m, v| if v.abs() > m.abs() { *v } else { m });
        if most == 0.0 {
            return f64::INFINITY;
        }
        let before = std::mem::replace(&mut slow, most.abs());
        shape = next.iter().map(|v| v / most).collect();
        if (slow / before - 1.0).abs() < 1e-7 {
            break;
        }
    }
    1.0 / (2.0 * PI * slow.sqrt())
}

/// The complete elliptic integral, by the mean of arithmetic and geometric mean.
fn half(k: f64) -> f64 {
    let (mut a, mut b) = (1.0, (1.0 - k * k).sqrt());
    for _ in 0..8 {
        (a, b) = (0.5 * (a + b), (a * b).sqrt());
    }
    PI / (2.0 * a)
}
