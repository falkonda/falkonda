//! A board that is switched on and off in the window: what fails is open from the start, and every supply can be looked at.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_app::ui::id;
use ecad_bench::{About, Scene, Weight};
use ecad_board::Board;

fn part(lib: &str, name: &str, value: &str, [x, y]: [f64; 2], pads: &[(&str, &str, &str)]) -> String {
    let pad = |(i, (net, function, kind)): (usize, &(&str, &str, &str))| {
        let (n, x) = (i + 1, 3.0 * i as f64);
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 2 2) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{function}") (pintype "{kind}"))"#)
    };
    let pads: String = pads.iter().enumerate().map(pad).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// 12 V over a cable on nothing but ceramic capacitors, in front of a regulator for 20 V.
fn board() -> Board {
    let two = |lib: &str, name: &str, value: &str, x: f64, net: &str| part(lib, name, value, [x, 5.0], &[(net, "1", "passive"), ("GND", "2", "passive")]);
    let parts = [
        two("Connector_BarrelJack:BarrelJack", "J1", "12V", 5.0, "+12V"),
        two("Capacitor_SMD:C_1206", "C1", "10uF", 15.0, "+12V"),
        two("Capacitor_SMD:C_0805", "C2", "22uF", 25.0, "+3V3"),
        two("Resistor_SMD:R_0805", "R1", "100", 35.0, "+3V3"),
        part("Package_TO_SOT_SMD:SOT-223-3", "U1", "NCP1117-3.3", [5.0, 18.0], &[("GND", "GND", "power_in"), ("+3V3", "VO", "power_out"), ("+12V", "VI", "power_in")]),
    ];
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 25) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    );
    Board::parse(text).unwrap()
}

impl Person {
    fn waits_for_cycling(&mut self) {
        for _ in 0..30_000 {
            self.wait(0.01);
            if !self.app.cycling.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("it is never worked out");
    }

    fn clicks_in_cycling(&mut self, name: impl std::hash::Hash) {
        let name = id(name);
        // From the top down, until it is there.
        self.app.ui.scroll_by("power cycling", -1e4);
        self.wait(1.0);
        for _ in 0..20 {
            if self.app.ui.place(name).is_some_and(|at| at.y < 600.0) {
                break;
            }
            self.app.ui.scroll_by("power cycling", 150.0);
            self.wait(1.0);
        }
        let at = self.app.ui.place(name).expect("its place");
        self.clicks_at(f64::from(at.x) + 30.0, f64::from(at.y + at.h / 2.0));
        self.wait(0.1);
    }
}

#[test]
fn what_fails_is_open_and_every_supply_can_be_seen() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::Letter('o'));
    p.does(Event::Mods(Default::default()));
    p.waits_for_cycling();
    assert_eq!(p.app.beside(), [Command::Cycle]);
    let first = p.app.cycling.picked().unwrap_or_else(|| panic!("{:?}", p.app.cycling.trouble())).clone();
    assert_eq!((first.weight, first.about), (Weight::Bad, About::Jump), "{first:?}");
    let row = ("power cycling", first.about, first.part, first.net);
    p.clicks_in_cycling(row);
    assert!(p.app.cycling.picked().is_none());
    // Opened again it shows the part on the board.
    p.clicks_in_cycling(row);
    assert_eq!(p.app.cycling.picked(), Some(&first));
    assert_eq!(p.doc().selection, [Target::Part(first.part.unwrap())]);

    let (scene, net) = p.app.cycling.shown().unwrap();
    assert_eq!(scene, Scene::Quick);
    p.clicks_in_cycling("scene 4");
    assert_eq!(p.app.cycling.shown(), Some((Scene::Off, net)));
    let other = p.app.cycling.cycles().unwrap().supplies.iter().map(|s| s.net).find(|n| *n != net).unwrap();
    p.clicks_in_cycling(("supply that comes", other.0));
    assert_eq!(p.app.cycling.shown(), Some((Scene::Off, other)));

    p.clicks_button("save power cycling");
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameCycles(name) if name == "a")));
    let file = std::env::temp_dir().join(format!("cycling-{}", std::process::id()));
    p.does(Event::SaveCycles(file.clone()));
    let file = file.with_extension("csv");
    let words = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(words.contains("+3V3 V") && words.contains("plugged in live"), "{}", &words[..200]);
    p.app.run(Command::Cycle);
    assert!(p.app.beside().is_empty());
}
