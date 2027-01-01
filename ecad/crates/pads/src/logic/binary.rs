//! Reads the files that PADS Logic itself saves (`.sch`).
//!
//! After the version comes a table of lists: the room a list has, how many records it holds, their
//! bytes, two pointers of no use to us, the step it grows by, and the size of a record. The lists
//! follow right behind it. The first table is about the whole design, and each sheet has one more.
//! Lengths are in units of 2 mils. All this was learned by comparing files with their text form.

use ecad_say::{Said, say, word};
use super::design::*;
use ecad_geom::{Pt, pt};
use ecad_import::Compound;
use ecad_import::letters::latin;
use std::collections::BTreeMap;

/// `00 FE`, then the version.
const HEAD: [u8; 2] = [0x00, 0xfe];
/// The only version known so far, that of PADS VX.
const VERSION: u16 = 0x0d;
const ENTRY: usize = 28;
/// How many lists a sheet has. The first table says it itself.
const SHEET: usize = 24;
/// Where the corner of the paper is.
const CORNER: i32 = 16_000;

pub fn is_schematic(head: &[u8]) -> bool {
    head.starts_with(&HEAD) && head.len() > 8
}

/// Why a file can't be read, in words for its owner.
pub fn trouble(data: &[u8]) -> Option<Said> {
    if !is_schematic(data) || read(data).is_some() {
        return None;
    }
    Some(match version(data) {
        VERSION => say!("This schematic of PADS Logic is damaged or not complete. In PADS Logic, File > Export saves it as text (.txt), which can be read"),
        v => {
            let (v, known) = (v.to_string(), VERSION.to_string());
            say!("This schematic of PADS Logic is of file version {v}, and only {known} can be read so far. In PADS Logic, File > Export saves it as text (.txt), which can be read")
        }
    })
}

fn version(data: &[u8]) -> u16 {
    Record(data).word(1) as u16
}

#[derive(Clone, Copy)]
struct Record<'a>(&'a [u8]);

impl Record<'_> {
    fn byte(self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or_default()
    }

    /// By its number, not by its place.
    fn word(self, i: usize) -> i32 {
        i32::from(i16::from_le_bytes([self.byte(2 * i), self.byte(2 * i + 1)]))
    }

    fn long(self, i: usize) -> i32 {
        i32::from_le_bytes([0, 1, 2, 3].map(|b| self.byte(2 * i + b)))
    }

    /// Up to the first zero.
    fn text(self, from: usize, most: usize) -> String {
        let all = self.0.get(from..self.0.len().min(from + most)).unwrap_or_default();
        latin(all.split(|b| *b == 0).next().unwrap_or_default())
    }

    fn at(self, i: usize) -> Pt {
        pt(self.word(i) * 2, self.word(i + 1) * 2)
    }

    fn on_page(self, i: usize) -> Pt {
        pt((self.word(i) + CORNER) * 2, (self.word(i + 1) + CORNER) * 2)
    }
}

/// The lists of one table.
struct Lists<'a> {
    lists: Vec<(&'a [u8], usize)>,
    end: usize,
}

impl<'a> Lists<'a> {
    /// `count` of 0 for the first table, whose second entry is about itself.
    fn read(data: &'a [u8], from: usize, count: usize) -> Option<Lists<'a>> {
        let entry = |i: usize| {
            let at = from + i * ENTRY;
            data.get(at..at + ENTRY).map(Record)
        };
        let size = |r: Record, i: usize| usize::try_from(r.long(i)).ok();
        let own = if count == 0 { 2 } else { 0 };
        let count = if count == 0 { size(entry(1)?, 2)? } else { count };
        if !(2..=64).contains(&count) {
            return None;
        }
        let mut at = from + count * ENTRY;
        let mut lists = Vec::with_capacity(count);
        for i in 0..count {
            let e = entry(i)?;
            let (records, bytes, step) = (size(e, 2)?, size(e, 4)?, size(e, 12)?);
            if i < own {
                lists.push((&data[..0], 1));
                continue;
            }
            if records.checked_mul(step)? != bytes || step == 0 {
                return None;
            }
            lists.push((data.get(at..at.checked_add(bytes)?)?, step));
            at += bytes;
        }
        Some(Lists { lists, end: at })
    }

    fn all(&self, list: usize) -> impl Iterator<Item = Record<'a>> {
        let (data, step) = self.lists.get(list).copied().unwrap_or((&[], 1));
        data.chunks_exact(step).map(Record)
    }

