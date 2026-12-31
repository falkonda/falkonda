//! What files of DipTrace hold, whatever kind of file it is. Lengths are in nanometres with y
//! pointing down.

use ecad_geom::{Angle, Nm, Pt, pt};
use ecad_import::board::Layer;

/// 30 000 of theirs are a millimetre.
pub fn nm(v: i64) -> Nm {
    let v = v.clamp(-60_000_000, 60_000_000) * 100;
    ((v + 3 * v.signum() / 2) / 3) as Nm
}

/// A number without a unit has four digits behind the point.
pub fn real(v: i64) -> f64 {
    v as f64 / 10_000.0
}

pub fn point(x: i64, y: i64) -> Pt {
    pt(nm(x), nm(y))
}

/// Not set, here and in many other places.
pub fn given(v: i64) -> Option<i64> {
    (v != -10_000 && v > -10_000_000).then_some(v)
}

/// A place where something is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    #[default]
    Assembly,
    Silk,
    TraceKeepout,
    Copper,
    /// Of a pattern: that of the other side.
    BackCopper,
    BackSilk,
    BackAssembly,
    Mask,
    Paste,
    BackPaste,
    BackMask,
    Cutout,
    PartKeepout,
    None,
    Dimension,
    BackDimension,
    /// A layer that the owner made.
    Own,
    Courtyard,
    BackCourtyard,
    Outline,
    BackOutline,
    Terminals,
    BackTerminals,
}

impl Place {
    pub fn of(n: i64) -> Place {
        use Place::*;
        const ALL: [Place; 22] = [
            Assembly, Silk, TraceKeepout, Copper, BackSilk, BackAssembly, Mask, Paste, BackPaste,
            BackMask, Cutout, PartKeepout, None, Dimension, BackDimension, Own, Courtyard,
            BackCourtyard, Outline, BackOutline, Terminals, BackTerminals,
        ];
        usize::try_from(n).ok().and_then(|n| ALL.get(n)).copied().unwrap_or_default()
    }

    /// The numbers mean something else in patterns.
    pub fn in_pattern(n: i64) -> Place {
        use Place::*;
        const ALL: [Place; 13] = [
            Silk, Assembly, Mask, Paste, BackPaste, BackMask, BackAssembly, BackSilk, Copper,
            TraceKeepout, TraceKeepout, BackCopper, Cutout,
        ];
        let known = usize::try_from(n).ok().and_then(|n| ALL.get(n)).copied();
        known.unwrap_or_else(|| Place::of(n))
    }

    /// The same on the other side of the board.
    pub fn turned(self) -> Place {
        use Place::*;
        const SIDES: [(Place, Place); 9] = [
            (Assembly, BackAssembly),
            (Copper, BackCopper),
            (Silk, BackSilk),
            (Mask, BackMask),
            (Paste, BackPaste),
            (Dimension, BackDimension),
            (Courtyard, BackCourtyard),
            (Outline, BackOutline),
            (Terminals, BackTerminals),
        ];
        let pair = SIDES.iter().find(|(a, b)| *a == self || *b == self);
        pair.map_or(self, |(a, b)| if *a == self { *b } else { *a })
    }

