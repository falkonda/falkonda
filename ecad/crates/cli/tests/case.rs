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

#[test]
fn all_boards_of_a_product_in_one_case() {
    let folder = std::env::temp_dir().join(format!("ecad-packed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    device::set::write_set(&folder, 30.0, device::set::RIGHT).unwrap();
    let run = |options: &[&str]| ecad(options, &folder);
    let read = |options: &[&str]| -> serde_json::Value {
        let (_, says) = run(&[&["case", "set.ecad_product", "case.step", "--json"], options].concat());
        serde_json::from_str(&says).unwrap_or_else(|_| panic!("{says}"))
    };
    let (code, says) = run(&["case", "set.ecad_product"]);
    assert!(code != Some(0) && says.contains("which case?"), "{says}");
    let (code, says) = run(&["case", "set.ecad_product", "case.step"]);
    assert_eq!(code, Some(1), "{says}");
    assert!(says.contains("The cable main.J3 – side.J1 is too short: it has 30 mm"), "{says}");
    assert!(says.contains("main gives top 5 V and 106 mA on +5V") && says.contains("top itself gets about 2"), "{says}");

    // A longer cable is what it asked for.
    assert_eq!(run(&["product", "set.ecad_product", "join", "main.J3", "side.J1", "--cable", "80"]).0, Some(0));
    let all = read(&["--no-warmth"]);
    let wrong = |all: &serde_json::Value| all["findings"].as_array().unwrap().iter().filter(|f| f["level"] == "wrong").map(|f| f["title"].to_string()).collect::<Vec<_>>();
    assert!(wrong(&all).is_empty() && all["boards"].as_array().unwrap().iter().all(|b| b["is_in"] == true), "{all:#}");
    assert!(all["cables"][0]["way_mm"].as_f64().unwrap() > 35.0);

    // Boards are moved and left out by their names, and kept if one asks for it.
    let moved = read(&["--no-warmth", "--board", "side", "--move", "0,0,2"]);
    let high = |v: &serde_json::Value, b: usize| v["boards"][b]["at"][2].as_f64().unwrap();
    assert!((high(&moved, 2) - high(&all, 2) - 2.0).abs() < 1e-6 && high(&moved, 0) == high(&all, 0));
    let (_, says) = run(&["case", "set.ecad_product", "case.step", "--no-warmth", "--outside", "side", "--keep"]);
    assert!(says.contains("Kept in"), "{says}");
    let (_, says) = run(&["case", "set.ecad_product", "--no-warmth", "--json"]);
    let kept: serde_json::Value = serde_json::from_str(&says).unwrap();
    assert_eq!((&kept["boards"][2]["is_in"], &kept["boards"][0]["is_in"]), (&false.into(), &true.into()));
    let (code, says) = run(&["case", "set.ecad_product", "--no-warmth", "--board", "moon", "--move", "0,0,2"]);
    assert!(code != Some(0) && says.contains("moon"), "{says}");
    std::fs::remove_dir_all(folder).unwrap();
}
