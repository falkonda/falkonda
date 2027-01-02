//! Noise on the supply cable beside the board, and the filter against it.

#[path = "../../../cli/tests/made/supply.rs"]
mod supply;

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_bench::conducted::Rule;

fn waits(p: &mut Person) {
    for _ in crate::person::patience() {
        p.wait(0.01);
        if !p.app.conducted.is_busy() {
            return p.wait(0.5);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the noise is never worked out");
}

/// A project with a board and its schematic, and the panel open.
fn person(name: &str, filter: Option<f64>) -> (Person, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-app-conducted-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    std::fs::write(dir.join("a.kicad_pcb"), supply::board(filter)).unwrap();
    std::fs::write(dir.join("a.kicad_sch"), supply::schematic()).unwrap();
    let mut p = Person::at(Document::open(&dir.join("a.kicad_pcb")).unwrap());
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::F(10));
    p.does(Event::Mods(Default::default()));
    waits(&mut p);
    (p, dir)
}

#[test]
fn one_click_draws_the_filter() {
    let (mut p, dir) = person("draws", None);
    let item = p.app.conducted.found().expect("it is worked out").items[0].clone();
    assert!(item.over.unwrap() > 20.0 && !item.offers.is_empty(), "{:?}", item.says);
    assert!(item.says.head.starts_with("J1 (VIN)"), "{}", item.says.head);
    p.clicks_button("draw emi filter");
    for _ in crate::person::patience() {
        p.wait(0.01);
        if p.app.notice.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(p.app.notice.as_ref().is_some_and(|n| n.text.starts_with("Drew ")), "{:?}", p.app.notice.as_ref().map(|n| &n.text));
    let doc = p.app.doc.as_ref().unwrap();
    assert!(doc.is_schematic());
    let design = &doc.pages.as_ref().unwrap().design;
    let added: Vec<&str> = design.parts.iter().map(|p| p.reference.as_str()).filter(|r| !["J1", "U1"].contains(r)).collect();
    assert!(added.contains(&"L1") && added.contains(&"C1"), "{added:?}");
    // One step back, and it is gone.
    p.app.run(Command::Undo);
    p.wait(0.5);
    assert_eq!(p.doc().pages.as_ref().unwrap().design.parts.len(), 2);
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_limit_is_looked_at_again() {
    let (mut p, dir) = person("limits", None);
    let over = |p: &Person| p.app.conducted.found().unwrap().items[0].over.unwrap();
    let homes = over(&p);
    p.clicks_button("limits for Offices");
    waits(&mut p);
    assert_eq!(p.app.conducted.found().unwrap().rule, Rule::Office);
    assert!(over(&p) < homes);
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_filter_that_is_passed_by_is_told() {
    let (p, dir) = person("near", Some(44.0));
    let item = &p.app.conducted.found().unwrap().items[0];
    assert!(item.offers.is_empty() && item.none.as_ref().is_some_and(|n| n.contains("goes past")), "{:?}", item.none);
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}
