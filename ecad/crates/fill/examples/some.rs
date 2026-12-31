//! Whether filling only some zones gives the same copper for them as filling all does.
//!
//! `cargo run --release -p ecad-fill --example some -- SEED BOARD...` fills everything, takes the copper of
//! some zones away again, and fills only those.

use ecad_board::{Board, ZoneFill};
use ecad_fill::{refill, refill_only};
use ecad_sexpr::NodeId;
use rayon::prelude::*;
use std::collections::HashSet;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).expect("a seed");
    let files: Vec<String> = args.collect();
    let all: Vec<[usize; 4]> = files.par_iter().with_max_len(1).map(|f| look(f, seed)).collect();
    let sum = |i: usize| all.iter().map(|a| a[i]).sum::<usize>();
    println!("{} boards, {} zones filled alone, {} differ, {} others made room", sum(0), sum(1), sum(2), sum(3));
}

fn look(file: &str, seed: u64) -> [usize; 4] {
    let Ok(mut board) = Board::open(file.as_ref()) else { return [0; 4] };
    let new = refill(board.clone());
    if board.edit("", |e| new.store(e)).is_err() {
        return [0; 4];
    }
    let mut dice = file.bytes().fold(seed, |h, b| h.wrapping_mul(1_099_511_628_211) ^ u64::from(b));
    let mut is_picked = || {
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (dice >> 33).is_multiple_of(3)
    };
    let zones = board.zones.iter().filter(|z| z.keepout.is_none() && z.teardrop.is_none());
    let some: HashSet<NodeId> = zones.map(|z| z.node).filter(|_| is_picked()).collect();
    if some.is_empty() {
        return [0; 4];
    }
    let fills = |b: &Board| b.zones.iter().map(|z| (z.node, z.fills.clone())).collect::<Vec<(NodeId, Vec<ZoneFill>)>>();
    let before = fills(&board);
    // A few boards never come to rest: filling all of them again changes them too.
    let is_calm = refill(board.clone()).is_empty();
    let taken = board.edit("", |e| some.iter().try_for_each(|n| e.set_fills(*n, &[])));
    assert!(taken.is_ok(), "{file}");
    let start = Instant::now();
    let new = refill_only(board.clone(), &some);
    let took = start.elapsed();
    assert!(board.edit("", |e| new.store(e)).is_ok(), "{file}");
    let after = fills(&board);
    for ((_, a), (node, b)) in before.iter().zip(&after).filter(|(a, b)| a != b) {
        let area = |f: &[ZoneFill]| f.iter().map(|f| f.outline.signed_area().abs() / 1e12).sum::<f64>();
        let z = board.zones.iter().find(|z| z.node == *node).unwrap();
        println!("  priority {}, net {:?}: {} pieces of {:.3} mm² are {} of {:.3}", z.priority, board.nets[z.net.0 as usize], a.len(), area(a), b.len(), area(b));
    }
    let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    if differ > 0 || !new.made_room.is_empty() {
        println!("{file}: {differ} of {} differ, {} made room, {took:.1?}, {}", some.len(), new.made_room.len(), if is_calm { "at rest" } else { "never at rest" });
    }
    [1, some.len(), differ, new.made_room.len()]
}
