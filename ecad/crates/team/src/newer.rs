//! Parts of a design of which the shared library has a newer form.

use crate::ledger::{Change, Mark};
use crate::{Error, Team, part};
use ecad_board::Board;
use ecad_library::{Libraries, Scope};
use ecad_merge::told;
use ecad_say::{Said, say, word};
use ecad_schematic::{Design, LibSymbol, Page, read_lib_symbol};

use ecad_sexpr::{Doc, NodeId};
use std::collections::{BTreeMap, HashMap};

/// How a part of a design stands to the one in the library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News {
    /// The design has an older version, and nobody changed it there.
    Newer,
    /// The design has something that the library never had, so somebody changed it there.
    Changed,
    /// The library has it no longer.
    Gone,
}

/// A part of which the design and the library have different forms.
#[derive(Clone, Debug)]
pub struct Newer {
    /// `Library:Name`.
    pub id: String,
    pub is_symbol: bool,
    /// The parts of the design, such as `R5`.
    pub places: Vec<String>,
    /// How many parts. More than there are names if some have none yet.
    pub count: usize,
    pub news: News,
    /// Who changed it last in the library, and when.
    pub who: String,
    pub when: u64,
    /// What the design would get.
    pub what: Vec<Said>,
    /// What to look after once it is taken in, such as pins at another place.
    pub care: Vec<Said>,
    pub approved: Option<Mark>,
    /// The version in the library.
    pub version: Option<String>,
}

impl Newer {
    /// Whether it can be taken in without a second look: only newer, and nothing comes loose by it.
    pub fn is_easy(&self) -> bool {
        self.news == News::Newer && self.care.is_empty()
    }
}

/// The shared libraries that these tables use, read only.
pub fn teams_of(libraries: &Libraries) -> Vec<Team> {
    let rows = libraries.symbols.iter().chain(&libraries.footprints).filter(|l| l.scope == Scope::Team);
    let mut folders: Vec<_> = rows.filter_map(|l| Some(l.path.as_ref()?.parent()?.to_owned())).collect();
    folders.sort();
    folders.dedup();
    folders.iter().filter_map(|f| Team::peek(f).ok()).collect()
}

/// A part of a shared library with all its versions, the newest first.
struct Shelf<'t> {
    team: &'t Team,
    part: String,
    now: Change,
    versions: Vec<String>,
    read: HashMap<String, Option<Doc>>,
}