    fn get(&self, list: usize, i: i32) -> Option<Record<'a>> {
        let (data, step) = self.lists.get(list).copied()?;
        let at = usize::try_from(i).ok()?.checked_mul(step)?;
        data.get(at..at + step).map(Record)
    }

    fn some(&self, list: usize, first: i32, count: i32) -> impl Iterator<Item = Record<'a>> + '_ {
        (first..first.saturating_add(count.max(0))).map_while(move |i| self.get(list, i))
    }

    /// A text in a list of letters.
    fn text(&self, list: usize, at: i32) -> String {
        let data = self.lists.get(list).map_or(&[][..], |l| l.0);
        usize::try_from(at).map(|at| Record(data).text(at, usize::MAX / 2)).unwrap_or_default()
    }

    fn count(&self, list: usize) -> usize {
        self.all(list).count()
    }
}

/// The lists about the design.
mod whole {
    pub const FIELDS: usize = 2;
    /// Prefixes, types and values of parts.
    pub const WORDS: usize = 3;
    pub const SHEETS: usize = 4;
    pub const SETTINGS: usize = 6;
    /// Where the words of each part begin.
    pub const PARTS: usize = 8;
    pub const NETS: usize = 9;
    pub const FONTS: usize = 20;
}

/// The lists about a sheet.
mod sheet {
    pub const TEXTS: usize = 1;
    pub const LETTERS: usize = 2;
    pub const DRAWINGS: usize = 3;
    pub const PIECES: usize = 4;
    pub const CORNERS: usize = 5;
    pub const ARCS: usize = 6;
    /// What drawings of symbols have besides lines.
    pub const SYMBOLS: usize = 7;
    pub const TERMINALS: usize = 8;
    pub const TYPES: usize = 9;
    pub const GATES: usize = 10;
    pub const PINS: usize = 11;
    pub const SIGNALS: usize = 12;
    pub const PIN_NAMES: usize = 14;
    pub const PARTS: usize = 15;
    pub const PART_PINS: usize = 16;
    pub const LABELS: usize = 17;
    pub const BUSES: usize = 18;
    pub const DOTS: usize = 19;
    pub const LINKS: usize = 20;
    pub const WAYS: usize = 21;
    pub const WAY_CORNERS: usize = 22;
    /// Never seen with anything in it.
    pub const UNKNOWN: [usize; 2] = [13, 23];
}

/// No bus has more nets.
const MOST_WAYS: i32 = 1024;

pub fn read(data: &[u8]) -> Option<Design> {
    if !is_schematic(data) || version(data) != VERSION {
        return None;
    }
    let whole = Lists::read(data, 8, 0)?;
    let mut design = Design { version: format!("file version {VERSION}"), ..Design::default() };
    let settings: Vec<u8> = whole.all(whole::SETTINGS).flat_map(|r| r.0).copied().collect();
    let settings = Record(&settings);
    let size = settings.long(2 * 20);
    let papers = ["A", "B", "C", "D", "E"];
    let paper = usize::try_from(size).ok().and_then(|i| papers.get(i));
    paper.copied().unwrap_or_default().clone_into(&mut design.paper);
    design.border = settings.text(4 * 66, 40);

    // Fields and the nets of buses are one after the other.
    let words = whole.lists.get(whole::FIELDS).map_or(&[][..], |l| l.0);
    for word in words.split(|b| *b == 0) {
        let word = latin(word);
        if let Some((name, value)) = word.strip_prefix("Field\n").and_then(|w| w.split_once('\u{1}')) {
            design.fields.push((name.to_owned(), value.to_owned()));
        }
    }
    let nets: Vec<Net> = whole
        .all(whole::NETS)
        .map(|r| Net {
            name: r.text(24, 48),
            made_up: r.word(11) & 64 != 0,
            ways: Vec::new(),
        })
        .collect();
    for (r, net) in whole.all(whole::NETS).zip(&nets) {
        let (from, count) = (r.long(4), r.word(9));
        if from >= 0 && count > 0 {
            let mut at = from as usize;
            let mut all = Vec::new();
            for _ in 0..count.min(MOST_WAYS) {
                if at >= words.len() {
                    break;
                }
                let word = Record(words).text(at, 256);
                at += word.len() + 1;
                all.push(word);
            }
            design.groups.insert(net.name.clone(), all);
        }
    }
    let parts = components(&whole);

    let mut end = whole.end;
    for (i, r) in whole.all(whole::SHEETS).enumerate() {
        // The table of sheets has the place of all but damaged ones.
        let at = usize::try_from(r.long(0)).unwrap_or(end);
        let own = Lists::read(data, at, SHEET);
        let Some(lists) = own.or_else(|| Lists::read(data, end, SHEET)) else {
            design.skip(word!("sheets"));
            design.sheets.push(Sheet::default());
            continue;
        };
        end = lists.end;
        let name = r.text(14, 34);
        let name = name.strip_prefix(&format!("[{}]", i + 1)).unwrap_or(&name).to_owned();
        let mut p = Page { whole: &whole, lists: &lists, nets: &nets, parts: &parts, design: &mut design };
        let mut sheet = p.read();
        sheet.name = name;
        design.sheets.push(sheet);
    }
    if design.sheets.is_empty() {
        return None;
    }
    objects(data, end, &mut design);
    Some(design)
}

