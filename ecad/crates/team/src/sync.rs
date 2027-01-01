//! Brings the copy on this computer and the shared place together.

use ecad_say::{Said, say, word};
use crate::ledger::{Change, Clash, Entry, Ledger, Way, hash, now};
use crate::{Error, PartNow, Team, failed, git, part};
use ecad_merge::{Winner, merge, told};
use ecad_sexpr::{Doc, Style};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) const HERE: usize = 0;
const THERE: usize = 1;
/// Some folders tell the time of a file only to two seconds. A file that is younger is read again the next time.
const YOUNG: u64 = 3;
/// A place that says nothing for so long is away.
const PATIENCE: Duration = Duration::from_secs(10);
/// Others can push between our look and our push, so it is tried again.
const TRIES: usize = 8;

/// A change of somebody else that is here now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Brought {
    pub part: String,
    /// `Library:Name`.
    pub id: String,
    pub who: String,
    pub when: u64,
    pub is_new: bool,
    pub is_gone: bool,
    pub what: Vec<String>,
}

/// What came of [`Team::sync`].
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub brought: Vec<Brought>,
    /// How many of our changes others can get now.
    pub sent: usize,
    /// Parts that two people changed in different ways, put together just now.
    pub clashes: Vec<PartNow>,
    /// Why the shared place could not be reached. The copy here goes on working.
    pub away: Option<Said>,
    /// What people have to know, a sentence each.
    pub notes: Vec<Said>,
}

/// Why the two could not be brought together.
pub(crate) enum Stop {
    /// It can be tried again later.
    Away(Said),
    Wrong(Error),
}

/// What was found in the files of one side.
struct Found {
    /// The parts that are new or changed.
    parts: Vec<String>,
    /// The changes that were written down for them.
    ids: Vec<String>,
    /// Those that cannot be read, which stay as they are.
    left: HashSet<String>,
}

impl From<Error> for Stop {
    fn from(e: Error) -> Stop {
        Stop::Wrong(e)
    }
}

fn away(place: &Path) -> impl Fn(io::Error) -> Stop + '_ {
    |e| Stop::Away(say!("{}: {e}", place.display().to_string()))
}

/// The length of a file and its time in nanoseconds.
fn stamp(path: &Path) -> io::Result<(u64, u64)> {
    let meta = std::fs::metadata(path)?;
    let time = meta.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    Ok((meta.len(), time.as_nanos() as u64))
}

/// The same to be kept: without a time if the file could still change within it.
fn kept_stamp((len, time): (u64, u64)) -> (u64, u64) {
    let is_young = time / 1_000_000_000 + YOUNG >= now();
    (len, if is_young { 0 } else { time })
}

/// Whether this is the shared library that is meant. A folder on a drive that is not plugged in can be there and empty, and
/// one on a server that is off never answers.
pub(crate) fn reach(place: &Path) -> Result<(String, String), Said> {
    let (send, answer) = std::sync::mpsc::channel();
    let path = place.to_owned();
    std::thread::spawn(move || {
        let found = match path.is_dir() {
            true => Ledger::card(&path).map_err(|e| Said::of(&e)),
            false => Err(say!("it is not there")),
        };
        let _ = send.send(found);
    });
    match answer.recv_timeout(PATIENCE) {
        Ok(Ok(Some(card))) => Ok(card),
        Ok(Ok(None)) => Err(say!("the folder {} is there, but no library is in it", place.display().to_string())),
        Ok(Err(why)) => Err(say!("{}: {why}", place.display().to_string())),
        Err(_) => Err(say!("{} does not answer", place.display().to_string())),
    }
}

