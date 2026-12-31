//! `ecad case` from the outside.

#[path = "../../enclosure/tests/common/mod.rs"]
mod device;

use std::path::Path;
use std::process::Command;

fn ecad(options: &[&str], folder: &Path) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad")).args(options).current_dir(folder).output().unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

#[test]
fn a_board_in_its_case() {
    let folder = std::env::temp_dir().join(format!("ecad-case-{}", std::process::id()));
    device::write(&folder, 0.5).unwrap();
    let run = |options: &[&str]| ecad(options, &folder);

    let (code, says) = run(&["case", "device.kicad_pcb"]);
    assert!(code != Some(0) && says.contains("which case?"), "{says}");
    let (code, says) = run(&["case", "device.kicad_pcb", "case.step"]);
    assert_eq!(code, Some(1), "{says}");
    assert!(says.contains("J4") && says.contains("0.5 mm too far to the right"), "{says}");
    assert!(says.contains("C1 is 0.6 mm deep in the case"), "{says}");
    assert!(says.contains("nothing was found that feeds this board") && !says.contains("-0.0 mm"), "{says}");
    assert!(!folder.join("device.ecad_case").exists(), "nobody asked for it");

    // Heat that is told: warmer in the case, and less warm with a pad to a case of metal.
    let warm = |options: &[&str]| -> (f64, f64) {
        let (_, says) = run(&[&["case", "device.kicad_pcb", "case.step", "--json", "--load", "C1=0.2W"], options].concat());
        let all: serde_json::Value = serde_json::from_str(&says).unwrap_or_else(|_| panic!("{says}"));
        let part = &all["warmth"]["parts"][0];
        assert_eq!(part["part"], "C1");
        (part["open"].as_f64().unwrap(), part["in_case"].as_f64().unwrap())
    };
    let (open, plastic) = warm(&[]);
    let (_, metal) = warm(&["--made-of", "painted aluminium"]);
    let (_, pad) = warm(&["--made-of", "painted aluminium", "--pad", "C1"]);
    println!("{open} in the open, {plastic} in plastic, {metal} in metal, {pad} with a pad");
    assert!(plastic > open + 3.0 && metal < plastic && pad < metal - 3.0);

    // What is kept counts for all commands.
    let (_, says) = run(&["case", "device.kicad_pcb", "case.step", "--made-of", "aluminium", "--no-warmth", "--keep"]);
    assert!(says.contains("Kept in"), "{says}");
    let (code, says) = run(&["case", "device.kicad_pcb", "--no-warmth", "--all"]);
    assert!(code == Some(1) && says.contains("aluminium"), "{says}");
    assert!(run(&["case", "device.kicad_pcb", "--made-of", "butter"]).1.contains("no material that is known"));
    std::fs::remove_dir_all(folder).unwrap();
}
