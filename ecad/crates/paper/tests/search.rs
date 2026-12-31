//! The text of a board can be found in its PDF. Read with a reader that shares nothing with the
//! writer.

use ecad_board::Board;
use ecad_datasheet::{Word, read};
use ecad_paper::pages::{Style, each_layer};
use ecad_paper::{pdf, svg};

const BOARD: &str = r#"(kicad_pcb (version 20260710)
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (7 "B.SilkS" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (footprint "a:b" (layer "F.Cu") (at 10 10)
        (property "Reference" "R101" (at 0 0) (layer "F.SilkS") (effects (font (size 1 1))))
        (property "Value" "4k7" (at 20 0 90) (layer "F.SilkS") (effects (font (size 1 1)))))
    (footprint "a:b" (layer "B.Cu") (at 10 30)
        (property "Reference" "C202" (at 0 0) (layer "B.SilkS") (effects (font (size 1 1)) (justify mirror)))
        (property "Value" "100n" (at 20 0 90) (layer "B.SilkS") (effects (font (size 1 1)) (justify mirror)))))"#;

/// The words of each page, and the middle of the board there, in points.
fn pages(back: bool) -> Vec<(Vec<Word>, (f64, f64))> {
    let board = Board::parse(BOARD).unwrap();
    let scene = ecad_scene::build(&board);
    let all = each_layer(&board, &scene, back, Style { is_black: false, scale: 1.0 });
    let read = read(pdf(&all)).unwrap();
    read.into_iter().map(|p| (p.words, (p.size.0 / 2.0, p.size.1 / 2.0))).collect()
}

/// Whether a word is there, this many millimetres from the middle of the board as the page shows it.
fn is_at((words, middle): &(Vec<Word>, (f64, f64)), text: &str, turns: u8, x: f64, y: f64) -> bool {
    words.iter().any(|w| {
        let at = w.middle();
        let mm = |v: f64| v / 72.0 * 25.4;
        let near = (mm(at.x - middle.0) - x).abs() < 0.5 && (mm(at.y - middle.1) - y).abs() < 0.5;
        w.text == text && w.turns == turns && near
    })
}

#[test]
fn names_and_values_are_found_where_they_are_drawn() {
    let all = pages(false);
    let [front, back] = &*all else { panic!("{all:?}") };
    assert!(is_at(front, "R101", 0, -20.0, -10.0), "{front:?}");
    assert!(is_at(front, "4k7", 1, 0.0, -10.0), "{front:?}");
    // The page shows the back as one sees it, turned over.
    assert!(is_at(back, "C202", 0, 20.0, 10.0), "{back:?}");
    assert!(is_at(back, "100n", 3, 0.0, 10.0), "{back:?}");
}

#[test]
fn they_are_found_too_where_they_are_drawn_in_mirror_writing() {
    let all = pages(true);
    assert!(is_at(&all[0], "R101", 0, 20.0, -10.0), "{:?}", all[0]);
}

#[test]
fn pictures_have_them_too() {
    let board = Board::parse(BOARD).unwrap();
    let scene = ecad_scene::build(&board);
    let all = each_layer(&board, &scene, false, Style { is_black: false, scale: 1.0 });
    assert!(svg(&all[0]).contains(">R101</text>"));
    let back = svg(&all[1]);
    let line = back.lines().find(|l| l.contains(">C202</text>")).unwrap();
    assert!(line.contains("scale(-1 1)"), "turned over twice, so that it reads the right way: {line}");
}
