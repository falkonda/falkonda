//! Shapes as the paths that browsers draw, in whole micrometres from the corner of the page.

use ecad_geom::{Pt, Vec2};
use ecad_paper::shapes::Shapes;
use ecad_scene::{Bar, Sheet};
use std::fmt::Write;

/// Where the page begins, in the file's coordinates.
#[derive(Clone, Copy)]
pub struct Corner(pub Pt);

pub type At = [i64; 2];

impl Corner {
    pub fn um(self, p: Vec2) -> At {
        [((p.x - f64::from(self.0.x)) / 1e3).round() as i64, ((p.y - f64::from(self.0.y)) / 1e3).round() as i64]
    }

    pub fn at(self, p: Pt) -> At {
        self.um(p.vec())
    }
}

/// Each point as the way from the one before, which takes fewer digits.
pub fn line(out: &mut String, points: impl IntoIterator<Item = At>, is_closed: bool) {
    let mut last: Option<At> = None;
    for p in points {
        match last {
            None => _ = write!(out, "M{} {}", p[0], p[1]),
            Some(l) if l == p => continue,
            Some(l) => _ = write!(out, "l{} {}", p[0] - l[0], p[1] - l[1]),
        }
        last = Some(p);
    }
    if is_closed && last.is_some() {
        out.push('z');
    }
}

/// A dot, or a line that a round pen draws.
pub fn stroke(out: &mut String, points: &[At]) {
    let is_dot = points.iter().all(|p| *p == points[0]);
    match points.first() {
        // Browsers draw nothing for a line without length.
        Some([x, y]) if is_dot => _ = write!(out, "M{x} {y}h1"),
        _ => line(out, points.iter().copied(), false),
    }
}

/// The outline of a box with round corners, turned any way.
fn bar(out: &mut String, b: &Bar, corner: Corner) {
    let [cx, cy] = b.center.map(f64::from);
    let [ax, ay] = b.along.map(f64::from);
    let (length, across) = (ax.hypot(ay), f64::from(b.across));
    let (ux, uy) = if length > 0.0 { (ax / length, ay / length) } else { (1.0, 0.0) };
    let to = |along: f64, side: f64| corner.um(Vec2::new(cx + ux * along - uy * side, cy + uy * along + ux * side));
    let radius = f64::from(b.radius).min(length).min(across);
    if radius < 500.0 {
        return line(out, [to(-length, -across), to(length, -across), to(length, across), to(-length, across)], true);
    }
    let (l, a) = (length - radius, across - radius);
    let sides = [
        [to(-l, -across), to(l, -across)],
        [to(length, -a), to(length, a)],
        [to(l, across), to(-l, across)],
        [to(-length, a), to(-length, -a)],
    ];
    let round = (radius / 1e3).round() as i64;
    let mut last = sides[0][0];
    _ = write!(out, "M{} {}", last[0], last[1]);
    for (i, [from, end]) in sides.into_iter().enumerate() {
        if i > 0 {
            arc(out, round, &mut last, from);
        }
        if end != last {
            _ = write!(out, "l{} {}", end[0] - last[0], end[1] - last[1]);
            last = end;
        }
    }
    arc(out, round, &mut last, sides[0][0]);
    out.push('z');
}

fn arc(out: &mut String, radius: i64, last: &mut At, to: At) {
    _ = write!(out, "a{radius} {radius} 0 0 1 {} {}", to[0] - last[0], to[1] - last[1]);
    *last = to;
}

/// The outline of everything that an item has on a sheet.
pub fn item(sheet: &Sheet, item: u32, corner: Corner) -> String {
    let mut out = String::new();
    for b in &sheet.bars[sheet.bars_of(item)] {
        bar(&mut out, b, corner);
    }
    if !sheet.triangles_of(item).is_empty() {
        for ring in Shapes::areas_of(sheet, item, [corner.0.x, corner.0.y]) {
            line(&mut out, ring.into_iter().map(|p| p.map(|v| (v as f64 / 10.0).round() as i64)), true);
        }
    }
    out
}

/// Print has no use for more than a hundredth of a millimetre.
fn coarse(p: [i64; 2]) -> At {
    p.map(|v| (v as f64 / 100.0).round() as i64 * 10)
}

/// A whole layer: lines by their width, and areas.
pub fn sheet(sheet: &Sheet, corner: Corner) -> (Vec<(i64, String)>, String) {
    let shapes = Shapes::of(sheet, [corner.0.x, corner.0.y]);
    let lines = shapes.lines.iter().map(|(width, lines)| {
        let mut out = String::new();
        for l in lines {
            stroke(&mut out, &l.iter().map(|p| coarse(*p)).collect::<Vec<_>>());
        }
        ((*width as f64 / 10.0).round().max(1.0) as i64, out)
    });
    let mut areas = String::new();
    for a in &shapes.areas {
        line(&mut areas, a.iter().map(|p| coarse(*p)), true);
    }
    (lines.collect(), areas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_keep_their_corners() {
        let of = |along: [f32; 2], across: f32, radius: f32| {
            let b = Bar { center: [2_000_000, 1_000_000], along, across, radius, item: 0 };
            let mut out = String::new();
            bar(&mut out, &b, Corner(Pt { x: 0, y: 0 }));
            out
        };
        assert_eq!(of([1e6, 0.0], 5e5, 0.0), "M1000 500l2000 0l0 1000l-2000 0z");
        assert_eq!(of([5e5, 0.0], 5e5, 5e5), "M2000 500a500 500 0 0 1 500 500a500 500 0 0 1 -500 500a500 500 0 0 1 -500 -500a500 500 0 0 1 500 -500z");
        assert_eq!(
            of([1e6, 0.0], 5e5, 2e5),
            "M1200 500l1600 0a200 200 0 0 1 200 200l0 600a200 200 0 0 1 -200 200l-1600 0a200 200 0 0 1 -200 -200l0 -600a200 200 0 0 1 200 -200z"
        );
    }

    #[test]
    fn a_dot_is_drawn() {
        let mut out = String::new();
        stroke(&mut out, &[[5, 5], [5, 5]]);
        assert_eq!(out, "M5 5h1");
    }
}