impl Team {
    /// Writes down what was changed in the copy itself, by the window or with KiCad. Gives the parts, and what
    /// people have to know.
    pub fn look(&mut self) -> Result<(Vec<String>, Vec<Said>), Error> {
        let mut notes = Vec::new();
        let found = self.take_in(HERE, &self.folder.clone(), &mut notes).map_err(|e| match e {
            Stop::Away(why) => Error::Told(why),
            Stop::Wrong(e) => e,
        })?;
        self.write_out(HERE, &self.folder.clone(), &found.left, &mut notes)?;
        self.store_state()?;
        Ok((found.parts, notes))
    }

    /// Brings our changes to the others and theirs to us. If the shared place is away, that is no error: it is told in the
    /// report, and our changes wait here.
    pub fn sync(&mut self) -> Result<Report, Error> {
        let mut report = Report { notes: self.look()?.1, ..Report::default() };
        let before = self.clashing();
        match self.meet(&mut report) {
            Ok(()) => (self.synced, self.away) = (Some(now()), None),
            Err(Stop::Away(why)) => {
                self.away = Some(why.clone());
                report.away = Some(why);
            }
            Err(Stop::Wrong(e)) => {
                self.store_state()?;
                return Err(e);
            }
        }
        report.clashes = self.parts().into_iter().filter(|p| !p.clashes.is_empty() && !before.contains(&p.change.id)).collect();
        self.store_state()?;
        Ok(report)
    }

    fn clashing(&self) -> HashSet<String> {
        self.parts().into_iter().filter(|p| !p.clashes.is_empty()).map(|p| p.change.id).collect()
    }

    fn meet(&mut self, report: &mut Report) -> Result<(), Stop> {
        if !self.is_git {
            let place = PathBuf::from(&self.address);
            let (id, _) = reach(&place).map_err(Stop::Away)?;
            self.is_the_one(&id)?;
            return self.exchange(&place, report);
        }
        let clone = self.folder.join(git::CLONE);
        let notes = report.notes.clone();
        for _ in 0..TRIES {
            git::fetch(&clone).map_err(Stop::Away)?;
            if let Some((id, _)) = Ledger::card(&clone).map_err(away(&clone))? {
                self.is_the_one(&id)?;
            }
            // Of what was said in an earlier round only the news stay true.
            let round = Report { brought: std::mem::take(&mut report.brought), notes: notes.clone(), ..Report::default() };
            *report = round;
            self.exchange(&clone, report)?;
            let line = match self.waiting() {
                0 => "Parts put together".to_owned(),
                1 => "1 change of the parts".to_owned(),
                n => format!("{n} changes of the parts"),
            };
            match git::push(&clone, &self.who, &line) {
                Ok(true) => {
                    self.unsent.clear();
                    return Ok(());
                }
                Ok(false) => {}
                Err(why) => {
                    // What others did is here all the same.
                    report.sent = 0;
                    report.notes.push(say!("Your changes wait here, as they could not be sent: {why}"));
                    return Ok(());
                }
            }
        }
        Err(Stop::Away(say!("others change it all the time just now")))
    }

    fn is_the_one(&self, id: &str) -> Result<(), Error> {
        match id == self.id {
            true => Ok(()),
            false => Err(say!("another library is at {} now, so nothing was changed there", self.address).into()),
        }
    }

