//! Which line of a program an instruction belongs to. Compilers write that into the ELF file with its debug information
//! (DWARF, the section `.debug_line`), and the names of functions into its table of symbols. What was put into other
//! functions is in [`crate::inlined`].

use crate::inlined::{self, Call, Calls, Sections};
use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::path::Path;

/// The first instruction of a piece that belongs to a line.
#[derive(Clone, Copy, Debug)]
struct Row {
    at: u32,
    file: u32,
    line: u32,
    /// A good place to stop at.
    is_start: bool,
    /// Nothing is known from here on.
    is_end: bool,
}

#[derive(Clone, Debug)]
struct Symbol {
    at: u32,
    size: u32,
    name: String,
}

/// Lines and functions of a program.
#[derive(Clone, Default, Debug)]
pub struct Lines {
    files: Vec<String>,
    /// By their addresses.
    rows: Vec<Row>,
    functions: Vec<Symbol>,
    calls: Calls,
}

/// Where an instruction is in the source.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// As the compiler was told.
    pub file: String,
    pub line: u32,
    pub function: Option<String>,
}

impl Place {
    /// The file without its folders.
    pub fn name(&self) -> &str {
        self.file.rsplit(['/', '\\']).next().unwrap_or(&self.file)
    }
}

/// `main.c:42 in loop`
impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.name(), self.line)?;
        match &self.function {
            Some(own) => write!(f, " in {own}"),
            None => Ok(()),
        }
    }
}

impl Lines {
    /// Those of a program. If it is a file without them, such as `lamp.hex`, they come from `lamp.elf` beside it.
    pub fn open(path: &Path) -> Lines {
        let own = |path: &Path| std::fs::read(path).ok().and_then(|b| Lines::read(&b));
        let with = |end: &str| own(&path.with_extension(end));
        own(path).or_else(|| with("elf")).or_else(|| with("")).unwrap_or_default()
    }

    /// Reads an ELF file for a processor of 32 or 8 bits. None if it is none.
    pub fn read(bytes: &[u8]) -> Option<Lines> {
        let sections = sections(bytes)?;
        let find = |name: &str| sections.iter().find(|s| s.name == name).map(|s| s.bytes.as_slice());
        let mut out = Lines::default();
        if let Some(own) = find(".debug_line") {
            let texts = [find(".debug_line_str").unwrap_or(&[]), find(".debug_str").unwrap_or(&[])];
            let mut units = Units { files: HashMap::new(), tables: HashMap::new(), out: &mut out };
            let mut rest = own;
            while let Some(after) = units.unit(rest, own.len() - rest.len(), texts) {
                rest = after;
            }
            let own = |name: &str| find(name).unwrap_or(&[]);
            let sections = Sections {
                info: own(".debug_info"),
                shapes: own(".debug_abbrev"),
                ranges: own(".debug_ranges"),
                lists: own(".debug_rnglists"),
                addresses: own(".debug_addr"),
                texts: own(".debug_str"),
                text_places: own(".debug_str_offsets"),
                line_texts: own(".debug_line_str"),
            };
            let tables = units.tables;
            out.calls = inlined::read(&sections, &tables);
        }
        // The end of one piece may be the begin of the next one.
        out.rows.sort_by_key(|r| (r.at, !r.is_end));
        if let (Some(all), Some(names)) = (find(".symtab"), find(".strtab")) {
            for own in all.chunks_exact(16) {
                let (name, at, size) = (word(own, 0)?, word(own, 4)?, word(own, 8)?);
                // Functions alone.
                if own[12] & 15 == 2 && own[14..16] != [0, 0] {
                    let name = plain_name(text(names, name as usize)?);
                    let at = if is_arm(bytes) { at & !1 } else { at };
                    out.functions.push(Symbol { at, size, name });
                }
            }
        }
        out.functions.sort_by_key(|s| s.at);
        Some(out)
    }