impl<'t> Shelf<'t> {
    fn find(teams: &'t [Team], libraries: &Libraries, id: &str, is_symbol: bool) -> Option<Shelf<'t>> {
        let (library, name) = id.split_once(':')?;
        let rows = if is_symbol { &libraries.symbols } else { &libraries.footprints };
        let row = rows.iter().find(|l| l.name == library && l.scope == Scope::Team)?;
        // The project can have copies from another library of this name. Then those count.
        if row.kept().is_some_and(|k| k.origin != row.origin) {
            return None;
        }
        let team = teams.iter().find(|t| row.path.as_ref().is_some_and(|p| p.starts_with(t.folder())))?;
        let part = part::join(is_symbol, library, &ecad_schematic::unescape(name));
        let now = team.known.parts.get(&part)?.now()?.clone();
        let mut versions = Vec::new();
        for change in team.history(&part) {
            if let Some(v) = change.version.filter(|v| !versions.contains(v)) {
                versions.push(v);
            }
        }
        Some(Shelf { team, part, now, versions, read: HashMap::new() })
    }

    fn doc(&mut self, version: &str) -> Option<&Doc> {
        let ledger = self.team.ledger();
        let read = || Doc::parse(ledger.version(version)?).ok();
        self.read.entry(version.to_owned()).or_insert_with(read).as_ref()
    }

    /// Finds the version that a design has. The outer `None` says that it is the newest one.
    fn stand(&mut self, is_it: impl Fn(&Doc) -> bool) -> Option<Option<String>> {
        let now = self.now.version.clone();
        if now.as_deref().and_then(|v| self.doc(v)).is_some_and(&is_it) {
            return None;
        }
        let older: Vec<String> = self.versions.iter().filter(|v| Some(*v) != now.as_ref()).cloned().collect();
        Some(older.into_iter().find(|v| self.doc(v).is_some_and(&is_it)))
    }

    fn newer(&mut self, id: &str, place: String, old: Option<String>) -> Newer {
        let news = match (&self.now.version, &old) {
            (None, _) => News::Gone,
            (_, Some(_)) => News::Newer,
            (_, None) => News::Changed,
        };
        let now = self.now.version.clone();
        let docs = old.zip(now.clone()).and_then(|(old, now)| Some((self.doc(&old)?.clone(), self.doc(&now)?.clone())));
        Newer {
            id: id.to_owned(),
            is_symbol: part::split(&self.part).is_some_and(|p| p.is_symbol),
            places: vec![place],
            count: 1,
            news,
            who: self.now.who.clone(),
            when: self.now.when,
            what: docs.map_or(Vec::new(), |(old, new)| told(&old, &new).into_iter().map(Said::from).collect()),
            care: Vec::new(),
            approved: now.as_deref().and_then(|v| self.team.known.approval(&self.part, v)).cloned(),
            version: now,
        }
    }
}

type Key = (String, Option<String>);

/// Puts those together that are the same part in the same old form.
fn gather(all: &mut BTreeMap<Key, Newer>, key: Key, place: String, new: impl FnOnce(String) -> Newer) {
    match all.get_mut(&key) {
        Some(known) => {
            known.places.push(place);
            known.count += 1;
        }
        None => drop(all.insert(key, new(place))),
    }
}

fn sorted(all: BTreeMap<Key, Newer>) -> Vec<Newer> {
    let mut all: Vec<Newer> = all.into_values().collect();
    for one in &mut all {
        one.places.sort_by(|a, b| ecad_schematic::natural_order(a, b));
        one.places.dedup();
    }
    all.sort_by_key(|n| n.news != News::Newer);
    all
}

/// The footprints of a board that differ from those in shared libraries.
pub fn of_board(teams: &[Team], libraries: &Libraries, board: &Board) -> Vec<Newer> {
    let mut shelves: HashMap<&str, Option<Shelf>> = HashMap::new();
    let mut all = BTreeMap::new();
    for footprint in &board.footprints {
        let id = footprint.lib_id.as_str();
        let Some(shelf) = shelves.entry(id).or_insert_with(|| Shelf::find(teams, libraries, id, false)) else { continue };
        let Some(old) = shelf.stand(|doc| ecad_drc::differs_from(board, footprint, doc).is_empty()) else { continue };
        let place = footprint.reference().to_owned();
        gather(&mut all, (id.to_owned(), old.clone()), place, |place| {
            let mut new = shelf.newer(id, place, old);
            let doc = new.version.clone().and_then(|v| shelf.doc(&v).cloned());
            if let Some(doc) = doc {
                if new.news == News::Changed {
                    new.what = ecad_drc::differs_from(board, footprint, &doc);
                }
                let there = ecad_board::Footprint::of_library(&doc);
                let own = |n: &str| !n.is_empty() && !there.pads.iter().any(|p| p.number == n);
                let mut gone: Vec<&str> = footprint.pads.iter().map(|p| p.number.as_str()).filter(|n| own(n)).collect();
                gone.sort_by(|a, b| ecad_schematic::natural_order(a, b));
                gone.dedup();
                new.care = gone.into_iter().map(|n| say!("pad {n} is not there any more")).collect();
            }
            new
        });
    }
    sorted(all)
}

/// The symbols of a design that differ from those in shared libraries.
pub fn of_design(teams: &[Team], libraries: &Libraries, design: &Design) -> Vec<Newer> {
    let mut shelves: HashMap<&str, Option<Shelf>> = HashMap::new();
    // Many parts are the same symbol of a page.
    let mut stands: HashMap<(usize, usize, &str), Option<Option<String>>> = HashMap::new();
    let mut all = BTreeMap::new();
    for part in &design.parts {
        let page_at = design.sheets[part.sheet].page;
        let page = &design.pages[page_at].1;
        let symbol = &page.symbols[part.symbol];
        let (id, Some(lib)) = (symbol.lib_id.as_str(), symbol.lib) else { continue };
        let Some(shelf) = shelves.entry(id).or_insert_with(|| Shelf::find(teams, libraries, id, true)) else { continue };
        let own = &page.library[lib];
        let stand = stands.entry((page_at, lib, id));
        let Some(old) = stand.or_insert_with(|| shelf.stand(|doc| ecad_erc::is_as_in_library(page, own, doc))) else { continue };
        let old = old.clone();
        gather(&mut all, (id.to_owned(), old.clone()), part.reference.clone(), |place| {
            let mut new = shelf.newer(id, place, old);
            if let Some((there, _)) = new.version.clone().and_then(|v| read_lib_symbol(shelf.doc(&v)?)) {
                new.care = loose(own, &there);
            }
            if new.news == News::Changed {
                let now = new.version.clone().and_then(|v| shelf.doc(&v).cloned());
                new.what = now.zip(alone(page, own)).map_or(Vec::new(), |(now, own)| told(&own, &now).into_iter().map(Said::from).collect());
            }
            new
        });
    }
    sorted(all)
}

/// A symbol of a page in a library of its own.
fn alone(page: &Page, symbol: &LibSymbol) -> Option<Doc> {
    let mut doc = Doc::parse(format!("(kicad_symbol_lib (version {}))", page.version)).ok()?;
    let copy = doc.import(&page.doc, symbol.node);
    doc.append(doc.root(), copy);
    let name = doc.arg(copy, 0)?;
    let plain = doc.text(name).rsplit(':').next()?.to_owned();
    doc.set_str(name, &plain);
    Some(doc)
}

/// Pins that a wire would no longer reach.
fn loose(old: &LibSymbol, new: &LibSymbol) -> Vec<Said> {
    let mut out = Vec::new();
    for pin in &old.pins {
        let is_it = |p: &&ecad_schematic::LibPin| p.number == pin.number && p.unit == pin.unit && p.body == pin.body;
        let same: Vec<_> = new.pins.iter().filter(is_it).collect();
        let words = if same.is_empty() {
            say!("pin {} is not there any more", pin.number)
        } else if same.iter().any(|p| p.at == pin.at) {
            continue;
        } else {
            say!("pin {} is at another place, so its wire has to follow", pin.number)
        };
        if !out.contains(&words) {
            out.push(words);
        }
    }
    out
}

/// Takes the newest form of these footprints into a board, as one step to undo. Gives how many parts got one.
pub fn take_in_board(libraries: &Libraries, board: &mut Board, ids: &[String]) -> Result<usize, Error> {
    let docs = ids.iter().map(|id| Ok((id.as_str(), libraries.footprint(id).map_err(|e| Error::Told(Said::of(&e)))?.doc)));
    let docs: HashMap<&str, Doc> = docs.collect::<Result<_, Error>>()?;
    let is_old = |f: &&ecad_board::Footprint| docs.get(f.lib_id.as_str()).is_some_and(|d| !ecad_drc::differs_from(board, f, d).is_empty());
    let teams = teams_of(libraries);
    let mut shelves: HashMap<&str, Option<Shelf>> = HashMap::new();
    let mut old: Vec<(NodeId, String, Option<Doc>)> = Vec::new();
    for f in board.footprints.iter().filter(is_old) {
        let shelf = shelves.entry(&f.lib_id).or_insert_with(|| Shelf::find(&teams, libraries, &f.lib_id, false));
        // What it came from tells what was done to it here.
        let base = shelf.as_mut().and_then(|s| {
            let version = s.stand(|doc| ecad_drc::differs_from(board, f, doc).is_empty())??;
            s.doc(&version).cloned()
        });
        old.push((f.node, f.lib_id.clone(), base));
    }
    if old.is_empty() {
        return Ok(0);
    }
    let done = board.edit(word!("Take in newer parts"), |e| {
        old.iter().try_for_each(|(node, id, base)| e.renew_footprint(*node, &docs[id.as_str()], base.as_ref(), id).map(drop))
    });

    done.map(|()| old.len()).map_err(|e| Error::Told(Said::of(&e)))
}

/// The same for the symbols of a design. Fields that nobody changed there follow the library, too.
pub fn take_in_design(libraries: &Libraries, design: &mut Design, ids: &[String]) -> Result<usize, Error> {
    let mut docs: HashMap<&str, Doc> = HashMap::new();
    for id in ids {
        docs.insert(id, libraries.symbol(id).map_err(|e| Error::Told(Said::of(&e)))?.doc);
    }
    /// The symbols of a page that change, with the fields that they get.
    type Work = Vec<(NodeId, Vec<(String, String)>)>;
    let mut work: BTreeMap<(usize, &str), Work> = BTreeMap::new();
    for (at, (_, page)) in design.pages.iter().enumerate() {
        for symbol in &page.symbols {
            let Some((id, doc)) = docs.get_key_value(symbol.lib_id.as_str()) else { continue };
            let Some(own) = page.lib(symbol).filter(|own| !ecad_erc::is_as_in_library(page, own, doc)) else { continue };
            let Some((_, new)) = read_lib_symbol(doc) else { continue };
            let old = page.lib_fields(own);
            let mut fields = Vec::new();
            for field in new.iter().filter(|f| f.name != "Reference" && !f.name.starts_with("ki_")) {
                let was = old.iter().find(|f| f.name == field.name).map(|f| f.value.as_str());
                let here = symbol.field(&field.name);
                if was != Some(&field.value) && here.unwrap_or_default() == was.unwrap_or_default() && here != Some(&field.value) {
                    fields.push((field.name.clone(), field.value.clone()));
                }
            }
            work.entry((at, id)).or_default().push((symbol.node, fields));
        }
    }
    let count = work.values().map(Vec::len).sum();
    if count == 0 {
        return Ok(0);
    }
    let mut less = None;
    let done = design.edit_all(word!("Take in newer parts"), |all| {
        for ((page, id), symbols) in &work {
            // Each symbol of a page is looked up in its lists, which have to know what was done for the one before.
            all.refresh();
            let nodes: Vec<NodeId> = symbols.iter().map(|s| s.0).collect();
            let mut edit = all.page(*page);
            if !edit.renew_symbols(&nodes, &docs[id], id)? {
                less = Some((*id).to_owned());
                return Err(ecad_schematic::EditError::NotAnItem(nodes[0]));
            }
            for (node, fields) in symbols {
                fields.iter().try_for_each(|(name, value)| edit.set_field(*node, name, value))?;
            }
        }
        Ok(())
    });
    match (done, less) {
        (Ok(()), _) => Ok(count),
        (_, Some(id)) => Err(say!("{id} has fewer units now than this design uses, so nothing was changed").into()),
        (Err(e), None) => Err(Said::of(&e).into()),
    }
}
