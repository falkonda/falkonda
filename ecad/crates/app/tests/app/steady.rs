//! Loop stability: a supply that swings is found, and one click changes its parts.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_blocks::ready::{Steady, Supply, add, offer_with};
use ecad_schematic::{Design, Page};

fn waits(p: &mut Person) {
    for _ in 0..20_000 {
        p.wait(0.01);
        if !p.app.loops.is_busy() {
            return p.wait(0.3);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the loops are never worked out");
}

/// A supply of 1.2 V at 6 A, with these values changed.
fn person(name: &str, changed: &[(&str, &str)]) -> (Person, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-app-loops-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_sch");
    let page = Page::parse(include_str!("../../../blocks/tests/empty.kicad_sch")).unwrap();
    let mut design = Design::new(&path, page);
    let offer = offer_with(Supply { input: (5.0, 5.0), output: 1.2, current: 6.0, ambient: 40.0 }, "SGM61060").unwrap();
    add(&mut design, 0, &offer.ready, None).unwrap();
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    design.save().unwrap();
    for file in std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "kicad_sch")) {
        let words = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, changed.iter().fold(words, |w, (from, to)| w.replace(from, to))).unwrap();
    }
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.run(Command::Loops);
    waits(&mut p);
    (p, dir)
}

fn least(p: &Person) -> f64 {
    match p.app.loops.found()[0].steady {
        Steady::Known { least, .. } => least,
        other => panic!("{other:?}"),
    }
}

#[test]
fn one_click_calms_a_supply_that_swings() {
    let (mut p, dir) = person("calms", &[("\"10.5k 1%\"", "\"120k 1%\""), ("\"4.7nF 50V X7R\"", "\"220pF\"")]);
    assert_eq!(p.app.loops.found().len(), 1);
    assert_eq!(p.app.loops.picked.as_deref(), Some("U1"), "the one that swings is open at once");
    assert!(least(&p) < 25.0);
    p.clicks_button("Change these parts");
    for _ in 0..5_000 {
        p.wait(0.01);
        if p.app.notice.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let notice = p.app.notice.as_ref().map(|n| n.text.clone()).unwrap();
    assert!(notice.contains("is 10.5k") && notice.contains("Update the board"), "{notice}");
    waits(&mut p);
    assert!(least(&p) > 45.0 && p.app.loops.found()[0].changes.is_empty());
    p.app.run(Command::Undo);
    waits(&mut p);
    assert!(least(&p) < 25.0, "one step takes it back");
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_is_typed_counts() {
    let (mut p, dir) = person("typed", &[]);
    assert!(least(&p) > 45.0);
    assert_eq!(p.app.loops.found()[0].circuit.input, (2.9, 6.0));
    p.clicks_button("loop field Input");
    p.types("4.5-5.5");
    p.presses(Key::Enter);
    p.wait(0.1);
    waits(&mut p);
    assert_eq!(p.app.loops.found()[0].circuit.input, (4.5, 5.5));
    // An empty field goes back to what the sheet says.
    p.clicks_button("loop field Input");
    p.presses(Key::Backspace);
    p.presses(Key::Enter);
    p.wait(0.1);
    waits(&mut p);
    assert_eq!(p.app.loops.found()[0].circuit.input, (2.9, 6.0));
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}
