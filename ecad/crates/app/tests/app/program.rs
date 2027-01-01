//! Generate code: the pins are shown, the files are written, what somebody wrote stays, and a schematic without a
//! processor says why there is none.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use std::path::{Path, PathBuf};

fn board(name: &str, change: impl Fn(String) -> String) -> (Person, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-program-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../starter/tests/boards/pico.kicad_sch");
    let file = dir.join("lamp.kicad_sch");
    std::fs::write(&file, change(std::fs::read_to_string(from).unwrap())).unwrap();
    (Person::at(Document::open(&file).unwrap()), dir)
}

#[test]
fn a_program_is_written_and_stays_ones_own() {
    let (mut p, dir) = board("write", |t| t);
    let open = |p: &mut Person| {
        p.app.run(Command::Program);
        p.wait(0.05);
    };
    open(&mut p);
    assert_eq!(p.app.program().unwrap().devices.len(), 2);
    // From Arduino one down.
    p.presses(Key::Down);
    p.wait(0.05);
    p.clicks_button("Write the program");
    p.wait(0.05);
    let own = dir.join("firmware/micropython");
    let pins = std::fs::read_to_string(own.join("pins.py")).unwrap();
    assert!(pins.contains("LIGHT") && pins.contains("KNOB"), "{pins}");
    assert!(!dir.join("firmware/arduino").exists());
    p.clicks_button("Done");
    p.wait(0.05);
    assert!(p.app.program().is_none());

    std::fs::write(own.join("main.py"), "mine\n").unwrap();
    // It remembers the language, as its folder is there.
    open(&mut p);
    p.clicks_button("Bring the pins up to date");
    p.wait(0.05);
    assert_eq!(std::fs::read_to_string(own.join("main.py")).unwrap(), "mine\n");
    p.presses(Key::Escape);
    p.wait(0.05);
    assert!(p.app.program().is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_cant_work_is_shown() {
    let swapped = |t: String| t.replace("\"SDA\"", "\"X\"").replace("\"SCL\"", "\"SDA\"").replace("\"X\"", "\"SCL\"");
    let (mut p, dir) = board("wrong", swapped);
    p.app.run(Command::Program);
    p.wait(0.05);
    assert_eq!(p.app.program().unwrap().troubles.len(), 2);
    assert!(p.app.why_not(Command::Program).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn without_a_processor_it_says_so() {
    let (p, dir) = Person::with_schematic("no-program");
    assert_eq!(p.app.why_not(Command::Program), Some("There is no processor in the schematic"));
    std::fs::remove_dir_all(dir).unwrap();
}
