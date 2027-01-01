//! The variables of a program that always have the same place: their names, what they are, and how their bytes read, from
//! the debug information (DWARF 2 to 5), or from the table of symbols if there is none.

use crate::inlined::{Sections, Shape, Unit, Value, shapes, small, value};
use crate::lines::{Reader, half, is_library, plain_name, sections, text, word};
use std::collections::HashMap;
use std::path::Path;

/// What a variable is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    /// So many bytes, with a sign or without one.
    Signed(u32),
    Unsigned(u32),
    Float(u32),
    Truth,
    Letter,
    Pointer(u32),
    /// Names for numbers.
    Names(u32, Vec<(i64, String)>),
    Many(Box<Kind>, u32),
    /// Parts with their names and where they lie, and the size of all.
    Group(Vec<(String, u32, Kind)>, u32),
    /// Nobody says what it is.
    Bytes(u32),
}

impl Kind {
    pub fn size(&self) -> u32 {
        match self {
            Kind::Signed(n) | Kind::Unsigned(n) | Kind::Float(n) | Kind::Pointer(n) | Kind::Names(n, _) | Kind::Bytes(n) | Kind::Group(_, n) => *n,
            Kind::Truth | Kind::Letter => 1,
            Kind::Many(own, count) => own.size().saturating_mul(*count),
        }
    }

    /// What it is, in one short word or two.
    pub fn name(&self) -> String {
        match self {
            Kind::Signed(n) => format!("i{}", n * 8),
            Kind::Unsigned(n) => format!("u{}", n * 8),
            Kind::Float(n) => format!("f{}", n * 8),
            Kind::Truth => "bool".to_owned(),
            Kind::Letter => "char".to_owned(),
            Kind::Pointer(_) => "pointer".to_owned(),
            Kind::Names(..) => "enum".to_owned(),
            Kind::Many(own, n) => format!("{} × {n}", own.name()),
            Kind::Group(..) => "struct".to_owned(),
            Kind::Bytes(n) => format!("{n} bytes"),
        }
    }

    /// The value that these bytes hold.
    pub fn show(&self, bytes: &[u8]) -> String {
        let Some(own) = bytes.get(..self.size() as usize) else { return "?".to_owned() };
        match self {
            Kind::Signed(n @ 1..=8) => signed(own, *n).to_string(),
            Kind::Unsigned(1..=8) => small(own).to_string(),
            Kind::Float(4) => f32::from_bits(small(own) as u32).to_string(),
            Kind::Float(8) => f64::from_bits(small(own)).to_string(),
            Kind::Truth => match own[0] {
                0 => "false".to_owned(),
                1 => "true".to_owned(),
                n => n.to_string(),
            },
            Kind::Letter => match own[0] {
                c @ 32..=126 => format!("{} '{}'", c, c as char),
                c => c.to_string(),
            },
            Kind::Pointer(_) => format!("{:#x}", small(own)),
            Kind::Names(n, names) => {
                let number = signed(own, *n);
                let same = |k: i64| k == number || k as u64 == small(own);
                names.iter().find(|(k, _)| same(*k)).map_or_else(|| number.to_string(), |(_, name)| name.clone())
            }
            Kind::Many(each, _) if **each == Kind::Letter => {
                let end = own.iter().position(|b| *b == 0).unwrap_or(own.len());
                format!("{:?}", String::from_utf8_lossy(&own[..end]))
            }
            Kind::Many(each, count) => {
                const MOST: usize = 16;
                let size = each.size().max(1) as usize;
                let mut all: Vec<String> = own.chunks(size).take(MOST).map(|b| each.show(b)).collect();
                if *count as usize > MOST {
                    all.push("…".to_owned());
                }
                format!("[{}]", all.join(", "))
            }
            Kind::Group(parts, _) => {
                let each = |(name, at, kind): &(String, u32, Kind)| {
                    let value = own.get(*at as usize..).map_or_else(|| "?".to_owned(), |b| kind.show(b));
                    if name.is_empty() { value } else { format!("{name}: {value}") }
                };
                format!("{{{}}}", parts.iter().map(each).collect::<Vec<_>>().join(", "))
            }
            _ => own.iter().take(16).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
        }
    }
}

fn signed(bytes: &[u8], count: u32) -> i64 {
    let shift = 64 - 8 * count.clamp(1, 8);
    (small(bytes) as i64) << shift >> shift
}

/// One with a place of its own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Variable {
    pub name: String,
    /// The file it is from, without folders. Empty if nobody says.
    pub file: String,
    /// Whether somebody wrote it for this program. Else it came with the compiler or a library.
    pub is_own: bool,
    pub at: u32,
    pub kind: Kind,
}

