//! Pads and vias, which have a style with a shape for each layer.

use super::layers::{Kind, Layers};
use crate::shape;
use crate::tree::Node;
use ecad_geom::{Angle, Chain, Fill, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{growth, stack};
use std::collections::HashMap;

/// How a plane reaches a pad.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reach {
    Spokes(Thermal),
    Direct,
    Never,
}

/// What a style says about one layer or about all of a kind.
#[derive(Clone, Debug, Default)]
pub struct Form {
    /// `None` if there is nothing.
    pub copper: Option<Copper>,
    pub reach: Option<Reach>,
    /// Poured copper has to keep away, whatever its net is.
    pub is_apart: bool,
}

/// A style of pads or vias.
#[derive(Clone, Debug, Default)]
pub struct Style {
    pub hole: Nm,
    pub is_plated: bool,
    /// From the middle of the pad to its hole.
    offset: Pt,
    /// How far openings are wider than the pad, if not as on the rest of the board.
    swell: Option<Nm>,
    /// The first and the last layer of the hole.
    pub span: (i64, i64),
    layers: HashMap<i64, Form>,
    kinds: Vec<(Kind, Form)>,
}

/// The radius of the corners of a rounded pad, as a part of its shorter side.
const ROUNDED: f64 = 0.25;

impl Style {
    pub fn read(n: &Node) -> Style {
        let offset = n.get("holeoffset").map_or(pt(0, 0), Node::point);
        let mut out = Style {
            hole: n.length("holediam").unwrap_or(0).max(0),
            is_plated: !n.is_not("isholeplated"),
            offset,
            swell: n.length("localswell").filter(|_| n.is_not("useglobalswell")),
            span: (n.get("startrange").map_or(1, |r| r.int(0)), n.get("endrange").map_or(2, |r| r.int(0))),
            ..Style::default()
        };
        for s in n.nodes.iter().filter(|s| matches!(s.name.as_str(), "padshape" | "viashape")) {
            let form = form(s, offset);
            match s.get("layernumref") {
                Some(l) => drop(out.layers.insert(l.int(0), form)),
                None => out.kinds.push((Kind::of(s.word("layertype")), form)),
            }
        }
        out
    }

    pub fn on(&self, number: i64, kind: Kind) -> Option<&Form> {
        self.layers.get(&number).or_else(|| self.kinds.iter().find(|k| k.0 == kind).map(|k| &k.1))
    }

    fn copper(&self, number: i64, kind: Kind) -> Option<&Copper> {
        self.on(number, kind)?.copper.as_ref()
    }

    /// The copper on each layer of the board. Planes show a pad as on the other inner layers.
    pub fn stack(&self, layers: &Layers) -> Vec<(Layer, Option<&Copper>)> {
        let one = |c: &super::layers::Copper| {
            let kind = if c.kind == Kind::Plane { Kind::Signal } else { c.kind };
            let own = if c.kind == Kind::Plane { self.kinds.iter().find(|k| k.0 == kind).and_then(|k| k.1.copper.as_ref()) } else { self.copper(c.number, kind) };
            (c.layer, own)
        };
        layers.copper.iter().map(one).collect()
    }

    /// How planes reach it.
    fn reach(&self, layers: &Layers) -> Option<Reach> {
        let mut planes = layers.copper.iter().filter(|c| c.kind == Kind::Plane);
        planes.find_map(|c| self.on(c.number, c.kind)?.reach)
    }

    /// Whether the solder mask is open over it. Without a shape of its own it is, unless the style
    /// says that nothing is there.
    pub fn is_open(&self, number: i64) -> bool {
        !self.on(number, Kind::Other).is_some_and(|f| f.reach == Some(Reach::Never))
    }

    pub fn is_apart(&self) -> bool {
        self.layers.values().any(|f| f.is_apart)
    }
}

fn form(n: &Node, offset: Pt) -> Form {
    let word = n.word(if n.name == "padshape" { "padshapetype" } else { "viashapetype" }).to_ascii_lowercase();
    let size = |name: &str| n.length(name).unwrap_or(0).max(0);
    let (w, h) = (size("shapewidth"), size("shapeheight"));
    let spokes = |angle: f64| {
        let gap = (size("outsidediam") - size("insidediam")) / 2;
        Reach::Spokes(Thermal { gap: gap.max(1_000), spoke: size("spokewidth").max(1_000), angle: Angle(angle) })
    };
    let reach = match word.as_str() {
        "thrm2" | "thrm4" => Some(spokes(0.0)),
        "thrm2_90" => Some(spokes(90.0)),
        "thrm4_45" => Some(spokes(45.0)),
        "direct" => Some(Reach::Direct),
        "noconnect" => Some(Reach::Never),
        _ => None,
    };
    let shape = match word.as_str() {
        "ellipse" | "oval" if w == h => Some(PadShape::Circle),
        "oval" => Some(PadShape::Oval),
        "ellipse" => Some(custom(ellipse(w, h))),
        "rect" => Some(PadShape::Rect),
        "rndrect" => Some(PadShape::RoundRect { radius: ROUNDED }),
        "polygon" => n.get("shapeoutline").or(n.get("pcbpoly")).and_then(shape::area).map(custom),
        // Thermals are said above, and targets are only drawn for the drill.
        _ => None,
    };
    let is_custom = matches!(shape, Some(PadShape::Custom { .. }));
    let size = match &shape {
        // A small pad in the middle, which has to lie in the shape.
        Some(PadShape::Custom { shapes, .. }) => anchor(shapes),
        _ => pt(w, h),
    };
    let copper = shape.map(|shape| Copper { shape, size, offset: -offset }).filter(|c| is_custom || (c.size.x > 0 && c.size.y > 0));
    Form { copper, reach, is_apart: n.is("nocopperpourconnect") }
}

