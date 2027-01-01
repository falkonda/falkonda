//! Gives a part the model that its maker offers as a file. The pins of model and symbol find each other by their
//! names, or by what the maker wrote above the model.

use ecad_say::{Said, say};
use crate::fields::{DEVICE, LIBRARY, NAME, PARAMS, PINS, SUBTYPE, UNITS};
use crate::kind::Family;
use crate::library::Library;
use crate::sources::Sources;
use ecad_schematic::{Design, EditAll, EditError, PinKind};
use ecad_sexpr::NodeId;
use ecad_spice::decode;
use std::collections::HashSet;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

/// Where models from elsewhere go, beside the schematic.
const FOLDER: &str = "models";
/// What undo calls it.
pub const LABEL: &str = "Give a model";
/// How deep files may name each other.
const DEEP: usize = 8;

/// A model of a file, as it could be used for a part.
#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    /// What the file calls it.
    pub name: String,
    pub joints: Vec<Joint>,
    /// The pins of the symbol that can be chosen. Of a package with the model once for each unit, those of the
    /// first unit and the ones for all.
    pub sockets: Vec<Socket>,
    /// Whether each unit gets a model of its own.
    pub repeats: bool,
    device: String,
    subtype: String,
    is_like_part: bool,
    /// How likely it is what the file is for, and not only a piece of another model there.
    rank: u8,
}

/// A pin of the model.
#[derive(Clone, PartialEq, Debug)]
pub struct Joint {
    pub name: String,
    /// What the maker says about it. Empty if nothing.
    pub says: String,
    /// The pin of the symbol, by its place in [`Offer::sockets`].
    pub socket: Option<usize>,
    /// Whether somebody said that it stays open, as the part has no such pin.
    pub is_open: bool,
}

/// A pin of the symbol.
#[derive(Clone, PartialEq, Debug)]
pub struct Socket {
    pub number: String,
    pub name: String,
    unit: u32,
    is_supply: bool,
    is_output: bool,
}

/// Whether a maker has locked a file for one program.
pub(crate) fn is_locked(text: &str) -> bool {
    const MARKS: [&str; 4] = ["$CDNENCSTART", "$ENCRYPTED", "LTSPICE ENCRYPTED", ".PROT"];
    let marks = |line: &str| {
        let line = line.trim_start_matches(['*', ' ']).to_ascii_uppercase();
        MARKS.iter().any(|m| line.starts_with(m))
    };
    text.lines().take(400).any(marks)
}

/// The models of a file that could be for a part, the most likely one first.
pub fn offers(file: &Path, design: &Design, part: usize) -> Result<Vec<Offer>, Said> {
    let shown = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ibs")) {
        return Err(say!("{shown} describes the pins of a chip for fast signals (IBIS), not what the chip does"));
    }
    let sources = Sources::beside(file.parent().unwrap_or(Path::new("")));
    let bytes = sources.read(file).map_err(|e| say!("can't read {shown}: {e}"))?;
    let text = decode(bytes);
    if is_locked(&text) {
        return Err(say!("{shown} is locked by its maker, so that only one program can read it. Ask for a file without encryption"));
    }
    let library = Library::read(file, &sources).map_err(|e| say!("can't read {shown}: {e}"))?;
    if library.models.is_empty() {
        return Err(say!("{shown} has no model for SPICE in it"));
    }
    let owner = &design.parts[part];
    let symbol = design.symbol(owner);
    let lib = design.page(owner.sheet).lib(symbol).ok_or(say!("this part has no symbol"))?;
    let mut sockets: Vec<Socket> = Vec::new();
    for p in lib.pins.iter().filter(|p| p.body <= 1 && p.kind != PinKind::NoConnect) {
        if !sockets.iter().any(|s| s.number == p.number) {
            let is_supply = matches!(p.kind, PinKind::PowerIn | PinKind::PowerOut);
            let is_output = matches!(p.kind, PinKind::Output | PinKind::OpenCollector | PinKind::TriState);
            sockets.push(Socket { number: p.number.clone(), name: p.name.clone(), unit: p.unit, is_supply, is_output });
        }
    }
    let value = owner.value.to_uppercase();
    let used = used(&text);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_uppercase();
    let mut all: Vec<Offer> = Vec::new();
    for (name, model) in &library.models {
        let is_sub = model.kind.family == Family::Subcircuit;
        let nodes: Vec<String> = match is_sub {
            true => model.pins.iter().map(|p| p.name.clone()).collect(),
            false => model.kind.table().pins.iter().map(|p| p.trim_matches(['<', '>']).to_owned()).collect(),
        };
        let says = if is_sub { labels(&text, name, &nodes) } else { vec![String::new(); nodes.len()] };
        let joints = nodes.into_iter().zip(says).map(|(name, says)| Joint { name, says, socket: None, is_open: false }).collect();
        let upper = name.to_uppercase();
        // `LM358` for an `LM358DR`, and the other way round.
        let is_like_part = upper.len() >= 3 && value.contains(&upper) || value.len() >= 3 && upper.contains(&value);
        let mut offer = Offer {
            name: name.clone(),
            joints,
            sockets: sockets.clone(),
            repeats: false,
            device: if is_sub { "SUBCKT".to_owned() } else { model.kind.device.to_owned() },
            subtype: if is_sub { String::new() } else { model.kind.subtype.to_owned() },
            is_like_part,
            rank: 0,
        };
        offer.rank = 2 * u8::from(used.contains(&upper)) + u8::from(!stem.contains(&upper) && !upper.contains(&stem));
        if is_sub && lib.units > 1 && model.parameters.is_empty() {
            offer.pair_units(lib.units);
        } else {
            offer.pair();
        }
        all.push(offer);
    }
    let open = |o: &Offer| o.joints.iter().filter(|j| j.socket.is_none()).count();
    all.sort_by_key(|o| (!o.is_like_part, o.rank, o.device != "SUBCKT", open(o)));
    Ok(all)
}