/// The words that belong to a part: `R`, then its type, then its values as `name 01 value`.
struct Component {
    kind: String,
    values: Vec<(String, String)>,
}

fn components(whole: &Lists) -> Vec<Component> {
    let mut out: Vec<Component> = Vec::new();
    let mut is_open = false;
    for r in whole.all(whole::PARTS) {
        let word = whole.text(whole::WORDS, r.long(0));
        match (word.split_once('\u{1}'), is_open) {
            (Some((name, value)), _) => {
                is_open = false;
                if let Some(c) = out.last_mut() {
                    c.values.push((name.to_owned(), value.to_owned()));
                }
            }
            (None, true) => {
                is_open = false;
                out.last_mut().expect("the prefix has made it").kind = word;
            }
            (None, false) => {
                is_open = true;
                out.push(Component { kind: String::new(), values: Vec::new() });
            }
        }
    }
    out
}

struct Page<'a, 'b> {
    whole: &'b Lists<'a>,
    lists: &'b Lists<'a>,
    nets: &'b [Net],
    parts: &'b [Component],
    design: &'b mut Design,
}

fn angle(tenths: i32) -> i32 {
    (tenths / 10).rem_euclid(360)
}

/// How texts of pins are held: 1 stands upright, 16 middle, 32 right, 64 middle and 128 top.
fn spot(at: Pt, bits: u8) -> Spot {
    let stands = bits & 1 != 0;
    let (right, top) = if stands { (2, 1) } else { (1, 2) };
    let bit = |own: u8, other: u8| if bits & own != 0 { other } else { 0 };
    let hold = bit(16, 4) | bit(32, right) | bit(64, 8) | bit(128, top);
    Spot { at, angle: if stands { 90 } else { 0 }, hold: Hold(hold) }
}

impl Page<'_, '_> {
    fn read(&mut self) -> Sheet {
        let mut out = Sheet::default();
        self.drawings(&mut out);
        self.types();
        self.wires(&mut out);
        self.symbols(&mut out);
        for (i, r) in self.lists.all(sheet::TEXTS).enumerate() {
            // Those that belong to nothing point to themselves.
            if r.word(12) == i as i32 && r.word(13) == i as i32 {
                let mut t = self.text(r);
                t.look.at = r.on_page(6);
                out.texts.push(t);
            }
        }
        for list in sheet::UNKNOWN {
            for _ in 0..self.lists.count(list) {
                self.design.skip(word!("details beside wires"));
            }
        }
        out
    }

    fn font(&self, i: i32) -> Font {
        let Some(r) = self.whole.get(whole::FONTS, i) else {
            return Font { name: String::new(), ..Font::default() };
        };
        Font { name: r.text(4, 32), bold: r.word(0) & 2 != 0, italic: r.word(0) & 1 != 0 }
    }

    fn look(&self, r: Record, at: usize, height: i32, line: i32) -> Look {
        Look {
            at: r.at(at),
            angle: angle(r.word(at + 2)),
            hold: Hold(r.byte(2 * (at + 3)) & 15),
            height,
            line,
            font: Font::default(),
        }
    }

