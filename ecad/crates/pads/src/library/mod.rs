//! Libraries of parts. PADS keeps footprints, drawings of symbols and types of parts in files of
//! their own, so several files make up one library.

use ecad_say::word;
use crate::binary::library as binary;
use crate::design::{Decal, Design, Label, Owner, Part, PartType, Show, Text};
use crate::logic::design as logic;
use crate::logic::library::{self as kinds, Kind};
use crate::logic::symbol::{self, Maker};
use crate::logic::text as logic_text;
use crate::{PROGRAM, board, text};
use ecad_import::board::{Footprint, Layer, LayerSet, Pad};
use ecad_import::letters::plain;
use ecad_import::schematic::{Field, Symbol};
use ecad_import::{Level, Library, Report};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What a file of a library holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Content {
    /// Footprints: `.d` and `.pd9`.
    Footprints,
    /// The drawings of symbols: `.c` and `.ld9`.
    Drawings,
    /// Types of parts, which say what belongs together: `.p` and `.pt9`.
    Kinds,
    /// Frames, logos and other drawings: `.l` and `.ln9`.
    Lines,
}

/// The usual endings of these files, with what is in them.
pub const ENDINGS: [&str; 8] = ["p", "d", "c", "l", "pt9", "pd9", "ld9", "ln9"];

/// Attributes that a footprint has use for.
const HEIGHT: &str = "Geometry.Height";

/// What a file holds, and whether it is text. `None` if it is no library of PADS. The files that
/// PADS saves itself do not say what is in them, so their name has to.
pub fn content(name: &str, data: &[u8]) -> Option<(Content, bool)> {
    let ending = name.rsplit_once('.').map(|n| n.1.to_ascii_lowercase()).unwrap_or_default();
    let own = match ending.as_str() {
        "pd9" => Some(Content::Footprints),
        "ld9" => Some(Content::Drawings),
        "pt9" => Some(Content::Kinds),
        "ln9" => Some(Content::Lines),
        _ => None,
    };
    if let Some(own) = own.filter(|_| binary::is_library(data)) {
        return Some((own, false));
    }
    let head = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data).trim_ascii_start();
    let rest = head.strip_prefix(b"*PADS-LIBRARY-")?;
    let all = [
        (&b"PCB-DECALS"[..], Content::Footprints),
        (b"SCH-DECALS", Content::Drawings),
        (b"PART-TYPES", Content::Kinds),
        (b"LINE-ITEMS", Content::Lines),
    ];
    all.iter().find(|a| rest.starts_with(a.0)).map(|a| (a.1, true))
}

/// Whether a file is a library, or belongs to one.
pub fn is_one(name: &str, data: &[u8]) -> bool {
    content(name, data).is_some() || Shelf::default().add_bare(data).is_some()
}

/// A label from its name and flags: what to show, and whether it always is to be read from below.
pub(crate) fn label(name: &str, look: Text, flags: i32) -> Label {
    let text = match name {
        "REF-DES" => "Ref.Des.",
        "PART-TYPE" | "PARTTYPE" => "Part Type",
        _ => name,
    };
    let show = match (flags & 0x20 != 0, flags & 0xc0 != 0) {
        (true, true) => Show::Both,
        (true, false) => Show::Value,
        (false, true) => Show::Name,
        _ => Show::Nothing,
    };
    Label { look: Text { text: text.to_owned(), ..look }, show, upright: flags & 0x18 != 0 }
}

/// What several files hold together.
#[derive(Default)]
struct Shelf {
    footprints: Vec<Decal>,
    drawings: BTreeMap<String, logic::Drawing>,
    kinds: Vec<Kind>,
    /// Drawings that are no parts.
    lines: usize,
    /// Things that could not be read, and how many of each.
    odd: BTreeMap<&'static str, usize>,
    without_drawing: Vec<String>,
    without_pins: Vec<String>,
    /// Files with drawings of symbols that nobody can read yet.
    closed: Vec<String>,
}

