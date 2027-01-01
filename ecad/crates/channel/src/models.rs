//! Which file of a chip maker belongs to which chip on a board, and which setting to each of its pins.
//!
//! Files are looked for beside the board. One belongs to a chip if the chip in it has the same name or if its pins are the
//! same, which says more than a name. A person can say it otherwise in [`Choices`].

use ecad_say::{Said, say};
use crate::choices::{Choices, Takes};
use crate::makers;
use crate::pins::Worked;
use crate::traffic::Traffic;
use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_ibis::{Buffer, Component, Corner, File, Model, Side, Way};
use ecad_intent::Bus;
use ecad_roles::{Kind, NetKind, PadRef, Part};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

/// How deep folders beside a board are looked into, and how many files at most.
const DEEP: usize = 4;
const MOST: usize = 5000;
/// So many of a chip's pads have to be in a file, as a part of all.
const PADS: f64 = 0.9;
/// So many of its supply and ground pads have to be such in the file too.
const SUPPLIES: f64 = 0.8;
/// A chip with fewer pins is not known by its pins alone.
const LEAST: usize = 8;
/// So many names of pins have to be the same if nothing but the pins speaks for a file.
const NAMES: f64 = 0.6;
/// So many grounds at the same places are no accident.
const GROUNDS: usize = 8;
/// Volts count as the same if they are apart by no more than this part.
const VOLTS: f64 = 0.1;
/// Of a list without pins, a model that is further from what is usual than this factor is none for the line.
const FAR: f64 = 1.8;
/// Ohms that a line sees as nothing at all.
const OPEN: f64 = 1000.0;

/// Why a file belongs to a chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// A person said so.
    Said,
    Name,
    /// Its pins are the same, though the name is not.
    Pins,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub file: Arc<File>,
}

/// The chip in a file that a part of the board is.
#[derive(Clone, Debug)]
pub struct Fit {
    pub file: usize,
    /// Its place in the file.
    pub component: usize,
    pub why: Why,
    /// The file has a list of settings and no pins, as for chips whose pins can be anything.
    pub is_list: bool,
}

/// What stands for a pin of a chip.
#[derive(Clone, Debug)]
pub struct Taken {
    pub file: Arc<File>,
    /// Its place in the file.
    pub model: usize,
    /// How it was chosen, if there was a choice.
    pub because: Because,
    /// Its case, if the file knows this pin.
    pub way: Option<Way>,
    pub corner: Corner,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Because {
    /// The file has just this one for the pin.
    Only,
    Said,
    /// The first one of its list, which the maker takes if nobody chooses.
    First,
    /// The nearest to what is usual on such a line.
    Nearest,
}

impl Taken {
    pub fn model(&self) -> &Model {
        &self.file.models[self.model]
    }

    /// The pin at work.
    pub fn buffer(&self, side: Side) -> Option<Buffer> {
        Buffer::new(&self.file, self.model(), self.corner, side).ok()
    }

    /// Such as `out25 of made_up.ibs`.
    pub fn says(&self) -> String {
        format!("{} of {}", self.model().name, self.file.name)
    }
}

/// All files that were found for a board, and who takes them.
#[derive(Debug, Default)]
pub struct Models {
    pub files: Vec<Found>,
    /// By the place of the part on the board.
    pub fits: BTreeMap<u32, Fit>,
    pub choices: Choices,
    /// What could not be read.
    pub problems: Vec<Said>,
    /// What was worked out before, by file, model and side: the volts it needs, how strong it is.
    known: Mutex<HashMap<(usize, usize, bool), Option<Strength>>>,
    /// Pins at work, by the same.
    worked: Mutex<HashMap<(usize, usize, bool), Option<Arc<Worked>>>>,
}

/// How strong a pin is, from its currents alone.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Strength {
    supply: f64,
    /// Of one that sends: volts from low to high at a line of 50 ohms that ends at half its supply.
    swing: f64,
    /// Of one that listens: how many ohms it ends the line with.
    ends: f64,
}

impl Models {
    /// Files beside a board and in the folders below, and those in `more`.
    pub fn find(advisor: &Advisor, board: &Board, path: &Path, more: &[PathBuf]) -> Models {
        let (choices, bad) = match Choices::load(path) {
            Ok(c) => (c, None),
            Err(e) => (Choices::default(), Some(e)),
        };
        let mut out = Models::with(advisor, board, path, more, choices);
        out.problems.extend(bad);
        out
    }