    fn text(&self, r: Record) -> Text {
        let look = self.look(r, 6, r.word(11), i32::from(r.byte(30)));
        Text {
            look: Look { font: self.font(r.word(0)), ..look },
            is_field: r.byte(31) & 1 != 0,
            text: self.lists.text(sheet::LETTERS, r.long(4)),
        }
    }

    /// Texts of a drawing, which are a chain.
    fn chain(&self, first: i32, next: usize) -> Vec<Text> {
        let mut out = Vec::new();
        let mut at = first;
        while let Some(r) = self.lists.get(sheet::TEXTS, at)
            && out.len() < self.lists.count(sheet::TEXTS)
        {
            out.push(self.text(r));
            if r.word(next) == at {
                break;
            }
            at = r.word(next);
        }
        out
    }

    fn pieces(&mut self, r: Record) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut at = r.long(26);
        for p in self.lists.some(sheet::PIECES, r.long(24), r.word(21)) {
            let count = p.word(1);
            let kind = match p.byte(0) {
                0 | 3 => PieceKind::Open,
                1 => PieceKind::Closed,
                2 => PieceKind::Circle,
                4 => PieceKind::Filled,
                5 => PieceKind::FilledCircle,
                _ => {
                    self.design.skip(word!("lines of a kind that is not known"));
                    at = at.saturating_add(count);
                    continue;
                }
            };
            let corners = self.lists.some(sheet::CORNERS, at, count).map(|c| Corner {
                at: c.at(0),
                arc: self.lists.get(sheet::ARCS, c.word(2)).map(|a| arc(a, c.at(0))),
            });
            let style = i32::from(p.byte(1) as i8);
            out.push(Piece { kind, width: p.word(2), style, corners: corners.collect() });
            at = at.saturating_add(count);
        }
        out
    }

    fn drawings(&mut self, out: &mut Sheet) {
        const OF_SYMBOL: u8 = 6;
        for r in self.lists.all(sheet::DRAWINGS) {
            let name = r.text(0, 40);
            let pieces = self.pieces(r);
            let texts = self.chain(r.word(33), 12);
            let texts = if r.word(32) > 0 { texts } else { Vec::new() };
            if r.byte(41) != OF_SYMBOL {
                out.items.push(Item { name, at: r.on_page(30), pieces, texts });
                continue;
            }
            let own = self.lists.all(sheet::SYMBOLS).find(|s| s.text(0, 40) == name);
            let Some(s) = own else {
                self.design.skip(word!("drawings of symbols"));
                continue;
            };
            let size = |i: usize| (s.word(44 + i), i32::from(s.byte(96 + i)));
            let label = |name: &str, at: usize, i: usize| Label {
                look: Look { font: self.font(s.word(50 + i)), ..self.look(s, at, size(i).0, size(i).1) },
                hidden: false,
                name: name.to_owned(),
            };
            let mut labels = vec![label("REF-DES", 30, 0), label("PART-TYPE", 34, 1)];
            labels.extend(self.chain(s.word(26), 13).into_iter().map(|t| Label {
                look: t.look,
                hidden: false,
                name: t.text,
            }));
            let pins = self.lists.some(sheet::TERMINALS, s.word(22), s.word(21)).map(|t| Terminal {
                stand: Stand {
                    at: t.at(1),
                    angle: i32::from(t.byte(22) & 1) * 90,
                    mirror: t.byte(22) >> 1 & 3,
                },
                number: spot(t.at(3), t.byte(23)),
                name: spot(t.at(5), t.byte(24)),
                drawing: self.symbol_name(t.word(0)),
                values: spot(t.at(7), t.byte(25) & 1 | (t.byte(25) & 4) << 3),
                net: Spot { at: t.at(9), ..Spot::default() },
                flags: i32::from(t.byte(25) & 0xc0),
            });
            let drawing = Drawing {
                name: name.clone(),
                number_size: size(2),
                name_size: size(3),
                labels,
                pieces,
                texts,
                pins: pins.collect(),
                hidden: i32::from(s.byte(41)),
            };
            self.design.drawings.entry(name).or_insert(drawing);
        }
    }

    fn symbol_name(&self, i: i32) -> String {
        self.lists.get(sheet::SYMBOLS, i).map(|s| s.text(0, 40)).unwrap_or_default()
    }

    fn types(&mut self) {
        for t in self.lists.all(sheet::TYPES) {
            let name = t.text(0, 40);
            let mut out = Type {
                name: name.clone(),
                family: t.text(72, 4),
                role: match t.byte(41) {
                    1 => Role::Connector,
                    _ => super::text::usual_role(&name),
                },
                ..Type::default()
            };
            let signals = self.lists.some(sheet::SIGNALS, t.word(26), t.word(35));
            out.signals = signals.map(|s| (s.text(0, 16), s.text(16, 48))).collect();
            let mut gates = self.lists.some(sheet::GATES, t.word(22), t.word(34));
            let mut pin = t.word(24);
            let mut pins = |count: i32| {
                let own = self.lists.some(sheet::PINS, pin, count).map(|p| GatePin {
                    number: p.text(4, 16),
                    swap: i32::from(p.byte(20)),
                    kind: char::from(p.byte(21)),
                    name: self.lists.text(sheet::PIN_NAMES, p.long(0)),
                });
                pin = pin.saturating_add(count.max(0));
                own.collect::<Vec<GatePin>>()
            };
            if out.role == Role::Part {
                out.gates = gates
                    .map(|g| Gate {
                        variants: (0..4)
                            .filter(|i| g.word(*i) >= 0)
                            .map(|i| Variant { drawing: self.symbol_name(g.word(i)), ..Variant::default() })
                            .collect(),
                        swap: g.word(5),
                        pins: pins(g.word(4)),
                    })
                    .collect();
            } else {
                let mut one = Gate::default();
                if out.role == Role::Connector {
                    one.pins = gates.next().map(|g| pins(g.word(4))).unwrap_or_default();
                }
                for g in gates {
                    let mut kind = Some(char::from(g.byte(10))).filter(|k| k.is_ascii_uppercase());
                    let mut net = String::new();
                    if out.role != Role::Connector
                        && let Some(p) = pins(g.word(4)).first()
                    {
                        kind = Some(p.kind);
                        let own = out.signals.iter().find(|s| s.0 == p.number);
                        net = own.map(|s| s.1.clone()).unwrap_or_default();
                    }
                    let drawing = self.symbol_name(g.word(0));
                    one.variants.push(Variant { drawing, kind, net });
                }
                if out.role != Role::Connector {
                    out.signals.clear();
                }
                out.gates = vec![one];
            }
            self.design.types.entry(name).or_insert(out);
        }
    }

    fn symbols(&mut self, out: &mut Sheet) {
        let mut label = 0;
        for r in self.lists.all(sheet::PARTS) {
            let Some(own) = usize::try_from(r.word(14)).ok().and_then(|i| self.parts.get(i)) else {
                self.design.skip(word!("parts"));
                continue;
            };
            let drawing = self.symbol_name(r.word(34));
            let kind = self.design.types.get(&own.kind);
            let gate = kind.and_then(|k| match k.role {
                Role::Connector => k.gates.first(),
                _ => usize::try_from(r.word(37)).ok().and_then(|i| k.gates.get(i)),
            });
            let variant = gate.and_then(|g| g.variants.iter().position(|v| v.drawing == drawing));
            let size = |i: usize| (r.word(40 + i), i32::from(r.byte(88 + i)));
            let named = |name: &str, at: usize, i: usize| Label {
                look: Look { font: self.font(r.word(i)), ..self.look(r, at, size(i).0, size(i).1) },
                hidden: false,
                name: name.to_owned(),
            };
            let mut labels = vec![named("REF-DES", 20, 0), named("PART-TYPE", 24, 1)];
            let first = r.word(12).max(0).max(label);
            for l in self.lists.some(sheet::LABELS, first, r.word(39)) {
                let look = self.look(l, 4, l.word(9), i32::from(l.byte(20)));
                let name = match usize::try_from(l.word(8)) {
                    // Counted with the prefix and the type.
                    Ok(i) => own.values.get(i.wrapping_sub(2)).map(|v| v.0.clone()),
                    Err(_) => None,
                };
                labels.push(Label {
                    look: Look { font: self.font(l.word(0)), ..look },
                    hidden: l.byte(21) & 8 != 0,
                    name: name.unwrap_or_else(|| "*".to_owned()),
                });
            }
            label = first + r.word(39).max(0);
            out.parts.push(Part {
                name: r.text(94, 40),
                kind: own.kind.clone(),
                stand: Stand {
                    at: r.on_page(16),
                    angle: angle(r.word(18)),
                    mirror: r.byte(38) & 3,
                },
                number_size: size(2),
                name_size: size(3),
                labels,
                values: own.values.clone(),
                variant: variant.unwrap_or_default(),
                hidden: i32::from(r.byte(135)),
            });
        }
    }

    /// Buses, signs, dots and the wires between them.
    fn wires(&mut self, out: &mut Sheet) {
        let name = |i: i32| usize::try_from(i).ok().and_then(|i| self.nets.get(i)).map(|n| n.name.clone());
        let corners = |first: i32, count: u8, list: usize| {
            self.lists.some(list, first, i32::from(count)).map(|c| c.on_page(2)).collect::<Vec<Pt>>()
        };
        for (i, b) in self.lists.all(sheet::BUSES).enumerate() {
            let corners = corners(b.long(2), b.byte(39), sheet::WAY_CORNERS);
            if corners.len() < 2 {
                self.design.skip(word!("buses"));
                continue;
            }
            let name = name(b.word(4)).unwrap_or_default();
            out.buses.push(Bus { key: format!("@@@B{i}"), name, corners });
        }
        for (i, d) in self.lists.all(sheet::DOTS).enumerate() {
            out.dots.push((format!("@@@D{i}"), d.on_page(2)));
        }

        // The pins of the parts, in the order of the file.
        let mut pins: Vec<String> = Vec::new();
        for r in self.lists.all(sheet::PARTS) {
            let first = usize::try_from(r.word(10)).unwrap_or(pins.len());
            let count = usize::try_from(r.word(38)).unwrap_or_default().min(self.lists.count(sheet::PART_PINS));
            let part = r.text(94, 40);
            let own = usize::try_from(r.word(14)).ok().and_then(|i| self.parts.get(i));
            let kind = own.and_then(|o| self.design.types.get(&o.kind));
            pins.resize(pins.len().max((first + count).min(1 << 20)), String::new());
            for i in 0..count {
                let number = kind.and_then(|k| match k.role {
                    // `P1-3` is its third pin.
                    Role::Connector => part.rsplit_once('-').map(|n| n.1.to_owned()),
                    _ => {
                        let gate = usize::try_from(r.word(37)).ok().and_then(|g| k.gates.get(g))?;
                        gate.pins.get(i).map(|p| p.number.clone())
                    }
                });
                let own = match kind.map(|k| k.role) {
                    Some(Role::Connector) => part.rsplit_once('-').map_or(&*part, |n| n.0),
                    _ => &part,
                };
                if let (Some(number), Some(pin)) = (number, pins.get_mut(first + i)) {
                    *pin = format!("{own}.{number}");
                }
            }
        }
        const LINK: i32 = 0x2000;
        const DOT: i32 = 0x3000;
        const BUS: i32 = 0x4000;
        let mut nets: BTreeMap<i32, Vec<Way>> = BTreeMap::new();
        let mut net_of: Vec<i32> = Vec::new();
        for w in self.lists.all(sheet::WAYS) {
            let end = |code: i32| match code {
                0..LINK => pins.get(code as usize).filter(|p| !p.is_empty()).cloned(),
                LINK..DOT => Some(format!("@@@O{}", code - LINK)),
                DOT..BUS => Some(format!("@@@D{}", code - DOT)),
                _ => None,
            };
            net_of.push(w.word(4));
            let corners = corners(w.long(2), w.byte(35), sheet::WAY_CORNERS);
            let (Some(a), Some(b)) = (end(w.word(6)), end(w.word(7))) else {
                self.design.skip(word!("wires"));
                continue;
            };
            if corners.len() < 2 || name(w.word(4)).is_none() {
                self.design.skip(word!("wires"));
                continue;
            }
            nets.entry(w.word(4)).or_default().push(Way { ends: [a, b], corners });
        }
        for (i, l) in self.lists.all(sheet::LINKS).enumerate() {
            let at = l.on_page(11);
            let net = usize::try_from(l.word(4)).ok().and_then(|w| net_of.get(w));
            let Some(net) = net.and_then(|n| name(*n)) else {
                self.design.skip(word!("signs of nets"));
                continue;
            };
            let kind = match l.byte(30) as i8 {
                -2 => LinkKind::End,
                -1 => {
                    let on = |b: &&Bus| b.corners.windows(2).any(|w| is_on(at, w[0], w[1]));
                    LinkKind::Bus(out.buses.iter().find(on).map_or(String::new(), |b| b.key.clone()))
                }
                i => {
                    let kind = self.lists.get(sheet::TYPES, l.word(3)).map(|t| t.text(0, 40));
                    LinkKind::Sign(kind.unwrap_or_default(), usize::try_from(i).unwrap_or_default())
                }
            };
            let stand = Stand { at, angle: angle(l.word(13)), mirror: l.byte(28) & 3 };
            out.links.push(Link { key: format!("@@@O{i}"), net, stand, kind });
        }
        for (i, ways) in nets {
            let net = &self.nets[i as usize];
            out.nets.push(Net { ways, ..net.clone() });
        }
    }
}

