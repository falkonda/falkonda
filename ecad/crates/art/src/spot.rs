//! The free place for a picture that is closest to where somebody wants it.

use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Pt, pt};
use ecad_scene::{Scene, Source, Surface};
use std::collections::HashMap;

/// The board is looked at in squares of this size.
const STEP: Nm = 250_000;
/// At most so many squares in one direction. On larger boards they are larger.
const MOST: Nm = 1200;

/// What has to stay away from it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Needs {
    /// Width and height of all of it.
    pub size: [Nm; 2],
    pub is_back: bool,
    /// Copper of others must not lie below. Print can lie above tracks.
    pub no_tracks: bool,
    /// How far everything stays away.
    pub room: Nm,
}

struct Grid {
    min: Pt,
    step: Nm,
    wide: usize,
    high: usize,
    taken: Vec<bool>,
}

impl Grid {
    fn mark(&mut self, a: [f64; 2], b: [f64; 2], within: impl Fn([f64; 2]) -> bool) {
        let step = f64::from(self.step);
        let cell = |v: f64, from: i32, many: usize| ((v - f64::from(from)) / step).floor().clamp(0.0, many as f64) as usize;
        let (xs, ys) = (cell(a[0], self.min.x, self.wide)..cell(b[0] + step, self.min.x, self.wide), cell(a[1], self.min.y, self.high)..cell(b[1] + step, self.min.y, self.high));
        for y in ys {
            for x in xs.clone() {
                let at = [f64::from(self.min.x) + (x as f64 + 0.5) * step, f64::from(self.min.y) + (y as f64 + 0.5) * step];
                if within(at) {
                    self.taken[y * self.wide + x] = true;
                }
            }
        }
    }

