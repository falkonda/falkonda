//! Parts that are broken on purpose, against what one works out by hand, and against boards built that way.

mod common;

use common::{board, part, two};
use ecad_bench::{Ask, Bench, Found, How, Level, Settings, State, Tested, Trial, Trials, Work};
use ecad_board::{Board, NetId};
use ecad_heat::Body;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use std::sync::OnceLock;

fn resistor(name: &str, value: &str, a: &str, b: &str) -> String {
    two("Resistor_SMD:R_2512_6332Metric", name, value, a, b)
}

/// The parts beside each other, so that none warms another much.
fn outlined(parts: &[String]) -> Board {
    let place = |(i, p): (usize, &String)| p.replacen("(at 10 10)", &format!("(at {} {})", 6 + i % 5 * 12, 6 + i / 5 * 10), 1);
    let parts: Vec<String> = parts.iter().enumerate().map(place).collect();
    let edge = r#"(gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))"#;
    board(&[&parts[..], &[edge.to_owned()]].concat())
}

/// 5 V, a linear regulator for 3.3 V, 33 Ω behind it, a light, and a transistor that is held on.
fn linear() -> Vec<String> {
    let chip = [("1", "GND", "GND", "power_in"), ("2", "+3V3", "VO", "power_out"), ("3", "+5V", "VI", "power_in")];
    let gate = [("1", "/GATE", "G", "input"), ("2", "GND", "S", "passive"), ("3", "/LOAD", "D", "passive")];
    vec![
        two("Connector_BarrelJack:BarrelJack", "J1", "5V", "+5V", "GND"),
        part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U1", "AMS1117-3.3", &chip),
        two("Capacitor_SMD:CP_Elec_6.3x5.4", "C1", "100uF 16V", "+5V", "GND"),
        two("Capacitor_SMD:C_0805_2012Metric", "C2", "22uF 4V", "+3V3", "GND"),
        resistor("R1", "33", "+3V3", "GND"),
        resistor("R2", "330", "+5V", "/LIGHT"),
        two("LED_SMD:LED_0603", "D1", "GREEN", "GND", "/LIGHT"),
        resistor("R3", "100", "+5V", "/LOAD"),
        resistor("R4", "10k", "+5V", "/GATE"),
        part("Package_TO_SOT_SMD:SOT-23", "Q1", "AO3400A", &gate),
    ]
}

/// 12 V through a fuse and a diode to a regulator that resistors set.
fn switching() -> Vec<String> {
    let chip = [("2", "/IN", "IN", "power_in"), ("3", "Net-(U2-SW)", "SW", "output"), ("4", "GND", "GND", "power_in"), ("5", "Net-(U2-FB)", "FB", "input")];
    vec![
        two("Connector_BarrelJack:BarrelJack", "J1", "12V", "+12V", "GND"),
        two("Fuse:Fuse_1206_3216Metric", "F1", "1A", "+12V", "/FUSED"),
        two("Diode_SMD:D_SMA", "D1", "SS34", "/IN", "/FUSED"),
        two("Capacitor_SMD:C_0805_2012Metric", "C2", "10uF 25V", "/IN", "GND"),
        part("Package_SO:SOIC-8", "U2", "MP2307", &chip),
        two("Inductor_SMD:L_0630", "L1", "10uH", "Net-(U2-SW)", "VOUT"),
        resistor("R2", "26k1 1%", "VOUT", "Net-(U2-FB)"),
        resistor("R3", "10k 1%", "Net-(U2-FB)", "GND"),
        two("Capacitor_SMD:C_0805_2012Metric", "C1", "22uF 6.3V", "VOUT", "GND"),
    ]
}

fn tried(board: &Board, ask: &Ask) -> Trials {
    Trials::of(board.clone(), None, &Settings::default(), ask, &|_, _| true).unwrap()
}

fn net(board: &Board, name: &str) -> NetId {
    NetId(board.nets.iter().position(|n| n == name).unwrap_or_else(|| panic!("no {name}")) as u32)
}