/// Pictures and other things that Windows let people put in. They lie behind the last sheet.
fn objects(data: &[u8], end: usize, design: &mut Design) {
    const CODE: usize = 38;
    let long = |at: usize| Record(data.get(at..).unwrap_or_default()).long(0);
    let count = long(end).clamp(0, 10_000);
    let mut at = end + 4;
    for i in 0..count {
        // The first one names its kind.
        at += if long(at) as u32 & 0xffff == 0xffff { 6 + (long(at + 4) & 0xff) as usize } else { 2 };
        at += 18;
        let size = usize::try_from(long(at)).unwrap_or(usize::MAX);
        let file = at.checked_add(4).and_then(|a| data.get(a..a.checked_add(size)?));
        let Some(file) = file else {
            (i..count).for_each(|_| design.skip(word!("pictures")));
            return;
        };
        at += 4 + size + CODE + 16;
        let place = |i: usize| (long(at + 4 * i).saturating_add(CORNER)).saturating_mul(2);
        let (from, to) = (pt(place(0), place(1)), pt(place(2), place(3)));
        let page = usize::try_from(long(at + 20) - 1).unwrap_or_default();
        at += 24;
        let page = if page < design.sheets.len() { page } else { 0 };
        design.sheets[page].pictures.push(Picture { from, to, data: inside(file) });
    }
}

