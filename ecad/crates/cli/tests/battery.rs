//! `ecad battery` from the outside.

use std::process::Command;

#[test]
fn it_tells_the_days_and_what_empties_it() {
    let two = |lib: &str, name: &str, value: &str, x: u32| {
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (property "Value" "{value}" (at 0 0) (layer "F.Fab"))
            (pad "1" smd rect (at 0 0) (size 2 2) (layers "F.Cu") (net "+BATT") (pintype "passive")) (pad "2" smd rect (at 3 0) (size 2 2) (layers "F.Cu") (net "GND") (pintype "passive")))"#
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")) {}{})"#,
        two("Connector_JST:JST_PH_1x02", "J1", "Conn_01x02", 5),
        two("Resistor_SMD:R_0805", "R1", "1k", 20),
    );
    let dir = std::env::temp_dir().join(format!("ecad-battery-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [board, table] = ["a.kicad_pcb", "a.csv"].map(|n| dir.join(n).to_str().unwrap().to_owned());
    std::fs::write(&board, text).unwrap();
    let battery = |options: &[&str]| {
        let run = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("battery").arg(&board).args(options).output().unwrap();
        (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
    };
    let (code, said) = battery(&["--battery", "LiPo 1200 mAh", "--table", &table]);
    assert_eq!(code, Some(0), "{said}");
    // 3.7 mA for 1200 mAh are 13.5 days.
    assert!(said.contains("so 1200 mAh last about 13.") && said.contains("R1 (1k)"), "{said}");
    assert!(std::fs::read_to_string(&table).unwrap().contains("R1"));
    let (code, said) = battery(&[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("so each 1000 mAh last about 11.") && said.contains("--battery"), "{said}");
    for wrong in [&["--battery", "much"][..], &["--from", "X9"], &["--run", "long"], &["--day"], &["--program", "a.hex"]] {
        let (code, said) = battery(wrong);
        assert_ne!(code, Some(0), "{wrong:?}: {said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
