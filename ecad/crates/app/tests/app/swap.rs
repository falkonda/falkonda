//! Gates and pins that do the same change places, on the board and in the schematic at once.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::Key;
use ecad_scene::Source;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn waits(p: &mut Person) {
    for _ in crate::person::patience() {
        if p.app.swaps().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

fn count(p: &Person) -> usize {
    p.app.swaps().unwrap().unwrap().swaps.len()
}

fn open(name: &str) -> (Person, PathBuf) {
    let folder = std::env::temp_dir().join(format!("ecad-swap-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../swap/tests/mix");
    for name in ["mix.kicad_sch", "mix.kicad_pcb"] {
        std::fs::copy(from.join(name), folder.join(name)).unwrap();
    }
    (Person::at(Document::open(&folder.join("mix.kicad_pcb")).unwrap()), folder)
}

fn net(p: &Person, part: &str, pad: &str) -> String {
    let board = &p.doc().board;
    let net = board.footprint(part).unwrap().pads.iter().find(|p| p.number == pad).unwrap().net;
    board.nets[net.0 as usize].clone()
}

#[test]
fn swaps_go_to_schematic_board_and_program() {
    let (mut p, folder) = open("all");
    p.app.run(Command::SwapGates);
    waits(&mut p);
    let all = count(&p);
    assert!(all > 10);
    // A part without its tick stays.
    p.clicks_button("part RN1");
    waits(&mut p);
    let fewer = count(&p);
    assert!(fewer < all);
    p.clicks_button("part RN1");
    waits(&mut p);
    assert_eq!(count(&p), all);

    assert_eq!([net(&p, "U1", "3"), net(&p, "U2", "2")], ["/Q2", "/D3"]);
    p.presses(Key::Enter);
    waits(&mut p);
    assert_eq!(count(&p), 0);
    assert_eq!([net(&p, "U1", "3"), net(&p, "U2", "2")], ["/Q1", "/D0"]);
    let text = std::fs::read_to_string(folder.join("program-pins/U3.xdc")).unwrap();
    assert!(text.contains("set_property PACKAGE_PIN 1 [get_ports {LVDS_P}]"), "{text}");
    // Nothing differs between the two, so the next update has nothing to do.
    p.presses(Key::Enter);
    p.wait(0.1);
    assert!(p.app.swaps().is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn two_selected_pads_change_places() {
    let (mut p, folder) = open("two");
    let find = |p: &Person, part: &str, number: &str| {
        let doc = p.doc();
        let is_it = |s: Source| {
            matches!(s, Source::Pad { footprint, pad } if {
                let f = &doc.board.footprints[footprint as usize];
                f.reference() == part && f.pads[pad as usize].number == number
            })
        };
        Target::Item(doc.scene.items.iter().position(|i| is_it(i.source)).unwrap() as u32)
    };
    let both = vec![find(&p, "U2", "2"), find(&p, "U2", "3")];
    p.app.doc.as_mut().unwrap().selection = both;
    p.app.run(Command::SwapGates);
    waits(&mut p);
    assert_eq!(count(&p), 1);
    p.presses(Key::Enter);
    waits(&mut p);
    // The whole line goes along, and nothing else.
    assert_eq!([net(&p, "U2", "2"), net(&p, "U2", "3")], ["/D6", "/D3"]);
    assert_eq!([net(&p, "U2", "18"), net(&p, "U2", "17")], ["/E6", "/E3"]);
    assert_eq!(net(&p, "U1", "3"), "/Q2");
    std::fs::remove_dir_all(&folder).unwrap();
}