/// The words of all lines but comments and heads: what a model there is made of.
fn used(text: &str) -> HashSet<String> {
    let is_inside = |line: &&str| !line.trim_start().starts_with(['*', '.', ';']);
    let words = |line: &str| line.split_whitespace().skip(1).map(str::to_uppercase).collect::<Vec<String>>();
    text.lines().filter(is_inside).flat_map(words).collect()
}

impl Socket {
    /// `3 IN+`.
    pub fn words(&self) -> String {
        let name = if self.name == "~" { "" } else { &self.name };
        format!("{} {name}", self.number).trim_end().to_owned()
    }
}

impl Offer {
    /// Joins a pin of the model with one of the symbol, by its number, or leaves it open for `-`. No other one
    /// stays joined with it.
    pub fn join(&mut self, joint: &str, number: &str) -> Result<(), Said> {
        let of = |j: &Joint| j.name.eq_ignore_ascii_case(joint);
        let at = self.joints.iter().position(of).ok_or_else(|| say!("the model has no pin '{joint}'"))?;
        if number == "-" {
            self.leave_open(at);
            return Ok(());
        }
        let socket = self.sockets.iter().position(|s| s.number == number);
        self.put(at, socket.ok_or_else(|| say!("the part has no pin {number}"))?);
        Ok(())
    }

    /// The same by their places.
    pub fn put(&mut self, joint: usize, socket: usize) {
        self.joints.iter_mut().filter(|j| j.socket == Some(socket)).for_each(|j| j.socket = None);
        (self.joints[joint].socket, self.joints[joint].is_open) = (Some(socket), false);
        // What was found for one unit doesn't hold for a pin of another one.
        let first = |i: usize| self.sockets[i].unit;
        let mut own = self.joints.iter().filter_map(|j| j.socket).filter(|&i| !self.is_shared(i)).map(first);
        let unit = own.next();
        self.repeats &= own.all(|u| Some(u) == unit);
    }

    pub fn leave_open(&mut self, joint: usize) {
        (self.joints[joint].socket, self.joints[joint].is_open) = (None, true);
        self.repeats = false;
    }

    /// Whether all pins of the model have one of the symbol, or are left open.
    pub fn is_whole(&self) -> bool {
        self.joints.iter().all(|j| j.socket.is_some() || j.is_open)
    }

    /// Finds the pin of the symbol for each of the model.
    fn pair(&mut self) {
        let all: Vec<usize> = (0..self.sockets.len()).collect();
        self.pair_among(&all);
    }