    /// Both sides get all changes, and then all parts as they are by these.
    fn exchange(&mut self, place: &Path, report: &mut Report) -> Result<(), Stop> {
        let (own, other) = (self.ledger(), Ledger::at(place));
        if self.is_git && Ledger::card(place).map_err(away(place))?.is_none() {
            other.write_card(&self.id, &self.name).map_err(away(place))?;
        }
        let there = other.list().map_err(away(place))?;
        let new = own.take_from(&other, &self.known.files, &there).map_err(away(place))?;
        // All of it is new to somebody who joins, so there is nothing to tell.
        let is_first = self.synced.is_none();
        let mut ids: HashSet<String> = new.iter().map(|n| n.0.clone()).collect();
        new.into_iter().for_each(|(id, page)| self.known.take(id, page));
        let found = self.take_in(THERE, place, &mut report.notes)?;
        ids.extend(found.ids);
        if !is_first {
            report.brought.extend(self.brought(&ids));
        }
        self.put_together()?;
        self.write_out(HERE, &self.folder.clone(), &HashSet::new(), &mut report.notes)?;

        let sent = other.take_from(&own, &there.into_keys().collect(), &own.list().map_err(failed(&own.root))?);
        let written = sent.and_then(|_| match self.write_out(THERE, place, &found.left, &mut report.notes) {
            Err(Error::File(_, e)) => Err(e),
            _ => Ok(()),
        });
        match written {
            Ok(()) => {
                report.sent = self.waiting();
                if !self.is_git {
                    self.unsent.clear();
                }
                Ok(())
            }
            Err(e) if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => {
                if !self.unsent.is_empty() {
                    report.notes.push(say!("You may read this library but not change it, so your changes stay on this computer"));
                }
                Ok(())
            }
            Err(e) => Err(away(place)(e)),
        }
    }

    /// What others did in these files.
    fn brought(&self, files: &HashSet<String>) -> Vec<Brought> {
        let all = self.known.parts.values().flat_map(|l| &l.changes);
        let one = |c: &Change| Brought {
            part: c.part.clone(),
            id: part::id(&c.part),
            who: c.who.clone(),
            when: c.when,
            is_new: c.after.is_empty(),
            is_gone: c.version.is_none(),
            what: c.what.clone(),
        };
        let mut out: Vec<Brought> = all.filter(|c| files.contains(&c.id) && c.way != Way::Together).map(one).collect();
        out.sort_by(|a, b| (a.when, &a.part).cmp(&(b.when, &b.part)));
        out
    }

