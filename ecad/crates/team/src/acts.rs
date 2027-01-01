//! What a person does with the parts of a shared library.

use ecad_say::{Said, say};
use crate::ledger::{Change, Entry, Say, Way, now};
use crate::sync::HERE;
use crate::{Error, Team, failed, part};
use ecad_library::{Libraries, Scope};
use ecad_merge::Winner;
use ecad_sexpr::{Doc, NodeId, Style};
use std::collections::HashSet;
use std::path::Path;

/// What to do if the library has another part of the same name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Same {
    /// Leaves it, and tells what differs.
    #[default]
    Ask,
    Replace,
    /// The new one gets a number behind its name.
    Both,
}

/// A part that is in the library now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placed {
    pub part: String,
    /// `Library:Name`.
    pub id: String,
    pub is_new: bool,
}

/// A part that was left out, because the library has another one of its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refused {
    /// What was to be put in.
    pub from: String,
    pub id: String,
    /// Who changed the one in the library last, and when.
    pub who: String,
    pub when: u64,
    /// What would change in the library.
    pub what: Vec<String>,
}

/// What came of [`Team::put`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Put {
    pub done: Vec<Placed>,
    /// These were there already, exactly so.
    pub same: Vec<String>,
    pub refused: Vec<Refused>,
    pub notes: Vec<Said>,
}

type Ready = (String, String, Vec<String>);

impl Team {
    /// Gives parts to the others, by their names `Library:Name` in these libraries: symbols with their footprints, or
    /// footprints alone. They come into the library `to`, or one that is called like the team. Files in 3D go along.
    /// `project` is the folder of the design that they may come from.
    pub fn put(&mut self, libraries: &Libraries, ids: &[String], to: Option<&str>, same: Same, project: Option<&Path>) -> Result<Put, Error> {
        let to = ecad_parts::file_name(to.unwrap_or(&self.name));
        let (mut out, mut ready) = (Put::default(), Vec::<Ready>::new());
        for id in ids {
            match (libraries.symbol(id), libraries.footprint(id)) {
                (Ok(symbol), _) => {
                    let mut doc = symbol.doc;
                    let name = name_of(id);
                    if let Some(footprint) = field(&doc, "Footprint").filter(|f| self.goes_along(libraries, f)) {
                        let refused = out.refused.len();
                        match libraries.footprint(&footprint) {
                            Ok(found) => {
                                let own = self.ready(&footprint, false, &to, found.doc, same, project, &mut ready, &mut out)?;
                                ecad_parts::set_field(&mut doc, "Footprint", &own);
                            }
                            Err(e) => out.notes.push(say!("{name} comes without its footprint: {e}")),
                        }
                        if out.refused.len() > refused {
                            continue;
                        }
                    }
                    self.ready(id, true, &to, doc, same, project, &mut ready, &mut out)?;
                }
                (Err(_), Ok(footprint)) => {
                    self.ready(id, false, &to, footprint.doc, same, project, &mut ready, &mut out)?;
                }
                (Err(e), Err(_)) => return Err(e.to_string().into()),
            }
        }
        let mut changes = Vec::new();
        for (part, text, what) in ready {
            out.done.push(Placed { id: part::id(&part), is_new: self.part(&part).is_none(), part: part.clone() });
            changes.push(self.changed(part, Some(&text), Way::Made, what)?);
        }
        self.act(changes, Vec::new(), &mut out.notes)?;
        Ok(out)
    }

    /// Whether others could lack a footprint that a symbol names.
    fn goes_along(&self, libraries: &Libraries, footprint: &str) -> bool {
        let Some((library, _)) = footprint.split_once(':') else { return false };
        let row = libraries.footprints.iter().find(|l| l.name == library);
        !row.is_some_and(|l| l.scope == Scope::BuiltIn || l.path.as_ref().is_some_and(|p| p.starts_with(self.folder())))
    }

    /// Makes one part ready, and gives the name that it has in the library.
    #[allow(clippy::too_many_arguments)]
    fn ready(
        &self, from: &str, is_symbol: bool, to: &str, mut doc: Doc, same: Same, project: Option<&Path>, ready: &mut Vec<Ready>, out: &mut Put,
    ) -> Result<String, Error> {
        let name = name_of(from);
        if let Some(project) = project {
            of_project(&mut doc, project);
        }
        for number in 1.. {
            let own = if number == 1 { name.to_owned() } else { format!("{name}_{number}") };
            // Footprints are called like their files, symbols by a field in them.
            let own = if is_symbol { own } else { ecad_parts::file_name(&own) };
            let place = part::join(is_symbol, to, &own);
            let id = format!("{to}:{}", part::split(&place).map_or(own.as_str(), |p| p.name));
            let mut doc = doc.clone();
            if is_symbol {
                doc = ecad_parts::renamed(&doc, &own);
            } else if let Some(a) = doc.arg(doc.root(), 0) {
                doc.set_str(a, &own);
            }
            let text = self.for_others(&place, doc.write(Style::Normal), &mut out.notes);
            let text = part::plain(&place, &text).ok_or_else(|| Error::Told(format!("{from} cannot be read")))?;
            if let Some(known) = ready.iter().find(|r| r.0 == place) {
                if known.1 == text {
                    return Ok(id);
                }
                continue;
            }
            let Some(head) = self.known.parts.get(&place).and_then(|l| l.now()).filter(|c| c.version.is_some()) else {
                ready.push((place, text, Vec::new()));
                return Ok(id);
            };
            let what = self.told_since(&place, std::slice::from_ref(&head.id), &text);
            let is_same = head.version.as_deref() == Some(&crate::ledger::hash(text.as_bytes())) || what.is_empty();
            match same {
                _ if is_same => out.same.push(id.clone()),
                Same::Replace => ready.push((place, text, what)),
                Same::Both => continue,
                Same::Ask => {
                    out.refused.push(Refused { from: from.to_owned(), id: id.clone(), who: head.who.clone(), when: head.when, what });
                }
            }
            return Ok(id);
        }
        Err(format!("there is no free name for {from}").into())
    }

