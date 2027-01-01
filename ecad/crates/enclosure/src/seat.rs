//! Finds where a board stands in a case. The file of a case says nothing about it, but the case itself does: posts under
//! the screw holes, openings where the plugs are, and room for all parts.

use ecad_say::{Said, say};
use crate::case::{Case, Piece, triangles};
use crate::fitted::{Fitted, Seat};
use crate::meet::is_open;
use crate::tree::{P, Room, add, dot, length, middle, mul, size, sub, unit};
use crate::want::{Want, What};
use rayon::prelude::*;
use std::collections::HashMap;

/// How the place of a board was found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// A person said where.
    Told,
    /// The board is drawn into the case, as this piece.
    Drawn(usize),
    /// So many of its screw holes, of so many, are over posts or threads.
    Holes(usize, usize),
    /// Case and board are measured from the same point.
    Origin,
    /// The room between the walls is hardly larger than the board, and there is something that it can lie on.
    Fits,
    /// In the middle of the room, on something that it can lie on. This is a guess.
    Middle,
    /// The boards that it is plugged to hold it there.
    Plugged,
}

impl How {
    pub fn says(&self, case: &Case) -> Said {
        match self {
            How::Told => say!("where you put it"),
            How::Drawn(i) => say!("where the case has a board drawn, {}", case.pieces.get(*i).map(Piece::title).unwrap_or_default()),
            How::Holes(a, b) if a == b => say!("by its {a} screw holes, which are over posts of the case"),
            How::Holes(a, b) => say!("by its screw holes: {a} of {b} are over posts of the case"),
            How::Origin => say!("by the zero point, which case and board share"),
            How::Fits => say!("in the middle between walls that are close to it, on what it lies on"),
            How::Plugged => say!("by the boards that it is plugged to"),
            How::Middle => say!("a guess: in the middle of the room, as no post fits its screw holes"),
        }
    }
}

/// A place for the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub seat: Seat,
    pub how: How,
    /// Pieces of the file that are the board itself and its parts, so that they are no case.
    pub own: Vec<usize>,
    /// No other place is nearly as good.
    pub is_sure: bool,
    pub(crate) points: f64,
}

/// A circle on a flat place of the case: a post, or the hole in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ring {
    axis: usize,
    /// Which way the flat place looks.
    is_up: bool,
    middle: P,
}

/// Screw holes are over a post if they are no further from its middle than this, in millimetres.
const OVER: f64 = 0.35;
/// A room that is no more than this larger than the board holds it, in millimetres.
const SNUG: f64 = 4.0;

/// All ways to turn a board by quarters.
fn turns() -> Vec<[P; 3]> {
    let axis = |k: usize, sign: f64| -> P { std::array::from_fn(|i| if i == k { sign } else { 0.0 }) };
    let mut out = Vec::new();
    for x in 0..3 {
        for y in (0..3).filter(|y| *y != x) {
            for (a, b) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let (x, y) = (axis(x, a), axis(y, b));
                out.push([x, y, crate::tree::cross(x, y)]);
            }
        }
    }
    out
}

/// Around which axis of the case a direction goes, and whether forwards.
fn axis_of(d: P) -> (usize, bool) {
    let k = (0..3).max_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs())).unwrap_or(0);
    (k, d[k] > 0.0)
}

