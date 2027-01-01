//! Two versions of a small board: what is told goes by a calculation by hand, and nothing is told for equal ones.

use ecad_behaviour::{Behaviour, Edge, Kind, Shift, Turn, Way, headline, shifts};
use ecad_bench::Settings;
use ecad_board::{Board, NetId};
use ecad_geom::{Angle, pt};
use std::sync::atomic::AtomicBool;

/// A part at a place in millimetres: folder and name, reference, value, and its pads as number, net, function and kind.
type Part<'a> = (&'a str, &'a str, &'a str, [i32; 2], &'a [[&'a str; 4]]);

fn board(parts: &[Part]) -> Board {
    let mut text = String::from(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))"#,
    );
    let mut before: std::collections::BTreeMap<&str, [f64; 2]> = Default::default();
    for (lib, name, value, [x, y], pads) in parts {
        text += &format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab"))"#
        );
        for ([number, net, function, kind], i) in pads.iter().zip(0..) {
            text += &format!(
                r#"(pad "{number}" smd rect (at {} 0) (size 1 1) (layers "F.Cu") (net "{net}") (pinfunction "{function}") (pintype "{kind}"))"#,
                2 * i
            );
        }
        text += ")";
        // Straight from pad to pad. That tracks cross doesn't matter to a net of its own.
        for ([_, net, ..], i) in pads.iter().zip(0..) {
            let here = [f64::from(x + 2 * i), f64::from(*y)];
            if let Some([a, b]) = before.insert(net, here) {
                let [c, d] = here;
                text += &format!(r#"(segment (start {a} {b}) (end {c} {d}) (width 0.5) (layer "F.Cu") (net "{net}"))"#);
            }
        }
    }
    Board::parse(text + ")").unwrap()
}

const fn two<'a>(a: &'a str, b: &'a str) -> [[&'a str; 4]; 2] {
    [["1", a, "1", "passive"], ["2", b, "2", "passive"]]
}

/// 5 V from a plug, a linear regulator for 3.3 V, and a resistor that takes what a circuit would.
fn linear(load: &str) -> Board {
    let pins = [["1", "GND", "GND", "power_in"], ["2", "+3V3", "VO", "power_out"], ["3", "+5V", "VI", "power_in"]];
    board(&[
        ("Connector_BarrelJack:BarrelJack", "J1", "5V", [5, 10], &two("+5V", "GND")),
        ("Package_TO_SOT_SMD:SOT-223-3", "U1", "AMS1117-3.3", [20, 10], &pins),
        ("Resistor_SMD:R_2512", "R1", load, [45, 10], &two("+3V3", "GND")),
        ("Capacitor_SMD:C_0805_2012Metric", "C1", "10uF 25V", [30, 25], &two("+3V3", "GND")),
    ])
}

/// 12 V, and a switching regulator whose resistors set what comes out.
fn switching(upper: &str) -> Board {
    let pins = [
        ["2", "+12V", "IN", "power_in"],
        ["3", "Net-(U2-SW)", "SW", "output"],
        ["4", "GND", "GND", "power_in"],
        ["5", "Net-(U2-FB)", "FB", "input"],
    ];
    board(&[
        ("Connector_BarrelJack:BarrelJack", "J1", "12V", [5, 10], &two("+12V", "GND")),
        ("Package_SO:SOIC-8", "U2", "MP2307", [15, 10], &pins),
        ("Inductor_SMD:L_0630", "L1", "10uH", [30, 10], &two("Net-(U2-SW)", "VOUT")),
        ("Resistor_SMD:R_0402_1005Metric", "R2", upper, [30, 20], &two("VOUT", "Net-(U2-FB)")),
        ("Resistor_SMD:R_0402_1005Metric", "R3", "10k", [30, 28], &two("Net-(U2-FB)", "GND")),
        ("Resistor_SMD:R_2512", "R9", "33", [45, 10], &two("VOUT", "GND")),
        ("Capacitor_SMD:C_0805_2012Metric", "C1", "22uF 25V", [45, 25], &two("VOUT", "GND")),
    ])
}

/// 5 V that fills a capacitor through a resistor.
fn slow(farad: &str) -> Board {
    board(&[
        ("Connector_BarrelJack:BarrelJack", "J1", "5V", [5, 10], &two("+5V", "GND")),
        ("Resistor_SMD:R_2512", "R1", "22", [20, 10], &two("+5V", "VCC")),
        ("Resistor_SMD:R_1206_3216Metric", "R2", "1k", [45, 10], &two("VCC", "GND")),
        ("Capacitor_THT:CP_Radial_D6.3mm", "C1", farad, [30, 25], &two("VCC", "GND")),
    ])
}

