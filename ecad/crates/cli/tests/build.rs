//! The page for soldering by hand: `ecad build`.

use std::process::Command;

fn ecad(words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

#[test]
fn a_page_lies_beside_the_board() {
    let folder = std::env::temp_dir().join(format!("ecad-build-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("light.kicad_pcb").to_string_lossy().into_owned();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/courses/light.kicad_pcb"), &file).unwrap();
    // The second time it writes over its own.
    for _ in 0..2 {
        let (is_fine, says) = ecad(&["build", &file]);
        assert!(is_fine && says.contains("parts to put on"), "{says}");
    }
    let page = folder.join("light soldering.html");
    assert!(std::fs::read_to_string(&page).unwrap().starts_with("<!DOCTYPE html>"));
    std::fs::write(&page, "of somebody else").unwrap();
    let (is_fine, says) = ecad(&["build", &file]);
    assert!(!is_fine && says.contains("somebody else"), "{says}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "of somebody else");
    std::fs::remove_file(&page).unwrap();
    for (words, why) in [(&["a.pdf"][..], ".html"), (&["--loud"], "unknown option"), (&["--variant", "Lite"], "no variant Lite")] {
        let (is_fine, says) = ecad(&[&["build", &file], words].concat());
        assert!(!is_fine && says.contains(why), "{words:?}: {says}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}
