//! `ecad misuse`: a board without any protection at its plug.

use std::process::Command;

/// A part with pads below each other: number, net, name of the pin.
fn part(footprint: &str, name: &str, value: &str, x: usize, pins: &[(&str, &str, &str)]) -> String {
    let text = |what: &str, says: &str, layer: &str| format!(r#"(property "{what}" "{says}" (at 0 -4) (layer "{layer}") (effects (font (size 1 1) (thickness 0.15))))"#);
    let pad = |(i, (number, net, pin)): (usize, &(&str, &str, &str))| {
        format!(r#"(pad "{number}" smd rect (at 0 {}) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{pin}") (pintype "bidirectional"))"#, i as f64 * 1.5 - 3.0)
    };
    let pads: String = pins.iter().enumerate().map(pad).collect();
    format!(r#"(footprint "{footprint}" (layer "F.Cu") (at {x} 10) {}{}{pads})"#, text("Reference", name, "F.SilkS"), text("Value", value, "F.Fab"))
}

fn board() -> String {
    let parts = [
        part("TerminalBlock:TerminalBlock_bornier-2_P5.08mm", "J1", "12V", 5, &[("1", "+12V", "Pin_1"), ("2", "GND", "Pin_2")]),
        part("Capacitor_SMD:CP_Elec_6.3x5.4", "C1", "100uF 50V", 15, &[("1", "+12V", ""), ("2", "GND", "")]),
        part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U1", "AMS1117-3.3", 28, &[("1", "GND", "GND"), ("2", "+3V3", "VO"), ("3", "+12V", "VI")]),
        part("Package_QFP:LQFP-48_7x7mm_P0.5mm", "U2", "STM32F103C8Tx", 42, &[("1", "+3V3", "VDD"), ("8", "GND", "VSS")]),
    ];
    let edge = r#"(gr_rect (start 0 0) (end 50 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))"#;
    let layers = r#"(0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user)"#;
    format!(r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers {layers}) {edge} {})"#, parts.concat())
}

#[test]
fn a_bare_plug_is_told_with_what_saves_it() {
    let at = std::env::temp_dir().join(format!("ecad-misuse-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("a.kicad_pcb"), board()).unwrap();
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(["misuse", "a.kicad_pcb"]).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said)
    };
    let (_, said) = ecad(&[]);
    println!("{said}");
    for words in ["J1", "plus and minus swapped", "C1", "the wrong way round"] {
        assert!(said.contains(words), "{words} is missing in {said}");
    }
    // What it can't do is said.
    assert!(!ecad(&["--at", "C1"]).0);
    std::fs::remove_dir_all(&at).unwrap();
}
