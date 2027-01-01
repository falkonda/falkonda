//! Two coils above each other, and metal above one.

use crate::measure::{inverse, joined};
use crate::{Coil, Work};
use ecad_fields::{Ferrite, Outline, Turn, Turns};
use ecad_sim::Complex;
use std::f64::consts::PI;

/// How well a coil reaches an equal one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Link {
    /// Between the faces of the two boards, in millimetres.
    pub away: f64,
    pub coupling: f64,
    /// In henries.
    pub mutual: f64,
    /// Of the coils alone with the best load, and with the load that was asked for.
    pub most: f64,
    pub efficiency: f64,
    /// That load, in ohms, as the coil sees it.
    pub load: f64,
    /// In series with each coil, in farads.
    pub farads: f64,
}

/// A usual sheet of ferrite for charging pads, 0.5 mm thick, behind the coil.
pub(crate) fn sheet(coil: &Coil) -> Ferrite {
    let low = coil.stack.heights.iter().zip(&coil.stack.thickness).map(|(h, t)| h - 0.5 * t).fold(f64::MAX, f64::min);
    Ferrite { height: low - 0.15, thickness: 0.5, permeability: 650.0 }
}

/// Both coils look at each other with their first layer. Ferrite counts behind the lower one only, so a second sheet makes it better.
pub fn link(coil: &Coil, away: f64, load: f64, work: Work) -> Option<Link> {
    let below = coil.windings()?;
    let n = below.turns.len();
    let top = coil.stack.heights.iter().fold(f64::MIN, |m, h| m.max(*h));
    let mut both = below.clone();
    both.turns.extend(below.turns.iter().map(|t| Turn { height: 2.0 * top + away - t.height, ..t.clone() }));
    let z = both.impedance(work.hertz);
    let (mut branches, mut groups) = coil.branches(0, 0);
    let other = coil.branches(n, coil.layers.len());
    branches.extend(other.0);
    groups.extend(other.1);
    let (z, n) = (joined(&z, &branches, &groups), coil.layers.len());
    let sum = |a: std::ops::Range<usize>, b: std::ops::Range<usize>| a.flat_map(|i| b.clone().map(move |j| (i, j))).fold(Complex::from(0.0), |s, (i, j)| s + z[i][j]);
    let (one, two, across) = (sum(0..n, 0..n), sum(n..2 * n, n..2 * n), sum(0..n, n..2 * n));
    let whirl = 2.0 * PI * work.hertz;
    let coupling = across.im / (one.im * two.im).sqrt();
    let x = across.im * across.im / (one.re * two.re);
    let most = x / (1.0 + (1.0 + x).sqrt()).powi(2);
    // The receiver tuned out, what the sender sees of it, and what of that reaches the load.
    let seen = across.im * across.im / (two.re + load);
    let efficiency = seen / (seen + one.re) * load / (load + two.re);
    Some(Link { away, load, coupling, mutual: across.im / whirl, most, efficiency, farads: 1.0 / (whirl * one.im) })
}

/// A metal that is no magnet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Metal {
    pub name: &'static str,
    /// Against copper.
    pub resistance: f64,
}

pub const METALS: [Metal; 4] = [
    Metal { name: "copper", resistance: 1.0 },
    Metal { name: "aluminium", resistance: 1.6 },
    Metal { name: "brass", resistance: 3.9 },
    Metal { name: "stainless steel", resistance: 42.0 },
];

/// Inductance and losses, in henries and ohms, with a flat piece of metal this far above the board, 1 mm thick and
/// half as wide again as the coil.
pub fn over_metal(coil: &Coil, metal: Metal, away: f64, hertz: f64) -> Option<[f64; 2]> {
    let mut all = Turns { quick: true, ..coil.windings()? };
    let n = all.turns.len();
    let top = coil.stack.heights.iter().fold(f64::MIN, |m, h| m.max(*h));
    let [a, b] = coil.form.size();
    // The currents in the metal go around as the coil does. The closer it is, the finer they follow it.
    let rings = 24;
    let (reach, thickness) = (0.75 * a.min(b), 1.0f64.min(3.0 * ecad_fields::depth(hertz, metal.resistance)));
    let wide = reach / f64::from(rings);
    for i in 0..rings {
        let from_rim = (f64::from(i) + 0.5) * wide;
        let outline = match &coil.form {
            crate::Form::Round(_) => Outline::Ring(reach - from_rim),
            crate::Form::Sides(_) => {
                let (x, y) = (0.75 * a - from_rim, 0.75 * b - from_rim);
                Outline::Sides(vec![[x, -y], [x, y], [-x, y], [-x, -y]])
            }
        };
        all.turns.push(Turn { outline, height: top + away + 0.5 * thickness, width: wide, thickness, part: 1.0 });
    }
    all.resistance = (0..all.turns.len()).map(|i| if i < n { 1.0 } else { metal.resistance }).collect();
    let z = all.impedance(hertz);
    let m = f64::from(rings) as usize;
    let (mut branches, mut groups) = coil.branches(0, 0);
    let k = coil.layers.len();
    branches.extend((0..m).map(|i| n + i..n + i + 1));
    groups.extend(k..k + m);
    let z = joined(&z, &branches, &groups);
    // No volts around any ring of the metal: its currents follow from that of the coil.
    let flows = inverse((0..m).map(|i| z[k + i][k..].to_vec()).collect());
    let zero = Complex::from(0.0);
    let to: Vec<Complex> = (0..m).map(|i| (0..k).fold(zero, |s, j| s + z[j][k + i])).collect();
    let own = z[..k].iter().flat_map(|row| &row[..k]).fold(zero, |s, v| s + *v);
    let back = (0..m).fold(zero, |s, i| (0..m).fold(s, |s, j| s + to[i] * flows[i][j] * to[j]));
    let seen = own - back;
    Some([seen.im / (2.0 * PI * hertz), seen.re])
}
