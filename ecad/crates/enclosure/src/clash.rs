//! Where the board or one of its parts is in the same place as the case.

use ecad_say::code;
use crate::case::Case;
use crate::fitted::{Fitted, Seat};
use crate::tree::{P, Room, Tree, grown, size};
use rayon::prelude::*;

/// Something of the board that is in the case.
#[derive(Clone, PartialEq, Debug)]
pub struct Clash {
    /// The part, by its number among the footprints. `None` for the board itself.
    pub footprint: Option<usize>,
    pub name: String,
    /// The piece of the case.
    pub piece: usize,
    /// In millimetres, along the shortest way out.
    pub deep: f64,
    /// The middle of what is in both, in the coordinates of the case.
    pub at: P,
    /// Nothing says how tall the part is.
    pub is_guess: bool,
}

/// Less than this is no matter: parts are never that exact.
pub const LITTLE: f64 = 0.15;

/// What is in the way, the deepest first.
pub fn clashes(case: &Case, fitted: &Fitted, seat: &Seat, own: &[usize]) -> Vec<Clash> {
    let mut out: Vec<Clash> = fitted
        .parts
        .par_iter()
        .filter_map(|p| {
            let (piece, deep, at) = both(case, seat, own, p.room, &|from, way| spans(&p.tree, from, way))?;
            Some(Clash { footprint: Some(p.footprint), name: p.name.clone(), piece, deep, at, is_guess: p.is_guess })
        })
        .collect();
    let plate = |from: P, way: P| {
        // Along x or y in the board, where there is board and no hole.
        const STEP: f64 = 0.1;
        let long = size(fitted.plate).into_iter().fold(0.0, f64::max) + 4.0;
        let mut all: Vec<(f64, f64)> = Vec::new();
        for n in 0..(long / STEP) as usize {
            let far = n as f64 * STEP;
            let p = crate::tree::along(from, way, far + STEP / 2.0);
            if fitted.is_board([p[0], p[1]]) && !fitted.is_hole([p[0], p[1]]) {
                match all.last_mut().filter(|l| far - l.1 < STEP / 2.0) {
                    Some(l) => l.1 = far + STEP,
                    None => all.push((far, far + STEP)),
                }
            }
        }
        all
    };
    if let Some((piece, deep, at)) = both(case, seat, own, fitted.plate, &plate) {
        out.push(Clash { footprint: None, name: code("The board").to_owned(), piece, deep, at, is_guess: false });
    }
    out.sort_by(|a, b| b.deep.total_cmp(&a.deep));
    out
}

