//! The files with models that a design names, and what is in them.

use ecad_say::word;
use crate::shelf::{Files, find};
use crate::text;
use ecad_import::{Level, Report};
use std::collections::{BTreeMap, HashMap};

/// What became of a file with models.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// It is in the project now, under this name.
    Here(String),
    /// It stays where LTspice has it.
    There(String),
    Missing,
}

#[derive(Default)]
pub struct Libraries {
    /// Files for the folder of the project.
    pub files: Vec<(String, Vec<u8>)>,
    places: HashMap<String, Place>,
    /// Models and subcircuits by their names in small letters, with the kind of the model.
    pub models: BTreeMap<String, String>,
    /// Those of LTspice's own list of parts, with the file they are in.
    standard: Option<HashMap<String, (String, String)>>,
}

fn without_quotes(s: &str) -> &str {
    s.trim().trim_matches(['"', '\''])
}

/// The path in a command such as `.lib "a file.lib" typical`, and what follows.
pub fn path_of(rest: &str) -> (&str, &str) {
    let rest = rest.trim();
    if let Some(q) = rest.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(end) = rest[1..].find(q)
    {
        return (&rest[1..=end], rest[end + 2..].trim());
    }
    // LTspice takes a path with spaces as it is.
    let lower = rest.to_lowercase();
    let ends = [".lib", ".sub", ".mod", ".cir", ".inc", ".txt", ".sp", ".spi", ".ckt", ".mdl", ".model", ".bjt", ".mos", ".dio", ".jft", ".net"];
    let end = ends.iter().filter_map(|e| {
        let at = lower.find(e)? + e.len();
        lower[at..].chars().next().is_none_or(char::is_whitespace).then_some(at)
    });
    let end = end.min().filter(|e| rest.is_char_boundary(*e));
    let end = end.unwrap_or_else(|| rest.find(char::is_whitespace).unwrap_or(rest.len()));
    (without_quotes(&rest[..end]), rest[end..].trim())
}

/// Whether a line is a command with this name, and what follows it.
pub fn command<'a>(line: &'a str, names: &[&str]) -> Option<&'a str> {
    let line = line.trim_start().strip_prefix('.')?;
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    names.iter().any(|n| line[..end].eq_ignore_ascii_case(n)).then(|| line[end..].trim())
}

pub const INCLUDES: [&str; 3] = ["lib", "inc", "include"];

fn is_secret(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(200)]).to_lowercase();
    head.contains("encrypted file") || data.iter().take(2000).filter(|b| **b < 9).count() > 8 && !data.starts_with(&[0xff, 0xfe]) && data.get(1) != Some(&0)
}

impl Libraries {
    /// Reads the models in a text.
    pub fn learn(&mut self, content: &str) {
        let mut level = 0;
        for line in content.lines() {
            if let Some(rest) = command(line, &["model"]) {
                let mut words = rest.split([' ', '\t', '(']).filter(|w| !w.is_empty());
                if let Some(name) = words.next().filter(|_| level == 0) {
                    let kind = words.next().unwrap_or("").to_lowercase();
                    self.models.insert(name.to_lowercase(), kind);
                }
            } else if let Some(rest) = command(line, &["subckt"]) {
                if let Some(name) = rest.split_whitespace().next().filter(|_| level == 0) {
                    self.models.insert(name.to_lowercase(), "subckt".to_owned());
                }
                level += 1;
            } else if command(line, &["ends"]).is_some() {
                level = (level - 1).max(0);
            }
        }
    }

    /// Finds a file with models, and brings it along if it is one of the user.
    pub fn bring(&mut self, path: &str, files: &Files, report: &mut Report) -> Place {
        let key = path.replace('\\', "/").to_lowercase();
        if let Some(place) = self.places.get(&key) {
            return place.clone();
        }
        // One that names itself ends here.
        self.places.insert(key.clone(), Place::Missing);
        let place = self.search(path, files, report);
        self.places.insert(key, place.clone());
        place
    }

