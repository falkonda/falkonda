//! Nets that meet at one place.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::input::Key;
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
