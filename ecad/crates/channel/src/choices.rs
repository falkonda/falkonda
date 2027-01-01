//! What a person said about the signal models of chip makers, in a file beside the board: `BOARD.ecad_ibis`. It is JSON,
//! like the project files beside it. What this version does not know in it stays there.

use ecad_say::{Said, say};
use ecad_ibis::Corner;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What such files end in.
pub const ENDING: &str = "ecad_ibis";
const MARK: &str = "ecad_ibis";
const VERSION: u64 = 1;
/// Stands for a file that is there and not wanted.
const NONE: &str = "none";

/// Which model a part takes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Takes {
    /// Usual values, whatever files there are.
    Usual,
    /// The file, as its name without folders, and the chip in it. No chip means the one that fits best.
    From { file: String, component: String },
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choices {
    /// Files and folders besides those in the folder of the board, from that folder on, with `/` between folders.
    pub files: Vec<String>,
    /// By reference, such as `U1`.
    pub parts: BTreeMap<String, Takes>,
    /// The name of a model by reference and pad, such as `U1.A3`.
    pub pins: BTreeMap<String, String>,
    pub corner: Corner,
    rest: Map<String, Value>,
}

impl Choices {
    /// Beside the board.
    pub fn path(board: &Path) -> PathBuf {
        board.with_extension(ENDING)
    }

    /// Nothing is chosen where there is no such file.
    pub fn load(board: &Path) -> Result<Choices, Said> {
        let path = Choices::path(board);
        match std::fs::read_to_string(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Choices::default()),
            Err(e) => Err(say!("{}: {e}", path.display().to_string())),
            Ok(t) => Choices::parse(&t).map_err(|e| say!("{}: {e}", path.display().to_string())),
        }
    }

    pub fn parse(text: &str) -> Result<Choices, Said> {
        let not = || say!("this is no file about signal models");
        let Value::Object(mut all) = serde_json::from_str(text).map_err(|e| e.to_string())? else { return Err(not()) };
        match all.remove(MARK).and_then(|v| v.as_u64()) {
            None => return Err(not()),
            Some(v) if v > VERSION => return Err(say!("a newer Falkonda wrote this file")),
            Some(_) => {}
        }
        let mut out = Choices::default();
        // What can't be read stays as it was.
        let mut take = |key: &str, set: &mut dyn FnMut(&Value) -> Option<()>| {
            if all.get(key).and_then(&mut *set).is_some() {
                all.remove(key);
            }
        };
        take("files", &mut |v| {
            out.files = v.as_array()?.iter().map(|f| Some(f.as_str()?.to_owned())).collect::<Option<_>>()?;
            Some(())
        });
        take("chips_are", &mut |v| {
            out.corner = corner_of(v.as_str()?)?;
            Some(())
        });
        take("parts", &mut |v| {
            let one = |(part, v): (&String, &Value)| {
                if v.as_str() == Some(NONE) {
                    return Some((part.clone(), Takes::Usual));
                }
                let word = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
                let file = Some(word("file")).filter(|f| !f.is_empty())?;
                Some((part.clone(), Takes::From { file, component: word("chip") }))
            };
            out.parts = v.as_object()?.iter().map(one).collect::<Option<_>>()?;
            Some(())
        });
        take("pins", &mut |v| {
            let one = |(pin, m): (&String, &Value)| Some((pin.clone(), m.as_str()?.to_owned()));
            out.pins = v.as_object()?.iter().map(one).collect::<Option<_>>()?;
            Some(())
        });
        out.rest = all;
        Ok(out)
    }

    pub fn write(&self) -> String {
        let mut all = Map::new();
        all.insert(MARK.to_owned(), json!(VERSION));
        if !self.files.is_empty() {
            all.insert("files".to_owned(), json!(self.files));
        }
        if self.corner != Corner::default() {
            all.insert("chips_are".to_owned(), json!(word_of(self.corner)));
        }
        if !self.parts.is_empty() {
            let one = |t: &Takes| match t {
                Takes::Usual => json!(NONE),
                Takes::From { file, component } if component.is_empty() => json!({ "file": file }),
                Takes::From { file, component } => json!({ "file": file, "chip": component }),
            };
            all.insert("parts".to_owned(), self.parts.iter().map(|(p, t)| (p.clone(), one(t))).collect());
        }
        if !self.pins.is_empty() {
            all.insert("pins".to_owned(), json!(self.pins));
        }
        for (k, v) in &self.rest {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut text = serde_json::to_string_pretty(&Value::Object(all)).unwrap_or_default();
        text.push('\n');
        text
    }

    /// Writes it beside the board, all or nothing. A file that would say nothing goes away.
    pub fn save(&self, board: &Path) -> Result<(), Said> {
        let path = Choices::path(board);
        let said = |e: std::io::Error| say!("{}: {e}", path.display().to_string());
        if *self == Choices::default() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(said(e)),
                _ => Ok(()),
            };
        }
        let new = path.with_extension(format!("{ENDING}.new"));
        std::fs::write(&new, self.write()).map_err(said)?;
        std::fs::rename(&new, &path).map_err(said)
    }
}

/// `usual`, `slow` or `fast`.
pub fn corner_of(word: &str) -> Option<Corner> {
    Some(match word {
        "usual" => Corner::Typical,
        "slow" => Corner::Slow,
        "fast" => Corner::Fast,
        _ => return None,
    })
}

pub fn word_of(corner: Corner) -> &'static str {
    match corner {
        Corner::Typical => "usual",
        Corner::Slow => "slow",
        Corner::Fast => "fast",
    }
}

impl Choices {
    /// Gives a part a file, or one that is known already by its name. A file from elsewhere is only pointed to: from
    /// the folder of the board on, if it lies there.
    pub fn take(&mut self, board: &Path, part: &str, file: &str, component: &str) -> Result<(), Said> {
        let path = Path::new(file);
        let mut inner = file.to_owned();
        if path.is_file() {
            let opened = ecad_ibis::open(path).map_err(|e| say!("{file}: {e}"))?;
            let is_it = |f: &&ecad_ibis::File| component.is_empty() || f.components.iter().any(|c| c.name.eq_ignore_ascii_case(component));
            let first = opened.files.iter().find(is_it).ok_or_else(|| say!("{file}: there is no IBIS file with this chip in it"))?;
            inner.clone_from(&first.name);
            let home = board.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let real = |p: &Path| p.canonicalize().map_err(|e| say!("{}: {e}", p.display().to_string()));
            let (real, home) = (real(path)?, real(home)?);
            let said = real.strip_prefix(&home).unwrap_or(&real).to_string_lossy().replace('\\', "/");
            if !self.files.contains(&said) {
                self.files.push(said);
            }
        }
        self.parts.insert(part.to_owned(), Takes::From { file: inner, component: component.to_owned() });
        Ok(())
    }

    /// Forgets all that was said about a part.
    pub fn forget(&mut self, part: &str) {
        self.parts.remove(part);
        let begins = format!("{part}.");
        self.pins.retain(|p, _| !p.starts_with(&begins));
    }
}
