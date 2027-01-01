//! What a board takes asleep, and what the boards taught that others had measured.

mod common;

use common::{board, part, two};
use ecad_bench::{Bench, Settings, Why, pins};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};

fn look(board: &Board, see: impl Fn(&Bench, &dyn Fn(u32) -> String)) {
    let roles = Roles::with_pins(board, &Drawn::default(), &pins(board, None));
    let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
    let bench = Bench::new(board, &roles, &intent, &Settings::default());
    see(&bench, &|part| roles.parts[part as usize].reference.clone());
}

fn regulator(name: &str, [input, enable, out]: [&str; 3]) -> String {
    let pads = [("1", input, "IN", "power_in"), ("2", "GND", "GND", "power_in"), ("3", enable, "EN", "input"), ("5", out, "OUT", "power_out")];
    part("Package_TO_SOT_SMD:SOT-23-5", name, "TLV75733PDBVR", &pads)
}

/// A battery, a regulator that stays on, one that the program switches, and a lamp at the supply.
fn sleeper(more: &[String]) -> Board {
    let mut all = vec![
        two("Connector_JST:JST_PH_1x02", "J2", "LiPo", "VBAT", "GND"),
        regulator("U1", ["VBAT", "/EN", "+3V3"]),
        two("Resistor_SMD:R_0402", "R1", "100K", "VBAT", "/EN"),
        regulator("U3", ["VBAT", "/SENSE_ON", "+3V3_S"]),
        two("Resistor_SMD:R_0402", "R3", "100R", "+3V3_S", "GND"),
        part(
            "Package_DFN_QFN:QFN-32",
            "U4",
            "ESP32-C6FH4",
            &[
                ("5", "+3V3", "VDDPST1", "power_in"),
                ("8", "/SENSE_ON", "GPIO2", "bidirectional"),
                ("29", "+3V3", "VDDA1", "power_in"),
                ("33", "GND", "GND", "power_in"),
            ],
        ),
    ];
    all.extend_from_slice(more);
    board(&all)
}

#[test]
fn what_nobody_switches_off_goes_on() {
    look(&sleeper(&[]), |bench, name| {
        let own = bench.asleep().unwrap().unwrap();
        assert!(own.is_battery);
        // 25 µA of the regulator and 7 of the processor.
        assert!((25e-6..45e-6).contains(&own.amps), "{}", own.amps);
        assert_eq!(name(own.takers[0].part), "U1");
        assert!(own.takers.iter().all(|t| name(t.part) != "R3"), "the program switched it off");
    });
    let lamp = [two("LED_SMD:LED_0603", "D1", "RED", "/LAMP", "+3V3"), two("Resistor_SMD:R_0402", "R4", "1K", "/LAMP", "GND")];
    look(&sleeper(&lamp), |bench, name| {
        let own = bench.asleep().unwrap().unwrap();
        assert!((0.8e-3..2e-3).contains(&own.amps), "{}", own.amps);
        assert!(["D1", "R4"].contains(&&*name(own.takers[0].part)));
        assert_eq!(own.takers[0].how, Why::Follows);
    });
}

/// The row of pads of a Pico is called like the Pico, and hangs at the pin that turns the regulator on.
#[test]
fn a_plug_called_like_a_board_is_only_a_plug() {
    let numbers: Vec<String> = (1..=40).map(|n| n.to_string()).collect();
    let pads: Vec<_> = numbers.iter().map(|n| (&**n, if n == "37" { "/EN" } else { "GND" }, "", "passive")).collect();
    let plug = [part("Library:CON_PICO_40W", "J0", "CON_PICO_40W", &pads)];
    look(&sleeper(&plug), |bench, _| {
        let own = bench.asleep().unwrap().unwrap();
        assert!((25e-6..45e-6).contains(&own.amps), "{}", own.amps);
    });
}

#[test]
fn a_field_tells_what_a_part_takes() {
    let chip = |field: &str| {
        let text = part("Package_SO:SOIC-8", "U9", "XQ7781", &[("1", "+3V3", "VDD", "power_in"), ("2", "GND", "GND", "power_in"), ("3", "/A", "A", "input"), ("4", "/B", "B", "output")]);
        let at = text.find("(pad").unwrap();
        [format!("{}{field}{}", &text[..at], &text[at..])]
    };
    let amps = |board: &Board| {
        let amps = std::cell::Cell::new((0.0, Why::Follows));
        look(board, |bench, name| {
            let own = bench.asleep().unwrap().unwrap();
            let taker = own.takers.iter().find(|t| name(t.part) == "U9").unwrap();
            amps.set((taker.amps, taker.how));
        });
        amps.get()
    };
    let (guess, told) = (amps(&sleeper(&chip(""))), amps(&sleeper(&chip("(property \"Sleep\" \"80uA\" (at 0 0) (layer \"F.Fab\"))"))));
    assert_eq!((guess.1, told.1), (Why::Guess, Why::Sheet));
    assert!(guess.0 < 5e-6 && told.0 > 60e-6, "{guess:?} {told:?}");
}

