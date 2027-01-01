//! Lays a photo flat: the board as if seen from straight above, every millimetre equally large.

use crate::pic::{Mask, Pic};
use crate::plane::{Plane, Spot};
use rayon::prelude::*;

/// A picture through a plane that says where each of its points was in the photo.
pub fn through(pic: &Pic, plane: &Plane, w: usize, h: usize) -> Pic {
    let mut out = Pic::new(w, h);
    out.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let (px, py) = plane.at((x as f64 + 0.5, y as f64 + 0.5));
            // Outside of the photo nothing is known; the nearest point at least has the right light.
            let (px, py) = (px.clamp(0.5, pic.w as f64 - 1.51), py.clamp(0.5, pic.h as f64 - 1.51));
            *p = pic.at(px, py).unwrap_or_default();
        }
    });
    out
}

/// How long the sides between corners are in the photo, in points.
pub fn sides(c: &[Spot; 4]) -> (f64, f64) {
    let d = |a: Spot, b: Spot| (a.0 - b.0).hypot(a.1 - b.1);
    ((d(c[0], c[1]) + d(c[3], c[2])) / 2.0, (d(c[1], c[2]) + d(c[0], c[3])) / 2.0)
}

/// Everything within a sheet of this size counts as board.
pub fn all(w: usize, h: usize) -> Mask {
    Mask { w, h, v: vec![true; w * h] }
}
