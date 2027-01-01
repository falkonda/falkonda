//! Sparks and kicks beside the board.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_app::shocks::Weight;
use ecad_board::Board;

/// A pad with its number, its net, and what the chip calls it.
type Pad<'a> = (&'a str, &'a str, &'a str);

fn part(lib: &str, name: &str, value: &str, x: f64, pads: &[Pad]) -> String {
    let pads: String = pads.iter().enumerate().map(|(i, (n, net, does))| {
        let y = 1.5 * i as f64 - 1.5;
        format!(r#"(pad "{n}" smd rect (at 0 {y}) (size 1 1) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{does}") (pintype "bidirectional"))"#)
    }).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// A USB plug and a processor, and a relay that a transistor switches, with a diode or without.
fn board(has_diode: bool) -> Board {
    let mut parts = vec![
        part("Connector_USB:USB_B", "J1", "USB_B", 5.0, &[("1", "+5V", "VBUS"), ("2", "/D-", "D-"), ("3", "/D+", "D+"), ("4", "GND", "GND")]),
        part("Capacitor_SMD:C_0805", "C1", "10uF 16V", 12.0, &[("1", "+5V", ""), ("2", "GND", "")]),
        part("Package_QFP:LQFP-48_7x7mm_P0.5mm", "U2", "STM32F103C8Tx", 30.0, &[
            ("1", "+3V3", "VDD"), ("8", "GND", "VSS"), ("32", "/D-", "PA11"), ("33", "/D+", "PA12"), ("10", "/GATE", "PA0"),
        ]),
        part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U1", "AMS1117-3.3", 20.0, &[("1", "GND", "GND"), ("2", "+3V3", "VO"), ("3", "+5V", "VI")]),
        part("Package_TO_SOT_SMD:SOT-23", "Q1", "AO3400A", 40.0, &[("1", "/GATE", "G"), ("2", "GND", "S"), ("3", "/COIL", "D")]),
        part("Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C", "K1", "SRD-05VDC-SL-C", 55.0, &[("2", "+5V", ""), ("5", "/COIL", "")]),
    ];
    if has_diode {
        parts.push(part("Diode_SMD:D_SOD-123", "D1", "1N4148W", 47.0, &[("1", "+5V", "K"), ("2", "/COIL", "A")]));
    }
    Board::parse(format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 70 25) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    ))
    .unwrap()
}

fn waits(p: &mut Person) {
    for _ in crate::person::patience() {
        p.wait(0.01);
        if !p.app.shocks.is_busy() {
            return p.wait(0.5);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the sparks are never worked out");
}

fn person(has_diode: bool) -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board(has_diode)));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::F(11));
    p.does(Event::Mods(Default::default()));
    waits(&mut p);
    p
}

#[test]
fn the_worst_comes_first_and_is_shown_on_the_board() {
    let mut p = person(false);
    let found = p.app.shocks.found().expect("it is worked out").clone();
    let relay = found.items.iter().find(|i| i.is_coil).expect("the relay");
    assert_eq!((relay.weight, relay.jump.is_some()), (Weight::Bad, true), "{:?}", relay.says);
    let plug = found.items.iter().position(|i| !i.is_coil && i.weight == Weight::Bad).expect("the plug");
    assert!(found.items.is_sorted_by_key(|i| i.weight));
    // A click opens it, selects the plug and draws the spark.
    let item = &found.items[plug];
    assert!(item.flash.as_ref().is_some_and(|f| f.gun.len() > 100));
    p.clicks_button(&item.says.head);
    p.wait(0.5);
    assert_eq!(p.app.shocks.picked, Some(plug));
    assert!(p.has().concat().contains("J1"), "{:?}", p.has());
}

#[test]
fn a_diode_ends_the_warning() {
    let p = person(true);
    let relay = p.app.shocks.found().unwrap().items.iter().find(|i| i.is_coil).unwrap().clone();
    assert_eq!(relay.weight, Weight::Fine, "{:?}", relay.says);
}

#[test]
fn a_stronger_spark_is_worked_out_again() {
    let mut p = person(true);
    p.clicks_button("spark of 8 kV");
    waits(&mut p);
    assert_eq!(p.app.shocks.found().unwrap().kilovolts, 8.0);
    // Closed and opened again, the strength stays.
    p.app.run(Command::Shocks);
    p.wait(0.2);
    p.app.run(Command::Shocks);
    waits(&mut p);
    assert_eq!(p.app.shocks.kilovolts, 8.0);
}
