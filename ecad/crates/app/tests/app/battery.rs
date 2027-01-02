//! How long a battery lasts, in the window: what one types there is kept in the parts.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_app::ui::id;
use ecad_board::Board;

fn part(lib: &str, name: &str, value: &str, [x, y]: [f64; 2], pads: &[(&str, &str, &str)]) -> String {
    let pad = |(i, (net, function, kind)): (usize, &(&str, &str, &str))| {
        let x = 3.0 * i as f64;
        let n = i + 1;
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 2 2) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{function}") (pintype "{kind}"))"#)
    };
    let pads: String = pads.iter().enumerate().map(pad).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// A plug for a battery, a resistor across it, and a chip that nobody knows.
fn board() -> Board {
    let parts = [
        part("Connector_JST:JST_PH_1x02", "J1", "Conn_01x02", [5.0, 5.0], &[("+BATT", "1", "passive"), ("GND", "2", "passive")]),
        part("Resistor_SMD:R_0805", "R1", "10k", [20.0, 5.0], &[("+BATT", "1", "passive"), ("GND", "2", "passive")]),
        part("Package_SO:SOIC-8", "U7", "XYZ1234", [5.0, 20.0], &[("+BATT", "VDD", "power_in"), ("GND", "GND", "power_in"), ("/A", "A", "input")]),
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
    fn waits_for_battery(&mut self) {
        for _ in crate::person::patience() {
            self.wait(0.01);
            if !self.app.battery.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("it is never worked out");
    }

    fn types_battery(&mut self, field: &str, words: &str) {
        let name = id(("battery field", field));
        self.wait(0.05);
        let at = self.app.ui.place(name).expect("its place");
        self.app.ui.scroll_by("battery life", at.y - 300.0);
        self.wait(1.0);
        let at = self.app.ui.place(name).expect("its place");
        self.clicks_at(f64::from(at.x) + 30.0, f64::from(at.y + at.h / 2.0));
        self.command('a');
        self.types(words);
        self.presses(Key::Enter);
        self.waits_for_battery();
    }

    fn written(&self, part: &str, field: &str) -> Option<&str> {
        self.doc().board.footprints.iter().find(|f| f.reference() == part)?.field(field)
    }
}

#[test]
fn what_is_typed_makes_days_of_it() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::Letter('b'));
    p.does(Event::Mods(Default::default()));
    p.waits_for_battery();
    assert_eq!(p.app.beside(), [Command::Battery]);
    let drain = |p: &Person| p.app.battery.drain().unwrap_or_else(|| panic!("{:?}", p.app.battery.trouble())).clone();
    let d = drain(&p);
    assert_eq!(d.lasts(), None, "nothing tells what is in it");
    assert_eq!(d.unknown.len(), 1, "{:?}", d.unknown);
    // What can't be read is no answer.
    p.types_battery("battery", "a big one");
    assert_eq!(p.written("J1", "Battery"), None);
    p.presses(Key::Escape);
    p.types_battery("battery", "LiPo 1200 mAh");
    assert_eq!(p.written("J1", "Battery"), Some("LiPo 1200 mAh"));
    let before = drain(&p).lasts().expect("days");
    p.types_battery("U7", "5 uA");
    assert_eq!(p.written("U7", "Load"), Some("5 uA"));
    let d = drain(&p);
    assert!(d.unknown.is_empty() && d.lasts().unwrap() > before, "{:?}", d.unknown);
    // 370 µA through the resistor and 5 for the chip.
    assert!((d.mean - 375e-6).abs() < 10e-6, "{}", d.mean);
    // Both can be taken back.
    p.command('z');
    p.command('z');
    p.waits_for_battery();
    assert_eq!((p.written("U7", "Load"), p.written("J1", "Battery")), (None, None));
    assert_eq!(drain(&p).lasts(), None);

    p.clicks_button("save battery");
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameBattery(name) if name == "a")));
    let file = std::env::temp_dir().join(format!("battery-{}", std::process::id()));
    p.does(Event::SaveBattery(file.clone()));
    let file = file.with_extension("csv");
    let words = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(words.contains("R1") && words.contains("U7"), "{words}");
    p.app.run(Command::Battery);
    assert!(p.app.beside().is_empty());
}
