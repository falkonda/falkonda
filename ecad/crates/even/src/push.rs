//! Parts that make way for others. Those that were moved stay where they are, and what they lie on now goes to the
//! nearest free place, then what that one lies on, until nothing lies on anything.

use crate::board::{Move, place_of};
use crate::{FINE, Thing, lies_on};
use ecad_board::Board;
use ecad_shape::closed::board_area;
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_sexpr::NodeId;
use std::collections::HashSet;

/// How the others make way.
pub struct Pushed {
    /// In the order in which they should go.
    pub moves: Vec<Move>,
    /// Parts that something still lies on, as they are locked or there is no free place near them.
    pub stuck: Vec<String>,
}

/// Who has to go where so that nothing lies on the parts `moved` any more. `fits` tells whether a part may lie in this
/// box: on the board, for example. Parts that lie on each other already in `before` may go on doing so.
pub fn make_way(before: Option<&Board>, now: &Board, moved: &[NodeId], fits: impl Fn(Rect) -> bool) -> Pushed {
    let is_on_board = |f: &&ecad_board::Footprint| !f.pads.is_empty() || !place_of(f).face.is_empty();
    let all: Vec<(NodeId, Thing)> = now.footprints.iter().filter(is_on_board).map(|f| (f.node, place_of(f))).collect();
    let old: Vec<(NodeId, Thing)> = before.into_iter().flat_map(|b| &b.footprints).map(|f| (f.node, place_of(f))).collect();
    let mut were: HashSet<(NodeId, NodeId)> = HashSet::new();
    for (i, a) in old.iter().enumerate() {
        for b in &old[i + 1..] {
            if lies_on(&a.1, &b.1) {
                were.extend([(a.0, b.0), (b.0, a.0)]);
            }
        }
    }
    let name = |n: NodeId| now.footprints.iter().find(|f| f.node == n).map_or(String::new(), |f| f.reference().to_owned());
    // What stays: the moved ones, all that is locked, and each that has found its place.
    let (mut settled, mut open): (Vec<(NodeId, Thing)>, Vec<(NodeId, Thing)>) =
        all.into_iter().partition(|(n, t)| moved.contains(n) || t.is_fixed);
    let mut out = Pushed { moves: Vec::new(), stuck: Vec::new() };
    for (n, t) in settled.iter().filter(|(n, _)| !moved.contains(n)) {
        if settled.iter().any(|(m, s)| moved.contains(m) && !were.contains(&(*n, *m)) && lies_on(s, t)) {
            out.stuck.push(name(*n));
        }
    }
    // Those that have to go because of the moved ones come first, then those that these push.
    let mut from = 0;
    let mut pushers: Vec<(NodeId, Thing)> = settled.iter().filter(|(n, _)| moved.contains(n)).copied().collect();
    while let Some(&(pusher, by)) = pushers.get(from) {
        from += 1;
        let mut hit: Vec<(NodeId, Thing)> =
            open.iter().filter(|(n, t)| lies_on(&by, t) && !were.contains(&(pusher, *n))).copied().collect();
        // Large ones choose first, as small ones find room more easily.
        hit.sort_by_key(|(_, t)| -(i64::from(t.room.max.x - t.room.min.x) * i64::from(t.room.max.y - t.room.min.y)));
        open.retain(|(n, _)| hit.iter().all(|h| h.0 != *n));
        for (n, t) in hit {
            let others = settled.iter().filter(|(m, _)| !were.contains(&(n, *m))).map(|(_, s)| s);
            let others: Vec<&Thing> = others.collect();
            let has_to_fit = fits(t.room);
            match free_place(&t, &others, |r| !has_to_fit || fits(r)) {
                Some(by) => {
                    let there = Thing { room: shift(t.room, by), face: shift(t.face, by), ..t };
                    out.moves.push(Move { node: n, by });
                    settled.push((n, there));
                    pushers.push((n, there));
                }
                None => {
                    out.stuck.push(name(n));
                    settled.push((n, t));
                }
            }
        }
    }
    // The last that were pushed go first, so each place is free when its part comes.
    out.moves.reverse();
    out.stuck.sort();
    out.stuck.dedup();
    out
}

/// Whether a box is on the board. Everything is, as long as there is no closed edge.
pub fn within(board: &Board) -> impl Fn(Rect) -> bool + use<> {
    let area = board_area(board, 10_000).area;
    move |r: Rect| {
        let corners = [r.min, pt(r.max.x, r.min.y), r.max, pt(r.min.x, r.max.y)];
        area.is_empty() || corners.iter().all(|c| area.contains(*c))
    }
}

fn shift(r: Rect, by: Pt) -> Rect {
    Rect { min: r.min + by, max: r.max + by }
}

