//! Sparks at plugs and buttons, and the kick of coils.

mod common;

use common::{board, part, two};
use ecad_bench::{Bench, Fails, KickFault, Load, Reach, Settings, State, USUAL, Work};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};

fn with<T>(parts: &[String], look: impl FnOnce(&Bench, &State, &dyn Fn(u32) -> String) -> T) -> T {
    let board: Board = board(parts);
    let roles = Roles::of(&board);
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &Settings::default());
    let rest = bench.run(Work::Normal).unwrap();
    look(&bench, &rest, &|part| roles.parts[part as usize].reference.clone())
}

fn at(text: String, x: f64) -> String {
    text.replacen("(at 10 10)", &format!("(at {x} 10)"), 1)
}

/// A USB plug, a processor 30 mm away, and what is needed to run it.
fn usb(others: &[String]) -> Vec<String> {
    let plug = part("Connector_USB:USB_B", "J1", "USB_B", &[
        ("1", "+5V", "VBUS", "power_in"),
        ("2", "/D-", "D-", "bidirectional"),
        ("3", "/D+", "D+", "bidirectional"),
        ("4", "GND", "GND", "power_in"),
    ]);
    let regulator = part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U1", "AMS1117-3.3", &[
        ("1", "GND", "GND", "power_in"),
        ("2", "+3V3", "VO", "power_out"),
        ("3", "+5V", "VI", "power_in"),
    ]);
    let chip = part("Package_QFP:LQFP-48_7x7mm_P0.5mm", "U2", "STM32F103C8Tx", &[
        ("1", "+3V3", "VDD", "power_in"),
        ("8", "GND", "VSS", "power_in"),
        ("32", "/D-", "PA11", "bidirectional"),
        ("33", "/D+", "PA12", "bidirectional"),
        ("10", "/BUTTON", "PA0", "bidirectional"),
    ]);
    let mut all = vec![
        plug,
        at(regulator, 20.0),
        at(chip, 40.0),
        at(two("Capacitor_SMD:C_0805", "C1", "10uF", "+5V", "GND"), 14.0),
        at(two("Capacitor_SMD:C_0805", "C2", "10uF", "+3V3", "GND"), 30.0),
        at(two("Capacitor_SMD:C_0402", "C3", "100nF", "+3V3", "GND"), 38.0),
    ];
    all.extend_from_slice(others);
    all
}

fn protection(x: f64) -> String {
    let one = part("Package_TO_SOT_SMD:SOT-23-6", "D1", "USBLC6-2SC6", &[
        ("1", "/D-", "I/O1", "passive"),
        ("2", "GND", "GND", "passive"),
        ("3", "/D+", "I/O2", "passive"),
        ("5", "+5V", "VBUS", "passive"),
    ]);
    at(one, x)
}

#[test]
fn a_missing_protection_is_told_and_cured() {
    with(&usb(&[]), |bench, rest, name| {
        let sparks = bench.sparks(rest, USUAL);
        assert!(sparks.left_out.is_empty(), "{:?}", sparks.left_out);
        let data: Vec<_> = sparks.all.iter().filter(|s| s.hits.first().is_some_and(|h| name(h.pad.part) == "U2")).collect();
        assert_eq!(data.len(), 2);
        for s in data {
            assert_eq!((s.reach, s.fails), (Reach::Outside, Some(Fails::Missing)));
            assert!((1.5..3.5).contains(&s.bears), "{}", s.bears);
            let shield = s.shield.as_ref().unwrap();
            assert!(shield.is_new && shield.bears > USUAL, "{shield:?}");
        }
        // The capacitor at the supply takes all of it.
        let supply = sparks.all.iter().find(|s| s.pad.pad == 0).unwrap();
        assert!(supply.fails.is_none() && supply.bears > 8.0, "{supply:?}");
    });
}

#[test]
fn a_protected_plug_gets_no_warning() {
    with(&usb(&[protection(12.0)]), |bench, rest, _| {
        for kilovolts in [2.0, 4.0, 6.0] {
            let sparks = bench.sparks(rest, kilovolts);
            for s in &sparks.all {
                assert!(s.fails.is_none(), "{kilovolts} kV: {s:?}");
            }
        }
    });
}

/// The same part does nothing if the spark passes the chip first, and more copper is in the way to it.
#[test]
fn a_protection_that_is_too_far_away_is_told() {
    with(&usb(&[protection(160.0)]), |bench, rest, name| {
        let sparks = bench.sparks(rest, 8.0);
        let data = sparks.all.iter().find(|s| s.hits.first().is_some_and(|h| name(h.pad.part) == "U2")).unwrap();
        assert_eq!(data.fails, Some(Fails::TooFar), "{data:?}");
        assert!(data.guards[0].mm > 140.0 && data.guards[0].henries > 5e-8);
        let shield = data.shield.as_ref().unwrap();
        assert_eq!(shield.moves.map(name).as_deref(), Some("D1"));
        assert!(shield.bears > 1.3 * data.bears);
    });
}