impl Shelf {
    fn add(&mut self, name: &str, data: &[u8]) -> Option<()> {
        let Some((content, is_text)) = content(name, data) else { return self.add_bare(data) };
        if !is_text {
            return self.add_own(content, name, data);
        }
        let (what, odd) = match content {
            Content::Footprints => {
                let (all, odd) = text::library::footprints(data);
                self.footprints.extend(all);
                ("footprints", odd)
            }
            Content::Drawings => {
                let (all, odd) = kinds::drawings(data);
                for (name, d) in all {
                    self.drawings.entry(name).or_insert(d);
                }
                ("drawings of symbols", odd)
            }
            Content::Kinds => {
                let (all, odd) = kinds::kinds(data);
                self.kinds.extend(all);
                ("types of parts", odd)
            }
            Content::Lines => {
                let mut lines = data.split(|b| *b == b'\n').skip(1);
                self.lines += lines.any(|l| l.len() > 1 && !l.starts_with(b"*")) as usize;
                return Some(());
            }
        };
        if odd > 0 {
            *self.odd.entry(what).or_default() += odd;
        }
        Some(())
    }

    /// Adds an exported design that has no parts, but what parts are made of.
    fn add_bare(&mut self, data: &[u8]) -> Option<()> {
        if let Some(design) = logic_text::read(data).filter(logic::Design::is_bare) {
            self.drawings.extend(design.drawings);
            self.kinds.extend(design.types.into_values().map(|of| Kind { of, names: Vec::new() }));
            return Some(());
        }
        let design = text::read(data).filter(Design::is_bare)?;
        self.footprints.extend(design.decals);
        Some(())
    }

    /// Adds a file that PADS saved itself.
    fn add_own(&mut self, content: Content, file: &str, data: &[u8]) -> Option<()> {
        match content {
            Content::Footprints => {
                let (all, odd) = binary::footprints(data)?;
                self.footprints.extend(all);
                self.without_drawing.extend(odd);
            }
            Content::Kinds => {
                let (all, odd) = binary::kinds(data)?;
                self.kinds.extend(all);
                self.without_pins.extend(odd);
            }
            Content::Drawings | Content::Lines => {
                let count = binary::records(data)?.len();
                if count > 0 && content == Content::Drawings {
                    self.closed.push(format!("{count} in {file}"));
                } else if count > 0 {
                    self.lines += count;
                }
            }
        }
        Some(())
    }

    /// Says what could not be read.
    fn tell(&mut self, report: &mut Report) {
        for (what, count) in &self.odd {
            let text = word!("Things in the file that could not be read");
            report.item(Level::Lost, text, format!("{count} {what}"));
        }
        for name in self.without_drawing.drain(..) {
            let text = word!("Footprints whose outline could not be read, so they have only their pads");
            report.item(Level::Lost, text, name);
        }
        for name in self.without_pins.drain(..) {
            let text = word!("Parts whose pins could not be read from the file of PADS itself. Export the library as text (.p) in the library manager of PADS, which brings them along");
            report.item(Level::Lost, text, name);
        }
        for name in self.closed.drain(..) {
            let text = word!("Drawings of symbols cannot be read from the files of PADS itself (.ld9) yet. Export them as text (.c) in the library manager of PADS");
            report.item(Level::Lost, text, name);
        }
        if self.lines > 0 {
            let text = word!("Drawings that are no parts, such as frames and logos, stay behind. They come along with a design that uses them");
            report.add(Level::Lost, text);
        }
    }
}

/// Where a file is and what it is called: `Lib/Common`, without the ending and in small letters, as
/// Windows does not tell them from large ones.
fn family(path: &str) -> String {
    let start = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let end = path[start..].rfind('.').map_or(path.len(), |i| start + i);
    path[..end].to_lowercase()
}

fn folder(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |i| &path[..i])
}

/// The libraries in these files, each with the path of its first file. Files of the same name make
/// up one library. What it names but does not have comes from the others in its folder. `only` is
/// the path of a file whose library is wanted alone.
pub fn import(files: &[(&str, &[u8])], only: Option<&str>) -> Vec<(String, Library)> {
    let mut shelves: Vec<(String, &str, Shelf)> = Vec::new();
    for (path, data) in files {
        let family = family(path);
        let known = shelves.iter().position(|s| s.0 == family);
        let mut new = Shelf::default();
        let shelf = known.map_or(&mut new, |i| &mut shelves[i].2);
        if shelf.add(path, data).is_some() && known.is_none() {
            shelves.push((family, path, new));
        }
    }
    let only = only.map(family);
    let is_wanted = |family: &String| only.as_ref().is_none_or(|o| o == family);
    let mut fills = Vec::new();
    // Where each thing is, by the folder and its name.
    let mut footprints: HashMap<(&str, &str), &Decal> = HashMap::new();
    let mut drawings: HashMap<(&str, &str), &logic::Drawing> = HashMap::new();
    for (_, path, shelf) in &shelves {
        for d in &shelf.footprints {
            footprints.entry((folder(path), &d.name)).or_insert(d);
        }
        for d in shelf.drawings.values() {
            drawings.entry((folder(path), &d.name)).or_insert(d);
        }
    }
    for (family, path, shelf) in &shelves {
        if is_wanted(family) {
            fills.push(shelf.missing(folder(path), &footprints, &drawings));
        }
    }
    let wanted = shelves.into_iter().filter(|s| is_wanted(&s.0));
    let make = |((_, path, mut shelf), (footprints, drawings)): ((_, &str, Shelf), (Vec<_>, Vec<_>))| {
        shelf.footprints.extend(footprints);
        shelf.drawings.extend(drawings);
        (path.to_owned(), shelf.library())
    };
    wanted.zip(fills).map(make).collect()
}

