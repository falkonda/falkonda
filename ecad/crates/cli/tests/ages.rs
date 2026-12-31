//! `ecad ages` from the outside.

use std::process::Command;

fn ages(file: &str, options: &[&str]) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("ages").arg(file).args(options).output().unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

#[test]
fn it_tells_what_goes_first() {
    let part = |lib: &str, name: &str, value: &str, x: u32, nets: &[&str]| {
        let pad = |(i, net): (usize, &&str)| {
            let n = i + 1;
            format!(r#"(pad "{n}" smd rect (at {} 0) (size 2 2) (layers "F.Cu") (net "{net}") (pinfunction "{n}") (pintype "passive"))"#, 3 * i)
        };
        let pads: String = nets.iter().enumerate().map(pad).collect();
        format!(r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#)
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 70 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")) {}{}{}{}{})"#,
        part("Connector_BarrelJack:BarrelJack", "J1", "12V", 5, &["+12V", "GND"]),
        part("Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C", "K1", "SRD-12VDC-SL-C", 15, &["+12V", "/COIL", "/WORK", "/REST", "GND"]),
        part("Resistor_SMD:R_2512", "R1", "12", 35, &["/WORK", "GND"]),
        part("Connector_JST:JST_XH", "J2", "Fan 4414H", 45, &["+12V", "GND"]),
        part("Motor:Motor", "M1", "Motor", 55, &["+12V", "GND"]),
    );
    let dir = std::env::temp_dir().join(format!("ecad-ages-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [board, table] = ["a.kicad_pcb", "a.csv"].map(|n| dir.join(n).to_str().unwrap().to_owned());
    std::fs::write(&board, text).unwrap();

    let (code, said) = ages(&board, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("J2 goes first, after about 6.6 years"), "{said}");
    assert!(said.contains("switches 998 mA, as simulated") && said.contains("--often"), "{said}");
    // The motor is named, with what is missing.
    let motor = said.lines().find(|l| l.trim_start().starts_with("M1")).unwrap_or_else(|| panic!("{said}"));
    assert!(motor.contains("Life = 1000 h"), "{motor}");

    let (code, said) = ages(&board, &["--on", "12", "--often", "k1=1/minute", "--table", &table]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("K1 goes first") && said.contains("switched on once a minute while it is on"), "{said}");
    let rows = std::fs::read_to_string(&table).unwrap();
    assert!(rows.contains("\"K1\"") && rows.contains("\"J2\",\"Fan 4414H\",\"bearings of a fan\",\"13 years\""), "{rows}");
    // While it runs nobody presses anything, and that is no number.
    let (code, said) = ages(&board, &["--run", "0.1"]);
    assert_eq!(code, Some(0), "{said}");
    for wrong in [&["--often", "K9=1/day"][..], &["--often", "K1=often"], &["--on", "25"], &["--program", "a.hex"]] {
        let (code, said) = ages(&board, wrong);
        assert!(code != Some(0) && !said.contains("goes first"), "{wrong:?}: {said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
