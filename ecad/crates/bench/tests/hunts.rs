//! Looking for what is wrong with a board that doesn't work, with a multimeter.

mod common;

use common::{board, part, two};
use ecad_bench::{Hunt, Seen, Settings, Slip, Take, Wrong};
use ecad_board::{Board, NetId};

fn resistor(name: &str, value: &str, a: &str, b: &str) -> String {
    two("Resistor_SMD:R_0402_1005Metric", name, value, a, b)
}

/// 12 V through a fuse and a diode to a regulator that resistors set, with a light behind it.
fn lamp() -> Board {
    let chip = [("2", "/IN", "IN", "power_in"), ("3", "Net-(U2-SW)", "SW", "output"), ("4", "GND", "GND", "power_in"), ("5", "Net-(U2-FB)", "FB", "input"), ("6", "/EN", "EN", "input")];
    let edge = r#"(gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))"#;
    board(&[
        two("Connector_BarrelJack:BarrelJack", "J1", "12V", "+12V", "GND"),
        two("Fuse:Fuse_1206_3216Metric", "F1", "1A", "+12V", "/FUSED"),
        // A diode has its cathode at pin 1.
        two("Diode_SMD:D_SMA", "D1", "SS34", "/IN", "/FUSED"),
        two("Capacitor_SMD:C_0805_2012Metric", "C2", "10uF 25V", "/IN", "GND"),
        part("Package_SO:SOIC-8", "U2", "MP2307", &chip),
        resistor("R1", "100k", "/IN", "/EN"),
        two("Inductor_SMD:L_0630", "L1", "10uH", "Net-(U2-SW)", "VOUT"),
        resistor("R2", "26k1 1%", "VOUT", "Net-(U2-FB)"),
        resistor("R3", "10k 1%", "Net-(U2-FB)", "GND"),
        two("Capacitor_SMD:C_0805_2012Metric", "C1", "22uF 10V", "VOUT", "GND"),
        resistor("R4", "1k", "VOUT", "/LIGHT"),
        two("LED_SMD:LED_0603", "D2", "GREEN", "GND", "/LIGHT"),
        edge.to_owned(),
    ])
}

fn hunt(board: &Board) -> Hunt {
    Hunt::of(board.clone(), None, &Settings::default(), &|_, _| true).unwrap()
}

fn net(board: &Board, name: &str) -> NetId {
    NetId(board.nets.iter().position(|n| n == name).unwrap() as u32)
}

fn index(board: &Board, name: &str) -> u32 {
    board.footprints.iter().position(|f| f.reference() == name).unwrap() as u32
}

/// The place of a fault in the list that is shown.
fn rank(hunt: &Hunt, lines: &[ecad_bench::Line], wrong: Wrong) -> Option<usize> {
    let entry = hunt.entry_of(wrong)?;
    lines.iter().position(|l| l.entries.contains(&entry))
}

#[test]
fn a_blown_fuse_is_found() {
    let board = lamp();
    let hunt = hunt(&board);
    let volts = |name: &str| hunt.place(Take::Volts(net(&board, name))).unwrap_or_else(|| panic!("{name} can't be measured"));
    let out = hunt.judge(&[Seen::Nothing], &[(volts("+12V"), 12.0), (volts("/FUSED"), 0.0)], &[]);
    assert_eq!(rank(&hunt, &out.lines, Wrong::Open(index(&board, "F1"))), Some(0), "{:?}", out.lines);
    // What is asked for next is always a place, and never one that was left out.
    let next = hunt.judge(&[Seen::Nothing], &[], &[]).next.unwrap();
    assert_ne!(hunt.judge(&[Seen::Nothing], &[], &[next]).next, Some(next));
}

#[test]
fn what_is_seen_counts() {
    let board = lamp();
    let hunt = hunt(&board);
    let light = index(&board, "D2");
    assert!(hunt.can_fail.contains(&light));
    let out = hunt.judge(&[Seen::Fails(light)], &[], &[]);
    let share = |wrong| rank(&hunt, &out.lines, wrong).map_or(0.0, |r| out.lines[r].share);
    assert!(share(Wrong::Turned(light)) > share(Wrong::Turned(index(&board, "C2"))));
}

/// Hides faults by chance, and looks for each of them.
#[test]
fn hidden_faults_are_found() {
    let board = lamp();
    let hunt = hunt(&board);
    let hidden = hunt.hide(&board, None, &Settings::default(), 30, 5).unwrap();
    assert_eq!(hidden.len(), 30);
    let found = |most: usize, slip: Option<Slip>| {
        let is_found = |h: &&ecad_bench::Hidden| {
            let seen: Vec<Seen> = h.seen.into_iter().collect();
            let steps = hunt.seek(h, &seen, most, slip);
            steps.last().is_some_and(|o| o.lines.iter().take(3).any(|l| l.entries.contains(&h.entry)))
        };
        hidden.iter().filter(is_found).count()
    };
    let [all, off, wrong] = [found(8, None), found(8, Some(Slip::Off(0, 0.05))), found(12, Some(Slip::Wrong(1)))];
    assert!(all >= 27 && off >= 26 && wrong >= 24, "{all}, {off} with one reading 5 % off, {wrong} with one that is wrong");
}

#[test]
fn it_can_be_stopped() {
    assert!(Hunt::of(lamp(), None, &Settings::default(), &|_, _| false).is_err());
}

#[test]
fn a_board_without_a_supply_says_so() {
    let board = board(&[resistor("R1", "1k", "A", "B")]);
    match Hunt::of(board, None, &Settings::default(), &|_, _| true) {
        Ok(hunt) => assert!(hunt.is_cold || !hunt.places.is_empty()),
        Err(words) => assert!(!words.is_empty()),
    }
}
