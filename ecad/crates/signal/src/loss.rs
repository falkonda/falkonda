//! What a line loses on the way: heat in the copper and in the insulation.
//!
//! At high frequencies current only flows in a thin skin of the copper. How it is spread over the
//! surface follows from the field without any loss, so that field gives the resistance too. It is
//! the usual first order: right as long as the loss of each wavelength is small, as on all boards.

use crate::field::{PerMetre, Section};
use crate::material::{Curve, Made};
use std::f64::consts::PI;

/// Of copper foil, in ohm metres. Foil is a little worse than pure copper.
pub const RESISTIVITY: f64 = 1.8e-8;
const MU_0: f64 = 4e-7 * PI;

/// What the loss of a line follows from, for all tracks that are not ground. Lengths are in the unit
/// of the cut.
#[derive(Clone, PartialEq, Debug)]
pub struct Losses {
    /// One over the width that a current really uses, row by row. With the resistance of a square of
    /// skin this gives the resistance of a length. Values beside the diagonal are what a current in
    /// one track heats with that of another.
    pub narrow: Vec<Vec<f64>>,
    /// The cut through the copper of each track.
    pub area: Vec<f64>,
    /// The insulating materials, those that lose the same together.
    pub shares: Vec<Share>,
}

/// What insulating materials that lose the same do to a line.
#[derive(Clone, PartialEq, Debug)]
pub struct Share {
    /// The loss tangent.
    pub loss: f64,
    /// How much capacitance changes with these materials, for a change by their whole permittivity.
    /// In farads per metre.
    pub capacitance: Vec<Vec<f64>>,
    /// How the materials change with frequency.
    pub curve: Curve,
}

/// The surface of the copper.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Surface {
    /// In ohm metres.
    pub resistivity: f64,
    /// How rough it is, as the root of the mean square, in micrometres.
    pub roughness: f64,
}

impl Default for Surface {
    /// Foil for usual boards, with the inner side roughened to hold on to the insulation.
    fn default() -> Surface {
        Surface { resistivity: RESISTIVITY, roughness: 1.0 }
    }
}

impl Surface {
    /// How deep a current goes, in metres.
    pub fn skin(&self, hertz: f64) -> f64 {
        (self.resistivity / (PI * hertz * MU_0)).sqrt()
    }

    /// The resistance of a square at a frequency, and what the field inside of the copper adds to its inductance,
    /// both in ohms. They are equal for smooth copper.
    ///
    /// Rough copper is a floor with little balls on it, as cannon balls are piled: 14 of them on each tile, after
    /// Huray and Simonovich. It loses more than the formula of Hammerstad and Jensen says, which ends at twice the
    /// resistance, and what is measured above 15 GHz goes on. The balls add even more to the inductance, after
    /// Bracken, so rough copper also makes a line slower.
    pub fn square(&self, hertz: f64) -> [f64; 2] {
        /// The surface of 14 balls against that of their tile of six by six radii, one and a half times.
        const BALLS: f64 = 1.5 * 14.0 * 4.0 * PI / 36.0;
        let skin = self.skin(hertz);
        let smooth = self.resistivity / skin;
        if self.roughness <= 0.0 {
            return [smooth; 2];
        }
        let ball = self.roughness * 1e-6 / (2.0 * (1.0 + std::f64::consts::SQRT_2));
        // Far beyond all sizes for direct current.
        let deep = (skin / (2.0 * ball)).min(1e9);
        let more = BALLS / ((1.0 + deep).powi(2) + deep * deep);
        [smooth * (1.0 + more), smooth * (1.0 + more * (1.0 + 2.0 * deep))]
    }
}

/// How far surfaces step back, as a part of the thickness of the copper. The result is the same from
/// a tenth down to a thousandth.
const STEP: f64 = 0.01;
/// By this part a permittivity is changed to see what that does.
const NUDGE: f64 = 0.02;

impl Section {
    /// Works out what the loss follows from. `None` where [`Section::solve`] has no answer.
    pub fn losses(&self) -> Option<Losses> {
        self.losses_beside(&self.solve()?)
    }

    /// The same if the line without loss is known already.
    pub(crate) fn losses_beside(&self, base: &PerMetre) -> Option<Losses> {
        let signals = self.strips.iter().filter(|s| !s.is_ground);
        Some(Losses {
            narrow: self.narrow()?,
            area: signals.map(|s| (s.right - s.left) * self.copper).collect(),
            shares: self.shares(base)?,
        })
    }

    /// By the rule of Wheeler: a current in the skin makes as much resistance as the inductance
    /// would grow if all surfaces of the copper stepped back a little. That is far steadier than to
    /// add up the current itself, which has no limit at the edges.
    fn narrow(&self) -> Option<Vec<Vec<f64>>> {
        let step = STEP * self.copper;
        let (more, less) = (self.stepped(step).bare_inductance()?, self.stepped(-step).bare_inductance()?);
        let row = |(a, b): (&Vec<f64>, &Vec<f64>)| {
            a.iter().zip(b).map(|(a, b)| (a - b) / (2.0 * step) / MU_0).collect()
        };
        Some(more.iter().zip(&less).map(row).collect())
    }

    /// The same with all copper surfaces moved back into the copper.
    fn stepped(&self, by: f64) -> Section {
        let mut out = self.clone();
        // The plane goes down and the underside of the tracks up. The plane above goes up as much as
        // that underside does.
        if let Some(sheet) = out.below.first_mut() {
            sheet.height += 2.0 * by;
        }
        out.copper -= 2.0 * by;
        for s in &mut out.strips {
            (s.left, s.right) = (s.left + by, s.right - by);
        }
        out
    }

    /// How the capacitance follows the materials, found by changing those of one loss after the others.
    fn shares(&self, base: &PerMetre) -> Option<Vec<Share>> {
        let sheets = self.below.iter().chain(&self.above).map(|s| (s.permittivity, s.loss, s.made));
        let coat = self.coat.iter().map(|c| (c.permittivity, c.loss, Made::PLAIN));
        let same = |a: (f64, Made), b: (f64, Made)| a.0 == b.0 && a.1.key() == b.1.key();
        let mut losses: Vec<(f64, Made)> = Vec::new();
        for (_, loss, made) in sheets.chain(coat).filter(|k| k.0 > 1.0 && k.1 > 0.0) {
            if !losses.iter().any(|&l| same(l, (loss, made))) {
                losses.push((loss, made));
            }
        }
        // The copper stays where it is, and with it most of the work.
        let reach = self.reach();
        let change = |wanted: (f64, Made)| {
            let mut other = self.clone();
            let more = |permittivity: &mut f64, loss: f64, made: Made| {
                if same((loss, made), wanted) && *permittivity > 1.0 {
                    *permittivity *= 1.0 + NUDGE;
                }
            };
            other.below.iter_mut().chain(&mut other.above).for_each(|s| more(&mut s.permittivity, s.loss, s.made));
            other.coat.iter_mut().for_each(|c| more(&mut c.permittivity, c.loss, Made::PLAIN));
            let mut change = other.capacitance(&reach)?;
            for (row, base) in change.iter_mut().zip(&base.capacitance) {
                row.iter_mut().zip(base).for_each(|(v, b)| *v = (*v - b) / NUDGE);
            }
            Some(Share { loss: wanted.0, capacitance: change, curve: Curve::new(wanted.0, &wanted.1) })
        };
        losses.into_iter().map(change).collect()
    }
}