fn custom(area: Chain) -> PadShape {
    let shape = Drawing { fill: Fill::Solid, ..Drawing::line(Geometry::Polygon(area), 0, Layer::F_CU) };
    PadShape::Custom { round_anchor: true, shapes: vec![shape] }
}

/// The largest circle around the middle that lies in the shape.
fn anchor(shapes: &[Drawing]) -> Pt {
    let mut least = f64::from(2_000_000);
    for d in shapes {
        let Geometry::Polygon(c) = &d.geometry else { continue };
        let points = c.points();
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let (ax, ay, bx, by) = (f64::from(a.x), f64::from(a.y), f64::from(b.x), f64::from(b.y));
            let (dx, dy) = (bx - ax, by - ay);
            let along = (-(ax * dx + ay * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
            least = least.min((ax + dx * along).hypot(ay + dy * along) * 2.0);
        }
    }
    let size = (least * 0.95) as Nm;
    pt(size.max(1_000), size.max(1_000))
}

fn ellipse(w: Nm, h: Nm) -> Chain {
    let (a, b) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let at = |i: u32| {
        let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 64.0).sin_cos();
        pt((a * cos).round() as Nm, (b * sin).round() as Nm)
    };
    Chain::from_points((0..64).map(at).collect())
}

/// The pads that one of theirs becomes, in the frame of its part as if that was on the front. The
/// copper of a hole without any in it is one of its own.
pub fn pads(style: &Style, layers: &Layers, number: &str, at: Pt, angle: Angle) -> Vec<Pad> {
    // Ours are where the hole is.
    let at = at + style.offset.rotated(angle);
    let copper: Vec<(Layer, &Copper)> = style.stack(layers).into_iter().filter_map(|(l, c)| Some((l, c?))).collect();
    let mut out = Vec::new();
    let plated = style.hole > 0 && style.is_plated && !copper.is_empty();
    let reach = style.reach(layers).filter(|_| layers.has_planes());
    let base = Pad {
        angle: angle.normalized(),
        connect: match reach {
            Some(Reach::Direct) => Some(Connect::Solid),
            Some(Reach::Never) => Some(Connect::None),
            _ if style.is_apart() => Some(Connect::None),
            _ => None,
        },
        thermal: match reach {
            Some(Reach::Spokes(t)) => Some(t),
            _ => None,
        },
        ..Pad::smd(number, at, pt(0, 0), LayerSet::EMPTY)
    };
    if plated {
        let least = Copper { shape: PadShape::Circle, size: pt(style.hole, style.hole), offset: pt(0, 0) };
        let all = style.stack(layers);
        let mut pad = Pad {
            kind: PadKind::ThroughHole,
            hole: Some(Hole { size: pt(style.hole, style.hole), slot: false }),
            layers: layers.all_copper(),
            unconnected: if all.iter().any(|a| a.1.is_none()) { Unconnected::KeepEnds } else { Unconnected::Keep },
            copper: stack(all.into_iter().map(|(l, c)| (l, c.unwrap_or(&least).clone()))),
            ..base
        };
        out.extend(openings(style, &mut pad, &copper));
        out.insert(0, pad);
        return out;
    }
    if style.hole > 0 {
        let size = pt(style.hole, style.hole);
        out.push(Pad {
            kind: PadKind::Mechanical,
            hole: Some(Hole { size, slot: false }),
            copper: Stack::Same(Copper { shape: PadShape::Circle, size, offset: pt(0, 0) }),
            ..Pad::smd("", at, size, layers.all_copper().iter().chain([Layer::F_MASK, Layer::B_MASK]).collect())
        });
    }
    // Copper without a hole through it, on each side by itself. That on inner layers has no pad of ours.
    for (layer, c) in copper.iter().filter(|c| matches!(c.0, Layer::F_CU | Layer::B_CU)) {
        let mut pad = Pad { layers: LayerSet::of(&[*layer]), copper: Stack::Same((*c).clone()), ..base.clone() };
        let more = openings(style, &mut pad, &[(*layer, *c)]);
        out.push(pad);
        out.extend(more);
    }
    out
}

/// Adds the openings of mask and paste to a pad, and gives back those that have a shape of their own.
fn openings(style: &Style, pad: &mut Pad, copper: &[(Layer, &Copper)]) -> Vec<Pad> {
    let mut out = Vec::new();
    for (outer, mask, paste) in [(Layer::F_CU, (4, Layer::F_MASK), (8, Layer::F_PASTE)), (Layer::B_CU, (5, Layer::B_MASK), (9, Layer::B_PASTE))] {
        let Some((_, own)) = copper.iter().find(|c| c.0 == outer) else { continue };
        let mut open = |(number, layer): (i64, Layer), margin: fn(&mut Pad) -> &mut Option<Nm>, usual: bool| {
            let Some(wanted) = style.copper(number, Kind::Other) else {
                if usual && style.is_open(number) {

                    pad.layers.insert(layer);
                }
                return;
            };
            match growth(own, wanted).filter(|g| margin(pad).is_none_or(|m| m == *g)) {
                Some(grown) => {
                    pad.layers.insert(layer);
                    *margin(pad) = Some(grown);
                }
                None => out.push(Pad {
                    angle: pad.angle,
                    copper: Stack::Same(wanted.clone()),
                    ..Pad::smd("", pad.position, wanted.size, LayerSet::of(&[layer]))
                }),
            }
        };
        open(mask, |p| &mut p.mask_margin, true);
        // Holes get no paste unless the style says so.
        open(paste, |p| &mut p.paste_margin, style.hole == 0);
    }
    if pad.mask_margin.is_none() {
        pad.mask_margin = style.swell;
    }
    out
}