fn of(b: &Board) -> Behaviour {
    Behaviour::of(b.clone(), None, &Settings::default(), &AtomicBool::new(false)).unwrap()
}

fn told(old: &Board, new: &Board, all: bool) -> Vec<Shift> {
    shifts(&of(old), &of(new), &ecad_diff::same(old, new), all)
}

/// The numbers of the first line that is about this and says so.
fn numbers(all: &[Shift], kind: Kind, name: &str, says: &str) -> [f64; 2] {
    let is_it = |s: &&Shift| s.kind == kind && s.name == name && s.short.contains(says);
    let s = all.iter().find(is_it).unwrap_or_else(|| panic!("no {name} {says} in {all:#?}"));
    [s.before.unwrap(), s.after.unwrap()]
}

#[track_caller]
fn near([a, b]: [f64; 2], [c, d]: [f64; 2], share: f64) {
    assert!((a - c).abs() <= share * c.abs() && (b - d).abs() <= share * d.abs(), "{a} and {b}, not {c} and {d}");
}

#[test]
fn half_the_load_halves_current_and_heat() {
    let (old, new) = (linear("33"), linear("66"));
    let all = told(&old, &new, false);
    // By Ohm: 3.3 V at 33 and at 66 ohms.
    near(numbers(&all, Kind::Supplies, "+3V3", "less"), [0.1, 0.05], 0.005);
    // All that the plug gives is heat, at 5 V.
    near(numbers(&all, Kind::Supplies, "The board", "less"), [0.5, 0.25], 0.005);
    let heat = |s: &Shift| s.more.contains("It makes 165 mW of heat, was 329 mW") || s.more.contains("It makes 85 mW of heat, was 169 mW");
    assert_eq!(all.iter().filter(|s| s.kind == Kind::Heat && heat(s) && s.short.ends_with("cooler")).count(), 2, "{all:#?}");
    // With half the heat everywhere, everything is half as much warmer than the air, but for what warm air carries.
    let [before, after] = numbers(&all, Kind::Heat, "U1 (AMS1117-3.3)", "cooler").map(|c| c - 25.0);
    assert!((0.48..0.58).contains(&(after / before)), "{before} and {after}");
    // The voltage stays, so there is no word about it.
    assert!(!all.iter().any(|s| s.unit == "V" && s.short.contains("er")), "{all:#?}");
    assert!(headline(&all).contains("R1 is "), "{}", headline(&all).english());

    // The other way round it is the other way round.
    let back = told(&new, &old, false);
    near(numbers(&back, Kind::Supplies, "+3V3", "more"), [0.05, 0.1], 0.005);
    assert!(back.iter().any(|s| s.kind == Kind::Troubles && s.turn == Turn::Worse && s.short == "New"));
    assert!(all.iter().any(|s| s.kind == Kind::Troubles && s.turn == Turn::Better && s.short == "Gone"));
}

#[test]
fn a_resistor_sets_the_voltage() {
    let all = told(&switching("26k1"), &switching("31k6"), false);
    // The chip holds 0.925 V at the middle of the two resistors.
    let volts = [0.925 * (1.0 + 2.61), 0.925 * (1.0 + 3.16)];
    near(numbers(&all, Kind::Supplies, "VOUT", "higher"), volts, 0.001);
    near(numbers(&all, Kind::Supplies, "VOUT", "more"), volts.map(|v| v / 33.0), 0.005);
    let words: Vec<String> = all.iter().filter(|s| s.name == "VOUT").map(|s| s.words().into()).collect();
    assert_eq!(words[0], "509 mV higher: 3.85 V, was 3.34 V");
}

#[test]
fn a_larger_capacitor_starts_later() {
    let all = told(&slow("100uF"), &slow("220uF"), false);
    // Through 22 ohms, beside which 1 kilohm draws, up to 90 %.
    let time = |farad: f64| 1.0 / (1.0 / 22.0 + 1.0 / 1000.0) * farad * 10f64.ln();
    near(numbers(&all, Kind::Start, "VCC", "later"), [time(100e-6), time(220e-6)], 0.03);
    assert!(headline(&all).contains("VCC starts "), "{}", headline(&all).english());
    assert!(all.iter().all(|s| s.kind == Kind::Start), "{all:#?}");
}

