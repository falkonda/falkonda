//! What the drawings of small radio boards taught: they name a diode by its band wrongly, share the
//! footprint of the other kind of transistor, and draw the row of their own pads as a chip.

mod common;

use common::{board, part, two};
use ecad_bench::{Bench, Settings, State, Work, pins};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};

/// Pads without names of their pins.
fn bare(lib: &str, name: &str, value: &str, nets: &[&str]) -> String {
    let numbers: Vec<String> = (1..=nets.len()).map(|n| n.to_string()).collect();
    let pads: Vec<_> = numbers.iter().zip(nets).map(|(n, net)| (&**n, *net, "", "passive")).collect();
    part(lib, name, value, &pads)
}

/// A USB plug feeds a converter through a diode, a transistor lets the battery in when it is gone, and another one
/// shorts the plug if it gets far too much. A radio has a small coil in its supply.
fn small(has_plug: bool) -> Board {
    let pads: Vec<String> = (1..=14).map(|n| n.to_string()).collect();
    let nets = ["/D0", "/D1", "/D2", "/D3", "/D4", "/D5", "/D6", "/D7", "/D8", "/D9", "/D10", "+3V3", "GND", "VBUS"];
    let names = ["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "3V3_OUT", "GND", "VBUS"];
    let row: Vec<_> = pads.iter().zip(nets).zip(names).map(|((n, net), name)| (&**n, net, name, "passive")).collect();
    let field = |pins: [&'static str; 3]| [("1", pins[0], "G", "passive"), ("2", pins[1], "S", "passive"), ("3", pins[2], "D", "passive")];
    let all = [
        part(
            "Connector_USB:USB_C_Receptacle",
            "USB1",
            "USB2.0 Type C",
            &[("A4", "VBUS", "VBUS", "passive"), ("A1", "GND", "GND", "passive"), ("A6", "/DP", "D+", "passive")],
        ),
        two("Connector_JST:JST_PH_1x02", "J2", "LiPo", "VBAT", "GND"),
        bare("Diode:DFN1006-2L", "D1", "LMBR4010BST5G", &["VBUS", "+5V"]),
        bare("Diode:DFN1006-2L", "D3", "LNZ8F5V6T5G", &["/GUARD", "VBUS"]),
        two("Resistor_SMD:R_0201", "R19", "2.2K", "GND", "/GUARD"),
        part("Mosfet:PMOS_1.0X0.6", "Q2", "LN237N3T5G", &field(["/GUARD", "GND", "VBUS"])),
        part("Mosfet:PMOS_1.0X0.6", "Q1", "LP0404N3T5G", &field(["VBUS", "+5V", "VBAT"])),
        part(
            "Package_BGA:BGA-6",
            "U1",
            "SGM6029",
            &[
                ("A1", "GND", "GND", "passive"),
                ("A2", "+3V3", "VOS", "passive"),
                ("B1", "+5V", "VIN", "passive"),
                ("B2", "/SW", "SW", "passive"),
                ("C2", "+5V", "EN", "passive"),
            ],
        ),
        two("Inductor_SMD:L_0603", "L1", "470nH", "/SW", "+3V3"),
        two("Inductor_SMD:L_0201", "L2", "2nH", "/VDDA", "+3V3"),
        two("Capacitor_SMD:C_0402", "C1", "10uF", "+3V3", "GND"),
        two("Capacitor_SMD:C_0402", "C2", "10uF", "+5V", "GND"),
        two("Capacitor_SMD:C_0402", "C3", "1uF", "VBUS", "GND"),
        two("Capacitor_SMD:C_0402", "C4", "1uF", "VBAT", "GND"),
        part(
            "Package_DFN_QFN:QFN-32",
            "U4",
            "ESP32-C6FH4",
            &[
                ("2", "/VDDA", "VDDA3P3", "passive"),
                ("5", "+3V3", "VDDPST1", "passive"),
                ("8", "/D2", "GPIO2", "passive"),
                ("29", "+3V3", "VDDA1", "passive"),
                ("33", "GND", "GND", "passive"),
            ],
        ),
        part("Module:XIAO-14P", "U2", "XIAO-Add-On", &row),
    ];
    board(&all[usize::from(!has_plug)..])
}

fn see(plug: Option<f64>, look: impl Fn(&Bench, &State, &dyn Fn(&str) -> NetId, &dyn Fn(&str) -> usize)) {
    let board = small(plug.is_some());
    let roles = Roles::with_pins(&board, &Drawn::default(), &pins(&board, None));
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let net = |name: &str| NetId(board.nets.iter().position(|n| n == name).unwrap() as u32);
    let part = |name: &str| roles.parts.iter().position(|p| p.reference == name).unwrap();
    let settings = Settings { volts: plug.map(|v| (net("VBUS"), v)).into_iter().collect(), ..Settings::default() };
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let state = bench.run(Work::Normal).unwrap();
    look(&bench, &state, &net, &part);
}

#[test]
fn nothing_shorts_the_plug() {
    see(Some(5.0), |bench, state, net, _| {
        let volts = |name: &str| state.volts[net(name).0 as usize];
        let input = |name: &str| bench.inputs.iter().find(|i| i.net == net(name)).unwrap();
        let takes = |name: &str| state.amps[input(name).element][0].abs();
        assert!((volts("+3V3") - 3.3).abs() < 0.1, "{}", volts("+3V3"));
        // One diode below the plug.
        assert!((4.4..4.95).contains(&volts("+5V")), "{}", volts("+5V"));
        // What an ESP32-C6 takes that does nothing, less by the converter.
        assert!((0.01..0.12).contains(&takes("VBUS")), "{}", takes("VBUS"));
    });
}

/// The guard does what it is there for: with 9 V at the plug it takes amperes.
#[test]
fn too_much_is_shorted() {
    see(Some(9.0), |_, state, _, part| {
        let watts = state.watts[part("Q2")];
        assert!(watts > 5.0, "{watts}");
    });
}

/// 3.3 V for a radio come from one cell, which has more than that nearly until it is empty.
#[test]
fn one_cell_is_enough_for_a_radio() {
    see(None, |bench, state, net, _| {
        let battery = bench.inputs.iter().find(|i| i.net == net("VBAT")).unwrap();
        assert_eq!((battery.volts, battery.cells), (3.7, 1));
        let volts = state.volts[net("+3V3").0 as usize];
        assert!((volts - 3.3).abs() < 0.1, "{volts}");
    });
}
