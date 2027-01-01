//! A board as something that stands in a case, for the other boards in it: its plate, and a box for each of its parts.

use crate::case::{Piece, about};
use crate::fitted::{Fitted, Seat, cube};
use crate::matter::{PART, circuit};
use crate::tree::{P, Triangle};
use ecad_say::plain;
use ecad_solid::Solid;
use std::collections::HashMap;

/// Copper that passes along as much as this, in watts for each metre and degree, covers enough of a board to shut in radio.
const SHUTS: f64 = 8.0;

/// The pieces of a board. `board` is its number and `name` what the product calls it. `passes` is how well it passes
/// warmth along itself, in watts for each metre and degree.
pub(crate) fn pieces(fitted: &Fitted, seat: &Seat, board: usize, name: &str, passes: f64) -> Vec<Piece> {
    let piece = |name: String, triangles: Vec<Triangle>, matter| {
        let put = |t: Triangle| Triangle { corners: t.corners.map(|c| seat.point(c)), of: t.of };
        let solid = solid(triangles.into_iter().map(put));
        let (room, volume) = about(&solid);
        Piece { name, solid, room, volume: volume.abs(), matter, is_guess: false, is_clear: false, guest: Some(board) }
    };
    let mut out = vec![piece(plain!("the board {name}"), plate(fitted), circuit(passes, passes > SHUTS))];
    for p in &fitted.parts {
        // Pins that stick out on the other side don't make the part larger there.
        let (mut r, half) = (p.room, fitted.half);
        if Fitted::is_behind(&fitted.board.footprints[p.footprint]) { r[1][2] = r[1][2].min(-half) } else { r[0][2] = r[0][2].max(half) }
        if (0..3).all(|k| r[1][k] - r[0][k] > 0.05) {
            out.push(piece(plain!("{} of {name}", p.name), cube(r, 0), PART));
        }
    }
    out
}

/// The board without its parts and its holes, as a closed body.
fn plate(fitted: &Fitted) -> Vec<Triangle> {
    let face = &fitted.space.body.face;
    let at = |i: u32, z: f64| -> P { [f64::from(face.points[i as usize][0]), f64::from(face.points[i as usize][1]), z] };
    let h = fitted.half;
    let mut out = Vec::new();
    // Edges that only one triangle has are the edge of the board. The same point may have two numbers.
    let key = |i: u32| face.points[i as usize].map(|v| (v * 1e4).round() as i64);
    let mut edges: HashMap<_, (u32, u32, i32)> = HashMap::new();
    for t in &face.triangles {
        let [a, b, c] = t.map(|i| face.points[i as usize]);
        let is_left = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0;
        let [a, b, c] = if is_left { *t } else { [t[0], t[2], t[1]] };
        out.push(Triangle { corners: [at(a, h), at(b, h), at(c, h)], of: 0 });
        out.push(Triangle { corners: [at(a, -h), at(c, -h), at(b, -h)], of: 0 });
        for (a, b) in [(a, b), (b, c), (c, a)] {
            match edges.get_mut(&(key(b), key(a))) {
                Some(e) => e.2 -= 1,
                None => edges.entry((key(a), key(b))).or_insert((a, b, 0)).2 += 1,
            }
        }
    }
    for (a, b, _) in edges.into_values().filter(|e| e.2 > 0) {
        out.push(Triangle { corners: [at(a, -h), at(b, -h), at(b, h)], of: 0 });
        out.push(Triangle { corners: [at(a, -h), at(b, h), at(a, h)], of: 0 });
    }
    out
}

fn solid(all: impl Iterator<Item = Triangle>) -> Solid {
    let mut out = ecad_solid::Piece::default();
    for t in all {
        let first = out.points.len() as u32;
        let n = crate::tree::unit(t.normal()).map(|v| v as f32);
        out.points.extend(t.corners.map(|c| c.map(|v| v as f32)));
        out.normals.extend([n; 3]);
        out.triangles.push([first, first + 1, first + 2]);
    }
    Solid { pieces: vec![out], warnings: Vec::new() }
}
