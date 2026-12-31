//! Sizes, notes and keep-out areas that are written on a board.

use ecad_board::{Board, DimensionKind, Layer};
use std::process::Command;

const BOARD: &str = r#"(kicad_pcb (version 20260710) (generator "x")
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (17 "Dwgs.User" user) (25 "Edge.Cuts" user))
(footprint "H" (layer "F.Cu") (uuid "h") (at 5 25)
  (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask") (uuid "p")))
(gr_rect (start 0 0) (end 50 30) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "d")))"#;

#[test]
fn a_board_gets_its_sizes_and_areas_to_keep_free() {
    let at = std::env::temp_dir().join(format!("ecad-sizes-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let file = at.join("a.kicad_pcb");
    std::fs::write(&file, BOARD).unwrap();
    let ecad = |words: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ecad"));
        let out = command.arg(words[0]).arg(&file).args(&words[1..]).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said)
    };
    let read = || Board::open(&file).unwrap();

    // Width, height, and the hole from the lower left corner. Once is enough.
    let (done, said) = ecad(&["measure"]);
    assert!(done && ["50 mm", "30 mm", "5 mm"].iter().all(|s| said.lines().any(|l| l == *s)), "{said}");
    assert_eq!(read().dimensions.len(), 4);
    assert!(ecad(&["measure"]).1.contains("already"));
    assert_eq!(read().dimensions.len(), 4);

    let (done, said) = ecad(&["measure", "--note", "5,25", "20,20", "M3", "--units", "inch"]);
    assert!(done, "{said}");
    let note = read().dimensions.pop().unwrap();
    assert!(matches!(note.kind, DimensionKind::Leader { .. }));
    assert_eq!(note.format.instead.as_deref(), Some("M3"));

    let (done, said) = ecad(&["keep-out", "10,10", "20,20", "--no", "tracks,parts", "--layer", "B.Cu"]);
    assert!(done, "{said}");
    let area = read().zones.pop().unwrap();
    let no = area.keepout.unwrap();
    assert_eq!([no.tracks, no.vias, no.copper, no.pads, no.footprints], [true, false, false, false, true]);
    assert!(area.layers.iter().eq([Layer::B_CU]));
    assert!(ecad(&["keep-out"]).1.contains("tracks, parts"));
    assert!(!ecad(&["keep-out", "10,10", "20,20", "--no", "fun"]).0);
    let _ = std::fs::remove_dir_all(&at);
}

#[test]
fn rows_of_vias_stay_clear_of_everything() {
    let at = std::env::temp_dir().join(format!("ecad-rows-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let file = at.join("a.kicad_pcb");
    let more = r#"(footprint "J" (layer "F.Cu") (uuid "j") (at 25 15)
        (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "GND") (uuid "g"))
        (pad "2" smd rect (at -15 0) (size 1 1) (layers "F.Cu") (net "/CLK") (uuid "c")))
      (segment (start 10 15) (end 20 15) (width 0.2) (layer "F.Cu") (net "/CLK") (uuid "t"))
      (segment (start 20 15) (end 20 5) (width 0.2) (layer "F.Cu") (net "/CLK") (uuid "u"))
      (segment (start 15 10) (end 15 14) (width 0.2) (layer "B.Cu") (net "/D") (uuid "v")))"#;
    std::fs::write(&file, format!("{}{more}", BOARD.trim_end().strip_suffix(')').unwrap())).unwrap();
    let ecad = |words: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ecad"));
        let out = command.arg("vias").arg(&file).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said)
    };
    let (done, said) = ecad(&["beside", "CLK", "--apart", "2", "--via", "0.6/0.3"]);
    assert!(done && said.contains("join nothing yet"), "{said}");
    let board = Board::open(&file).unwrap();
    assert!(board.vias.len() > 12, "{said}");
    let far = |v: &ecad_board::Via, t: &ecad_board::Track| {
        let (p, a, b) = (v.position.vec(), t.start.vec(), t.end.vec());
        let along = ((p - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
        (p - (a + (b - a).scaled(along))).length() / 1e6 - 0.3 - f64::from(t.width) / 2e6
    };
    for t in &board.tracks {
        assert!(board.vias.iter().all(|v| far(v, t) > 0.199), "{said}");
    }
    assert!(ecad(&["edge", "--up-to", "2GHz", "--try"]).1.contains("3.60 mm apart"));
    assert!(!ecad(&["beside", "NOTHING"]).0 && !ecad(&[]).0);
    let _ = std::fs::remove_dir_all(&at);
}

/// Boards of KiCad 5 have their rules in their own file. A change has to count when the board is opened again.
#[test]
fn rules_of_an_old_board_can_change() {
    let at = std::env::temp_dir().join(format!("ecad-old-rules-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let file = at.join("a.kicad_pcb");
    let board = r#"(kicad_pcb (version 20171130) (host pcbnew 5.1.5) (general (thickness 1.6))
      (layers (0 F.Cu signal) (31 B.Cu signal) (44 Edge.Cuts user))
      (setup (trace_min 0.15) (via_min_size 0.45))
      (net 0 "") (net 1 +5V)
      (net_class Default "" (clearance 0.18) (trace_width 0.25) (via_dia 0.8) (via_drill 0.4) (uvia_dia 0.3) (uvia_drill 0.1))
      (net_class Power "" (clearance 0.3) (trace_width 1.2) (via_dia 0.8) (via_drill 0.4) (uvia_dia 0.3) (uvia_drill 0.1)
        (add_net +5V)))"#;
    std::fs::write(&file, board).unwrap();
    let rules = |words: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ecad"));
        let out = command.arg("rules").arg(&file).args(words).output().unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let gaps = |said: &str| -> Vec<String> {
        let own = said.lines().filter_map(|l| l.trim().strip_prefix("gap "));
        own.filter_map(|l| l.split_whitespace().next().map(str::to_owned)).collect()
    };
    assert_eq!(gaps(&rules(&[])), ["0.18", "0.3"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), board, "looking changes nothing");
    assert_eq!(gaps(&rules(&["gap=0.21"])), ["0.21", "0.3"]);
    assert_eq!(gaps(&rules(&[])), ["0.21", "0.3"]);
    let _ = std::fs::remove_dir_all(&at);
}
