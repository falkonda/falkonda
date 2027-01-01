//! What a schematic or a library of PADS says, whichever kind of file it was in. Lengths are mils
//! and y goes up. Angles are degrees against the clock.

use ecad_say::Said;
use ecad_geom::{Pt, pt};
use std::collections::BTreeMap;

/// Where a text is held, as PADS counts it: 1 is right, 2 top, 4 in the middle from left to right
/// and 8 in the middle from top to bottom. For texts that stand upright, 1 and 2 change places.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Hold(pub u8);

/// How a text looks and where it is.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Look {
    pub at: Pt,
    pub angle: i32,
    pub hold: Hold,
    pub height: i32,
    pub line: i32,
    pub font: Font,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
}

/// Where a value of a part is written.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Label {
    pub look: Look,
    pub hidden: bool,
    /// The name of the value. `*` is for one that nobody chose.
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Text {
    pub look: Look,
    /// The text is the name of a field of the design, whose value is shown.
    pub is_field: bool,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PieceKind {
    Open,
    Closed,
    /// Its two corners are at the ends of a diameter.
    Circle,
    Filled,
    FilledCircle,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corner {
    pub at: Pt,
    /// The way to the next corner is an arc.
    pub arc: Option<Arc>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Arc {
    /// Where on its circle it begins, and how far it goes, in tenths of a degree.
    pub begin: i32,
    pub sweep: i32,
    /// Two corners of the box around its circle.
    pub square: (Pt, Pt),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub kind: PieceKind,
    pub width: i32,
    pub style: i32,
    pub corners: Vec<Corner>,
}

/// Where a part of a drawing is, and how it is turned.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Stand {
    pub at: Pt,
    pub angle: i32,
    /// 1 changes left and right, 2 above and below, once it is turned.
    pub mirror: u8,
}

impl Stand {
    /// A place of the drawing on the page.
    pub fn apply(self, p: Pt) -> Pt {
        self.at + self.turn(p)
    }

    /// The same for a way instead of a place.
    pub fn turn(self, p: Pt) -> Pt {
        let p = match self.angle.rem_euclid(360) / 90 {
            0 => p,
            1 => pt(-p.y, p.x),
            2 => pt(-p.x, -p.y),
            _ => pt(p.y, -p.x),
        };
        let x = if self.mirror & 1 == 1 { -p.x } else { p.x };
        pt(x, if self.mirror & 2 == 2 { -p.y } else { p.y })
    }
}

/// A pin of a drawing.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Terminal {
    pub stand: Stand,
    /// Where its number and its name are, in the frame of the pin.
    pub number: Spot,
    pub name: Spot,
    /// Another drawing.
    pub drawing: String,
    /// Where its properties and the name of its net would be.
    pub values: Spot,
    pub net: Spot,
    /// 64 and 128: these two have no place.
    pub flags: i32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Spot {
    pub at: Pt,
    pub angle: i32,
    pub hold: Hold,
}

/// The drawing of a gate, a sign or a pin.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Drawing {
    pub name: String,
    /// Height of the letters and width of their lines.
    pub number_size: (i32, i32),
    pub name_size: (i32, i32),
    pub labels: Vec<Label>,
    pub pieces: Vec<Piece>,
    pub texts: Vec<Text>,
    pub pins: Vec<Terminal>,
    pub hidden: i32,
}

/// What a type of part is.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Role {
    #[default]
    Part,
    /// Each pin stands by itself.
    Connector,
    /// Signs that lead to other sheets.
    Link,
    Ground,
    Power,
}

