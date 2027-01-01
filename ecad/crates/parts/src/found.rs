//! Looks through files for parts.

use ecad_say::{Said, say, word};
use crate::old;
use crate::store::set_field;
use ecad_formats::Library;
use ecad_library::SymbolLibrary;
use ecad_sexpr::{Doc, Style};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

/// No part is larger. A damaged or malicious zip could claim to be.
const LARGEST: u64 = 1 << 28;
const MOST_IN_ALL: u64 = 1 << 30;
const TOO_LARGE: &str = word!("Too large for the files of a part");
/// Zips inside zips, and folders inside folders.
const DEEPEST: u32 = 8;

/// Something that could not be used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LeftOut {
    /// The file, with the zip it is in.
    pub file: String,
    pub why: Said,
}

/// What there was in the files.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Symbols by name, each complete in a library of its own.
    pub symbols: BTreeMap<String, Doc>,
    /// Footprints by name.
    pub footprints: BTreeMap<String, Doc>,
    /// The content of 3D models by file name.
    pub models: BTreeMap<String, Vec<u8>>,
    pub left_out: Vec<LeftOut>,
    /// What libraries of other programs lost on the way, a sentence each.
    pub notes: Vec<Said>,
    /// Libraries of other programs in the zip that is being read.
    foreign: Vec<(String, Library)>,
    /// Files that make up a library only together, by their paths.
    pieces: Vec<(String, Vec<u8>)>,
    /// Libraries of such files that are here already, by the path without the ending.
    joined: HashSet<PathBuf>,
    /// How many symbols and footprints of KiCad that zip had.
    own: [usize; 2],
    is_in_zip: bool,
    /// How new the format of each footprint is, to keep the newest.
    versions: BTreeMap<String, u32>,
    /// Those that came in the old format, which any new one replaces.
    old: HashSet<String>,
    /// What old libraries say about their symbols in a file of its own.
    texts: BTreeMap<String, old::Texts>,
    size: u64,
}

/// A part as it will be added.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Part {
    pub symbol: Option<String>,
    /// A name from [`Found::footprints`], or `Library:Name` of one that the libraries have.
    pub footprint: Option<String>,
    pub models: Vec<String>,
    /// Pins of the symbol without a pad of this number.
    pub without_pad: Vec<String>,
}

impl Found {
    /// Reads a file, a zip or a folder. What cannot be used is in `left_out`.
    pub fn open(&mut self, path: &Path) {
        self.open_at(path, 0);
        let pieces = std::mem::take(&mut self.pieces);
        if path.is_dir() {
            self.pieces = pieces;
            self.join_pieces();
            self.take_foreign();
        } else if let [(_, bytes)] = &pieces[..]
            && self.joined.insert(PathBuf::from(path.with_extension("").to_string_lossy().to_lowercase()))
        {
            self.add_piece(path, bytes);
            self.take_foreign();
        }
    }

    /// Reads files that are one library together. Its name is that of the first one.
    pub fn open_as_one(&mut self, paths: &[&Path]) {
        let Some(first) = paths.first() else { return };
        let is_family = paths.iter().all(|p| p.file_stem() == first.file_stem());
        paths.iter().for_each(|p| self.open_at(p, 0));
        let pieces = std::mem::take(&mut self.pieces);
        if is_family && let Some((path, bytes)) = pieces.first() {
            // With what it needs from others next to it.
            self.add_piece(Path::new(path), bytes);
        } else {
            let name = first.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let library = ecad_formats::join_as_one(&borrowed(&pieces));
            self.foreign.extend(library.map(|l| (name, l)));
        }
        self.take_foreign();
    }