/// The picture in an object of Windows. Empty if there is none that could be shown.
fn inside(file: &[u8]) -> Vec<u8> {
    let Some(file) = Compound::read(file) else { return Vec::new() };
    let own = file.streams().iter().find(|s| s.path.ends_with("Ole10Native"));
    let data = own.map_or(&[][..], |s| &s.data);
    let is_picture = |at: usize| {
        let d = data.get(at..).unwrap_or_default();
        let is_bitmap = d.starts_with(b"BM") && (54..=d.len()).contains(&(Record(d).long(1) as usize));
        is_bitmap || d.starts_with(b"\x89PNG\r\n\x1a\n") || d.starts_with(b"\xff\xd8\xff")
    };
    // Behind its length, or behind the name and the folder of the file it was.
    (4..data.len().min(4096)).find(|at| is_picture(*at)).map(|at| data[at..].to_vec()).unwrap_or_default()
}

/// Some arcs of mirrored drawings still are where they were before.
fn arc(r: Record, corner: Pt) -> Arc {
    let own = Arc { begin: r.word(0), sweep: r.word(1), square: (r.at(3), r.at(5)) };
    let (a, b) = own.square;
    let turned = Arc {
        begin: (1800 - own.begin).rem_euclid(3600),
        sweep: -own.sweep,
        square: (pt(-b.x, a.y), pt(-a.x, b.y)),
    };
    let miss = |arc: &Arc| {
        let (a, b) = (arc.square.0.vec(), arc.square.1.vec());
        let (sin, cos) = (f64::from(arc.begin) / 10.0).to_radians().sin_cos();
        let radius = (b.x - a.x) / 2.0;
        let (x, y) = (f64::from(corner.x) - (a.x + b.x) / 2.0, f64::from(corner.y) - (a.y + b.y) / 2.0);
        (x - radius * cos).hypot(y - radius * sin)
    };
    if miss(&own) > 10.0 && miss(&turned) < 10.0 { turned } else { own }
}

/// Whether a place is on a line.
fn is_on(p: Pt, a: Pt, b: Pt) -> bool {
    let (d, v) = ((b - a).vec(), (p - a).vec());
    let along = v.dot(d);
    d.cross(v) == 0.0 && along >= 0.0 && along <= d.dot(d)
}