/// One of the drawings that a gate can have.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Variant {
    pub drawing: String,
    /// For signs and connectors: the kind of pin, and the net it is for.
    pub kind: Option<char>,
    pub net: String,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Gate {
    pub variants: Vec<Variant>,
    pub swap: i32,
    pub pins: Vec<GatePin>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GatePin {
    pub number: String,
    pub swap: i32,
    pub kind: char,
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Type {
    pub name: String,
    pub family: String,
    /// The letters that its parts begin with, if the file says so.
    pub prefix: String,
    pub role: Role,
    pub gates: Vec<Gate>,
    /// Pins that are not drawn, with their nets.
    pub signals: Vec<(String, String)>,
    /// The footprints it can have. Only libraries say so here.
    pub footprints: Vec<String>,
    /// Numbers of pins that stand for several pads, with those.
    pub pads: Vec<(String, String)>,
    pub values: Vec<(String, String)>,
}

/// Which parts of a symbol are not shown.
pub mod hide {
    pub const REFERENCE: i32 = 1;
    pub const TYPE: i32 = 2;
    pub const NAMES: i32 = 8;
    pub const NUMBERS: i32 = 16;
}

/// A gate on a sheet.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Part {
    /// With the letter of the gate, or the number of the pin of a connector: `U1-A`, `P1-3`.
    pub name: String,
    pub kind: String,
    pub stand: Stand,
    pub number_size: (i32, i32),
    pub name_size: (i32, i32),
    pub labels: Vec<Label>,
    pub values: Vec<(String, String)>,
    /// Which of the drawings of its gate.
    pub variant: usize,
    pub hidden: i32,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Bus {
    pub key: String,
    pub name: String,
    pub corners: Vec<Pt>,
}

/// What a sign on a wire is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LinkKind {
    /// One of the drawings of this type.
    Sign(String, usize),
    /// The wire ends at a bus.
    Bus(String),
    /// The wire just ends.
    End,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Link {
    pub key: String,
    pub net: String,
    pub stand: Stand,
    pub kind: LinkKind,
}

/// A line of a net from one thing to another.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Way {
    /// `U1.3`, or the key of a sign or a dot.
    pub ends: [String; 2],
    pub corners: Vec<Pt>,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Net {
    pub name: String,
    /// The program has made up its name.
    pub made_up: bool,
    pub ways: Vec<Way>,
}

/// The name of a net beside something.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct NetName {
    pub net: String,
    pub beside: String,
    /// Its place is counted from there.
    pub look: Look,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Item {
    pub name: String,
    pub at: Pt,
    pub pieces: Vec<Piece>,
    pub texts: Vec<Text>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Sheet {
    pub name: String,
    pub texts: Vec<Text>,
    pub items: Vec<Item>,
    pub parts: Vec<Part>,
    pub buses: Vec<Bus>,
    pub links: Vec<Link>,
    pub dots: Vec<(String, Pt)>,
    pub nets: Vec<Net>,
    pub names: Vec<NetName>,
    /// Pictures and other things that were put in, with the space they take.
    pub pictures: Vec<Picture>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Picture {
    pub from: Pt,
    pub to: Pt,
    pub data: Vec<u8>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Design {
    pub version: String,
    /// The size of the paper: A to E, A4 to A0.
    pub paper: String,
    /// The drawing with the frame of the sheet.
    pub border: String,
    pub fields: Vec<(String, String)>,
    /// Names that stand for several nets.
    pub groups: BTreeMap<String, Vec<String>>,
    pub drawings: BTreeMap<String, Drawing>,
    pub types: BTreeMap<String, Type>,
    pub sheets: Vec<Sheet>,
    /// Things that could not be read, and how many of each.
    pub skipped: crate::Skipped,
}

impl Design {
    /// Whether it has types of parts or drawings of them, but nothing on its sheets.
    pub fn is_bare(&self) -> bool {
        let is_empty = |s: &Sheet| *s == Sheet { name: s.name.clone(), ..Sheet::default() };
        !(self.types.is_empty() && self.drawings.is_empty()) && self.sheets.iter().all(is_empty)
    }

    pub fn skip(&mut self, what: impl Into<Said>) {
        crate::skip(&mut self.skipped, what.into());
    }
}

impl Design {
    /// The part on a sheet that `U1.3` is about, and the pin in its drawing.
    pub fn find_pin<'a>(&'a self, sheet: &'a Sheet, key: &str) -> Option<(&'a Part, &'a Terminal)> {
        let (name, number) = key.rsplit_once('.')?;
        sheet.parts.iter().find_map(|p| {
            let (kind, gate) = self.gate(p)?;
            if p.name != name && p.reference(kind) != name {
                return None;
            }
            let number = kind.pin_of(number);
            let pin = match kind.role {
                Role::Connector => (gate.pins.get(p.pin_index(gate)?)?.number == number).then_some(0),
                _ => gate.pins.iter().position(|g| g.number == number),
            }?;
            self.drawing(p)?.pins.get(pin).map(|t| (p, t))
        })
    }

    /// The type of a part, and which of its gates it is.
    pub fn gate(&self, part: &Part) -> Option<(&Type, &Gate)> {
        let kind = self.types.get(&part.kind)?;
        let index = match kind.role {
            Role::Connector => 0,
            _ => part.gate_index(kind)?,
        };
        Some((kind, kind.gates.get(index)?))
    }

    /// Which gate of its type a part with this name is.
    pub(super) fn gate_of(&self, kind: &str, name: &str) -> Option<usize> {
        let kind = self.types.get(kind)?;
        let part = Part { name: name.to_owned(), ..Part::default() };
        if kind.role == Role::Connector { Some(0) } else { part.gate_index(kind) }
    }

    pub fn drawing(&self, part: &Part) -> Option<&Drawing> {
        let gate = self.gate(part)?.1;
        self.drawings.get(&gate.variants.get(part.variant)?.drawing)
    }
}

impl Type {
    /// The number of the pin that wires call by all of its pads.
    fn pin_of<'a>(&'a self, number: &'a str) -> &'a str {
        self.pads.iter().find(|p| p.1 == number).map_or(number, |p| &p.0)
    }
}

impl Part {
    /// Its name without the gate or the pin.
    pub fn reference(&self, kind: &Type) -> &str {
        match self.name.rsplit_once('-') {
            Some((name, _)) if kind.role == Role::Connector || kind.gates.len() > 1 => name,
            _ => &self.name,
        }
    }

    /// Gates have letters, from A to Z and then from AA on.
    fn gate_index(&self, kind: &Type) -> Option<usize> {
        if kind.gates.len() < 2 {
            return Some(0);
        }
        let letters = self.name.rsplit_once('-').map_or("A", |n| n.1);
        letters.bytes().try_fold(0usize, |sum, b| {
            b.is_ascii_uppercase().then(|| sum * 26 + usize::from(b - b'A') + 1)
        })?.checked_sub(1)
    }

    /// Which pin of a connector it is.
    fn pin_index(&self, gate: &Gate) -> Option<usize> {
        let number = self.name.rsplit_once('-')?.1;
        gate.pins.iter().position(|p| p.number == number)
    }
}

impl Design {
    /// The value of a field of the design.
    pub fn field(&self, name: &str) -> &str {
        self.fields.iter().find(|f| f.0.eq_ignore_ascii_case(name)).map_or("", |f| f.1.trim())
    }

    /// The part that `U1.3` is about, by its place on the sheet, and the number of the pin.
    pub fn find_part<'a>(&'a self, sheet: &Sheet, key: &str) -> Option<(usize, &'a str)> {
        let (name, number) = key.rsplit_once('.')?;
        sheet.parts.iter().enumerate().find_map(|(i, p)| {
            let (kind, gate) = self.gate(p)?;
            if p.name != name && p.reference(kind) != name {
                return None;
            }
            let number = kind.pin_of(number);
            p.pins(kind, gate).iter().find(|g| g.number == number).map(|g| (i, g.number.as_str()))
        })
    }

    /// Which unit of its symbol a part is. Each pin of a connector is one.
    pub fn unit(&self, part: &Part) -> Option<u32> {
        let (kind, gate) = self.gate(part)?;
        let at = match kind.role {
            Role::Connector => part.pin_index(gate)?,
            _ => part.gate_index(kind)?,
        };
        Some(at as u32 + 1)
    }

}

impl Part {
    /// The pins that it shows.
    pub fn pins<'a>(&self, kind: &Type, gate: &'a Gate) -> &'a [GatePin] {
        match (kind.role, self.pin_index(gate)) {
            (Role::Connector, Some(i)) => &gate.pins[i..=i],
            (Role::Connector, None) => &[],
            _ => &gate.pins,
        }
    }
}