    /// Ours, for what is no copper and forbids nothing.
    pub fn layer(self) -> Option<Layer> {
        Some(match self {
            Place::Assembly | Place::Outline | Place::Terminals => Layer::F_FAB,
            Place::BackAssembly | Place::BackOutline | Place::BackTerminals => Layer::B_FAB,
            Place::Silk => Layer::F_SILK,
            Place::BackSilk => Layer::B_SILK,
            Place::Mask => Layer::F_MASK,
            Place::BackMask => Layer::B_MASK,
            Place::Paste => Layer::F_PASTE,
            Place::BackPaste => Layer::B_PASTE,
            Place::Cutout => Layer::EDGE,
            Place::Dimension | Place::BackDimension => Layer::DWGS,
            Place::Courtyard => Layer::F_COURTYARD,
            Place::BackCourtyard => Layer::B_COURTYARD,
            Place::Own | Place::None => Layer::CMTS,
            Place::TraceKeepout | Place::PartKeepout => return None,
            Place::Copper | Place::BackCopper => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Line,
    Arc,
    Rect,
    FilledRect,
    Round,
    FilledRound,
    Text,
    Picture,
    Polyline,
    Polygon,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub kind: Kind,
    pub place: Place,
    pub points: Vec<Pt>,
    /// `None` is the usual one.
    pub width: Option<Nm>,
    pub text: Lettering,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lettering {
    pub text: String,
    pub font: String,
    /// Letters made of lines.
    pub is_vector: bool,
    /// In points.
    pub size: f64,
    /// The width of the letters, 1 is the usual one.
    pub scale: f64,
    pub angle: Angle,
    pub inverted: bool,
    /// Reads from the other side. Without it texts go by their layer.
    pub mirror: Option<bool>,
    /// On which side of its room the point is: -1 left or top, 0 in the middle.
    pub side: [i64; 2],
}

impl Default for Lettering {
    fn default() -> Lettering {
        Lettering {
            text: String::new(),
            font: String::new(),
            is_vector: true,
            size: 10.0,
            scale: 1.0,
            angle: Angle::ZERO,
            inverted: false,
            mirror: None,
            side: [0, 0],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PadForm {
    #[default]
    Ellipse,
    Obround,
    Rect,
    Polygon,
    /// Round on one side.
    D,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pad {
    pub number: String,
    pub name: String,
    pub net: Option<usize>,
    pub at: Pt,
    pub size: Pt,
    pub hole: Pt,
    pub form: PadForm,
    /// Of a rectangle: how round its corners are, 1 is as round as they get.
    pub corner: f64,
    pub angle: Angle,
    /// From the hole to the middle of the copper.
    pub offset: Pt,
    pub corners: Vec<Pt>,
    pub is_smd: bool,
    /// A pad on the side where the part is not.
    pub other_side: bool,
    /// How much larger the opening in the mask is than the copper on each side.
    pub mask: Option<Nm>,
    /// How much smaller the paste is.
    pub paste: Option<Nm>,
    /// No opening in the mask on the side of the part, and on the other one.
    pub covered: [bool; 2],
    /// The mask has the openings of the paste.
    pub mask_by_paste: bool,
    pub no_paste: bool,
    /// Openings of the paste in pieces, by two corners from the middle of the pad.
    pub paste_parts: Vec<[Pt; 2]>,
    /// How far other copper has to be away.
    pub room: Option<Nm>,
}

/// A hole without copper.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bore {
    pub at: Pt,
    pub outer: Nm,
    pub size: Nm,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub file: String,
    /// In millimetres.
    pub offset: [f64; 3],
    /// In degrees.
    pub turn: [f64; 3],
    pub scale: [f64; 3],
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pattern {
    pub name: String,
    /// The letters before the number, such as `R`.
    pub prefix: String,
    pub value: String,
    pub description: String,
    pub pads: Vec<Pad>,
    pub shapes: Vec<Shape>,
    pub bores: Vec<Bore>,
    pub dimensions: usize,
    pub model: Option<Model>,
    /// Name and text.
    pub fields: Vec<(String, String)>,
}

impl Pad {
    /// Lists of pads begin and end with one that is none.
    pub fn is_there(&self) -> bool {
        self.size.x.max(self.size.y) > 0 || self.corners.len() >= 3
    }
}

/// Names for nets as they are here. Two nets of one name stay two nets.
pub fn net_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut taken = std::collections::HashSet::new();
    let mut out = Vec::new();
    for name in names {
        let name = match name.trim() {
            "" => format!("Net {}", out.len() + 1),
            name => ecad_import::letters::net(&barred(name)),
        };
        let more = (2..).map(|i| format!("{name}_{i}"));
        let own = std::iter::once(name.clone()).chain(more).find(|n| !taken.contains(n));
        let own = own.unwrap_or_default();
        taken.insert(own.clone());
        out.push(own);
    }
    out
}

/// `~` switches a bar over the letters on and off.
pub fn barred(name: &str) -> String {
    let mut out = String::new();
    for (i, part) in name.split('~').enumerate() {
        match i % 2 {
            1 if !part.is_empty() => out += &format!("~{{{part}}}"),
            _ => out += part,
        }
    }
    out
}