/// The shortest way out of all of these. It ends beside one of them, or in the corner between two.
fn free_place(t: &Thing, others: &[&Thing], fits: impl Fn(Rect) -> bool) -> Option<Pt> {
    let (w, h) = (t.room.max.x - t.room.min.x, t.room.max.y - t.room.min.y);
    // Further than this it would be another place, and not the same a little aside.
    let reach = 6 * w.max(h) + 20_000_000;
    let around = t.room.grown(reach);
    let near: Vec<&&Thing> = others.iter().filter(|s| (0..2).any(|i| s.sides[i] && t.sides[i]) && s.room.touches(&around)).collect();
    let up = |v: Nm| v.div_euclid(FINE) * FINE + if v.rem_euclid(FINE) > 0 { FINE } else { 0 };
    let down = |v: Nm| v.div_euclid(FINE) * FINE;
    let (mut xs, mut ys) = (vec![0], vec![0]);
    for s in &near {
        xs.extend([down(s.room.min.x - w - t.room.min.x), up(s.room.max.x - t.room.min.x)]);
        ys.extend([down(s.room.min.y - h - t.room.min.y), up(s.room.max.y - t.room.min.y)]);
    }
    for all in [&mut xs, &mut ys] {
        all.retain(|v| v.abs() <= reach);
        all.sort_unstable_by_key(|v| (v.abs(), *v));
        all.dedup();
    }
    let mut best: Option<(i64, Pt)> = None;
    for &x in &xs {
        for &y in &ys {
            // Straight to one side is better than aslant, as parts in a line stay in it.
            let cost = i64::from(x.abs()) + i64::from(y.abs());
            if best.is_some_and(|b| b.0 <= cost) {
                break;
            }
            let there = Thing { room: shift(t.room, pt(x, y)), ..*t };
            if near.iter().all(|s| !lies_on(s, &there)) && fits(there.room) {
                best = Some((cost, pt(x, y)));
            }
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Squares of 2 mm in a row, at these places in mm.
    fn board(at: &[f64], locked: &[usize]) -> Board {
        let parts: String = at.iter().enumerate().map(|(i, x)| {
            let lock = if locked.contains(&i) { "(locked yes)" } else { "" };
            format!(
                "(footprint \"a:b\" {lock} (layer \"F.Cu\") (uuid \"u{i}\") (at {x} 10) (property \"Reference\" \"R{i}\" (at 0 0) (layer \"F.Fab\")) \
                 (fp_rect (start -1 -1) (end 1 1) (stroke (width 0.05) (type solid)) (layer \"F.CrtYd\")) \
                 (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\")))"
            )
        }).collect();
        Board::parse(format!(
            "(kicad_pcb (version 20250114) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (31 \"F.CrtYd\" user) (35 \"F.Fab\" user)) (net 0 \"\") {parts})"
        )).unwrap()
    }

    fn after(before: &[f64], now: &[f64], locked: &[usize], fits: impl Fn(Rect) -> bool) -> (Vec<(f64, f64)>, Vec<String>) {
        let (a, mut b) = (board(before, locked), board(now, locked));
        let way = make_way(Some(&a), &b, &[b.footprints[0].node], fits);
        b.edit("t", |e| way.moves.iter().try_for_each(|m| e.translate(&[m.node], m.by))).unwrap();
        let mm = |v: Nm| f64::from(v) / 1e6;
        (b.footprints.iter().map(|f| (mm(f.transform.translate.x), mm(f.transform.translate.y))).collect(), way.stuck)
    }

    #[test]
    fn neighbours_make_way_one_after_the_other() {
        // The first part lands 0.5 mm over the second one, which pushes the third. The fourth has room and stays.
        let (places, stuck) = after(&[0.0, 10.0, 12.0, 20.0], &[8.5, 10.0, 12.0, 20.0], &[], |r| r.min.y >= 8_990_000 && r.max.y <= 11_010_000);
        assert_eq!((places, stuck.len()), (vec![(8.5, 10.0), (10.5, 10.0), (12.5, 10.0), (20.0, 10.0)], 0));
        // With room above, nobody goes further than needed.
        let (places, _) = after(&[0.0, 10.0], &[10.0, 10.0], &[], |_| true);
        assert_eq!((places[1].0 - 10.0).abs() + (places[1].1 - 10.0).abs(), 2.0);
    }

    #[test]
    fn locked_parts_stay_and_are_told() {
        let (places, stuck) = after(&[0.0, 10.0, 12.0], &[8.5, 10.0, 12.0], &[1], |_| true);
        assert_eq!((places[1], places[2], stuck), ((10.0, 10.0), (12.0, 10.0), vec!["R1".to_owned()]));
        // What lay on each other before may go on doing so.
        let (places, stuck) = after(&[10.5, 10.0], &[10.6, 10.0], &[], |_| true);
        assert_eq!((places[1], stuck.len()), ((10.0, 10.0), 0));
        // No place within the board.
        let (places, stuck) = after(&[0.0, 10.0], &[9.5, 10.0], &[], |r| r.min.x == 9_000_000 && r.min.y == 9_000_000);
        assert_eq!((places[1], stuck), ((10.0, 10.0), vec!["R1".to_owned()]));
    }
}
