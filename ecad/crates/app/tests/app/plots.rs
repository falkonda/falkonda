//! What the circuit of a schematic does, in plots below its pages.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_board::Board;
use ecad_schematic::Design;
use ecad_simulate::{Also, Found, Unit, View};
use std::fmt::Write;
use std::path::PathBuf;

/// The name, the value, and the nets above and below, 30 mm from one part to the next.
pub type Part<'a> = (&'a str, &'a str, [&'a str; 2]);

pub const DIVIDER: [Part; 3] =
    [("R1", "10k", ["+5V", "MID"]), ("R2", "10k", ["MID", "GND"]), ("C1", "100n", ["MID", "GND"])];

fn page(parts: &[Part]) -> String {
    let mut symbols = String::new();
    for (i, (name, value, [above, below])) in parts.iter().enumerate() {
        let x = 30 * (i + 1);
        let _ = write!(
            symbols,
            r#"(symbol (lib_id "T:Two") (at {x} 50 0) (unit 1) (exclude_from_sim no) (in_bom yes) (on_board yes)
            (uuid "{i:08}-0000-0000-0000-000000000000")
            (property "Reference" "{name}" (at {x} 48 0)) (property "Value" "{value}" (at {x} 52 0))
            (instances (project "t" (path "/a" (reference "{name}") (unit 1)))))
            (wire (pts (xy {x} 45) (xy {} 45)) (stroke (width 0) (type default)) (uuid "{i:08}-0000-0000-0000-000000000001"))
            (label "{above}" (at {} 45 0) (uuid "{i:08}-0000-0000-0000-000000000002"))
            (wire (pts (xy {x} 55) (xy {} 55)) (stroke (width 0) (type default)) (uuid "{i:08}-0000-0000-0000-000000000003"))
            (label "{below}" (at {} 55 0) (uuid "{i:08}-0000-0000-0000-000000000004"))"#,
            x + 15, x + 15, x + 15, x + 15,
        );
    }
    let pin = |n: u32, y: i32, turn: u32| {
        format!(r#"(pin passive line (at 0 {y} {turn}) (length 2) (name "~") (number "{n}"))"#)
    };
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "a") (paper "A4")
        (lib_symbols (symbol "T:Two" (symbol "Two_1_1"
        (rectangle (start -1 3) (end 1 -3) (stroke (width 0.2) (type default)) (fill (type none)))
        {} {}))) {symbols} (sheet_instances (path "/" (page "1"))))"#,
        pin(1, 5, 270),
        pin(2, -5, 90),
    )
}

pub fn open(name: &str, parts: &[Part]) -> (Person, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-plots-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.kicad_sch");
    std::fs::write(&path, page(parts)).unwrap();
    let design = Design::load(&path).unwrap();
    (Person::at(Document::schematic(path, design)), dir)
}

impl Person {
    fn opens_plots(&mut self) {
        self.does(Event::Mods(Mods { shift: true, ..Mods::default() }));
        self.presses(Key::F(11));
        self.does(Event::Mods(Mods::default()));
        self.waits_for_plots();
    }

