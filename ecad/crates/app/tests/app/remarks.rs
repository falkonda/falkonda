//! Remarks at places, and the list of a review.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_remarks::{Remarks, Where};
use std::path::PathBuf;

const BLINKER: &str = include_str!("../../courses/blinker.kicad_pcb");

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> (Folder, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-app-remarks-{name}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.kicad_pcb");
    std::fs::write(&file, BLINKER).unwrap();
    (Folder(dir), file)
}

fn kept(p: &Person) -> Vec<ecad_remarks::Remark> {
    Remarks::load(&p.doc().path).unwrap().all()
}

/// The middle of a part, in millimetres.
fn middle(p: &Person, name: &str) -> [f64; 2] {
    let at = p.doc().board.footprint(name).unwrap().transform.translate;
    [f64::from(at.x) / 1e6, f64::from(at.y) / 1e6]
}

#[test]
fn a_remark_is_put_on_a_part_answered_and_done() {
    let (_dir, file) = folder("part");
    let mut p = Person::at(Document::open(&file).unwrap());
    p.does(Event::Mods(Mods { shift: true, ..Mods::default() }));
    p.presses(Key::F9);
    p.does(Event::Mods(Mods::default()));
    p.wait(0.5);
    p.clicks_button("New remark");
    let [x, y] = middle(&p, "R1");
    p.wait(0.5);
    p.clicks(x, y);
    p.types("Is 10 k right?");
    p.presses(Key::Enter);
    let all = kept(&p);
    assert_eq!((all.len(), all[0].text.as_str()), (1, "Is 10 k right?"));
    let place = all[0].place.as_ref().unwrap();
    assert_eq!((&place.on, place.with.as_ref().unwrap().name.as_str()), (&Where::Front, "R1"));
    assert!(p.doc().selection.is_empty() && !p.app.is_unsaved());
    p.wait(0.5);
    assert_eq!(p.app.remark_signs().len(), 1);

    // It is open now, so its buttons are there.
    p.clicks_button("answer remark");
    p.types("Yes, see the data sheet");
    p.presses(Key::Enter);
    p.clicks_button("remark done");
    let all = kept(&p);
    assert_eq!((all[0].answers[0].text.as_str(), all[0].done.is_some()), ("Yes, see the data sheet", true));

    // Escape and nothing typed leave nothing behind.
    p.clicks_button("remark about everything");
    p.presses(Key::Enter);
    p.clicks_button("New remark");
    p.presses(Key::Escape);
    p.clicks(x, y);
    assert_eq!(kept(&p).len(), 1);
}

#[test]
fn a_sign_opens_its_remark_and_goes_along_with_the_part() {
    let (_dir, file) = folder("sign");
    let board = ecad_board::Board::open(&file).unwrap();
    let u1 = board.footprint("U1").unwrap();
    let mut all = Remarks::default();
    let place = ecad_remarks::on_board(&board, u1.transform.translate, false, Some(u1));
    let what = |place, text: &str| ecad_remarks::What::Remark { place, text: text.into() };
    all.add(&file, ecad_remarks::Event::new("Ann", what(Some(place), "Turn it"))).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Remarks);
    p.wait(1.0);
    let was = p.app.remark_signs()[0];
    // On the other side there is no sign.
    p.app.run(Command::Flip);
    p.wait(1.0);
    assert!(p.app.remark_signs().is_empty());
    p.app.run(Command::Flip);
    p.wait(1.0);
    p.does(Event::Pointer(was.map(f64::from)));
    p.does(Event::Press(ecad_app::input::Button::Left));
    p.does(Event::Release(ecad_app::input::Button::Left));
    p.wait(0.2);
    assert!(p.app.place_of_button("remark done").is_some(), "a click on the sign opens it");
    // Somebody else writes something meanwhile.
    all.add(&file, ecad_remarks::Event::new("Ben", what(None, "Good work"))).unwrap();
    p.wait(3.0);
    assert_eq!(p.app.remarks.remarks().len(), 2);
}

#[test]
fn a_review_is_ticked_and_notices_changes() {
    let (_dir, file) = folder("review");
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Review);
    p.wait(0.5);
    let first = p.app.remarks.review().points.iter().find(|q| q.id == "board-size").unwrap().clone();
    assert!(first.tick.is_none());
    p.clicks_button(&format!("review point {}", first.id));
    p.clicks_button("point right");
    p.wait(0.2);
    assert_eq!(p.app.remarks.review().settled(), 1);
    // A part moves, so that the size has to be looked at again.
    let [x, y] = middle(&p, "R1");
    p.app.run(Command::Fit);
    p.wait(1.0);
    p.clicks(x, y);
    p.presses(Key::Left);
    p.wait(1.0);
    assert_eq!(p.app.remarks.review().settled(), 0);
    let find = |p: &Person| p.app.remarks.review().points.iter().find(|q| q.id == "board-size").unwrap().clone();
    assert!(find(&p).tick.unwrap().is_old);
    p.command('z');
    p.wait(1.0);
    assert!(!find(&p).tick.unwrap().is_old, "it is as it was");
    // Wrong needs a reason, and leads to a remark at the place.
    p.clicks_button("point wrong");
    p.types("4 mm too long");
    p.presses(Key::Enter);
    p.clicks_button("point to place");
    p.wait(0.5);
    p.clicks(x, y);
    p.presses(Key::Enter);
    assert_eq!(kept(&p)[0].text, "4 mm too long");
}

#[test]
fn what_is_open_is_told_before_the_files_are_made() {
    let (_dir, file) = folder("make");
    let mut all = Remarks::default();
    let place = None;
    for what in [
        ecad_remarks::What::Remark { place, text: "Wait for the plug".into() },
        ecad_remarks::What::Tick { to: "board-size".into(), how: ecad_remarks::How::Wrong, seen: String::new(), text: "Too long".into() },
    ] {
        all.add(&file, ecad_remarks::Event::new("Ann", what)).unwrap();
    }
    let mut p = Person::at(Document::open(&file).unwrap());
    let told = p.asks_for_files();
    assert!(told.iter().any(|t| t.starts_with("1 remark is still open")), "{told:?}");
    assert!(told.iter().any(|t| t.starts_with("1 point of the review is wrong")), "{told:?}");
}
