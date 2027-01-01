//! Pads and vias, which are kinds with a size for each layer.

use ecad_say::word;
use super::layers::Layers;
use crate::path::{ERROR, nm, turn};
use crate::tree::Node;
use ecad_geom::{Angle, Arc, Chain, Fill, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{growth, stack};
use std::collections::HashMap;

/// The copper of a pad on one layer, and how it is turned.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub copper: Copper,
    pub angle: Angle,
}

/// A kind of pad.
#[derive(Clone, Debug, Default)]
pub struct Code {
    pub usual: Option<Form>,
    /// Those of single layers, by the names of these. `None` where there is nothing.
    pub own: HashMap<String, Option<Form>>,
    pub hole: Option<(Pt, Angle)>,
    pub is_plated: bool,
    pub clearance: Option<Nm>,
    pub relief: Option<Nm>,
}

impl Code {
    pub fn read(n: &Node, version: i64) -> Code {
        let hole = n.get("DRILL").map(|d| nm(d.int(0))).filter(|d| *d > 0).map(|d| {
            let long = n.get("DRILLLENGTH").map_or(0, |l| nm(l.int(0)));
            let angle = n.get("DRILLORIENTATION").map_or(Angle::ZERO, |o| turn(o.int(0), version));
            (pt(long.max(d), d), angle)
        });
        let own = n.all("PADREASSIGN").chain(n.all("VIAREASSIGN"));
        let length = |name: &str| n.get(name).map(|n| nm(n.int(0))).filter(|v| *v > 0);
        Code {
            usual: form(n, version),
            own: own.map(|r| (r.text(0).to_owned(), form(r, version))).collect(),
            is_plated: !n.get("DRILL").is_some_and(|d| d.has("NONPLATED")),
            clearance: length("CLEARANCE"),
            relief: length("RELIEFWIDTH"),
            hole,
        }
    }

    pub fn on(&self, layer: &str) -> Option<&Form> {
        self.own.get(layer).unwrap_or(&self.usual).as_ref()
    }
}

/// The copper that a kind of pad says it has. `None` for a size of nothing.
fn form(n: &Node, version: i64) -> Option<Form> {
    let of = |shape: PadShape, size: Pt| Some(Copper { shape, size, offset: pt(0, 0) });
    let long = |s: &Node| {
        let (w, l, r) = (nm(s.int(0)), nm(s.int(1)), nm(s.int(2)));
        (pt(w + l + r, w), pt((r - l) / 2, 0))
    };
    n.nodes.iter().find_map(|s| {
        let d = nm(s.int(0));
        let copper = match s.name.as_str() {
            "ROUND" => of(PadShape::Circle, pt(d, d)),
            "SQUARE" => of(PadShape::Rect, pt(d, d)),
            "OCTAGON" => {
                let all = Corners { top_left: true, top_right: true, bottom_left: true, bottom_right: true };
                // The sides of an octagon are equal then.
                of(PadShape::Chamfered { radius: 0.0, chamfer: 1.0 - std::f64::consts::FRAC_1_SQRT_2, corners: all }, pt(d, d))
            }
            "DIAMOND" => {
                let r = d / 2;
                let ring = vec![pt(0, -r), pt(r, 0), pt(0, r), pt(-r, 0)];
                of(custom(vec![Geometry::Polygon(Chain::from_points(ring))], false), pt(r.max(1_000), r.max(1_000)))
            }
            "ANNULUS" => {
                let (r, inner) = (d / 2, nm(s.int(1)) / 2);
                let pen = r - inner;
                if inner <= 0 {
                    of(PadShape::Circle, pt(d, d))
                } else {
                    let ring = Geometry::Circle { center: pt(0, 0), radius: inner + pen / 2 };
                    of(custom_ring(ring, pen), pt(pen.max(1_000), pen.max(1_000))).map(|c| Copper { offset: pt(0, 0), ..c })
                }
            }
            "RECTANGLE" | "FINGER" | "ROUNDED" | "BULLET" => {
                let (size, offset) = long(s);
                let shape = match s.name.as_str() {
                    "RECTANGLE" => PadShape::Rect,
                    "FINGER" => PadShape::Oval,
                    "ROUNDED" => PadShape::RoundRect { radius: (f64::from(nm(s.int(3))) / f64::from(size.x.min(size.y).max(1))).clamp(0.0, 0.5) },
                    _ => {
                        // Round at one end.
                        let (x, r) = (size.x / 2, size.y / 2);
                        let mut c = Chain::default();
                        c.push_arc(Arc { start: pt(r - x, r), mid: pt(-x, 0), end: pt(r - x, -r) });
                        c.push(pt(x, -r));
                        c.push(pt(x, r));
                        let c = c.flat(ERROR);
                        custom(vec![Geometry::Polygon(Chain::from_points(c))], true)
                    }
                };
                let size = if matches!(shape, PadShape::Custom { .. }) { pt(size.y, size.y) } else { size };
                Some(Copper { shape, size, offset })
            }
            _ => return None,
        };
        let angle = s.get("ORIENT").map_or(Angle::ZERO, |o| turn(o.int(0), version));
        let is_there = copper.as_ref().is_some_and(|c| c.size.x > 0 && c.size.y > 0) && d > 0;
        Some(copper.filter(|_| is_there).map(|copper| Form { copper, angle }))
    })?
}