    fn waits_for_plots(&mut self) {
        for _ in 0..5_000 {
            self.wait(0.02);
            if !self.app.plots.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the plots are never done");
    }

    fn found(&self) -> &Found {
        self.app.plots.found().unwrap_or_else(|| panic!("nothing found: {:?}", self.app.plots.trouble()))
    }

    /// Types over a field of the panel.
    fn fills_plot(&mut self, field: &str, words: &str) {
        self.clicks_button(&format!("plots field {field}"));
        self.types(words);
        self.presses(Key::Enter);
        self.waits_for_plots();
    }

    fn volts_at_rest(&self, net: &str) -> f64 {
        self.found().at_rest(&format!("V({net})")).unwrap().0
    }
}

#[test]
fn a_circuit_without_a_source_shows_its_voltages_and_follows_changes() {
    let (mut p, dir) = open("rest", &DIVIDER);
    p.opens_plots();
    assert_eq!((p.found().view, p.found().fed.len()), (View::Rest, 1));
    let mid = |p: &Person| p.volts_at_rest(p.found().all.iter().find(|s| s.contains("MID")).unwrap()[2..].trim_end_matches(')'));
    assert!((mid(&p) - 2.5).abs() < 1e-3, "{}", mid(&p));
    // Another value, and the answer follows by itself.
    p.clicks(60.0, 50.0);
    p.presses(Key::Letter('v'));
    p.types("30k");
    p.presses(Key::Enter);
    p.waits_for_plots();
    assert!((mid(&p) - 3.75).abs() < 1e-3, "{}", mid(&p));
    p.opens_plots();
    assert!(!p.app.plots.open);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_signal_is_put_in_at_the_selected_wire() {
    let (mut p, dir) = open("drive", &DIVIDER);
    p.opens_plots();
    p.clicks_button("plots view Over time");
    p.waits_for_plots();
    // On the wire of MID.
    p.clicks(67.0, 45.0);
    p.wait(0.1);
    p.clicks_button("drive picked");
    p.waits_for_plots();
    assert_eq!((p.found().view, p.found().long), (View::Time, 5e-3));
    p.fills_plot("DriveHertz", "10 kHz");
    assert!((p.found().long - 5e-4).abs() < 1e-9, "{}", p.found().long);
    p.fills_plot("Long", "2 ms");
    assert!((p.found().long - 2e-3).abs() < 1e-9);
    // Letters typed there are no commands, and an empty field goes back to what fits.
    p.fills_plot("Long", "");
    p.clicks_button("plots field Long");
    p.presses(Key::Backspace);
    p.presses(Key::Enter);
    p.waits_for_plots();
    assert!((p.found().long - 5e-4).abs() < 1e-9, "{}", p.found().long);
    assert_eq!(p.app.plots.trouble(), None);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn heights_and_powers_of_ten_are_chosen_beside_a_plot() {
    let (mut p, dir) = open("scales", &DIVIDER);
    p.opens_plots();
    p.clicks_button("plots view Over time");
    p.waits_for_plots();
    p.clicks(67.0, 45.0);
    p.wait(0.1);
    p.clicks_button("drive picked");
    p.waits_for_plots();
    p.clicks_button("scale Voltage");
    p.wait(0.1);
    let (fits, is_tens) = p.app.plots.scale().unwrap();
    assert!(!is_tens && fits[0] < fits[1]);
    p.fills_plot("Lowest", "-20 mV");
    p.fills_plot("Highest", "4 V");
    p.wait(0.1);
    assert_eq!(p.app.plots.scale().unwrap(), ([-0.02, 4.0], false));
    // Below zero there are no powers of ten, so that end goes by what fits.
    p.clicks_button("scale by tens");
    p.wait(0.1);
    let (ends, is_tens) = p.app.plots.scale().unwrap();
    assert!(is_tens && ends[0] > 0.0 && (ends[1] - 4.0).abs() < 1e-9, "{ends:?}");
    p.clicks_button("axis by tens");
    p.wait(0.1);
    p.clicks_button("scale fits");
    p.wait(0.1);
    assert!(!p.app.plots.scale().unwrap().1);
    p.clicks_button("scale Voltage");
    p.wait(0.1);
    assert_eq!(p.app.plots.scale(), None);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_circuit_that_nothing_feeds_gets_a_voltage() {
    let parts = [("R1", "10k", ["IN", "MID"]), DIVIDER[1], DIVIDER[2]];
    let (mut p, dir) = open("feed", &parts);
    p.opens_plots();
    assert!(p.found().is_dead());
    p.clicks(67.0, 45.0);
    p.wait(0.1);
    p.clicks_button("feed picked");
    p.waits_for_plots();
    let mid = |p: &Person| p.found().at_rest("V(/MID)").map(|v| v.0);
    assert_eq!(mid(&p), Some(5.0));
    p.fills_plot("Supply(0)", "3.3 V");
    assert_eq!(mid(&p), Some(3.3));
    p.clicks_button("no supply 0");
    p.waits_for_plots();
    assert!(p.found().is_dead());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The divider on the sheet `Divider`, fed from the top page.
fn divider_on_a_sheet(name: &str) -> (Person, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-plots-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let parts = [("R1", "10k", ["IN", "MID"]), DIVIDER[1]].map(|(n, v, [a, b])| (n, v, [a, b]));
    let global = |t: String| t.replace("(label \"", "(global_label \"");
    let child = global(page(&parts)).replace("(uuid \"a\")", "(uuid \"b\")").replace("(path \"/a\"", "(path \"/a/s1\"");
    std::fs::write(dir.join("child.kicad_sch"), child).unwrap();
    let top = global(page(&[("R9", "10k", ["MID", "GND"])]));
    let sheet = r#"(sheet (at 100 100) (size 20 20) (uuid "s1") (property "Sheetname" "Divider" (at 100 99 0))
        (property "Sheetfile" "child.kicad_sch" (at 100 121 0))
        (instances (project "t" (path "/a" (page "2"))))) (sheet_instances"#;
    let path = dir.join("t.kicad_sch");
    std::fs::write(&path, top.replace("(sheet_instances", sheet)).unwrap();
    let design = Design::load(&path).unwrap();
    (Person::at(Document::schematic(path, design)), dir)
}

#[test]
fn one_sheet_is_simulated_alone() {
    let (mut p, dir) = divider_on_a_sheet("sheet");
    p.opens_plots();
    assert!(p.app.place_of_button("simulate this sheet").is_none(), "the first page is everything");
    p.app.show_sheet(1);
    p.wait(0.2);
    p.clicks_button("simulate this sheet");
    p.waits_for_plots();
    // `IN` is nowhere else.
    assert_eq!(p.found().open, ["MID"]);
    // What it gets from elsewhere is given by clicks.
    p.clicks(37.0, 45.0);
    p.wait(0.1);
    p.clicks_button("feed picked");
    p.waits_for_plots();
    assert_eq!(p.volts_at_rest("MID"), 2.5);
    p.clicks(67.0, 45.0);
    p.wait(0.1);
    p.clicks_button("load picked");
    p.waits_for_plots();
    p.fills_plot("Load(0)", "5k");
    // 10k above, 10k and 5k below.
    assert!((p.volts_at_rest("MID") - 1.25).abs() < 1e-6);
    p.clicks_button("no load 0");
    p.waits_for_plots();
    assert_eq!(p.volts_at_rest("MID"), 2.5);
    // With the other sheets there is 10k more below.
    p.clicks_button("simulate all sheets");
    p.waits_for_plots();
    assert!(p.found().open.is_empty() && (p.volts_at_rest("MID") - 5.0 / 3.0).abs() < 1e-6);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn other_values_and_tolerances_are_tried() {
    let (mut p, dir) = open("cases", &DIVIDER);
    p.opens_plots();
    p.clicks(60.0, 50.0);
    p.wait(0.1);
    p.clicks_button("plots also Values");
    p.waits_for_plots();
    assert_eq!(p.app.plots.ask().also, Also::Values("R2".to_owned(), "5k 10k 20k".to_owned()));
    assert_eq!(p.found().runs.cases.len(), 3);
    p.fills_plot("Values", "1k..100k*9");
    assert_eq!(p.found().runs.cases.len(), 9);
    p.fills_plot("Values", "blue");
    assert!(p.app.plots.trouble().is_some_and(|t| t.contains("blue")));
    p.clicks_button("plots also Tolerances");
    p.waits_for_plots();
    assert_eq!(p.app.plots.trouble(), None);
    let range = &p.found().ranges[0][0];
    assert!(range.least < 2.49 && range.most > 2.51 && range.unit == Unit::VOLT, "{range:?}");
    p.clicks_button("plots view Sweep");
    p.waits_for_plots();
    assert_eq!(p.found().sweep.as_deref(), Some("R1"));
    assert!(p.found().bands[0].iter().any(|b| b.1 > b.0));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_missing_is_said() {
    let (mut p, dir) = open("missing", &DIVIDER);
    p.opens_plots();
    p.clicks_button("plots view Frequencies");
    p.waits_for_plots();
    assert!(p.app.plots.trouble().is_some_and(|t| t.contains("Put a signal in")), "{:?}", p.app.plots.trouble());
    std::fs::remove_dir_all(dir).unwrap();

    let (mut p, dir) = open("none", &[]);
    p.app.run(Command::Plots);
    p.waits_for_plots();
    assert!(p.app.plots.found().is_none() && p.app.plots.trouble().is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_click_in_the_lists_finds_it_on_the_page() {
    let (mut p, dir) = open("find", &DIVIDER);
    p.opens_plots();
    p.app.select(Vec::new());
    let place = p.app.ui.place(ecad_app::ui::id(("part at rest", "I(C1)"))).unwrap();
    p.does(Event::Pointer([place.x + 20.0, place.y + 8.0].map(f64::from)));
    p.does(Event::Press(ecad_app::input::Button::Left));
    p.does(Event::Release(ecad_app::input::Button::Left));
    assert!(matches!(p.doc().selection[..], [Target::Part(_)]) && p.has()[0].contains("C1"), "{:?}", p.has());
    std::fs::remove_dir_all(dir).unwrap();
}

/// `J1` brings +5V, 100 mm of a thin track away from the divider.
fn board_of_divider() -> Board {
    let pad = |n: u32, x: f64, net: &str| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 1 1) (layers "F.Cu") (net "{net}"))"#)
    };
    let part = |name: &str, x: i32, pads: String| {
        format!(r#"(footprint "Pad" (layer "F.Cu") (at {x} 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) {pads})"#)
    };
    let two = |a: &str, b: &str| format!("{}{}", pad(1, 0.0, a), pad(2, 5.0, b));
    let parts = [
        part("J1", 0, pad(1, 0.0, "+5V")),
        part("R1", 100, two("+5V", "/MID")),
        part("R2", 110, two("/MID", "GND")),
        part("C1", 120, two("/MID", "GND")),
    ];
    let track = |from: i32, to: i32, net: &str| {
        format!(r#"(segment (start {from} 0) (end {to} 0) (width 0.15) (layer "F.Cu") (net "{net}"))"#)
    };
    let tracks = [track(0, 100, "+5V"), track(105, 110, "/MID")].concat();
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal))"#;
    Board::parse(format!(r#"(kicad_pcb (version 20260206) (generator "test") {layers} {}{tracks})"#, parts.concat())).unwrap()
}

#[test]
fn the_circuit_stands_beside_the_same_on_its_board() {
    let parts = [("R1", "10", ["+5V", "MID"]), ("R2", "10", ["MID", "GND"]), ("C1", "100n", ["MID", "GND"])];
    let (mut p, dir) = open("board", &parts);
    p.opens_plots();
    // Without a board there is nothing to compare with.
    assert!(p.found().on_board.is_none());
    p.app.meet(Document::new(dir.join("t.kicad_pcb"), board_of_divider()));
    p.wait(0.1);
    p.waits_for_plots();
    let changed = |p: &Person, signal: &str| {
        let board = p.found().on_board.as_ref().expect("the board counts by itself").as_ref().unwrap();
        board.apart(signal).unwrap_or_else(|| panic!("no {signal} in {:?}, {:?}", board.apart, board.problems)).clone()
    };
    // A quarter of an ampere through a third of an ohm.
    let ohms = 1.724e-5 * (1.0 + 0.00393 * 5.0) * 100.0 / (0.15 * 0.035);
    let lost = 5.0 * (1.0 - 20.0 / (20.0 + ohms));
    let supply = changed(&p, "V(/+5V)");
    assert!((supply.by + lost).abs() < 0.03 * lost, "{supply:?}, not {lost}");
    assert_eq!(supply.at, Some(["R1".to_owned(), "1".to_owned()]));
    // The same over time, in plots.
    p.clicks_button("plots view Over time");
    p.waits_for_plots();
    assert!((changed(&p, "V(/MID)").by + lost / 2.0).abs() < 0.03 * lost, "{:?}", changed(&p, "V(/MID)"));
    let odd = &p.found().on_board.as_ref().unwrap().as_ref().unwrap().problems;
    assert!(odd.iter().any(|o| o.contains("MID") && o.contains("C1 pin 1")), "{odd:?}");
    // One can do without.
    p.clicks_button("plots view At rest");
    p.waits_for_plots();
    let place = p.app.ui.place(ecad_app::ui::id(("check", "plots board"))).unwrap();
    p.does(Event::Pointer([place.x + 8.0, place.y + 8.0].map(f64::from)));
    p.does(Event::Press(ecad_app::input::Button::Left));
    p.does(Event::Release(ecad_app::input::Button::Left));
    p.waits_for_plots();
    assert!(p.found().on_board.is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_part_gets_the_model_of_its_maker() {
    let (mut p, dir) = open("maker", &DIVIDER);
    p.opens_plots();
    let shop = dir.with_extension("downloads");
    std::fs::create_dir_all(&shop).unwrap();
    let file = shop.join("half.lib");
    std::fs::write(&file, "* HALF, 1 kilohm\n* connections: one end\n*   | other end\n.subckt HALF 7 9\nR1 7 9 1k\n.ends\n").unwrap();
    p.clicks(60.0, 50.0);
    p.wait(0.1);
    p.app.requests.clear();
    p.app.run(Command::Model);
    assert!(p.app.plots.open && p.app.requests.iter().any(|r| matches!(r, ecad_app::app::Request::ChooseModel(Some(_)))));
    p.app.requests.clear();
    p.clicks_button("give model");
    assert!(p.app.requests.iter().any(|r| matches!(r, ecad_app::app::Request::ChooseModel(Some(_)))));
    p.does(Event::File(file));
    p.wait(0.1);
    // Nothing says which end is which, so the numbers of the part are open.
    for (joint, socket) in [(0usize, 0usize), (1, 1)] {
        for place in [ecad_app::ui::id(("model pin", joint)), ecad_app::ui::id(("part pin", socket))] {
            p.wait(0.1);
            let place = p.app.ui.place(place).unwrap();
            p.does(Event::Pointer([place.x + 20.0, place.y + 8.0].map(f64::from)));
            p.does(Event::Press(ecad_app::input::Button::Left));
            p.does(Event::Release(ecad_app::input::Button::Left));
        }
    }
    p.clicks_button("Use this model");
    p.wait(0.1);
    p.waits_for_plots();
    std::fs::remove_dir_all(shop).unwrap();
    assert!(dir.join("models/half.lib").exists());
    // Before, both were alike.
    let volts = |p: &Person| p.volts_at_rest("/MID");
    let with = volts(&p);
    assert!((with - 5.0 / 11.0).abs() < 1e-3, "{with}");
    p.clicks_button("usual model");
    p.wait(0.1);
    p.waits_for_plots();
    assert!((volts(&p) - 2.5).abs() < 1e-3, "{}", volts(&p));
    std::fs::remove_dir_all(dir).unwrap();
}