fn linears() -> (&'static Board, &'static Trials) {
    static ALL: OnceLock<(Board, Trials)> = OnceLock::new();
    let (board, all) = ALL.get_or_init(|| {
        let board = outlined(&linear());
        let all = tried(&board, &Ask::default());
        (board, all)
    });
    (board, all)
}

fn switchings() -> (&'static Board, &'static Trials) {
    static ALL: OnceLock<(Board, Trials)> = OnceLock::new();
    let (board, all) = ALL.get_or_init(|| {
        let board = outlined(&switching());
        let all = tried(&board, &Ask::default());
        (board, all)
    });
    (board, all)
}

fn find<'a>(board: &Board, all: &'a Trials, part: &str, how: How, what: &str) -> &'a Trial {
    let is_it = |t: &&Trial| board.footprints[t.part as usize].reference() == part && t.how == how && t.what.contains(what);
    all.all.iter().find(is_it).unwrap_or_else(|| panic!("{part} {how:?} {what} was not tried: {:#?}", all.all))
}

/// What a net has then.
fn volts(board: &Board, t: &Trial, name: &str) -> f64 {
    let net = net(board, name);
    t.nets.iter().find(|n| n.0 == net).unwrap_or_else(|| panic!("{name} doesn't change: {t:#?}")).2
}

/// What the simulation says of a board as it is.
fn powered(board: &Board) -> State {
    let roles = Roles::of(board);
    let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
    Bench::new(board, &roles, &intent, &Settings::default()).run(Work::Most).unwrap()
}

fn is_near(is: f64, should: f64, part: f64) {
    assert!((is - should).abs() <= part * should.abs(), "{is} instead of {should}");
}

#[test]
fn a_linear_regulator_that_breaks_through_gives_all_of_its_input() {
    let (board, all) = linears();
    let t = find(board, all, "U1", How::Shorted, "from input to output");
    // 5 V by the 33 Ω and the 10 mΩ of the short.
    is_near(volts(board, t, "+3V3"), 5.0, 0.01);
    // 5² / 33 = 758 mW in R1, instead of 330 mW.
    let (part, celsius, watts) = t.hottest.unwrap();
    assert_eq!(board.footprints[part as usize].reference(), "R1");
    is_near(watts, 25.0 / 33.0, 0.02);
    assert!(celsius > 40.0, "{celsius}");
    // C2 bears 4 V.
    assert!(t.level <= Level::Dies, "{t:#?}");
    assert!(t.happens.contains("C2") && t.happens.contains("made for 4 V"), "{:?}", t.happens);
    assert!(matches!(t.found, Found::Volts { net: n, .. } if n == net(board, "+3V3")), "{:?}", t.found);
}

#[test]
fn a_light_without_its_resistor_burns_and_one_that_is_shorted_stays_dark() {
    let (board, all) = linears();
    let t = find(board, all, "R2", How::Shorted, "");
    assert!(t.level <= Level::Dies && t.happens.contains("D1"), "{t:#?}");
    let t = find(board, all, "D1", How::Shorted, "");
    // 5² / 330 = 76 mW in its resistor.
    is_near(t.hottest.map_or(0.0, |h| h.2), 25.0 / 330.0, 0.02);
    assert!(t.happens.contains("stays dark"), "{:?}", t.happens);
    for (part, how) in [("D1", How::Turned), ("D1", How::Open), ("R2", How::Open)] {
        let t = find(board, all, part, how, "");
        assert_eq!(t.level, Level::Wrong, "{t:#?}");
        assert!(t.happens.contains("stays dark"), "{:?}", t.happens);
    }
}

#[test]
fn a_shorted_output_makes_a_linear_regulator_switch_itself_off() {
    let (board, all) = linears();
    let t = find(board, all, "C2", How::Shorted, "");
    assert!(t.happens.contains("U1 (AMS1117-3.3) gets too hot") && t.happens.contains("again and again"), "{:?}", t.happens);
    assert!(volts(board, t, "+3V3") < 0.05);
    let (part, celsius, _) = t.hottest.unwrap();
    assert_eq!(board.footprints[part as usize].reference(), "U1");
    assert!((140.0..=150.0).contains(&celsius), "{celsius}");
    assert_eq!(t.level, Level::Stops, "{t:#?}");
}

