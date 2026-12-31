#![allow(dead_code)]
//! People with a computer each, and a place that they share.

use ecad_team::{Report, Team};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Room(pub PathBuf);

impl Room {
    pub fn new(name: &str) -> Room {
        let folder = std::env::temp_dir().join(format!("ecad-team-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Room(folder)
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A git server is only a folder here, but all else is as with a real one.
    pub fn server(&self) -> String {
        let folder = self.0.join("server.git");
        let done = Command::new("git").args(["init", "-q", "--bare", "-b", "main"]).arg(&folder).status().unwrap();
        assert!(done.success());
        folder.to_string_lossy().into_owned()
    }

    pub fn join(&self, who: &str, address: &str) -> Team {
        Team::join(&self.folder(who), address, "Acme", who).unwrap().0
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Pins with their numbers, names and heights.
pub fn symbol(name: &str, value: &str, pins: &[(&str, &str, f64)]) -> String {
    let field = |n: &str, v: &str| format!("(property \"{n}\" \"{v}\" (at 0 0 0) (effects (font (size 1.27 1.27))))");
    let pin = |(number, own, y): &(&str, &str, f64)| {
        format!(
            "(pin passive line (at -7.62 {y} 0) (length 2.54) (name \"{own}\" (effects (font (size 1.27 1.27)))) \
             (number \"{number}\" (effects (font (size 1.27 1.27)))))"
        )
    };
    format!(
        "(kicad_symbol_lib (version 20251024) (generator \"test\") (symbol \"{name}\" (in_bom yes) (on_board yes) {} {} {} {} \
         (symbol \"{name}_0_1\" (rectangle (start -5.08 10.16) (end 5.08 -10.16) (stroke (width 0) (type default)) (fill (type none)))) \
         (symbol \"{name}_1_1\" {})))",
        field("Reference", "U"),
        field("Value", value),
        field("Footprint", ""),
        field("Datasheet", ""),
        pins.iter().map(pin).collect::<String>()
    )
}

pub fn footprint(name: &str, pads: &[(&str, f64, f64)]) -> String {
    let pad = |(number, x, size): &(&str, f64, f64)| {
        format!("(pad \"{number}\" smd rect (at {x} 0) (size {size} 1) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\"))")
    };
    format!(
        "(footprint \"{name}\" (version 20251028) (generator \"test\") (layer \"F.Cu\") \
         (property \"Reference\" \"REF**\" (at 0 -2 0) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.15)))) \
         (property \"Value\" \"{name}\" (at 0 2 0) (layer \"F.Fab\") (effects (font (size 1 1) (thickness 0.15)))) (attr smd) {})",
        pads.iter().map(pad).collect::<String>()
    )
}

/// As a person does it with KiCad in the copy: writes the file.
pub fn write(folder: &Path, part: &str, text: &str) {
    let path = folder.join(part);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read(folder: &Path, part: &str) -> String {
    std::fs::read_to_string(folder.join(part)).unwrap()
}

pub fn change(team: &Team, part: &str, from: &str, to: &str) {
    let text = read(team.folder(), part);
    assert!(text.contains(from), "{from} is not in {text}");
    write(team.folder(), part, &text.replacen(from, to, 1));
}

pub fn sync(team: &mut Team) -> Report {
    let report = team.sync().unwrap();
    assert_eq!(report.away, None);
    report
}
