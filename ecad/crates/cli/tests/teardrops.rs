//! `ecad teardrops`, and `ecad fill --only`.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let folder = std::env::temp_dir().join(format!("ecad-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    Folder(folder)
}

const HEAD: &str = r#"(kicad_pcb (version 20260710) (generator "x")
    (layers (0 "F.Cu" signal "Top") (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#;

fn ecad(command: &str, board: &Path, words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).arg(command).arg(board).args(words).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn teardrops_go_on_and_off() {
    let folder = folder("teardrops");
    let file = folder.0.join("board.kicad_pcb");
    let part = |name: &str, x: u32| {
        format!(
            r#"(footprint "R" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "/in/A")))
            (segment (start {x} 10) (end {x} 15) (width 0.2) (layer "F.Cu") (net "/in/A"))"#
        )
    };
    let via = r#"(via (at 30 10) (size 1) (drill 0.4) (layers "F.Cu" "B.Cu") (net "B"))
        (segment (start 30 10) (end 35 10) (width 0.2) (layer "F.Cu") (net "B"))"#;
    std::fs::write(&file, format!("{HEAD}{}{}{via})", part("R1", 10), part("R2", 20))).unwrap();
    std::fs::write(folder.0.join("board.kicad_pro"), r#"{"mine":1}"#).unwrap();
    let ask = |words: &[&str], ok: bool, says: &str| {
        let (is_ok, text) = ecad("teardrops", &file, words);
        assert!(is_ok == ok && text.contains(says), "{words:?}: {text}");
    };
    ask(&[], true, "0 teardrops. On for 0 of 2 pads and 0 of 1 vias; where tracks get wider: off");
    ask(&["on", "R1"], true, "1 teardrops. On for 1 of 2 pads and 0 of 1 vias");
    ask(&["on", "A", "--curved", "--length", "80%"], true, "2 teardrops. On for 2 of 2");
    ask(&["off", "R2.1"], true, "1 teardrops. On for 1 of 2");
    ask(&["on"], true, "3 teardrops. On for 2 of 2 pads and 1 of 1 vias; where tracks get wider: on");
    // The project knows it, and has kept what was there.
    let project = std::fs::read_to_string(folder.0.join("board.kicad_pro")).unwrap();
    assert!(project.contains("\"td_onvia\": true") && project.contains("\"mine\": 1"), "{project}");
    ask(&["off", "--only", "vias"], true, "2 teardrops. On for 2 of 2 pads and 0 of 1 vias; where tracks get wider: on");
    ask(&["off"], true, "0 teardrops. On for 0 of 2 pads and 0 of 1 vias; where tracks get wider: off");
    ask(&["on", "R9"], false, "there is no part, pad or net R9");
    ask(&["on", "R1.7"], false, "R1 has no pad 7");
    ask(&["maybe"], false, "on or off");
    ask(&["on", "--length", "x"], false, "no part of the size");
}

#[test]
fn one_area_is_filled() {
    let folder = folder("fill-only");
    let file = folder.0.join("board.kicad_pcb");
    let zone = |net: &str, layer: &str, more: &str| {
        format!(
            r#"(zone (net "{net}") {more} (layer "{layer}") (connect_pads yes (clearance 0.5)) (min_thickness 0.25)
            (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5) (island_removal_mode 1))
            (polygon (pts (xy 1 1) (xy 39 1) (xy 39 19) (xy 1 19))))"#
        )
    };
    let small = zone("VCC", "F.Cu", "(priority 1)").replace("39", "20");
    let text = [&zone("GND", "F.Cu", ""), &zone("GND", "B.Cu", r#"(name "under")"#), &*small].map(|z| z.to_string());
    std::fs::write(&file, format!("{HEAD}{})", text.concat())).unwrap();
    let ask = |words: &[&str], ok: bool, says: &str, filled: usize| {
        let (is_ok, text) = ecad("fill", &file, words);
        let now = std::fs::read_to_string(&file).unwrap().matches("(filled_polygon").count();
        assert!(is_ok == ok && text.contains(says) && now == filled, "{words:?}, {now} filled: {text}");
    };
    ask(&["--only", "GND@Top"], true, "only GND@F.Cu", 1);
    ask(&["--only", "under"], true, "only under@B.Cu", 2);
    ask(&["--only", "VCC"], true, "others had to make room: GND@F.Cu", 3);
    ask(&["--only", "B.Cu", "VCC"], true, "0 of 3 zones changed", 3);
    ask(&[], true, "0 of 3 zones changed", 3);
    ask(&["--only", "VDD"], false, "no area has the name, net or layer VDD", 3);
    ask(&["--only"], false, "say which", 3);
}
