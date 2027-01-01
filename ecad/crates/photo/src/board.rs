//! The board file: recognised parts with the footprints of their libraries, everything else as it was seen.

use crate::nets::Nets;
use crate::parts::Part;
use crate::pieces::{self, Form, P, Pieces};
use crate::whole::Whole;
use ecad_board as from;
use ecad_geom::{Angle, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Severity, Sides, lone, outline};
use ecad_poly::{PolySet, Polygon};
use std::collections::HashMap;

/// Areas below this, in square millimetres, are scraps that nobody would pour again.
const SMALL: f64 = 1.0;

fn nm(v: f64) -> Nm {
    (v * 1e6).round() as Nm
}

/// Rounded to a hundredth, as nothing in a picture is more exact.
fn at(p: P) -> Pt {
    pt(nm((p.0 * 100.0).round() / 100.0), nm((p.1 * 100.0).round() / 100.0))
}

fn fine(p: P) -> Pt {
    pt(nm(p.0), nm(p.1))
}

/// A width as people choose them.
fn even(v: f64) -> Nm {
    nm((v * 20.0).round().max(2.0) / 20.0)
}

/// What each net is called, by its number in [`Nets`], and how each part is called.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub nets: HashMap<u32, String>,
    pub parts: Vec<Named>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub reference: String,
    pub value: String,
    /// Whether the reference was read from the print.
    pub is_read: bool,
}

fn drawing(s: &from::Shape) -> Drawing {
    Drawing {
        geometry: s.geometry.clone(),
        width: s.width,
        style: s.style,
        fill: s.fill,
        layers: s.layers,
        net: 0,
        locked: false,
        mask_margin: s.mask_margin,
        group: None,
    }
}

fn copper(c: &from::PadCopper) -> Copper {
    let shape = match &c.shape {
        from::PadShape::Circle => PadShape::Circle,
        from::PadShape::Rect => PadShape::Rect,
        from::PadShape::Oval => PadShape::Oval,
        from::PadShape::Trapezoid { delta } => PadShape::Trapezoid { delta: *delta },
        from::PadShape::RoundRect { radius_ratio } => PadShape::RoundRect { radius: *radius_ratio },
        from::PadShape::ChamferedRect { radius_ratio, chamfer_ratio, corners } => PadShape::Chamfered { radius: *radius_ratio, chamfer: *chamfer_ratio, corners: *corners },
        from::PadShape::Custom { round_anchor, shapes } => PadShape::Custom { round_anchor: *round_anchor, shapes: shapes.iter().map(drawing).collect() },
    };
    Copper { shape, size: c.size, offset: c.offset }
}

fn hidden(name: &str, text: &str, back: bool) -> Field {
    Field { name: name.to_owned(), text: Text::hidden(text, back) }
}

/// A footprint of a library, on the front and not turned.
fn of_library(id: &str) -> Option<Footprint> {
    let (library, name) = id.split_once(':')?;
    let pack = ecad_library::pack::built_in();
    let packed = pack.footprints.iter().find(|l| l.name == library)?.find(name)?;
    let doc = ecad_sexpr::Doc::parse(pack.text(packed).ok()?).ok()?;
    let f = from::Footprint::of_library(&doc);
    let pads: Vec<Pad> = f.pads.iter().map(|p| Pad {
        kind: p.kind,
        angle: p.angle,
        hole: p.drill.map(|d| Hole { size: d.size, slot: d.slot }),
        copper: match &p.stack {
            from::PadStack::Same(c) => Stack::Same(copper(c)),
            from::PadStack::FrontInnerBack { front, inner, back } => Stack::FrontInnerBack { front: copper(front), inner: copper(inner), back: copper(back) },
            from::PadStack::Custom(all) => Stack::Custom(all.iter().map(|(l, c)| (*l, copper(c))).collect()),
        },
        unconnected: p.unconnected.clone(),
        ..Pad::smd(p.number.clone(), p.position, Pt::default(), p.layers)
    }).collect();
    Some(Footprint {
        library: library.to_owned(),
        name: name.to_owned(),
        mounting: Mounting::of(&pads),
        pads,
        drawings: f.shapes.iter().map(drawing).collect(),
        ..Footprint::default()
    })
}