    /// Whether nothing is known, as the program was made without debug information.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.functions.is_empty()
    }

    /// The function that an instruction belongs to.
    pub fn function(&self, at: u32) -> Option<&str> {
        let k = self.functions.partition_point(|s| s.at <= at).checked_sub(1)?;
        let own = &self.functions[k];
        (own.size == 0 || at - own.at < own.size).then_some(own.name.as_str())
    }

    /// The line that an instruction belongs to. If the compiler put a function of a library there, it is the line that
    /// calls it.
    pub fn place(&self, at: u32) -> Option<Place> {
        let (calls, (file, line)) = self.stand(at);
        self.named(at, &calls, file, line)
    }

    fn named(&self, at: u32, calls: &[Call], file: u32, line: u32) -> Option<Place> {
        let file = self.files.get(file as usize).filter(|_| line > 0)?.clone();
        let inner = calls.last().map(|c| self.calls.names[c.name as usize].as_str());
        Some(Place { file, line, function: inner.or(self.function(at)).map(str::to_owned) })
    }

    /// The same, and then the line that called that function, if the compiler made one of both, and so on.
    pub fn places(&self, at: u32) -> Vec<Place> {
        let (calls, (file, line)) = self.stand(at);
        let mut out = Vec::from_iter(self.named(at, &calls, file, line));
        for k in (0..calls.len()).rev() {
            let Call { file, line, .. } = calls[k];
            if self.is_own(file, line) {
                out.extend(self.named(at, &calls[..k], file, line));
            }
        }
        out
    }

    /// The line that comes next. A call that begins with this instruction has not been made yet.
    pub fn next(&self, at: u32) -> Option<Place> {
        let mut calls = self.stand(at).0;
        calls.truncate(calls.iter().position(|c| c.from == at).unwrap_or(calls.len()));
        let frame: Vec<u32> = calls.iter().map(|c| c.id).collect();
        let (file, line) = self.line_in(at, &frame)?;
        if self.is_own(file, line) { self.named(at, &calls, file, line) } else { self.place(at) }
    }

    fn row(&self, at: u32) -> Option<&Row> {
        let k = self.rows.partition_point(|r| r.at <= at).checked_sub(1)?;
        Some(&self.rows[k]).filter(|r| !r.is_end)
    }

    /// Whether somebody who wrote the program knows this line.
    fn is_own(&self, file: u32, line: u32) -> bool {
        line > 0 && self.files.get(file as usize).is_some_and(|f| !is_library(f))
    }

    /// The innermost function that isn't one of a library, as the calls that lead to it, and the line there. Line 0 is
    /// what the compiler made by itself, or nothing is known.
    fn stand(&self, at: u32) -> (Vec<Call>, (u32, u32)) {
        let mut calls = self.calls.around(at);
        let Some(row) = self.row(at) else { return (calls, (u32::MAX, 0)) };
        if self.is_own(row.file, row.line) {
            return (calls, (row.file, row.line));
        }
        if !self.calls.is_known {
            // The one before is most often the one that asks for it.
            let begin = self.functions.partition_point(|s| s.at <= at).checked_sub(1).map_or(at, |k| self.functions[k].at);
            let k = self.rows.partition_point(|r| r.at <= at);
            let mut before = self.rows[..k].iter().rev().take_while(|r| r.at >= begin && !r.is_end);
            let own = before.find(|r| self.is_own(r.file, r.line)).unwrap_or(row);
            return (calls, (own.file, own.line));
        }
        let all = calls.clone();
        while let Some(last) = calls.pop() {
            if self.is_own(last.file, last.line) {
                return (calls, (last.file, last.line));
            }
        }
        (all, (row.file, row.line))
    }

    /// The calls that lead to the function that [`Lines::next`] tells, of those that the compiler made one with others.
    pub(crate) fn frame(&self, at: u32) -> Vec<u32> {
        self.stand(at).0.iter().take_while(|c| c.from != at).map(|c| c.id).collect()
    }

    /// The line of an instruction as that function sees it: that of the call if it lies in another one. None if it isn't
    /// in that function at all.
    pub(crate) fn line_in(&self, at: u32, frame: &[u32]) -> Option<(u32, u32)> {
        let calls = self.calls.around(at);
        if calls.len() < frame.len() || calls.iter().zip(frame).any(|(c, id)| c.id != *id) {
            return None;
        }
        if let Some(call) = calls.get(frame.len()) {
            return Some((call.file, call.line));
        }
        Some(self.row(at).map_or((u32::MAX, 0), |r| (r.file, r.line)))
    }

    /// Whether an instruction is the first one of a line, or of a call.
    pub(crate) fn is_start(&self, at: u32) -> bool {
        let k = self.rows.partition_point(|r| r.at < at);
        let is_row = self.rows[k..].iter().take_while(|r| r.at == at).any(|r| r.is_start && !r.is_end && r.line > 0);
        is_row || self.calls.is_start(at)
    }

    /// Whether an instruction is the first one of a function.
    pub(crate) fn is_entry(&self, at: u32) -> bool {
        self.functions.binary_search_by_key(&at, |s| s.at).is_ok()
    }

    /// The instructions from one on that belong to the same line of that function. All of the function if no line is
    /// known.
    pub(crate) fn range(&self, at: u32, frame: &[u32]) -> (u32, u32) {
        let Some(own) = self.line_in(at, frame).filter(|l| l.1 > 0) else {
            let k = self.functions.partition_point(|s| s.at <= at).checked_sub(1);
            let own = k.map(|k| &self.functions[k]).filter(|s| at - s.at < s.size && self.row(at).is_none());
            return own.map_or((at, at), |s| (s.at, s.at + s.size));
        };
        let k = self.rows.partition_point(|r| r.at <= at);
        let is_other = |r: &&Row| r.is_end || self.line_in(r.at, frame) != Some(own);
        (at, self.rows[k..].iter().find(is_other).map_or(at, |r| r.at))
    }

    /// An instruction in words: its line, else its function, else its address.
    pub fn says(&self, at: u32) -> String {
        match (self.place(at), self.function(at)) {
            (Some(place), _) => place.to_string(),
            (None, Some(function)) => function.to_owned(),
            (None, None) => format!("{at:#010x}"),
        }
    }

    /// The first instructions of a line, or of the next one that has some: `main.c:42`. Or those of a function: `loop`.
    /// Or an address: `0x08000044`.
    pub fn find(&self, text: &str) -> Result<Vec<u32>, String> {
        let text = text.trim();
        if self.is_empty() {
            return Err("The file of the program has no names and lines. Take the .elf that was built with it.".to_owned());
        }
        if let Some(at) = text.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()) {
            return Ok(vec![at]);
        }
        if let Some((name, line)) = text.rsplit_once(':')
            && let Ok(line) = line.trim().parse::<u32>()
            && !name.trim().is_empty()
        {
            if line == 0 {
                return Err("The first line of a file is 1.".to_owned());
            }
            return self.at_line(name.trim(), line);
        }
        let last = |n: &str| n.rsplit("::").next() == Some(text);
        let own = self.functions.iter().filter(|s| s.name == text || last(&s.name));
        let all: Vec<u32> = own.map(|s| s.at).collect();
        if all.is_empty() { Err(format!("The program has no function {text:?}.")) } else { Ok(all) }
    }

    fn at_line(&self, name: &str, line: u32) -> Result<Vec<u32>, String> {
        let is_it = |file: &str| {
            let (file, name) = (file.replace('\\', "/"), name.replace('\\', "/"));
            file == name || file.strip_suffix(&*name).is_some_and(|rest| rest.ends_with('/'))
        };
        let files: Vec<bool> = self.files.iter().map(|f| is_it(f)).collect();
        if !files.contains(&true) {
            return Err(format!("The program has no file {name}, or was made without debug information (-g)."));
        }
        let is_own = |file: u32, own: u32| files.get(file as usize) == Some(&true) && own >= line;
        let own = |r: &&Row| !r.is_end && r.is_start && is_own(r.file, r.line);
        // A line that only calls something that the compiler put there has no instructions of its own.
        let calls = || self.calls.lines().filter(|c| is_own(c.1, c.2));
        let Some(first) = self.rows.iter().filter(own).map(|r| r.line).chain(calls().map(|c| c.2)).min() else {
            return Err(format!("There is no code at line {line} of {name} or behind it."));
        };
        // Of pieces in a row that belong to the same line only the first counts.
        let mut out: Vec<u32> = Vec::new();
        let mut before = None;
        for r in &self.rows {
            let is_it = own(&r) && r.line == first;
            if is_it && before != Some((r.file, r.line)) && out.last() != Some(&r.at) {
                out.push(r.at);
            }
            before = (!r.is_end).then_some((r.file, r.line));
        }
        if out.is_empty() {
            // Only the first of several calls in one function.
            let mut seen = Vec::new();
            for (at, ..) in calls().filter(|c| c.2 == first) {
                let function = self.functions.partition_point(|s| s.at <= at);
                if !seen.contains(&function) {
                    seen.push(function);
                    out.push(at);
                }
            }
        }
        Ok(out)
    }
}