pub(crate) fn rings(case: &Case) -> Vec<Ring> {
    let of_piece = |solid: &ecad_solid::Solid| {
        // Flat places by the way they look and their height, as edges that only one triangle has.
        type Key = [i64; 3];
        let key = |p: P| -> Key { p.map(|v| (v * 1e3).round() as i64) };
        let mut flats: HashMap<(usize, bool, i64), HashMap<(Key, Key), i32>> = HashMap::new();
        for t in triangles(solid, 0) {
            let n = unit(t.normal());
            let (axis, is_up) = axis_of(n);
            if n[axis].abs() < 0.9999 {
                continue;
            }
            let own = flats.entry((axis, is_up, (t.corners[0][axis] * 1e2).round() as i64)).or_default();
            let k = t.corners.map(key);
            for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
                // The other way round means the same edge from the other side.
                if let Some(other) = own.get_mut(&(b, a)) {
                    *other -= 1;
                } else {
                    *own.entry((a, b)).or_default() += 1;
                }
            }
        }
        let mut out = Vec::new();
        for ((axis, is_up, _), edges) in flats {
            let mut next: HashMap<Key, Key> = edges.iter().filter(|e| *e.1 > 0).map(|e| *e.0).collect();
            while let Some(&first) = next.keys().next() {
                let mut ring = vec![first];
                let mut at = first;
                while let Some(to) = next.remove(&at) {
                    at = to;
                    if at == first {
                        break;
                    }
                    ring.push(at);
                }
                if at == first && let Some(middle) = round(&ring.iter().map(|k| k.map(|v| v as f64 * 1e-3)).collect::<Vec<_>>()) {
                    out.push(Ring { axis, is_up, middle });
                }
            }
        }
        out
    };
    case.pieces.par_iter().flat_map_iter(|p| of_piece(&p.solid)).collect()
}

/// The middle of a ring if it is a circle of the size that posts and threads have.
fn round(ring: &[P]) -> Option<P> {
    if ring.len() < 8 {
        return None;
    }
    let around = ring.iter().fold(crate::tree::NOWHERE, |r, p| crate::tree::with(r, *p));
    let middle = middle(around);
    let radius = size(around).into_iter().fold(0.0, f64::max) / 2.0;
    let is_round = ring.iter().all(|p| (length(sub(*p, middle)) - radius).abs() < 0.04 + 0.02 * radius);
    (is_round && (0.4..9.0).contains(&radius)).then_some(middle)
}

/// Flat places that a board can lie on: which way they look, how high they are and how large, the largest first.
fn floors(case: &Case) -> Vec<(usize, bool, f64, f64)> {
    let mut all: HashMap<(usize, bool, i64), f64> = HashMap::new();
    for t in &case.tree.triangles {
        let n = t.normal();
        let area = length(n) / 2.0;
        let (axis, is_up) = axis_of(n);
        if n[axis].abs() > 0.9999 * 2.0 * area {
            *all.entry((axis, is_up, (t.corners[0][axis] * 20.0).round() as i64)).or_default() += area;
        }
    }
    let mut out: Vec<_> = all.into_iter().filter(|f| f.1 > 1.0).map(|((axis, up, high), area)| (axis, up, high as f64 / 20.0, area)).collect();
    out.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.2.total_cmp(&b.2)));
    out
}

/// What the places are judged by.
pub(crate) struct Judge<'a> {
    case: &'a Case,
    fitted: &'a Fitted<'a>,
    wants: Vec<&'a Want>,
    plate: Vec<P>,
    parts: Vec<P>,
}

