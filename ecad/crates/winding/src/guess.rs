//! A first guess without solving fields: S. S. Mohan, "Simple accurate expressions for planar spiral inductances" (1999),
//! with the coupling of layers from their distance. Only to begin a search with.

use crate::{Coil, Form};
use std::f64::consts::PI;

/// Henries, or `None` if there is no room for the turns.
pub fn guess(coil: &Coil) -> Option<f64> {
    let turns = coil.turns as f64;
    let deep = turns * coil.pitch() - coil.gap;
    let (outer, [c1, c2, c3, c4]) = match &coil.form {
        Form::Round(wide) => (*wide, [1.0, 2.46, 0.0, 0.2]),
        // As wide as a square of the same area.
        Form::Sides(_) => (coil.form.area().sqrt(), [1.27, 2.07, 0.18, 0.13]),
    };
    let inner = outer - 2.0 * deep;
    if inner <= 0.0 {
        return None;
    }
    let mean = 0.5 * (outer + inner);
    let fill = (outer - inner) / (outer + inner);
    let one = 2e-10 * PI * turns * turns * mean * c1 * ((c2 / fill).ln() + c3 * fill + c4 * fill * fill);
    // Two thin rings of the mean size, as far apart as the layers, against one ring as wide as the winding.
    let own = (4.0 * mean / (0.223_5 * (deep + 0.05))).ln() - 2.0;
    let mut sum = 0.0;
    for (i, a) in coil.layers.iter().enumerate() {
        for (j, b) in coil.layers.iter().enumerate() {
            for x in a {
                for y in b {
                    let away = (coil.stack.heights.get(*x)? - coil.stack.heights.get(*y)?).abs();
                    let other = (4.0 * mean / (0.223_5 * (deep + 0.05) + away)).ln() - 2.0;
                    let share = 1.0 / (a.len() * b.len()) as f64;
                    sum += share * if i == j && x == y { 1.0 } else { (other / own).clamp(0.05, 1.0) };
                }
            }
        }
    }
    Some(one * sum)
}
