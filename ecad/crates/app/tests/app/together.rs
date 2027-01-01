//! All boards of a product in one case, in the window.

use crate::encased::device::set::{RIGHT, write_set};
use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Event;
use ecad_enclosure::{About, How, Level, Setup};
use ecad_product::Product;
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-together-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    // The cable to the board at the side is far too short.
    write_set(&folder, 30.0, RIGHT).unwrap();
    folder
}

fn person(folder: &Path) -> Person {
    let mut p = Person::at(Document::open(&folder.join("main.kicad_pcb")).unwrap());
    p.app.run(Command::Product);
    p.does(Event::File(folder.join("set.ecad_product")));
    p.waits_until("the product", |p| p.app.shown_product().is_some_and(|s| s.0.boards.len() == 3));
    p.wait(0.3);
    p
}

fn clicks(p: &mut Person, button: &str) {
    p.wait(0.4);
    p.clicks_button(button);
    p.wait(0.4);
}

fn waits(p: &mut Person) {
    p.wait(0.1);
    p.waits_until("the case", |p| p.app.boards_in_case().is_some_and(|c| c.1.is_some()) && !p.app.is_busy_with_case());
    p.wait(0.4);
}

fn cable(p: &Person) -> Option<Level> {
    let packed = p.app.boards_in_case().expect("a case").0;
    packed.findings.iter().map(|f| &f.finding).filter(|f| f.about == About::Cable).map(|f| f.level).max()
}

fn kept(folder: &Path) -> Setup {
    Setup::load(&folder.join("set.ecad_product")).expect("it is kept").unwrap()
}

#[test]
fn a_person_puts_three_boards_into_a_case() {
    let folder = folder("three");
    let mut p = person(&folder);
    clicks(&mut p, "to the case");
    p.does(Event::File(folder.join("case.step")));
    waits(&mut p);
    let (packed, warm) = p.app.boards_in_case().unwrap();
    assert!(packed.boards.iter().all(Option::is_some) && packed.boards[1].as_ref().unwrap().how == How::Plugged);
    // Half a watt on a small board: it is told that this is too much for it.
    let warm = warm.unwrap().as_ref().unwrap();
    assert!(warm.hot.iter().any(|f| f.board == Some(1) && f.finding.title.contains("R1")), "{:#?}", warm.hot);
    assert_eq!(kept(&folder).file, "case.step");

    // One click makes the cable long enough, one more takes that back.
    assert_eq!(cable(&p), Some(Level::Wrong));
    let long = |p: &Person| p.app.shown_product().map(|s| s.0.links[1].cable().unwrap().length_mm);
    clicks(&mut p, "lengthen cable 1");
    waits(&mut p);
    assert!(long(&p) > Some(38.0) && cable(&p) < Some(Level::Doubt), "{:?} {:?}", long(&p), cable(&p));
    let file = Product::open(&folder.join("set.ecad_product")).unwrap();
    assert_eq!(file.links[1].cable().map(|c| c.length_mm), long(&p));

    // The board at the side a little higher. The two that are plugged together stay.
    let at = |p: &Person| p.app.boards_in_case().unwrap().0.boards.iter().map(|b| b.as_ref().map(|b| b.seat.origin)).collect::<Vec<_>>();
    let before = at(&p);
    clicks(&mut p, "board in case side");
    clicks(&mut p, "more Height");
    waits(&mut p);
    let now = at(&p);
    assert_eq!(now[..2], before[..2]);
    assert!((now[2].unwrap()[2] - before[2].unwrap()[2] - 1.0).abs() < 1e-6, "{before:?} {now:?}");
    assert_eq!(kept(&folder).boards.len(), 1);
    clicks(&mut p, "Find its place again here");
    waits(&mut p);
    assert_eq!(at(&p), before);
    // One of two that are plugged together takes the other along.
    clicks(&mut p, "all boards");
    clicks(&mut p, "board in case top");
    clicks(&mut p, "more Height");
    waits(&mut p);
    let now = at(&p);
    assert!((0..2).all(|b| (now[b].unwrap()[2] - before[b].unwrap()[2] - 1.0).abs() < 1e-6), "{before:?} {now:?}");

    // One board is not in this case, and then it is.
    clicks(&mut p, "all boards");
    clicks(&mut p, "board in case side");
    clicks(&mut p, "It is not in this case here");
    waits(&mut p);
    assert!(at(&p)[2].is_none() && kept(&folder).outside == ["side"]);
    clicks(&mut p, "into the case");
    waits(&mut p);
    assert!(at(&p)[2].is_some() && kept(&folder).outside.is_empty());

    // Without the case all is as it was, and the file stays.
    clicks(&mut p, "all boards");
    clicks(&mut p, "take the case away");
    assert!(p.app.boards_in_case().is_none() && !Setup::path(&folder.join("set.ecad_product")).exists() && folder.join("case.step").exists());
    std::fs::remove_dir_all(folder).unwrap();
}

/// From the page of one board one gets to all of them, and its case comes along.
#[test]
fn the_case_of_one_board_is_offered() {
    let folder = folder("one");
    let mut p = Person::at(Document::open(&folder.join("main.kicad_pcb")).unwrap());
    p.app.run(Command::Encase);
    clicks(&mut p, "boards in case 0");
    assert!(p.app.boards_in_case().is_none());
    let main = folder.join("main.kicad_pcb");
    let mut own = Setup::default();
    own.choose(&main, &folder.join("case.step"));
    own.save(&main).unwrap();
    let mut p = person(&folder);
    clicks(&mut p, "to the case");
    clicks(&mut p, "take case.step");
    waits(&mut p);
    assert!(p.app.boards_in_case().unwrap().0.boards.iter().all(Option::is_some));
    std::fs::remove_dir_all(folder).unwrap();
}
