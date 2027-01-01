//! A part library that several people share, through a folder that all can reach or a git repository. No server and no
//! account.
//!
//! Each person has a whole copy on their own computer, which designs take their parts from. [`Team::sync`] brings the copy
//! and the shared place together whenever that can be reached, and only then. So a place that is away stops nobody.
//!
//! What was done to a part is written down beside the parts in files that never change, see `ledger`. Two changes of the
//! same part are put together by its pins, pads and drawings with `ecad-merge`. Where both changed the same thing the later
//! one stays, the other one is kept, and both are told.
//!
//! ```no_run
//! use ecad_team::Team;
//! let own = ecad_library::own_folder().ok_or("no place for own parts")?;
//! let (mut team, _) = Team::join(&own, "/mnt/company/parts", "Acme", "Anna")?;
//! let done = team.sync()?;
//! done.brought.iter().for_each(|n| println!("{} by {}", n.id, n.who));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod acts;
mod git;
mod join;
mod ledger;
mod newer;
mod part;
mod sync;

pub use acts::{Placed, Put, Refused, Same};
pub use join::usual_name;
pub use ledger::{Change, Clash, Mark, Say, Way};
pub use newer::{Newer, News, of_board, of_design, take_in_board, take_in_design, teams_of};
pub use part::id as name_of;
pub use sync::{Brought, Report};

use ecad_say::{Said, say};
use ledger::{Known, Ledger, write};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};

/// Beside the copy: what only this computer has to know.
const HERE: &str = "here.json";
/// How each file was when it was last looked at, by side.
const SEEN: &str = "seen.json";

#[derive(Debug)]
pub enum Error {
    File(PathBuf, std::io::Error),
    /// Something that a person has to know, in a sentence.
    Told(Said),
}

impl Error {
    /// The same as it is written, for every language.
    pub fn said(&self) -> Said {
        match self {
            Error::File(path, e) => say!("{}: {}", path.display().to_string(), Said::of(e)),
            Error::Told(words) => words.clone(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.said().english())
    }
}

impl std::error::Error for Error {}

impl From<Said> for Error {
    fn from(words: Said) -> Error {
        Error::Told(words)
    }
}

pub(crate) fn failed(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    |e| Error::File(path.to_owned(), e)
}

/// Whether a file is still as it was: its length, its time in nanoseconds, and the version that it had.
type Seen = BTreeMap<String, (u64, u64, String)>;

/// A shared library, as this computer has it.
#[derive(Debug)]
pub struct Team {
    /// The copy, with the parts in it.
    folder: PathBuf,
    pub name: String,
    id: String,
    /// The folder or the git repository that all share.
    pub address: String,
    is_git: bool,
    /// Who works here, as others read it.
    pub who: String,
    /// When both were last brought together, in seconds since 1970.
    pub synced: Option<u64>,
    /// Why the shared place could not be reached the last time.
    pub away: Option<Said>,
    /// Changes that only this computer has.
    unsent: Vec<String>,
    /// Of the copy, and of the shared place.
    seen: [Seen; 2],
    known: Known,
    /// Only one program at a time changes the copy. Who only reads needs none.
    lock: Option<File>,
}

/// A part as the library has it now.
#[derive(Clone, Debug)]
pub struct PartNow {
    /// Names the part in all that [`Team`] can do.
    pub part: String,
    /// `Library:Name`.
    pub id: String,
    pub is_symbol: bool,
    /// What was done last.
    pub change: Change,
    pub approved: Option<Mark>,
    /// The last approval was for an older version.
    pub was_approved: bool,
    /// What two people changed in different ways, as long as nobody has looked at it.
    pub clashes: Vec<Clash>,
    pub versions: usize,
}

impl Team {
    /// The libraries that were joined on this computer, and what is wrong with others.
    pub fn all(own: &Path) -> (Vec<Team>, Vec<String>) {
        let (mut all, mut wrong) = (Vec::new(), Vec::new());
        for shared in ecad_library::team::teams(own) {
            match Team::open(&shared.folder) {
                Ok(team) => all.push(team),
                Err(e) => wrong.push(format!("{}: {e}", shared.name)),
            }
        }
        (all, wrong)
    }