    fn pair_among(&mut self, among: &[usize]) {
        let free = |joints: &[Joint], i: usize| !joints.iter().any(|j| j.socket == Some(i));
        let is_diode = self.device == "D";
        let role = |text: &str| match (role(text), is_diode) {
            (r, true) if r == "C" || r == "CATHODE" => "K".to_owned(),
            (r, true) if r == "ANODE" => "A".to_owned(),
            (r, _) => r,
        };
        let has_pair = self.sockets.iter().any(|s| role(&s.name) == "IN-") || self.joints.iter().any(|j| role(&j.says) == "IN-" || role(&j.name) == "IN-");
        // First by what they are called, then by what they are for.
        for step in 0..3 {
            for at in 0..self.joints.len() {
                if self.joints[at].socket.is_some() {
                    continue;
                }
                let j = &self.joints[at];
                let own: Vec<String> = [&j.says, &j.name].into_iter().map(|t| role(t)).filter(|r| !r.is_empty()).collect();
                let fits = |&&i: &&usize| {
                    let s = &self.sockets[i];
                    let theirs = role(&s.name);
                    let is_same = match step {
                        0 => s.name.eq_ignore_ascii_case(&j.name) && !s.name.is_empty() && s.name != "~",
                        1 => own.contains(&theirs),
                        // A chip with one supply has its ground where another one has the lower supply, and one
                        // without a second input is fed by its only one.
                        _ => {
                            let both = |all: &[&str]| all.contains(&&*theirs) && own.iter().any(|o| all.contains(&&**o));
                            both(&["GND", "V-"]) || !has_pair && both(&["IN", "IN+", "V+"])
                        }
                    };
                    is_same && free(&self.joints, i)
                };
                let found = among.iter().find(fits).copied();
                self.joints[at].socket = found;
            }
        }
        // The output of an amplifier has no name on most symbols.
        let is_out = |j: &Joint| j.socket.is_none() && [&j.says, &j.name].into_iter().any(|t| role(t) == "OUT");
        let outs: Vec<usize> = among.iter().copied().filter(|&i| self.sockets[i].is_output && free(&self.joints, i)).collect();
        if let ([i], Some(at)) = (&outs[..], self.joints.iter().position(is_out)) {
            self.joints[at].socket = Some(*i);
        }
        // A maker who says nothing may have numbered them as the package does.
        let is_silent = |j: &Joint| j.says.is_empty() && j.name.bytes().all(|b| b.is_ascii_digit());
        if self.joints.iter().all(|j| is_silent(j) && j.socket.is_none()) {
            for j in &mut self.joints {
                j.socket = among.iter().find(|&&i| self.sockets[i].number == j.name).copied();
            }
            if self.joints.iter().any(|j| j.socket.is_none()) {
                self.joints.iter_mut().for_each(|j| j.socket = None);
            }
        }
        // The last one can only go to the last one.
        let open: Vec<usize> = (0..self.joints.len()).filter(|&j| self.joints[j].socket.is_none()).collect();
        let left: Vec<usize> = among.iter().copied().filter(|&i| free(&self.joints, i)).collect();
        if let ([j], [i]) = (&open[..], &left[..]) {
            self.joints[*j].socket = Some(*i);
        }
    }

    /// The same for a package with several units: either one model has all of it, or each unit has one.
    fn pair_units(&mut self, units: u32) {
        let mut whole = self.clone();
        whole.pair();
        let of = |unit: u32| -> Vec<usize> {
            (0..self.sockets.len()).filter(|&i| self.sockets[i].unit == unit).collect()
        };
        // Pins for the supply stand in a unit of their own, or at each of them.
        let is_supply = |unit: u32| of(unit).iter().all(|&i| self.sockets[i].is_supply);
        let Some(first) = (1..=units).find(|&u| !of(u).is_empty() && !is_supply(u)) else { return *self = whole };
        let shared: Vec<usize> = (0..=units).filter(|&u| u == 0 || is_supply(u)).flat_map(of).collect();
        let mut one = self.clone();
        let mut among = of(first);
        among.extend(&shared);
        one.pair_among(&among);
        let is_several = (1..=units).filter(|&u| !of(u).is_empty() && !is_supply(u)).count() > 1;
        if is_several && self.joints.len() < self.sockets.len() && one.is_whole() {
            one.repeats = true;
            *self = one;
        } else {
            *self = whole;
        }
    }

