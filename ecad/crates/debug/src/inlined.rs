//! Functions that the compiler put into others, and the lines that call them, from the sections `.debug_info` and
//! `.debug_abbrev` (DWARF 2 to 5). Without that the line of an instruction is often one of a library that nobody wrote.

use crate::lines::{Reader, text, word};
use std::collections::HashMap;

/// A call that isn't one any more: the instructions of a function that lie inside of another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Call {
    pub from: u32,
    pub to: u32,
    /// The same for all pieces of one call.
    pub id: u32,
    /// How many others it lies in.
    pub depth: u32,
    /// The line that calls it. Files as in [`crate::Lines`], with `u32::MAX` for none.
    pub file: u32,
    pub line: u32,
    /// The place of its name in [`Calls::names`].
    pub name: u32,
}

/// All of them, by where they begin.
#[derive(Clone, Default, Debug)]
pub(crate) struct Calls {
    all: Vec<Call>,
    /// The farthest end of any up to each.
    ends: Vec<u32>,
    pub names: Vec<String>,
    /// Whether the program has this information.
    pub is_known: bool,
}

impl Calls {
    /// Those that an instruction lies in, the outermost first.
    pub fn around(&self, at: u32) -> Vec<Call> {
        let k = self.all.partition_point(|c| c.from <= at);
        let near = (0..k).rev().take_while(|&i| self.ends[i] > at);
        let mut out: Vec<Call> = near.map(|i| self.all[i]).filter(|c| c.to > at).collect();
        out.sort_by_key(|c| c.depth);
        out
    }

    /// Where each call begins, and the line that makes it.
    pub fn lines(&self) -> impl Iterator<Item = (u32, u32, u32)> {
        self.all.iter().map(|c| (c.from, c.file, c.line))
    }

    /// Whether one of them begins there.
    pub fn is_start(&self, at: u32) -> bool {
        self.all.binary_search_by_key(&at, |c| c.from).is_ok()
    }
}

/// The sections that are read. What isn't there is empty.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sections<'a> {
    pub info: &'a [u8],
    pub shapes: &'a [u8],
    pub ranges: &'a [u8],
    pub lists: &'a [u8],
    pub addresses: &'a [u8],
    pub texts: &'a [u8],
    /// Where each text lies, by number.
    pub text_places: &'a [u8],
    pub line_texts: &'a [u8],
}

/// What a value says.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Value<'a> {
    Number(u64),
    /// An address, and a place in the table of addresses.
    Address(u32),
    Listed(u64),
    /// A place in `.debug_info`, counted from the begin of the unit, or from that of all.
    Near(u64),
    Far(u64),
    Text(&'a str),
    /// A place in a list of ranges, by number.
    RangeListed(u64),
    /// A little program that works out a place.
    Block(&'a [u8]),
    Other,
}

/// How entries of one kind look: what they are, whether others lie in them, and their values with forms and constants.
pub(crate) struct Shape {
    pub tag: u64,
    pub has_more: bool,
    pub values: Vec<(u64, u64, i64)>,
}

pub(crate) fn shapes(bytes: &[u8]) -> Option<HashMap<u64, Shape>> {
    let mut r = Reader(bytes);
    let mut out = HashMap::new();
    loop {
        let code = r.number()?;
        if code == 0 {
            return Some(out);
        }
        let (tag, has_more) = (r.number()?, r.byte()? != 0);
        let mut values = Vec::new();
        loop {
            let (what, form) = (r.number()?, r.number()?);
            let own = if form == 0x21 { r.signed()? } else { 0 };
            if (what, form) == (0, 0) {
                break;
            }
            values.push((what, form, own));
        }
        out.insert(code, Shape { tag, has_more, values });
    }
}

/// The unit that is read.
pub(crate) struct Unit {
    pub version: u16,
    /// Bytes of an address.
    pub size: usize,
    pub begin: u32,
    pub addresses: usize,
    pub lists: usize,
    pub texts: usize,
}

pub(crate) fn small(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |all, b| all << 8 | u64::from(*b))
}

