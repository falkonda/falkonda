//! What happened to the parts of a library: who changed what, when, and after which other change.
//!
//! It lies beside the parts in the folder `falkonda`, as files that are written once and never changed. Their names come
//! from what is in them. So two people never write to the same file, and whatever carries the folder around, be it a
//! server, a program that keeps folders alike, or git, ends up with the changes of all.
//!
//! - `library.json`: the number and the name of the library
//! - `changes/2026-12/….json`: what one person did at once
//! - `versions/ab/….zst`: a part as it was after a change

use crate::part;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const FOLDER: &str = "falkonda";
const CHANGES: &str = "changes";
const VERSIONS: &str = "versions";
/// The form of these files. A program that knows only an older one leaves them alone.
pub(crate) const FORM: u64 = 1;
/// No part is as large, with all of its 3D bodies.
const LARGEST: u64 = 1 << 28;

/// How a change came about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Way {
    #[default]
    Made,
    /// Two changes of the same part, put together by the program.
    Together,
    /// Found in the folder, so somebody used another program.
    Outside,
    /// An older version was taken again.
    Back,
}

impl Way {
    const ALL: [(Way, &str); 4] = [(Way::Made, "made"), (Way::Together, "together"), (Way::Outside, "outside"), (Way::Back, "back")];

    fn word(self) -> &'static str {
        Way::ALL.iter().find(|w| w.0 == self).map_or("made", |w| w.1)
    }
}

/// Something that two people changed in different ways.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Clash {
    /// Such as `pin 3: name`.
    pub what: String,
    /// What the part has now.
    pub stays: String,
    /// What the other one had made of it.
    pub other: String,
}

/// One change of one part.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Change {
    pub id: String,
    /// As a file, such as `Acme.kicad_symdir/LM358.kicad_sym`.
    pub part: String,
    /// What the part was then. `None` if it was taken out.
    pub version: Option<String>,
    /// The changes that it came after. Several if it puts them together.
    pub after: Vec<String>,
    /// Empty where nobody knows.
    pub who: String,
    /// In seconds since 1970.
    pub when: u64,
    pub way: Way,
    /// What is different, a short sentence each. Empty for a new part.
    pub what: Vec<String>,
    pub clashes: Vec<Clash>,
}

impl Change {
    /// What was done, before the name of who did it.
    pub fn in_words(&self) -> &'static str {
        match self.way {
            _ if self.version.is_none() => "taken out",
            Way::Together => "two changes put together",
            Way::Outside if self.after.is_empty() => "new, from another program",
            Way::Outside => "changed with another program",
            Way::Back => "an older version again",
            Way::Made if self.after.is_empty() => "new",
            Way::Made => "changed",
        }
    }
}

/// What somebody says about a version of a part.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    Approved,
    NotApproved,
    /// What stays of a clash is right.
    Settled,
}

impl Say {
    const ALL: [(Say, &str); 3] = [(Say::Approved, "approved"), (Say::NotApproved, "not approved"), (Say::Settled, "settled")];
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    pub part: String,
    pub version: String,
    pub says: Say,
    pub who: String,
    pub when: u64,
    pub note: String,
    pub(crate) id: String,
}

