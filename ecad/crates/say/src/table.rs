//! Keeps the files of the languages: every text of the source in each, in the order of the source.

use crate::language::{By, Language, What, join, lines};
use crate::source::{self, Told};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;

/// The texts of some folders, each once, with the file where it stands first.
pub fn gather(folders: &[&Path]) -> Result<Vec<(String, Told)>, String> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for folder in folders {
        for path in source::files(folder).into_iter().chain(source::lessons(folder)) {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let is_lesson = path.extension().is_some_and(|e| e == "md");
            let found = if is_lesson {
                source::read_lesson(&text)
            } else {
                source::look(&text).map_err(|e| format!("{}: {e}", path.display()))?.told
            };
            let place = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            for mut told in found {
                // The room around a text is no matter of a translation.
                told.key = told.key.trim().to_owned();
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

/// Letters without their marks and without capitals, so that "Blätter" has "Blatt" in it.
fn folded(text: &str) -> String {
    let bare = |c: char| match c {
        'ä' | 'á' | 'à' | 'â' | 'ã' => 'a',
        'ö' | 'ó' | 'ô' | 'õ' => 'o',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'î' | 'ï' => 'i',
        c => c,
    };
    text.to_lowercase().chars().map(bare).collect()
}

/// Whether a translation uses a word of the list, with whatever ending.
fn uses(text: &str, term: &str) -> bool {
    let text = folded(text);
    folded(term).split_whitespace().all(|word| {
        let bare = ["es", "er", "en", "em", "e", "s"].iter().find_map(|e| word.strip_suffix(e).filter(|w| w.chars().count() >= 4 && w.is_ascii()));
        text.contains(bare.unwrap_or(word))
    })
}

/// The headings of the lists whose words count anywhere in a text about boards.
pub const OF_BOARDS: [&str; 2] = ["A board and its parts", "Tools for boards"];

/// Where translations say something else than the checked list of words, as "text: word". `terms` has the form of a language. Its
/// words under the headings of `anywhere` count wherever they stand in a text; the others, such as "Move", mean many things and count
/// only where they are the whole text. A line `Word: text` in `except` allows one.
pub fn off_the_list(terms: &str, anywhere: &[&str], except: &str, file: &str) -> Vec<String> {
    let mut known: Vec<(String, String, bool)> = Vec::new();
    // A word with a meaning, "Slot @board", counts where a text is marked with the same one.
    let mut meant: HashMap<(String, String), String> = HashMap::new();
    let mut counts = false;
    let heads: Vec<(usize, &str)> = terms.lines().enumerate().filter_map(|(i, l)| Some((i + 1, l.strip_prefix("# ")?))).collect();
    for line in lines(terms) {
        if let Some((_, head)) = heads.iter().rfind(|h| h.0 < line.at) {
            counts = anywhere.contains(head);
        }
        if let What::Text((key, sense), _, text) = line.what {
            if !sense.is_empty() {
                meant.insert((key.to_lowercase(), sense.clone()), text.to_owned());
                continue;
            }
            known.push((key.to_lowercase(), text.to_owned(), counts));
        }
    }
    // "Copper zone" before "Copper".
    known.sort_by_key(|k| std::cmp::Reverse(k.0.len()));
    let except: HashSet<&str> = except.lines().map(str::trim).collect();
    let mut off = Vec::new();
    for line in lines(file) {
        let What::Text((key, sense), _, text) = line.what else { continue };
        let whole = key.to_lowercase();
        if !sense.is_empty() {
            if let Some(ours) = meant.get(&(whole, sense.clone())).filter(|o| !uses(text, o)) {
                off.push(format!("{key} @{sense}\n    {text}   (the list says {ours})"));
            }
            continue;
        }
        let mut left = format!(" {} ", bare(&whole).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>());
        for (english, ours, counts) in &known {
            let mut is_there = whole == *english;
            if *counts {
                for form in [format!(" {english} "), format!(" {english}s ")] {
                    is_there |= left.contains(&form);
                    left = left.replace(&form, " | ");
                }
            }
            if is_there && !uses(text, ours) && !except.contains(format!("{english}: {key}").as_str()) {
                off.push(format!("{english}: {key}\n    {text}   (the list says {ours})"));
            }
        }
    }
    off
}

/// A text without its values and without what it quotes from files and commands.
fn bare(text: &str) -> String {
    let mut closes = None;
    text.chars()
        .filter(|&c| match closes {
            Some(end) if c == end => {
                closes = None;
                false
            }
            Some(_) => false,
            None => {
                closes = match c {
                    '{' => Some('}'),
                    '`' => Some('`'),
                    _ => None,
                };
                closes.is_none()
            }
        })
        .collect()
}

/// Whether a line says how a text is translated: `= `, `~ ` or `?`.
fn is_answer(line: &str) -> bool {
    line == "?" || line.starts_with("= ") || line.starts_with("~ ")
}

/// The texts of a file that have no translation yet, each with its number in the file and under the page it is from.
pub fn listed(file: &str, numbers: std::ops::RangeInclusive<usize>) -> String {
    let (mut out, mut place, mut key, mut number) = (String::new(), None, "", 0);
    for line in file.lines() {
        if let Some(at) = line.strip_prefix("# ---- ") {
            place = Some(at);
        } else if is_answer(line) {
            number += 1;
            if line == "?" && numbers.contains(&number) {
                if let Some(at) = place.take() {
                    let _ = writeln!(out, "# {at}");
                }
                let _ = writeln!(out, "{number} {key}");
            }
        } else if !line.is_empty() {
            key = line;
        }
    }
    out
}

/// The file with the translations of `by`, whose lines are `12 Datei` and, for the one before, `+ search, words`. They count as
/// those of a machine, and never take the place of one that a person wrote. And what is wrong with them.
pub fn filled(file: &str, by: &str) -> (String, Vec<String>) {
    let mut new: BTreeMap<usize, (String, Option<&str>)> = BTreeMap::new();
    let (mut last, mut faults) = (0, Vec::new());
    for line in by.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("# ")) {
        if line.starts_with("+ ") {
            if let Some(n) = new.get_mut(&last) {
                n.1 = Some(line);
            }
            continue;
        }
        match line.split_once(' ').and_then(|(n, text)| Some((n.parse().ok()?, text))) {
            Some((n, text)) => {
                last = n;
                if new.insert(n, (text.to_owned(), None)).is_some() {
                    faults.push(format!("{n} is there twice"));
                }
            }
            None => faults.push(format!("no number: {line}")),
        }
    }
    let (mut out, mut number, mut skips) = (String::new(), 0, false);
    for line in file.lines() {
        if std::mem::take(&mut skips) && line.starts_with("+ ") {
            continue;
        }
        let mut line = line.to_owned();
        if is_answer(&line) {
            number += 1;
            if let Some((text, words)) = new.remove(&number) {
                if line.starts_with("= ") {
                    faults.push(format!("{number} was written by a person: {line}"));
                } else {
                    line = if text == "?" { text } else { format!("~ {text}") };
                    if let Some(words) = words {
                        line = format!("{line}\n{words}");
                        skips = true;
                    }
                }
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    faults.extend(new.keys().map(|n| format!("there is no text {n}")));
    faults.extend(Language::read("", &out).1.iter().map(ToString::to_string));
    (out, faults)
}