    /// The library of this name.
    pub fn named(own: &Path, name: &str) -> Result<Team, Error> {
        let all = ecad_library::team::teams(own);
        let found = all.iter().find(|t| t.name == name).or_else(|| all.iter().find(|t| t.name.eq_ignore_ascii_case(name)));
        match found {
            Some(t) => Team::open(&t.folder),
            None => Err(say!("there is no shared library {name}").into()),
        }
    }

    /// Opens the copy in this folder. Waits while another program works on it.
    pub fn open(folder: &Path) -> Result<Team, Error> {
        let path = folder.join("lock");
        let lock = File::options().create(true).append(true).open(&path).map_err(failed(&path))?;
        lock.lock().map_err(failed(&path))?;
        Team::read(folder, Some(lock))
    }

    /// Opens the copy only to read it, without waiting for anybody. What changes something fails.
    pub fn peek(folder: &Path) -> Result<Team, Error> {
        Team::read(folder, None)
    }

    fn read(folder: &Path, lock: Option<File>) -> Result<Team, Error> {
        let card = Ledger::card(folder).map_err(failed(folder))?;
        let (id, name) = card.ok_or_else(|| Error::Told(say!("{} is no shared library", folder.display().to_string())))?;
        let read = |name: &str| std::fs::read(folder.join(name)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let (here, seen) = (read(HERE).unwrap_or_default(), read(SEEN).unwrap_or_default());
        let text = |name: &str| here[name].as_str().unwrap_or_default().to_owned();
        let side = |v: &Value| -> Seen {
            let one = |(k, v): (&String, &Value)| Some((k.clone(), (v[0].as_u64()?, v[1].as_u64()?, v[2].as_str()?.to_owned())));
            v.as_object().into_iter().flatten().filter_map(one).collect()
        };
        let ledger = Ledger::at(folder);
        Ok(Team {
            folder: folder.to_owned(),
            name,
            id,
            address: text("address"),
            is_git: here["git"] == true,
            who: text("who"),
            synced: here["synced"].as_u64(),
            away: here["away"].as_str().map(|w| Said::known(w.to_owned())),
            unsent: here["unsent"].as_array().into_iter().flatten().filter_map(|v| Some(v.as_str()?.to_owned())).collect(),
            seen: [side(&seen["here"]), side(&seen["there"])],
            known: Known::read(&ledger).map_err(failed(&ledger.root))?,
            lock,
        })
    }

    pub(crate) fn store_state(&self) -> Result<(), Error> {
        if self.lock.is_none() {
            return Err(say!("this library was only opened to be read").into());
        }
        let here = json!({
            "address": self.address, "git": self.is_git, "who": self.who, "synced": self.synced, "away": self.away.as_ref().map(Said::english),
            "unsent": self.unsent,
        });
        let side = |s: &Seen| s.iter().map(|(k, (len, time, v))| (k.clone(), json!([len, time, v]))).collect::<serde_json::Map<_, _>>();
        let seen = json!({ "here": side(&self.seen[0]), "there": side(&self.seen[1]) });
        for (name, all) in [(HERE, here), (SEEN, seen)] {
            let path = self.folder.join(name);
            write(&path, all.to_string().as_bytes()).map_err(failed(&path))?;
        }
        Ok(())
    }

    pub(crate) fn ledger(&self) -> Ledger {
        Ledger::at(&self.folder)
    }

    /// The copy on this computer. KiCad can read its libraries, too.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn is_git(&self) -> bool {
        self.is_git
    }

