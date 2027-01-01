//! Keeps the files of the languages: every text of the source in each, in the order of the source.

use crate::language::{By, Language, What, join, lines};
use crate::source::{self, Told};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;

/// The texts of some folders, each once, with the file where it stands first.
pub fn gather(folders: &[&Path]) -> Result<Vec<(String, Told)>, String> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for folder in folders {
        for path in source::files(folder) {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let found = source::look(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            let place = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            for told in found.told {
                if seen.insert((told.key.clone(), told.sense.clone())) {
                    all.push((place.clone(), told));
                }
            }
        }
    }
    Ok(all)
}

/// How far a language is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub missing: Vec<String>,
    /// No text of the source any more.
    pub old: Vec<String>,
    /// In the file more than once.
    pub double: Vec<String>,
    /// Lines that can't be used.
    pub faults: Vec<String>,
}

impl State {
    pub fn is_complete(&self) -> bool {
        *self == State::default()
    }
}

pub fn state(texts: &[(String, Told)], file: &str) -> State {
    let (language, faults) = Language::read("", file);
    let known: HashSet<(&str, &str)> = texts.iter().map(|t| (t.1.key.as_str(), t.1.sense.as_str())).collect();
    let is_there = |k: &str, s: &str| language.entry(k, s).is_some_and(|e| e.sense == s);
    let mut state = State { faults: faults.iter().map(|f| f.to_string()).collect(), ..State::default() };
    state.missing = texts.iter().filter(|t| !is_there(&t.1.key, &t.1.sense)).map(|t| join(&t.1.key, &t.1.sense)).collect();
    let mut seen = HashSet::new();
    for line in lines(file) {
        if let What::Key((k, s)) = line.what {
            if !known.contains(&(k.as_str(), s.as_str())) {
                state.old.push(join(&k, &s));
            }
            if !seen.insert((k.clone(), s.clone())) {
                state.double.push(join(&k, &s));
            }
        }
    }
    state
}

/// The file anew: its head, then every text of the source with its translation, or `?`. What the source no longer says goes.
/// What a person wrote above the first text stays.
pub fn renewed(texts: &[(String, Told)], file: &str) -> String {
    let (language, _) = Language::read("", file);
    // A translation that can't be used stays as it is, for the one who mends it.
    let mut given: HashMap<(String, String), (By, &str)> = HashMap::new();
    for line in lines(file) {
        if let What::Text(key, by, text) = line.what {
            given.insert(key, (by, text));
        }
    }
    let first = lines(file).find(|l| matches!(l.what, What::Key(_))).map_or(usize::MAX, |l| l.at);
    let head: Vec<&str> = file.lines().take(first.saturating_sub(1)).filter(|l| !l.starts_with("# ----")).collect();
    let mut out = head.join("\n").trim_end().to_owned();
    out.push('\n');
    let mut place = "";
    for (at, told) in texts {
        if at != place {
            place = at;
            let _ = write!(out, "\n# ---- {place}\n");
        }
        let _ = write!(out, "\n{}\n", join(&told.key, &told.sense));
        let _ = match given.get(&(told.key.clone(), told.sense.clone())) {
            Some((By::Person, text)) => writeln!(out, "= {text}"),
            Some((By::Machine, text)) => writeln!(out, "~ {text}"),
            None => writeln!(out, "?"),
        };
        let usual = language.usual(&told.key);
        if !usual.is_empty() {
            let _ = writeln!(out, "+ {}", usual.join(", "));
        }
    }
    out
}