    fn add_piece(&mut self, path: &Path, bytes: &[u8]) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.foreign.extend(ecad_formats::read_piece(path, bytes).map(|l| (name, l)));
    }

    fn open_at(&mut self, path: &Path, depth: u32) {
        let name = path.file_name().map_or(path.to_string_lossy(), |n| n.to_string_lossy());
        if path.is_dir() {
            let all = std::fs::read_dir(path).map(|all| all.filter_map(|f| Some(f.ok()?.path())));
            let mut all: Vec<_> = all.map_or(Vec::new(), Iterator::collect);
            all.sort();
            for inside in all.iter().filter(|_| depth < DEEPEST) {
                self.open_at(inside, depth + 1);
            }
            return;
        }
        if !is_of_use(&name) {
            return;
        }
        let read = std::fs::File::open(path).and_then(|f| {
            let mut bytes = Vec::new();
            f.take(LARGEST).read_to_end(&mut bytes)?;
            Ok(bytes)
        });
        match read {
            Ok(bytes) if bytes.len() as u64 == LARGEST => self.leave(&name, Said::known(TOO_LARGE)),
            Ok(bytes) => {
                self.add_at(&name, &bytes, depth);
                // Libraries of the same name can be in several folders.
                if let Some(piece) = self.pieces.last_mut().filter(|p| p.0 == name) {
                    piece.0 = path.to_string_lossy().into_owned();
                }
            }
            Err(e) => self.leave(&name, Said::of(&e)),
        }
    }

    fn leave(&mut self, file: &str, why: impl Into<Said>) {
        self.left_out.push(LeftOut { file: file.to_owned(), why: why.into() });
    }

    /// Reads the content of a file with this name.
    pub fn add(&mut self, file: &str, bytes: &[u8]) {
        self.add_at(file, bytes, 0);
        self.join_pieces();
        self.take_foreign();
    }

    fn join_pieces(&mut self) {
        let pieces = std::mem::take(&mut self.pieces);
        for (path, library) in ecad_formats::join(&borrowed(&pieces), None) {
            let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
            self.foreign.push((name.filter(|_| !self.is_in_zip).unwrap_or(path), library));
        }
    }

    fn add_at(&mut self, file: &str, bytes: &[u8], depth: u32) {
        self.size += bytes.len() as u64;
        if self.size > MOST_IN_ALL {
            return self.leave(file, Said::known(TOO_LARGE));
        }
        if bytes.starts_with(b"PK\x03\x04") && !ecad_formats::is_archive(bytes) {
            return self.add_zip(file, bytes, depth);
        }
        let plain = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let ending = plain.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
        let text = || String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_owned();
        match ending.as_str() {
            _ if ecad_formats::is_piece(plain, bytes) => {
                self.pieces.push((file.to_owned(), bytes.to_vec()));
            }
            "step" | "stp" | "stpz" | "wrl" => {
                self.models.insert(plain.to_owned(), bytes.to_vec());
            }
            "kicad_sym" => {
                if let Err(e) = self.add_symbols(file, text()) {
                    self.leave(file, e);
                }
            }
            "kicad_mod" => {
                if let Err(e) = self.add_footprint(plain, text()) {
                    self.leave(file, e);
                }
            }
            "lib" if bytes.starts_with(b"EESchema-LIBRARY") => {
                for (name, symbol) in old::symbols(&text()) {
                    match symbol {
                        Ok(doc) if !self.symbols.contains_key(&name) => {
                            self.own[0] += 1;
                            self.old.insert(name.clone());
                            self.symbols.insert(name, doc);
                        }
                        Ok(_) => {}
                        Err(e) => self.leave(file, say!("{name}: {e}")),
                    }
                }
                self.say_texts();
            }
            "dcm" if bytes.starts_with(b"EESchema-DOCLIB") => {
                self.texts.extend(old::texts(&text()));
                self.say_texts();
            }
            "lib" | "cir" | "mod" | "ckt" | "sub"
                if !bytes.starts_with(b"PCBNEW") && !ecad_formats::is_library(bytes) =>
            {
                self.leave(file, say!("Holds no part. It may be a model for simulation"));
            }
            "mod" => self.leave(file, say!("A footprint in the format of KiCad before version 4")),
            "schlib" | "pcblib" | "intlib" | "lbr" | "asc" | "dra" | "psm" | "olb" | "pad"
            | "elibz" | "elibz2" | "epro" | "epro2" | "esym" | "efoo" | "eli" | "lia" | "asy" | "lmk" | "sym" | "fp"
            | "lib" => {
                match ecad_formats::read_library(plain, bytes) {
                    Some(library) => {
                        self.foreign.push((file.to_owned(), library));
                        if !self.is_in_zip {
                            self.take_foreign();
                        }
                    }
                    None => self.leave(file, say!("A library of another program")),
                }
            }
            // Many programs write such files, and those of others are of no interest.
            "json" | "zip" => {
                if let Some(library) = ecad_formats::read_library(plain, bytes) {
                    self.foreign.push((file.to_owned(), library));
                    if !self.is_in_zip {
                        self.take_foreign();
                    }
                } else if !self.is_in_zip {
                    self.leave(file, say!("Holds no part"));
                }
            }
            _ => {}
        }
    }

    /// Uses libraries of other programs. Zips from part sites hold the same part for many
    /// programs, and then KiCad's files need no conversion.
    fn take_foreign(&mut self) {
        let [has_symbols, has_footprints] = std::mem::take(&mut self.own).map(|n| n > 0);
        for (file, library) in std::mem::take(&mut self.foreign) {
            let symbols: Vec<_> = library.symbols.into_iter().filter(|_| !has_symbols).collect();
            let footprints = library.footprints.into_iter().filter(|_| !has_footprints);
            let footprints: Vec<_> = footprints.collect();
            if symbols.is_empty() && footprints.is_empty() {
                continue;
            }
            // Other parts can have the same names. They get numbers, and what names them follows.
            let mut models = Vec::new();
            for (name, model) in library.models {
                let new = free_name(&self.models, &name, |old| *old == model);
                self.models.entry(new.clone()).or_insert(model);
                models.extend((new != name).then_some((name, new)));
            }
            let mut renamed = HashMap::new();
            for (name, mut doc) in footprints {
                for (old, new) in &models {
                    name_model(&mut doc, old, new);
                }
                let new = free_name(&self.footprints, &name, |old| is_same(old, &doc));
                self.footprints.entry(new.clone()).or_insert(doc);
                if new != name {
                    renamed.insert(name, new);
                }
            }
            for (name, mut doc) in symbols {
                if let Some(new) = field(&doc, "Footprint").and_then(|f| renamed.get(&f)) {
                    set_field(&mut doc, "Footprint", new);
                }
                let new = free_name(&self.symbols, &name, |old| is_same(old, &doc));
                self.symbols.entry(new).or_insert(doc);
            }
            self.notes.extend(library.report.notes.iter().map(|n| say!("{file}: {}", n.said())));
        }
    }

    /// The symbols that name a footprint which is not here, with that name.
    pub fn without_footprint(&self) -> impl Iterator<Item = (&str, String)> {
        self.symbols.iter().filter_map(|(name, doc)| {
            let wanted = field(doc, "Footprint").filter(|f| !f.trim().is_empty())?;
            self.footprint_of(name, doc).is_none().then_some((name.as_str(), wanted))
        })
    }

    /// Ties a symbol to a footprint of another library, `Library:Name`.
    pub fn tie(&mut self, symbol: &str, footprint: &str) {
        if let Some(doc) = self.symbols.get_mut(symbol) {
            set_field(doc, "Footprint", footprint);
        }
    }

    fn add_zip(&mut self, file: &str, bytes: &[u8], depth: u32) {
        let is_outer = !std::mem::replace(&mut self.is_in_zip, true);
        if is_outer {
            self.own = [0; 2];
        }
        // Those beside the zip are none of its own.
        let others = if is_outer { std::mem::take(&mut self.pieces) } else { Vec::new() };
        self.read_zip(file, bytes, depth);
        if is_outer {
            self.join_pieces();
            self.is_in_zip = false;
            self.pieces = others;
            self.take_foreign();
        }
    }

    fn read_zip(&mut self, file: &str, bytes: &[u8], depth: u32) {
        let mut zip = match zip::ZipArchive::new(Cursor::new(bytes)) {
            Ok(zip) => zip,
            Err(e) => return self.leave(file, say!("Not a zip that can be read: {e}")),
        };
        if depth >= DEEPEST {
            return;
        }
        for i in 0..zip.len() {
            if self.size > MOST_IN_ALL {
                return self.leave(file, Said::known(TOO_LARGE));
            }
            let mut content = Vec::new();
            let entry = zip.by_index(i).and_then(|f| Ok((f.name()?.into_owned(), f)));
            let (name, read) = match entry {
                Ok((name, f)) if f.is_dir() || !is_of_use(&name) => continue,
                Ok((name, f)) => {
                    let read = f.take(LARGEST).read_to_end(&mut content);
                    let read = read.map_err(|e| Said::of(&e));
                    (
                        name,
                        read.and_then(|n| {
                            if n as u64 == LARGEST { Err(Said::known(TOO_LARGE)) } else { Ok(()) }
                        }),
                    )
                }
                Err(e) => (format!("file {}", i + 1), Err(Said::of(&e))),
            };
            let name = format!("{file}/{name}");
            match read {
                Ok(()) => self.add_at(&name, &content, depth + 1),
                Err(e) => self.leave(&name, e),
            }
        }
    }

    fn add_symbols(&mut self, file: &str, text: String) -> Result<(), Said> {
        let library = SymbolLibrary::parse("", Path::new(file), text).map_err(|e| Said::of(&e))?;
        for name in library.names() {
            match library.symbol(name) {
                Ok(symbol) => {
                    self.own[0] += 1;
                    if !self.symbols.contains_key(name) || self.old.remove(name) {
                        self.symbols.insert(name.to_owned(), symbol.doc);
                    }
                }
                Err(e) => self.leave(file, Said::of(&e)),
            }
        }
        Ok(())
    }

    fn add_footprint(&mut self, file: &str, text: String) -> Result<(), Said> {
        let doc = Doc::parse(text).map_err(|e| Said::of(&e))?;
        let root = doc.root();
        if !matches!(doc.head(root), Some("footprint" | "module")) {
            return Err(say!("Holds no footprint"));
        }
        self.own[1] += 1;
        // A library names its footprints by their files.
        let own = file.rsplit_once('.').map_or(file, |(name, _)| name).to_owned();
        let version = doc.find(root, "version").and_then(|v| doc.arg(v, 0));
        let version = version.and_then(|v| doc.raw(v).parse().ok()).unwrap_or(0);
        if self.versions.get(&own).is_none_or(|v| *v < version) {
            self.versions.insert(own.clone(), version);
            self.footprints.insert(own, doc);
        }
        Ok(())
    }

    /// Joins what `.dcm` files say with symbols from old libraries, in whatever order they came.
    fn say_texts(&mut self) {
        for (name, texts) in &self.texts {
            if self.old.contains(name)
                && let Some(doc) = self.symbols.get_mut(name)
            {
                texts.fill(doc);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty() && self.footprints.is_empty() && self.models.is_empty()
    }

    /// What belongs together. Every symbol is a part, and so is a footprint without a symbol.
    pub fn parts(&self) -> Vec<Part> {
        let mut used = BTreeSet::new();
        let mut parts = Vec::new();
        for (name, doc) in &self.symbols {
            let footprint = self.footprint_of(name, doc);
            let mut part = Part { symbol: Some(name.clone()), ..Part::default() };
            if let Some(f) = footprint.as_ref().and_then(|f| self.footprints.get(f)) {
                let pads: HashSet<String> = pads(f).collect();
                let pins: BTreeSet<String> = pins(doc).into_iter().collect();
                part.without_pad = pins.into_iter().filter(|p| !pads.contains(p)).collect();
                part.models = self.models_of(footprint.as_deref().unwrap_or(""), f);
                used.extend(footprint.clone());
            }
            part.footprint = footprint;
            parts.push(part);
        }
        for (name, doc) in self.footprints.iter().filter(|(name, _)| !used.contains(*name)) {
            let models = self.models_of(name, doc);
            let footprint = Some(name.clone());
            parts.push(Part { footprint, models, ..Part::default() });
        }
        parts
    }

    fn footprint_of(&self, name: &str, symbol: &Doc) -> Option<String> {
        let wanted = field(symbol, "Footprint").unwrap_or_default();
        let plain = wanted.rsplit(':').next().unwrap_or("").trim();
        let same = |wanted: &str| {
            if self.footprints.contains_key(wanted) {
                return Some(wanted.to_owned());
            }
            let key = squeezed(wanted);
            self.footprints.keys().find(|n| !key.is_empty() && squeezed(n) == key).cloned()
        };
        if let Some(own) = same(plain) {
            return Some(own);
        }
        if wanted.contains(':') && self.footprints.is_empty() {
            return Some(wanted);
        }
        if let Some(own) = same(name) {
            return Some(own);
        }
        // Of several densities, `-L` and `-M` are the others.
        let mut usual = self.footprints.keys().filter(|n| !n.ends_with("-L") && !n.ends_with("-M"));
        match (usual.next(), usual.next()) {
            (Some(only), None) if self.symbols.len() == 1 => Some(only.clone()),
            _ => Some(wanted).filter(|w| w.contains(':')),
        }
    }

    /// The models that a footprint names, or the only one there is.
    fn models_of(&self, name: &str, footprint: &Doc) -> Vec<String> {
        let named: Vec<String> = footprint
            .find_all(footprint.root(), "model")
            .filter_map(|m| self.model(&footprint.text(footprint.arg(m, 0)?)))
            .collect();
        if !named.is_empty() {
            return named;
        }
        if let Some(own) = self.model(name) {
            return vec![own];
        }
        let stems: BTreeSet<String> = self.models.keys().map(|m| squeezed(stem(m))).collect();
        if stems.len() == 1 && self.footprints.len() == 1 {
            return self.models.keys().next().and_then(|m| self.model(m)).into_iter().collect();
        }
        Vec::new()
    }

    /// The best file for this model: a body with exact faces rather than a mesh.
    pub(crate) fn model(&self, wanted: &str) -> Option<String> {
        let plain = wanted.rsplit(['/', '\\', ':']).next()?;
        if self.models.contains_key(plain) && !plain.to_lowercase().ends_with("wrl") {
            return Some(plain.to_owned());
        }
        let key = squeezed(stem(plain));
        let fits = self.models.keys().filter(|m| !key.is_empty() && squeezed(stem(m)) == key);
        fits.min_by_key(|m| m.to_lowercase().ends_with("wrl")).cloned()
    }
}

fn borrowed(files: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
    files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect()
}

/// This name, or the first one with a number that is free or has the same.
fn free_name<T>(there: &BTreeMap<String, T>, name: &str, is_it: impl Fn(&T) -> bool) -> String {
    let (stem, ending) = name.split_at(stem(name).len());
    let names = (2..).map(|n| format!("{stem}_{n}{ending}"));
    let mut names = std::iter::once(name.to_owned()).chain(names);
    names.find(|n| there.get(n).is_none_or(&is_it)).expect("some number is free")
}

fn is_same(a: &Doc, b: &Doc) -> bool {
    a.write(Style::Normal) == b.write(Style::Normal)
}

fn name_model(footprint: &mut Doc, old: &str, new: &str) {
    let models: Vec<_> = footprint.find_all(footprint.root(), "model").collect();
    for name in models.into_iter().filter_map(|m| footprint.arg(m, 0)).collect::<Vec<_>>() {
        if footprint.text(name) == old {
            footprint.set_str(name, new);
        }
    }
}

fn stem(file: &str) -> &str {
    let endings = [".step", ".stp", ".stpz", ".wrl"];
    let lower = file.to_lowercase();
    let end =
        endings.iter().find(|e| lower.ends_with(*e) && file.is_char_boundary(file.len() - e.len()));
    end.map_or(file, |e| &file[..file.len() - e.len()])
}

/// Names that differ only in signs and capitals mean the same.
fn squeezed(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a file can matter, by its name.
fn is_of_use(name: &str) -> bool {
    let ending = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    // What macOS puts beside files in zips.
    let is_shadow =
        name.contains("__MACOSX") || name.rsplit('/').next().is_some_and(|n| n.starts_with("._"));
    const KNOWN: &[&str] = &[
        "zip",
        "kicad_sym",
        "kicad_mod",
        "lib",
        "dcm",
        "mod",
        "step",
        "stp",
        "stpz",
        "wrl",
        "schlib",
        "pcblib",
        "intlib",
        "lbr",
        "olb",
        "json",
        "elibz",
        "elibz2",
        "epro",
        "epro2",
        "esym",
        "efoo",
        "dra",
        "eli",
        "lia",
        "asy",
        "lmk",
        "sym",
        "fp",
    ];
    !is_shadow && KNOWN.iter().chain(&ecad_formats::PIECES).any(|e| *e == ending)
}

pub(crate) fn field(symbol: &Doc, name: &str) -> Option<String> {
    let root = symbol.find(symbol.root(), "symbol")?;
    let is_it = |p: &_| symbol.arg(*p, 0).is_some_and(|a| symbol.text(a) == name);
    let field = symbol.find_all(root, "property").find(is_it)?;
    Some(symbol.text(symbol.arg(field, 1)?).into_owned())
}

fn pins(symbol: &Doc) -> Vec<String> {
    let mut out = Vec::new();
    let Some(root) = symbol.find(symbol.root(), "symbol") else { return out };
    let mut add = |list| {
        for pin in symbol.find_all(list, "pin") {
            let number = symbol.find(pin, "number").and_then(|n| symbol.arg(n, 0));
            out.extend(number.map(|n| symbol.text(n).into_owned()).filter(|n| !n.is_empty()));
        }
    };
    add(root);
    symbol.find_all(root, "symbol").for_each(add);
    out
}

fn pads(footprint: &Doc) -> impl Iterator<Item = String> + '_ {
    let number = |p| Some(footprint.text(footprint.arg(p, 0)?).into_owned());
    footprint.find_all(footprint.root(), "pad").filter_map(number)
}
