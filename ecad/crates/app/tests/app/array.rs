//! Parts in a circle or a grid, the switches of a keyboard, and the file for repairs.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use ecad_geom::Pt;
use std::fmt::Write;

fn places(p: &Person) -> Vec<[f64; 2]> {
    let mm = |p: Pt| [f64::from(p.x) / 1e6, f64::from(p.y) / 1e6];
    p.doc().board.footprints.iter().map(|f| mm(f.transform.translate)).collect()
}

/// A board in a folder of its own, with what stands on it.
fn on_board(name: &str, parts: &str) -> Person {
    let dir = std::env::temp_dir().join(format!("ecad-array-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "(kicad_pcb (version 20260710) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (25 \"Edge.Cuts\" user))
          (gr_rect (start 0 0) (end 100 80) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) {parts})"
    );
    let file = dir.join("a.kicad_pcb");
    std::fs::write(&file, text).unwrap();
    Person::at(Document::open(&file).unwrap())
}

fn leds(count: usize) -> String {
    let mut all = String::new();
    for i in 1..=count {
        _ = write!(
            all,
            "(footprint \"x:led\" (layer \"F.Cu\") (at {} 40) (property \"Reference\" \"D{i}\" (at 0 0) (layer \"F.SilkS\"))
              (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\")))",
            10 + 6 * i
        );
    }
    all
}

#[test]
fn leds_stand_in_a_ring_and_in_rows() {
    let mut p = on_board("leds", &leds(12));
    p.app.run(Command::Array);
    p.wait(0.1);
    assert!(p.app.place_of_button("array shape In a grid").is_none(), "nothing is selected");
    p.app.run(Command::SelectAll);
    p.app.run(Command::Array);
    p.wait(0.1);
    p.clicks_button("array Radius");
    p.types("15");
    p.presses(Key::Enter);
    p.waits_until("the circle", |p| !p.app.is_lining_up());
    let ring = places(&p);
    let middle = [0, 1].map(|i| ring.iter().map(|p| p[i]).sum::<f64>() / 12.0);
    for (i, [x, y]) in ring.iter().enumerate() {
        let turn = (i as f64 * 30.0).to_radians();
        assert!((x - middle[0] - 15.0 * turn.sin()).abs() < 1e-3 && (y - middle[1] + 15.0 * turn.cos()).abs() < 1e-3, "D{} at {x}, {y}", i + 1);
    }
    let turned = p.doc().board.footprints[3].transform.rotate.0;
    assert!((turned - 270.0).abs() < 1e-6 || (turned + 90.0).abs() < 1e-6, "{turned}");
    p.command('z');
    p.app.run(Command::Array);
    p.wait(0.1);
    p.clicks_button("array shape In a grid");
    p.clicks_button("array Columns");
    p.types("4");
    p.clicks_button("array Across");
    p.types("5");
    p.clicks_button("array Down");
    p.types("7.5");
    p.clicks_button("Place them");
    p.waits_until("the grid", |p| !p.app.is_lining_up());
    let grid = places(&p);
    for (i, [x, y]) in grid.iter().enumerate() {
        assert_eq!([x - grid[0][0], y - grid[0][1]], [5.0 * (i % 4) as f64, 7.5 * (i / 4) as f64], "D{}", i + 1);
    }
}

#[test]
fn switches_go_to_their_keys() {
    let mut all = String::new();
    for i in 1..=4 {
        _ = write!(
            all,
            "(footprint \"x:mx\" (layer \"F.Cu\") (at {} 20) (property \"Reference\" \"SW{i}\" (at 0 0) (layer \"F.SilkS\"))
              (pad \"\" np_thru_hole circle (at 0 0) (size 4 4) (drill 4) (layers \"*.Cu\")) (pad \"1\" thru_hole circle (at -3.8 -2.5) (size 2 2) (drill 1.5) (layers \"*.Cu\") (net \"A{i}\")))",
            20 * i
        );
    }
    let mut p = on_board("keys", &all);
    p.app.run(Command::KeyLayout);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseKeyboard(_))));
    let file = p.doc().path.with_file_name("layout.json");
    std::fs::write(&file, "[[\"Q\",\"W\"],[{\"x\":0.25},\"A\",\"S\"]]").unwrap();
    p.does(Event::File(file));
    p.wait(0.1);
    p.clicks_button("Place them");
    p.waits_until("the keys", |p| !p.app.is_lining_up());
    assert_eq!(places(&p), [[20.0, 20.0], [39.05, 20.0], [24.7625, 39.05], [43.8125, 39.05]]);
    p.command('z');
    assert_eq!(places(&p)[3], [80.0, 20.0]);
    // What holds no keys is told.
    p.app.run(Command::KeyLayout);
    let file = p.doc().path.with_file_name("other.json");
    std::fs::write(&file, "{\"a\": 1}").unwrap();
    p.does(Event::File(file));
    assert!(p.app.notice.as_ref().unwrap().text.contains("there are no keys in it"));
}

#[test]
fn the_file_for_repairs_is_beside_the_board() {
    let mut p = on_board("repair", &leds(2));
    p.app.run(Command::BoardView);
    p.waits_until("the file", |p| p.app.requests.iter().any(|r| matches!(r, Request::Show(_))));
    let text = std::fs::read_to_string(p.doc().path.with_extension("brd")).unwrap();
    assert!(text.contains("PARTS: 2\nD1 ") && text.contains("PINS: 4\n"), "{text}");
}

#[test]
fn a_coil_is_found_for_an_inductance_and_takes_the_place_of_a_part() {
    let part = "(footprint \"x:l\" (layer \"F.Cu\") (at 50 40) (property \"Reference\" \"L1\" (at 0 0) (layer \"F.SilkS\"))
        (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (net \"A\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\") (net \"B\")))";
    let mut p = on_board("coil", part);
    p.app.run(Command::Winding);
    p.wait(0.1);
    p.clicks_button("coil Henries");
    p.types("2.2");
    p.waits_until("the coil", |p| p.app.coil_is_ready());
    p.clicks_button("Put it on the board");
    p.wait(0.1);
    let value = |p: &Person, i: usize| {
        let texts = &p.doc().board.footprints[i].texts;
        texts.iter().find(|t| t.text.ends_with('H')).map(|t| t.text.clone())
    };
    assert_eq!((p.doc().board.footprints.len(), value(&p, 1).as_deref()), (2, Some("2.20uH")));
    // With a coil selected the window makes that one.
    p.command('z');
    p.presses(Key::Escape);
    p.app.run(Command::SelectAll);
    p.app.run(Command::Winding);
    p.wait(0.1);
    p.clicks_button("coil by The turns");
    p.clicks_button("coil Turns");
    p.types("4");
    p.clicks_button("coil both");
    p.waits_until("the coil", |p| p.app.coil_is_ready());
    p.clicks_button("Make L1 of it");
    p.wait(0.1);
    let f = &p.doc().board.footprints[0];
    assert_eq!((p.doc().board.footprints.len(), f.reference(), f.pads.len()), (1, "L1", 3));
    assert!(f.lib_id.contains("N4x2"), "{}", f.lib_id);
}

#[test]
fn files_for_milling_are_written_beside_the_board() {
    let mut p = on_board("mill", &leds(3));
    p.app.run(Command::Mill);
    p.waits_until("the cuts", |p| p.app.mill_is_ready());
    p.clicks_button("mill Cut");
    p.types("0.3");
    p.presses(Key::Tab);
    p.waits_until("the new cuts", |p| p.app.mill_is_ready());
    p.clicks_button("Write the files");
    p.wait(0.1);
    let folder = p.doc().path.with_file_name("a milling");
    let mut names: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["a-front.nc", "a-outline.nc"]);
    let text = std::fs::read_to_string(folder.join("a-front.nc")).unwrap();
    assert!(text.contains("cuts 0.3 mm wide") && text.contains("G21") && text.ends_with("M30\n"), "{text}");
}