fn seen_pad(p: &pieces::Pad, number: &str, net: Net) -> Pad {
    let size = pt(nm(p.size.0), nm(p.size.1));
    let shape = match p.form {
        Form::Rect => PadShape::Rect,
        Form::RoundRect(radius) => PadShape::RoundRect { radius },
        Form::Oval => PadShape::Oval,
        Form::Circle => PadShape::Circle,
    };
    let size = if p.form == Form::Circle { pt(size.x.min(size.y), size.x.min(size.y)) } else { size };
    let angle = Angle(p.angle).normalized();
    let layers = if p.hole.is_some() {
        LayerSet::of(&[Layer::F_CU, Layer::B_CU, Layer::F_MASK, Layer::B_MASK])
    } else if p.sides[0] {
        LayerSet::of(&[Layer::F_CU, Layer::F_MASK, Layer::F_PASTE])
    } else {
        LayerSet::of(&[Layer::B_CU, Layer::B_MASK, Layer::B_PASTE])
    };
    // The place of a pad is that of its hole.
    let offset = fine((-p.off.0, -p.off.1)).rotated(-angle);
    let place = at((p.at.0 + p.off.0, p.at.1 + p.off.1));
    Pad {
        kind: if p.hole.is_some() { PadKind::ThroughHole } else { PadKind::Smd },
        angle,
        hole: p.hole.map(|h| Hole { size: pt(even(h), even(h)), slot: false }),
        net,
        copper: Stack::Same(Copper { shape, size, offset }),
        ..Pad::smd(number, place, size, layers)
    }
}