/// Whether a file came with the compiler, and nobody wants to see it.
pub(crate) fn is_library(file: &str) -> bool {
    ["/rustc/", "/library/core/", "/library/alloc/"].iter().any(|w| file.contains(w)) || file.starts_with("rust/")
}

pub(crate) fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn half(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

pub(crate) fn text(bytes: &[u8], at: usize) -> Option<&str> {
    let own = bytes.get(at..)?;
    std::str::from_utf8(&own[..own.iter().position(|b| *b == 0)?]).ok()
}

fn is_arm(bytes: &[u8]) -> bool {
    half(bytes, 18) == Some(40)
}

pub(crate) struct Section {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The sections that are read here.
pub(crate) fn sections(bytes: &[u8]) -> Option<Vec<Section>> {
    // 32 bits, the low byte first.
    if !bytes.starts_with(b"\x7FELF\x01\x01") {
        return None;
    }
    let (from, size) = (word(bytes, 32)? as usize, usize::from(half(bytes, 46)?));
    let (count, names) = (usize::from(half(bytes, 48)?), usize::from(half(bytes, 50)?));
    let head = |k: usize| bytes.get(from.checked_add(k * size)?..)?.get(..40);
    let own = |h: &[u8]| {
        let (at, size) = (word(h, 16)? as usize, word(h, 20)? as usize);
        // One that takes no room in the file.
        if word(h, 4)? == 8 { None } else { bytes.get(at..at.checked_add(size)?) }
    };
    let names = own(head(names)?)?;
    let mut out = Vec::new();
    for h in (0..count).filter_map(head) {
        let name = text(names, word(h, 0)? as usize).unwrap_or("").to_owned();
        const MORE: [&str; 9] =
            [".debug_info", ".debug_abbrev", ".debug_ranges", ".debug_rnglists", ".debug_addr", ".debug_str", ".debug_str_offsets", ".symtab", ".strtab"];
        if !(name.starts_with(".debug_line") || MORE.contains(&&*name)) {
            continue;
        }
        let Some(own) = own(h) else { continue };
        const IS_PACKED: u32 = 1 << 11;
        let is_packed = word(h, 8)? & IS_PACKED != 0 && word(own, 0) == Some(1);
        let bytes = if is_packed {
            /// No program has more, so a file that says so is damaged.
            const MOST: u64 = 1 << 28;
            let mut all = Vec::new();
            flate2::read::ZlibDecoder::new(own.get(12..)?).take(MOST).read_to_end(&mut all).ok()?;
            all
        } else {
            own.to_vec()
        };
        out.push(Section { name, bytes });
    }
    Some(out)
}

/// Takes bytes from the front.
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (own, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(own)
    }

    pub fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub fn half(&mut self) -> Option<u16> {
        half(self.take(2)?, 0)
    }

    pub fn word(&mut self) -> Option<u32> {
        word(self.take(4)?, 0)
    }

    /// A number in pieces of seven bits.
    pub fn number(&mut self) -> Option<u64> {
        let (mut out, mut shift) = (0u64, 0);
        loop {
            let b = self.byte()?;
            out |= u64::from(b & 0x7F).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 0x80 == 0 {
                return Some(out);
            }
        }
    }

    pub fn signed(&mut self) -> Option<i64> {
        let (mut out, mut shift) = (0i64, 0);
        loop {
            let b = self.byte()?;
            out |= i64::from(b & 0x7F).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 0x80 == 0 {
                let is_below = b & 0x40 != 0 && shift < 64;
                return Some(if is_below { out | -1i64 << shift } else { out });
            }
        }
    }

    pub fn text(&mut self) -> Option<&'a str> {
        let end = self.0.iter().position(|b| *b == 0)?;
        let own = self.take(end + 1)?;
        Some(std::str::from_utf8(&own[..end]).unwrap_or("?"))
    }
}

