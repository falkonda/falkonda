//! The board in its case, in the window.

#[path = "../../../enclosure/tests/common/mod.rs"]
pub mod device;

use crate::person::Person;
use crate::tiny::squeeze;
use ecad_app::app::{Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_enclosure::{Level, Setup};
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-encased-{name}-{}", std::process::id()));
    device::write(&folder, 0.5).unwrap();
    folder
}

fn person(folder: &Path) -> Person {
    let mut p = Person::at(Document::open(&folder.join("device.kicad_pcb")).unwrap());
    p.does(Event::Mods(Mods { shift: true, ..Default::default() }));
    p.presses(Key::F5);
    p.does(Event::Mods(Default::default()));
    p.wait(0.5);
    p
}

fn waits(p: &mut Person) {
    p.waits_until("the case", |p| p.app.in_case().is_some_and(|c| c.1.is_some()) && !p.app.is_busy_with_case());
    p.wait(0.6);
}

/// The first line of all that does not fit.
fn wrong(p: &Person) -> Vec<String> {
    let look = p.app.in_case().expect("a look").0;
    look.findings.iter().filter(|f| f.level > Level::Note).map(|f| f.title.english().to_owned()).collect()
}

fn setup(folder: &Path) -> Setup {
    Setup::load(&folder.join("device.kicad_pcb")).expect("it is kept").unwrap()
}

#[test]
fn a_person_finds_what_does_not_fit() {
    let folder = folder("finds");
    let mut p = person(&folder);
    assert_eq!(p.app.beside(), [Command::Encase]);
    assert!(p.app.in_space() && p.app.in_case().is_none());
    p.app.requests.clear();
    p.clicks_button("Choose the case…");
    assert!(p.app.requests.contains(&Request::ChooseCase(Some(folder.clone()))));
    p.does(Event::File(folder.join("case.step")));
    waits(&mut p);
    let all = wrong(&p);
    assert!(all.len() == 2 && all.iter().any(|t| t.starts_with("C1 ")) && all.iter().any(|t| t.contains("J4") && t.contains("0.5 mm")), "{all:?}");

    // A click goes there: the part is selected, and it is seen from outside.
    let before = p.app.depth.camera;
    let i = p.app.in_case().unwrap().0.findings.iter().position(|f| f.title.contains("J4")).unwrap();
    let at = p.app.ui.place(ecad_app::ui::id(("case finding", i))).expect("its row");
    p.clicks_at(f64::from(at.x) + 40.0, f64::from(at.y + at.h / 2.0));
    p.wait(1.0);
    assert_eq!(p.has().len(), 1);
    assert!(p.has()[0].contains("J4"), "{:?}", p.has());
    assert!(p.app.depth.camera != before && p.app.depth.camera.distance < before.distance);

    // The other program puts the opening right, and the list follows.
    std::thread::sleep(std::time::Duration::from_millis(20));
    device::write_case(&folder.join("case.step"), 0.0).unwrap();
    p.wait(1.5);
    waits(&mut p);
    assert_eq!(wrong(&p).len(), 1, "{:?}", wrong(&p));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn what_one_says_is_kept_and_counts() {
    let folder = folder("says");
    let mut p = person(&folder);
    p.does(Event::File(folder.join("case.step")));
    waits(&mut p);
    // Nothing feeds this board, so one says what gets warm.
    assert!(p.app.in_case().unwrap().1.unwrap().is_err());
    let c1 = p.doc().board.footprints.iter().position(|f| f.reference() == "C1").unwrap() as u32;
    p.app.select(vec![Target::Part(c1)]);
    shows(&mut p, "heat of part 2 W");
    p.clicks_button("heat of part 2 W");
    waits(&mut p);
    let warmth = |p: &Person| {
        let warm = p.app.in_case().unwrap().1.unwrap().as_ref().unwrap();
        (warm.parts[0].1, warm.parts[0].2)
    };
    let (open, inside) = warmth(&p);
    assert!(inside > open + 3.0, "{open} and {inside}");
    assert_eq!(setup(&folder).heat, [("C1".to_owned(), 2.0)]);
    shows(&mut p, "case fan 30");
    p.clicks_button("case fan 30");
    waits(&mut p);
    assert!(warmth(&p).1 < inside, "a fan helps");

    // By hand to another place, and back.
    shows(&mut p, "turn board 0");
    p.clicks_button("turn board 0");
    waits(&mut p);
    assert!(setup(&folder).seat.is_some() && wrong(&p).len() > 2);
    shows(&mut p, "find board 0");
    p.clicks_button("find board 0");
    waits(&mut p);
    assert!(setup(&folder).seat.is_none() && wrong(&p).len() == 2, "{:?}", wrong(&p));

    // The next one who opens the board has the case at once.
    let mut q = person(&folder);
    waits(&mut q);
    assert_eq!((wrong(&q).len(), warmth(&q)), (2, warmth(&p)));
    let mut all = Vec::new();
    squeeze(&mut q, "the board in its case", &mut all);
    assert!(all.is_empty(), "{all:#?}");
    // Taken away, it is gone from the page and the picture, and the STEP file stays.
    shows(&mut q, "no case 0");
    q.clicks_button("no case 0");
    q.wait(0.2);
    assert!(q.app.in_case().is_none() && !Setup::path(&folder.join("device.kicad_pcb")).exists() && folder.join("case.step").exists());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Brings a button of the list into view, as a person does who looks for it from the top.
fn shows(p: &mut Person, name: &str) {
    p.wait(0.05);
    p.app.ui.scroll_by("in its case", -10_000.0);
    p.wait(0.5);
    for _ in 0..40 {
        if p.app.place_of_button(name).is_some() {
            // All of it, not only its upper edge.
            p.app.ui.scroll_by("in its case", 40.0);
            p.wait(0.5);
            return;
        }
        p.app.ui.scroll_by("in its case", 60.0);
        p.wait(0.5);
    }
    panic!("there is no {name}");
}

#[test]
fn a_file_that_is_no_case_says_so() {
    let folder = folder("none");
    std::fs::write(folder.join("bad.step"), "nothing").unwrap();
    let mut p = person(&folder);
    p.does(Event::File(folder.join("bad.step")));
    p.waits_until("an answer", |p| !p.app.is_busy_with_case());
    p.wait(0.2);
    assert!(p.app.in_case().is_none());
    // There is a way out of it.
    p.clicks_button("case trouble 0");
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseCase(_))));
    std::fs::remove_dir_all(folder).unwrap();
}
