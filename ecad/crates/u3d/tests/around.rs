//! The moving picture, read back by the reader of the crate `gif`.

use ecad_board::Board;
use ecad_compute::{Choice, Compute};
use ecad_space::{Finder, Shelf, Space};
use ecad_u3d::{MARK, Options, Turn};

const BOARD: &str = r#"(kicad_pcb (version 20250513) (generator "t") (general (thickness 1.6)) (paper "A4")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user)) (net 0 "")
    (gr_rect (start 0 0) (end 30 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "1"))
    (gr_rect (start 2 2) (end 12 12) (stroke (width 0) (type solid)) (fill yes) (layer "F.Mask") (uuid "2"))
    (gr_rect (start 2 2) (end 12 12) (stroke (width 0) (type solid)) (fill yes) (layer "F.Cu") (uuid "3")))"#;

/// The pictures as one sees them, and how long each stays.
fn seen(turn: &Turn) -> Vec<(Vec<u8>, u16)> {
    let board = Board::parse(BOARD).unwrap();
    let space = Space::new(&board, &mut Finder::new(ecad_library::Places::default()));
    let shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
    let (gif, _) = ecad_u3d::turning(&board, &space, &shelf, Options::default(), turn);
    assert!(gif.windows(MARK.len()).any(|w| w == MARK.as_bytes()));
    let mut reader = gif::DecodeOptions::new().read_info(&gif[..]).unwrap();
    assert_eq!([reader.width(), reader.height()].map(usize::from), turn.size);
    let palette = reader.global_palette().unwrap().to_vec();
    let (mut now, mut out) = (vec![0; turn.size[0] * turn.size[1] * 3], Vec::new());
    while let Some(f) = reader.read_next_frame().unwrap() {
        for (own, i) in now.chunks_exact_mut(3).zip(f.buffer.iter()) {
            if f.transparent != Some(*i) {
                own.copy_from_slice(&palette[usize::from(*i) * 3..][..3]);
            }
        }
        out.push((now.clone(), f.delay));
    }
    out
}

fn is_copper(c: &[u8]) -> bool {
    c[0] > 120 && i32::from(c[0]) > i32::from(c[2]) + 50
}

#[test]
fn the_board_turns_once_around() {
    let turn = Turn { size: [160, 120], seconds: 2.0, rate: 10.0, ground: [0.0, 0.0, 1.0], ..Turn::default() };
    let all = seen(&turn);
    assert_eq!((all.len(), all.iter().map(|f| u32::from(f.1)).sum::<u32>()), (20, 200));
    // The ground is exactly as asked for, and the board never touches the edge.
    for (p, _) in &all {
        let edge = p[..160 * 3].chunks_exact(3).chain(p[119 * 160 * 3..].chunks_exact(3));
        assert!(edge.into_iter().all(|c| c == [0, 0, 255]));
    }
    // The copper at the left is at the right half a turn later.
    let middle = |p: &[u8]| {
        let at: Vec<usize> = p.chunks_exact(3).enumerate().filter(|(_, c)| is_copper(c)).map(|(i, _)| i % 160).collect();
        assert!(at.len() > 100, "{}", at.len());
        at.iter().sum::<usize>() / at.len()
    };
    let (first, half) = (middle(&all[0].0), middle(&all[10].0));
    assert!(first < 75 && half > 85, "{first} {half}");
}

#[test]
fn both_sides_are_seen_when_it_turns_over() {
    let turn = Turn { size: [160, 120], seconds: 1.0, rate: 10.0, over: true, ..Turn::default() };
    let all = seen(&turn);
    let copper = |i: usize| all[i].0.chunks_exact(3).filter(|c| is_copper(c)).count();
    assert!(copper(0) > 500 && copper(5) < 50, "{} {}", copper(0), copper(5));
    assert!(Turn { tilt: 200.0, ..turn }.check().is_err() && Turn { size: [5000, 20], ..turn }.check().is_err());
}