    /// Says that a part is good, or takes that back. With a symbol goes its footprint. The word is about the part as it is
    /// now: after a change it has to be said again. `version` is the one that the person has seen, if that is known.
    pub fn approve(&mut self, part: &str, version: Option<&str>, yes: bool, note: &str) -> Result<Vec<String>, Error> {
        let now = self.there(part)?;
        if version.is_some_and(|v| Some(v) != now.version.as_deref()) {
            return Err(format!("{} was changed since you looked at it", part::id(part)).into());
        }
        let mut parts = vec![(part.to_owned(), now.version.unwrap_or_default())];
        parts.extend(self.footprint_of(part));
        let says = if yes { Say::Approved } else { Say::NotApproved };
        let ids = parts.iter().map(|p| part::id(&p.0)).collect();
        let marks = parts.into_iter().map(|(part, version)| (part, version, says, note.trim().to_owned())).collect();
        self.act(Vec::new(), marks, &mut Vec::new())?;
        Ok(ids)
    }

    /// The footprint of a symbol, if it is in this library too.
    fn footprint_of(&self, part: &str) -> Option<(String, String)> {
        if !part::split(part)?.is_symbol {
            return None;
        }
        let version = self.known.parts.get(part)?.now()?.version.clone()?;
        let doc = Doc::parse(self.ledger().version(&version)?).ok()?;
        let footprint = field(&doc, "Footprint")?;
        let (library, name) = footprint.split_once(':')?;
        let place = part::join(false, library, name);
        let version = self.known.parts.get(&place)?.now()?.version.clone()?;
        Some((place, version))
    }

    /// Takes an older version again. `change` is one of [`Team::history`]. Also for a part that was taken out.
    pub fn take(&mut self, part: &str, change: &str) -> Result<(), Error> {
        let line = self.known.parts.get(part).ok_or_else(|| Error::Told(format!("there is no part {}", part::id(part))))?;
        let old = line.changes.iter().find(|c| c.id.starts_with(change) && !change.is_empty());
        let version = old.and_then(|c| c.version.clone()).ok_or_else(|| Error::Told(format!("{} has no version {change}", part::id(part))))?;
        if line.now().is_some_and(|n| n.version.as_ref() == Some(&version)) {
            return Err(format!("{} is like this already", part::id(part)).into());
        }
        let text = self.text(&version)?;
        let what = self.told_since(part, &line.ends(), &text);
        let change = self.changed(part.to_owned(), Some(&text), Way::Back, what)?;
        self.act(vec![change], Vec::new(), &mut Vec::new())
    }

    /// Takes a part out for all. Its versions stay, so [`Team::take`] can bring it back.
    pub fn remove(&mut self, part: &str) -> Result<(), Error> {
        self.there(part)?;
        let change = self.changed(part.to_owned(), None, Way::Made, Vec::new())?;
        self.act(vec![change], Vec::new(), &mut Vec::new())
    }

    /// Says that somebody has looked at what two people changed in different ways. What stays is right, or with `other` the
    /// other one is, which then takes its place everywhere where the two differ.
    pub fn settle(&mut self, part: &str, other: bool) -> Result<(), Error> {
        let now = self.there(part)?;
        if self.part(part).is_none_or(|p| p.clashes.is_empty()) {
            return Err(format!("there is nothing to decide about {}", part::id(part)).into());
        }
        if !other {
            let marks = vec![(part.to_owned(), now.version.unwrap_or_default(), Say::Settled, String::new())];
            return self.act(Vec::new(), marks, &mut Vec::new());
        }
        let line = &self.known.parts[part];
        let mut sides: Vec<&Change> = now.after.iter().filter_map(|id| line.get(id)).collect();
        sides.sort_by(|a, b| (b.when, &b.id).cmp(&(a.when, &a.id)));
        let mut seen = HashSet::new();
        sides.retain(|c| seen.insert(c.version.clone()));
        let [mine, theirs, ..] = sides[..] else { return Err("the other one is not known any more".to_owned().into()) };
        let is_gone = mine.version.is_none() || theirs.version.is_none();
        let first = self.joined(mine, theirs, Winner::Mine).map_or(Vec::new(), |c| c.clashes);
        let version = match is_gone {
            true => None,
            false => self.joined(mine, theirs, Winner::Theirs).and_then(|c| c.version),
        };
        let text = version.as_deref().map(|v| self.text(v)).transpose()?;
        let what = text.as_deref().map_or(Vec::new(), |t| self.told_since(part, std::slice::from_ref(&now.id), t));
        let mut change = self.changed(part.to_owned(), text.as_deref(), Way::Made, what)?;
        // Those from before, which this did not decide.
        change.clashes = now.clashes.into_iter().filter(|c| !first.contains(c)).collect();
        self.act(vec![change], Vec::new(), &mut Vec::new())
    }

