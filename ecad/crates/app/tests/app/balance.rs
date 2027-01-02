//! Copper spread evenly: dots are added, changed and taken away again.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_balance::{NAME, Plan};
use ecad_board::Layer;
use std::time::Duration;

fn waits(p: &mut Person, is_it: impl Fn(&Plan) -> bool) {
    for _ in crate::person::patience() {
        if p.app.balance().is_some_and(&is_it) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

/// What a layer has with its dots.
fn share(p: &Plan, layer: Layer) -> Option<f64> {
    Some(p.now.as_ref()?.sheet(layer)?.share)
}

#[test]
fn dots_come_and_go() {
    // As KiCad 11 writes it, which knows areas of dots. No area was ever on this board.
    let text = include_str!("../../../probes/tests/small/small.kicad_pcb");
    let file = std::env::temp_dir().join(format!("ecad-balance-{}.kicad_pcb", std::process::id()));
    std::fs::write(&file, text.replace("(version 20241229)", "(version 20261217)")).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Balance);
    waits(&mut p, |f| f.added.len() == 2);
    // Only the back.
    p.clicks_button("dots Front");
    waits(&mut p, |f| f.added.len() == 1);
    p.presses(Key::Enter);
    let own = |p: &Person| p.doc().board.zones.iter().filter(|z| z.name == NAME).count();
    assert!(own(&p) > 0);
    // The areas are filled by themselves.
    waits(&mut p, |f| share(f, Layer::B_CU).is_some_and(|s| s > 0.2));
    assert!(p.app.balance().unwrap().look.sheet(Layer::B_CU).unwrap().share < 0.01);
    p.clicks_button("no dots");
    waits(&mut p, |f| f.now.is_none());
    assert_eq!(own(&p), 0);
    p.presses(Key::Escape);
    assert!(p.app.balance().is_none());
    std::fs::remove_file(&file).unwrap();
}
