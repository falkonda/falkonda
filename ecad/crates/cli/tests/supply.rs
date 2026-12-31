//! `ecad supply`: a supply that swings is told, and `--calm` puts other parts in.

use std::path::Path;
use std::process::Command;

fn ecad(words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

#[test]
fn one_that_swings_is_calmed() {
    let dir = std::env::temp_dir().join(format!("ecad-cli-supply-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let top = dir.join("a.kicad_sch");
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    std::fs::write(&top, include_str!("../../blocks/tests/empty.kicad_sch")).unwrap();
    let at = top.to_str().unwrap();
    let (ok, words) = ecad(&["supply", at]);
    assert!(ok && words.contains("no switched supply found"), "{words}");
    let (ok, words) = ecad(&["block", at, "ready", "supply", "5 V to 1.2 V at 6 A", "--chip", "SGM61060"]);
    assert!(ok, "{words}");
    let (ok, words) = ecad(&["supply", at, "U1", "--in", "4.5-5.5", "--current", "6"]);
    assert!(ok && words.contains("Calm: it crosses at") && !words.contains("->"), "{words}");
    let page = dir.join("1.2 V supply.kicad_sch");
    let change = |page: &Path, from: &str, to: &str| {
        let text = std::fs::read_to_string(page).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(page, text.replace(from, to)).unwrap();
    };
    change(&page, "\"10.5k 1%\"", "\"120k 1%\"");
    change(&page, "\"4.7nF 50V X7R\"", "\"220pF\"");
    let (ok, words) = ecad(&["supply", at, "--in", "5"]);
    assert!(!ok && words.contains("swings") && words.contains("120k 1% -> 10.5k 1%"), "{words}");
    let (ok, words) = ecad(&["supply", at, "--in", "5", "--calm"]);
    assert!(ok && words.contains("saved"), "{words}");
    let (ok, words) = ecad(&["supply", at, "--in", "5", "--curve"]);
    assert!(ok && words.contains("Calm:") && words.contains("degrees left"), "{words}");
    std::fs::remove_dir_all(&dir).unwrap();
}
