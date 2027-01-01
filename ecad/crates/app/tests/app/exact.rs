//! How exactly a board measures, in the window: the list, what is typed there, and where it goes.

use crate::person::Person;
use ecad_app::app::Request;
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_app::ui::id;
use ecad_bench::{Moment as When, Reading, Unit};
use ecad_board::Board;

fn part(lib: &str, name: &str, value: &str, [x, y]: [f64; 2], pins: &[(&str, &str, &str)]) -> String {
    let pad = |(i, (number, net, function)): (usize, &(&str, &str, &str))| {
        let x = 1.5 * i as f64;
        format!(r#"(pad "{number}" smd rect (at {x} 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{function}") (pintype "passive"))"#)
    };
    let pads: String = pins.iter().enumerate().map(pad).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// A converter with a divider for 12 V at one input and a plug for a thermistor at another.
fn board() -> Board {
    let parts = [
        part("Connector:Conn_01x02", "J1", "3V3 supply", [5.0, 5.0], &[("1", "+3.3V", "1"), ("2", "GND", "2")]),
        part("Connector:Conn_01x02", "J2", "Conn", [5.0, 15.0], &[("1", "/HIGH", "1"), ("2", "GND", "2")]),
        part("Connector:Conn_01x02", "J3", "Conn", [5.0, 25.0], &[("1", "/NTC", "1"), ("2", "GND", "2")]),
        part("Resistor_SMD:R_0603", "R1", "30k", [15.0, 15.0], &[("1", "/HIGH", "1"), ("2", "/LOW", "2")]),
        part("Resistor_SMD:R_0603", "R2", "10k", [20.0, 15.0], &[("1", "/LOW", "1"), ("2", "GND", "2")]),
        part("Resistor_SMD:R_0603", "R3", "10k 1%", [15.0, 25.0], &[("1", "+3.3V", "1"), ("2", "/NTC", "2")]),
        part("Package_SO:SOIC-16", "U1", "MCP3008", [30.0, 15.0], &[
            ("1", "/LOW", "CH0"), ("2", "/NTC", "CH1"), ("14", "GND", "AGND"), ("15", "+3.3V", "VREF"), ("16", "+3.3V", "VDD"), ("9", "GND", "DGND"),
        ]),
    ];
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 30) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    );
    Board::parse(text).unwrap()
}

impl Person {
    fn waits_for_exact(&mut self) {
        for _ in 0..20_000 {
            self.wait(0.01);
            if !self.app.exact.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the list is never worked out");
    }

    fn reading(&self, pin: &str) -> Reading {
        let found = self.app.exact.found().expect("a list");
        found.all.iter().find(|r| r.reads == pin).unwrap_or_else(|| panic!("no {pin} in {found:?}")).clone()
    }

    /// Clicks a row or a field, which may have to be brought into view first.
    fn finds_exact(&mut self, name: impl std::hash::Hash) {
        let name = id(name);
        self.wait(0.05);
        let at = self.app.ui.place(name).expect("its place");
        self.app.ui.scroll_by("how exactly it measures", at.y - 300.0);
        self.wait(1.0);
        let at = self.app.ui.place(name).expect("its place");
        self.clicks_at(f64::from(at.x) + 60.0, f64::from(at.y + at.h / 2.0));
    }
}

fn person() -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::Letter('m'));
    p.does(Event::Mods(Default::default()));
    p.waits_for_exact();
    p
}

#[test]
fn a_divider_is_found_and_who_is_to_blame() {
    let mut p = person();
    let own = p.reading("U1 CH0");
    assert_eq!(own.what, "voltage at J2 pin 1, /HIGH");
    assert!((12.0..14.0).contains(&own.own.range.1), "{:?}", own.own.range);
    p.finds_exact(("measures", "U1 CH0"));
    assert_eq!(p.app.exact.picked(), Some("U1 CH0"));
    let plug = p.doc().board.footprints.iter().position(|f| f.reference() == "J2").unwrap() as u32;
    assert_eq!(p.doc().selection, [Target::Part(plug)]);
    // A click on a cause shows its part.
    let k = own.own.causes.iter().position(|c| c.part.is_some_and(|c| p.doc().board.footprints[c as usize].reference() == "R1")).expect("R1 has a part in it");
    p.finds_exact(("cause", "U1 CH0", k));
    let part = own.own.causes[k].part.unwrap();
    assert_eq!(p.doc().selection, [Target::Part(part)]);
}

#[test]
fn less_warmth_and_years_make_it_better() {
    let mut p = person();
    let before = p.reading("U1 CH0").own.likely(When::Always);
    p.finds_exact(("exact field", "warm"));
    p.command('a');
    p.types("20 to 30");
    p.presses(Key::Enter);
    p.finds_exact(("exact field", "years"));
    p.command('a');
    p.types("0");
    p.presses(Key::Enter);
    p.waits_for_exact();
    assert_eq!((p.app.exact.ask().warm, p.app.exact.ask().years), ((20.0, 30.0), 0.0));
    let after = p.reading("U1 CH0").own.likely(When::Always);
    assert!(after < before, "{after} and {before}");
    // What can't be read changes nothing.
    p.finds_exact(("exact field", "warm"));
    p.command('a');
    p.types("60..20");
    p.presses(Key::Enter);
    p.presses(Key::Escape);
    assert_eq!(p.app.exact.ask().warm, (20.0, 30.0));
}

#[test]
fn what_hangs_at_a_plug_is_typed_there() {
    let mut p = person();
    assert_eq!(p.reading("U1 CH1").own.unit, Unit::Ohms);
    p.finds_exact(("measures", "U1 CH1"));
    p.finds_exact(("exact field", "J3"));
    p.types("ntc 10k 3950 1%");
    p.presses(Key::Enter);
    p.waits_for_exact();
    let own = p.reading("U1 CH1");
    assert_eq!(own.own.unit, Unit::Celsius);
    assert!((0.1..3.0).contains(&own.own.likely(When::Always)), "{}", own.own.likely(When::Always));
    let says = |p: &Person| p.doc().board.footprints.iter().find(|f| f.reference() == "J3").unwrap().field("Sensor").map(str::to_owned);
    assert_eq!(says(&p).as_deref(), Some("ntc 10k 3950 1%"));
    p.command('z');
    p.waits_for_exact();
    assert_eq!((says(&p), p.reading("U1 CH1").own.unit), (None, Unit::Ohms));
}

#[test]
fn one_of_them_goes_into_a_table() {
    let mut p = person();
    p.finds_exact(("measures", "U1 CH0"));
    p.clicks_button("save how exactly it measures");
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameExact(name) if name == "a U1 CH0")));
    let file = std::env::temp_dir().join(format!("exact-{}", std::process::id()));
    p.does(Event::SaveExact(file.clone()));
    let file = file.with_extension("csv");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(text.starts_with("cause,figure,new (V)") && text.contains("resistor R1"), "{text}");
}