    /// Writes down what was changed in the files themselves, on one side.
    fn take_in(&mut self, side: usize, folder: &Path, notes: &mut Vec<Said>) -> Result<Found, Stop> {
        let (parts, others) = part::all_in(folder).map_err(away(folder))?;
        if self.seen[side].is_empty() {
            for other in others {
                notes.push(say!("{other} is left out: only libraries that are folders can be shared. `ecad parts add` takes it into your own parts"));
            }
        }
        let ledger = self.ledger();
        let mut seen = BTreeMap::new();
        let (mut left, mut found) = (HashSet::new(), Vec::new());
        let mut old = std::mem::take(&mut self.seen[side]);
        for part in parts {
            let path = folder.join(&part);
            let before = old.remove(&part);
            let Ok(now_stamp) = stamp(&path) else { continue };
            if let Some(b) = before.as_ref().filter(|b| (b.0, b.1) == now_stamp) {
                seen.insert(part, b.clone());
                continue;
            }
            let text = match std::fs::read(&path) {
                Ok(bytes) => String::from_utf8(bytes).ok().and_then(|t| part::plain(&part, &t)),
                Err(e) if side == THERE => return Err(away(folder)(e)),
                Err(_) => None,
            };
            let Some(text) = text else {
                notes.push(say!("{part} cannot be read, so it is left as it is"));
                left.insert(part);
                continue;
            };
            let version = hash(text.as_bytes());
            let (len, time) = kept_stamp(now_stamp);
            seen.insert(part.clone(), (len, time, version.clone()));
            let line = self.known.parts.get(&part);
            let head = line.and_then(|l| l.now());
            let at_head = head.and_then(|h| h.version.as_deref());
            let was = before.map(|b| b.2);
            if at_head == Some(&version) || was.as_ref() == Some(&version) {
                continue;
            }
            // A program that is behind can have written an older version here. In the copy only this person writes.
            let is_known = line.is_some_and(|l| l.changes.iter().any(|c| c.version.as_ref() == Some(&version)));
            if is_known && (side == THERE || was.as_deref() != at_head) {
                if side == THERE && !self.is_git {
                    notes.push(say!("{} had an older version in the shared folder, so the newest one was put back", part::id(&part)));
                }
                continue;
            }
            // It was made out of what stood here before.
            let before = was.as_ref().filter(|w| at_head != Some(w)).and_then(|w| line?.last(w));
            let after = match before {
                Some(c) => vec![c.id.clone()],
                None => line.map_or(Vec::new(), |l| l.ends()),
            };
            let at_head = at_head.map(str::to_owned);
            found.push((part, text, after, now_stamp.1 / 1_000_000_000, at_head));
        }
        self.seen[side] = seen;
        if found.is_empty() {
            return Ok(Found { parts: Vec::new(), ids: Vec::new(), left });
        }
        let names: Vec<String> = found.iter().map(|f| f.0.clone()).collect();
        let by = if side == THERE && self.is_git { git::authors(folder, &names) } else { HashMap::new() };
        let mut entries: BTreeMap<(String, u64), Vec<Change>> = BTreeMap::new();
        let newest = found.iter().map(|f| f.3).max().unwrap_or_default().min(now());
        // Later than all that it follows, even in the same second or if the clock of somebody else is ahead.
        let next = |part: &str| self.known.parts.get(part).and_then(|l| Some(l.now()?.when + 1)).unwrap_or(0);
        let ours = found.iter().map(|f| next(&f.0)).max().unwrap_or(0).max(now());
        let theirs: HashMap<String, u64> = names.iter().map(|n| (n.clone(), next(n))).collect();
        for (part, text, after, _, at_head) in found {
            let text = if side == HERE { self.for_others(&part, text, notes) } else { text };
            let version = ledger.keep_version(&text).map_err(failed(&ledger.root))?;
            if at_head.as_ref() == Some(&version) {
                continue;
            }
            let what = self.told_since(&part, &after, &text);
            let way = if side == HERE { Way::Made } else { Way::Outside };
            let who = match side {
                HERE => (self.who.clone(), ours),
                _ => {
                    let (who, when) = by.get(&part).cloned().unwrap_or((String::new(), newest));
                    (who, when.max(theirs[&part]))
                }
            };
            entries.entry(who).or_default().push(Change { part, version: Some(version), after, way, what, ..Change::default() });
        }
        let mut ids = Vec::new();
        for ((who, when), changes) in entries {
            ids.push(self.write_down(Entry { who, when, changes, marks: Vec::new() }, side == HERE)?);
        }
        Ok(Found { parts: names, ids, left })
    }

    /// A part that others can use: with its 3D files in it, and without paths of this computer.
    pub(crate) fn for_others(&self, part: &str, text: String, notes: &mut Vec<Said>) -> String {
        let Ok(mut doc) = Doc::parse(text.as_str()) else { return text };
        ecad_parts::for_others(&mut doc, part::split(part).map_or(part, |p| p.name), notes);
        doc.write(Style::Normal)
    }

    /// What is different in a text from the last of these changes.
    pub(crate) fn told_since(&self, part: &str, after: &[String], text: &str) -> Vec<String> {
        let line = self.known.parts.get(part);
        let newest = line.and_then(|l| after.iter().filter_map(|id| l.get(id)).max_by_key(|c| (c.when, &c.id)));
        let old = newest.and_then(|c| self.ledger().version(c.version.as_deref()?));
        let read = |t: &str| Doc::parse(t).ok();
        match old.and_then(|o| Some((read(&o)?, read(text)?))) {
            Some((old, new)) => in_english(told(&old, &new)),
            None => Vec::new(),
        }
    }

    pub(crate) fn write_down(&mut self, entry: Entry, is_ours: bool) -> Result<String, Error> {
        let ledger = self.ledger();
        let id = ledger.add(&entry).map_err(failed(&ledger.root))?;
        self.known.add(id.clone(), entry);
        if is_ours && !self.unsent.contains(&id) {
            self.unsent.push(id.clone());
        }
        Ok(id)
    }