    /// Everything drawn on one surface that `counts`.
    fn mark_surface(&mut self, scene: &Scene, surface: Surface, room: f64, counts: impl Fn(Source) -> bool) {
        let Some(sheet) = scene.sheet(surface) else { return };
        let is_there = |item: u32| scene.items.get(item as usize).is_none_or(|i| counts(i.source));
        // The middle of a square is up to this far from its corners.
        let room = room + f64::from(self.step) * 0.71;
        for b in sheet.bars.iter().filter(|b| is_there(b.item)) {
            let (c, along) = (b.center.map(f64::from), b.along.map(f64::from));
            let long = along[0].hypot(along[1]);
            let way = if long > 0.0 { [along[0] / long, along[1] / long] } else { [1.0, 0.0] };
            let across = f64::from(b.across);
            let reach = [0, 1].map(|i| along[i].abs() + across + room);
            self.mark([c[0] - reach[0], c[1] - reach[1]], [c[0] + reach[0], c[1] + reach[1]], |p| {
                let d = [p[0] - c[0], p[1] - c[1]];
                let (u, v) = ((d[0] * way[0] + d[1] * way[1]).abs(), (d[1] * way[0] - d[0] * way[1]).abs());
                u <= long + room && v <= across + room
            });
        }
        for three in sheet.indices.as_chunks::<3>().0 {
            let v = three.map(|i| sheet.vertices[i as usize]);
            if !is_there(v[0].item) {
                continue;
            }
            let p = v.map(|v| v.at.map(f64::from));
            let (low, high) = ([0, 1].map(|i| p[0][i].min(p[1][i]).min(p[2][i]) - room), [0, 1].map(|i| p[0][i].max(p[1][i]).max(p[2][i]) + room));
            // Which way round it goes.
            let turn = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
            self.mark(low, high, |at| {
                (0..3).all(|i| {
                    let (a, b) = (p[i], p[(i + 1) % 3]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let side = (dx * (at[1] - a[1]) - dy * (at[0] - a[0])) * turn.signum();
                    side >= -room * dx.hypot(dy)
                })
            });
        }
    }

    /// What lies outside of the edge, from the rim inwards.
    fn mark_outside(&mut self, edge: &[bool]) {
        let mut open: Vec<usize> = (0..self.wide * self.high)
            .filter(|i| i % self.wide == 0 || i % self.wide == self.wide - 1 || i / self.wide == 0 || i / self.wide == self.high - 1)
            .filter(|i| !edge[*i])
            .collect();
        let mut seen = vec![false; edge.len()];
        open.iter().for_each(|i| seen[*i] = true);
        while let Some(i) = open.pop() {
            self.taken[i] = true;
            let (x, y) = (i % self.wide, i / self.wide);
            let beside = [(x > 0).then(|| i - 1), (x + 1 < self.wide).then_some(i + 1), (y > 0).then(|| i - self.wide), (y + 1 < self.high).then_some(i + self.wide)];
            for n in beside.into_iter().flatten().filter(|n| !edge[*n]) {
                if !std::mem::replace(&mut seen[n], true) {
                    open.push(n);
                }
            }
        }
    }
}

/// The middle of the free place that is closest to `near`. `None` if there is none that large.
pub fn free_place(board: &Board, needs: &Needs, near: Pt) -> Option<Pt> {
    let edge = ecad_draft::board_edge(board);
    if edge.is_empty() {
        return Some(near);
    }
    let (w, h) = edge.size();
    let step = STEP.max((w.max(h) / i64::from(MOST)) as Nm);
    // One free square around the edge, so that the outside is one piece.
    let min = edge.min - pt(2 * step, 2 * step);
    let many = |v: i64| (v / i64::from(step)) as usize + 5;
    let (wide, high) = (many(w), many(h));
    let mut grid = Grid { min, step, wide, high, taken: vec![false; wide * high] };
    let scene = ecad_scene::build(board);
    let room = f64::from(needs.room);
    grid.mark_surface(&scene, Surface::Layer(Layer::EDGE), 0.0, |_| true);
    let rim = grid.taken.clone();
    grid.mark_outside(&rim);
    grid.mark_surface(&scene, Surface::Layer(Layer::EDGE), room.max(300_000.0), |_| true);

    let side = |front: Layer, back: Layer| Surface::Layer(if needs.is_back { back } else { front });
    let is_no_fill = |s: Source| !matches!(s, Source::Zone(_) | Source::FootprintZone { .. });
    grid.mark_surface(&scene, side(Layer::F_SILK, Layer::B_SILK), room, |_| true);
    grid.mark_surface(&scene, side(Layer::F_MASK, Layer::B_MASK), room, |_| true);
    grid.mark_surface(&scene, Surface::PlatedHoles, room, |_| true);
    grid.mark_surface(&scene, Surface::BareHoles, room, |_| true);
    let copper = side(Layer::F_CU, Layer::B_CU);
    let is_pad = |s: Source| matches!(s, Source::Pad { .. } | Source::Via(_));
    grid.mark_surface(&scene, copper, room, |s| if needs.no_tracks { is_no_fill(s) } else { is_pad(s) });
    // Whole parts, also what lies below them, as nobody sees it later.
    let mut parts: HashMap<u32, [f64; 4]> = HashMap::new();
    let layer = if needs.is_back { Layer::B_COURTYARD } else { Layer::F_COURTYARD };
    if let Some(sheet) = scene.sheet(Surface::Layer(layer)) {
        for b in &sheet.bars {
            let Some(Source::FootprintShape { footprint, .. }) = scene.items.get(b.item as usize).map(|i| i.source) else { continue };
            let (c, a) = (b.center.map(f64::from), b.along.map(|v| f64::from(v).abs()));
            let all = parts.entry(footprint).or_insert([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
            *all = [all[0].min(c[0] - a[0]), all[1].min(c[1] - a[1]), all[2].max(c[0] + a[0]), all[3].max(c[1] + a[1])];
        }
    }
    for [l, t, r, b] in parts.into_values() {
        grid.mark([l, t], [r, b], |_| true);
    }
    closest(&grid, needs.size, near)
}

/// Looks at every place where all squares are free, with sums over rectangles.
fn closest(grid: &Grid, size: [Nm; 2], near: Pt) -> Option<Pt> {
    let (wide, high) = (grid.wide, grid.high);
    let mut sums = vec![0u32; (wide + 1) * (high + 1)];
    for y in 0..high {
        for x in 0..wide {
            let one = u32::from(grid.taken[y * wide + x]);
            sums[(y + 1) * (wide + 1) + x + 1] = one + sums[y * (wide + 1) + x + 1] + sums[(y + 1) * (wide + 1) + x] - sums[y * (wide + 1) + x];
        }
    }
    let [w, h] = size.map(|v| (v / grid.step) as usize + 1);
    if w > wide || h > high {
        return None;
    }
    let count = |x: usize, y: usize| {
        let at = |x: usize, y: usize| sums[y * (wide + 1) + x];
        at(x + w, y + h) + at(x, y) - at(x, y + h) - at(x + w, y)
    };
    let middle = |x: usize, y: usize| {
        let of = |from: Nm, i: usize, many: usize| from + ((2 * i + many) as i64 * i64::from(grid.step) / 2) as Nm;
        pt(of(grid.min.x, x, w), of(grid.min.y, y, h))
    };
    let all = (0..=high - h).flat_map(|y| (0..=wide - w).map(move |x| (x, y)));
    let free = all.filter(|(x, y)| count(*x, *y) == 0).map(|(x, y)| middle(x, y));
    let best = free.min_by_key(|p| p.distance_sq(near))?;
    // Where somebody pointed is better than half a square beside it.
    Some(if best.distance_sq(near) <= i128::from(grid.step).pow(2) / 2 { near } else { best })
}
