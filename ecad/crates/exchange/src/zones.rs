//! Parts of a board with their own layers: where it is flexible, and where stiffeners are glued on.
//!
//! Film covers the copper of a flexible part, and that film is a layer that the board's own list does not have.

use crate::design::{Design, unique};
use ecad_board::Layer;
use ecad_fab::gerber::seen::{Object, What};
use ecad_flex::{Bend, Flex, Material};
use ecad_geom::{Nm, Pt, format_mm};
use ecad_poly::{PolySet, Ring};
use std::collections::HashSet;

/// Less than this comes from rounding, in square nanometres.
const NOTHING: f64 = 1e9;

/// What an extra layer is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Film over the copper.
    Cover,
    /// Holds the film on.
    Glue,
    Stiffener(Material),
}

/// A layer that only some parts of the board have.
pub struct Extra {
    pub name: String,
    pub kind: Kind,
    pub is_back: bool,
    /// Where a stiffener is.
    pub area: PolySet,
    /// The openings of a film.
    pub openings: Vec<Object>,
}

/// One of the layers from the front to the back.
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub name: String,
    pub thickness: Nm,
}

pub struct Stack {
    pub name: String,
    pub sheets: Vec<Sheet>,
}

/// A piece of the board where all has the same layers.
pub struct Zone {
    pub name: String,
    /// By its place among [`Zones::stacks`].
    pub stack: usize,
    pub outline: Ring,
    pub holes: Vec<Ring>,
}

#[derive(Default)]
pub struct Zones {
    pub extras: Vec<Extra>,
    /// The first is that of the whole board.
    pub stacks: Vec<Stack>,
    /// None if the board is the same all over.
    pub list: Vec<Zone>,
    pub bends: Vec<Bend>,
    /// All of the board is film.
    pub is_whole: bool,
}

fn cut(a: &PolySet, b: &PolySet) -> PolySet {
    let mut out = a.clone();
    out.intersect(b);
    out.polygons.retain(|p| p.area().abs() > NOTHING);
    out
}

fn less(a: &PolySet, b: &PolySet) -> PolySet {
    let mut out = a.clone();
    out.subtract(b);
    out.polygons.retain(|p| p.area().abs() > NOTHING);
    out
}

/// A part of the board with what it is called and made of, before it falls into pieces.
struct Part {
    name: String,
    stack: Stack,
    area: PolySet,
}