impl<'a> Judge<'a> {
    pub(crate) fn new(case: &'a Case, fitted: &'a Fitted, wants: &'a [Want]) -> Judge<'a> {
        const SIDE: usize = 14;
        let mut plate = Vec::new();
        let ([a, b], wide) = (fitted.plate, size(fitted.plate));
        for n in 0..SIDE * SIDE {
            let part = |k: usize| (k as f64 + 0.5) / SIDE as f64;
            let at = [a[0] + part(n % SIDE) * wide[0], a[1] + part(n / SIDE) * wide[1]];
            if fitted.is_board(at) && !fitted.is_hole(at) {
                plate.extend([0.7 * a[2], 0.7 * b[2]].map(|z| [at[0], at[1], z]));
            }
        }
        // The largest parts are most in the way.
        let mut large: Vec<Room> = fitted.parts.iter().map(|p| p.room).collect();
        let volume = |r: &Room| size(*r).iter().product::<f64>();
        large.sort_by(|a, b| volume(b).total_cmp(&volume(a)));
        let mut parts = Vec::new();
        for r in large.iter().take(40) {
            for n in 0..8 {
                parts.push(std::array::from_fn(|k| r[0][k] + (if n >> k & 1 == 0 { 0.2 } else { 0.8 }) * (r[1][k] - r[0][k])));
            }
        }
        let is_seen = |w: &&Want| match w.what {
            What::Plug(p) => p.is_outer,
            What::Button | What::Knob | What::Screen => true,
            _ => false,
        };
        Judge { case, fitted, wants: wants.iter().filter(is_seen).collect(), plate, parts }
    }

    pub(crate) fn points(&self, seat: &Seat, own: &[usize]) -> f64 {
        let is_in = |p: &&P| self.case.at(seat.point(**p)).any(|i| !own.contains(&i));
        let part = |all: &[P]| all.iter().filter(is_in).count() as f64 / all.len().max(1) as f64;
        let room = seat.room(self.fitted.room());
        let inner = size(self.case.room);
        // Far outside is far from right.
        let over = (0..3).map(|k| (self.case.room[0][k] - room[0][k]).max(room[1][k] - self.case.room[1][k]).max(0.0) / inner[k].max(1.0)).fold(0.0, f64::max);
        if over > 0.6 {
            return -1e3;
        }
        let [a, b] = self.fitted.plate;
        let around: Vec<P> = [[0.5, 0.5], [0.2, 0.2], [0.8, 0.2], [0.2, 0.8], [0.8, 0.8]].map(|[x, y]| seat.point([a[0] + x * (b[0] - a[0]), a[1] + y * (b[1] - a[1]), 0.0])).to_vec();
        let ways = (0..6).map(|n| -> P { std::array::from_fn(|i| if i == n / 2 { if n % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 }) });
        let hits = ways.flat_map(|w| around.iter().map(move |p| (*p, w))).filter(|(p, w)| self.case.tree.all(*p, *w, 1e4).iter().any(|h| !own.contains(&(h.of as usize)))).count();
        let closed = hits as f64 / (6 * around.len()) as f64;
        let open: f64 = self.wants.iter().map(|w| is_open(self.case, seat, w, own)).sum::<f64>() / self.wants.len().max(1) as f64;
        // A board whose front looks up is a little more usual.
        let up = 0.5 * seat.axes[2][2];
        40.0 * closed + 30.0 * open * closed - 300.0 * part(&self.plate) - 120.0 * part(&self.parts) + up
    }
}

/// The best places for a board, the best first. There is always one.
pub fn seats(case: &Case, fitted: &Fitted, wants: &[Want]) -> Vec<Found> {
    places(case, fitted, wants, 8, false)
}

/// The best `most` places. For one of several boards those beside the middle count as well.
pub(crate) fn places(case: &Case, fitted: &Fitted, wants: &[Want], most: usize, is_one_of_many: bool) -> Vec<Found> {
    let mut all: Vec<(Seat, How, Vec<usize>)> = Vec::new();
    drawn(case, fitted, &mut all);
    let was_drawn = !all.is_empty();
    if !was_drawn {
        same_origin(fitted, &mut all);
        over_posts(case, fitted, &mut all);
        in_the_middle(case, fitted, is_one_of_many, &mut all);
    }
    let judge = Judge::new(case, fitted, wants);
    let mut out: Vec<Found> = all
        .into_par_iter()
        .map(|(seat, how, own)| {
            let extra = extra(case, fitted, &seat, how);
            Found { points: judge.points(&seat, &own) + extra, seat, how, own, is_sure: false }
        })
        .collect();
    out.sort_by(|a, b| b.points.total_cmp(&a.points));
    // The same place found in two ways is one place.
    let mut kept: Vec<Found> = Vec::new();
    for f in out {
        let is_same = |k: &Found| length(sub(k.seat.origin, f.seat.origin)) < 0.3 && (0..3).all(|i| dot(k.seat.axes[i], f.seat.axes[i]) > 0.999);
        if !kept.iter().any(is_same) {
            kept.push(f);
        }
        if kept.len() == most {
            break;
        }
    }
    if kept.is_empty() {
        let seat = Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: middle(case.room) };
        kept.push(Found { seat, how: How::Middle, own: Vec::new(), is_sure: false, points: 0.0 });
    }
    // A board that floats in the middle of the air is no other place for one that lies on something.
    let second = kept[1..].iter().find(|f| f.how != How::Middle).map_or(f64::NEG_INFINITY, |f| f.points);
    kept[0].is_sure = kept[0].how != How::Middle && kept[0].points > second + 4.0;
    kept
}

