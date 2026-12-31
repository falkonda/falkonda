//! Makes a connection a little longer by moving one piece of its track aside. For very short tracks without room for a shape,
//! such as from a resistor to the pin of a chip.

use crate::plan::router;
use crate::shorter::length_of;
use crate::{Known, Want};
use ecad_board::{Board, Track};
use ecad_geom::Pt;
use ecad_route::{Changes, Place, Router, Spot};
use std::collections::HashSet;

/// More than this needs a shape.
const MOST: i64 = 1_500_000;
/// A piece that moves aside by this makes a track longer by one, with corners of 45 degrees.
const ASIDE: f64 = 1.207;
/// So much more than the least length is safe.
const ENOUGH: i64 = 5_000;
/// So many pieces of a connection are tried.
const TRIES: usize = 24;

/// Moves pieces of those that are too short by a little. `shaped` are tracks that belong to shapes. Gives what changes, and which
/// of the wants are right now.
pub fn lengthen(board: &Board, known: &Known, wants: &[Want], shaped: &HashSet<usize>) -> Option<(Changes, Vec<usize>)> {
    let is_short = |w: &Want| !w.is_open && !w.is_time && w.partner.is_none() && w.length < w.least && w.best - w.length <= MOST;
    let short: Vec<usize> = (0..wants.len()).filter(|&i| is_short(&wants[i])).collect();
    if short.is_empty() {
        return None;
    }
    let places = known.places(board);
    let mut router = router(board, known, &places);
    let (mut changes, mut done) = (None, Vec::new());
    for i in short {
        if let Some(found) = lengthen_one(board, &mut router, &wants[i], shaped) {
            changes = Some(found);
            done.push(i);
        }
    }
    Some((changes?, done))
}

fn lengthen_one(board: &Board, router: &mut Router, want: &Want, shaped: &HashSet<usize>) -> Option<Changes> {
    // As long as it should be, or else just long enough.
    let least = want.least + ((want.most - want.least) / 8).min(ENOUGH);
    [want.best, least].into_iter().find_map(|to| lengthen_to(board, router, want, shaped, (to - want.length) as f64))
}

fn lengthen_to(board: &Board, router: &mut Router, want: &Want, shaped: &HashSet<usize>, missing: f64) -> Option<Changes> {
    let is_own = |(i, t): &(usize, &Track)| want.items.contains(&t.node) && t.mid.is_none() && !shaped.contains(i);
    let mut pieces: Vec<(usize, &Track)> = board.tracks.iter().enumerate().filter(is_own).collect();
    // The longest one bends the least.
    pieces.sort_by(|(_, a), (_, b)| b.start.distance(b.end).total_cmp(&a.start.distance(a.end)));
    for (i, t) in pieces.into_iter().take(TRIES) {
        let long = t.start.distance(t.end);
        if long < 1.0 {
            continue;
        }
        let middle = Pt { x: i32::midpoint(t.start.x, t.end.x), y: i32::midpoint(t.start.y, t.end.y) };
        let across = [f64::from(t.start.y - t.end.y) / long, f64::from(t.end.x - t.start.x) / long];
        for side in [1.0, -1.0] {
            let mut far = missing * ASIDE;
            for _ in 0..4 {
                let to = Pt { x: middle.x + (across[0] * side * far) as i32, y: middle.y + (across[1] * side * far) as i32 };
                let before = length_of(board, &router.changes(), &want.nets);
                if !drag(router, i, middle, to) {
                    router.cancel();
                    break;
                }
                let more = length_of(board, &router.changes(), &want.nets) - before;
                if want.allows(want.length + more as i64) && let Some(changes) = router.finish(false) {
                    return Some(changes);
                }
                router.cancel();
                if more < missing / 20.0 {
                    break;
                }
                far *= missing / more;
            }
        }
    }
    None
}

fn drag(router: &mut Router, track: usize, from: Pt, to: Pt) -> bool {
    let item = router.items_of(&[Place::Track(track as u32)]).first().copied();
    router.start_drag(Spot { at: from, item }, false) && router.go_to(Spot { at: to, item: None })
}