impl Zones {
    /// `sheets` are those of the whole board, each with the copper layer that it is.
    pub fn new(d: &Design, sheets: &[(Option<Layer>, Sheet)], name: &str) -> Zones {
        let flex = Flex::of(d.board);
        let all = || sheets.iter().map(|s| s.1.clone()).collect::<Vec<_>>();
        let whole = Stack { name: name.to_owned(), sheets: all() };
        if flex.is_none() || d.area.is_empty() {
            return Zones { stacks: vec![whole], ..Zones::default() };
        }
        let mut names: HashSet<String> = d.layers.iter().map(|l| l.1.clone()).collect();
        names.extend(sheets.iter().map(|s| s.1.name.clone()));
        names.extend(d.runs.iter().map(|r| r.name.clone()));
        let mut extras: Vec<Extra> = Vec::new();
        let mut rigid = d.area.clone();
        let mut parts: Vec<Part> = Vec::new();
        for a in flex.areas.iter().filter(|a| a.node.is_some()) {
            let place = |l: Option<&Layer>| sheets.iter().position(|s| s.0.is_some() && s.0 == l.copied());
            let (Some(first), Some(last), Some(layup)) = (place(a.kept.first()), place(a.kept.last()), &a.layup) else { continue };
            let area = cut(&rigid, &a.drawn);
            if area.is_empty() {
                continue;
            }
            rigid = less(&rigid, &area);
            let mut own: Vec<Sheet> = sheets[first..=last].iter().map(|s| s.1.clone()).collect();
            let sides = [(false, a.kept.first(), Layer::F_CU, Layer::F_MASK), (true, a.kept.last(), Layer::B_CU, Layer::B_MASK)];
            for (is_back, end, outside, mask) in sides {
                let openings = if end == Some(&outside) { openings(d, mask, &area) } else { Vec::new() };
                let [film, glue] = ecad_flex::film_and_glue(layup.covers[usize::from(is_back)]);
                for (kind, what, thickness) in [(Kind::Glue, "GLUE", glue), (Kind::Cover, "COVERLAY", film)] {
                    if thickness <= 0 {
                        continue;
                    }
                    let side = if is_back { "BACK" } else { "FRONT" };
                    let name = unique(&format!("{what}_{side}_FLEX_{}", a.number), &mut names);
                    let sheet = Sheet { name: name.clone(), thickness };
                    own.insert(if is_back { own.len() } else { 0 }, sheet);
                    extras.push(Extra { name, kind, is_back, area: PolySet::new(), openings: openings.clone() });
                }
            }
            let name = a.name().english().to_owned();
            parts.push(Part { stack: Stack { name: name.clone(), sheets: own }, name, area });
        }
        if !rigid.is_empty() {
            let is_film = parts.is_empty() && flex.is_whole;
            parts.insert(0, Part { name: if is_film { "Film" } else { "Rigid" }.to_owned(), stack: whole, area: rigid });
        }
        for s in &flex.stiffeners {
            let is_back = s.side == Layer::B_CU;
            let area = cut(&d.area, &s.drawn);
            if area.is_empty() {
                continue;
            }
            let wanted = format!("STIFFENER_{} {} {}mm", s.number, s.material.name(), format_mm(s.thickness));
            let sheet = Sheet { name: unique(&wanted, &mut names), thickness: s.thickness };
            let mut next = Vec::new();
            for p in parts {
                let (on, off) = (cut(&p.area, &area), less(&p.area, &area));
                if !on.is_empty() {
                    let mut sheets = p.stack.sheets.clone();
                    sheets.insert(if is_back { sheets.len() } else { 0 }, sheet.clone());
                    let name = format!("{} with {}", p.name, s.name().english());
                    next.push(Part { stack: Stack { name: name.clone(), sheets }, name, area: on });
                }
                if !off.is_empty() {
                    next.push(Part { area: off, ..p });
                }
            }
            parts = next;
            let kind = Kind::Stiffener(s.material);
            extras.push(Extra { name: sheet.name, kind, is_back, area, openings: Vec::new() });
        }
        // The board as a whole has a list of layers also if nothing is left that has all of them.
        let mut out = Zones { extras, bends: flex.bends, is_whole: flex.is_whole, ..Zones::default() };
        out.stacks.push(Stack { name: name.to_owned(), sheets: all() });
        let mut names = HashSet::from([name.to_owned()]);
        let mut zones = HashSet::new();
        for p in parts {
            let at = out.stacks.iter().position(|s| s.sheets == p.stack.sheets).unwrap_or_else(|| {
                out.stacks.push(Stack { name: unique(&p.stack.name, &mut names), ..p.stack });
                out.stacks.len() - 1
            });
            let count = p.area.polygons.len();
            for (i, polygon) in p.area.polygons.into_iter().enumerate() {
                let wanted = if count == 1 { p.name.clone() } else { format!("{} {}", p.name, (b'a' + (i % 26) as u8) as char) };
                let name = unique(&wanted, &mut zones);
                out.list.push(Zone { name, stack: at, outline: polygon.outline, holes: polygon.holes });
            }
        }
        out
    }

    /// The pieces of the board that have a layer. `None` if all of them do.
    pub fn with(&self, layer: &str) -> Option<Vec<&Zone>> {
        let has = |z: &&Zone| self.stacks[z.stack].sheets.iter().any(|s| s.name == layer);
        let own: Vec<&Zone> = self.list.iter().filter(has).collect();
        (own.len() < self.list.len()).then_some(own)
    }
}

/// What a mask leaves free in a part of the board.
fn openings(d: &Design, mask: Layer, area: &PolySet) -> Vec<Object> {
    let Some(i) = d.layers.iter().position(|(l, _)| *l == mask) else { return Vec::new() };
    let at = |o: &Object| -> Pt {
        match &o.what {
            What::Flash(f) => f.at,
            What::Line(_, path) | What::Area(path) => path.start,
        }
    };
    d.objects[i].iter().filter(|o| area.contains(at(o))).cloned().collect()
}