pub(crate) fn value<'a>(r: &mut Reader<'a>, form: u64, constant: i64, unit: &Unit, s: &Sections<'a>) -> Option<Value<'a>> {
    use Value::*;
    let mut number = |count: usize| r.take(count).map(small);
    Some(match form {
        0x01 => Address(number(unit.size)? as u32),
        0x0B | 0x0C => Number(number(1)?),
        0x05 => Number(number(2)?),
        0x06 | 0x17 => Number(number(4)?),
        0x07 => Number(number(8)?),
        0x14 | 0x20 | 0x24 => {
            number(8)?;
            Other
        }
        0x1C => {
            number(4)?;
            Other
        }
        0x1E => {
            r.take(16)?;
            Other
        }
        0x0D => Number(r.signed()? as u64),
        0x0F => Number(r.number()?),
        0x19 => Number(1),
        0x21 => Number(constant as u64),
        0x08 => Text(r.text()?),
        0x0E => Text(text(s.texts, number(4)? as usize).unwrap_or("?")),
        0x1F => Text(text(s.line_texts, number(4)? as usize).unwrap_or("?")),
        0x11 => Near(number(1)?),
        0x12 => Near(number(2)?),
        0x13 => Near(number(4)?),
        0x15 => Near(r.number()?),
        0x10 => Far(number(if unit.version == 2 { unit.size } else { 4 })?),
        0x1B => Listed(r.number()?),
        0x29 => Listed(number(1)?),
        0x2A => Listed(number(2)?),
        0x2B => Listed(number(3)?),
        0x2C => Listed(number(4)?),
        0x23 => RangeListed(r.number()?),
        0x1A => Text(unit.text(r.number()?, s).unwrap_or("?")),
        0x25..=0x28 => Text(unit.text(number(form as usize - 0x24)?, s).unwrap_or("?")),
        0x22 => {
            r.number()?;
            Other
        }
        0x1D => {
            number(4)?;
            Other
        }
        0x0A | 0x03 | 0x04 | 0x09 | 0x18 => {
            let length = match form {
                0x0A => number(1)?,
                0x03 => number(2)?,
                0x04 => number(4)?,
                _ => r.number()?,
            };
            Block(r.take(usize::try_from(length).ok()?)?)
        }
        0x16 => {
            let own = r.number()?;
            if own == 0x16 {
                return None;
            }
            return value(r, own, 0, unit, s);
        }
        _ => return None,
    })
}

impl Unit {
    fn text<'a>(&self, k: u64, s: &Sections<'a>) -> Option<&'a str> {
        let at = self.texts.checked_add(usize::try_from(k).ok()?.checked_mul(4)?)?;
        text(s.texts, crate::lines::word(s.text_places, at)? as usize)
    }

    pub fn listed(&self, k: u64, s: &Sections) -> Option<u32> {
        let at = self.addresses.checked_add(usize::try_from(k).ok()?.checked_mul(self.size)?)?;
        Some(small(s.addresses.get(at..at.checked_add(self.size)?)?) as u32)
    }

    fn address(&self, v: Value, s: &Sections) -> Option<u32> {
        match v {
            Value::Address(at) => Some(at),
            Value::Listed(k) => self.listed(k, s),
            _ => None,
        }
    }

    /// The pieces that lie in a list.
    fn pieces(&self, v: Value, s: &Sections) -> Option<Vec<(u32, u32)>> {
        let mut out = Vec::new();
        let mut base = self.begin;
        if self.version < 5 {
            let Value::Number(at) = v else { return None };
            let mut r = Reader(s.ranges.get(usize::try_from(at).ok()?..)?);
            loop {
                let (from, to) = (small(r.take(self.size)?) as u32, small(r.take(self.size)?) as u32);
                match (from, to) {
                    (0, 0) => return Some(out),
                    (u32::MAX, to) => base = to,
                    (from, to) => out.push((base.wrapping_add(from), base.wrapping_add(to))),
                }
            }
        }
        let at = match v {
            Value::Number(at) => usize::try_from(at).ok()?,
            Value::RangeListed(k) => {
                let at = self.lists.checked_add(usize::try_from(k).ok()?.checked_mul(4)?)?;
                self.lists.checked_add(word(s.lists, at)? as usize)?
            }
            _ => return None,
        };
        let mut r = Reader(s.lists.get(at..)?);
        let plain = |r: &mut Reader| r.take(self.size).map(|b| small(b) as u32);
        loop {
            match r.byte()? {
                0 => return Some(out),
                1 => base = self.listed(r.number()?, s)?,
                2 => out.push((self.listed(r.number()?, s)?, self.listed(r.number()?, s)?)),
                3 => {
                    let from = self.listed(r.number()?, s)?;
                    out.push((from, from.wrapping_add(r.number()? as u32)));
                }
                4 => {
                    let (from, to) = (r.number()? as u32, r.number()? as u32);
                    out.push((base.wrapping_add(from), base.wrapping_add(to)));
                }
                5 => base = plain(&mut r)?,
                6 => out.push((plain(&mut r)?, plain(&mut r)?)),
                7 => {
                    let from = plain(&mut r)?;
                    out.push((from, from.wrapping_add(r.number()? as u32)));
                }
                _ => return None,
            }
        }
    }
}

/// A function as it is described: its name, or where that is.
type Described<'a> = HashMap<u64, (Option<&'a str>, Option<u64>)>;

