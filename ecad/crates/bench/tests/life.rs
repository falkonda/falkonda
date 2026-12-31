//! How long capacitors last on a board, from its warmth and what the board says about them.

mod common;

use common::{board, part, two};
use ecad_bench::{Aging, By, Life, Report, Settings};
use ecad_board::{Board, NetId};

/// USB feeds a regulator, which gets warm, with capacitors around it.
fn powered(capacitors: &[String]) -> Board {
    let at = |text: &String, x: f64, y: f64| text.replace("(at 10 10)", &format!("(at {x} {y})"));
    let mut parts = vec![
        at(
            &part(
                "Connector_USB:USB_C",
                "J1",
                "USB_C",
                &[("A4", "+5V", "VBUS", "passive"), ("A1", "GND", "GND", "passive")],
            ),
            0.0,
            0.0,
        ),
        at(
            &part(
                "Package_TO_SOT_SMD:SOT-223-3",
                "U2",
                "AMS1117-3.3",
                &[
                    ("1", "GND", "GND", "power_in"),
                    ("2", "+3V3", "VO", "power_out"),
                    ("3", "+5V", "VI", "power_in"),
                ],
            ),
            20.0,
            0.0,
        ),
        at(
            &part(
                "RF_Module:ESP32-WROOM-32",
                "U1",
                "ESP32-WROOM-32",
                &[("1", "GND", "GND", "power_in"), ("2", "+3V3", "VDD", "power_in")],
            ),
            40.0,
            0.0,
        ),
        r#"(gr_rect (start -5 -15) (end 50 15) (stroke (width 0.1)) (layer "Edge.Cuts"))"#.to_owned(),
    ];
    parts.extend(capacitors.iter().zip(0..).map(|(c, i)| at(c, 10.0 * f64::from(i), 8.0)));
    board(&parts)
}

fn can(name: &str, value: &str, fields: &str) -> String {
    let own = two("Capacitor_THT:CP_Radial_D8.0mm_P3.50mm", name, value, "+3V3", "GND");
    own.replacen("(pad ", &format!("{fields} (pad "), 1)
}