/// What the way in which a place was found is worth.
pub(crate) fn extra(case: &Case, fitted: &Fitted, seat: &Seat, how: How) -> f64 {
    match how {
        How::Drawn(i) => 40.0 + 20.0 * holes_drawn(case, fitted, seat, i),
        // Two that fit by chance are rare, three never happen.
        How::Holes(n, all) => 45.0 * n as f64 / all as f64 + if n >= 3 { 10.0 } else { 0.0 },
        How::Origin => 6.0,
        How::Fits => 4.0,
        _ => 0.0,
    }
}

/// How many screw holes of a board in this place are over posts, and how far these are below it on average. Below zero
/// they are too high. Only posts at one height count.
pub(crate) fn posts(rings: &[Ring], fitted: &Fitted, seat: &Seat) -> Option<(usize, f64)> {
    const NEAR: f64 = 6.0;
    let holes = fitted.screws();
    let (axis, is_up) = axis_of(seat.axes[2]);
    let one = |lies: bool| {
        let face = if lies { -fitted.half } else { fitted.half };
        let far = |h: &crate::fitted::ScrewHole| {
            let at = seat.point([h.middle[0], h.middle[1], face]);
            let own = rings.iter().filter(|r| r.axis == axis && r.is_up == (is_up == lies)).map(|r| sub(r.middle, at));
            // Away from the board, on the side that it lies with.
            let deep = |d: P| if is_up == lies { -d[axis] } else { d[axis] };
            let beside = |d: &P| (0..3).filter(|k| *k != axis).map(|k| d[k] * d[k]).sum::<f64>().sqrt() < OVER;
            own.filter(beside).map(deep).filter(|d| d.abs() < NEAR).min_by(|a, b| a.abs().total_cmp(&b.abs()))
        };
        let all: Vec<f64> = holes.iter().filter_map(far).collect();
        let best = all.iter().map(|a| all.iter().copied().filter(|b| (a - b).abs() < 0.1).collect::<Vec<_>>()).max_by_key(Vec::len)?;
        (best.len() >= holes.len().min(2)).then(|| (best.len(), best.iter().sum::<f64>() / best.len() as f64))
    };
    [one(true), one(false)].into_iter().flatten().max_by(|a, b| a.0.cmp(&b.0).then(b.1.abs().total_cmp(&a.1.abs())))
}

/// Which pieces are the board and its parts, once it is known where the board is.
fn own_pieces(case: &Case, fitted: &Fitted, seat: &Seat, board: usize) -> Vec<usize> {
    let all = crate::tree::grown(fitted.room(), 0.6);
    let is_own = |i: &usize| {
        let r = seat.back_room(case.pieces[*i].room);
        if *i == board {
            return true;
        }
        if !(0..3).all(|k| r[0][k] >= all[0][k] && r[1][k] <= all[1][k]) {
            return false;
        }
        // About as large as a part, in the same place.
        fitted.parts.iter().any(|p| {
            let both: f64 = (0..3).map(|k| (r[1][k].min(p.room[1][k]) - r[0][k].max(p.room[0][k])).max(0.0)).product();
            let volume = |r: Room| size(r).iter().map(|v| v.max(0.01)).product::<f64>();
            both > 0.4 * volume(r).max(volume(p.room))
        })
    };
    (0..case.pieces.len()).filter(is_own).collect()
}

/// Places where the case has a board of the same size.
fn drawn(case: &Case, fitted: &Fitted, out: &mut Vec<(Seat, How, Vec<usize>)>) {
    let plate = size(fitted.plate);
    for (i, p) in case.pieces.iter().enumerate() {
        let own = size(p.room);
        for axes in turns() {
            let turned = Seat { axes, origin: [0.0; 3] };
            let wide = turned.direction(plate).map(f64::abs);
            let (thin, _) = axis_of(axes[2]);
            let is_same = (0..3).all(|k| (wide[k] - own[k]).abs() < if k == thin { 0.45 } else { 0.35 });
            // A box of this size that is not nearly full is a lid.
            if is_same && p.volume > 0.6 * plate[0] * plate[1] * plate[2] * fill(fitted) {
                let seat = Seat { axes, origin: sub(middle(p.room), turned.direction(middle(fitted.plate))) };
                out.push((seat, How::Drawn(i), own_pieces(case, fitted, &seat, i)));
            }
        }
    }
}

