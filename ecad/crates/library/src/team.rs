//! Libraries that this computer shares with others. Here is only where their copies lie; `ecad-team` does the rest.

use std::path::{Path, PathBuf};

/// In the folder with the own parts. Each folder in it is the copy of one shared library.
pub const TEAMS: &str = "teams";

/// The copy of a shared library.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shared {
    pub folder: PathBuf,
    /// The same on all computers that share it.
    pub id: String,
    pub name: String,
    /// The place that all share. Empty if it is no folder.
    pub place: PathBuf,
}

/// The copies on this computer, by the names of their folders.
pub fn teams(own: &Path) -> Vec<Shared> {
    let Ok(all) = std::fs::read_dir(own.join(TEAMS)) else { return Vec::new() };
    let one = |folder: PathBuf| {
        let card = std::fs::read(folder.join("falkonda").join("library.json")).ok()?;
        let card: serde_json::Value = serde_json::from_slice(&card).ok()?;
        let text = |name: &str| card[name].as_str().filter(|t| !t.is_empty()).map(str::to_owned);
        let here = std::fs::read(folder.join("here.json")).ok().and_then(|h| serde_json::from_slice::<serde_json::Value>(&h).ok());
        let place = here.filter(|h| h["git"] != true).and_then(|h| h["address"].as_str().map(PathBuf::from));
        Some(Shared { id: text("id")?, name: text("name")?, place: place.unwrap_or_default(), folder })
    };
    let mut all: Vec<Shared> = all.filter_map(|f| one(f.ok()?.path())).collect();
    all.sort_by(|a, b| a.folder.cmp(&b.folder));
    all
}
