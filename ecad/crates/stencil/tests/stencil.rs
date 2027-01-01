//! The body has to be closed, or a slicer fills the openings.

use ecad_board::Board;
use ecad_stencil::{How, stencil};
use std::collections::HashMap;

fn board(apart: f64, size: f64) -> Board {
    let pad = |n: usize, x: f64| format!("(pad \"{n}\" smd rect (at {x} 0) (size {size} 1) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\") (net \"\"))");
    let text = format!(
        "(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (35 \"F.Paste\" user) (34 \"B.Paste\" user)) (gr_rect (start 0 0) (end 20 10) (stroke (width 0.1)) (layer \"Edge.Cuts\")) (footprint \"R\" (layer \"F.Cu\") (at 5 5) {} {}))",
        pad(1, 0.0),
        pad(2, apart)
    );
    Board::parse(&text).unwrap()
}

fn triangles(stl: &[u8]) -> Vec<[[f32; 3]; 3]> {
    let count = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    assert_eq!(stl.len(), 84 + 50 * count);
    let number = |at: usize| f32::from_le_bytes(stl[at..at + 4].try_into().unwrap());
    (0..count).map(|t| [0, 1, 2].map(|p| [0, 1, 2].map(|k| number(84 + 50 * t + 12 + 12 * p + 4 * k)))).collect()
}

fn volume(all: &[[[f32; 3]; 3]]) -> f64 {
    let one = |[a, b, c]: &[[f32; 3]; 3]| {
        let v = [a, b, c].map(|p| p.map(f64::from));
        (v[0][0] * (v[1][1] * v[2][2] - v[1][2] * v[2][1]) - v[0][1] * (v[1][0] * v[2][2] - v[1][2] * v[2][0]) + v[0][2] * (v[1][0] * v[2][1] - v[1][1] * v[2][0])) / 6.0
    };
    all.iter().map(one).sum()
}

/// Each edge belongs to two triangles that run along it in opposite ways.
fn open_edges(all: &[[[f32; 3]; 3]]) -> usize {
    let mut edges: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
    for t in all {
        for i in 0..3 {
            let [a, b] = [t[i], t[(i + 1) % 3]].map(|p| p.map(f32::to_bits));
            *edges.entry([a, b]).or_default() += 1;
            *edges.entry([b, a]).or_default() -= 1;
        }
    }
    edges.values().filter(|n| **n != 0).count()
}

#[test]
fn the_body_is_closed_and_as_large_as_it_should_be() {
    for wall in [5_000_000, 0] {
        let s = stencil(&board(3.0, 1.0), How { wall, ..How::default() }).unwrap();
        assert_eq!((s.count(), s.thin, s.narrow), (2, 0, 0));
        let all = triangles(&s.stl("test"));
        assert_eq!(open_edges(&all), 0, "{wall}");
        let (gap, w) = (0.2, if wall > 0 { 5.0 } else { 1.0 });
        // A rectangle with round corners.
        let grown = |by: f64| 20.0 * 10.0 + 60.0 * by + std::f64::consts::PI * by * by;
        let plate = (grown(gap + w) - 2.0) * 0.2;
        let rim = if wall > 0 { (grown(gap + w) - grown(gap)) * 1.2 } else { 0.0 };
        assert!((volume(&all) - plate - rim).abs() < 0.5, "{} {}", volume(&all), plate + rim);
    }
}

#[test]
fn the_front_is_mirrored_and_the_back_is_empty() {
    let b = board(3.0, 1.0);
    assert!(stencil(&b, How { is_back: true, ..How::default() }).is_none());
    let s = stencil(&b, How::default()).unwrap();
    // The pads lie at 5 and 8 mm from the left of the board, so from the other side they are at its right.
    let all = triangles(&s.stl("test"));
    let inside = all.iter().flatten().filter(|p| p[2] == 0.0 && p[1] > 8.0 && p[1] < 12.0 && p[0] > 7.0 && p[0] < 24.0);
    let [least, most] = inside.fold([f32::MAX, f32::MIN], |r, p| [r[0].min(p[0]), r[1].max(p[0])]);
    assert!((least - 16.7).abs() < 0.01 && (most - 20.7).abs() < 0.01, "{least} {most}");
    assert!(s.svg().contains("width=\"20.4mm\""), "{}", &s.svg()[..200]);
}

#[test]
fn it_says_what_a_printer_can_not_do() {
    let s = stencil(&board(0.5, 0.25), How::default()).unwrap();
    assert_eq!((s.count(), s.thin, s.narrow), (2, 1, 2));
}

#[test]
fn rows_of_pads_close_too() {
    let pads: String = (0..60).map(|n| format!("(pad \"{n}\" smd roundrect (at {} {}) (size 0.6 1.5) (layers \"F.Cu\" \"F.Paste\") (roundrect_rratio 0.25) (net \"\"))", n % 12 * 2, n / 12 * 4)).collect();
    let text = format!(
        "(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (25 \"Edge.Cuts\" user) (35 \"F.Paste\" user)) (gr_circle (center 20 20) (end 50 20) (stroke (width 0.1)) (layer \"Edge.Cuts\")) (footprint \"R\" (layer \"F.Cu\") (at 10 10) {pads}))"
    );
    let s = stencil(&Board::parse(&text).unwrap(), How::default()).unwrap();
    assert_eq!(s.count(), 60);
    assert_eq!(open_edges(&triangles(&s.stl("test"))), 0);
}