    pub fn with(advisor: &Advisor, board: &Board, path: &Path, more: &[PathBuf], choices: Choices) -> Models {
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut paths = Vec::new();
        gather(folder, DEEP, &mut paths);
        for f in more.iter().cloned().chain(choices.files.iter().map(|f| folder.join(f))) {
            if f.is_dir() { gather(&f, DEEP, &mut paths) } else { paths.push(f) }
        }
        paths.sort();
        paths.dedup();
        let mut out = Models { choices, ..Models::default() };
        for path in paths {
            match opened(&path) {
                Ok(o) => {
                    let new = o.files.iter().map(|file| Found { path: path.clone(), file: file.clone() });
                    // The same file in several places counts once.
                    for f in new {
                        if out.files.iter().all(|g| g.file.name != f.file.name || g.file != f.file) {
                            out.files.push(f);
                        }
                    }
                    out.problems.extend(o.failed.iter().map(|f| say!("{}: {f} can't be read", path.display().to_string())));
                }
                Err(e) => out.problems.push(say!("{}: {e}", path.display().to_string())),
            }
        }
        if !out.files.is_empty() {
            for (i, part) in advisor.roles.parts.iter().enumerate() {
                if let Some(fit) = out.look(board, i, part) {
                    out.fits.insert(i as u32, fit);
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.fits.is_empty()
    }

    pub fn file_of(&self, part: u32) -> Option<(&Found, &Component, &Fit)> {
        let fit = self.fits.get(&part)?;
        let found = &self.files[fit.file];
        Some((found, &found.file.components[fit.component], fit))
    }

    /// The best file for a part, if any belongs to it.
    fn look(&self, board: &Board, index: usize, part: &Part) -> Option<Fit> {
        let wanted = match self.choices.parts.get(&part.reference) {
            Some(Takes::Usual) => return None,
            Some(Takes::From { file, component }) => Some((file, component)),
            None => None,
        };
        if wanted.is_none() && !matches!(part.kind, Kind::Chip | Kind::Regulator | Kind::Transistor | Kind::Crystal) {
            return None;
        }
        let names = names_of(board, index);
        let mut best: Option<(f64, Fit)> = None;
        for (f, found) in self.files.iter().enumerate() {
            if wanted.is_some_and(|w| !w.0.eq_ignore_ascii_case(&found.file.name)) {
                continue;
            }
            for (c, component) in found.file.components.iter().enumerate() {
                if wanted.is_some_and(|w| !w.1.is_empty() && !w.1.eq_ignore_ascii_case(&component.name)) {
                    continue;
                }
                let pins = Pins::of(part, component, board);
                let stem = found.file.name.rsplit_once('.').map_or(&*found.file.name, |n| n.0);
                let name = names.iter().map(|n| alike(&component.name, n).max(0.9 * alike(stem, n))).fold(0.0, f64::max);
                let name = name.max(names.iter().map(|n| if makers::is_family(n, &component.name, stem) { 0.8 } else { 0.0 }).fold(0.0, f64::max));
                let is_list = pins.are < PADS;
                let why = if wanted.is_some() {
                    Why::Said
                } else if name > 0.0 && (is_list && is_list_of_models(component) || pins.are >= PADS && pins.supplies >= SUPPLIES) {
                    Why::Name
                } else if pins.fit() {
                    Why::Pins
                } else {
                    continue;
                };
                let score = 2.0 * name + pins.are + pins.supplies + pins.names;
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, Fit { file: f, component: c, why, is_list }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// What stands for a pad that sends or listens on such a line. `None` where usual values have to do.
    pub fn taken(&self, advisor: &Advisor, pad: PadRef, side: Side, traffic: &Traffic) -> Option<Taken> {
        let (found, component, fit) = self.file_of(pad.part)?;
        let file = &found.file;
        let part = advisor.roles.part(pad);
        let number = &part.pads[pad.pad as usize].number;
        let place = |m: &Model| file.models.iter().position(|o| std::ptr::eq(o, m));
        let pin = component.pin(number).filter(|_| !fit.is_list);
        let way = pin.map(|p| file.way(component, p, self.choices.corner));
        let done = |model: usize, because| {
            Some(Taken { file: file.clone(), model, because, way, corner: self.choices.corner })
        };
        if let Some(said) = self.choices.pins.get(&format!("{}.{number}", part.reference)) {
            return done(place(file.model(said)?)?, Because::Said);
        }
        let all: Vec<usize> = match pin {
            Some(pin) => file.choices(pin).iter().filter_map(|c| place(c.0)).collect(),
            None if fit.is_list => (0..file.models.len()).collect(),
            None => return None,
        };
        let is_right = |m: &usize| if side == Side::Hears { file.models[*m].kind.hears() } else { file.models[*m].kind.sends() };
        let all: Vec<usize> = all.into_iter().filter(is_right).collect();
        if let ([only], Some(_)) = (all.as_slice(), pin) {
            return done(*only, Because::Only);
        }
        let net = advisor.intent.net(advisor.roles.part(pad).pads[pad.pad as usize].net);
        let (is_memory, is_pair) = (matches!(net.bus, Bus::Memory(_)), net.partner.is_some());
        // A list has models for everything, but not what makes a pair of them.
        if fit.is_list && is_pair && !is_memory {
            return None;
        }
        // Nobody says on which of its supplies a chip has its quick pairs.
        let volts = if is_pair { None } else { supply_of(advisor, part, traffic) };
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut near: Vec<(bool, f64, usize)> = Vec::new();
        for m in all {
            let strength = known.entry((fit.file, m, side == Side::Hears));
            let Some(s) = *strength.or_insert_with(|| Strength::of(file, &file.models[m], self.choices.corner, side)) else { continue };
            let is_off = volts.is_some_and(|v| (s.supply - v).abs() > VOLTS * v);
            near.push((is_off, s.far(side, traffic, is_pair), m));
        }
        if !fit.is_list && !is_memory {
            // The first that runs at these volts.
            let first = near.iter().find(|n| !n.0).or(near.first())?;
            return done(first.2, Because::First);
        }
        // Of equal ones the first.
        let best = near.iter().min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
        // A list has models for everything. If none of them is like the line, a person has to say it.
        if fit.is_list && (best.0 || best.1 > FAR.ln()) {
            return None;
        }
        done(best.2, Because::Nearest)
    }

    /// A pin at work, which takes some milliseconds, so it is kept.
    pub(crate) fn worked(&self, taken: Taken, side: Side) -> Option<Arc<Worked>> {
        let file = self.files.iter().position(|f| Arc::ptr_eq(&f.file, &taken.file))?;
        let key = (file, taken.model, side == Side::Hears);
        let known = || self.worked.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(w) = known().get(&key) {
            return w.clone();
        }
        let new = Worked::new(taken, side).map(Arc::new);
        known().entry(key).or_insert(new).clone()
    }

    /// Whether a pin can send and whether it can listen, if the file knows it.
    pub fn can(&self, advisor: &Advisor, pad: PadRef) -> Option<[bool; 2]> {
        let (found, component, fit) = self.file_of(pad.part)?;
        let pin = component.pin(&advisor.roles.pad(pad).number).filter(|p| !fit.is_list && p.is_signal())?;
        let all = found.file.choices(pin);
        (!all.is_empty()).then(|| [all.iter().any(|m| m.0.kind.sends()), all.iter().any(|m| m.0.kind.hears())])
    }

    /// Everything that a pin can be on such a line, with the words of the maker. Of a list without pins it is what runs
    /// at the volts of the line.
    fn settings(&self, advisor: &Advisor, pad: PadRef, traffic: &Traffic) -> Vec<(String, String)> {
        let Some((found, component, fit)) = self.file_of(pad.part) else { return Vec::new() };
        let part = advisor.roles.part(pad);
        let number = &part.pads[pad.pad as usize].number;
        let of_list = || {
            let volts = supply_of(advisor, part, traffic);
            let is_right = |m: &&Model| {
                let supply = m.supply.or(m.pullup_from).map(|v| v.at(self.choices.corner));
                volts.is_none_or(|v| supply.is_none_or(|s| (s - v).abs() <= VOLTS * v))
            };
            found.file.models.iter().filter(is_right).map(|m| (m.name.clone(), String::new())).collect()
        };
        match component.pin(number).filter(|_| !fit.is_list) {
            Some(pin) => found.file.choices(pin).iter().map(|(m, says)| (m.name.clone(), (*says).to_owned())).collect(),
            None if fit.is_list => of_list(),
            None => Vec::new(),
        }
    }
}

impl Strength {
    fn of(file: &File, model: &Model, corner: Corner, side: Side) -> Option<Strength> {
        let still = if side == Side::Hears { side } else { Side::Still };
        let b = Buffer::new(file, model, corner, still).ok()?;
        let middle = b.supply / 2.0;
        let (mut swing, mut ends) = (0.0, f64::INFINITY);
        if side == Side::Hears {
            ends = 1.0 / b.amps(middle, [0.0; 2]).1.max(1e-9);
        } else {
            swing = b.volts(b.rest(true), 50.0, middle) - b.volts(b.rest(false), 50.0, middle);
        }
        Some(Strength { supply: b.supply, swing, ends })
    }

    /// How far it is from what is usual on a line, as the logarithm of a factor.
    fn far(&self, side: Side, traffic: &Traffic, is_pair: bool) -> f64 {
        if side == Side::Hears {
            let capped = |o: f64| o.min(OPEN).ln();
            return (capped(self.ends) - capped(traffic.end.unwrap_or(OPEN))).abs();
        }
        // What is fed with more or less than usual has more or less swing, which says nothing about its ohms.
        let volts = if is_pair { traffic.volts / 2.0 } else { self.supply };
        let usual = volts * 50.0 / (50.0 + traffic.ohms);
        (self.swing.max(1e-3) / usual).ln().abs()
    }
}

/// How well the pads of a part are pins of a chip in a file.
struct Pins {
    /// Parts of 1: the pads that are there, the supplies that are supplies there too, the names that are the same.
    are: f64,
    supplies: f64,
    names: f64,
    count: usize,
}

impl Pins {
    fn of(part: &Part, component: &Component, board: &Board) -> Pins {
        let pins: HashMap<String, &ecad_ibis::Pin> = component.pins.iter().map(|p| (p.name.to_ascii_uppercase(), p)).collect();
        let mut seen: Vec<&str> = Vec::new();
        let (mut there, mut supplies, mut right, mut named, mut same) = (0, 0, 0, 0, 0);
        // Pads at ground, pins at ground, and those that are both.
        let mut grounds = [0usize; 3];
        for pad in part.pads.iter().filter(|p| !p.number.is_empty()) {
            if seen.contains(&&*pad.number) {
                continue;
            }
            seen.push(&pad.number);
            let Some(pin) = pins.get(&pad.number.to_ascii_uppercase()) else { continue };
            there += 1;
            let is_power = pin.model.eq_ignore_ascii_case("POWER") || pin.model.eq_ignore_ascii_case("GND");
            let name = &board.nets.get(pad.net.0 as usize).map_or("", |n| n.rsplit('/').next().unwrap_or(n));
            let at_ground = (NetKind::of_name(name) == Some(NetKind::Ground), pin.model.eq_ignore_ascii_case("GND"));
            grounds[0] += usize::from(at_ground.0);
            grounds[1] += usize::from(at_ground.1);
            grounds[2] += usize::from(at_ground.0 && at_ground.1);
            if pad.pin == Some(ecad_schematic::PinKind::PowerIn) || at_ground.0 {
                supplies += 1;
                right += usize::from(is_power);
            } else if pin.is_signal() && !pad.function.is_empty() {
                named += 1;
                same += usize::from(alike_pins(&pin.signal, &pad.function));
            }
        }
        // Old boards do not say what their pads are called. Then the grounds tell, where there are enough of them.
        let either = grounds[0] + grounds[1] - grounds[2];
        if named == 0 && grounds[2] >= GROUNDS && grounds[2] * 20 >= either * 19 {
            (named, same) = (1, 1);
        }
        // Pads that a file has on top, such as the metal below a chip, do no harm.
        let part_of = |a: usize, b: usize| if b == 0 { 0.0 } else { a as f64 / b as f64 };
        let size = component.pins.len().max(1);
        let are = part_of(there, seen.len()) * (size as f64 / seen.len().max(1) as f64).min(1.0);
        Pins { are: if size > seen.len() + seen.len() / 4 + 2 { are * 0.5 } else { are }, supplies: if supplies == 0 { 1.0 } else { part_of(right, supplies) }, names: part_of(same, named), count: seen.len() }
    }

    /// Enough to know a chip by its pins alone.
    fn fit(&self) -> bool {
        self.count >= LEAST && self.are >= PADS && self.supplies >= SUPPLIES && self.names >= NAMES
    }
}

/// Whether pins are named by what they can be set to and not by their place on the chip.
fn is_list_of_models(component: &Component) -> bool {
    let signals = component.pins.iter().filter(|p| p.is_signal());
    let (mut all, mut same) = (0, 0);
    for p in signals {
        all += 1;
        let common = p.signal.chars().zip(p.model.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count();
        same += usize::from(common >= 6);
    }
    all == 0 || same * 2 > all
}

/// `DQ0` and `DQ_0`, `CK#` and `CK_N`.
fn alike_pins(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String {
        let s = s.to_ascii_uppercase().replace(['#', '*', '~'], "N");
        s.chars().filter(char::is_ascii_alphanumeric).collect()
    };
    let (a, b) = (plain(a), plain(b));
    // A pin of a processor has many names in a row.
    a == b || a.len() > 2 && b.contains(&a) || b.len() > 2 && a.contains(&b)
}

/// How much a name of a chip in a file is one on the board: 1 for the same, 0 for another chip.
pub(crate) fn alike(theirs: &str, ours: &str) -> f64 {
    let plain = |s: &str| -> Vec<char> { s.chars().filter(char::is_ascii_alphanumeric).collect() };
    let (a, b) = (plain(theirs), plain(ours));
    let short = a.len().min(b.len());
    // A small `x` stands for any letter in names of families.
    let is_same = |(x, y): &(&char, &char)| x.eq_ignore_ascii_case(y) || **x == 'x' || **y == 'x';
    let common = a.iter().zip(&b).take_while(is_same).count();
    let is_enough = common == short && short >= 5 || common >= 8 && common * 10 >= short * 7;
    // Without a digit it is a word and no chip.
    let has_digit = a[..common].iter().any(char::is_ascii_digit);
    if is_enough && has_digit { common as f64 / a.len().max(b.len()) as f64 } else { 0.0 }
}

/// All that a part on the board is called.
pub(crate) fn names_of(board: &Board, part: usize) -> Vec<String> {
    let f = &board.footprints[part];
    let is_number = |field: &str| {
        let field = field.to_ascii_lowercase();
        ["mpn", "part number", "partnumber", "part_number", "part no", "manufacturer_part", "mfr", "mfg", "manf#", "sim.name"].iter().any(|w| field.contains(w))
    };
    let fields = f.texts.iter().filter(|t| t.field.as_deref().is_some_and(is_number)).map(|t| t.text.trim().to_owned());
    let mut out: Vec<String> = std::iter::once(f.value().to_owned()).chain(fields).filter(|n| !n.is_empty()).collect();
    out.dedup();
    out
}

/// The volts that a chip has on a line: those that are usual there if it is fed with them, else the most it gets.
fn supply_of(advisor: &Advisor, part: &Part, traffic: &Traffic) -> Option<f64> {
    let is_supply = |p: &&ecad_roles::Pad| advisor.roles.kind(p.net) == NetKind::Supply;
    let volts: Vec<f64> = part.pads.iter().filter(is_supply).filter_map(|p| advisor.intent.net(p.net).volts).filter(|v| *v > 0.0).collect();
    let usual = traffic.volts;
    if volts.is_empty() || volts.iter().any(|v| (v - usual).abs() <= VOLTS * usual) {
        return Some(usual);
    }
    volts.into_iter().filter(|v| *v < 6.0).max_by(f64::total_cmp).or(Some(usual))
}

/// All files below a folder that can be such models.
fn gather(folder: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let mut all: Vec<PathBuf> = all.flatten().map(|e| e.path()).collect();
    all.sort();
    for path in all {
        if out.len() >= MOST {
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if deep > 0 && !["target", "node_modules"].contains(&&*name) {
                gather(&path, deep - 1, out);
            }
        } else if name.ends_with(".ibs") || name.ends_with(".zip") && ecad_ibis::is_inside(&path) {
            out.push(path);
        }
    }
}

#[derive(Debug, Default)]
struct Kept {
    files: Vec<Arc<File>>,
    failed: Vec<String>,
}

type Seen = HashMap<(PathBuf, SystemTime, u64), Arc<Kept>>;

/// Files that were read stay in memory, as some have 40 MB.
fn opened(path: &Path) -> std::io::Result<Arc<Kept>> {
    static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);
    let about = std::fs::metadata(path)?;
    let key = (path.to_owned(), about.modified()?, about.len());
    let seen = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(kept) = seen().get(&key) {
        return Ok(kept.clone());
    }
    let new = ecad_ibis::open(path)?;
    let new = Arc::new(Kept { files: new.files.into_iter().map(Arc::new).collect(), failed: new.failed });
    seen().insert(key, new.clone());
    Ok(new)
}

/// A chip with fast or plain logic lines, and what stands for its pins.
#[derive(Clone, Debug)]
pub struct Chip {
    pub part: u32,
    /// What it is called on the board, the best name first.
    pub names: Vec<String>,
    pub groups: Vec<Group>,
}


/// Pins of a chip that do the same.
#[derive(Clone, Debug)]
pub struct Group {
    pub bus: Bus,
    pub sends: Option<PinModel>,
    pub hears: Option<PinModel>,
    pub pins: Vec<(ecad_board::NetId, PadRef)>,
    /// What they can be set to, with the words of the maker.
    pub choices: Vec<(String, String)>,
}

/// What a model comes down to in a few numbers.
#[derive(Clone, PartialEq, Debug)]
pub struct PinModel {
    pub model: String,
    pub because: Because,
    /// Of one that sends: ohms, volts from a zero to a one without load, seconds from 10 % to 90 %.
    pub ohms: f64,
    pub volts: f64,
    pub edge: f64,
    /// Of one that listens, if it ends the line.
    pub end: Option<f64>,
    /// In farads.
    pub holds: f64,
}

impl Models {
    /// All chips that have something to do with fast signals or plain logic, by reference.
    pub fn chips(&self, advisor: &Advisor, board: &Board) -> Vec<Chip> {
        let mut out: Vec<Chip> = Vec::new();
        for (i, part) in advisor.roles.parts.iter().enumerate() {
            if !matches!(part.kind, Kind::Chip | Kind::Crystal) {
                continue;
            }
            let i = i as u32;
            let mut groups: Vec<Group> = Vec::new();
            for (k, pad) in part.pads.iter().enumerate() {
                let Some(net) = advisor.intent.nets.get(pad.net.0 as usize) else { continue };
                let usual = advisor.intent.line(pad.net).iter().find_map(|&n| Traffic::of(advisor.intent.net(n).bus, None));
                let usual = usual.or_else(|| (net.bus == Bus::Clock).then(|| Traffic::of(Bus::Spi, None)).flatten());
                let Some(traffic) = usual else { continue };
                let pad = PadRef { part: i, pad: k as u32 };
                let one = |side: Side| {
                    let w = crate::pins::worked(Some(self), advisor, pad, side, &traffic)?;
                    let (model, because) = (w.taken.model().name.clone(), w.taken.because);
                    Some(PinModel { model, because, ohms: w.ohms, volts: w.volts, edge: w.edge, end: w.end, holds: w.buffer.farads })
                };
                let (sends, hears, at) = (one(Side::Sends), one(Side::Hears), (part.pads[k].net, pad));
                let choices = self.settings(advisor, pad, &traffic);
                let is_same = |g: &&mut Group| g.bus.needs().name == net.bus.needs().name && g.sends == sends && g.hears == hears && g.choices == choices;
                match groups.iter_mut().find(is_same) {
                    Some(g) => g.pins.push(at),
                    None => groups.push(Group { bus: net.bus, sends, hears, pins: vec![at], choices }),
                }
            }
            if !groups.is_empty() {
                out.push(Chip { part: i, names: names_of(board, i as usize), groups });
            }
        }
        out.sort_by(|a, b| {
            let count = |c: &Chip| c.groups.iter().map(|g| g.pins.len()).sum::<usize>();
            let name = |c: &Chip| advisor.roles.parts[c.part as usize].reference.clone();
            count(b).cmp(&count(a)).then(name(a).cmp(&name(b)))
        });
        out
    }
}