/// How much of the box around it the board fills.
fn fill(fitted: &Fitted) -> f64 {
    let wide = size(fitted.plate);
    let mm = f64::from(ecad_geom::MM);
    (fitted.space.body.area.area() / mm / mm / (wide[0] * wide[1]).max(1e-6)).min(1.0)
}

/// Which part of the screw holes is open in the board that the case has drawn.
fn holes_drawn(case: &Case, fitted: &Fitted, seat: &Seat, piece: usize) -> f64 {
    let all = fitted.screws();
    let is_through = |h: &&crate::fitted::ScrewHole| !case.at(seat.point([h.middle[0], h.middle[1], 0.0])).any(|i| i == piece);
    all.iter().filter(is_through).count() as f64 / all.len().max(1) as f64
}

/// Our own STEP files and those of KiCad begin at the origin of the board or at that of its page.
fn same_origin(fitted: &Fitted, out: &mut Vec<(Seat, How, Vec<usize>)>) {
    let doc = &fitted.board.doc;
    let own = doc.find(doc.root(), "setup").and_then(|s| doc.find(s, "aux_axis_origin")).and_then(|n| {
        let nm = |i| ecad_geom::parse_mm(doc.raw(doc.arg(n, i)?));
        Some(ecad_geom::pt(nm(0)?, nm(1)?))
    });
    let at = |p| fitted.space.at(p).map(f64::from);
    let zeros = std::iter::once([0.0; 2]).chain(own.map(at)).chain([at(ecad_geom::pt(0, 0))]);
    for zero in zeros {
        for z in [0.0, fitted.half, -fitted.half] {
            let seat = Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [-zero[0], -zero[1], z] };
            out.push((seat, How::Origin, Vec::new()));
        }
    }
}

