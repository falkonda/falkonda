//! Remarks and the list of a review from the command line.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ecad(command: &str, file: &Path, words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).arg(command).arg(file).args(words).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

fn folder(name: &str) -> (Folder, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ecad-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("blinker.kicad_pcb");
    std::fs::write(&file, include_str!("../../app/courses/blinker.kicad_pcb")).unwrap();
    (Folder(dir), file)
}

#[test]
fn a_remark_is_made_answered_and_done() {
    let (dir, file) = folder("remarks");
    assert!(ecad("remarks", &file, &[]).1.contains("There are no remarks"));
    let before = std::fs::read(&file).unwrap();
    let (ok, says) = ecad("remarks", &file, &["add", "Is this the right chip?", "--at", "u1", "--by", "Ann"]);
    assert!(ok && says.contains("remark 1 is kept"), "{says}");
    assert!(ecad("remarks", &file, &["add", "Room for a label", "--at", "10,20", "--back", "--by", "Ben"]).0);
    assert!(ecad("remarks", &file, &["answer", "1", "Yes", "--by", "Ben"]).0);
    let (ok, says) = ecad("remarks", &file.with_extension("kicad_pro"), &["--open"]);
    assert!(!ok && says.contains("2 open, 0 done") && says.contains("at U1 on the front, Ann"), "{says}");
    assert!(says.contains("> Yes  (Ben") && says.contains("on the back at 10 20"), "{says}");
    assert!(ecad("remarks", &file, &["done", "1"]).0 && ecad("remarks", &file, &["remove", "2"]).0);
    let (ok, says) = ecad("remarks", &file, &["--open"]);
    assert!(ok && says.contains("0 open, 1 done"), "{says}");
    // What makes no sense is told, and nothing is written.
    let kept = std::fs::read(dir.0.join("blinker.remarks")).unwrap();
    for words in [&["add", "x", "--at", "U99"][..], &["done", "7"], &["add", " "], &["add", "x", "--page", "a"], &["what"]] {
        assert!(!ecad("remarks", &file, words).0, "{words:?}");
    }
    assert_eq!(std::fs::read(dir.0.join("blinker.remarks")).unwrap(), kept);
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn a_review_is_ticked_point_by_point() {
    let (_dir, file) = folder("review");
    let (ok, says) = ecad("review", &file, &[]);
    assert!(!ok && says.contains("0 of 18 looked at") && says.contains("Schematic") && says.contains("Board"), "{says}");
    // There is no schematic that could be right.
    assert!(!ecad("review", &file, &["ok", "1"]).0);
    let numbers = |r: std::ops::RangeInclusive<u32>| r.map(|n| n.to_string()).collect::<Vec<_>>();
    let (a, b) = (numbers(1..=8), numbers(9..=17));
    assert!(ecad("review", &file, &[&["skip"][..], &a.iter().map(String::as_str).collect::<Vec<_>>()].concat()).0);
    assert!(ecad("review", &file, &[&["ok"][..], &b.iter().map(String::as_str).collect::<Vec<_>>()].concat()).0);
    let (_, says) = ecad("review", &file, &["wrong", "18", "nobody asked yet", "--by", "Ann"]);
    assert!(says.contains("17 of 18") && says.contains("wrong: nobody asked yet  (Ann"), "{says}");
    assert!(ecad("review", &file, &["skip", "18"]).0 && ecad("review", &file, &[]).0);
    // Another width of a track makes only some points old.
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.find("(segment").unwrap();
    let at = at + text[at..].find("(width ").unwrap() + 7;
    std::fs::write(&file, format!("{}0.777{}", &text[..at], &text[at + text[at..].find(')').unwrap()..])).unwrap();
    let (ok, says) = ecad("review", &file, &[]);
    assert!(!ok && says.contains("look again") && says.contains("[x] Size, corners"), "{says}");
}