fn field(name: &str, text: &str) -> String {
    format!(r#"(property "{name}" "{text}" (at 0 0) (layer "F.Fab") (hide yes))"#)
}

fn lives(board: &Board, around: f64) -> (Vec<(String, Life)>, Report) {
    let report = Report::of(board.clone(), None, &Settings { around, ..Settings::default() }).unwrap();
    let name = |l: &Life| board.footprints[l.part as usize].reference().to_owned();
    (report.lives.iter().map(|l| (name(l), *l)).collect(), report)
}

#[test]
fn a_part_without_data_has_no_number() {
    let board = powered(&[can("C1", "100uF", "")]);
    let (lives, report) = lives(&board, 60.0);
    let [(name, life)] = &lives[..] else { panic!("{lives:?}") };
    assert_eq!((name.as_str(), life.aging, life.endures), ("C1", Aging::Wet, None));
    assert_eq!((life.normal.hours, life.most.hours), (None, None));
    // How warm it gets is known all the same. Nothing is said that nobody can know.
    assert!(life.normal.celsius > 60.0);
    assert!(report.notes.iter().all(|n| !n.text.starts_with("C1")), "{:?}", report.notes);
}

#[test]
fn the_life_follows_from_the_warmth_and_the_hours() {
    let ceramic = two("Capacitor_SMD:C_0805_2012Metric", "C5", "10uF", "+3V3", "GND");
    let tantalum = two("Capacitor_Tantalum_SMD:CP_EIA-3528-21_Kemet-B", "C6", "10uF", "+3V3", "GND");
    let board = powered(&[
        can("C1", "100uF", &field("Life", "2000 Hrs @ 105°C")),
        can("C2", "100uF 16V", &(field("Description", "Aluminum electrolytic, 5000h 105C"))),
        can("C3", "100uF", &(field("Endurance", "1000 h") + &field("Operating Temperature", "-40°C ~ 85°C"))),
        can("C4", "EEU-FR1C101", ""),
        // Hours without a temperature tell nothing.
        can("C7", "100uF", &field("Lifetime", "2000 h")),
        ceramic,
        tantalum,
    ]);
    let (own, report) = lives(&board, 45.0);
    let names: Vec<&str> = own.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(names.len(), 5, "{names:?}");
    // The shortest first, and what isn't known at the end.
    assert_eq!((names[0], names[4]), ("C3", "C7"));
    assert_eq!(own[4].1.normal.hours, None);
    let of = |name: &str| own.iter().find(|l| l.0 == name).unwrap().1;
    for (name, hours, celsius, by) in [
        ("C1", 2000.0, 105.0, By::Drawing),
        ("C2", 5000.0, 105.0, By::Drawing),
        ("C3", 1000.0, 85.0, By::Drawing),
        ("C4", 5000.0, 105.0, By::Library),
    ] {
        let life = of(name);
        let told = life.endures.unwrap();
        assert_eq!((told.hours, told.celsius, told.by), (hours, celsius, by), "{name}");
        // A linear regulator makes no ripple, so only the board warms it.
        assert_eq!(life.normal.warmer, 0.0);
        let by_hand = |at: f64| hours * 2_f64.powf((celsius - at) / 10.0);
        let own = life.normal.hours.unwrap_or_else(|| panic!("{name}: {life:?}"));
        assert!((own / by_hand(life.normal.celsius).min(ecad_bench::LONGEST) - 1.0).abs() < 1e-9, "{name}: {own}");
        assert!(life.most.celsius >= life.normal.celsius && life.most.hours.unwrap() <= own);
    }
    // 1,000 hours at 85 °C are few at 45 °C and more.
    assert!(report.notes.iter().any(|n| n.text.starts_with("C3 (100uF) is worn out after about")), "{:?}", report.notes);

    // Hotter than it is made for: no number, but a warning.
    let (own, report) = lives(&board, 90.0);
    let life = own.iter().find(|l| l.0 == "C3").unwrap().1;
    assert!(life.normal.hours.is_none() && life.is_over(&life.normal));
    assert_eq!(own[0].0, "C3");
    assert!(report.notes.iter().any(|n| n.is_bad && n.text.starts_with("C3 (100uF) gets")));
}

/// The input of a regulator that switches feeds on what its capacitor gives.
#[test]
fn ripple_warms_a_capacitor() {
    let at = |text: String, x: f64, y: f64| text.replace("(at 10 10)", &format!("(at {x} {y})"));
    let track = |net: &str, a: (f64, f64), b: (f64, f64)| {
        format!(
            r#"(segment (start {} {}) (end {} {}) (width 1) (layer "F.Cu") (net "{net}"))"#,
            a.0, a.1, b.0, b.1
        )
    };
    let via = |x: f64, y: f64| {
        format!(r#"(via (at {x} {y}) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "GND"))"#)
    };
    let plane = "(xy -5 -15) (xy 50 -15) (xy 50 15) (xy -5 15)";
    let copper = [
        track("+12V", (0.0, 0.0), (0.0, -2.0)),
        track("+12V", (0.0, -2.0), (20.0, -2.0)),
        track("+12V", (20.0, -2.0), (20.0, 0.0)),
        track("+12V", (15.0, -2.0), (15.0, 5.0)),
        track("SW", (22.0, 0.0), (26.0, 0.0)),
        track("+5V", (27.0, 0.0), (40.0, 0.0)),
        via(1.0, 0.0),
        via(21.0, 0.0),
        via(16.0, 5.0),
        via(41.0, 0.0),
        format!(
            r#"(zone (net "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.3))
            (polygon (pts {plane})) (filled_polygon (layer "B.Cu") (pts {plane})))"#
        ),
    ]
    .concat();
    let life = |esr: &str| {
        let fields = field("Life", "2000h 105°C") + &field("ESR", esr);
        let board = board(&[
            at(
                two("Connector:Conn_01x02", "J1", "Conn", "+12V", "GND"),
                0.0,
                0.0,
            ),
            at(
                part(
                    "Package_SO:SOIC-8",
                    "U2",
                    "TPS54331",
                    &[
                        ("2", "+12V", "VIN", "power_in"),
                        ("7", "GND", "GND", "power_in"),
                        ("8", "SW", "PH", "power_out"),
                    ],
                ),
                20.0,
                0.0,
            ),
            at(two("Connector:Conn_01x02", "J2", "Conn", "+5V", "GND"), 40.0, 0.0),
            at(two("Inductor_SMD:L_1210", "L1", "10uH", "SW", "+5V"), 26.0, 0.0),
            at(can("C1", "100uF", &fields).replace("+3V3", "+12V"), 15.0, 5.0),
            r#"(gr_rect (start -5 -15) (end 50 15) (stroke (width 0.1)) (layer "Edge.Cuts"))"#.to_owned(),
            copper.clone(),
        ]);
        let net = |name: &str| NetId(board.nets.iter().position(|n| n == name).unwrap() as u32);
        let settings = Settings {
            volts: vec![(net("+12V"), 12.0)],
            loads: vec![(net("+5V"), 1.5)],
            ..Settings::default()
        };
        let report = Report::of(board, None, &settings).unwrap();
        (report.lives[0], report.noise.supplies.iter().flat_map(|s| s.capacitors.clone()).next().unwrap())
    };
    let (low, held) = life("0.1");
    // About 0.5 of 1.5 A at 5 V out of 12 V, all of it from the capacitor behind a cable.
    assert!((0.3..1.2).contains(&held.ripple), "{held:?}");
    // 8 mm across and 12 high: 3.5 cm², which give away 7.5 mW for each degree.
    let area = std::f64::consts::PI / 4.0 * 0.8 * (0.8 + 4.0 * 1.2);
    let by_hand = held.ripple.powi(2) * 0.1 / (2.13e-3 * area) / 0.94;
    assert!((low.most.warmer / by_hand - 1.0).abs() < 1e-6, "{} {by_hand}", low.most.warmer);
    let (high, _) = life("0.3");
    assert!(high.most.warmer > 2.0 * low.most.warmer);
    let hours = 2000.0 * 2_f64.powf((105.0 - high.most.celsius.max(40.0)) / 10.0) * 2_f64.powf(-high.most.warmer / 5.0);
    assert!((high.most.hours.unwrap() / hours.min(ecad_bench::LONGEST) - 1.0).abs() < 1e-6);
}
