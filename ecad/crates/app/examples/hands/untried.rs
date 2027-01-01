//! What was never pressed yet, by the names in the code.

use crate::Failure;
use ecad_app::app::Command;
use ecad_app::ui::id;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::ExitCode;

const FILE: &str = "used.txt";

pub fn read(folder: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(folder.join(FILE)).unwrap_or_default().lines().map(str::to_owned).collect()
}

pub fn write(folder: &Path, used: &BTreeSet<String>) -> std::io::Result<()> {
    std::fs::write(folder.join(FILE), used.iter().map(|u| format!("{u}\n")).collect::<String>())
}

/// The words in quotes right behind these calls. Names that are put together while the app runs are not found.
fn names(text: &str) -> BTreeSet<String> {
    let calls = ["button(", "check(", "slider(", "main_button(", "side_button(", "icon_button("];
    let mut all = BTreeSet::new();
    for call in calls {
        for part in text.split(call).skip(1) {
            let quoted = part.trim_start().strip_prefix('"').and_then(|p| p.split('"').next());
            all.extend(quoted.map(str::to_owned));
        }
    }
    all
}

pub fn list(folder: &Path) -> Result<ExitCode, Failure> {
    let used = read(folder);
    let is_used = |n: &str| [id(n), id(("main", n)), id(("check", n)), id(("start line", n))].iter().any(|i| used.contains(&i.to_string()));
    let missing: Vec<String> = Command::ALL.iter().map(|c| format!("{c:?}")).filter(|c| !used.contains(c)).collect();
    println!("{} of {} commands never used: {}", missing.len(), Command::ALL.len(), missing.join(", "));
    let mut files: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let names = names(&std::fs::read_to_string(&path)?);
        let left: Vec<String> = names.iter().filter(|n| !is_used(n)).cloned().collect();
        let file = path.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        files.insert(file, (names.len(), left));
    }
    let (all, left) = files.values().fold((0, 0), |s, f| (s.0 + f.0, s.1 + f.1.len()));
    println!("{left} of {all} named buttons never pressed:");
    for (file, (n, left)) in files.iter().filter(|f| !f.1.1.is_empty()) {
        println!("  {file} ({} of {n}): {}", left.len(), left.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}