struct Units<'a> {
    /// The place of each file in `out`.
    files: HashMap<String, u32>,
    /// The files of each table, by where that begins.
    tables: HashMap<usize, Vec<u32>>,
    out: &'a mut Lines,
}

impl Units<'_> {
    fn file(&mut self, name: String) -> u32 {
        let next = self.out.files.len() as u32;
        let files = &mut self.out.files;
        *self.files.entry(name).or_insert_with_key(|name| {
            files.push(name.clone());
            next
        })
    }

    /// Reads one piece of the table, and gives what is behind it.
    fn unit<'b>(&mut self, bytes: &'b [u8], at: usize, texts: [&[u8]; 2]) -> Option<&'b [u8]> {
        let mut all = Reader(bytes);
        let length = all.word()? as usize;
        let mut own = Reader(all.take(length)?);
        // What can't be read here may be followed by something that can.
        let _ = self.table(&mut own, at, texts);
        Some(all.0)
    }

    fn table(&mut self, r: &mut Reader, place: usize, texts: [&[u8]; 2]) -> Option<()> {
        let version = r.half()?;
        if !(2..=5).contains(&version) {
            return None;
        }
        if version == 5 {
            // How long addresses are, and another number for them.
            r.take(2)?;
        }
        let length = r.word()? as usize;
        let mut head = Reader(r.take(length)?);
        let least = u32::from(head.byte()?);
        if version >= 4 {
            head.byte()?;
        }
        let starts = head.byte()? != 0;
        let base = i64::from(head.byte()? as i8);
        let range = head.byte()?.max(1);
        let first = head.byte()?;
        let lengths = head.take(usize::from(first).saturating_sub(1))?.to_vec();
        let mut files: Vec<u32> = Vec::new();
        if version == 5 {
            let folders = table(&mut head, texts)?;
            for (name, folder) in table(&mut head, texts)? {
                let folder = folders.get(folder).map_or("", |f| &f.0);
                files.push(self.file(joined(folder, &name)));
            }
        } else {
            let mut folders = vec![String::new()];
            loop {
                let name = head.text()?;
                if name.is_empty() {
                    break;
                }
                folders.push(name.to_owned());
            }
            // They are counted from 1 on.
            files.push(u32::MAX);
            loop {
                let name = head.text()?;
                if name.is_empty() {
                    break;
                }
                let folder = head.number()? as usize;
                head.number()?;
                head.number()?;
                files.push(self.file(joined(folders.get(folder).map_or("", |f| f), name)));
            }
        }
        self.tables.insert(place, files.clone());
        let begin = (0u32, 1u64, 1i64, starts);
        let (mut at, mut file, mut line, mut is_start) = begin;
        while !r.0.is_empty() {
            let op = r.byte()?;
            let mut row = |at: u32, file: u64, line: i64, is_start: bool, is_end: bool| {
                let file = files.get(file as usize).copied().unwrap_or(u32::MAX);
                // What the linker threw away begins at 0, and nothing is known of it.
                self.out.rows.push(Row { at, file, line: line.clamp(0, i64::from(u32::MAX)) as u32, is_start, is_end });
            };
            if op >= first {
                let k = op - first;
                at = at.wrapping_add(u32::from(k / range) * least);
                line += base + i64::from(k % range);
                row(at, file, line, is_start, false);
                continue;
            }
            match op {
                0 => {
                    let length = r.number()? as usize;
                    let mut own = Reader(r.take(length)?);
                    match own.byte()? {
                        1 => {
                            row(at, file, line, is_start, true);
                            (at, file, line, is_start) = begin;
                        }
                        2 => {
                            let bytes = own.0;
                            at = bytes.iter().take(4).rev().fold(0, |all, b| all << 8 | u32::from(*b));
                        }
                        _ => {}
                    }
                }
                1 => row(at, file, line, is_start, false),
                2 => at = at.wrapping_add((r.number()? as u32).wrapping_mul(least)),
                3 => line += r.signed()?,
                4 => file = r.number()?,
                6 => is_start = !is_start,
                8 => at = at.wrapping_add(u32::from((255 - first) / range) * least),
                9 => at = at.wrapping_add(u32::from(r.half()?)),
                _ => {
                    for _ in 0..lengths.get(usize::from(op) - 1).copied().unwrap_or(0) {
                        r.number()?;
                    }
                }
            }
        }
        Some(())
    }
}