/// Places in which screw holes are over posts.
fn over_posts(case: &Case, fitted: &Fitted, out: &mut Vec<(Seat, How, Vec<usize>)>) {
    let holes = fitted.screws();
    if holes.is_empty() {
        return;
    }
    let rings = rings(case);
    let mut found: Vec<(usize, Seat)> = Vec::new();
    for axes in turns() {
        let turned = Seat { axes, origin: [0.0; 3] };
        let (axis, is_up) = axis_of(axes[2]);
        // The board lies on posts with its back, or hangs from the lid with its front.
        for lies in [true, false] {
            let own: Vec<&Ring> = rings.iter().filter(|r| r.axis == axis && r.is_up == (is_up == lies)).collect();
            let face = if lies { -fitted.half } else { fitted.half };
            let at: Vec<P> = holes.iter().map(|h| turned.direction([h.middle[0], h.middle[1], face])).collect();
            for r in &own {
                for a in &at {
                    let shift = sub(r.middle, *a);
                    let mut sum = [0.0; 3];
                    let mut count = 0;
                    for b in &at {
                        let want = add(*b, shift);
                        let near = own.iter().map(|o| sub(o.middle, want)).filter(|d| d[axis].abs() < 0.05);
                        let near = near.min_by(|x, y| length(*x).total_cmp(&length(*y)));
                        if let Some(d) = near.filter(|d| length(*d) < OVER) {
                            sum = add(sum, d);
                            count += 1;
                        }
                    }
                    if count >= holes.len().min(2) {
                        found.push((count, Seat { axes, origin: add(shift, mul(sum, 1.0 / count as f64)) }));
                    }
                }
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut kept: Vec<(usize, Seat)> = Vec::new();
    for f in found {
        let is_same = |k: &(usize, Seat)| k.1.axes == f.1.axes && length(sub(k.1.origin, f.1.origin)) < 0.3;
        if !kept.iter().any(is_same) {
            kept.push(f);
        }
        if kept.len() == 64 {
            break;
        }
    }
    out.extend(kept.into_iter().map(|(n, seat)| (seat, How::Holes(n, holes.len()), Vec::new())));
}

/// Places in the middle of the room, on flat places of the case.
fn in_the_middle(case: &Case, fitted: &Fitted, is_one_of_many: bool, out: &mut Vec<(Seat, How, Vec<usize>)>) {
    let floors = floors(case);
    let outer = size(case.room);
    for axes in turns() {
        let turned = Seat { axes, origin: [0.0; 3] };
        let wide = turned.direction(size(fitted.plate)).map(f64::abs);
        let (axis, is_up) = axis_of(axes[2]);
        if (0..3).any(|k| k != axis && wide[k] > outer[k] + 0.5) {
            continue;
        }
        let heights = floors.iter().filter(|f| f.0 == axis && f.1 == is_up).take(14).map(|f| f.2 + if is_up { fitted.half } else { -fitted.half });
        let lying = heights.map(|h| (h, true)).chain([(middle(case.room)[axis], false)]);
        let beside: &[f64] = if is_one_of_many { &[0.5, 0.2, 0.8] } else { &[0.5] };
        let starts = beside.iter().flat_map(|a| beside.iter().map(move |b| [*a, *b]));
        let all = lying.enumerate().flat_map(|(n, l)| starts.clone().map(move |s| (n, l, s)));
        for (n, (high, mut fits), start) in all {
            let is_middle = start == [0.5; 2];
            let mut center = middle(case.room);
            if !is_middle {
                let [a, b] = [(axis + 1) % 3, (axis + 2) % 3];
                (center[a], center[b]) = (case.room[0][a] + start[0] * outer[a], case.room[0][b] + start[1] * outer[b]);
            }
            center[axis] = high;
            for k in (0..3).filter(|k| *k != axis) {
                // The narrowest place across the board is what holds it.
                let other = 3 - axis - k;
                let mut free = [f64::NEG_INFINITY, f64::INFINITY];
                for n in -4..=4 {
                    let mut from = center;
                    from[other] += f64::from(n) / 10.0 * wide[other];
                    let way: P = std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 });
                    let far = |w: P| case.tree.first(from, w, 1e4).map(|h| h.far);
                    // Hits right beside the middle are posts and ribs, not walls.
                    let is_wall = |f: &f64| *f > 0.3 * wide[k];
                    if let Some(f) = far(way).filter(is_wall) {
                        free[1] = free[1].min(from[k] + f);
                    }
                    if let Some(f) = far(mul(way, -1.0)).filter(is_wall) {
                        free[0] = free[0].max(from[k] - f);
                    }
                }
                let is_snug = (-0.1..SNUG).contains(&(free[1] - free[0] - wide[k]));
                fits &= is_snug;
                if free.iter().all(|f| f.is_finite()) {
                    let half = (free[0] + free[1]) / 2.0;
                    let slack = ((free[1] - free[0] - wide[k]) / 2.0 - 0.5).max(0.0);
                    center[k] = if is_middle || is_snug { half } else { center[k].clamp(half - slack, half + slack) };
                }
            }
            let seat = Seat { axes, origin: sub(center, turned.direction(middle(fitted.plate))) };
            // Beside the middle a board has to fit, or to lie on one of the largest floors.
            if !is_middle && !(fits || n < 4) {
                continue;
            }
            let lies = (fits || !is_middle) && lies(case, fitted, &seat);
            fits &= lies;
            if !is_middle && !lies {
                continue;
            }
            out.push((seat, if fits { How::Fits } else { How::Middle }, Vec::new()));
        }
    }
}

/// Whether something of the case is right under the board, over more than half of its length or width.
fn lies(case: &Case, fitted: &Fitted, seat: &Seat) -> bool {
    let [low, _] = fitted.plate;
    let wide = size(fitted.plate);
    const SIDE: usize = 30;
    let mut under = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
    for n in 0..SIDE * SIDE {
        let part = [n % SIDE, n / SIDE].map(|i| (i as f64 + 0.5) / SIDE as f64);
        let at = [low[0] + part[0] * wide[0], low[1] + part[1] * wide[1]];
        let is_case = |z: f64| case.at(seat.point([at[0], at[1], z])).next().is_some();
        // What goes on into the board does not hold it.
        if fitted.is_board(at) && is_case(low[2] - 0.15) && !is_case(low[2] + 0.15) {
            for (u, p) in under.iter_mut().zip(part) {
                *u = [u[0].min(p), u[1].max(p)];
            }
        }
    }
    under.iter().any(|u| u[1] - u[0] > 0.5)
}