#[test]
fn a_transistor_lets_go_or_holds_on() {
    let (board, all) = linears();
    // Its gate is held up, so it is on, and shorting it changes nothing that a meter sees.
    let on = find(board, all, "Q1", How::Shorted, "from drain to source");
    assert_eq!((on.level, on.found), (Level::Hidden, Found::Nowhere), "{on:#?}");
    let off = find(board, all, "Q1", How::Shorted, "from gate to source");
    is_near(volts(board, off, "/LOAD"), 5.0, 0.01);
    let off = find(board, all, "Q1", How::Open, "");
    is_near(volts(board, off, "/LOAD"), 5.0, 0.01);
}

#[test]
fn an_electrolytic_the_wrong_way_round_can_burst() {
    let (board, all) = linears();
    let t = find(board, all, "C1", How::Turned, "");
    assert_eq!((t.level, t.found), (Level::Burns, Found::Nowhere), "{t:#?}");
    assert_eq!(all.all[0].level, Level::Burns, "the worst comes first");
    // One made of ceramics has no wrong way round.
    let c2 = board.footprints.iter().position(|f| f.reference() == "C2").unwrap() as u32;
    assert!(!all.all.iter().any(|t| t.part == c2 && t.how == How::Turned));
}

#[test]
fn plus_and_minus_swapped_kills_what_has_no_diode_in_its_way() {
    let (bare, all) = linears();
    let t = find(bare, all, "J1", How::Turned, "swapped");
    assert!(t.level <= Level::Dies && t.happens.contains("the wrong way round"), "{t:#?}");
    let (safe, all) = switchings();
    let t = find(safe, all, "J1", How::Turned, "swapped");
    assert!(t.level >= Level::Stops && t.harmed.is_empty(), "{t:#?}");
}

#[test]
fn a_lost_feedback_resistor_lets_a_regulator_give_all_it_has() {
    let (board, all) = switchings();
    // 0.925 V by (26.1 + 10) / 10 before. Without the lower one, its own 0.925 V.
    is_near(volts(board, find(board, all, "R3", How::Open, ""), "VOUT"), 0.925, 0.01);
    // Without the upper one it sees nothing, and gives nearly its input.
    let t = find(board, all, "R2", How::Open, "");
    let vout = net(board, "VOUT");
    let (_, was, is) = *t.nets.iter().find(|n| n.0 == vout).unwrap();
    is_near(was, 0.925 * 3.61, 0.03);
    assert!((9.0..12.0).contains(&is), "{is}");
    assert!(t.level <= Level::Dies && t.happens.contains("C1"), "{t:#?}");
}

#[test]
fn a_fuse_ends_a_short() {
    let (board, all) = switchings();
    let t = find(board, all, "C2", How::Shorted, "");
    assert!(t.happens.starts_with("F1 (1A) blows"), "{:?}", t.happens);
    assert!(!t.happens.contains("gives all it can"), "{:?}", t.happens);
    // 0.8 A are not enough for that.
    let all = tried(board, &Ask { gives: Some(0.8), ..Ask::default() });
    let t = find(board, &all, "C2", How::Shorted, "");
    assert!(t.happens.contains("gives all it can") && !t.happens.contains("blows"), "{:?}", t.happens);
}

/// The same numbers as on a board that is really built with the fault.
#[test]
fn boards_built_with_the_fault_say_the_same() {
    let (good, all) = linears();
    let with = |place: usize, other: String| {
        let mut parts = linear();
        parts[place] = other;
        outlined(&parts)
    };
    let ways = [
        ("U1", How::Shorted, "+3V3", with(1, two("Resistor_SMD:R_2512_6332Metric", "U1", "0R01", "+5V", "+3V3"))),
        ("D1", How::Shorted, "/LIGHT", with(6, resistor("D1", "0R01", "GND", "/LIGHT"))),
        ("D1", How::Turned, "/LIGHT", with(6, two("LED_SMD:LED_0603", "D1", "GREEN", "/LIGHT", "GND"))),
    ];
    for (part, how, name, built) in ways {
        let t = find(good, all, part, how, "");
        let is = powered(&built).volts[net(&built, name).0 as usize];
        let says = volts(good, t, name);
        assert!((is - says).abs() < 0.01 * is.abs().max(1.0), "{part} {how:?}: {says} V, but {is} V if built so");
    }
}