/// What one person does at once.
#[derive(Default)]
pub(crate) struct Entry {
    pub who: String,
    pub when: u64,
    pub changes: Vec<Change>,
    pub marks: Vec<(String, String, Say, String)>,
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn is_hash(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `2026-12`, the folder of a change.
fn month(when: u64) -> String {
    // Counted from a March, so that the day that some years have more is the last one.
    let days = (when / 86400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let (year, month) = (year + era * 400, if month < 10 { month + 3 } else { month - 9 });
    format!("{:04}-{month:02}", year + i64::from(month < 3))
}

impl Entry {
    fn text(&self) -> String {
        let change = |c: &Change| {
            let mut all = json!({ "part": c.part, "version": c.version, "after": c.after });
            if c.way != Way::Made {
                all["way"] = json!(c.way.word());
            }
            if !c.what.is_empty() {
                all["what"] = json!(c.what);
            }
            if !c.clashes.is_empty() {
                let clash = |c: &Clash| json!({ "what": c.what, "stays": c.stays, "other": c.other });
                all["clashes"] = c.clashes.iter().map(clash).collect();
            }
            all
        };
        let mark = |(part, version, says, note): &(String, String, Say, String)| {
            let word = Say::ALL.iter().find(|s| s.0 == *says).map_or("", |s| s.1);
            json!({ "part": part, "version": version, "says": word, "note": note })
        };
        let all = json!({
            "form": FORM, "who": self.who, "when": self.when,
            "changes": self.changes.iter().map(change).collect::<Vec<_>>(),
            "marks": self.marks.iter().map(mark).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
    }
}

/// The folder with all of it, on this computer or in the shared place.
#[derive(Clone, Debug)]
pub(crate) struct Ledger {
    pub root: PathBuf,
}

impl Ledger {
    pub fn at(library: &Path) -> Ledger {
        Ledger { root: library.join(FOLDER) }
    }

    /// The number and the name of the library. `None` if there is none, or not yet.
    pub fn card(library: &Path) -> io::Result<Option<(String, String)>> {
        let bytes = match std::fs::read(library.join(FOLDER).join("library.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let Ok(all) = serde_json::from_slice::<Value>(&bytes) else { return Ok(None) };
        if all["form"].as_u64().is_some_and(|f| f > FORM) {
            return Err(io::Error::other("a newer Falkonda has made it. Renew this one"));
        }
        let text = |name: &str| all[name].as_str().map(str::to_owned);
        Ok(text("id").filter(|i| !i.is_empty()).zip(text("name")))
    }

    pub fn write_card(&self, id: &str, name: &str) -> io::Result<()> {
        let about = "The parts beside this folder belong to a team. Here lies who changed which one and when. \
            KiCad and Falkonda read the parts themselves. Do not change anything in here.";
        let card = json!({ "form": FORM, "id": id, "name": name, "about": about });
        let text = serde_json::to_string_pretty(&card).unwrap_or_default() + "\n";
        // The names of these files come from their bytes, which git must not touch.
        write(&self.root.join(".gitattributes"), b"* -text\n")?;
        write(&self.root.join("library.json"), text.as_bytes())
    }

    /// All files with changes, by their names. A folder that cannot be read counts as a failure, as nothing may be taken
    /// for missing that is only out of reach.
    pub fn list(&self) -> io::Result<HashMap<String, PathBuf>> {
        let mut out = HashMap::new();
        let months = match std::fs::read_dir(self.root.join(CHANGES)) {
            Ok(all) => all,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e),
        };
        for month in months {
            let month = month?.path();
            if !month.is_dir() {
                continue;
            }
            for file in std::fs::read_dir(month)? {
                let path = file?.path();
                let name = path.file_stem().and_then(|n| n.to_str()).filter(|n| is_hash(n)).map(str::to_owned);
                if let Some(name) = name.filter(|_| path.extension().is_some_and(|e| e == "json")) {
                    out.insert(name, path);
                }
            }
        }
        Ok(out)
    }

    fn version_file(&self, version: &str) -> PathBuf {
        self.root.join(VERSIONS).join(&version[..2]).join(format!("{version}.zst"))
    }

    pub fn has_version(&self, version: &str) -> bool {
        is_hash(version) && self.version_file(version).is_file()
    }

    /// The text of a part. `None` if it is not here, or not whole yet.
    pub fn version(&self, version: &str) -> Option<String> {
        let file = is_hash(version).then(|| self.version_file(version))?;
        let bytes = std::fs::read(file).ok()?;
        let mut text = Vec::new();
        ruzstd::decoding::StreamingDecoder::new(&bytes[..]).ok()?.take(LARGEST).read_to_end(&mut text).ok()?;
        (hash(&text) == version).then(|| String::from_utf8(text).ok())?
    }

    pub fn keep_version(&self, text: &str) -> io::Result<String> {
        let version = hash(text.as_bytes());
        if !self.has_version(&version) {
            write(&self.version_file(&version), &ecad_library::pack::compress(text.as_bytes()))?;
        }
        Ok(version)
    }

    /// Writes down what was done, and gives its number.
    pub fn add(&self, entry: &Entry) -> io::Result<String> {
        let text = entry.text();
        let id = hash(text.as_bytes());
        write(&self.file_of(&id, entry.when), text.as_bytes())?;
        Ok(id)
    }

    fn file_of(&self, id: &str, when: u64) -> PathBuf {
        self.root.join(CHANGES).join(month(when)).join(format!("{id}.json"))
    }

    /// Takes what the other one has and this one lacks. First the versions, then the change that names them. What is not
    /// whole there yet comes the next time. Gives the new changes.
    pub fn take_from(&self, other: &Ledger, own: &HashSet<String>, there: &HashMap<String, PathBuf>) -> io::Result<Vec<(String, Page)>> {
        use rayon::prelude::*;
        let one = |(id, path): (&String, &PathBuf)| -> io::Result<Option<(String, Page)>> {
            let bytes = std::fs::read(path)?;
            let Some(entry) = read(id, &bytes) else { return Ok(None) };
            for version in entry.changes.iter().filter_map(|c| c.version.as_deref()).filter(|v| !self.has_version(v)) {
                // Half a file must not be handed on.
                if other.version(version).is_none() {
                    return Ok(None);
                }
                write(&self.version_file(version), &std::fs::read(other.version_file(version))?)?;
            }
            write(&self.file_of(id, entry.when), &bytes)?;
            Ok(Some((id.clone(), entry)))
        };
        let new: Vec<_> = there.par_iter().filter(|(id, _)| !own.contains(*id)).map(one).collect::<io::Result<_>>()?;
        Ok(new.into_iter().flatten().collect())
    }
}

pub(crate) struct Page {
    changes: Vec<Change>,
    marks: Vec<Mark>,
    when: u64,
}

/// Reads a file with changes. `None` if it is not what its name says, or of a newer form.
fn read(id: &str, bytes: &[u8]) -> Option<Page> {
    if hash(bytes) != id {
        return None;
    }
    let all: Value = serde_json::from_slice(bytes).ok()?;
    if all["form"].as_u64()? > FORM {
        return None;
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let texts = |v: &Value| v.as_array().into_iter().flatten().map(text).collect::<Vec<_>>();
    let (who, when) = (text(&all["who"]), all["when"].as_u64()?);
    let list = |name: &str| all[name].as_array().cloned().unwrap_or_default();
    let change = |c: &Value| {
        let version = c["version"].as_str().map(str::to_owned);
        // Names from others must not lead out of the library.
        let is_good = part::split(c["part"].as_str()?).is_some() && version.as_deref().is_none_or(is_hash);
        let clash = |c: &Value| Clash { what: text(&c["what"]), stays: text(&c["stays"]), other: text(&c["other"]) };
        is_good.then(|| Change {
            id: id.to_owned(),
            part: text(&c["part"]),
            version,
            after: texts(&c["after"]),
            who: who.clone(),
            when,
            way: Way::ALL.iter().find(|w| c["way"] == w.1).map_or(Way::Made, |w| w.0),
            what: texts(&c["what"]),
            clashes: c["clashes"].as_array().into_iter().flatten().map(clash).collect(),
        })
    };
    let mark = |m: &Value| {
        let says = Say::ALL.iter().find(|s| m["says"] == s.1)?.0;
        let (part, version, note) = (text(&m["part"]), text(&m["version"]), text(&m["note"]));
        Some(Mark { part, version, says, who: who.clone(), when, note, id: id.to_owned() })
    };
    Some(Page { changes: list("changes").iter().filter_map(change).collect(), marks: list("marks").iter().filter_map(mark).collect(), when })
}

/// The changes of one part.
#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub changes: Vec<Change>,
    at: HashMap<String, usize>,
}

impl Line {
    fn add(&mut self, change: Change) {
        if !self.at.contains_key(&change.id) {
            self.at.insert(change.id.clone(), self.changes.len());
            self.changes.push(change);
        }
    }

    pub fn get(&self, id: &str) -> Option<&Change> {
        self.at.get(id).map(|i| &self.changes[*i])
    }

    /// The last change that made this version.
    pub fn last(&self, version: &str) -> Option<&Change> {
        self.changes.iter().filter(|c| c.version.as_deref() == Some(version)).max_by_key(|c| (c.when, &c.id))
    }

    /// The changes that no other one came after, the newest first. Those that made the same are one.
    pub fn heads(&self) -> Vec<&Change> {
        let past: HashSet<&str> = self.changes.iter().flat_map(|c| c.after.iter().map(String::as_str)).collect();
        let mut all: Vec<&Change> = self.changes.iter().filter(|c| !past.contains(c.id.as_str())).collect();
        all.sort_by(|a, b| (b.when, &b.id).cmp(&(a.when, &a.id)));
        let mut seen = HashSet::new();
        // Somebody who says what they did is worth more than a find.
        all.sort_by_key(|c| c.way == Way::Outside);
        all.retain(|c| seen.insert(c.version.as_deref()));
        all.sort_by(|a, b| (b.when, &b.id).cmp(&(a.when, &a.id)));
        all
    }

    /// All changes that a new one comes after.
    pub fn ends(&self) -> Vec<String> {
        let past: HashSet<&str> = self.changes.iter().flat_map(|c| c.after.iter().map(String::as_str)).collect();
        let mut all: Vec<String> = self.changes.iter().filter(|c| !past.contains(c.id.as_str())).map(|c| c.id.clone()).collect();
        all.sort();
        all
    }

    /// What a change came after, all the way back, and itself.
    pub fn past(&self, id: &str) -> HashSet<&str> {
        let mut out = HashSet::new();
        let mut open: Vec<&str> = self.get(id).map(|c| c.id.as_str()).into_iter().collect();
        while let Some(id) = open.pop() {
            if out.insert(id) {
                open.extend(self.get(id).into_iter().flat_map(|c| c.after.iter().map(String::as_str)));
            }
        }
        out
    }

    /// The newest change that both came after.
    pub fn common(&self, a: &str, b: &str) -> Option<&Change> {
        let (a, b) = (self.past(a), self.past(b));
        let both: Vec<&Change> = a.intersection(&b).filter_map(|id| self.get(id)).collect();
        let old: HashSet<&str> = both.iter().flat_map(|c| c.after.iter().map(String::as_str)).collect();
        both.into_iter().filter(|c| !old.contains(c.id.as_str())).max_by_key(|c| (c.when, &c.id))
    }

    /// The part as it is now, if there is only one answer.
    pub fn now(&self) -> Option<&Change> {
        self.heads().first().copied()
    }
}

/// All that is known, by part.
#[derive(Clone, Debug, Default)]
pub(crate) struct Known {
    pub parts: BTreeMap<String, Line>,
    pub marks: Vec<Mark>,
    pub files: HashSet<String>,
}

impl Known {
    pub fn read(ledger: &Ledger) -> io::Result<Known> {
        use rayon::prelude::*;
        let list = ledger.list()?;
        let pages: Vec<(String, Page)> = list
            .into_par_iter()
            .filter_map(|(id, path)| Some((read(&id, &std::fs::read(path).ok()?)?, id)))
            .map(|(page, id)| (id, page))
            .collect();
        let mut known = Known::default();
        for (id, page) in pages {
            known.take(id, page);
        }
        Ok(known)
    }

    pub fn take(&mut self, id: String, page: Page) {
        self.files.insert(id);
        for c in page.changes {
            self.parts.entry(c.part.clone()).or_default().add(c);
        }
        self.marks.extend(page.marks);
    }

    /// Adds what was just written down.
    pub fn add(&mut self, id: String, entry: Entry) {
        let of = |c: Change| Change { id: id.clone(), who: entry.who.clone(), when: entry.when, ..c };
        let changes = entry.changes.into_iter().map(of).collect();
        let mark = |(part, version, says, note)| Mark { part, version, says, note, who: entry.who.clone(), when: entry.when, id: id.clone() };
        let marks = entry.marks.into_iter().map(mark).collect();
        let page = Page { changes, marks, when: entry.when };
        self.take(id, page);
    }

    /// The last word about whether a version is good.
    pub fn approval(&self, part: &str, version: &str) -> Option<&Mark> {
        let mine = self.marks.iter().filter(|m| m.part == part && m.version == version && m.says != Say::Settled);
        mine.max_by_key(|m| (m.when, &m.id)).filter(|m| m.says == Say::Approved)
    }

    /// Whether somebody has looked at this version since.
    pub fn is_settled(&self, part: &str, version: &str) -> bool {
        self.marks.iter().any(|m| m.part == part && m.version == version && m.says != Say::NotApproved)
    }
}

/// Never leaves half a file behind.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut new = path.as_os_str().to_owned();
    // Two programs, or two threads of one, must not share it.
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    new.push(format!(".{}-{:x}-{n}.new", std::process::id(), now()));
    let done = std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::month;

    #[test]
    fn months() {
        for (when, name) in [(0, "1970-01"), (951_782_400, "2000-02"), (951_868_800, "2000-03"), (1_798_761_599, "2026-12"), (1_798_761_600, "2027-01")] {
            assert_eq!(month(when), name);
        }
    }
}
