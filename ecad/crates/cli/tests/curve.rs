//! Makes tracks round and sharp again from the command line.

use ecad_board::Board;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Four tracks side by side that turn off to the right, 0.4 mm apart.
fn board() -> String {
    let track = |i: i32| {
        let (x, y) = (30.0 - 0.4 * f64::from(i), 10.0 + 0.4 * f64::from(i));
        let leg = |a: (f64, f64), b: (f64, f64)| {
            format!(r#"(segment (start {} {}) (end {} {}) (width 0.2) (layer "F.Cu") (net "D{i}"))"#, a.0, a.1, b.0, b.1)
        };
        leg((5.0, y), (x, y)) + &leg((x, y), (x, 35.0))
    };
    let tracks: String = (0..4).map(track).collect();
    format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {tracks})"#
    )
}

fn curve(board: &Path, words: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ecad"));
    let out = command.arg("curve").arg(board).args(words).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn corners_get_round_and_sharp_again() {
    let folder = Folder(std::env::temp_dir().join(format!("ecad-cli-curve-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let file = folder.0.join("board.kicad_pcb");
    std::fs::write(&file, board()).unwrap();
    let read = || Board::open(&file).unwrap();
    let arcs = |board: &Board| -> Vec<f64> {
        let arcs = board.tracks.iter().filter_map(|t| t.arc()?.circle());
        let mut all: Vec<f64> = arcs.map(|c| (c.radius * 1e-4).round() / 100.0).collect();
        all.sort_by(f64::total_cmp);
        all
    };

    for (words, says) in [
        (&["D9"][..], "D9 is no signal"),
        (&["30,30", "--layer", "B.Cu"], "no track or via at 30,30 on B.Cu"),
        (&["--radius", "0"], "0 is no length"),
        (&["--round"], "what is --round"),
    ] {
        let (is_done, said) = curve(&file, words);
        assert!(!is_done && said.contains(says), "{words:?}: {said}");
    }
    let (is_done, said) = curve(&file, &["D1", "--try"]);
    assert!(is_done && said.contains("made 1 corner round"), "{said}");
    assert!(arcs(&read()).is_empty());

    // Those on the outside go around the same middle.
    let (is_done, said) = curve(&file, &["--radius", "3"]);
    assert!(is_done && said.contains("made 4 corners round") && said.contains("wrote"), "{said}");
    assert_eq!(arcs(&read()), [3.0, 3.4, 3.8, 4.2]);
    let found = ecad_drc::check(read(), true).findings;
    let bad = [ecad_drc::Kind::Clearance, ecad_drc::Kind::ShortingItems, ecad_drc::Kind::TracksCrossing];
    assert!(found.iter().all(|f| !bad.contains(&f.kind)), "{found:?}");

    let (is_done, said) = curve(&file, &["--sharp"]);
    assert!(is_done && said.contains("made 4 corners sharp"), "{said}");
    assert!(arcs(&read()).is_empty());
}