fn custom(shapes: Vec<Geometry>, round_anchor: bool) -> PadShape {
    let shapes = shapes.into_iter().map(|g| Drawing { fill: Fill::Solid, ..Drawing::line(g, 0, Layer::F_CU) });
    PadShape::Custom { round_anchor, shapes: shapes.collect() }
}

fn custom_ring(ring: Geometry, pen: Nm) -> PadShape {
    PadShape::Custom { round_anchor: true, shapes: vec![Drawing::line(ring, pen, Layer::F_CU)] }
}

/// On which side a pad is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Through,
    Front,
    Back,
}

impl Side {
    pub fn of(word: &str) -> Side {
        match word {
            "TOP" => Side::Front,
            "BOTTOM" => Side::Back,
            _ => Side::Through,
        }
    }
}

/// How far an opening is wider than the copper.
fn opening(copper: &Form, own: &Form) -> Option<Nm> {
    if own.angle != copper.angle {
        return None;
    }
    growth(&copper.copper, &own.copper)
}

/// A pad in the frame of its part, as if that was on the front. The second value is what could not
/// be kept.
pub fn pads(code: &Code, side: Side, layers: &Layers, number: &str, at: Pt, angle: Angle) -> (Vec<Pad>, Option<&'static str>) {
    let mut trouble = None;
    let ids = layers.copper_ids();
    // Kinds of pads name their layers as if the part was on the front.
    let here: Vec<(Layer, Option<&Form>)> = ids.iter().map(|(l, id)| (*l, code.on(id))).collect();
    let has = |l: Layer| match side {
        Side::Front => l == Layer::F_CU,
        Side::Back => l == Layer::B_CU,
        Side::Through => true,
    };
    let copper: Vec<(Layer, &Form)> = here.iter().filter(|(l, _)| has(*l)).filter_map(|(l, f)| Some((*l, (*f)?))).collect();
    let (front, others) = match copper.split_first() {
        Some((first, others)) => (first.1, others),
        None => {
            // Only a hole.
            return (code.hole.map(|h| bore(h, at, angle, layers)).into_iter().collect(), None);
        }
    };
    // The copper on one side.
    let here_on = |is_back: bool| if is_back { copper.last().map_or(front, |c| c.1) } else { front };
    let mut pad = Pad::smd(number, at, front.copper.size, LayerSet::EMPTY);
    pad.angle = (angle + front.angle).normalized();
    if others.iter().any(|(_, f)| f.angle != front.angle) {
        trouble = Some(word!("Pads that are turned otherwise on some layers. They are turned like the front one there"));
    }
    let all: Vec<(Layer, Copper)> = copper.iter().map(|(l, f)| (*l, f.copper.clone())).collect();
    match code.hole {
        Some((size, turn)) if code.is_plated => {
            pad.kind = PadKind::ThroughHole;
            let is_slot = size.x != size.y;
            let size = if is_slot && quarter(turn - front.angle) { pt(size.y, size.x) } else { size };
            pad.hole = Some(Hole { size, slot: is_slot });
        }
        _ => pad.kind = PadKind::Smd,
    }
    if pad.hole.is_some() {
        // The hole goes through all of them, so each has to have some copper.
        let least = pad.hole.map_or(pt(0, 0), |h| h.size);
        let missing = || Copper { shape: PadShape::Circle, size: least, offset: pt(0, 0) };
        let every: Vec<(Layer, Copper)> = layers.copper.iter().map(|l| {
            let own = all.iter().find(|c| c.0 == *l).map(|c| c.1.clone());
            (*l, own.unwrap_or_else(missing))
        }).collect();
        if every.len() != all.len() {
            pad.unconnected = Unconnected::KeepEnds;
        }
        pad.layers = layers.copper.iter().copied().collect();
        pad.copper = stack(every.into_iter());
    } else {
        // Without a hole it is on one side only.
        pad.layers = all.iter().take(1).map(|c| c.0).collect();
        pad.copper = Stack::Same(front.copper.clone());
    }
    // Openings with a shape of their own.
    let mut openings = Vec::new();
    let own_opening = |f: &Form, layer: Layer| Pad {
        angle: (angle + f.angle).normalized(),
        copper: Stack::Same(f.copper.clone()),
        ..Pad::smd("", at, f.copper.size, LayerSet::of(&[layer]))
    };
    for (i, is_back) in [(0, false), (1, true)] {
        let reaches = match side {
            Side::Through => true,
            Side::Front => !is_back,
            Side::Back => is_back,
        };
        if !reaches {
            continue;
        }
        let mask = layers.mask[i].as_deref().map_or(Some(front), |id| code.on(id));
        if let Some(mask) = mask {
            let layer = [Layer::F_MASK, Layer::B_MASK][i];
            // Both sides of a pad have the same margin.
            match opening(here_on(is_back), mask).filter(|g| pad.mask_margin.is_none_or(|m| m == *g)) {
                Some(grown) => {
                    pad.layers.insert(layer);
                    pad.mask_margin = Some(grown);
                }
                None => openings.push(own_opening(mask, layer)),
            }
        }
        let paste = layers.paste[i].as_deref().and_then(|id| code.on(id));
        // Without a word about it, holes get no paste.
        let is_said = layers.paste[i].as_ref().is_some_and(|id| code.own.contains_key(id));
        if let Some(paste) = paste.filter(|_| code.hole.is_none() || is_said) {
            let layer = [Layer::F_PASTE, Layer::B_PASTE][i];
            match opening(here_on(is_back), paste).filter(|g| pad.paste_margin.is_none_or(|m| m == *g)) {
                Some(grown) => {
                    pad.layers.insert(layer);
                    pad.paste_margin = Some(grown);
                }
                None => openings.push(own_opening(paste, layer)),
            }
        }
    }
    let Some(hole) = code.hole.filter(|_| !code.is_plated) else {
        openings.insert(0, pad);
        return (openings, trouble);
    };
    // Copper around a hole that has none in it, on both sides.
    let mut all = vec![bore(hole, at, angle, layers)];
    if side == Side::Through {
        let only = |l: Layer, own: [Layer; 2], c: &Copper| {
            let layers = pad.layers.iter().filter(|m| own.contains(m)).chain([l]).collect();
            Pad { layers, copper: Stack::Same(c.clone()), ..pad.clone() }
        };
        let on = |l: Layer| copper.iter().find(|c| c.0 == l).map(|c| &c.1.copper);
        all.extend(on(Layer::F_CU).map(|c| only(Layer::F_CU, [Layer::F_MASK, Layer::F_PASTE], c)));
        all.extend(on(Layer::B_CU).map(|c| only(Layer::B_CU, [Layer::B_MASK, Layer::B_PASTE], c)));
    } else {
        all.push(pad);
    }
    all.extend(openings);
    (all, trouble)
}

/// A hole without copper.
fn bore((size, turn): (Pt, Angle), at: Pt, angle: Angle, layers: &Layers) -> Pad {
    let is_round = size.x == size.y;
    Pad {
        kind: PadKind::Mechanical,
        angle: (angle + turn).normalized(),
        hole: Some(Hole { size, slot: !is_round }),
        copper: Stack::Same(Copper { shape: if is_round { PadShape::Circle } else { PadShape::Oval }, size, offset: pt(0, 0) }),
        ..Pad::smd("", at, size, [Layer::F_MASK, Layer::B_MASK].into_iter().chain(layers.copper.iter().copied()).collect())
    }
}

fn quarter(a: Angle) -> bool {
    let a = a.normalized().0.rem_euclid(180.0);
    (45.0..135.0).contains(&a)
}
