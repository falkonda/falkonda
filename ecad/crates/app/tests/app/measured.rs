//! What an instrument measured, over the running board and over the circuit of a schematic.

use crate::person::Person;
use crate::plots::{DIVIDER, open};
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::Event;
use ecad_board::Board;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// 2.5 V behind 5 kΩ that charge 150 nF, switched on at 2 ms of the oscilloscope: the board has 100 nF.
fn write(dir: &Path, name: &str) -> PathBuf {
    let mut words = "Time,Channel A\n(ms),(V)\n\n".to_owned();
    for i in 0..4000 {
        let t = f64::from(i) * 2.5e-6;
        let v = if t > 2e-3 { 2.5 * (1.0 - (-(t - 2e-3) / 750e-6).exp()) } else { 0.0 };
        let _ = writeln!(words, "{:.6},{:.5}", 1e3 * t, v + 0.004 * f64::from(i * 7919 % 101 - 50) / 50.0);
    }
    let path = dir.join(name);
    std::fs::write(&path, words).unwrap();
    path
}

/// The same divider as on the page, on a board with a plug.
fn board() -> Board {
    let part = |lib: &str, name: &str, value: &str, x: f64, nets: [&str; 2]| {
        let pads = [0, 1].map(|i| {
            format!(r#"(pad "{}" smd rect (at {} 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "{}") (pintype "passive"))"#, i + 1, 3 * i, nets[i])
        });
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {})"#,
            pads.concat()
        )
    };
    let parts = [
        part("Connector_BarrelJack:BarrelJack", "J1", "5V", 5.0, ["+5V", "GND"]),
        part("Resistor_SMD:R_0603", "R1", "10k", 15.0, ["+5V", "/MID"]),
        part("Resistor_SMD:R_0603", "R2", "10k", 25.0, ["/MID", "GND"]),
        part("Capacitor_SMD:C_0603", "C1", "100n", 35.0, ["/MID", "GND"]),
    ];
    Board::parse(format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 45 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    ))
    .unwrap()
}

fn on_board(name: &str) -> (Person, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-measured-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    (Person::at(Document::new(dir.join("a.kicad_pcb"), board())), dir)
}

impl Person {
    fn waits_for_measured(&mut self) {
        for _ in crate::person::patience() {
            self.wait(0.02);
            if !self.app.measured.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the measurement is never compared");
    }

    fn lies_at(&self) -> &str {
        let answer = self.app.measured.answer().unwrap_or_else(|| panic!("no answer: {:?}", self.app.measured.trouble()));
        &answer.signals[answer.compared.rows[0].signal].name
    }
}

#[test]
fn a_dropped_file_lies_over_the_circuit_and_names_the_part() {
    let (mut p, dir) = open("measured", &DIVIDER);
    p.does(Event::File(write(&dir, "scope.csv")));
    p.waits_for_measured();
    assert!(p.app.measured.open);
    assert_eq!(p.lies_at(), "V(/MID)");
    let answer = p.app.measured.answer().unwrap();
    // A slower curve lies a bit later where it fits best.
    assert!((answer.compared.fit.shift + 2e-3).abs() < 2e-4, "{:?}", answer.compared.fit);
    let said: Vec<&str> = answer.causes.iter().map(|c| c.text.as_str()).collect();
    assert!(said.iter().any(|s| s.starts_with("C1 has 15") && s.contains("instead of 100 nF")), "{said:?}");
    p.clicks_button("close measured");
    assert!(!p.app.measured.open);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_board_runs_beside_the_window_and_a_channel_can_be_put_elsewhere() {
    let (mut p, dir) = on_board("board");
    // Without a file it asks for one.
    p.app.run(Command::Measured);
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseCurves(Some(_)))));
    assert!(p.app.measured.answer().is_none());
    p.does(Event::File(write(&dir, "scope.csv")));
    p.waits_for_measured();
    assert_eq!(p.lies_at(), "/MID");
    let row = &p.app.measured.answer().unwrap().compared.rows[0];
    let slower = row.real.rise.unwrap() / row.ideal.rise.unwrap();
    assert!((slower - 1.5).abs() < 0.03, "{slower}");
    assert!(row.reasons.iter().any(|r| r.text.contains("slower")), "{:?}", row.reasons);
    // The place where they differ most is gone to.
    let whole = p.app.measured.seen().unwrap();
    p.clicks_button("worst of Channel A");
    let near = p.app.measured.seen().unwrap();
    assert!(near[1] - near[0] < 0.6 * (whole[1] - whole[0]), "{whole:?} {near:?}");
    p.clicks_button("measured whole");
    // Somebody says where the tip was.
    p.app.measured.told = vec![("Channel A".to_owned(), "+5V".to_owned())];
    p.waits_for_measured();
    assert_eq!(p.lies_at(), "+5V");
    p.clicks_button("place of Channel A");
    // A file that can't be read is said, and the one before stays.
    let broken = dir.join("broken.csv");
    std::fs::write(&broken, "Time,Channel A\n(ms),(V)\n\n0,1\n").unwrap();
    p.does(Event::File(broken));
    p.wait(0.5);
    assert!(p.app.measured.answer().is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}