/// The folders or files of a table as since DWARF 5: names, and the folder of each.
fn table(r: &mut Reader, texts: [&[u8]; 2]) -> Option<Vec<(String, usize)>> {
    let mut forms = Vec::new();
    for _ in 0..r.byte()? {
        forms.push((r.number()?, r.number()?));
    }
    let count = r.number()?;
    let mut out = Vec::new();
    for _ in 0..count {
        let (mut name, mut folder) = (String::new(), 0);
        for &(what, form) in &forms {
            let (mut own, mut number) = (None, 0);
            match form {
                0x08 => own = Some(r.text()?.to_owned()),
                0x1F => own = text(texts[0], r.word()? as usize).map(str::to_owned),
                0x0E => own = text(texts[1], r.word()? as usize).map(str::to_owned),
                0x0B => number = r.byte()?.into(),
                0x05 => number = r.half()?.into(),
                0x06 => number = r.word()?.into(),
                0x0F => number = r.number()?,
                0x07 => drop(r.take(8)?),
                0x1E => drop(r.take(16)?),
                0x09 => {
                    let length = r.number()? as usize;
                    r.take(length)?;
                }
                _ => return None,
            }
            match what {
                1 => name = own.unwrap_or_default(),
                2 => folder = number as usize,
                _ => {}
            }
        }
        out.push((name, folder));
    }
    Some(out)
}

