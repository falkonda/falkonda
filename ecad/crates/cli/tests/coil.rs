//! `ecad coil`: words in, coils out, on a board and into a file, and changed there.

use std::path::{Path, PathBuf};
use std::process::Command;

/// 60 x 40 mm with an inductor, and ground over the whole back and front.
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))
  (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
  (footprint "Own:L" (layer "F.Cu") (at 30 20)
    (property "Reference" "L1" (at 0 0) (layer "F.SilkS")) (property "Value" "2.2uH" (at 0 0) (layer "F.Fab"))
    (pad "1" smd rect (at -2 0) (size 1 1) (layers "F.Cu") (net "IN"))
    (pad "2" smd rect (at 2 0) (size 1 1) (layers "F.Cu") (net "OUT")))
  (zone (net "GND") (layers "F.Cu" "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
    (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.3)) (polygon (pts (xy 1 1) (xy 59 1) (xy 59 39) (xy 1 39)))))"#;

fn folder(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("ecad-coil-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    at
}

fn ecad(words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The inductances in a row of the table, in µH.
fn inductances(text: &str) -> Vec<f64> {
    let row = text.lines().find(|l| l.trim_start().starts_with("Inductance")).unwrap_or_else(|| panic!("{text}"));
    let words: Vec<&str> = row.split_whitespace().collect();
    words.windows(2).filter_map(|w| Some(w[0].parse::<f64>().ok()? * if w[1] == "nH" { 1e-3 } else { 1.0 })).collect()
}

fn words(file: &Path) -> &str {
    file.to_str().unwrap()
}

#[test]
fn a_coil_takes_the_place_of_an_inductor_and_is_changed() {
    let at = folder("board");
    let (board, other) = (at.join("a.kicad_pcb"), at.join("b.kicad_pcb"));
    std::fs::write(&board, BOARD).unwrap();
    let (fine, text) = ecad(&["coil", "2.2 uH, 0.5 A, at most 20 mm wide", words(&board), "--as", "L1"]);
    assert!(fine, "{text}");
    assert!((inductances(&text)[0] / 2.2 - 1.0).abs() < 0.05, "{text}");

    // The ground stays away from it, and nothing is wrong.
    let (fine, text) = ecad(&["fill", words(&board)]);
    assert!(fine, "{text}");
    let (_, text) = ecad(&["drc", words(&board)]);
    assert!(text.contains("0 errors"), "{text}");

    // Smaller with fewer turns is less. Too many are told how many would do.
    let (fine, text) = ecad(&["coil", words(&board), "L1", "--size", "18x18", "--turns", "4", "-o", words(&other)]);
    assert!(fine, "{text}");
    let (fine, why) = ecad(&["coil", words(&board), "L1", "--size", "8x8"]);
    assert!(!fine && why.contains("--turns"), "{why}");
    let both = inductances(&text);
    assert!(both[1] < 0.9 * both[0], "{text}");
    let (_, again) = ecad(&["coil", words(&other)]);
    assert!((inductances(&again)[0] / both[1] - 1.0).abs() < 0.01, "{again}");

    // A track across it is told.
    let across = std::fs::read_to_string(&other).unwrap();
    let end = across.trim_end().strip_suffix(')').unwrap();
    std::fs::write(&other, format!("{end}\n(segment (start 30 5) (end 30 35) (width 0.2) (layer \"F.Cu\") (net \"GND\")))")).unwrap();
    let (_, text) = ecad(&["drc", words(&other)]);
    assert!(!text.contains("0 errors"), "{text}");
    std::fs::remove_dir_all(at).unwrap();
}

#[test]
fn without_a_board_it_goes_into_a_library() {
    let at = folder("file");
    let file = at.join("Coil.kicad_mod");
    let (fine, text) = ecad(&["coil", "NFC tag 40 x 25 mm", "--into", words(&file)]);
    assert!(fine, "{text}");
    let made = std::fs::read_to_string(&file).unwrap();
    assert!(made.starts_with("(footprint \"Coil\"") && made.contains("net_tie_pad_groups"), "{}", &made[..200]);
    let (fine, text) = ecad(&["coil", "something round"]);
    assert!(!fine && text.contains("µH"), "{text}");
    std::fs::remove_dir_all(at).unwrap();
}