    /// How many changes others have not got yet.
    pub fn waiting(&self) -> usize {
        if self.unsent.is_empty() {
            return 0;
        }
        // One page can say something about many parts.
        let own: HashSet<&str> = self.unsent.iter().map(String::as_str).collect();
        let changes = self.known.parts.values().flat_map(|l| &l.changes).filter(|c| own.contains(&*c.id)).count();
        let marks = self.known.marks.iter().filter(|m| own.contains(&*m.id)).count();
        (changes + marks).max(1)
    }

    /// Changes the name that others read beside new changes.
    pub fn call_me(&mut self, who: &str) -> Result<(), Error> {
        who.trim().clone_into(&mut self.who);
        self.store_state()
    }

    /// All parts that are there now, by name.
    pub fn parts(&self) -> Vec<PartNow> {
        self.known.parts.keys().filter_map(|p| self.part(p)).collect()
    }

    /// One part as it is now. `None` if there is none, or it was taken out.
    pub fn part(&self, part: &str) -> Option<PartNow> {
        let line = self.known.parts.get(part)?;
        let change = line.now()?.clone();
        let version = change.version.as_deref()?;
        let approved = self.known.approval(part, version).cloned();
        let older = |c: &Change| c.version.as_deref().is_some_and(|v| self.known.approval(part, v).is_some());
        let clashes = if self.known.is_settled(part, version) { Vec::new() } else { change.clashes.clone() };
        Some(PartNow {
            part: part.to_owned(),
            id: part::id(part),
            is_symbol: part::split(part)?.is_symbol,
            was_approved: approved.is_none() && line.changes.iter().any(older),
            approved,
            clashes,
            versions: line.changes.iter().filter_map(|c| c.version.as_deref()).collect::<std::collections::HashSet<_>>().len(),
            change,
        })
    }

    /// Finds a part by what a person calls it: `LM358`, `Acme:LM358` or the file. The symbol comes before a footprint.
    pub fn find(&self, name: &str) -> Result<String, Error> {
        let parts = self.parts();
        let is_it = |p: &&PartNow| p.part == name || p.id == name || p.id.split_once(':').is_some_and(|(_, own)| own == name);
        let mut found: Vec<&PartNow> = parts.iter().filter(is_it).collect();
        found.sort_by_key(|p| !p.is_symbol);
        match found[..] {
            [] => Err(say!("{} has no part {name}", self.name).into()),
            [one] => Ok(one.part.clone()),
            [a, b, ..] if a.is_symbol && b.is_symbol => Err(say!("there are {} and {}: say which", a.id, b.id).into()),
            [one, ..] => Ok(one.part.clone()),
        }
    }

    /// The same among those that were taken out.
    pub fn find_gone(&self, name: &str) -> Option<String> {
        let is_it = |p: &&String| part::id(p) == name || part::split(p).is_some_and(|s| s.name == name) || *p == name;
        self.known.parts.keys().find(is_it).cloned()
    }

    /// Those that were taken out: the last change of each that still had it. [`Team::take`] brings it back.
    pub fn gone(&self) -> Vec<Change> {
        let last = |l: &ledger::Line| {
            let is_out = l.now()?.version.is_none();
            let before = l.changes.iter().filter(|c| c.version.is_some()).max_by_key(|c| (c.when, &c.id));
            before.filter(|_| is_out).cloned()
        };
        self.known.parts.values().filter_map(last).collect()
    }

    /// All that was done to a part, the newest first.
    pub fn history(&self, part: &str) -> Vec<Change> {
        let Some(line) = self.known.parts.get(part) else { return Vec::new() };
        let mut all = line.changes.clone();
        all.sort_by(|a, b| (b.when, &b.id).cmp(&(a.when, &a.id)));
        // Two computers can have found the same.
        all.dedup_by(|a, b| a.way == Way::Outside && b.way == Way::Outside && a.version == b.version);
        all
    }

    /// Who said that a version is good, if somebody did.
    pub fn approval(&self, change: &Change) -> Option<&Mark> {
        self.known.approval(&change.part, change.version.as_deref()?)
    }
}