#[test]
fn equal_versions_do_the_same() {
    let boards = ["blinker", "light"].map(|n| Board::open(format!("../app/courses/{n}.kicad_pcb").as_ref()).unwrap());
    for board in boards.iter().chain([&linear("33"), &switching("26k1")]) {
        let all = told(board, board, true);
        assert!(all.is_empty(), "{all:#?}");
        assert_eq!(headline(&all), "Does the same as before.");
    }
}

#[test]
fn where_a_board_lies_changes_nothing() {
    for old in [linear("33"), switching("26k1")] {
        let mut new = old.clone();
        let doc = &new.doc;
        let kinds = ["footprint", "segment", "gr_rect"];
        let all: Vec<_> = doc.children(doc.root()).filter(|&n| doc.head(n).is_some_and(|h| kinds.contains(&h))).collect();
        new.edit("Turn", |e| e.rotate(&all, pt(100_000_000, 100_000_000), Angle(10.0))).unwrap();
        let all = told(&old, &new, true);
        // Something is a hair different, and it is known to be nothing.
        assert!(!all.is_empty() && all.iter().all(|s| s.is_little), "{all:#?}");
        assert_eq!(headline(&all), "Does the same as before.");
    }
}


#[test]
fn a_demo_board_blinks_faster_with_another_resistor() {
    let text = std::fs::read_to_string("../app/courses/blinker.kicad_pcb").unwrap();
    // As its course asks for them, at first.
    let with = |values: &[(&str, &str)]| {
        let mut parts: Vec<String> = text.split("(property \"Reference\" \"").map(ToOwned::to_owned).collect();
        for part in &mut parts {
            if let Some((_, value)) = values.iter().find(|v| part.starts_with(&format!("{}\"", v.0))) {
                *part = part.replacen("(property \"Value\" \"10k\"", &format!("(property \"Value\" \"{value}\""), 1);
            }
        }
        Board::parse(parts.join("(property \"Reference\" \"")).unwrap()
    };
    let old = with(&[("C1", "10uF"), ("C2", "10nF"), ("R3", "1k")]);
    let new = with(&[("C1", "10uF"), ("C2", "10nF"), ("R3", "1k"), ("R2", "4k7")]);
    let all = told(&old, &new, true);
    // The light says it for the nets, too.
    assert_eq!(told(&old, &new, false).iter().filter(|s| s.kind == Kind::Pace).count(), 1);
    assert!(headline(&all).starts_with("D1 blinks 54.7 % faster."), "{}", headline(&all).english());
    // A 555 charges through both resistors and discharges through the second one.
    let hertz = |r1: f64, r2: f64| 1.0 / (2f64.ln() * (r1 + 2.0 * r2) * 10e-6);
    for name in ["Net-(U1-DISCH)", "D1 (LED)"] {
        near(numbers(&all, Kind::Pace, name, "faster"), [hertz(10e3, 10e3), hertz(10e3, 4.7e3)], 0.02);
    }
}

#[test]
fn an_eye_that_shuts_is_worse() {
    let board = linear("33");
    let net = NetId(board.nets.iter().position(|n| n == "+5V").unwrap() as u32);
    let seen = |height: f64, over: f64| {
        let mut b = of(&board);
        b.ways = vec![Way { net, from: 0, to: 1, bus: "USB 2.0", height, limit: Some(0.3) }];
        b.edges = vec![Edge { net, from: 0, to: 1, over, is_wild: over > 0.3 }];
        b
    };
    let same = ecad_diff::same(&board, &board);
    let turns = |a: &Behaviour, b: &Behaviour| -> Vec<(Turn, String)> {
        shifts(a, b, &same, false).into_iter().map(|s| (s.turn, s.short.into())).collect()
    };
    let (good, bad, alike) = (seen(0.31, 0.1), seen(0.295, 0.4), seen(0.312, 0.11));
    let all = |turn, a: &str, b: &str| vec![(turn, a.to_owned()), (turn, b.to_owned())];
    let mut worse = turns(&good, &bad);
    worse.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(worse, all(Turn::Worse, "not enough arrives any more", "rings now"));
    let mut better = turns(&bad, &good);
    better.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(better, all(Turn::Better, "doesn't ring any more", "enough arrives now"));
    assert!(turns(&good, &alike).is_empty());
}

#[test]
fn it_stops_when_somebody_says_so() {
    assert!(Behaviour::of(linear("33"), None, &Settings::default(), &AtomicBool::new(true)).is_none());
}
