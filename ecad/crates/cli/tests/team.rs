//! A part library that two people share, from the command line.

use ecad_board::Board;
use ecad_library::{Libraries, Places};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `ecad parts team` answers a person with this home: whether it went well, and all it says.
fn team(home: &Path, words: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ecad"));
    command.args(["parts", "team"]).args(words).current_dir(home);
    command.env("HOME", home).env("XDG_DATA_HOME", home).env("APPDATA", home);
    let out = command.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.success(), text(&out.stdout) + &text(&out.stderr))
}

#[track_caller]
fn good(home: &Path, words: &[&str], says: &str) -> String {
    let (ok, all) = team(home, words);
    assert!(ok && all.contains(says), "{words:?} says {all}");
    all
}

/// The file of a part in the copy of a person.
fn file(home: &Path, name: &str) -> PathBuf {
    let mut open = vec![home.to_owned()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            if entry.path().is_dir() {
                open.push(entry.path());
            } else if entry.file_name() == name {
                return entry.path();
            }
        }
    }
    panic!("{name} is not there");
}

fn change(path: &Path, old: &str, new: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(old), "{old} is not in {}", path.display());
    std::fs::write(path, text.replacen(old, new, 1)).unwrap();
}

#[test]
fn two_people_share_parts() {
    const PAD: &str = "Resistor_SMD:R_0603_1608Metric";
    const FILE: &str = "R_0603_1608Metric.kicad_mod";
    let all = Folder(std::env::temp_dir().join(format!("ecad-cli-team-{}", std::process::id())));
    let [anna, ben, place] = ["anna", "ben", "place"].map(|n| all.0.join(n));
    [&anna, &ben, &place].iter().for_each(|f| std::fs::create_dir_all(f).unwrap());
    let address = place.to_str().unwrap();
    let (ok, words) = team(&anna, &["sync"]);
    assert!(!ok && words.contains("ecad parts team join"), "{words}");
    good(&anna, &["join", address, "--name", "Lab", "--as", "Anna"], "joined Lab");
    good(&ben, &["join", address, "--as", "Ben"], "joined Lab");
    good(&anna, &["put", "Device:R", PAD], "new: Lab:R");
    good(&anna, &["put", "Device:R"], "is there already");
    good(&ben, &["sync"], "2 changes came");
    good(&ben, &["approve", "R", "--note", "Measured"], "approved: Lab:R");
    good(&anna, &["sync"], "Lab");
    good(&anna, &["parts", "lab:r"], "approved by Ben, less than a minute ago: Measured");

    // A board with the part, then the part changes in two places at once.
    let doc = Libraries::with(&Places { built_in: true, ..Places::default() }).footprint(PAD).unwrap().doc;
    let mut board = Board::parse(ecad_board::BLANK).unwrap();
    board.edit("Add", |e| e.add_footprint(&doc, "Lab:R_0603_1608Metric").map(|_| ())).unwrap();
    let design = ben.join("small.kicad_pcb");
    std::fs::write(&design, board.doc.write(ecad_sexpr::Style::Normal)).unwrap();
    good(&ben, &["newer", "small.kicad_pcb"], "nothing is newer");
    change(&file(&anna, FILE), "(size 0.875 0.95)", "(size 0.9 0.95)");
    change(&file(&ben, FILE), "Resistor, size 0603", "Our resistor, size 0603");
    good(&anna, &["sync"], "1 change went");
    good(&ben, &["sync"], "came");
    good(&anna, &["sync"], "came");
    let both = std::fs::read_to_string(file(&anna, FILE)).unwrap();
    assert!(both.contains("(size 0.9 0.95)") && both.contains("Our resistor, size 0603"), "one of them is lost");
    good(&anna, &["history", "R_0603_1608Metric"], "two changes put together");

    let (ok, words) = team(&ben, &["newer", "small.kicad_pcb"]);
    assert!(!ok && words.contains("0.9"), "{words}");
    let before = std::fs::read_to_string(&design).unwrap();
    assert!(!before.contains("0.9 0.95"), "looking changes nothing");
    good(&ben, &["newer", "small.kicad_pcb", "--write"], "R_0603_1608Metric");
    assert!(std::fs::read_to_string(&design).unwrap().contains("0.9 0.95"));
    good(&ben, &["newer", "small.kicad_pcb"], "nothing is newer");

    // The folder is away: everything goes on, and what is changed waits.
    let away = all.0.join("away");
    std::fs::rename(&place, &away).unwrap();
    good(&ben, &["approve", "R_0603_1608Metric"], "is away");
    good(&ben, &["newer", "small.kicad_pcb"], "nothing is newer");
    let (ok, words) = team(&ben, &["leave", "Lab"]);
    assert!(!ok && words.contains("--even-so"), "{words}");
    std::fs::rename(&away, &place).unwrap();
    good(&ben, &["sync"], "1 change went");
    good(&ben, &["remove", "R"], "brings it back");
    good(&anna, &["sync"], "taken out");
    good(&anna, &["history", "R"], "taken out by Ben");
    good(&anna, &["leave", "Lab"], "left Lab");
    good(&anna, &[], "no library is shared yet");
}