/// The board, and for each part its index among the footprints.
pub fn make(w: &Whole, pieces: &Pieces, parts: &[Part], names: &Names) -> Board {
    let mut board = Board { thickness: 1_600_000, tented: (true, true), ..Board::default() };
    let layer = |layer, kind| LayerDef { layer, name: None, kind };
    board.layers = vec![layer(Layer::F_CU, LayerKind::Signal), layer(Layer::B_CU, LayerKind::Signal)];
    board.layers.extend([Layer::F_SILK, Layer::B_SILK, Layer::F_MASK, Layer::B_MASK, Layer::F_PASTE, Layer::B_PASTE, Layer::F_FAB, Layer::B_FAB, Layer::F_COURTYARD, Layer::B_COURTYARD, Layer::EDGE].map(|l| layer(l, LayerKind::User)));
    board.nets.push(String::new());
    let mut numbers: HashMap<u32, Net> = HashMap::new();
    let mut net = |n: u32, board: &mut Board| {
        if n == Nets::NONE {
            return 0;
        }
        *numbers.entry(n).or_insert_with(|| names.nets.get(&n).map_or(0, |name| board.net(name)))
    };
    let sides = Sides::of(&board);
    let copper_of = w.copper();
    let mut done = vec![false; pieces.pads.len()];

    for (k, part) in parts.iter().enumerate() {
        let named = names.parts.get(k).cloned().unwrap_or_default();
        let known = of_library(&part.id);
        let mut f = known.clone().unwrap_or_else(|| Footprint { name: format!("Unknown-{}-pads", part.pads.len()), ..Footprint::default() });
        f.key = format!("part {k}");
        f.fields = vec![hidden("Reference", &named.reference, false), hidden("Value", &named.value, false)];
        let silk = &mut f.fields[0].text;
        (silk.layer, silk.visible) = (Layer::F_SILK, true);
        if let Some(r) = ecad_geom::Rect::of(f.pads.iter().map(|p| p.position)).into() {
            let r: ecad_geom::Rect = r;
            silk.position = pt((r.min.x + r.max.x) / 2, r.min.y - 1_500_000);
        }
        if known.is_some() && !part.loose {
            if part.back {
                f.flip(&sides);
            }
            f.position = at(part.at);
            f.angle = Angle(part.angle).normalized();
            for i in 0..f.pads.len() {
                let p = &f.pads[i];
                if p.kind == PadKind::Mechanical || p.number.is_empty() {
                    continue;
                }
                let place = f.global(p.position);
                let size = p.copper.front().size;
                let (x, y) = (f64::from(place.x) / 1e6, f64::from(place.y) / 1e6);
                // Pads that are under this one in the picture, also where two grew together.
                let reach = f64::from(size.x.min(size.y)) / 2e6;
                let number = p.number.clone();
                let mut own = part.pads.iter().filter(|m| m.1 == number).map(|m| m.0).min_by(|a, b| {
                    let d = |n: usize| (pieces.pads[n].at.0 - x).hypot(pieces.pads[n].at.1 - y);
                    d(*a).total_cmp(&d(*b))
                });
                for (n, q) in pieces.pads.iter().enumerate().filter(|(_, q)| q.sides[usize::from(part.back)]) {
                    let d = crate::parts::turned((x - q.at.0, y - q.at.1), -q.angle);
                    let over = d.0.abs() < q.size.0 / 2.0 && d.1.abs() < q.size.1 / 2.0;
                    if over || d.0.hypot(d.1) < reach {
                        done[n] = true;
                        own = own.or(Some(n));
                    }
                }
                let here = own.map(|n| pieces.pads[n].net).filter(|n| *n != Nets::NONE);
                let here = here.or_else(|| w.nets.at(&copper_of, usize::from(part.back), x * w.per_mm, y * w.per_mm, w.per_mm * 0.15));
                f.pads[i].net = here.map_or(0, |n| net(n, &mut board));
            }
            part.pads.iter().for_each(|(n, _)| done[*n] = true);
        } else {
            // Its own pads as they were seen, with the numbers of the footprint that is nearest to it.
            f.back = part.back;
            f.position = at(part.at);
            if known.is_some() {
                f.library.clear();
                f.name += "-as-seen";
            }
            f.drawings.clear();
            f.angle = Angle::ZERO;
            f.pads = part.pads.iter().map(|(n, number)| {
                done[*n] = true;
                let p = &pieces.pads[*n];
                let n = net(p.net, &mut board);
                let mut pad = seen_pad(p, number, n);
                pad.position = f.local(pad.position);
                pad
            }).collect();
            f.mounting = Mounting::of(&f.pads);
            let layer = if part.back { Layer::B_SILK } else { Layer::F_SILK };
            f.fields[0].text.layer = layer;
            f.fields[0].text.mirror = part.back;
        }
        board.footprints.push(f);
    }

    let mut count = 0;
    for (p, _) in pieces.pads.iter().zip(&done).filter(|(_, d)| !**d) {
        count += 1;
        let n = net(p.net, &mut board);
        let mut f = lone(seen_pad(p, "1", n), count);
        f.mounting = Mounting::Other;
        // What something is joined to is a part of the circuit.
        f.board_only = n == 0 || pieces.pads.iter().filter(|q| q.net == p.net).count() < 2;
        board.footprints.push(f);
    }
    for h in &pieces.holes {
        count += 1;
        let size = pt(even(h.size), even(h.size));
        let layers = LayerSet::of(&[Layer::F_CU, Layer::B_CU, Layer::F_MASK, Layer::B_MASK]);
        let pad = Pad {
            kind: PadKind::Mechanical,
            hole: Some(Hole { size, slot: false }),
            copper: Stack::Same(Copper { shape: PadShape::Circle, size, offset: Pt::default() }),
            ..Pad::smd("", at(h.at), size, layers)
        };
        let mut f = lone(pad, count);
        f.name = "Hole".to_owned();
        board.footprints.push(f);
    }
    for v in &pieces.vias {
        let (hole, net) = (even(v.hole), net(v.net, &mut board));
        board.vias.push(Via {
            position: at(v.at),
            hole,
            size: even(v.size).max(hole + 100_000),
            sizes: Vec::new(),
            top: Layer::F_CU,
            bottom: Layer::B_CU,
            micro: false,
            net,
            locked: false,
            tented: (None, None),
            filled: false,
            capped: false,
            unconnected: Unconnected::Keep,
            joined: LayerSet::default(),
            group: None,
        });
    }
    let side = |back: bool| if back { Layer::B_CU } else { Layer::F_CU };
    for t in &pieces.tracks {
        let (start, end) = (at(t.from), at(t.to));
        if start != end {
            let net = net(t.net, &mut board);
            board.tracks.push(Track { start, mid: None, end, width: even(t.wide), layer: side(t.back), net, locked: false, mask_opening: None, group: None });
        }
    }
    for a in &pieces.areas {
        let n = net(a.net, &mut board);
        let ring = |r: &Vec<P>| r.iter().map(|p| fine(*p)).collect::<Vec<Pt>>();
        let mut area = PolySet::from(Polygon { outline: ring(&a.outline).into(), holes: a.holes.iter().map(|h| ring(h).into()).collect() });
        area.simplify();
        for p in &area.polygons {
            let layer = side(a.back);
            if a.size < SMALL {
                board.drawings.extend(outline::solid(p, layer).into_iter().map(|d| Drawing { net: n, ..d }));
                continue;
            }
            let mut whole = PolySet::from(p.clone());
            whole.fracture();
            let fills = whole.polygons.into_iter().map(|p| (layer, p.outline)).collect();
            board.zones.push(Zone { net: n, fills, connect: Connect::Solid, min_thickness: 100_000, islands: Islands::Keep, ..Zone::new(outline::chains(p), LayerSet::of(&[layer])) });
        }
    }
    for ring in &pieces.edge {
        let points: Vec<Pt> = ring.iter().map(|p| at(*p)).collect();
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            if *a != b {
                board.drawings.push(Drawing::line(Geometry::Line(*a, b), 100_000, Layer::EDGE));
            }
        }
    }
    board
}

/// What of the checks has no meaning for a board that was read from pictures.
pub const QUIET: [(&str, Severity); 7] = [
    ("silk_over_copper", Severity::Ignore),
    ("silk_overlap", Severity::Ignore),
    ("silk_edge_clearance", Severity::Ignore),
    ("lib_footprint_issues", Severity::Ignore),
    ("lib_footprint_mismatch", Severity::Ignore),
    ("text_height", Severity::Ignore),
    ("text_thickness", Severity::Ignore),
];
