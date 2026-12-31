//! What someone decided about findings. The project file keeps it: as KiCad does where KiCad knows
//! the kind, and else under a name of our own, where KiCad leaves it alone.

use crate::checks::{Finding, Kind, renamed};
use crate::document::Document;
use ecad_board::Board;
use ecad_drc::Decisions;
use ecad_erc::{Settings, Severity};
use ecad_schematic::Design;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

const PLACE: &str = "ecad";

/// All decisions about one half of a project.
pub enum Verdicts<'a> {
    Pages(&'a Design, Settings, Decided),
    Board(&'a Board, Box<Decisions>, Decided),
}

impl Verdicts<'_> {
    /// Reads them again, as KiCad may have changed them.
    pub fn of(doc: &Document) -> Verdicts<'_> {
        match &doc.pages {
            Some(p) => Verdicts::Pages(&p.design, Settings::of(&p.design), Decided::of(&p.design)),
            None => Verdicts::Board(&doc.board, Box::new(Decisions::of(&doc.board)), Decided::at(&doc.board)),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        match self {
            Verdicts::Pages(design, settings, decided) => {
                settings.save(design).and_then(|()| decided.save())
            }
            Verdicts::Board(board, decisions, decided) => decisions.save(board).and_then(|()| decided.save()),
        }
    }

    /// One finding is fine, or not after all.
    pub fn set_fine(&mut self, f: Finding, is_fine: bool) {
        match (self, f.kind) {
            (Verdicts::Pages(design, settings, _), Kind::Page(k)) => match is_fine {
                true => settings.exclude(design, &renamed(f, k), ""),
                false => settings.include(design, &renamed(f, k)),
            },
            (Verdicts::Pages(_, _, decided) | Verdicts::Board(_, _, decided), Kind::Join(_) | Kind::Solder(_)) => {
                decided.set_fine(&f, is_fine);
            }
            (Verdicts::Board(_, decisions, _), Kind::Board(k)) => match is_fine {
                true => decisions.exclude(&renamed(f, k), ""),
                false => decisions.include(&renamed(f, k)),
            },
            _ => {}
        }
    }

    /// Nobody wants to hear of a kind here, or they do again.
    pub fn set_hidden(&mut self, kind: Kind, is_hidden: bool) {
        let how_bad = |usual| if is_hidden { Severity::Ignore } else { usual };
        match (self, kind) {
            (Verdicts::Pages(_, settings, _), Kind::Page(k)) => {
                settings.set_severity(k, how_bad(Settings::default().severity(k)));
            }
            (Verdicts::Pages(_, _, decided) | Verdicts::Board(_, _, decided), Kind::Join(_) | Kind::Solder(_)) => {
                decided.set_hidden(kind, is_hidden);
            }
            (Verdicts::Board(_, decisions, _), Kind::Board(k)) => {
                decisions.set_severity(k, how_bad(ecad_drc::usual(k)));
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct Decided {
    /// The page or board beside which the project file lies.
    page: PathBuf,
    /// Single findings that are fine.
    fine: BTreeSet<String>,
    hidden: BTreeSet<String>,
    is_changed: bool,
}

/// How the file calls a kind that KiCad doesn't know.
fn key(kind: Kind) -> &'static str {
    match kind {
        Kind::Join(k) => k.key(),
        Kind::Solder(k) => k.key(),
        _ => "",
    }
}

/// The same for as long as the pins or the part that a finding is about stay the same.
fn name(finding: &Finding) -> String {
    let mut out = key(finding.kind).to_owned();
    for item in &finding.items {
        let pin = item.name.split_once(" pin ").map_or("", |(_, pin)| pin);
        out += &format!("|{} {pin}", item.uuid);
    }
    out
}

impl Decided {
    pub fn of(design: &Design) -> Decided {
        design.pages.first().map_or_else(Decided::default, |p| Decided::beside(&p.0))
    }

    pub fn at(board: &Board) -> Decided {
        Decided::beside(&board.path)
    }

    fn beside(page: &Path) -> Decided {
        let own = Decided { page: page.to_owned(), ..Decided::default() };
        if page.as_os_str().is_empty() {
            return own;
        }
        let text = std::fs::read(page.with_extension("kicad_pro")).ok();
        let json: Option<Value> = text.and_then(|t| serde_json::from_slice(&t).ok());
        let Some(json) = json else { return own };
        let all = |key: &str| {
            let list = json[PLACE]["checks"][key].as_array().into_iter().flatten();
            list.filter_map(|v| Some(v.as_str()?.to_owned())).collect()
        };
        Decided { fine: all("fine"), hidden: all("hidden"), ..own }
    }

    pub fn save(&self) -> io::Result<()> {
        if self.page.as_os_str().is_empty() || !self.is_changed {
            return Ok(());
        }
        let file = self.page.with_extension("kicad_pro");
        let mut json: Value = match std::fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                json!({ "meta": { "filename": name, "version": 3 } })
            }
            Err(e) => return Err(e),
        };
        if !json.is_object() || json.get(PLACE).is_some_and(|p| !p.is_object()) {
            return Err(io::Error::other("it is not a project file"));
        }
        json[PLACE]["checks"] = json!({ "fine": self.fine, "hidden": self.hidden });
        // Never leaves half a file behind.
        let beside = file.with_extension("kicad_pro.new");
        std::fs::write(&beside, format!("{json:#}\n"))?;
        std::fs::rename(beside, file)
    }

    /// Puts a finding to those that are open or to those that are fine, or nowhere if its kind is hidden.
    pub fn sort(&self, f: Finding, open: &mut Vec<Finding>, fine: &mut Vec<Finding>) {
        if self.hidden.contains(key(f.kind)) {
            return;
        }
        if self.fine.contains(&name(&f)) { fine.push(f) } else { open.push(f) }
    }

    /// Those of these kinds that nobody wants to hear of here.
    pub fn hidden(&self, of: impl IntoIterator<Item = Kind>) -> Vec<Kind> {
        of.into_iter().filter(|k| self.hidden.contains(key(*k))).collect()
    }

    pub fn set_fine(&mut self, finding: &Finding, is_fine: bool) {
        self.is_changed = true;
        let name = name(finding);
        if is_fine { self.fine.insert(name) } else { self.fine.remove(&name) };
    }

    pub fn set_hidden(&mut self, kind: Kind, is_hidden: bool) {
        self.is_changed = true;
        let key = key(kind);
        if is_hidden { self.hidden.insert(key.to_owned()) } else { self.hidden.remove(key) };
    }
}
