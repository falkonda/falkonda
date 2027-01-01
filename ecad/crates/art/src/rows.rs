//! How it will look, in rows of light and dark for a small picture.

use crate::{Palette, Seen, Shapes};
use ecad_poly::PolySet;
use rayon::prelude::*;

/// A piece of a row, in points from the upper left corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub y: usize,
    pub from: f32,
    pub to: f32,
    pub color: [f32; 3],
}

/// What a picture of `size` points shows with zero in its middle, `scale` points for each mm. From the bottom up; the
/// solder mask, which is below all of it, is not among them.
pub fn rows(shapes: &Shapes, palette: &Palette, scale: f64, size: [usize; 2]) -> Vec<Row> {
    let mut bare = shapes.copper.clone();
    bare.intersect(&shapes.open);
    let of = [(&shapes.copper, Seen::Covered), (&shapes.open, Seen::Board), (&bare, Seen::Bare), (&shapes.print, Seen::Print), (&shapes.edge, Seen::Board)];
    of.into_iter().flat_map(|(set, seen)| filled(set, palette.color(seen), scale, size)).collect()
}

fn filled(set: &PolySet, color: [f32; 3], scale: f64, [wide, high]: [usize; 2]) -> Vec<Row> {
    let mut all: Vec<Vec<f64>> = vec![Vec::new(); high];
    let point = |v: i32, half: usize| f64::from(v) / 1e6 * scale + half as f64 / 2.0;
    for ring in set.rings() {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let ((x0, y0), (x1, y1)) = ((point(a.x, wide), point(a.y, high)), (point(b.x, wide), point(b.y, high)));
            let (top, bottom) = (y0.min(y1), y0.max(y1));
            // A row counts where its middle lies.
            for (y, row) in all.iter_mut().enumerate().take((bottom + 0.5).max(0.0) as usize).skip((top + 0.5).max(0.0) as usize) {
                row.push(x0 + (x1 - x0) * (y as f64 + 0.5 - y0) / (y1 - y0));
            }
        }
    }
    let row = |(y, mut at): (usize, Vec<f64>)| {
        at.sort_by(f64::total_cmp);
        let clip = |v: f64| v.clamp(0.0, wide as f64) as f32;
        let pieces: Vec<Row> = at.as_chunks::<2>().0.iter().map(|[a, b]| Row { y, from: clip(*a), to: clip(*b), color }).filter(|r| r.to > r.from).collect();
        pieces
    };
    all.into_par_iter().enumerate().flat_map_iter(row).collect()
}
