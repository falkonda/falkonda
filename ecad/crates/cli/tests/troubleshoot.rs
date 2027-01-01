//! `ecad troubleshoot` from the outside.

use std::process::Command;

fn troubleshoot(file: &str, options: &[&str]) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("troubleshoot").arg(file).args(options).output().unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

/// 5 V over two resistors of 1 kΩ to ground, and a light.
fn board() -> String {
    let part = |lib: &str, name: &str, value: &str, x: u32, nets: [&str; 2]| {
        let pad = |(i, net): (usize, &str)| {
            let n = i + 1;
            format!(r#"(pad "{n}" smd rect (at {} 0) (size 2 2) (layers "F.Cu") (net "{net}") (pinfunction "{n}") (pintype "passive"))"#, 3 * i)
        };
        let pads: String = nets.into_iter().enumerate().map(pad).collect();
        format!(r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#)
    };
    format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 70 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")) {}{}{}{}{})"#,
        part("Connector_JST:JST_XH_1x02", "J1", "Power", 5, ["+5V", "GND"]),
        part("Resistor_SMD:R_0805", "R1", "1k", 20, ["+5V", "/HALF"]),
        part("Resistor_SMD:R_0805", "R2", "1k", 30, ["/HALF", "GND"]),
        part("Resistor_SMD:R_0805", "R3", "1k", 40, ["+5V", "/LIGHT"]),
        part("LED_SMD:LED_0603", "D1", "GREEN", 50, ["GND", "/LIGHT"]),
    )
}

#[test]
fn it_asks_and_names_the_fault() {
    let dir = std::env::temp_dir().join(format!("ecad-troubleshoot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.kicad_pcb").to_str().unwrap().to_owned();
    std::fs::write(&file, board()).unwrap();

    let (code, said) = troubleshoot(&file, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("Before you begin") && said.contains("Red tip on") && said.contains("=VALUE"), "{said}");

    // The lamp is dark, and all of the supply lies across its resistor's far side.
    let (code, said) = troubleshoot(&file, &["fails=d1", "+5V=5,01", "LIGHT=5", "D1=OL"]);
    assert_eq!(code, Some(0), "{said}");
    let first = said.lines().find(|l| l.trim_start().starts_with("1. ")).unwrap_or_else(|| panic!("{said}"));
    assert!(first.contains("D1"), "{said}");

    for (words, why) in [("fails=X9", "no such part"), ("HALF=abc", "not what a meter shows"), ("NOWHERE=3", "no such place"), ("--wrong", "not known")] {
        let (code, said) = troubleshoot(&file, &[words]);
        assert!(code != Some(0) && said.contains(why), "{words}: {said}");
    }

    let (code, said) = troubleshoot(&file, &["--practice", "4"]);
    assert!(code == Some(0) && said.contains("A fault is hidden") && said.contains("It was: "), "{said}");
    let (code, said) = troubleshoot(&file, &["--try", "20"]);
    assert!(code == Some(0) && said.contains("20 faults hidden"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
