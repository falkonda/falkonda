//! The boards opened last, kept in a small text file.

use std::path::{Path, PathBuf};

/// Where the app keeps something of its own. Linux has a folder for each kind of thing, named by
/// a variable or else at a usual place.
pub(crate) fn own_file(name: &str, variable: &str, usual: &str) -> Option<PathBuf> {
    let dir = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        dir("APPDATA")?
    } else if cfg!(target_os = "macos") {
        dir("HOME")?.join("Library/Application Support")
    } else {
        dir(variable).or_else(|| Some(dir("HOME")?.join(usual)))?
    };
    Some(base.join("ecad").join(name))
}

/// How many are listed.
pub(crate) const MOST: usize = 8;

fn file() -> Option<PathBuf> {
    own_file("recent", "XDG_STATE_HOME", ".local/state")
}

/// Those that still exist, the newest first.
pub fn load() -> Vec<PathBuf> {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let mut all: Vec<PathBuf> = Vec::new();
    for path in text.lines().map(PathBuf::from).filter(|p| p.is_file()) {
        if !all.iter().any(|a| same_design(a, &path)) {
            all.push(path);
        }
    }
    all
}

/// Saves the list, with those that another window has opened meanwhile. Not being able to is no reason to bother anyone.
pub fn save(paths: &[PathBuf]) {
    let Some(file) = file() else { return };
    let lines = listed(paths, load());
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = ecad_save::write(file, lines.join("\n"));
}

/// Whether both are of one design: its schematic and its board are one thing to go on with.
pub(crate) fn same_design(a: &Path, b: &Path) -> bool {
    const HALVES: [&str; 3] = ["kicad_sch", "kicad_pcb", "kicad_pro"];
    let is_half = |p: &Path| p.extension().is_some_and(|e| HALVES.iter().any(|h| e == *h));
    a == b || is_half(a) && is_half(b) && a.with_extension("") == b.with_extension("")
}

/// Each design once. One named from the folder one is in is the same file.
fn listed(paths: &[PathBuf], others: Vec<PathBuf>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let whole = paths.iter().filter_map(|p| std::path::absolute(p).ok());
    for path in whole.chain(others).filter_map(|p| p.to_str().map(str::to_owned)) {
        if !lines.iter().any(|l| same_design(Path::new(l), Path::new(&path))) {
            lines.push(path);
        }
    }
    lines.truncate(MOST);
    lines
}

/// Takes one off the list. The file stays.
pub fn forget(path: &Path) {
    // The file has whole names.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let rest: Vec<String> =
        load().iter().filter(|p| !same_design(p, &path)).filter_map(|p| p.to_str().map(str::to_owned)).collect();
    if let Some(file) = file() {
        let _ = ecad_save::write(file, rest.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_listed_once_however_it_is_named() {
        let whole = std::path::absolute("lamp.kicad_pcb").unwrap();
        let other = std::path::absolute("radio.kicad_pcb").unwrap();
        let old = vec![whole.clone(), other.clone(), other.clone()];
        let lines = listed(&["lamp.kicad_pcb".into(), whole.clone()], old);
        assert_eq!(lines, [whole, other].map(|p| p.to_str().unwrap().to_owned()));
    }

    #[test]
    fn the_halves_of_a_design_are_one() {
        let [board, page, old, other] = ["/a/lamp.kicad_pcb", "/a/lamp.kicad_sch", "/a/lamp.brd", "/b/lamp.kicad_sch"].map(PathBuf::from);
        assert!(same_design(&board, &page) && same_design(&old, &old));
        assert!(!same_design(&board, &old) && !same_design(&page, &other));
        assert_eq!(listed(&[board], vec![page, other]), ["/a/lamp.kicad_pcb", "/b/lamp.kicad_sch"]);
    }
}