/// The one library that all these files are, whatever they are called.
pub fn import_as_one(files: &[(&str, &[u8])]) -> Option<Library> {
    let mut shelf = Shelf::default();
    let added = files.iter().filter(|(path, data)| shelf.add(path, data).is_some()).count();
    (added > 0).then(|| shelf.library())
}

/// Whether the library of this file has all that it names, without others in its folder.
pub fn is_whole(files: &[(&str, &[u8])], only: &str) -> bool {
    let own = family(only);
    let mut shelf = Shelf::default();
    for (path, data) in files.iter().filter(|f| family(f.0) == own) {
        shelf.add(path, data);
    }
    let footprints: HashSet<&str> = shelf.footprints.iter().map(|d| d.name.as_str()).collect();
    let mut kinds = shelf.kinds.iter();
    kinds.all(|k| {
        let mut drawings = k.of.gates.iter().flat_map(|g| &g.variants).map(|v| &v.drawing);
        k.of.footprints.iter().all(|f| footprints.contains(&**f))
            && drawings.all(|d| shelf.drawings.contains_key(d))
    })
}

impl Shelf {
    /// What it names without having it, as far as the folder has that.
    fn missing(
        &self,
        folder: &str,
        footprints: &HashMap<(&str, &str), &Decal>,
        drawings: &HashMap<(&str, &str), &logic::Drawing>,
    ) -> (Vec<Decal>, Vec<(String, logic::Drawing)>) {
        let own: HashSet<&str> = self.footprints.iter().map(|d| d.name.as_str()).collect();
        let named = self.kinds.iter().flat_map(|k| &k.of.footprints).map(String::as_str);
        let named: BTreeSet<&str> = named.filter(|n| !own.contains(n)).collect();
        let more = named.into_iter().filter_map(|n| footprints.get(&(folder, n)));
        let more: Vec<Decal> = more.map(|d| (*d).clone()).collect();
        let mut out: BTreeMap<String, logic::Drawing> = BTreeMap::new();
        let gates = self.kinds.iter().flat_map(|k| &k.of.gates).flat_map(|g| &g.variants);
        let pins = self.drawings.values().flat_map(|d| &d.pins).map(|p| &p.drawing);
        let mut open: Vec<&String> = gates.map(|v| &v.drawing).chain(pins).collect();
        while let Some(name) = open.pop() {
            if self.drawings.contains_key(name) || out.contains_key(name) {
                continue;
            }
            if let Some(d) = drawings.get(&(folder, name)) {
                out.insert(name.clone(), (*d).clone());
                open.extend(d.pins.iter().map(|p| &p.drawing));
            }
        }
        (more, out.into_iter().collect())
    }

    fn library(mut self) -> Library {
        let mut out = Library { source: PROGRAM.to_owned(), ..Library::default() };
        self.tell(&mut out.report);
        let pins = self.footprints.iter().map(|d| {
            (d.name.clone(), d.pins.iter().map(|p| p.name.clone()).collect())
        });
        let pins = pins.collect();
        let names = self.make_footprints(&mut out);
        self.make_symbols(&names, &pins, &mut out);
        out
    }
}

/// A footprint with the names of its pins, if a type gives them others.
type Key = (String, Vec<String>);

