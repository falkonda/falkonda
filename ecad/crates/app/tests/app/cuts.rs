//! Slots, square ends of tracks, and keep-outs from drawings.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::facts::Unit;
use ecad_app::input::Key;
use ecad_app::settings::Setting;
use ecad_board::{Board, PadKind};
use ecad_geom::pt;
use ecad_scene::Source;

const BOARD: &str = r#"(kicad_pcb (version 20240108) (generator "test")
  (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (36 "B.SilkS" user) (37 "F.SilkS" user) (44 "Edge.Cuts" user) (49 "F.Fab" user))
  (net 0 "") (net 1 "GND") (net 2 "RF")
  (gr_rect (start 0 0) (end 80 60) (stroke (width 0.1)) (fill none) (layer "Edge.Cuts") (uuid "edge"))
  (gr_circle (center 60 40) (end 66 40) (stroke (width 0.2)) (fill none) (layer "F.SilkS") (uuid "ring"))
  (segment (start 10 20) (end 30 20) (width 3) (layer "F.Cu") (net 2) (uuid "t1"))
  (segment (start 30 20) (end 40 30) (width 3) (layer "F.Cu") (net 2) (uuid "t2")))"#;

fn person() -> Person {
    Person::at(Document::new("board.kicad_pcb".into(), Board::parse(BOARD).unwrap()))
}

fn item(p: &Person, is_it: impl Fn(Source) -> bool) -> Target {
    let all = 0..p.doc().scene.items.len() as u32;
    Target::Item(all.into_iter().find(|&i| is_it(p.doc().item(i).source)).unwrap())
}

#[test]
fn a_slot_takes_two_clicks_and_the_next_one_is_as_wide() {
    let mut p = person();
    p.app.run(Command::Slot);
    p.clicks(20.0, 40.0);
    p.clicks(20.0, 50.0);
    let slot = |p: &Person, i: usize| p.doc().board.footprints[i].pads[0].clone();
    let size = |p: &Person, i| slot(p, i).drill.unwrap().size;
    assert_eq!(size(&p, 0), pt(11_000_000, 1_000_000));
    assert_eq!(slot(&p, 0).kind, PadKind::Mechanical);
    assert_eq!(p.has(), ["Slot  11 mm × 1 mm"]);
    // Beside it one changes the width, and puts metal inside.
    assert!(p.app.set_directly(&Setting::Width, "2"));
    assert_eq!(size(&p, 0), pt(12_000_000, 2_000_000));
    assert!(p.app.set_directly(&Setting::Net, "GND"));
    assert_eq!(slot(&p, 0).kind, PadKind::ThroughHole);
    assert_eq!(p.doc().board.nets[slot(&p, 0).net.0 as usize], "GND");
    assert!(!p.app.set_directly(&Setting::Width, "0"));
    p.app.run(Command::Slot);
    p.clicks(40.0, 50.0);
    p.clicks(50.0, 50.0);
    assert_eq!(size(&p, 1), pt(12_000_000, 2_000_000));
    // One step each.
    p.command('z');
    assert_eq!(p.doc().board.footprints.len(), 1);
}

#[test]
fn a_track_gets_square_ends_by_a_tick_or_the_command() {
    let mut p = person();
    let track = item(&p, |s| s == Source::Track(0));
    p.app.select(vec![track]);
    assert_eq!(p.doc().setting(track, &Setting::SquareEnds, Unit::default()), "no");
    assert!(p.app.set_directly(&Setting::SquareEnds, "yes"));
    assert_eq!(p.doc().board.tracks[0].start, pt(11_500_000, 20_000_000));
    assert_eq!(p.doc().board.tracks[0].end, pt(30_000_000, 20_000_000), "the other end goes on");
    assert_eq!(p.doc().setting(p.doc().selection[0], &Setting::SquareEnds, Unit::default()), "yes");
    p.app.run(Command::SquareEnds);
    assert_eq!(p.doc().board.tracks[0].start, pt(10_000_000, 20_000_000));
    assert_eq!(p.doc().board.shapes.len(), 2);
    p.app.select(Vec::new());
    p.app.run(Command::SquareEnds);
    assert!(p.app.notice.as_ref().unwrap().text.contains("Select a track"));
}

#[test]
fn the_solder_mask_over_a_track_opens_and_closes() {
    let mut p = person();
    p.app.run(Command::BareTracks);
    assert!(p.app.notice.as_ref().unwrap().text.contains("Select tracks"));
    let track = item(&p, |s| s == Source::Track(0));
    p.app.select(vec![track]);
    assert_eq!(p.doc().setting(track, &Setting::Bare, Unit::default()), "no");
    p.app.run(Command::BareTracks);
    assert!(p.app.notice.as_ref().unwrap().text.contains("1 track is bare"));
    assert!(p.doc().board.tracks[0].mask_opening && !p.doc().board.tracks[1].mask_opening);
    assert_eq!(p.doc().setting(p.doc().selection[0], &Setting::Bare, Unit::default()), "yes");
    assert!(p.app.set_directly(&Setting::Bare, "no"));
    assert!(!p.doc().board.tracks[0].mask_opening);
    p.command('z');
    assert!(p.doc().board.tracks[0].mask_opening);
}

#[test]
fn a_drawing_becomes_an_area_to_keep_free() {
    let mut p = person();
    let edge = item(&p, |s| s == Source::Shape(0));
    p.app.select(vec![edge]);
    p.app.run(Command::KeepDrawings);
    assert_eq!(p.doc().board.zones.len(), 0, "the edge stays");
    let ring = item(&p, |s| s == Source::Shape(1));
    p.app.select(vec![ring]);
    p.app.run(Command::KeepDrawings);
    let b = &p.doc().board;
    assert_eq!((b.zones.len(), b.shapes.len()), (1, 1));
    let k = b.zones[0].keepout.unwrap();
    assert!(k.tracks && k.vias && k.copper && !k.pads);
    assert_eq!(b.zones[0].layers.iter().count(), 2);
    p.presses(Key::Escape);
}