/// Those of a program, their own first. If it is a file without them, such as `lamp.hex`, from `lamp.elf` beside it.
pub fn variables(path: &Path) -> Vec<Variable> {
    let own = |path: &Path| std::fs::read(path).ok().and_then(|b| read_variables(&b));
    let with = |end: &str| own(&path.with_extension(end));
    own(path).or_else(|| with("elf")).or_else(|| with("")).unwrap_or_default()
}

/// The same from the bytes of an ELF file. None if it is none.
pub fn read_variables(bytes: &[u8]) -> Option<Vec<Variable>> {
    let sections = sections(bytes)?;
    let find = |name: &str| sections.iter().find(|s| s.name == name).map_or(&[][..], |s| s.bytes.as_slice());
    let own = Sections {
        info: find(".debug_info"),
        shapes: find(".debug_abbrev"),
        ranges: &[],
        lists: &[],
        addresses: find(".debug_addr"),
        texts: find(".debug_str"),
        text_places: find(".debug_str_offsets"),
        line_texts: find(".debug_line_str"),
    };
    let places = places(bytes)?;
    let mut all = Entries::default();
    let mut at = 0;
    while let Some(length) = word(own.info, at) {
        let Some(unit) = own.info.get(at + 4..).and_then(|b| b.get(..length as usize)) else { break };
        let _ = all.unit(unit, at, &own);
        at += 4 + length as usize;
    }
    let mut out = all.variables();
    if out.is_empty() {
        out = symbols(find(".symtab"), find(".strtab"));
    }
    // What can't change isn't one, and what the linker has left out lies at the begin.
    out.retain(|v| v.at != 0 && v.kind.size() > 0 && places.iter().any(|(from, to)| (*from..*to).contains(&v.at)));
    out.sort_by(|a, b| (!a.is_own, &a.file, a.at, &a.name).cmp(&(!b.is_own, &b.file, b.at, &b.name)));
    out.dedup_by(|a, b| a.at == b.at && a.name == b.name);
    Some(out)
}

/// Where the program can write.
fn places(bytes: &[u8]) -> Option<Vec<(u32, u32)>> {
    let (from, size, count) = (word(bytes, 32)? as usize, usize::from(half(bytes, 46)?), usize::from(half(bytes, 48)?));
    let one = |k: usize| {
        let h = bytes.get(from.checked_add(k * size)?..)?.get(..40)?;
        let (flags, at, length) = (word(h, 8)?, word(h, 12)?, word(h, 20)?);
        (flags & 3 == 3).then_some((at, at.saturating_add(length)))
    };
    Some((0..count).filter_map(one).collect())
}

/// Without debug information only the names, the places and the sizes are known.
fn symbols(all: &[u8], names: &[u8]) -> Vec<Variable> {
    let one = |own: &[u8]| {
        let (name, at, size) = (word(own, 0)?, word(own, 4)?, word(own, 8)?);
        if own[12] & 15 != 1 || size == 0 {
            return None;
        }
        let kind = if matches!(size, 1 | 2 | 4) { Kind::Unsigned(size) } else { Kind::Bytes(size) };
        Some(Variable { name: plain_name(text(names, name as usize)?), file: String::new(), is_own: true, at, kind })
    };
    all.chunks_exact(16).filter_map(one).collect()
}

/// One entry, as far as it matters.
#[derive(Default)]
struct Entry<'a> {
    tag: u64,
    parent: u64,
    name: Option<&'a str>,
    kind: Option<u64>,
    /// The same one, described elsewhere.
    origin: Option<u64>,
    size: Option<u64>,
    encoding: u64,
    count: Option<u64>,
    place: Option<u32>,
    within: u64,
    number: i64,
    file: u32,
}

#[derive(Default)]
struct Entries<'a> {
    all: HashMap<u64, Entry<'a>>,
    /// Those that lie in others, in their order.
    inside: HashMap<u64, Vec<u64>>,
    placed: Vec<u64>,
    /// Folder and name of each unit, and bytes of an address there.
    files: Vec<(String, u32)>,
}

/// An address, and perhaps a number on top, as where several variables were laid together. All else isn't one fixed place.
fn placed(own: &[u8], unit: &Unit, s: &Sections) -> Option<u32> {
    let mut r = Reader(own);
    let at = match r.byte()? {
        0x03 => small(r.take(unit.size)?) as u32,
        0xA1 => unit.listed(r.number()?, s)?,
        _ => return None,
    };
    match r.byte() {
        None => Some(at),
        Some(0x23) => {
            let more = r.number()? as u32;
            r.0.is_empty().then_some(at.wrapping_add(more))
        }
        Some(_) => None,
    }
}

