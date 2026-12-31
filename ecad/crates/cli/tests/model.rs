//! `ecad model`: a part gets the model of its maker.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ecad(words: &[&str], file: &Path) -> (bool, String) {
    let mut all = words.to_vec();
    let file = file.to_string_lossy();
    all.insert(1, &file);
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(all).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

/// A regulator with a supply, and nothing else.
const PAGE: &str = r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "a") (paper "A4")
    (lib_symbols (symbol "L:Reg" (symbol "Reg_1_1"
        (pin power_in line (at -5 0 0) (length 1) (name "VIN") (number "1"))
        (pin power_in line (at 0 -5 90) (length 1) (name "GND") (number "2"))
        (pin power_out line (at 5 0 180) (length 1) (name "VOUT") (number "3")))))
    (symbol (lib_id "L:Reg") (at 50 50 0) (unit 1) (exclude_from_sim no) (in_bom yes) (on_board yes)
        (uuid "00000001-0000-0000-0000-000000000000")
        (property "Reference" "U1" (at 0 0 0)) (property "Value" "NICE33" (at 0 0 0))
        (instances (project "t" (path "/a" (reference "U1") (unit 1)))))
    (global_label "+12V" (shape input) (at 45 50 0)) (global_label "GND" (shape input) (at 50 55 0))
    (global_label "OUT" (shape input) (at 55 50 0)))"#;

const MODEL: &str = "* helper\n.subckt half a b\nR1 a b 1k\n.ends\n* connections: output\n*   | ground\n*   | | input voltage\n\
    *   | | | noise reduction\n.subckt NICE33 7 8 9 10\nV1 7 8 3.3\nX1 9 8 half\nR2 10 8 1k\n.ends\n";

#[test]
fn a_part_gets_the_model_of_its_maker_and_loses_it_again() {
    let folder = Folder(std::env::temp_dir().join(format!("ecad-cli-model-{}", std::process::id())));
    let (project, shop) = (folder.0.join("board"), folder.0.join("shop"));
    [&project, &shop].map(|f| std::fs::create_dir_all(f).unwrap());
    let (page, file) = (project.join("t.kicad_sch"), shop.join("nice.lib"));
    std::fs::write(&page, PAGE).unwrap();
    std::fs::write(&file, MODEL).unwrap();
    let file = file.to_string_lossy();
    // The helper in the file is not what is meant, and the fourth pin is not on the part.
    let (is_fine, said) = ecad(&["model", "U1", &file], &page);
    assert!(!is_fine && said.contains("NICE33 of 2 models") && said.contains("7 (output): 3 VOUT"), "{said}");
    assert!(said.contains("8 (ground): 2 GND") && said.contains("9 (input voltage)") && said.contains("--pins"), "{said}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), PAGE);
    let (is_fine, said) = ecad(&["model", "U1", &file, "--pins", "1=9,-=10"], &page);
    assert!(is_fine && project.join("models/nice.lib").exists(), "{said}");
    let (_, said) = ecad(&["simulate", "--run", ".op"], &page);
    assert!(said.lines().any(|l| l.starts_with("V(OUT)") && l.contains("3.3 V")), "{said}");
    let (is_fine, _) = ecad(&["model", "U1", "--usual"], &page);
    assert!(is_fine && !std::fs::read_to_string(&page).unwrap().contains("Sim."));
    // What can't be used is said in plain words.
    std::fs::write(shop.join("locked.lib"), "* made by\n$CDNENCSTART\n12ab\n").unwrap();
    let (is_fine, said) = ecad(&["model", "U1", &shop.join("locked.lib").to_string_lossy()], &page);
    assert!(!is_fine && said.contains("locked by its maker"), "{said}");
}
