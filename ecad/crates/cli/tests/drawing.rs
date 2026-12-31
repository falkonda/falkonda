//! The drawings of a board, changed with the command `ecad drawing`.

use std::path::Path;
use std::process::Command;

fn ecad(words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (35 "F.Fab" user))
  (net 0 "") (net 1 "A")
  (gr_rect (start 100 50) (end 140 80) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 105 75)
    (property "Reference" "H1" (at 0 0) (layer "F.Fab"))
    (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask")))
  (footprint "R:R" (layer "F.Cu") (at 120 60)
    (property "Reference" "R1" (at 0 0) (layer "F.Fab"))
    (fp_rect (start -1 -0.6) (end 1 0.6) (stroke (width 0.1) (type solid)) (fill no) (layer "F.Fab"))
    (pad "1" smd rect (at -1 0) (size 1 1.4) (layers "F.Cu") (net 1 "A"))
    (pad "2" smd rect (at 1 0) (size 1 1.4) (layers "F.Cu"))))"#;

#[test]
fn drawings_are_changed_and_follow_the_board() {
    let folder = std::env::temp_dir().join(format!("ecad-drawing-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.kicad_pcb").to_string_lossy().into_owned();
    std::fs::write(&file, BOARD).unwrap();
    let drawing = |words: &[&str]| ecad(&[&["drawing", &file], words].concat());
    let fine = |words: &[&str]| {
        let (is_fine, says) = drawing(words);
        assert!(is_fine, "{words:?}: {says}");
        says
    };
    let kept = Path::new(&file).with_extension("ecad_drawing");

    let says = fine(&[]);
    assert!(says.contains("board: Board, seen from the front") && says.contains("front: Parts on the front"), "{says}");
    assert!(!kept.exists());

    let says = fine(&["add", "size", "edge left bottom", "H1", "--level", "--off", "20", "--tolerance", "0.2"]);
    assert!(says.contains("size 1       5 ±0.2, 20 away"), "{says}");
    fine(&["add", "note", "Screw it here", "--to", "H1"]);
    fine(&["move", "notes", "--by", "0,20"]);
    let says = fine(&["remove", "layers"]);
    assert!(says.contains("taken off"), "{says}");
    assert!(!fine(&["back", "layers"]).contains("taken off"));

    fine(&["add", "sheet", "For", "the", "case"]);
    fine(&["add", "view", "side", "--sheet", "For the case"]);
    let says = fine(&["add", "view", "front", "--area", "R1", "--sheet", "for the case"]);
    assert!(says.contains("own 1: For the case") && says.contains("Detail A"), "{says}");
    fine(&["add", "table", "pins", "R1", "--sheet", "own 1"]);

    // The board changes, and with it the size.
    std::fs::write(&file, BOARD.replace("(at 105 75)", "(at 108 75)")).unwrap();
    assert!(fine(&[]).contains("8 ±0.2"));
    let out = folder.join("out.svg").to_string_lossy().into_owned();
    fine(&[&out]);
    let first = std::fs::read_to_string(folder.join("out-1.svg")).unwrap();
    assert!(first.contains("Screw it here") && folder.join("out-3.svg").exists());

    for (words, why) in [
        (&["add", "size", "H7", "R1"][..], "H7 is not on the board"),
        (&["add", "size", "H1"], "needs 2 places"),
        (&["add", "view", "roof"], "not roof"),
        (&["move", "lamp", "1,1"], "there is no lamp on this sheet"),
        (&["paper", "A9"], "A9 is no paper"),
        (&["dance"], "can't do: dance"),
        (&["add", "view", "front", "--area", "X9"], "no part X9"),
    ] {
        let (is_fine, says) = drawing(words);
        assert!(!is_fine && says.contains(why), "{words:?}: {says}");
    }

    fine(&["again"]);
    fine(&["remove", "sheet", "--sheet", "own 1"]);
    assert!(!kept.exists(), "{}", std::fs::read_to_string(&kept).unwrap_or_default());
    std::fs::remove_dir_all(&folder).unwrap();
}
