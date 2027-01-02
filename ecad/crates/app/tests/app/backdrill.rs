//! Holes drilled back: a pair of PCI Express gets faster, its holes are drilled, and left whole again.

#[path = "../../../backdrill/tests/pair/mod.rs"]
mod pair;

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_backdrill::Plan;
use std::time::Duration;

fn waits(p: &mut Person, is_it: impl Fn(&Plan) -> bool) {
    for _ in crate::person::patience() {
        if p.app.backdrill().is_some_and(&is_it) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

#[test]
fn faster_signals_get_their_holes_drilled() {
    let file = std::env::temp_dir().join(format!("ecad-backdrill-{}.kicad_pcb", std::process::id()));
    std::fs::write(&file, pair::text(0.5, "")).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Backdrill);
    waits(&mut p, |f| f.stubs.len() == 4 && f.drilled().count() == 0);
    // From 5 over 6.4, 8 and 10 to 16 Gbit/s. The clicks don't have to wait for each other.
    for _ in 0..4 {
        p.clicks_button("more PCI Express");
    }
    waits(&mut p, |f| f.kinds[0].speed == 16e9 && f.drilled().count() == 4);
    p.presses(Key::Enter);
    let own = |p: &Person| p.doc().board.doc.write(Default::default()).matches("(backdrill").count();
    assert_eq!(own(&p), 4);
    waits(&mut p, |f| f.now == 4 && f.drilled().count() == 4);
    p.clicks_button("no drilling");
    waits(&mut p, |f| f.now == 0);
    assert_eq!(own(&p), 0);
    p.presses(Key::Escape);
    assert!(p.app.backdrill().is_none());
    std::fs::remove_file(&file).unwrap();
}