#[test]
fn the_test_is_that_of_the_board_and_says_what_it_misses() {
    let mut parts = linear();
    let all = tried(&outlined(&parts), &Ask::default());
    assert_eq!(all.tested, Tested::SwitchOn);
    parts.push(part("TestPoint:TestPoint_Pad_D1.0mm", "TP1", "TP", &[("1", "+3V3", "1", "passive")]));
    let board = outlined(&parts);
    let all = tried(&board, &Ask::default());
    assert_eq!((all.tested, &all.test[..]), (Tested::Points, &[net(&board, "+3V3")][..]));
    let ((found, count), (bad, bads)) = (all.found(false), all.found(true));
    assert!(found < count && bad <= bads && bads < count, "{found} of {count}, {bad} of {bads}");
    // Measuring where it says finds as many more as it says.
    let &(more, gain) = all.more.first().expect("nothing proposed");
    let told = tried(&board, &Ask { test: vec![net(&board, "+3V3"), more], ..Ask::default() });
    assert_eq!((told.tested, told.found(false)), (Tested::Told, (found + gain, count)));
}

#[test]
fn alike_faults_are_one_line_and_every_part_is_there() {
    let mut parts = linear();
    parts.extend(["C3", "C4", "C5"].map(|n| two("Capacitor_SMD:C_0402_1005Metric", n, "100nF", "+3V3", "GND")));
    let board = outlined(&parts);
    let all = tried(&board, &Ask::default());
    let is_short = |i: &usize| all.all[*i].how == How::Shorted && board.footprints[all.all[*i].part as usize].value() == "100nF";
    let rows: Vec<_> = all.rows.iter().filter(|r| r.trials.iter().any(is_short)).collect();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].trials.len() >= 3);
    assert_eq!(all.rows.iter().map(|r| r.trials.len()).sum::<usize>(), all.all.len());
    for part in 0..board.footprints.len() as u32 {
        assert!(all.all.iter().any(|t| t.part == part) || all.skipped.iter().any(|s| s.0 == part), "part {part} was forgotten");
    }
    let csv = all.csv(&board);
    assert_eq!(csv.lines().count(), 1 + all.all.len() + all.skipped.len() + all.cautions.len() + all.assumes.len());
    assert!(csv.contains("doesn't make a board safe"));
    // Only what was asked for.
    let some = tried(&board, &Ask { parts: vec![1], ..Ask::default() });
    assert!(some.all.iter().all(|t| t.part == 1) && !some.all.is_empty());
}

#[test]
fn a_net_that_nothing_holds_tells_nothing() {
    let mut parts = linear();
    // Two diodes that only leak, as in a bridge that is off.
    parts.push(two("Diode_SMD:D_SMA", "D2", "SS34", "+5V", "/LOOSE"));
    parts.push(two("Diode_SMD:D_SMA", "D3", "SS34", "/LOOSE", "GND"));
    parts.push(part("Connector:Conn_01x01", "J2", "OUT", &[("1", "/LOOSE", "1", "passive")]));
    let board = outlined(&parts);
    let all = tried(&board, &Ask::default());
    let t = find(&board, &all, "D3", How::Open, "");
    assert_eq!((t.level, t.found), (Level::Hidden, Found::Nowhere), "{t:#?}");
    let t = find(&board, &all, "D2", How::Shorted, "");
    is_near(volts(&board, t, "/LOOSE"), 5.0, 0.01);
}

#[test]
fn it_never_says_that_a_board_is_safe() {
    let (_, all) = linears();
    assert!(all.cautions[0].contains("doesn't make a board safe"));
    assert!(Body::new(&outlined(&linear())).is_some());
}
