//! Switches and diodes go where layouts say.

use ecad_board::Board;
use ecad_even::move_all;
use ecad_geom::{Pt, pt};
use ecad_switches::{How, Unread, plan, read, usual_pitch};
use std::time::Duration;

/// Two rows of three, numbered down the columns, so that the order of the numbers is not that of the keys.
fn board() -> Board {
    let mut all = String::new();
    for (i, (row, col)) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2)].into_iter().enumerate() {
        let (n, x) = (i + 1, 200 + 20 * i);
        all += &format!(
            "(footprint \"MX:SW\" (layer \"F.Cu\") (at {x} 20) (property \"Reference\" \"SW{n}\" (at 0 0) (layer \"F.SilkS\"))
              (pad \"\" np_thru_hole circle (at 2.54 5.08) (size 4 4) (drill 4) (layers \"*.Cu\" \"*.Mask\"))
              (pad \"1\" thru_hole circle (at 0 0) (size 2.2 2.2) (drill 1.5) (layers \"*.Cu\" \"*.Mask\") (net \"/COL{col}\"))
              (pad \"2\" thru_hole circle (at 6.35 -2.54) (size 2.2 2.2) (drill 1.5) (layers \"*.Cu\" \"*.Mask\") (net \"N{n}\")))
            (footprint \"D:SOD\" (layer \"F.Cu\") (at {x} 60) (property \"Reference\" \"D{n}\" (at 0 0) (layer \"F.SilkS\"))
              (pad \"1\" smd rect (at -1.6 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"/ROW{row}\"))
              (pad \"2\" smd rect (at 1.6 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"N{n}\")))"
        );
    }
    let text = format!("(kicad_pcb (version 20260710) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (1 \"F.Mask\" user) (3 \"B.Mask\" user) (25 \"Edge.Cuts\" user)) {all})");
    Board::parse(&text).unwrap()
}

fn done(board: &Board, text: &str) -> (Board, ecad_switches::Plan) {
    let plan = plan(board, &read(text).unwrap(), &How { pitch: usual_pitch(board), diodes: true }).unwrap();
    (move_all(board, &plan.moves, "Keyboard", None, Duration::ZERO, false).unwrap().board, plan)
}

/// From the stem of one switch to a hole or a pad of another part, in mm.
fn from(board: &Board, a: &str, b: &str) -> [f64; 2] {
    let at = |name: &str| -> Pt {
        let f = board.footprints.iter().find(|f| f.reference() == name).unwrap();
        match name.starts_with('D') {
            true => pt(f.pads[0].position.x / 2 + f.pads[1].position.x / 2, f.pads[0].position.y / 2 + f.pads[1].position.y / 2),
            false => f.pads[0].position,
        }
    };
    let d = at(b) - at(a);
    [f64::from(d.x) / 1e6, f64::from(d.y) / 1e6].map(|v| (v * 1000.0).round() / 1000.0)
}

#[test]
fn the_matrix_says_which_switch_is_which_key() {
    let old = board();
    // As copied from the page: no list around the rows, names without quotes. The last key is 2 wide.
    let (new, plan) = done(&old, "[\"0,0\",\"0,1\",\"0,2\"],\n[{x:0.25},\"1,0\",\"1,1\",{w:2},\"1,2\"]");
    assert!(plan.by_matrix && plan.open.is_empty() && plan.over.is_empty(), "{plan:?}");
    assert_eq!((plan.switches, plan.diodes), (6, 6));
    assert_eq!(from(&new, "SW1", "SW3"), [19.05, 0.0]);
    assert_eq!(from(&new, "SW1", "SW5"), [38.1, 0.0]);
    assert_eq!(from(&new, "SW1", "SW2"), [4.763, 19.05]);
    assert_eq!(from(&new, "SW1", "SW6"), [19.05 * 2.75, 19.05].map(|v| (v * 1000.0_f64).round() / 1000.0));
    assert_eq!(plan.size, [80_962_500, 38_100_000]);
    // The first one has not moved, and the diodes are on the back, each below its key.
    assert_eq!(new.footprints[0].pads[0].position, old.footprints[0].pads[0].position);
    for n in 1..=6 {
        let d = new.footprints.iter().find(|f| f.reference() == format!("D{n}")).unwrap();
        assert_eq!(d.side, ecad_board::Layer::B_CU);
        assert_eq!(from(&new, &format!("SW{n}"), &format!("D{n}")), [0.0, 7.7]);
    }
}

#[test]
fn a_diode_that_was_placed_shows_the_way_for_the_others() {
    let mut old = board();
    let d = old.footprints.iter().find(|f| f.reference() == "D1").unwrap();
    let (node, at) = (d.node, d.transform.translate);
    old.edit("Show", |e| {
        e.rotate(&[node], at, ecad_geom::Angle(90.0))?;
        e.translate(&[node], pt(208_540_000, 25_080_000) - at)
    })
    .unwrap();
    // The thumb key is turned by 30 degrees around its own corner.
    let (new, _) = done(&old, r#"[{"name":"Small"},["0,0","0,1"],[{"r":30,"rx":4,"ry":3},"0,2"]]"#);
    assert_eq!(from(&new, "SW3", "D3"), from(&old, "SW1", "D1"));
    let d3 = new.footprints.iter().find(|f| f.reference() == "D3").unwrap();
    assert_eq!((d3.side, d3.transform.rotate.0), (ecad_board::Layer::F_CU, 90.0));
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let want = [4.0 + 0.5 * cos - 0.5 * sin - 0.5, 3.0 + 0.5 * sin + 0.5 * cos - 0.5].map(|v| v * 19.05);
    let is = from(&new, "SW1", "SW5");
    assert!((is[0] - want[0]).abs() < 0.002 && (is[1] - want[1]).abs() < 0.002, "{is:?} {want:?}");
    let sw5 = new.footprints.iter().find(|f| f.reference() == "SW5").unwrap();
    assert!((sw5.transform.rotate.0 - 330.0).abs() < 1e-6 || (sw5.transform.rotate.0 + 30.0).abs() < 1e-6, "{}", sw5.transform.rotate.0);
    // The diode turns along: seen along the key it lies where the first one does.
    let (by, first) = (from(&new, "SW5", "D5"), from(&old, "SW1", "D1"));
    assert!((by[0].hypot(by[1]) - first[0].hypot(first[1])).abs() < 0.002);
}

#[test]
fn files_of_via_and_qmk_are_read_and_what_is_left_open_is_told() {
    let via = r#"{"name":"V","matrix":{"rows":1,"cols":3},"layouts":{"labels":["Split"],"keymap":[["0,0\n\n\n0,0",{"w":2},"0,1\n\n\n0,1","0,2",{"d":true},"Logo"]]}}"#;
    let layout = read(via).unwrap();
    assert_eq!((layout.name.as_str(), layout.keys.len(), layout.others), ("V", 2, 1));
    let qmk = r#"{"keyboard_name":"Q","layouts":{"LAYOUT":{"layout":[{"matrix":[0,1],"x":0,"y":0},{"matrix":[1,1],"x":0,"y":1.5,"h":2},{"matrix":[4,4],"x":5,"y":0,"label":"Mute"}]},"LAYOUT_small":{"layout":[]}}}"#;
    let (new, plan) = done(&board(), qmk);
    assert!(plan.by_matrix);
    assert_eq!(plan.open, ["Mute"]);
    assert_eq!(plan.over, ["SW1", "SW2", "SW5", "SW6"]);
    assert_eq!(from(&new, "SW3", "SW4"), [0.0, 38.1]);
    // Without a matrix it goes by the numbers.
    let (new, plan) = done(&board(), r#"[["Esc","Q"],["A","S","D","F","G"]]"#);
    assert!(!plan.by_matrix && plan.open == ["G"]);
    assert_eq!(from(&new, "SW1", "SW2"), [19.05, 0.0]);
    assert_eq!(from(&new, "SW1", "SW3"), [0.0, 19.05]);
}

#[test]
fn what_is_no_layout_is_refused() {
    assert_eq!(read("[[\"a\""), Err(Unread::Damaged));
    assert_eq!(read(""), Err(Unread::Damaged));
    assert_eq!(read("{\"a\": 1}"), Err(Unread::NoLayout));
    assert_eq!(read(&"[".repeat(100_000)), Err(Unread::Damaged));
}