    /// Makes one of the changes that do not know of each other. All computers come to the same result, and write it down
    /// under the same name, whoever is first.
    pub(crate) fn put_together(&mut self) -> Result<(), Error> {
        let open: Vec<String> = self.known.parts.iter().filter(|(_, l)| l.heads().len() > 1).map(|(p, _)| p.clone()).collect();
        for part in open {
            loop {
                let line = &self.known.parts[&part];
                let heads = line.heads();
                let [mine, theirs, ..] = heads[..] else { break };
                let Some(mut change) = self.joined(mine, theirs, Winner::Mine) else { break };
                // What nobody has looked at yet is not done with.
                let is_open = |c: &&&Change| c.version.as_ref().is_some_and(|v| !self.known.is_settled(&part, v));
                let older = [mine, theirs];
                let older = older.iter().filter(is_open).flat_map(|c| &c.clashes);
                older.for_each(|c| if !change.clashes.contains(c) { change.clashes.push(c.clone()) });
                let entry = Entry { who: String::new(), when: mine.when.max(theirs.when) + 1, changes: vec![change]
, marks: Vec::new() };
                let count = line.changes.len();
                self.write_down(entry, false)?;
                if self.known.parts[&part].changes.len() == count {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Two changes as one. `None` if something of it is not here yet.
    pub(crate) fn joined(&self, mine: &Change, theirs: &Change, winner: Winner) -> Option<Change> {
        let ledger = self.ledger();
        let line = self.known.parts.get(&mine.part)?;
        // All that made the same as one of the two is done with, too.
        let ends = line.ends().into_iter().filter_map(|id| line.get(&id));
        let same = |c: &&Change| [&mine.version, &theirs.version].contains(&&c.version);
        let mut after: Vec<String> = ends.filter(same).chain([mine, theirs]).map(|c| c.id.clone()).collect();
        after.sort();
        after.dedup();
        let made = |version: Option<String>, what, clashes| {
            Some(Change { part: mine.part.clone(), version, after: after.clone(), way: Way::Together, what, clashes, ..Change::default() })
        };
        // Two versions of this program put the same together in different ways. Any of the two will do, but the same one
        // everywhere, or it would never end.
        if mine.way == Way::Together && theirs.way == Way::Together && mine.after == theirs.after {
            let one = if mine.id > theirs.id { mine } else { theirs };
            return made(one.version.clone(), one.what.clone(), one.clashes.clone());
        }
        let by = |c: &Change| if c.who.is_empty() { String::new() } else { format!(" by {}", c.who) };
        // Whoever changed a part needs it, so it stays.
        let gone = |stays: &Change, gone: &Change| {
            let clash = Clash { what: word!("the part").to_owned(), stays: format!("changed{}", by(stays)), other: format!("taken out{}", by(gone)) };
            made(stays.version.clone(), Vec::new(), vec![clash])
        };
        let (own, other) = match (&mine.version, &theirs.version) {
            (Some(a), Some(b)) => (ledger.version(a)?, ledger.version(b)?),
            (Some(_), None) => return gone(mine, theirs),
            (None, Some(_)) => return gone(theirs, mine),
            (None, None) => return made(None, Vec::new(), Vec::new()),
        };
        let base = match line.common(&mine.id, &theirs.id).and_then(|c| c.version.as_deref()) {
            Some(version) => ledger.version(version)?,
            None => String::new(),
        };
        let (text, clashes) = match merge(&mine.part, &base, &own, &other, winner) {
            Ok(m) => {
                let turned = winner == Winner::Theirs;
                let clash = |c: ecad_merge::Clash| {
                    let (stays, other) = if turned { (c.theirs, c.mine) } else { (c.mine, c.theirs) };
                    Clash { what: c.what.english().to_owned(), stays: stays.english().to_owned(), other: other.english().to_owned() }
                };
                let mut all: Vec<Clash> = m.clashes.into_iter().map(clash).collect();
                if base.is_empty() {
                    all = vec![whole(mine, theirs, turned)];
                }
                let twice = |what: String| Clash { what, stays: word!("there twice now").to_owned(), other: word!("one of them has to go").to_owned() };
                all.extend(m.twice.into_iter().map(twice));
                (m.text, all)
            }
            Err(_) => (if winner == Winner::Mine { own.clone() } else { other }, vec![whole(mine, theirs, winner == Winner::Theirs)]),
        };
        let text = part::plain(&mine.part, &text)?;
        let what = match (Doc::parse(own), Doc::parse(text.as_str())) {
            (Ok(old), Ok(new)) => in_english(told(&old, &new)),
            _ => Vec::new(),
        };
        made(Some(ledger.keep_version(&text).ok()?), what, clashes)
    }

    /// Writes the parts as they are now, for KiCad and for the libraries of this program.
    pub(crate) fn write_out(&mut self, side: usize, folder: &Path, left: &HashSet<String>, notes: &mut Vec<Said>) -> Result<(), Error> {
        let ledger = self.ledger();
        let mut taken: HashMap<String, &str> = HashMap::new();
        let mut seen = std::mem::take(&mut self.seen[side]);
        let mut done = Ok(());
        for (part, line) in &self.known.parts {
            let Some(change) = line.now() else { continue };
            // Windows and macOS see one file where only the capitals differ.
            let is_first = change.version.is_none() || *taken.entry(part.to_lowercase()).or_insert(part) == part.as_str();
            if !is_first {
                let other = part::id(taken[&part.to_lowercase()]);
                notes.push(say!("{} and {other} differ only in capitals, so only the second one can be used. Take one of them out", part::id(part)));
                continue;
            }
            let have = seen.get(part);
            if left.contains(part) || have.map(|h| &h.2) == change.version.as_ref() {
                continue;
            }
            let path = folder.join(part);
            // Somebody saved it since we looked. That is taken in the next time.
            let is_same = |version: &String| {
                let text = std::fs::read_to_string(&path).ok().and_then(|t| part::plain(part, &t));
                text.is_some_and(|t| hash(t.as_bytes()) == *version)
            };
            let is_as_seen = match (have, stamp(&path)) {
                (Some(h), Ok(now)) => (h.0, h.1) == now || h.1 == 0 && is_same(&h.2),
                (None, Err(e)) => e.kind() == ErrorKind::NotFound,
                (Some(_), Err(_)) => true,
                (None, Ok(_)) => false,
            };
            if !is_as_seen {
                continue;
            }
            let result = match &change.version {
                None => {
                    seen.remove(part);
                    std::fs::remove_file(&path)
                }
                Some(version) => {
                    let Some(text) = ledger.version(version) else { continue };
                    crate::write(&path, text.as_bytes()).and_then(|()| stamp(&path)).map(|s| {
                        let (len, time) = kept_stamp(s);
                        seen.insert(part.clone(), (len, time, version.clone()));
                    })
                }
            };
            match result {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound && change.version.is_none() => {}
                Err(e) if matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::InvalidFilename) => {
                    notes.push(say!("{part} cannot have this name on this computer: {e}"));
                }
                Err(e) => {
                    done = Err(Error::File(path, e));
                    break;
                }
            }
        }
        self.seen[side] = seen;
        done
    }
}

/// The ledger is shared, maybe with people of another language, so it is written in one.
fn in_english(words: Vec<Said>) -> Vec<String> {
    words.into_iter().map(|w| w.english().to_owned()).collect()
}

/// Two parts of one name that were made apart, of which one stays.
fn whole(mine: &Change, theirs: &Change, turned: bool) -> Clash {
    let by = |c: &Change| if c.who.is_empty() { word!("one of them").to_owned() } else { format!("that of {}", c.who) };
    let (stays, other) = if turned { (theirs, mine) } else { (mine, theirs) };
    Clash { what: word!("two parts of one name").to_owned(), stays: by(stays), other: by(other) }
}