fn joined(folder: &str, name: &str) -> String {
    let is_whole = name.starts_with(['/', '\\']) || name.get(1..3) == Some(":\\") || name.get(1..3) == Some(":/");
    if folder.is_empty() || is_whole { name.to_owned() } else { format!("{folder}/{name}") }
}

/// The name of a function as people wrote it: `_ZN5swing3add17h0123456789abcdefE` is `swing::add`. What a C++ or Rust
/// compiler puts behind the name is left out.
pub(crate) fn plain_name(name: &str) -> String {
    let parts = || {
        let (is_nested, mut rest) = match name.strip_prefix("_ZN") {
            Some(rest) => (true, rest.trim_start_matches('K')),
            None => (false, name.strip_prefix("_Z")?),
        };
        let mut out: Vec<&str> = Vec::new();
        while rest.starts_with(|c: char| c.is_ascii_digit()) {
            let digits = rest.find(|c: char| !c.is_ascii_digit())?;
            let length: usize = rest[..digits].parse().ok()?;
            out.push(rest.get(digits..digits + length)?);
            rest = &rest[digits + length..];
            if !is_nested {
                break;
            }
        }
        let is_hash = |p: &&str| p.len() == 17 && p.starts_with('h');
        if out.last().is_some_and(is_hash) {
            out.pop();
        }
        (!out.is_empty()).then(|| out.join("::"))
    };
    parts().unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM: &[u8] = include_bytes!("../../mcu/tests/swing-arm.elf");
    const RISC: &[u8] = include_bytes!("../../mcu/tests/swing-risc.elf");

    #[test]
    fn lines_of_both_programs_are_found() {
        for (bytes, add) in [(ARM, 0x0800_0044), (RISC, 0x4038_0008)] {
            let lines = Lines::read(bytes).unwrap();
            assert_eq!(lines.find("add"), Ok(vec![add]));
            let place = lines.place(add).unwrap();
            assert_eq!((place.name(), place.function.as_deref()), ("main.rs", Some("add")));
            let text = include_str!("../../mcu/tests/programs/debug/src/main.rs");
            let line = 1 + text.lines().position(|l| l.contains("seen.sum = ")).unwrap() as u32;
            let own = lines.find(&format!("main.rs:{line}")).unwrap();
            assert!(own.iter().all(|at| lines.next(*at).is_some_and(|p| p.line == line)), "{own:x?}");
            let at = lines.find(&format!("main.rs:{line}")).unwrap();
            // The compiler may take a line apart.
            assert!((1..=2).contains(&at.len()), "{at:x?}");
            assert!((add..add + 0x22).contains(&at[0]), "{at:x?}");
            assert!(lines.find("main.rs:9999").is_err() && lines.find("other.rs:1").is_err());
        }
    }

    #[test]
    fn names_are_as_people_wrote_them() {
        assert_eq!(plain_name("_ZN5swing3add17h0123456789abcdefE"), "swing::add");
        assert_eq!(plain_name("_ZN5Servo5writeEi"), "Servo::write");
        assert_eq!(plain_name("_Z5blinkv"), "blink");
        assert_eq!(plain_name("loop"), "loop");
    }

    #[test]
    fn damaged_files_do_no_harm() {
        for cut in (0..ARM.len()).step_by(97) {
            let _ = Lines::read(&ARM[..cut]);
            let mut bytes = ARM.to_vec();
            bytes[cut] ^= 0xFF;
            let _ = Lines::read(&bytes);
        }
    }
}