impl Shelf {
    /// Gives the names that the footprints have here.
    fn make_footprints(&mut self, out: &mut Library) -> HashMap<Key, String> {
        let mut seen = HashSet::new();
        self.footprints.retain(|d| {
            let is_new = seen.insert(d.name.clone());
            if !is_new {
                let text = word!("Footprints that are there twice, of which only the first one is used");
                out.report.item(Level::Lost, text, d.name.as_str());
            }
            is_new
        });
        let mut keys: Vec<Key> = Vec::new();
        let mut heights: HashMap<Key, &str> = HashMap::new();
        for k in &self.kinds {
            let height = k.of.values.iter().find(|v| v.0 == HEIGHT && !v.1.is_empty());
            for f in k.of.footprints.iter().filter(|f| seen.contains(*f)) {
                let key = (f.clone(), k.names.clone());
                if let Some(height) = height {
                    heights.entry(key.clone()).or_insert(&height.1);
                }
                keys.push(key);
            }
        }
        let used: HashSet<&str> = keys.iter().map(|k| k.0.as_str()).collect();
        let free = self.footprints.iter().filter(|d| !used.contains(d.name.as_str()));
        let free: Vec<Key> = free.map(|d| (d.name.clone(), Vec::new())).collect();
        keys.extend(free);
        let mut taken = HashSet::new();
        keys.retain(|k| taken.insert(k.clone()));
        if keys.is_empty() {
            return HashMap::new();
        }
        let mut design = Design { copper: 2, ..Design::default() };
        for (i, key) in keys.iter().enumerate() {
            let kind = format!("{i}");
            let height = heights.get(key).map(|h| (HEIGHT.to_owned(), (*h).to_owned()));
            design.parts.push(Part {
                name: format!("{i}"),
                kind: kind.clone(),
                decal: Some(key.0.clone()),
                ..Part::default()
            });
            design.values.push((Owner::PartType(kind.clone()), "Value".to_owned(), key.0.clone()));
            let own = PartType {
                name: kind.clone(),
                names: key.1.clone(),
                values: height.into_iter().collect(),
                ..PartType::default()
            };
            design.types.insert(kind, own);
        }
        design.decals = std::mem::take(&mut self.footprints);
        let mut made = board::convert_parts(&design);
        for name in made.board.repair_courtyards() {
            let text = word!("Lines in courtyards that enclose nothing moved to the fabrication layer");
            made.report.item(Level::Info, text, name);
        }
        for f in &mut made.board.footprints {
            f.key.clone_from(&f.name);
            f.fields.retain(|f| f.name != "Part Type");
            if let Some(reference) = f.fields.iter_mut().find(|f| f.name == "Reference") {
                "REF**".clone_into(&mut reference.text.text);
            }
        }
        let mut opened = Vec::new();
        for f in &mut made.board.footprints {
            if open_copper(f) {
                opened.push(f.name.clone());
            }
        }
        for name in opened {
            let text = word!("Copper that belongs to a pin has the same openings in mask and paste as the pin now");
            made.report.item(Level::Changed, text, name);
        }
        out.report.append(made.report);
        let names = out.add_footprints(made.board, made.models);
        keys.into_iter().zip(names).collect()
    }

