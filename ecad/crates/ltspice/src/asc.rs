//! A page of LTspice, as its file has it.

use crate::asy::{self, Line, Note, Windows, Words};
use crate::text::{self, Stand};
use ecad_geom::Pt;
use ecad_import::schematic::Turn;
use std::collections::BTreeMap;

/// The name of a net at a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Flag {
    pub at: Pt,
    pub name: String,
    /// `In`, `Out` or `BiDir`, if it is shown as a port.
    pub port: String,
}

/// A symbol on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The way to its symbol: `Opamps/LT1001`.
    pub name: String,
    pub at: Pt,
    pub turn: Turn,
    /// Only what is somewhere else than its symbol says.
    pub windows: Windows,
    pub attributes: Vec<(String, String)>,
}

/// A text, or commands for the simulation.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub note: Note,
    pub is_command: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub wires: Vec<(Pt, Pt)>,
    /// The short lines that take a wire out of a bus.
    pub taps: Vec<(Pt, Pt)>,
    pub flags: Vec<Flag>,
    pub parts: Vec<Part>,
    pub texts: Vec<Text>,
    pub lines: Vec<Line>,
    /// Places where LTspice shows a voltage or a current that it calculated.
    pub readings: Vec<String>,
    pub unknown: BTreeMap<String, usize>,
}

/// Whether a file that begins like this is a page of LTspice.
pub fn is_one(data: &[u8]) -> bool {
    let head = text::read(&data[..data.len().min(400) & !1]);
    let mut lines = head.lines().map(str::trim).filter(|l| !l.is_empty());
    let starts = |l: Option<&str>, word: &str| l.is_some_and(|l| l.to_ascii_uppercase().starts_with(word));
    starts(lines.next(), "VERSION 4") && starts(lines.next(), "SHEET ")
}

pub fn read(content: &str) -> Sheet {
    let mut out = Sheet::default();
    for line in content.lines() {
        let mut words = Words(line);
        let kind = words.next().to_ascii_uppercase();
        match kind.as_str() {
            "" | "VERSION" | "SHEET" => {}
            "WIRE" => out.wires.push((words.point(), words.point())),
            "BUSTAP" => out.taps.push((words.point(), words.point())),
            "FLAG" => {
                let at = words.point();
                out.flags.push(Flag { at, name: words.rest().trim().to_owned(), port: String::new() });
            }
            "IOPIN" => {
                let (at, port) = (words.point(), words.next());
                if let Some(f) = out.flags.iter_mut().rev().find(|f| f.at == at) {
                    port.clone_into(&mut f.port);
                }
            }
            "DATAFLAG" => {
                words.point();
                out.readings.push(words.rest().trim().trim_matches('"').to_owned());
            }
            "SYMBOL" => out.parts.extend(part(words.0)),
            "WINDOW" => {
                let (number, w) = asy::window(&mut words);
                if let Some(p) = out.parts.last_mut() {
                    p.windows.insert(number, w);
                }
            }
            "SYMATTR" => {
                let a = asy::attribute(&mut words);
                if let Some(p) = out.parts.last_mut() {
                    p.attributes.push(a);
                }
            }
            "TEXT" => {
                let (at, stand, size) = (words.point(), Stand::read(words.next()), words.int());
                let words = words.rest();
                let is_command = words.starts_with('!');
                let words = words.strip_prefix(['!', ';']).unwrap_or(words);
                let note = Note { at, stand, size, text: text::lines(words.trim_end()) };
                out.texts.push(Text { note, is_command });
            }
            kind => match asy::line(kind, &mut words) {
                Some(line) => out.lines.push(line),
                None => *out.unknown.entry(kind.to_owned()).or_default() += 1,
            },
        }
    }
    out.wires.retain(|w| w.0 != w.1);
    out
}

/// `Opamps\\LT1001 96 128 R0`. The name can have spaces.
fn part(line: &str) -> Option<Part> {
    let mut words: Vec<&str> = line.split_whitespace().collect();
    let (turn, y, x) = (words.pop()?, words.pop()?.parse().ok()?, words.pop()?.parse().ok()?);
    let name = words.join(" ").replace('\\', "/");
    let name = name.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/");
    let at = ecad_geom::pt(x, y);
    Some(Part { name, at, turn: text::turn(turn), windows: Windows::new(), attributes: Vec::new() })
}

impl Part {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().rev().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1.as_str())
    }

    pub fn place(&self, p: Pt) -> Pt {
        self.at + self.turn.apply(p)
    }
}
