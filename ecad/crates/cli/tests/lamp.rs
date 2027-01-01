//! Boards on aluminium and patterns of equal parts, from the command line.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Six lights in two strings, lying in a heap.
fn board() -> String {
    let light = |i: usize| {
        let net = |n: usize| if n == 0 { "+12V".to_owned() } else { format!("S{}_{n}", i / 3) };
        format!(
            r#"(footprint "LED_2835" (layer "F.Cu") (at {} 20) (property "Reference" "D{}" (at 0 -2) (layer "F.SilkS")) (property "Value" "white" (at 0 2) (layer "F.Fab"))
            (pad "1" smd rect (at -1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "K")) (pad "2" smd rect (at 1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "A")))"#,
            4.0 + 5.0 * i as f64, i + 1, net(i % 3 + 1), net(i % 3)
        )
    };
    format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))
        (gr_circle (center 20 20) (end 40 20) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts")) {})"#,
        (0..6).map(light).collect::<String>()
    )
}

fn ecad(words: &[&str], file: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).arg(words[0]).arg(file).args(&words[1..]).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn folder(name: &str) -> (Folder, PathBuf) {
    let folder = Folder(std::env::temp_dir().join(format!("ecad-cli-{name}-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let file = folder.0.join("lamp.kicad_pcb");
    std::fs::write(&file, board()).unwrap();
    (folder, file)
}

#[test]
fn a_board_goes_onto_aluminium_and_back() {
    let (folder, file) = folder("aluminium");
    let (is_fine, said) = ecad(&["aluminium"], &file);
    assert!(is_fine && said.contains("not on aluminium"), "{said}");

    let (is_fine, said) = ecad(&["aluminium", "on", "--thickness", "1.0", "--conducts", "2", "--mask", "black"], &file);
    assert!(is_fine && said.contains("1 mm in all") && said.contains("2 W/mK") && said.contains("Nothing on it touches the metal"), "{said}");
    let rules = std::fs::read_to_string(folder.0.join("lamp.kicad_dru")).unwrap();
    assert!(rules.contains("hole") && rules.contains("edge"), "{rules}");

    // A via goes through the insulation: found, and the command fails.
    let text = std::fs::read_to_string(&file).unwrap();
    let end = text.trim_end().len() - 1;
    let with_via = folder.0.join("via.kicad_pcb");
    std::fs::write(&with_via, format!(r#"{} (via (at 20 20) (size 0.8) (drill 0.7) (layers "F.Cu" "B.Cu") (net "+12V")))"#, &text[..end])).unwrap();
    let (is_fine, said) = ecad(&["aluminium"], &with_via);
    assert!(!is_fine && said.contains("via"), "{said}");

    // Who makes it, and what the factory reads.
    let (_, said) = ecad(&["factory"], &file);
    assert!(said.contains("passes 2 W/mK") && said.contains("PCBWay: can make it") && said.contains("2026-12-31"), "{said}");
    let (is_fine, said) = ecad(&["aluminium", "--thickness", "99"], &file);
    assert!(!is_fine && said.contains("usual are"), "{said}");
    assert!(ecad(&["aluminium", "off"], &file).0);
    assert!(ecad(&["aluminium"], &file).1.contains("not on aluminium"));
}

#[test]
fn lights_go_into_a_ring_with_a_few_words() {
    let (_folder, file) = folder("pattern");
    let (is_fine, said) = ecad(&["pattern", "ring", "6", "across", "30"], &file);
    assert!(is_fine && said.contains("ring 6 across 30") && said.contains("15.00"), "{said}");
    // The file knows the pattern, and the numbers for a program say the same.
    let (is_fine, said) = ecad(&["pattern", "--json"], &file);
    assert!(is_fine && said.contains("ring 6 across 30"), "{said}");
    // One place too many is no mistake, but said.
    let (is_fine, said) = ecad(&["pattern", "ring", "7", "across", "30"], &file);
    assert!(is_fine && said.contains("counted for 7") && said.contains("pattern: ring 6"), "{said}");
    let before = std::fs::read_to_string(&file).unwrap();
    for wrong in [&["pattern", "ring", "6", "across", "900"][..], &["pattern", "heart"]] {
        let (is_fine, said) = ecad(wrong, &file);
        assert!(!is_fine, "{wrong:?}: {said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "{wrong:?}");
    }
}