    /// Needs the names that the footprints have here, and the pins of each.
    fn make_symbols(
        &mut self,
        names: &HashMap<Key, String>,
        pins: &HashMap<String, Vec<String>>,
        out: &mut Library,
    ) {
        let mut design = logic::Design { drawings: std::mem::take(&mut self.drawings), ..logic::Design::default() };
        kinds::add_usual_pins(&mut design.drawings);
        let mut taken: HashSet<String> = HashSet::new();
        let mut used: HashSet<String> = HashSet::new();
        for k in &mut self.kinds {
            let is_sign = !matches!(k.of.role, logic::Role::Part | logic::Role::Connector);
            if !is_sign && !taken.insert(k.of.name.to_lowercase()) {
                let text = word!("Parts that are there twice, of which only the first one is used");
                out.report.item(Level::Lost, text, k.of.name.as_str());
                continue;
            }
            if is_sign {
                used.extend(k.of.gates.iter().flat_map(|g| &g.variants).map(|v| v.drawing.clone()));
                continue;
            }
            if k.of.gates.iter().all(|g| g.pins.is_empty()) && k.of.signals.is_empty() {
                let pads = k.of.footprints.iter().find_map(|f| pins.get(f));
                let pads = if k.names.is_empty() { pads } else { Some(&k.names) };
                let pads = pads.filter(|p| !p.is_empty());
                let Some(pads) = pads.filter(|_| !k.of.footprints.is_empty()) else {
                    let text = word!("Parts for which the library has no pins, so they have no symbol");
                    out.report.item(Level::Lost, text, k.of.name.as_str());
                    continue;
                };
                let mut seen = HashSet::new();
                let pads = pads.iter().filter(|p| seen.insert(p.as_str()));
                let pads = pads.map(|p| logic::GatePin { number: p.clone(), swap: 0, kind: 'U', name: String::new() });
                k.of.gates = vec![logic::Gate { pins: pads.collect(), ..logic::Gate::default() }];
            }
            for (i, gate) in k.of.gates.iter_mut().enumerate() {
                let known = |v: &logic::Variant| design.drawings.contains_key(&v.drawing);
                used.extend(gate.variants.iter().map(|v| v.drawing.clone()));
                gate.variants.retain(known);
                if gate.variants.is_empty() && !gate.pins.is_empty() {
                    let name = format!("{} box {i}", k.of.name);
                    let text = word!("Parts whose symbol has no drawing in the library, so it is a plain box with the pins");
                    out.report.item(Level::Changed, text, k.of.name.as_str());
                    design.drawings.insert(name.clone(), kinds::plain_box(&name, gate));
                    gate.variants.push(logic::Variant { drawing: name, ..logic::Variant::default() });
                }
            }
            kinds::add_usual_pins(&mut design.drawings);
            let mut m = Maker::new(&design);
            let known = k.of.prefix.trim_end_matches(|c: char| !c.is_alphabetic());
            let prefix = if known.is_empty() { symbol::prefix(&k.of.family) } else { known };
            let mut symbol = symbol::part(&k.of, &mut m, prefix, None);
            for missing in m.missing {
                let text = word!("Drawings of symbols that are not in the file, so something is missing there");
                out.report.item(Level::Lost, text, missing);
            }
            let footprint = k.of.footprints.iter().find_map(|f| {
                names.get(&(f.clone(), k.names.clone()))
            });
            let named = footprint.or(k.of.footprints.first());
            say(&mut symbol, &k.of, named.map_or("", String::as_str));
            out.symbols.push(symbol);
        }
        let of_pins = design.drawings.values().flat_map(|d| &d.pins).map(|p| p.drawing.clone());
        used.extend(of_pins);
        let alone = design.drawings.values().filter(|d| !d.pins.is_empty() && !used.contains(&d.name));
        for d in alone.filter(|d| !d.name.contains(" box ")) {
            let text = word!("Drawings of symbols that no type of part (.p) uses. Their pins have no numbers, so they are no parts");
            out.report.item(Level::Lost, text, d.name.as_str());
        }
    }
}

/// In a library only pads have openings in the solder mask and the paste. Copper that was drawn to
/// give a pad another shape would be covered.
fn open_copper(f: &mut Footprint) -> bool {
    let bare = |p: &Pad| p.layers == LayerSet::of(&[Layer::F_CU]) && p.hole.is_none();
    let mut any = false;
    for i in 0..f.pads.len() {
        if !bare(&f.pads[i]) || f.pads[i].number.is_empty() {
            continue;
        }
        let same = |p: &&Pad| p.number == f.pads[i].number && !bare(p) && p.layers.contains(Layer::F_CU);
        if let Some(own) = f.pads.iter().find(same).map(|p| p.layers) {
            let openings = [Layer::F_MASK, Layer::F_PASTE].into_iter().filter(|l| own.contains(*l));
            let layers: Vec<Layer> = [Layer::F_CU].into_iter().chain(openings).collect();
            let layers = LayerSet::of(&layers);
            f.pads[i].layers = layers;
            any = true;
        }
    }
    any
}

/// Puts what the type says about the part into the fields of its symbol.
fn say(symbol: &mut Symbol, kind: &logic::Type, footprint: &str) {
    let mut add = |name: &str, value: &str| {
        let known = |f: &Field| f.name.eq_ignore_ascii_case(name);
        if !name.is_empty() && !symbol.fields.iter().any(known) {
            symbol.fields.push(Field {
                name: name.to_owned(),
                value: value.to_owned(),
                hidden: true,
                ..Field::default()
            });
        }
    };
    add("Footprint", footprint);
    let get = |names: &[&str]| {
        let fits = |v: &&(String, String)| names.iter().any(|n| v.0.eq_ignore_ascii_case(n));
        kind.values.iter().find(|v| fits(v) && !v.1.trim().is_empty()).map_or("", |v| v.1.trim())
    };
    add("Datasheet", get(&["Datasheet", "Datasheet Link"]));
    add("Description", &plain(get(&["Description"])));
    for (name, value) in &kind.values {
        let value = value.trim();
        if !value.is_empty() && name != HEIGHT && name != "Datasheet Link" {
            add(name, &plain(value));
        }
    }
}