const ARRAY: u64 = 0x01;
const CLASS: u64 = 0x02;
const ENUM: u64 = 0x04;
const MEMBER: u64 = 0x0D;
const POINTER: u64 = 0x0F;
const REFERENCE: u64 = 0x10;
const UNIT: u64 = 0x11;
const STRUCT: u64 = 0x13;
const TYPEDEF: u64 = 0x16;
const UNION: u64 = 0x17;
const RANGE: u64 = 0x21;
const BASE: u64 = 0x24;
const CONST: u64 = 0x26;
const ENUMERATOR: u64 = 0x28;
const VARIABLE: u64 = 0x34;
const VOLATILE: u64 = 0x35;
const NAMESPACE: u64 = 0x39;
const ATOMIC: u64 = 0x47;

impl<'a> Entries<'a> {
    fn unit(&mut self, own: &'a [u8], begin: usize, s: &Sections<'a>) -> Option<()> {
        let mut r = Reader(own);
        let version = r.half()?;
        let (kind, from, size) = match version {
            2..=4 => {
                let from = r.word()?;
                (1, from, r.byte()?)
            }
            5 => {
                let (kind, size) = (r.byte()?, r.byte()?);
                (kind, r.word()?, size)
            }
            _ => return None,
        };
        match kind {
            1 | 3 => {}
            4 | 5 => drop(r.take(8)?),
            _ => return None,
        }
        if !matches!(size, 2 | 4) {
            return None;
        }
        let shapes: HashMap<u64, Shape> = shapes(s.shapes.get(from as usize..)?)?;
        let mut unit = Unit { version, size: size.into(), begin: 0, addresses: 8, lists: 12, texts: 8 };
        let number = self.files.len() as u32;
        self.files.push((String::new(), size.into()));
        let mut above: Vec<u64> = Vec::new();
        while !r.0.is_empty() {
            let place = (begin + 4 + own.len() - r.0.len()) as u64;
            let code = r.number()?;
            if code == 0 {
                above.pop();
                continue;
            }
            let shape = shapes.get(&code)?;
            let mut entry = Entry { tag: shape.tag, parent: above.last().copied().unwrap_or(0), file: number, ..Entry::default() };
            let mut folder = "";
            if shape.tag == UNIT {
                // The tables of a unit may be named after what needs them.
                let mut ahead = Reader(r.0);
                for &(what, form, constant) in &shape.values {
                    match (what, value(&mut ahead, form, constant, &unit, s)?) {
                        (0x72, Value::Number(own)) => unit.texts = own as usize,
                        (0x73, Value::Number(own)) => unit.addresses = own as usize,
                        _ => {}
                    }
                }
            }
            for &(what, form, constant) in &shape.values {
                let v = value(&mut r, form, constant, &unit, s)?;
                let to = match v {
                    Value::Near(own) => Some(begin as u64 + own),
                    Value::Far(own) => Some(own),
                    _ => None,
                };
                match (what, v) {
                    (0x03, Value::Text(own)) => entry.name = Some(own),
                    (0x1B, Value::Text(own)) => folder = own,
                    (0x49, _) => entry.kind = to,
                    (0x31 | 0x47, _) => entry.origin = to,
                    (0x0B, Value::Number(n)) => entry.size = Some(n),
                    (0x3E, Value::Number(n)) => entry.encoding = n,
                    (0x37, Value::Number(n)) => entry.count = Some(n),
                    // The last one, not how many.
                    (0x2F, Value::Number(n)) => entry.count = entry.count.or(Some(n.wrapping_add(1))),
                    (0x38, Value::Number(n)) => entry.within = n,
                    (0x1C, Value::Number(n)) => entry.number = n as i64,
                    (0x02, Value::Block(own)) => entry.place = placed(own, &unit, s),
                    _ => {}
                }
            }
            match shape.tag {
                UNIT => self.files.last_mut()?.0 = format!("{folder}/{}", entry.name.unwrap_or("")),
                VARIABLE if entry.place.is_some() => self.placed.push(place),
                MEMBER | RANGE | ENUMERATOR => self.inside.entry(entry.parent).or_default().push(place),
                _ => {}
            }
            if shape.has_more {
                above.push(place);
            }
            self.all.insert(place, entry);
        }
        Some(())
    }

