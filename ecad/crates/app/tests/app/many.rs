//! Several boards on one sheet.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use ecad_board::Board;
use std::path::Path;
use std::time::Duration;

fn waits(p: &mut Person, until: impl Fn(&Person) -> bool) {
    for _ in crate::person::patience() {
        if until(p) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

#[test]
fn a_sheet_is_chosen_changed_and_written() {
    let folder = std::env::temp_dir().join(format!("ecad-many-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let course = Path::new(env!("CARGO_MANIFEST_DIR")).join("courses/blinker.kicad_pcb");
    let mut p = Person::at(Document::new(folder.join("a.kicad_pcb"), Board::open(&course).unwrap()));
    p.app.run(Command::Many);
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    let count = |p: &Person| p.app.sheet_of_many().unwrap().unwrap().plan.count();
    assert_eq!(count(&p), 30);
    p.presses(Key::Enter);
    waits(&mut p, |p| p.app.has_written_many());
    let made = folder.join("fabrication-panel");
    for name in ["a-panel-gerber.zip", "a-panel.kicad_pcb", "a-panel-all-pos.csv"] {
        assert!(made.join(name).exists(), "{name}");
    }
    let sheet = Board::open(&made.join("a-panel.kicad_pcb")).unwrap();
    assert!(sheet.footprints.iter().any(|f| f.reference() == "30-U1"));
    let list = std::fs::read_to_string(made.join("a-panel-all-pos.csv")).unwrap();
    assert!(list.contains("30-R1") && !list.contains("FID"), "{list}");
    p.presses(Key::Enter);
    assert!(p.app.sheet_of_many().is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Another board comes onto the sheet, is counted and turned, and is there the next day too.
#[test]
fn another_board_comes_onto_the_sheet() {
    let folder = std::env::temp_dir().join(format!("ecad-many-other-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let courses = Path::new(env!("CARGO_MANIFEST_DIR")).join("courses");
    let [own, other] = ["blinker", "light"].map(|n| {
        let to = folder.join(format!("{n}.kicad_pcb"));
        std::fs::copy(courses.join(format!("{n}.kicad_pcb")), &to).unwrap();
        to
    });
    let mut p = Person::at(Document::new(own.clone(), Board::open(&own).unwrap()));
    p.app.run(Command::Many);
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    p.does(Event::File(other.with_extension("kicad_pro")));
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    let of = |p: &Person, d: usize| {
        let plan = &p.app.sheet_of_many().unwrap().unwrap().plan;
        plan.copies.iter().filter(|c| c.design == d).count()
    };
    assert_eq!(of(&p, 0), of(&p, 1), "as many of each as fit");
    let before = of(&p, 1);
    assert!(before > 0);
    p.clicks_button("fewer light");
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    assert_eq!([of(&p, 0), of(&p, 1)], [before, before - 1]);
    // The same board twice is no other board.
    p.does(Event::File(other.clone()));
    p.wait(0.1);
    assert_eq!([of(&p, 0), of(&p, 1)], [before, before - 1]);
    p.presses(Key::Escape);
    assert!(p.app.sheet_of_many().is_none());

    p.app.run(Command::Many);
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    assert_eq!([of(&p, 0), of(&p, 1)], [before, before - 1]);
    p.clicks_button("take off light");
    waits(&mut p, |p| p.app.sheet_of_many().is_some());
    assert_eq!(p.app.sheet_of_many().unwrap().unwrap().plan.count(), 30);
    assert!(!folder.join("blinker.ecad_panel").exists(), "nothing is chosen any more");
    std::fs::remove_dir_all(&folder).unwrap();
}
