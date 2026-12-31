//! `ecad shocks`: a plug without a protection and a relay without a diode.

use std::process::Command;

const BOARD: &str = r#"
(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user)) (gr_rect (start 0 0) (end 70 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
(footprint "Connector_USB:USB_B" (layer "F.Cu") (at 5 10) (property "Reference" "J1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "USB_B" (at 0 0) (layer "F.Fab"))(pad "1" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+5V") (pinfunction "VBUS") (pintype "bidirectional"))(pad "2" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/D-") (pinfunction "D-") (pintype "bidirectional"))(pad "3" smd rect (at 0 0) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/D+") (pinfunction "D+") (pintype "bidirectional"))(pad "4" smd rect (at 0 1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "GND") (pinfunction "GND") (pintype "bidirectional")))
(footprint "Capacitor_SMD:C_0805" (layer "F.Cu") (at 12 10) (property "Reference" "C1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "10uF 16V" (at 0 0) (layer "F.Fab"))(pad "1" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+5V") (pinfunction "") (pintype "bidirectional"))(pad "2" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "GND") (pinfunction "") (pintype "bidirectional")))
(footprint "Package_TO_SOT_SMD:SOT-223-3_TabPin2" (layer "F.Cu") (at 20 10) (property "Reference" "U1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "AMS1117-3.3" (at 0 0) (layer "F.Fab"))(pad "1" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "GND") (pinfunction "GND") (pintype "bidirectional"))(pad "2" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+3V3") (pinfunction "VO") (pintype "bidirectional"))(pad "3" smd rect (at 0 0) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+5V") (pinfunction "VI") (pintype "bidirectional")))
(footprint "Package_QFP:LQFP-48_7x7mm_P0.5mm" (layer "F.Cu") (at 30 10) (property "Reference" "U2" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "STM32F103C8Tx" (at 0 0) (layer "F.Fab"))(pad "1" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+3V3") (pinfunction "VDD") (pintype "bidirectional"))(pad "8" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "GND") (pinfunction "VSS") (pintype "bidirectional"))(pad "32" smd rect (at 0 0) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/D-") (pinfunction "PA11") (pintype "bidirectional"))(pad "33" smd rect (at 0 1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/D+") (pinfunction "PA12") (pintype "bidirectional"))(pad "10" smd rect (at 0 3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/GATE") (pinfunction "PA0") (pintype "bidirectional")))
(footprint "Package_TO_SOT_SMD:SOT-23" (layer "F.Cu") (at 40 10) (property "Reference" "Q1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "AO3400A" (at 0 0) (layer "F.Fab"))(pad "1" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/GATE") (pinfunction "G") (pintype "bidirectional"))(pad "2" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "GND") (pinfunction "S") (pintype "bidirectional"))(pad "3" smd rect (at 0 0) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/COIL") (pinfunction "D") (pintype "bidirectional")))
(footprint "Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C" (layer "F.Cu") (at 55 10) (property "Reference" "K1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)))) (property "Value" "SRD-05VDC-SL-C" (at 0 0) (layer "F.Fab"))(pad "2" smd rect (at 0 -3) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "+5V") (pinfunction "") (pintype "bidirectional"))(pad "5" smd rect (at 0 -1.5) (size 1 0.9) (layers "F.Cu" "F.Mask") (net "/COIL") (pinfunction "") (pintype "bidirectional")))
)
"#;

#[test]
fn both_are_told_with_what_helps() {
    let at = std::env::temp_dir().join(format!("ecad-shocks-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("a.kicad_pcb"), BOARD).unwrap();
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(["shocks", "a.kicad_pcb"]).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said)
    };
    let (_, said) = ecad(&[]);
    for words in ["J1: nothing leads sparks away", "USBLC6", "K1: nothing catches its kick", "Put a 1N4148W", "test in a laboratory"] {
        assert!(said.contains(words), "{words} is missing in {said}");
    }
    // One of them, with its curves and its circuit.
    let (is_well, said) = ecad(&["--at", "J1.2", "--kv", "8", "--table", "spark.csv"]);
    assert!(is_well && said.contains("A spark of 8 kV"), "{said}");
    let table = std::fs::read_to_string(at.join("spark.csv")).unwrap();
    assert!(table.starts_with("ns,gun A,") && table.lines().count() > 100);
    assert!(ecad(&["--at", "K1", "--netlist"]).1.contains(".tran"));
    // What it can't do is said.
    let (is_well, said) = ecad(&["--at", "C1"]);
    assert!(!is_well && said.contains("C1 is no plug"), "{said}");
    assert!(!ecad(&["--kv", "900"]).0);
    std::fs::remove_dir_all(&at).unwrap();
}