    fn kind(&self, at: Option<u64>, depth: u32, size: u32) -> Kind {
        let Some((place, e)) = at.and_then(|p| Some((p, self.all.get(&p)?))) else { return Kind::Bytes(0) };
        let own = e.size.map(|n| n as u32);
        if depth > 6 {
            return Kind::Bytes(own.unwrap_or(0));
        }
        let inside = self.inside.get(&place).map_or(&[][..], Vec::as_slice);
        match e.tag {
            TYPEDEF | CONST | VOLATILE | ATOMIC => self.kind(e.kind, depth + 1, size),
            BASE => {
                let n = own.unwrap_or(4);
                match (e.encoding, n) {
                    (0x02, _) => Kind::Truth,
                    (0x04, _) => Kind::Float(n),
                    // A `char`, and not one of the many that are meant as a small number.
                    (0x06 | 0x08, 1) if e.name == Some("char") => Kind::Letter,
                    (0x05 | 0x06 | 0x0D, _) => Kind::Signed(n),
                    _ => Kind::Unsigned(n),
                }
            }
            POINTER | REFERENCE => Kind::Pointer(own.unwrap_or(size)),
            ENUM => {
                let names = inside.iter().filter_map(|p| self.all.get(p)).filter_map(|e| Some((e.number, e.name?.to_owned())));
                Kind::Names(own.unwrap_or(4), names.collect())
            }
            ARRAY => {
                let each = self.kind(e.kind, depth + 1, size);
                // The last one is the innermost.
                let counts = inside.iter().filter_map(|p| self.all.get(p)).map(|e| e.count.unwrap_or(0).min(1 << 20) as u32);
                counts.rev().fold(each, |own, count| Kind::Many(Box::new(own), count))
            }
            STRUCT | CLASS | UNION => {
                let parts = inside.iter().filter_map(|p| self.all.get(p)).filter(|e| e.tag == MEMBER && e.place.is_none());
                let parts = parts.map(|e| (e.name.unwrap_or("").to_owned(), e.within as u32, self.kind(e.kind, depth + 1, size)));
                let parts: Vec<_> = parts.filter(|p| p.2.size() > 0).collect();
                match &parts[..] {
                    // A cover around one thing, as Rust has many, reads like that thing.
                    [(_, 0, own)] if Some(own.size()) == e.size.map(|n| n as u32) => own.clone(),
                    [] => Kind::Bytes(own.unwrap_or(0)),
                    _ => Kind::Group(parts, own.unwrap_or(0)),
                }
            }
            _ => Kind::Bytes(own.unwrap_or(0)),
        }
    }

    fn variables(&self) -> Vec<Variable> {
        let one = |place: &u64| {
            let e = self.all.get(place)?;
            // Its name and kind may stand where it was declared.
            let other = e.origin.and_then(|o| self.all.get(&o));
            let mut name = e.name.or(other.and_then(|o| o.name))?.to_owned();
            let mut above = other.map_or(e.parent, |o| o.parent);
            while let Some(p) = self.all.get(&above).filter(|p| p.tag != UNIT) {
                if let (NAMESPACE | STRUCT | CLASS, Some(own)) = (p.tag, p.name) {
                    name = format!("{own}::{name}");
                }
                above = p.parent;
            }
            let (file, size) = &self.files[e.file as usize];
            let kind = self.kind(e.kind.or(other.and_then(|o| o.kind)), 0, *size);
            let plain = file.split("/@/").next().unwrap_or("").replace('\\', "/");
            let short = plain.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_owned();
            Some(Variable { name, file: short, is_own: !is_foreign(file), at: e.place?, kind })
        };
        self.placed.iter().filter_map(one).collect()
    }
}

/// Whether a file came with the compiler, a board's package or a library.
fn is_foreign(file: &str) -> bool {
    let file = file.replace('\\', "/");
    const MARKS: [&str; 12] = [
        "/.cargo/", "/hardware/", "/cores/", "/packages/", "esp-idf", "/libraries/", "/newlib", "/gcc", "/libgcc", "/zephyr/", "/modules/", "/sdk/",
    ];
    is_library(&file) || MARKS.iter().any(|m| file.contains(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_as_people_write_them() {
        assert_eq!(Kind::Signed(2).show(&[0xFE, 0xFF]), "-2");
        assert_eq!(Kind::Float(4).show(&1.5f32.to_le_bytes()), "1.5");
        assert_eq!(Kind::Letter.show(b"A"), "65 'A'");
        assert_eq!(Kind::Many(Box::new(Kind::Letter), 6).show(b"on\0\0\0\0"), "\"on\"");
        assert_eq!(Kind::Many(Box::new(Kind::Unsigned(1)), 3).show(&[1, 2, 3]), "[1, 2, 3]");
        let pair = Kind::Group(vec![("x".to_owned(), 0, Kind::Unsigned(1)), ("y".to_owned(), 2, Kind::Signed(2))], 4);
        assert_eq!(pair.show(&[7, 0, 0xFF, 0xFF]), "{x: 7, y: -1}");
        assert_eq!(Kind::Names(1, vec![(0, "Off".to_owned()), (1, "On".to_owned())]).show(&[1]), "On");
        assert_eq!(Kind::Unsigned(4).show(&[1]), "?");
    }
}