/// Where a ray is inside of a part. The bodies of a model may lie in each other, so all of them count together.
fn spans(tree: &Tree, from: P, way: P) -> Vec<(f64, f64)> {
    tree.inside(from, way, f64::INFINITY).into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// What of a body in this room is also in the case: the piece, how deep, and the middle of it.
fn both(case: &Case, seat: &Seat, own: &[usize], room: Room, body: &(impl Fn(P, P) -> Vec<(f64, f64)> + Sync)) -> Option<(usize, f64, P)> {
    let around = seat.room(room);
    let center = crate::tree::middle(around);
    if !case.tree.touches(around) && !case.is_in(center) {
        return None;
    }
    let first = shared(case, seat, own, room, body, 40.0, 0.5)?;
    // Once more, finer, only where something is.
    let near = grown(first.2, 0.6);
    let near = [std::array::from_fn(|k| near[0][k].max(room[0][k])), std::array::from_fn(|k| near[1][k].min(room[1][k]))];
    let (piece, deep, r) = shared(case, seat, own, near, body, 60.0, 0.5).unwrap_or(first);
    (deep >= LITTLE).then(|| (piece, deep, seat.point(crate::tree::middle(r))))
}

type Shared = (usize, f64, Room);

fn shared(case: &Case, seat: &Seat, own: &[usize], room: Room, body: &(impl Fn(P, P) -> Vec<(f64, f64)> + Sync), fine: f64, coarse: f64) -> Option<Shared> {
    let wide = size(room);
    // Along the longer side in the plane of the board, so that few rays are needed.
    let k = if wide[0] >= wide[1] { 0 } else { 1 };
    let (a, b) = (1 - k, 2);
    let places = |k: usize| -> Vec<f64> {
        // The first and the last ones just inside, where a wall comes in first.
        let edge = (0.1f64).min(wide[k] / 4.0);
        let long = wide[k] - 2.0 * edge;
        let count = (long / (wide[k] / fine).clamp(0.05, coarse)).ceil().max(1.0) as usize;
        (0..=count).map(|n| room[0][k] + edge + long * n as f64 / count as f64).collect()
    };
    let (rows, floors) = (places(a), places(b));
    let way: P = std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 });
    let far = size(case.room).into_iter().sum::<f64>() + wide[k] + 10.0;
    let out = seat.direction(way);
    let cells: Vec<Vec<(usize, f64, f64)>> = (0..rows.len() * floors.len())
        .into_par_iter()
        .map(|n| {
            let mut from: P = [0.0; 3];
            (from[k], from[a], from[b]) = (room[0][k] - 1.0, rows[n % rows.len()], floors[n / rows.len()]);
            // From outside of the case, so that nothing begins inside of it.
            let start = crate::tree::along(from, way, -far);
            let there = case.tree.inside(seat.point(start), out, far + wide[k] + 1.0 + far);
            let there: Vec<_> = there.into_iter().filter(|t| !own.contains(&(t.0 as usize)) && t.2 - far > 0.9 && t.1 - far < wide[k] + 1.1).collect();
            if there.is_empty() {
                return Vec::new();
            }
            let here = body(from, way);
            let mut all = Vec::new();
            for (of, c, d) in there {
                for (e, f) in &here {
                    let (from, to) = ((c - far).max(*e).max(1.0), (d - far).min(*f).min(wide[k] + 1.0));
                    if to - from > 0.02 {
                        all.push((of as usize, room[0][k] - 1.0 + from, room[0][k] - 1.0 + to));
                    }
                }
            }
            all
        })
        .collect();
    let mut count: std::collections::BTreeMap<usize, f64> = Default::default();
    cells.iter().flatten().for_each(|c| *count.entry(c.0).or_default() += c.2 - c.1);
    let piece = *count.iter().max_by(|a, b| a.1.total_cmp(b.1))?.0;
    // How long it goes on in each direction: the shortest is the way out.
    let along = cells.iter().flatten().filter(|c| c.0 == piece).map(|c| c.2 - c.1).fold(0.0, f64::max);
    let has = |n: usize, at: f64| cells[n].iter().any(|c| c.0 == piece && c.1 <= at && c.2 >= at);
    let run = |step: usize, places: &[f64], count: usize, index: &dyn Fn(usize) -> usize| {
        let mut best: f64 = 0.0;
        for n in 0..cells.len() {
            for c in cells[n].iter().filter(|c| c.0 == piece) {
                let at = (c.1 + c.2) / 2.0;
                let i = index(n);
                if i > 0 && has(n - step, at) {
                    continue;
                }
                let mut j = i;
                while j + 1 < count && has(n + (j + 1 - i) * step, at) {
                    j += 1;
                }
                // The edge is somewhere between the last place in it and the next one.
                let before = if i > 0 { (places[i] + places[i - 1]) / 2.0 } else { places[i] - 0.1 };
                let after = if j + 1 < count { (places[j] + places[j + 1]) / 2.0 } else { places[j] + 0.1 };
                best = best.max(after - before);
            }
        }
        best
    };
    let across = run(1, &rows, rows.len(), &|n| n % rows.len());
    let up = run(rows.len(), &floors, floors.len(), &|n| n / rows.len());
    let mut r = crate::tree::NOWHERE;
    for (n, c) in cells.iter().enumerate().flat_map(|(n, all)| all.iter().map(move |c| (n, c))).filter(|(_, c)| c.0 == piece) {
        for at in [c.1, c.2] {
            let mut p: P = [0.0; 3];
            (p[k], p[a], p[b]) = (at, rows[n % rows.len()], floors[n / rows.len()]);
            r = crate::tree::with(r, p);
        }
    }
    Some((piece, along.min(across).min(up), r))
}
