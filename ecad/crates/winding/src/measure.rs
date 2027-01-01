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
        let sum = ohms.iter().flatten().fold(Complex::from(0.0), |s, &v| s + v);
        let whirl = 2.0 * PI * work.hertz;
        let steady = steady(&turns);
        let thinnest = self.layers.iter().chain(&self.bridge).map(|&l| self.stack.thickness[l]).fold(f64::MAX, f64::min);
        let leads = COPPER * drawing.extra / (self.width * thinnest);
        let between = drawing.holes.iter().filter(|h| h.pad.is_none()).count() as f64;
        let deep = self.stack.heights.iter().fold(0.0f64, |m, h| m.max(*h));
        let holes = between * COPPER * deep / (PI * PLATING * (self.hole[1] - PLATING).max(PLATING));
        let (ohms_dc, ohms_there) = (steady + leads + holes, sum.re + leads + holes);
        let henries = sum.im / whirl;
        let fields: Vec<Vec<f64>> = ohms.iter().map(|row| row.iter().map(|v| v.im / whirl).collect()).collect();
        let resonance = resonance(&fields, &capacitors(&turns, self));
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
        self.windings().map_or(f64::MAX, |t| steady(&t))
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

fn steady(turns: &Turns) -> f64 {
    turns.turns.iter().map(|t| COPPER * t.outline.copper(t.width) / (t.width * t.thickness)).sum()
}

/// Farads between each two turns that face each other, in one layer or in the next.
fn capacitors(turns: &Turns, coil: &Coil) -> Vec<(usize, usize, f64)> {
    let (n, w, pitch) = (coil.turns, coil.width, coil.pitch());
    let place = |at: usize, t: usize| at * n + if coil.goes_out(at) { n - 1 - t } else { t };
    let length = |i: usize| turns.turns[i].outline.length();
    let mean = |i: usize, j: usize| 0.5 * (length(i) + length(j));
    // Two strips side by side, half in the board and half in the air.
    let k = coil.gap / (coil.gap + 2.0 * w);
    let beside = EMPTY * 0.5 * (1.0 + coil.stack.permittivity) * half((1.0 - k * k).sqrt()) / half(k);
    let mut all = Vec::new();
    for (at, &layer) in coil.layers.iter().enumerate() {
        for t in 0..n.saturating_sub(1) {
            let edges = EMPTY * turns.turns[at * n].thickness / coil.gap;
            all.push((place(at, t), place(at, t + 1), (beside + edges) * mean(place(at, t), place(at, t + 1))));
        }
        // The nearest layer below that also has turns.
        let height = |l: usize| coil.stack.heights[l];
        let below = (0..coil.layers.len()).filter(|&b| height(coil.layers[b]) < height(layer)).max_by(|&a, &b| height(coil.layers[a]).total_cmp(&height(coil.layers[b])));
        if let Some(b) = below {
            let away = (height(layer) - height(coil.layers[b]) - 0.5 * (coil.stack.thickness[layer] + coil.stack.thickness[coil.layers[b]])).max(0.02);
            // The field spreads at the edges, until that of the next turn meets it.
            let wide = (w + 0.9 * away).min(pitch);
            for t in 0..n {
                all.push((place(at, t), place(b, t), EMPTY * coil.stack.permittivity * wide / away * length(place(at, t))));
            }
        }
    }
    all
}

/// The first frequency at which the turns and what lies between them swing by themselves, the far end held still.
fn resonance(fields: &[Vec<f64>], between: &[(usize, usize, f64)]) -> f64 {
    let n = fields.len();
    if between.is_empty() {
        return f64::INFINITY;
    }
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
