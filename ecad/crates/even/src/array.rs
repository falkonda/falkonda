//! Parts in a circle, a row or a grid.

use crate::Thing;
use crate::board::{Move, place_of};
use ecad_board::{Board, Footprint};
use ecad_geom::{Angle, Nm, Pt, pt, round};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pattern {
    /// Angles go clockwise, and zero is at the top, as on a clock.
    Circle {
        center: Pt,
        radius: Nm,
        /// Where the first one stands, and over how much of the circle all of them go, in degrees.
        first: f64,
        whole: f64,
        /// Each one turns along, so that all look the same from the middle.
        turns: bool,
    },
    /// Row by row. The first one stays where it is.
    Grid { columns: usize, step: [Nm; 2] },
}

/// Between parts that were given no distance.
const GAP: Nm = 500_000;

fn middle(t: &Thing) -> Pt {
    pt(t.face.min.x / 2 + t.face.max.x / 2, t.face.min.y / 2 + t.face.max.y / 2)
}

fn size(t: &Thing) -> [f64; 2] {
    let (w, h) = t.room.size();
    [w as f64, h as f64]
}

/// The circle that these parts just fit on, around where they are now.
pub fn usual_circle(parts: &[&Footprint]) -> Pattern {
    let things: Vec<Thing> = parts.iter().map(|f| place_of(f)).collect();
    let many = things.len().max(2) as f64;
    let sum = things.iter().map(middle).fold([0.0; 2], |s, p| [s[0] + f64::from(p.x), s[1] + f64::from(p.y)]);
    let widest = things.iter().map(size).map(|[w, h]| w.hypot(h)).fold(0.0, f64::max) + f64::from(GAP);
    // Neighbours are as far apart as the widest one is long, whichever way it lies.
    let least = widest / 2.0 / (std::f64::consts::PI / many).sin();
    let step = 500_000.0;
    let place = |v: f64| round((v / many / step).round() * step);
    Pattern::Circle { center: pt(place(sum[0]), place(sum[1])), radius: round((least / step).ceil() * step), first: 0.0, whole: 360.0, turns: true }
}

/// The grid that comes closest to a square, with a little room between the parts.
pub fn usual_grid(parts: &[&Footprint]) -> Pattern {
    let sizes: Vec<[f64; 2]> = parts.iter().map(|f| size(&place_of(f))).collect();
    let step = [0, 1].map(|i| {
        let widest = sizes.iter().map(|s| s[i]).fold(0.0, f64::max) + f64::from(GAP);
        round((widest / 100_000.0).ceil() * 100_000.0)
    });
    let columns = (sizes.len() as f64 * f64::from(step[1]) / f64::from(step[0])).sqrt().round().max(1.0) as usize;
    Pattern::Grid { columns: columns.min(sizes.len().max(1)), step }
}

/// Where each part goes, in the order of the parts. Locked ones stay and keep their place free.
pub fn moves(parts: &[&Footprint], pattern: &Pattern) -> Vec<Move> {
    let Some(start) = parts.first() else { return Vec::new() };
    let first_middle = middle(&place_of(start));
    let go = |(i, f): (usize, &&Footprint)| {
        let thing = place_of(f);
        let (to, turn) = match *pattern {
            Pattern::Circle { center, radius, first, whole, turns } => {
                // All around, the last one stands before the first one again.
                let gaps = if (whole.abs() - 360.0).abs() < 1e-6 { parts.len() } else { parts.len().saturating_sub(1).max(1) };
                let along = whole / gaps as f64 * i as f64;
                let (sin, cos) = (first + along).to_radians().sin_cos();
                let to = center + pt(round(sin * f64::from(radius)), -round(cos * f64::from(radius)));
                let angle = Angle(start.transform.rotate.0 - along - f.transform.rotate.0).normalized();
                (to, if turns { angle } else { Angle::ZERO })
            }
            Pattern::Grid { columns, step } => {
                let columns = columns.max(1);
                let by = |n: usize, step: Nm| (n as i64 * i64::from(step)).clamp(-2_000_000_000, 2_000_000_000) as Nm;
                (first_middle + pt(by(i % columns, step[0]), by(i / columns, step[1])), Angle::ZERO)
            }
        };
        // What is seen of it goes to its place, which need not be where the file says that the part is.
        let off = (middle(&thing) - thing.anchor).rotated(turn);
        Move { node: f.node, by: to - off - thing.anchor, turn, flips: false }
    };
    let locked = |i: usize| parts[i].locked;
    parts.iter().enumerate().filter(|(i, _)| !locked(*i)).map(go).filter(|m| !m.is_none()).collect()
}

/// The parts with these names, in the order of the names.
pub fn named<'a>(board: &'a Board, names: &[&str]) -> Result<Vec<&'a Footprint>, String> {
    let one = |name: &&str| {
        let found = board.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name));
        found.ok_or(format!("there is no part {name} on the board"))
    };
    names.iter().map(one).collect()
}