    /// Saves a part that a person has changed. `before` is its text when they began: if somebody else changed it in the
    /// meantime, both changes are put together.
    pub fn save(&mut self, part: &str, before: &str, text: &str) -> Result<(), Error> {
        let wrong = || Error::Told(format!("{} cannot be saved like this", part::id(part)));
        let mut notes = Vec::new();
        let text = self.for_others(part, part::plain(part, text).ok_or_else(wrong)?, &mut notes);
        let mut change = self.changed(part.to_owned(), Some(&text), Way::Made, Vec::new())?;
        let line = self.known.parts.get(part);
        let now = line.and_then(|l| l.now()).and_then(|c| c.version.clone());
        let begun = part::plain(part, before).map(|b| crate::ledger::hash(b.as_bytes()));
        if begun.is_some() && begun == change.version {
            return Ok(());
        }
        if let Some(old) = begun.filter(|b| now.as_ref() != Some(b)).and_then(|b| line?.last(&b)) {
            change.after = vec![old.id.clone()];
        }
        change.what = self.told_since(part, &change.after, &text);
        self.act(vec![change], Vec::new(), &mut notes)
    }

    /// The text of a part as it is now.
    pub fn text_of(&self, part: &str) -> Result<String, Error> {
        self.text(&self.there(part)?.version.unwrap_or_default())
    }

    fn text(&self, version: &str) -> Result<String, Error> {
        self.ledger().version(version).ok_or_else(|| "this version is not on this computer".to_owned().into())
    }

    fn there(&self, part: &str) -> Result<Change, Error> {
        let now = self.known.parts.get(part).and_then(|l| l.now()).filter(|c| c.version.is_some());
        now.cloned().ok_or_else(|| format!("there is no part {}", part::id(part)).into())
    }

    fn changed(&self, part: String, text: Option<&str>, way: Way, what: Vec<String>) -> Result<Change, Error> {
        let ledger = self.ledger();
        let version = text.map(|t| ledger.keep_version(t)).transpose().map_err(failed(&ledger.root))?;
        Ok(Change { after: ends(self.known.parts.get(&part)), part, version, way, what, ..Change::default() })
    }

    /// Writes it down and brings the files up to date.
    fn act(&mut self, changes: Vec<Change>, marks: Vec<(String, String, Say, String)>, notes: &mut Vec<Said>) -> Result<(), Error> {
        if self.lock.is_none() {
            return Err("this library was only opened to be read".to_owned().into());
        }
        if changes.is_empty() && marks.is_empty() {
            return Ok(());
        }
        // Later than all that it follows, even in the same second or if the clock of somebody else is ahead.
        let lines = changes.iter().filter_map(|c| self.known.parts.get(&c.part)?.now()).map(|c| c.when);
        let said = self.known.marks.iter().filter(|m| marks.iter().any(|new| new.0 == m.part)).map(|m| m.when);
        let when = lines.chain(said).max().map_or(0, |w| w + 1).max(now());
        self.write_down(Entry { who: self.who.clone(), when, changes, marks }, true)?;
        self.put_together()?;
        self.write_out(HERE, &self.folder.clone(), &HashSet::new(), notes)?;
        self.store_state()
    }
}

fn ends(line: Option<&crate::ledger::Line>) -> Vec<String> {
    line.map_or(Vec::new(), |l| l.ends())
}

fn name_of(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, name)| name)
}

/// A field of the one symbol in a library.
pub(crate) fn field(doc: &Doc, name: &str) -> Option<String> {
    let symbol = doc.find(doc.root(), "symbol")?;
    let is_it = |p: &NodeId| doc.arg(*p, 0).is_some_and(|a| doc.text(a) == name);
    let value = doc.arg(doc.find_all(symbol, "property").find(is_it)?, 1)?;
    Some(doc.text(value).into_owned()).filter(|v| !v.is_empty())
}

/// 3D files that lie in the folder of the project are found there.
fn of_project(doc: &mut Doc, project: &Path) {
    let models: Vec<NodeId> = doc.find_all(doc.root(), "model").filter_map(|m| doc.arg(m, 0)).collect();
    for name in models {
        let path = doc.text(name).into_owned();
        if let Some(rest) = path.strip_prefix("${KIPRJMOD}") {
            let whole = std::path::absolute(project).unwrap_or_else(|_| project.to_owned());
            doc.set_str(name, &format!("{}{rest}", whole.to_string_lossy().replace('\\', "/")));
        }
    }
}
