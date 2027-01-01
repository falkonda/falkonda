//! A new board from a list: words or ticks in, a project with its schematic out.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::input::Key;

fn person(name: &str) -> (Person, std::path::PathBuf) {
    let (mut p, dir) = Person::with_schematic(name);
    p.app.home = Some(dir.join("home"));
    std::fs::create_dir_all(dir.join("home")).unwrap();
    p.app.run(Command::Listed);
    p.wait(0.05);
    (p, dir)
}

#[test]
fn a_list_becomes_a_project() {
    let (mut p, dir) = person("listed");
    // An example shows at once what it does, and the first letter takes its place.
    assert!(p.app.listed_blocks().len() >= 6, "{:?}", p.app.listed_blocks());
    p.types("esp32-c3, temperature");
    p.wait(0.05);
    assert!(p.app.no_list().is_none(), "{:?}", p.app.no_list());
    let blocks = p.app.listed_blocks();
    assert!(blocks.iter().any(|b| b.contains("ESP32-C3")), "{blocks:?}");
    p.clicks_button("only the schematic");
    for _ in 0..200 {
        p.wait(0.05);
        if p.doc().path.starts_with(dir.join("home")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(p.app.listed_blocks().is_empty(), "the list is closed");
    let made = dir.join("home").join("ESP32-C3 board");
    assert!(made.join("main.py").exists() && made.join("ESP32-C3 board.kicad_sch").exists());
    let design = &p.doc().pages.as_ref().unwrap().design;
    assert!(design.parts.iter().any(|part| part.value.contains("SHT40")));
    drop(p);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_not_known_says_so_and_it_stays_open() {
    let (mut p, dir) = person("listed-none");
    p.types("esp32, coffee machine");
    p.wait(0.05);
    let why = p.app.no_list().unwrap().to_owned();
    assert!(why.contains("coffee"), "{why}");
    // Nothing is made of half a list.
    p.presses(Key::Enter);
    p.wait(0.05);
    assert!(p.app.no_list().is_some());
    assert_eq!(std::fs::read_dir(dir.join("home")).unwrap().count(), 0);
    p.presses(Key::Escape);
    p.wait(0.05);
    assert!(p.app.no_list().is_none());
    drop(p);
    std::fs::remove_dir_all(dir).unwrap();
}
