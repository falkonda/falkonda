//! Round corners of tracks.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_app::prefs::Prefs;
use ecad_board::Board;

/// Two pads to join, and two tracks side by side that turn off.
const BOARD: &str = r#"(kicad_pcb (version 20260710) (generator "test")
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1)) (fill no) (layer "Edge.Cuts") (uuid "edge"))
  (footprint "R" (layer "F.Cu") (uuid "r1") (at 10 10)
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A") (uuid "a1")))
  (footprint "R" (layer "F.Cu") (uuid "r2") (at 30 18)
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A") (uuid "a2")))
  (segment (start 10 30) (end 45 30) (width 0.25) (layer "F.Cu") (net "B") (uuid "b1"))
  (segment (start 45 30) (end 45 5) (width 0.25) (layer "F.Cu") (net "B") (uuid "b2"))
  (segment (start 10 30.5) (end 45.5 30.5) (width 0.25) (layer "F.Cu") (net "C") (uuid "c1"))
  (segment (start 45.5 30.5) (end 45.5 5) (width 0.25) (layer "F.Cu") (net "C") (uuid "c2")))"#;

fn person() -> Person {
    let mut p = Person::at(Document::new("board.kicad_pcb".into(), Board::parse(BOARD).unwrap()));
    while p.app.is_looking_for_loose() {
        p.wait(0.01);
    }
    p
}

/// The radii of a net's arcs in micrometres.
fn arcs(p: &Person, net: &str) -> Vec<i64> {
    let board = &p.doc().board;
    let own = board.tracks.iter().filter(|t| board.nets[t.net.0 as usize] == net);
    own.filter_map(|t| t.arc()?.circle()).map(|c| (c.radius / 1e3).round() as i64).collect()
}

fn waits_for_the_corners(p: &mut Person) {
    p.wait(0.01);
    while p.app.is_turning_corners() {
        p.wait(0.01);
    }
}

fn lays(p: &mut Person) {
    p.clicks(10.0, 10.0);
    p.waits_for_the_router();
    p.clicks(30.0, 18.0);
    p.waits_for_the_router();
}

#[test]
fn new_tracks_get_round_corners_and_the_choice_is_kept() {
    let mut p = person();
    p.presses(Key::Letter('w'));
    p.clicks_button("Round");
    assert!(p.app.requests.contains(&Request::Prefs));
    lays(&mut p);
    assert_eq!(arcs(&p, "A"), [2000]);
    assert_eq!(Prefs::read(&p.app.prefs.write()), p.app.prefs);

    // Another radius for the next one, and sharp again.
    p.command('z');
    p.presses(Key::Letter('w'));
    p.clicks_button("radius less");
    lays(&mut p);
    assert_eq!(arcs(&p, "A"), [1500]);
    assert!(p.app.prefs.write().contains("corners 1.5\n"));
    assert_eq!(Prefs::read(&p.app.prefs.write()), p.app.prefs);
    p.command('z');
    p.presses(Key::Letter('w'));
    p.clicks_button("Sharp, 45°");
    lays(&mut p);
    assert_eq!((arcs(&p, "A"), p.app.prefs.curves), (Vec::new(), None));
    assert!(p.doc().board.tracks.len() > 4);
}

#[test]
fn tracks_on_the_board_become_round_and_sharp_again() {
    let mut p = person();
    // Only the one that is selected.
    p.clicks(20.0, 30.0);
    p.clicks_button("round corners");
    waits_for_the_corners(&mut p);
    assert_eq!(p.app.notice.as_ref().unwrap().text, "Made 1 corner round");
    assert_eq!((arcs(&p, "B"), arcs(&p, "C")), (vec![2000], vec![]));
    p.command('z');
    assert!(arcs(&p, "B").is_empty());

    // All, the outer one around the inner one.
    p.presses(Key::Escape);
    p.app.run(Command::RoundOff);
    waits_for_the_corners(&mut p);
    assert_eq!((arcs(&p, "B"), arcs(&p, "C")), (vec![2000], vec![2500]));
    p.app.run(Command::SquareOff);
    waits_for_the_corners(&mut p);
    assert_eq!(p.app.notice.as_ref().unwrap().text, "Made 2 corners sharp");
    assert!(arcs(&p, "B").is_empty() && arcs(&p, "C").is_empty());
    p.app.run(Command::SquareOff);
    waits_for_the_corners(&mut p);
    assert_eq!(p.app.notice.as_ref().unwrap().text, "The tracks have no round corners");
}
