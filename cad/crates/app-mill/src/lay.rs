//! Which side looks up on the machine. Every way that makes sense is measured: how much of the part no tool would get to, whether jaws find
//! something to hold, and how high it stands.
use crate::form::{AS_DRAWN, Part, Place, Shape, after};
use crate::plan::{Hold, OVER, holdable};
use ecad_say::word;
use rayon::prelude::*;

/// One way to lay it, and what comes of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Lay {
    pub turn: Place, pub name: &'static str,
    /// mm³ that no tool from above gets to: between material, and open from below only.
    pub never: f64, pub below: f64,
    /// Jaws find upright faces, front and back.
    pub holds: bool, pub size: [f64; 3],
}
impl Lay {
    /// What stays unreached, with one side or both.
    pub fn lost(&self, both: bool) -> f64 { self.never + if both { 0.0 } else { self.below } }
    pub fn is(&self, t: &Place) -> bool { self.turn[8..11].iter().zip(&t[8..11]).map(|(a, b)| a * b).sum::<f64>() > 0.9995 }
}
/// A quarter around, seen from above, as often as `n` says.
pub fn quarter(t: &Place, n: i32) -> Place { let (s, c) = [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][n.rem_euclid(4) as usize]; after(t, &[c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]) }

/// All of them, the best first. `hold` = how it is to be held, if that is chosen, and `both` = whether it is turned over.
pub fn lays(s: Shape, hold: Option<Hold>, both: Option<bool>) -> Vec<Lay> {
    let points: Vec<[f32; 3]> = s.points.iter().map(|p| p.map(|v| v as f32)).collect();
    let Some(drawn) = Part::new(s, &AS_DRAWN).map(|p| p.size) else { return vec![] };
    let most = drawn.iter().copied().fold(0.0, f64::max);
    let flat = drawn[2] < most * 0.5;
    let mut l: Vec<Lay> = app_print::turns(app_print::Shape { points: &points, tri: s.tri }).par_iter().filter_map(|t| {
        let up = [t[8], t[9], t[10]];
        // the longest way across goes from left to right, and the jaws come from the front and the back
        let mut turn = *t;
        let mut p = Part::new(s, &turn)?;
        let mut holds = holdable(&p, 1);
        let other = holdable(&p, 0);
        if other && !holds || p.size[1] > p.size[0] * 1.001 && other == holds { turn = quarter(&turn, 1); p = Part::new(s, &turn)?; holds = other; }
        let [never, below] = p.hidden().map(|h| h.0);
        let name = if up[2] > 0.999 { word!("As it is drawn") } else if up[2] < -0.999 { if flat { word!("On its face") } else { word!("Upside down") } } else if up[2].abs() < 0.03 { word!("On its side") } else { word!("Tilted") };
        Some(Lay { turn, name, never, below, holds, size: p.size })
    }).collect();
    rank(&mut l, hold, both);
    l
}
/// The best first, for this way of holding it.
pub fn rank(l: &mut [Lay], hold: Option<Hold>, both: Option<bool>) {
    let Some(q) = l.first() else { return };
    let (all, most) = (q.size.iter().product::<f64>().max(1e-9), q.size.iter().copied().fold(1e-9, f64::max));
    // of what is as good, the lower one, and then as it is drawn
    let score = |q: &Lay| q.lost(both.unwrap_or(true)) / all * 100.0 + if hold != Some(Hold::Board) && !q.holds { 0.6 } else { 0.0 } + q.size[2] / most * 1.5 + if q.below / all > 1e-4 { 0.5 } else { 0.0 } + if q.turn[10] > 0.999 { 0.0 } else { 0.1 };
    l.sort_by(|a, b| score(a).total_cmp(&score(b)));
}
/// Turned over as the second side is.
pub fn over(t: &Place) -> Place { after(t, &OVER) }
