//! The drawings of a board for paper, changed on their page.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key};
use ecad_board::Board;
use ecad_drawing::{Changes, Drawing, Sort};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn waits(p: &mut Person) {
    p.wait(0.01);
    for _ in crate::person::patience() {
        if p.app.drawn_sheets().is_some_and(|s| !s.is_empty()) {
            // Once more, so that all is where the new drawing has it.
            return p.wait(0.01);
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

/// The page on the board of the first course, in a folder of its own.
fn opened(name: &str) -> (Person, PathBuf) {
    let folder = std::env::temp_dir().join(format!("ecad-sheets-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.kicad_pcb");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("courses/blinker.kicad_pcb"), &file).unwrap();
    let mut p = Person::at(Document::new(file.clone(), Board::open(&file).unwrap()));
    p.app.run(Command::Drawings);
    waits(&mut p);
    (p, file)
}

fn sheet(p: &Person) -> Arc<Drawing> {
    let key = p.app.open_sheet().unwrap();
    p.app.drawn_sheets().unwrap().iter().find(|d| d.key == key).unwrap().clone()
}

/// A place of the board on its first view, on the screen.
fn at(p: &Person, x: f64, y: f64) -> [f64; 2] {
    let d = sheet(p);
    let v = d.pieces.iter().find_map(|p| p.view).unwrap();
    let [x, y] = v.at(ecad_geom::Vec2::new(x * 1e6, y * 1e6));
    p.app.place_on_sheet(x, y).unwrap()
}

/// Both in pixels.
fn drags(p: &mut Person, from: [f64; 2], to: [f64; 2]) {
    p.does(Event::Pointer(from));
    p.does(Event::Press(Button::Left));
    p.does(Event::Pointer(to));
    p.does(Event::Release(Button::Left));
    waits(p);
}

fn clicks(p: &mut Person, at: [f64; 2]) {
    drags(p, at, at);
}

fn pad(p: &Person, part: &str, i: usize) -> [f64; 2] {
    let f = p.doc().board.footprints.iter().find(|f| f.reference() == part).unwrap();
    [f.pads[i].position.x, f.pads[i].position.y].map(|v| f64::from(v) / 1e6)
}

#[test]
fn a_size_and_a_note_are_added_and_kept() {
    let (mut p, file) = opened("size");
    let kept = || Changes::beside(&file).unwrap();
    assert!(!Changes::file(&file).exists());

    p.clicks_button("drawing Size");
    let (a, b) = (pad(&p, "J1", 0), pad(&p, "J1", 1));
    let (from, to) = (at(&p, a[0], a[1]), at(&p, b[0], b[1]));
    clicks(&mut p, from);
    clicks(&mut p, to);
    // To the right of both.
    clicks(&mut p, [from[0] + 60.0, (from[1] + to[1]) / 2.0]);
    let d = sheet(&p);
    let size = d.piece("size 1").unwrap_or_else(|| panic!("{:?}", p.app.wrong_with_sheets()));
    assert_eq!((size.name.as_str(), size.sort), ("2.54", Sort::Size));
    assert_eq!(kept().sheets[0].added.len(), 1);

    // Nothing is there to measure from.
    let nowhere = p.app.place_on_sheet(d.size[0] - 30.0, d.size[1] / 2.0).unwrap();
    clicks(&mut p, nowhere);
    assert!(p.app.wrong_with_sheets().unwrap().contains("no corner, hole or pad"));

    p.clicks_button("drawing Note");
    clicks(&mut p, from);
    clicks(&mut p, [from[0] + 90.0, from[1] - 60.0]);
    p.types("5 V only");
    p.presses(Key::Enter);
    waits(&mut p);
    assert_eq!(sheet(&p).piece("note 1").unwrap().name, "5 V only");

    p.command('z');
    waits(&mut p);
    assert_eq!(sheet(&p).piece("note 1").unwrap().name, "Note");
    p.command('z');
    p.command('z');
    waits(&mut p);
    assert!(sheet(&p).piece("size 1").is_none() && !Changes::file(&file).exists());
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn things_are_dragged_nudged_and_taken_off() {
    let (mut p, file) = opened("drag");
    let place = |p: &Person| sheet(p).piece("notes").map(|n| n.at);
    let was = place(&p).unwrap();
    let middle = sheet(&p).piece("notes").unwrap().area.middle();
    let from = p.app.place_on_sheet(middle[0], middle[1]).unwrap();
    let to = p.app.place_on_sheet(middle[0] - 40.0, middle[1] + 60.0).unwrap();
    drags(&mut p, from, to);
    let now = place(&p).unwrap();
    assert!((now[0] - was[0] + 40.0).abs() < 0.6 && (now[1] - was[1] - 60.0).abs() < 0.6, "{was:?} {now:?}");
    for _ in 0..3 {
        p.presses(Key::Right);
    }
    waits(&mut p);
    assert!((place(&p).unwrap()[0] - now[0] - 3.0).abs() < 0.01);
    // All of the nudges are one step, and the drag is another.
    p.command('z');
    waits(&mut p);
    assert_eq!(place(&p), Some(now));
    p.command('z');
    waits(&mut p);
    assert_eq!(place(&p), Some(was));

    clicks(&mut p, from);
    p.presses(Key::Delete);
    waits(&mut p);
    assert!(place(&p).is_none());
    p.clicks_button("bring back notes");
    waits(&mut p);
    assert_eq!(place(&p), Some(was));
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_sheet_of_ones_own_gets_views_a_detail_and_a_table() {
    let (mut p, file) = opened("own");
    p.clicks_button("new sheet");
    waits(&mut p);
    assert_eq!(p.app.open_sheet(), Some("own 1"));
    assert!(sheet(&p).pieces.is_empty());
    p.clicks_button("put on sheet Parts on the front");
    waits(&mut p);
    assert!(sheet(&p).piece("view 1").is_some());

    // A box around a part.
    p.clicks_button("drawing Detail");
    let [x, y] = pad(&p, "R1", 0);
    let (a, b) = (at(&p, x - 1.5, y - 1.5), at(&p, x + 1.5, y + 3.5));
    drags(&mut p, a, b);
    let d = sheet(&p);
    let detail = d.piece("view 2").unwrap_or_else(|| panic!("{:?}", p.app.wrong_with_sheets()));
    assert_eq!(detail.name, "Detail A");

    // It is as large as one says.
    let wide = detail.area.size()[0];
    p.clicks_button("smaller view");
    waits(&mut p);
    assert!(sheet(&p).piece("view 2").unwrap().area.size()[0] < wide);

    p.presses(Key::Escape);
    p.wait(0.01);
    p.clicks_button("put on sheet All parts");
    waits(&mut p);
    assert!(sheet(&p).piece("table 1").is_some());

    p.clicks_button("Make the PDF");
    waits(&mut p);
    assert!(std::fs::read(file.with_file_name("a drawings.pdf")).unwrap().starts_with(b"%PDF"));
    p.presses(Key::Escape);
    p.presses(Key::Escape);
    p.wait(0.01);
    assert!(p.app.drawn_sheets().is_none());
    // It is all there when one comes back.
    p.app.run(Command::Drawings);
    waits(&mut p);
    assert_eq!(p.app.drawn_sheets().unwrap().len(), 3);
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}