    /// The pin of another unit that does the same as one of the first.
    fn in_unit(&self, socket: usize, unit: u32) -> usize {
        let own = &self.sockets[socket];
        let of = |unit: u32| (0..self.sockets.len()).filter(move |&i| self.sockets[i].unit == unit);
        // Several may have the same name, or none.
        let is_same = |&i: &usize| self.sockets[i].name == own.name;
        let same = of(unit).filter(is_same).nth(of(own.unit).filter(is_same).position(|i| i == socket).unwrap_or(0));
        let place = of(own.unit).position(|i| i == socket).unwrap_or(0);
        same.or(of(unit).nth(place)).unwrap_or(socket)
    }

    /// Whether a pin of the symbol is for all units.
    fn is_shared(&self, socket: usize) -> bool {
        let unit = self.sockets[socket].unit;
        unit == 0 || self.sockets.iter().filter(|s| s.unit == unit).all(|s| s.is_supply)
    }

    /// The fields that a symbol needs for it, for the unit that it is. `library` is the file as the project
    /// calls it.
    pub fn fields(&self, library: &str, unit: u32) -> Vec<(&'static str, String)> {
        let mut pins: Vec<String> = Vec::new();
        let mut shared: Vec<&str> = Vec::new();
        for j in &self.joints {
            let number = match j.socket {
                // Nothing is there, so that no other pin gets it by its place.
                None if self.repeats => continue,
                None => "~",
                Some(i) if self.repeats && self.is_shared(i) => {
                    shared.push(&j.name);
                    if self.sockets[i].unit != 0 && self.sockets[i].unit != unit {
                        continue;
                    }
                    &self.sockets[i].number
                }
                Some(i) if self.repeats => {
                    let is_supply = self.sockets.iter().filter(|s| s.unit == unit).all(|s| s.is_supply);
                    if is_supply {
                        continue;
                    }
                    &self.sockets[self.in_unit(i, unit)].number
                }
                Some(i) => &self.sockets[i].number,
            };
            pins.push(format!("{number}={}", j.name));
        }
        let units = if self.repeats { format!("mode=repeat shared={}", shared.join(",")) } else { String::new() };
        vec![
            (DEVICE, self.device.clone()),
            (SUBTYPE, self.subtype.clone()),
            (LIBRARY, library.to_owned()),
            (NAME, self.name.clone()),
            (PINS, pins.join(" ")),
            (PARAMS, String::new()),
            (UNITS, units),
        ]
    }
}

/// The fields that take a model away again, so that the part gets its usual one.
pub fn no_model() -> Vec<(&'static str, String)> {
    [DEVICE, SUBTYPE, LIBRARY, NAME, PINS, PARAMS, UNITS].map(|name| (name, String::new())).to_vec()
}

