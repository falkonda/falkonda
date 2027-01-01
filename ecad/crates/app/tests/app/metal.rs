//! One layer on aluminium, chosen where the copper layers are.

use crate::pattern::person as lamp;
use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::input::Event;
use ecad_metal::Metal;

fn person() -> Person {
    let mut p = lamp();
    while p.app.is_choosing_layers() || p.app.layers_offered().is_none() {
        p.wait(0.01);
    }
    p
}

#[test]
fn a_tick_puts_a_board_on_aluminium_and_takes_it_off() {
    let mut p = person();
    let before = p.doc().board.doc.write(Default::default());
    assert_eq!(p.app.layers_now(), Some(2));
    p.clicks_button("on aluminium");
    let (metal, mask) = p.app.metal_now().expect("it is on aluminium");
    assert_eq!((metal, mask.as_str(), p.app.layers_now()), (Metal::default(), "White", Some(1)));
    // Nothing can go on the back, also for KiCad.
    assert!(p.doc().board.zones.iter().any(|z| z.keepout.is_some()));
    assert!(p.doc().board.beside.rules.as_ref().is_some_and(|r| r.contains("Aluminium")));
    assert_eq!(p.doc().board.tracks.len(), 1, "the tracks on the front stay");

    p.clicks_button("metal thick 1");
    p.clicks_button("metal colour Black");
    p.clicks_button("metal conducts 2");
    let (metal, mask) = p.app.metal_now().unwrap();
    assert_eq!((metal.thickness, metal.conducts, mask.as_str()), (1.0, 2.0, "Black"));
    for _ in 0..3 {
        p.command('z');
    }
    assert_eq!(p.app.metal_now(), Some((Metal::default(), "White".to_owned())));
    p.command('z');
    assert_eq!(p.doc().board.doc.write(Default::default()), before);

    p.clicks_button("on aluminium");
    p.clicks_button("on aluminium");
    assert!(p.app.metal_now().is_none());
    assert!(p.app.layers_now() >= Some(2));
    assert!(p.doc().board.zones.is_empty());
}

/// With a tool beside them there was no room for all of it, and the layers lay over its words.
#[test]
fn in_the_smallest_window_nothing_lies_over_the_layers() {
    let mut p = person();
    p.clicks_button("on aluminium");
    p.does(Event::Resize([720, 480]));
    p.wait(0.2);
    assert!(p.app.place_of_button("metal thick 1").is_some());
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    p.wait(0.2);
    let (layers, pattern) = (p.app.place_of_button("Copper").unwrap(), p.app.place_of_button("pattern 0 Grid").unwrap());
    assert!(p.app.place_of_button("metal thick 1").is_none() && layers[1] + 60.0 < pattern[1], "{layers:?} {pattern:?}");
}

#[test]
fn the_rules_come_and_go_with_the_file() {
    let folder = std::env::temp_dir().join(format!("ecad-metal-window-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut p = person();
    p.app.doc.as_mut().unwrap().path = folder.join("lamp.kicad_pcb");
    p.clicks_button("on aluminium");
    p.command('s');
    p.wait(0.2);
    let rules = std::fs::read_to_string(folder.join("lamp.kicad_dru")).unwrap_or_default();
    assert!(rules.contains("Aluminium: copper away from the edge"), "{rules}");
    p.clicks_button("on aluminium");
    p.command('s');
    p.wait(0.2);
    let rules = std::fs::read_to_string(folder.join("lamp.kicad_dru")).unwrap_or_default();
    assert!(!rules.contains("Aluminium"), "{rules}");
    std::fs::remove_dir_all(&folder).unwrap();
}