/// Reads all calls. `files` says for each table of lines what its files are in [`crate::Lines`].
pub(crate) fn read(s: &Sections, files: &HashMap<usize, Vec<u32>>) -> Calls {
    let mut out = Calls { is_known: !s.info.is_empty(), ..Calls::default() };
    let mut described = Described::new();
    // The place of the description of each.
    let mut named: Vec<Option<u64>> = Vec::new();
    let mut at = 0;
    while let Some(length) = word(s.info, at) {
        let Some(own) = s.info.get(at + 4..).and_then(|b| b.get(..length as usize)) else { break };
        // What can't be read here may be followed by something that can.
        let _ = unit(own, at, s, files, &mut out.all, &mut described, &mut named);
        at += 4 + length as usize;
    }
    let mut places: HashMap<&str, u32> = HashMap::new();
    for call in &mut out.all {
        let mut next = named[call.id as usize];
        let mut name = "?";
        // One leads to the next, but never in a circle.
        for _ in 0..4 {
            let Some((own, more)) = next.and_then(|n| described.get(&n)) else { break };
            if let Some(own) = own {
                name = own;
                break;
            }
            next = *more;
        }
        call.name = *places.entry(name).or_insert_with(|| {
            out.names.push(name.to_owned());
            out.names.len() as u32 - 1
        });
    }
    out.all.retain(|c| c.from != 0 && c.from < c.to);
    out.all.sort_by_key(|c| (c.from, c.depth));
    let mut most = 0;
    out.ends = out.all.iter().map(|c| { most = most.max(c.to); most }).collect();
    out
}

fn unit<'a>(
    own: &'a [u8],
    begin: usize,
    s: &Sections<'a>,
    tables: &HashMap<usize, Vec<u32>>,
    out: &mut Vec<Call>,
    described: &mut Described<'a>,
    named: &mut Vec<Option<u64>>,
) -> Option<()> {
    const INLINED: u64 = 0x1D;
    const FUNCTION: u64 = 0x2E;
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
        // With a number for it, and types with one more place.
        4 | 5 => drop(r.take(8)?),
        _ => return None,
    }
    if !matches!(size, 2 | 4) {
        return None;
    }
    let shapes = shapes(s.shapes.get(from as usize..)?)?;
    let mut unit = Unit { version, size: size.into(), begin: 0, addresses: 8, lists: 12, texts: 8 };
    let mut files: &[u32] = &[];
    // For each level whether it is a call.
    let mut levels: Vec<bool> = Vec::new();
    let mut is_first = true;
    while !r.0.is_empty() {
        let place = (begin + 4 + own.len() - r.0.len()) as u64;
        let code = r.number()?;
        if code == 0 {
            levels.pop();
            continue;
        }
        let shape = shapes.get(&code)?;
        let (mut name, mut origin, mut low, mut high, mut list, mut file, mut line, mut table) =
            (None, None, None, None, None, None, 0, None);
        for &(what, form, constant) in &shape.values {
            let v = value(&mut r, form, constant, &unit, s)?;
            match (what, v) {
                (0x03, Value::Text(own)) => name = Some(own),
                // The same function, described elsewhere.
                (0x31 | 0x47, Value::Near(own)) => origin = Some(begin as u64 + own),
                (0x31 | 0x47, Value::Far(own)) => origin = Some(own),
                (0x11, v) => low = Some(v),
                (0x12, v) => high = Some(v),
                (0x55, v) => list = Some(v),
                (0x58, Value::Number(own)) => file = Some(own),
                (0x59, Value::Number(own)) => line = own as u32,
                (0x10, Value::Number(own)) => table = Some(own),
                (0x73, Value::Number(own)) => unit.addresses = own as usize,
                (0x74, Value::Number(own)) => unit.lists = own as usize,
                _ => {}
            }
        }
        let low = low.and_then(|v| unit.address(v, s));
        if std::mem::take(&mut is_first) {
            unit.begin = low.unwrap_or(0);
            if let Some(own) = table.and_then(|t| tables.get(&(t as usize))) {
                files = own;
            }
        }
        match shape.tag {
            FUNCTION => drop(described.insert(place, (name, origin))),
            INLINED => {
                let id = named.len() as u32;
                named.push(origin);
                let depth = levels.iter().filter(|l| **l).count() as u32;
                let file = file.and_then(|f| files.get(f as usize)).copied().unwrap_or(u32::MAX);
                let pieces = match (low, high, list) {
                    (Some(low), Some(Value::Number(size)), _) => vec![(low, low.wrapping_add(size as u32))],
                    (Some(low), Some(high), _) => vec![(low, unit.address(high, s).unwrap_or(low))],
                    (_, _, Some(list)) => unit.pieces(list, s).unwrap_or_default(),
                    _ => Vec::new(),
                };
                out.extend(pieces.into_iter().map(|(from, to)| Call { from, to, id, depth, file, line, name: 0 }));
            }
            _ => {}
        }
        if shape.has_more {
            levels.push(shape.tag == INLINED);
        }
    }
    Some(())
}