/// A field of the part says what it bears.
#[test]
fn a_chip_that_bears_it_needs_nothing() {
    let mut parts = usb(&[]);
    parts[2] = parts[2].replacen("(property \"Value\"", "(property \"ESD\" \"8kV\" (at 0 0) (layer \"F.Fab\")) (property \"Value\"", 1);
    with(&parts, |bench, rest, _| {
        let sparks = bench.sparks(rest, USUAL);
        for s in &sparks.all {
            assert!(s.fails.is_none(), "{s:?}");
        }
        let told = sparks.all.iter().flat_map(|s| &s.hits).filter(|h| h.is_told).count();
        assert_eq!(told, 2);
    });
}

/// A button is reached by a finger, and a resistor with a capacitor keeps the spark from the chip.
#[test]
fn a_button_with_a_filter_is_safe() {
    let button = |net: &str| two("Button_Switch_SMD:SW_Push_4x4mm", "SW1", "Push", net, "GND");
    let is_bad = |others: &[String]| with(&usb(others), |bench, rest, _| {
        let sparks = bench.sparks(rest, USUAL);
        let own = sparks.all.iter().find(|s| s.reach == Reach::Finger).unwrap();
        println!("{own:?}");
        own.fails.is_some()
    });
    assert!(is_bad(&[button("/BUTTON")]));
    let filter = [
        button("/FINGER"),
        two("Resistor_SMD:R_0603", "R1", "1k", "/FINGER", "/BUTTON"),
        two("Capacitor_SMD:C_0603", "C9", "100nF", "/FINGER", "GND"),
    ];
    assert!(!is_bad(&filter));
}

/// A relay for 12 V at a transistor that is made for 45 V.
fn relay(others: &[String]) -> Vec<String> {
    let relay = part("Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C", "K1", "SRD-12VDC-SL-C", &[
        ("1", "/COM", "", "passive"),
        ("2", "+12V", "", "passive"),
        ("3", "/NO", "", "passive"),
        ("4", "/NC", "", "passive"),
        ("5", "/COIL", "", "passive"),
    ]);
    let transistor = part("Package_TO_SOT_SMD:SOT-23", "Q1", "BC817", &[
        ("1", "/BASE", "B", "input"),
        ("2", "GND", "E", "passive"),
        ("3", "/COIL", "C", "passive"),
    ]);
    let mut all = vec![
        two("Connector_BarrelJack:BarrelJack", "J1", "12V", "+12V", "GND"),
        relay,
        transistor,
        two("Resistor_SMD:R_0603", "R1", "1k", "/BASE", "GND"),
    ];
    all.extend_from_slice(others);
    all
}

#[test]
fn a_relay_without_a_diode_kicks() {
    with(&relay(&[]), |bench, rest, name| {
        let kicks = bench.kicks(rest);
        let [k] = &kicks.all[..] else { panic!("{kicks:?}") };
        println!("{k:?}");
        assert_eq!((k.load, name(k.switch).as_str(), k.fault), (Load::Relay, "Q1", Some(KickFault::Missing)));
        // Relays for cars, which take three times as much, were measured at 1000 to 1500 V.
        assert!((500.0..1500.0).contains(&k.alone), "{}", k.alone);
        assert!(k.peak.unwrap() > k.rated && k.is_told && k.rated == 45.0);
        // All that was in the coil goes through the transistor, and what its supply gives meanwhile.
        let stored = 0.5 * k.henries * k.amps * k.amps;
        assert!((1.0..1.6).contains(&(k.joules / stored)), "{} of {stored}", k.joules);
        let cure = k.cure.as_ref().unwrap();
        assert!(cure.name.starts_with("1N4148") && cure.peak < 14.0, "{cure:?}");
    });
}

#[test]
fn a_diode_catches_it_only_the_right_way_round() {
    let diode = |a: &str, b: &str| two("Diode_SMD:D_SOD-123", "D1", "1N4148W", a, b);
    // Pin 1 is the cathode.
    with(&relay(&[diode("+12V", "/COIL")]), |bench, rest, _| {
        let kicks = bench.kicks(rest);
        let k = &kicks.all[0];
        println!("{k:?}");
        assert!(k.fault.is_none() && k.peak.unwrap() < 14.5 && k.by.len() == 1);
        // By the formula for a coil with its resistance and a diode of 0.8 V, until a fifth is left.
        let (ohms, less) = (k.volts / k.amps, 0.8 / (k.volts / k.amps));
        let wanted = k.henries / ohms * ((k.amps + less) / (0.2 * k.amps + less)).ln();
        assert!((k.goes_on / wanted - 1.0).abs() < 0.03, "{} instead of {wanted}", k.goes_on);
    });
    with(&relay(&[diode("/COIL", "+12V")]), |bench, rest, _| {
        assert_eq!(bench.kicks(rest).all[0].fault, Some(KickFault::Backwards));
    });
}

/// A Darlington array has its diodes inside, but they only help with its pin COM at the supply.
#[test]
fn a_driver_wants_its_common_pin_at_the_supply() {
    let fault = |common: &str| {
        let mut parts = relay(&[]);
        parts[2] = part("Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", "U1", "ULN2003A", &[
            ("1", "/IN", "I1", "input"),
            ("8", "GND", "GND", "power_in"),
            ("9", common, "COM", "passive"),
            ("16", "/COIL", "O1", "open_collector"),
        ]);
        with(&parts, |bench, rest, _| bench.kicks(rest).all[0].fault)
    };
    assert_eq!(fault("+12V"), None);
    assert_eq!(fault("/NOWHERE"), Some(KickFault::Missing));
}