    fn search(&mut self, path: &str, files: &Files, report: &mut Report) -> Place {
        let path = path.replace('\\', "/");
        let base = path.rsplit('/').next().unwrap_or(&path).to_owned();
        if let Some(data) = (files.beside)(&path).or_else(|| (files.beside)(&base)) {
            if is_secret(&data) {
                let text = word!("Models that LTspice keeps encrypted, so only LTspice can use them");
                report.item(Level::Lost, text, base);
                return Place::Missing;
            }
            let content = self.with_own(&text::read(&data), files, report);
            self.learn(&content);
            let taken = |n: &str| self.files.iter().any(|f| f.0.eq_ignore_ascii_case(n));
            let name = std::iter::once(base.clone()).chain((2..).map(|i| format!("{i}-{base}"))).find(|n| !taken(n)).unwrap_or(base);
            self.files.push((name.clone(), content.into_bytes()));
            return Place::Here(name);
        }
        let below = |home: &std::path::PathBuf| ["sub", "cmp"].iter().find_map(|f| find(&home.join(f), &base));
        let Some(found) = files.homes.iter().find_map(below) else { return Place::Missing };
        let Ok(data) = std::fs::read(&found) else { return Place::Missing };
        if is_secret(&data) {
            let text = word!("Models that LTspice keeps encrypted, so only LTspice can use them");
            report.item(Level::Lost, text, base);
            return Place::Missing;
        }
        self.learn(&text::read(&data));
        Place::There(found.to_string_lossy().replace('\\', "/"))
    }

    /// The same text with the files that it names brought along, too.
    fn with_own(&mut self, content: &str, files: &Files, report: &mut Report) -> String {
        let lines = content.lines().map(|line| match command(line, &INCLUDES) {
            Some(rest) => self.include(rest, files, report).unwrap_or_else(|| line.to_owned()),
            None => line.to_owned(),
        });
        lines.collect::<Vec<_>>().join("\n") + "\n"
    }

    /// The command for a file under its new name. `None` if it is nowhere.
    pub fn include(&mut self, rest: &str, files: &Files, report: &mut Report) -> Option<String> {
        let (path, section) = path_of(rest);
        let name = match self.bring(path, files, report) {
            Place::Here(name) | Place::There(name) => name,
            Place::Missing => return None,
        };
        Some(match section {
            "" => format!(".include \"{name}\""),
            section => format!(".lib \"{name}\" {section}"),
        })
    }

    /// The file of LTspice's list of parts that has a model, and the kind of it.
    pub fn standard(&mut self, name: &str, files: &Files) -> Option<(String, String)> {
        let all = self.standard.get_or_insert_with(|| {
            let mut all = HashMap::new();
            for home in &files.homes {
                for file in ["standard.dio", "standard.bjt", "standard.mos", "standard.jft"] {
                    let Some(path) = find(&home.join("cmp"), file) else { continue };
                    let Ok(data) = std::fs::read(&path) else { continue };
                    let mut own = Libraries::default();
                    own.learn(&text::read(&data));
                    for (name, kind) in own.models {
                        all.entry(name).or_insert((path.to_string_lossy().replace('\\', "/"), kind));
                    }
                }
            }
            all
        });
        all.get(&name.to_lowercase()).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(path_of(r#""a b.lib" typ"#), ("a b.lib", "typ"));
        assert_eq!(path_of(r"C:\My models\x.sub"), (r"C:\My models\x.sub", ""));
        assert_eq!(path_of("x.library"), ("x.library", ""));
        assert_eq!(path_of("x.lib fast"), ("x.lib", "fast"));
        assert_eq!(path_of("standard.mos"), ("standard.mos", ""));
        assert_eq!(command(".MODEL a D", &["model"]), Some("a D"));
        assert_eq!(command("model a D", &["model"]), None);
    }

    #[test]
    fn names_of_models() {
        let mut all = Libraries::default();
        all.learn(".model A NPN(bf=1)\n.subckt B 1 2\n.model inner D\n.ends\n.model C VDMOS(x=1)\n");
        let found: Vec<_> = all.models.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(found, [("a", "npn"), ("b", "subckt"), ("c", "vdmos")]);
    }
}
