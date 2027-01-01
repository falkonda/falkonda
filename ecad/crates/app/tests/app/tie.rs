//! Nets that meet at one place.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Target;
use ecad_app::input::{Event, Key, Mods};
use ecad_schematic::Nets;

impl Person {
    fn names_a_wire(&mut self, name: &str, x: f64, y: f64) {
        self.app.run(Command::Label);
        self.clicks(x, y);
        self.types(name);
        self.presses(Key::Enter);
        self.presses(Key::Escape);
        self.presses(Key::Escape);
    }
}

#[test]
fn short_names_of_buses_are_written_out() {
    let (mut p, dir) = Person::with_schematic("buses");
    p.names_a_wire("L[0..1]{+ -}", 45.72, 76.2);
    assert_eq!(p.doc().pages.as_ref().unwrap().page().labels.last().unwrap().text, "{L0+ L0- L1+ L1-}");
    p.names_a_wire("D[0..7]", 45.72, 88.9);
    assert_eq!(p.doc().pages.as_ref().unwrap().page().labels.last().unwrap().text, "D[0..7]");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ticked_nets_meet_in_a_new_part() {
    let (mut p, dir) = Person::with_schematic("tie");
    p.names_a_wire("AGND", 45.72, 50.8);
    p.app.run(Command::NetTie);
    p.wait(0.2);
    let tied = p.app.tied().expect("the page is open").len();
    assert_eq!(tied, 0, "there is only one ground");
    let names: Vec<String> = {
        let pages = p.doc().pages.as_ref().unwrap();
        let all = ecad_helper::star::joinable(&pages.design, &pages.nets, pages.sheet);
        all.into_iter().take(2).map(|j| j.name).collect()
    };
    for name in &names {
        p.clicks_button(&format!("tie {name}"));
    }
    p.wait(0.1);
    assert_eq!(p.app.tied().unwrap(), names);
    assert_eq!(names.len(), 2);
    p.clicks_button("Draw it");
    p.waits_until("the net tie", |p| p.app.notice.as_ref().is_some_and(|n| n.text.contains("Drew NT1")));
    let design = &p.doc().pages.as_ref().unwrap().design;
    let nets = Nets::new(design);
    for name in &names {
        let net = nets.all.iter().find(|n| n.name == *name).unwrap();
        assert!(net.nodes.iter().any(|n| n.reference == "NT1"), "{name}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn two_wires_become_a_pair_by_their_names() {
    let (mut p, dir) = Person::with_schematic("name-pair");
    p.sees_the_page();
    p.names_a_wire("CAN_H", 45.72, 76.2);
    p.names_a_wire("CAN_L", 45.72, 88.9);
    let labels = |p: &Person| -> Vec<String> {
        p.doc().pages.as_ref().unwrap().page().labels.iter().rev().take(2).map(|l| l.text.clone()).collect()
    };
    p.clicks(48.0, 75.5);
    p.app.run(Command::DefinePair);
    assert!(p.app.notice.as_ref().unwrap().text.contains("first"), "one wire is no pair");
    p.wait(0.6);
    p.does(Event::Mods(Mods { shift: true, ..Mods::default() }));
    p.clicks(48.0, 88.2);
    p.does(Event::Mods(Mods::default()));
    p.app.run(Command::DefinePair);
    p.waits_until("the pair", |p| p.app.notice.as_ref().is_some_and(|n| n.text.contains("CAN_P and CAN_N are a pair now")));
    assert_eq!(labels(&p), ["CAN_N", "CAN_P"]);
    p.app.run(Command::Undo);
    assert_eq!(labels(&p), ["CAN_L", "CAN_H"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn open_pins_of_a_chip_get_their_names() {
    let (mut p, dir) = Person::with_schematic("label-pins");
    let count = |p: &Person| p.doc().pages.as_ref().unwrap().page().labels.len();
    p.app.run(Command::LabelPins);
    assert!(p.app.notice.as_ref().unwrap().text.contains("Select a part"));
    let (i, pins) = {
        let pages = p.doc().pages.as_ref().unwrap();
        let first = pages.design.sheets[pages.sheet].parts.start;
        let open = |i: usize| pages.nets.all.iter().filter(|n| n.items.len() == 1 && n.nodes.iter().any(|m| m.reference == pages.design.parts[i].reference)).count();
        let best = (first..pages.design.sheets[pages.sheet].parts.end).max_by_key(|i| open(*i)).unwrap();
        (best - first + pages.page().sheets.len(), open(best))
    };
    println!("{pins} pins are open");
    p.app.doc.as_mut().unwrap().selection = vec![Target::Part(i as u32)];
    let before = count(&p);
    p.app.run(Command::LabelPins);
    p.waits_until("the labels", |p| p.app.notice.as_ref().is_some_and(|n| n.text.contains("labels now") || n.text.contains("No pin") || n.text.contains("One pin")));
    println!("{}", p.app.notice.as_ref().unwrap().text);
    let now = count(&p);
    assert!(now > before);
    p.app.run(Command::Undo);
    assert_eq!(count(&p), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn thin_lines_show_where_else_a_net_is() {
    let (mut p, dir) = Person::with_schematic("links");
    p.names_a_wire("CAN_H", 45.72, 76.2);
    p.names_a_wire("CAN_H", 45.72, 88.9);
    let mut lines = p.app.thin_lines();
    lines.retain(|l| p.doc().net_name(l.0).ends_with("CAN_H"));
    assert!(lines.is_empty(), "nothing is selected");
    p.clicks(48.0, 75.5);
    p.wait(0.1);
    let (net, [a, b]) = p.app.thin_lines()[0];
    assert!(p.doc().net_name(net).ends_with("CAN_H"));
    assert_eq!([a.y, b.y].map(|y| y.min(88_900_000)).iter().max(), Some(&88_900_000));
    p.presses(Key::Escape);
    p.presses(Key::Escape);
    p.wait(0.1);
    assert!(p.app.thin_lines().is_empty());
    p.app.run(Command::Loose);
    p.wait(0.1);
    assert!(p.app.thin_lines().iter().any(|l| l.0 == net));
    std::fs::remove_dir_all(dir).unwrap();
}