/// A converter that nobody knows makes its supply, although that stands at the same plug as what comes in.
#[test]
fn what_is_made_comes_from_no_plug() {
    let board = board(&[
        part("Connector_PinHeader:PinHeader_1x03", "J1", "Out", &[("1", "VIN", "", "passive"), ("2", "GND", "", "passive"), ("3", "VOUT", "", "passive")]),
        part(
            "Package_TO_SOT_SMD:SOT-23-5",
            "U1",
            "QQ3429",
            &[("1", "VIN", "EN", "passive"), ("2", "GND", "GND", "passive"), ("3", "/LX", "LX", "passive"), ("4", "VIN", "VIN", "passive"), ("5", "/FB", "FB", "passive")],
        ),
        two("Inductor_SMD:L_1210", "L1", "2.2uH", "/LX", "VOUT"),
        two("Resistor_SMD:R_0402", "R1", "453k", "VOUT", "/FB"),
        two("Resistor_SMD:R_0402", "R2", "100k", "/FB", "GND"),
        two("Capacitor_SMD:C_1206", "C1", "22uF", "VIN", "GND"),
        two("Capacitor_SMD:C_1206", "C2", "22uF", "VOUT", "GND"),
    ]);
    look(&board, |bench, _| {
        let fed: Vec<NetId> = bench.inputs.iter().map(|i| i.net).collect();
        let net = |name: &str| NetId(board.nets.iter().position(|n| n == name).unwrap() as u32);
        assert_eq!(fed, [net("VIN")]);
    });
}

/// The memory of an ESP32-S3 is fed by the chip, and not out of nowhere.
#[test]
fn a_processor_feeds_its_memory() {
    let numbers: Vec<String> = (30..50).map(|n| n.to_string()).collect();
    let mut pads = vec![
        ("20", "+3V3", "VDD3P3_RTC", "passive"), ("46", "+3V3", "VDD3P3_CPU", "passive"), ("29", "/VDD_SPI", "VDD_SPI", "passive"), ("57", "GND", "GND", "passive"),
    ];
    pads.extend(numbers.iter().filter(|n| *n != "46").map(|n| (&**n, "", "", "passive")));
    let more = [
        part("Package_DFN_QFN:QFN-56", "U5", "ESP32-S3R8", &pads),
        part("Package_SON:USON-8", "U6", "GD25Q64E", &[("8", "/VDD_SPI", "VCC", "power_in"), ("4", "GND", "GND", "power_in")]),
    ];
    look(&sleeper(&more), |bench, _| {
        assert_eq!(bench.inputs.len(), 1, "{:?}", bench.inputs.iter().map(|i| i.net).collect::<Vec<_>>());
    });
}

/// The pin that sets a regulator brings no power, and what it makes is called so behind its diode.
#[test]
fn a_regulator_is_set_by_its_pin_and_not_fed_there() {
    let board = board(&[
        part("Package_TO_SOT_THT:TO-220-3", "U3", "LM1117-ADJ", &[("1", "/SET", "ADJ", "power_in"), ("2", "VOUT", "VO", "power_out"), ("3", "VIN", "VI", "power_in")]),
        two("Diode_THT:D_DO-41", "D1", "1N5819", "+16V", "VOUT"),
        two("Diode_THT:D_DO-41", "D2", "1N5819", "VOUT", "/SET"),
        two("Resistor_THT:R_Axial", "R10", "1k", "VOUT", "/SET"),
        part("Package_TO_SOT_THT:TO-220-3", "U8", "LM7812CT", &[("1", "+16V", "VI", "power_in"), ("2", "GND", "GND", "power_in"), ("3", "+12V", "VO", "power_out")]),
        two("Capacitor_SMD:C_1206", "C1", "10uF", "+16V", "GND"),
        two("Capacitor_SMD:C_1206", "C4", "4.7uF", "/SET", "GND"),
        two("Capacitor_SMD:C_1206", "C3", "47uF", "VIN", "GND"),
    ]);
    look(&board, |bench, _| {
        let fed: Vec<&str> = bench.inputs.iter().map(|i| &*board.nets[i.net.0 as usize]).collect();
        assert_eq!(fed, ["VIN"]);
        assert!(bench.inputs[0].volts > 16.0, "{}", bench.inputs[0].volts);
    });
}

/// An amplifier for radio waves gets its power through coils at its outputs and makes none.
#[test]
fn a_radio_amplifier_makes_no_supply() {
    let board = board(&[
        part("Connector_PinHeader:PinHeader_1x02", "J1", "5V", &[("1", "+5V", "", "passive"), ("2", "GND", "", "passive")]),
        part("Package_TO_SOT_SMD:SOT-23-6", "U1", "XX7527", &[("1", "5V_RF", "VOUT", "power_out"), ("2", "GND", "GND", "power_in"), ("4", "+5V", "EN", "input"), ("6", "+5V", "VIN", "power_in")]),
        part("Package_DFN_QFN:QFN-24", "U2", "ADL5330", &[("2", "5V_RF", "VPS1", "power_in"), ("3", "GND", "COM1", "power_in"), ("15", "/OPN", "OPLO", "output"), ("16", "/OPP", "OPHI", "output")]),
        two("Inductor_SMD:L_0402", "L1", "120n", "5V_RF", "/OPN"),
        two("Inductor_SMD:L_0402", "L2", "120n", "5V_RF", "/OPP"),
        two("Capacitor_SMD:C_0402", "C1", "1u", "5V_RF", "GND"),
    ]);
    look(&board, |bench, _| {
        let fed: Vec<&str> = bench.inputs.iter().map(|i| &*board.nets[i.net.0 as usize]).collect();
        assert_eq!(fed, ["+5V"]);
    });
}