/// Page, symbol, and what its fields will be.
pub type Fields = (usize, NodeId, Vec<(&'static str, String)>);

/// What changes in all symbols of a part. `with` gets the unit of each.
pub fn fields(design: &Design, part: usize, with: impl Fn(u32) -> Vec<(&'static str, String)>) -> Vec<Fields> {
    let reference = design.parts[part].reference.clone();
    let mut all: Vec<Fields> = Vec::new();
    for p in design.parts.iter().filter(|p| p.reference == reference) {
        let symbol = design.symbol(p);
        let page = design.sheets[p.sheet].page;
        // One symbol can stand for parts on several sheets.
        if all.iter().any(|a| (a.0, a.1) == (page, symbol.node)) {
            continue;
        }
        let has = |name: &str| symbol.fields.iter().any(|f| f.name == name);
        let fields: Vec<_> = with(p.unit).into_iter().filter(|(name, value)| !value.is_empty() || has(name)).collect();
        all.push((page, symbol.node, fields));
    }
    all
}

pub fn write(edit: &mut EditAll, all: Vec<Fields>) -> Result<(), EditError> {
    for (page, node, fields) in all {
        for (name, value) in fields {
            match value.is_empty() {
                true => edit.page(page).drop_field(node, name)?,
                false => edit.page(page).set_field(node, name, &value)?,
            }
        }
    }
    Ok(())
}

/// The file with the model of a part, if it has one of its own.
pub fn library_of(design: &Design, part: usize) -> Option<String> {
    let part = &design.parts[part];
    let symbol = design.symbol(part);
    let field = symbol.fields.iter().find(|f| f.name == LIBRARY)?;
    Some(design.symbol_value(symbol, &field.value, part.sheet)).filter(|f| !f.is_empty())
}

/// Puts a file beside the schematic, with those that it names, unless it is there already. Gives its name for the
/// schematic.
pub fn bring(file: &Path, folder: &Path) -> std::io::Result<String> {
    if let (Ok(own), Ok(home)) = (file.canonicalize(), folder.canonicalize())
        && let Ok(inside) = own.strip_prefix(&home)
    {
        return Ok(inside.to_string_lossy().replace('\\', "/"));
    }
    let to = folder.join(FOLDER);
    let name = file.file_name().ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
    let new = copy(file, &to.join(name))?;
    let mut seen = HashSet::from([file.to_owned()]);
    let mut next = vec![(file.to_owned(), 0)];
    while let Some((from, deep)) = next.pop().filter(|n| n.1 < DEEP) {
        for name in included(&decode(std::fs::read(&from)?)) {
            // Only what lies beside it: a file with `..` in its name would leave the folder.
            let is_plain = Path::new(&name).components().all(|c| matches!(c, std::path::Component::Normal(_)));
            let other = from.parent().unwrap_or(Path::new("")).join(&name);
            if is_plain && other.is_file() && seen.insert(other.clone()) {
                let place = to.join(&name);
                std::fs::create_dir_all(place.parent().unwrap_or(&to))?;
                if !place.exists() {
                    std::fs::copy(&other, &place)?;
                }
                next.push((other, deep + 1));
            }
        }
    }
    let name = new.file_name().unwrap_or_default().to_string_lossy();
    Ok(format!("{FOLDER}/{name}"))
}

/// Copies a file. Another one that has the name already stays as it is.
fn copy(from: &Path, to: &Path) -> std::io::Result<PathBuf> {
    let bytes = std::fs::read(from)?;
    std::fs::create_dir_all(to.parent().unwrap_or(Path::new("")))?;
    let stem = to.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let end = to.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut place = to.to_owned();
    for count in 2.. {
        match std::fs::read(&place) {
            Ok(old) if old == bytes => return Ok(place),
            Ok(_) => place = to.with_file_name(format!("{stem}-{count}{end}")),
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    std::fs::write(&place, bytes)?;
    Ok(place)
}

/// The files that a library names.
fn included(text: &str) -> Vec<String> {
    let name = |line: &str| {
        let (command, rest) = line.trim().split_once(char::is_whitespace)?;
        let is_one = [".include", ".inc", ".incl", ".lib"].iter().any(|c| command.eq_ignore_ascii_case(c));
        let rest = rest.trim().trim_matches(['"', '\'']);
        (is_one && !rest.is_empty()).then(|| rest.replace('\\', "/"))
    };
    text.lines().filter_map(name).collect()
}

/// What a pin is for, whatever it is called: `IN+` for `+INPUT`, `non-inverting input` or `VIN+`.
fn role(text: &str) -> String {
    let upper = text.to_uppercase();
    let plain: String = upper.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-')).collect();
    let bare = plain.replace(['+', '-'], "");
    let has = |words: &[&str]| words.iter().any(|w| bare.contains(w));
    // Not `feedback for the inverting input`, which is another pin.
    match &*bare {
        "NONINVERTINGINPUT" | "NONINVERTING" | "NONINVINPUT" | "NONINV" => return "IN+".to_owned(),
        "INVERTINGINPUT" | "INVERTING" | "INVINPUT" => return "IN-".to_owned(),
        _ => {}
    }
    if has(&["SUPPLY", "POWER", "RAIL"]) {
        if has(&["POS"]) || plain.starts_with('+') || plain.ends_with('+') || has(&["VCC", "VDD"]) {
            return "V+".to_owned();
        }
        if has(&["NEG"]) || plain.starts_with('-') || plain.ends_with('-') || has(&["VEE", "VSS"]) {
            return "V-".to_owned();
        }
    }
    let role = match &*plain {
        "+" | "IN+" | "+IN" | "INP" | "INPUT+" | "+INPUT" | "VIN+" | "+VIN" | "VINP" | "INPLUS" | "NI" | "IN+IN" => "IN+",
        "-" | "IN-" | "-IN" | "INN" | "INM" | "INPUT-" | "-INPUT" | "VIN-" | "-VIN" | "VINN" | "VINM" | "INMINUS" | "INV" => "IN-",
        "V+" | "+V" | "VCC" | "VDD" | "VS+" | "+VS" | "VCC+" | "+VCC" | "VDD+" | "VSP" | "VP" | "VPOS" | "VPLUS" | "VSPLUS" | "V+VCC" => "V+",
        "V-" | "-V" | "VEE" | "VSS" | "VS-" | "-VS" | "VCC-" | "-VCC" | "VSM" | "VN" | "VNEG" | "VMINUS" | "VSMINUS" | "V-VEE" => "V-",
        "GND" | "GROUND" | "0" | "VGND" | "AGND" | "COM" | "COMMON" => "GND",
        "OUT" | "OUTPUT" | "VOUT" | "VO" | "O" => "OUT",
        "IN" | "INPUT" | "VIN" | "VI" => "IN",
        "ADJ" | "ADJUST" => "ADJ",
        "COLLECTOR" => "C",
        "BASE" => "B",
        "EMITTER" => "E",
        "GATE" => "G",
        "DRAIN" => "D",
        "SOURCE" => "S",
        "ANODE" => "A",
        "CATHODE" | "KATHODE" => "K",
        "ENABLE" | "ON" => "EN",
        "FEEDBACK" => "FB",
        other => other,
    };
    role.to_owned()
}

/// What the maker wrote about the nodes of a subcircuit in the comment above it, in their order.
fn labels(text: &str, name: &str, nodes: &[String]) -> Vec<String> {
    let none = vec![String::new(); nodes.len()];
    let lines: Vec<&str> = text.lines().collect();
    let is_it = |line: &&str| {
        let mut words = line.split_whitespace();
        words.next().is_some_and(|w| w.eq_ignore_ascii_case(".subckt")) && words.next().is_some_and(|w| w.eq_ignore_ascii_case(name))
    };
    let Some(at) = lines.iter().position(is_it) else { return none };
    let is_comment = |line: &&&str| line.trim_start().starts_with('*') || line.trim().is_empty();
    let mut above: Vec<&str> = lines[..at].iter().rev().take_while(is_comment).take(80).copied().collect();
    above.reverse();
    let after = lines[at + 1..].iter().skip_while(|l| l.trim_start().starts_with('+')).take_while(is_comment).take(80);
    let below: Vec<&str> = after.copied().collect();
    let body = |l: &&str| l.trim().trim_start_matches('*').trim_end_matches('*').to_owned();
    [&above, &below]
        .into_iter()
        .find_map(|all| {
            let all: Vec<String> = all.iter().map(body).filter(|l| !l.trim().is_empty()).collect();
            ladder(&all, nodes.len())
                .or_else(|| below_each_other(&all, nodes))
                .or_else(|| in_order(&all, nodes.len()))
                .or_else(|| last_line(&all, nodes.len()))
                .or_else(|| one_by_one(&all, nodes))
        })
        .unwrap_or(none)
}

/// Names on steps, with bars that lead down to the nodes:
///
/// ```text
/// connections: non-inverting input
///              | inverting input
///              | | output
/// ```
fn ladder(lines: &[String], count: usize) -> Option<Vec<String>> {
    let bars = |l: &str| l.matches('|').count();
    let first = lines.iter().position(|l| bars(l) == 1 && l.trim_start().starts_with('|'))?;
    let head = lines.get(first.checked_sub(1)?)?;
    let head = head.rsplit_once(':').map_or(&head[..], |h| h.1);
    let mut out = vec![head.trim().to_owned()];
    for line in &lines[first..] {
        let text = line.rsplit('|').next().unwrap_or_default().trim();
        if bars(line) != out.len() || text.is_empty() {
            break;
        }
        out.push(text.to_owned());
    }
    (out.len() == count).then_some(out)
}

/// A line of names with the nodes in the line below it. Long ones go on in further pairs of lines.
fn below_each_other(lines: &[String], nodes: &[String]) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for pair in lines.windows(2) {
        let [names, numbers] = [&pair[0], &pair[1]].map(|l| l.split_whitespace().collect::<Vec<&str>>());
        let left = &nodes[out.len().min(nodes.len())..];
        let most = left.len().min(numbers.len()).min(names.len());
        let fits = |k: &usize| numbers[numbers.len() - k..].iter().zip(left).all(|(a, b)| a.eq_ignore_ascii_case(b));
        let Some(k) = (1..=most).rev().find(fits).filter(|k| *k > 1 || nodes.len() == 1) else { continue };
        let named = &names[names.len() - k..];
        if named.iter().all(|n| n.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        out.extend(named.iter().map(|n| (*n).to_owned()));
    }
    (out.len() == nodes.len()).then_some(out)
}

/// `PINOUT ORDER +IN -IN OUT` and `PINOUT ORDER CONTINUED +VS -VS`, without the nodes.
fn in_order(lines: &[String], count: usize) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for line in lines {
        let mut words = line.split_whitespace().peekable();
        let is_one = words.next().is_some_and(|w| w.to_ascii_uppercase().starts_with("PIN"));
        if is_one && words.next().is_some_and(|w| w.trim_end_matches(':').eq_ignore_ascii_case("ORDER")) {
            words.next_if(|w| w.eq_ignore_ascii_case("CONTINUED"));
            out.extend(words.map(str::to_owned));
        }
    }
    (out.len() == count).then_some(out)
}

/// Names right above the nodes themselves. Any sentence could stand there, so some have to be known.
fn last_line(lines: &[String], count: usize) -> Option<Vec<String>> {
    const KNOWN: [&str; 14] = ["IN+", "IN-", "V+", "V-", "GND", "OUT", "IN", "C", "B", "E", "G", "D", "S", "EN"];
    let names: Vec<String> = lines.last()?.split_whitespace().map(str::to_owned).collect();
    let known = names.iter().filter(|n| KNOWN.contains(&&*role(n))).count();
    (names.len() == count && known >= 2 && 3 * known >= count).then_some(names)
}

/// `IN1: Noninverting input 1`, `1 = +IN`, `Pin 3 OUT`, a line for each node.
fn one_by_one(lines: &[String], nodes: &[String]) -> Option<Vec<String>> {
    let mut out = vec![String::new(); nodes.len()];
    for line in lines {
        let line = line.trim().trim_start_matches(['-', ' ']);
        let line = line.get(..4).filter(|s| s.eq_ignore_ascii_case("pin ")).map_or(line, |_| line[4..].trim_start());
        let end = line.find(|c: char| c.is_whitespace() || matches!(c, ':' | '=')).unwrap_or(line.len());
        let text = line[end..].trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '=' | '-')).trim();
        let own = nodes.iter().position(|n| n.eq_ignore_ascii_case(&line[..end]));
        if let Some(i) = own.filter(|&i| out[i].is_empty() && !text.is_empty() && text.len() < 60) {
            out[i] = text.to_owned();
        }
    }
    let known = out.iter().filter(|o| !o.is_empty()).count();
    (known * 2 > nodes.len()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, name: &str, nodes: &str) -> Vec<String> {
        let nodes: Vec<String> = nodes.split(' ').map(str::to_owned).collect();
        labels(text, name, &nodes)
    }

    #[test]
    fn comments_say_what_the_nodes_are() {
        let steps = "* LM1\n* connections:   non-inverting input\n*                | inverting input\n\
                     *                | | positive power supply\n*                | | | output\n\
                     *                | | | |\n.subckt LM1      1 2 3 4\n";
        let said = read(steps, "lm1", "1 2 3 4");
        assert_eq!(said, ["non-inverting input", "inverting input", "positive power supply", "output"]);
        assert_eq!(said.iter().map(|s| role(s)).collect::<Vec<_>>(), ["IN+", "IN-", "V+", "OUT"]);
        let lines = "* BEGIN MODEL AMP\n* PINOUT ORDER +IN -IN CL OUT\n*               1   2  3  33\n\
                     *              +VS -VS\n*               12  9\n*\n.SUBCKT AMP 1 2 3 33 12 9\n";
        assert_eq!(read(lines, "AMP", "1 2 3 33 12 9"), ["+IN", "-IN", "CL", "OUT", "+VS", "-VS"]);
        let bare = "* BEGIN OPAMP MACROMODEL A5\n* PINOUT ORDER  +IN -IN OUT\n* PINOUT ORDER CONTINUED  +VS -VS\n.SUBCKT A5 1 2 3 36 37\n";
        assert_eq!(read(bare, "A5", "1 2 3 36 37"), ["+IN", "-IN", "OUT", "+VS", "-VS"]);
        let above = "* MODELS BY SOMEBODY\n***   NC1 CLMINUS VSMINUS OUT VSPLUS INN INP  ****\n.SUBCKT A9 1 2 3 4 5 6 7\n";
        assert_eq!(read(above, "A9", "1 2 3 4 5 6 7")[4..], ["VSPLUS", "INN", "INP"]);
        assert_eq!(role("Feedback pin for Inverting input"), "FEEDBACKPINFORINVERTINGINPUT");
        let list = "* --- IN1: Noninverting input 1\n* --- OUT1: Output 1\n* --- V+ (VCC): Positive power supply\n.subckt T IN1 OUT1 V+\n";
        assert_eq!(read(list, "T", "IN1 OUT1 V+")[..2], ["Noninverting input 1", "Output 1"]);
        assert_eq!(read("* Revision 2 of 2009\n.subckt T 1 2\n", "T", "1 2"), ["", ""]);
    }

    #[test]
    fn locked_files_are_known() {
        assert!(is_locked("* made by\n$CDNENCSTART\nab12"));
        assert!(!is_locked("* a diode\n.model d d"));
    }

    fn offer(joints: &[(&str, &str)], sockets: &[(&str, &str, u32, bool)]) -> Offer {
        let joint = |&(name, says): &(&str, &str)| Joint { name: name.to_owned(), says: says.to_owned(), socket: None, is_open: false };
        let socket = |&(number, name, unit, is_supply): &(&str, &str, u32, bool)| Socket {
            number: number.to_owned(),
            name: name.to_owned(),
            unit,
            is_supply,
            is_output: name == "~",
        };
        Offer {
            name: "M".to_owned(),
            joints: joints.iter().map(joint).collect(),
            sockets: sockets.iter().map(socket).collect(),
            repeats: false,
            device: "SUBCKT".to_owned(),
            subtype: String::new(),
            is_like_part: false,
            rank: 0,
        }
    }

    fn told(o: &Offer, unit: u32) -> [String; 2] {
        let all = o.fields("models/m.lib", unit);
        [PINS, UNITS].map(|name| all.iter().find(|f| f.0 == name).unwrap().1.clone())
    }

    #[test]
    fn pins_find_each_other() {
        let amp = [("1", "+IN"), ("2", "-IN"), ("3", "V+"), ("4", "V-"), ("5", "OUT")];
        let mut one = offer(&amp, &[("1", "~", 1, false), ("2", "V-", 1, true), ("3", "+", 1, false), ("4", "-", 1, false), ("5", "V+", 1, true)]);
        one.pair();
        assert!(one.is_whole());
        assert_eq!(told(&one, 1), ["3=1 4=2 5=3 2=4 1=5", ""]);
        // A pin that nothing fits is left open, and is told so.
        let mut odd = offer(&[("IN", ""), ("OUT", ""), ("TEMP", ""), ("NR", "")], &[("1", "IN", 1, false), ("2", "OUT", 1, false), ("3", "GND", 1, true)]);
        odd.pair();
        assert_eq!(told(&odd, 1)[0], "1=IN 2=OUT ~=TEMP ~=NR");
        assert!(!odd.is_whole());
        odd.join("temp", "-").unwrap();
        odd.join("nr", "3").unwrap();
        assert!(odd.is_whole());
        assert_eq!(told(&odd, 1)[0], "1=IN 2=OUT ~=TEMP 3=NR");
        // Without a word, the numbers of the package count, if all are there.
        let mut bare = offer(&[("1", ""), ("2", ""), ("3", "")], &[("3", "A", 1, false), ("1", "B", 1, false), ("2", "C", 1, false)]);
        bare.pair();
        assert_eq!(told(&bare, 1)[0], "1=1 2=2 3=3");
    }

    #[test]
    fn each_unit_of_a_package_gets_one() {
        let amp = [("inp", ""), ("inn", ""), ("vcc", ""), ("vee", ""), ("out", "")];
        let pins = [
            ("1", "~", 1, false), ("2", "-", 1, false), ("3", "+", 1, false),
            ("5", "+", 2, false), ("6", "-", 2, false), ("7", "~", 2, false),
            ("4", "V-", 3, true), ("8", "V+", 3, true),
        ];
        let mut two = offer(&amp, &pins);
        two.pair_units(3);
        assert!(two.repeats && two.is_whole());
        let shared = "mode=repeat shared=vcc,vee";
        assert_eq!(told(&two, 1), ["3=inp 2=inn 1=out", shared]);
        assert_eq!(told(&two, 2)[0], "5=inp 6=inn 7=out");
        assert_eq!(told(&two, 3)[0], "8=vcc 4=vee");
    }
}
