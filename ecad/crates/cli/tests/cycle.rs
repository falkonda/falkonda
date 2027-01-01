//! `ecad cycle`: a live plug on ceramic capacitors is told with its cure, and the curves go into a table.

use std::process::Command;

fn part(lib: &str, name: &str, value: &str, x: f64, pads: &[(&str, &str, &str)]) -> String {
    let pad = |(i, (net, function, kind)): (usize, &(&str, &str, &str))| {
        let (n, y) = (i + 1, 3.0 * i as f64);
        format!(r#"(pad "{n}" smd rect (at 0 {y}) (size 2 2) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{function}") (pintype "{kind}"))"#)
    };
    let pads: String = pads.iter().enumerate().map(pad).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} 5) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

fn board(input: &str) -> String {
    let two = |lib, name, value, x, net| part(lib, name, value, x, &[(net, "1", "passive"), ("GND", "2", "passive")]);
    let parts = [
        two("Connector_BarrelJack:BarrelJack", "J1", "12V", 5.0, "+12V"),
        two("Capacitor_SMD:C_0805", "C2", "22uF", 25.0, "+3V3"),
        two("Resistor_SMD:R_0805", "R1", "100", 35.0, "+3V3"),
        part("Package_TO_SOT_SMD:SOT-223-3", "U1", "NCP1117-3.3", 45.0, &[("GND", "GND", "power_in"), ("+3V3", "VO", "power_out"), ("+12V", "VI", "power_in")]),
    ];
    format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 25) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {}{input})"#,
        parts.concat()
    )
}

#[test]
fn a_live_plug_is_told_and_its_curves_are_saved() {
    let dir = std::env::temp_dir().join(format!("ecad-cli-cycle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (file, table) = (dir.join("a.kicad_pcb"), dir.join("a.csv"));
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    let at = file.to_str().unwrap();
    let two = |lib, name, value, x| part(lib, name, value, x, &[("+12V", "1", "passive"), ("GND", "2", "passive")]);
    let ceramic = two("Capacitor_SMD:C_1206", "C1", "10uF", 15.0);
    std::fs::write(&file, board(&ceramic)).unwrap();
    let (ok, words) = ecad(&["cycle", at, "--table", table.to_str().unwrap()]);
    assert!(ok && words.contains("To repair: 1") && words.contains("+12V jumps to") && words.contains("What helps:"), "{words}");
    let curves = std::fs::read_to_string(&table).unwrap();
    assert!(curves.contains("plugged in again at once,seconds,+12V V"), "{}", &curves[..200]);
    // What Pololu does against it.
    let calm = two("Capacitor_THT:CP_Radial_D8.0mm_P3.50mm", "C3", "100uF", 20.0);
    std::fs::write(&file, board(&(ceramic + &calm))).unwrap();
    let (ok, words) = ecad(&["cycle", at]);
    assert!(ok && !words.contains("To repair"), "{words}");
    let (ok, words) = ecad(&["cycle", at, "--never"]);
    assert!(!ok && words.contains("--never"), "{words}");
    std::fs::remove_dir_all(&dir).unwrap();
}
