//! The planes. Sprint-Layout can make the rest of a layer copper. Each thing says how far that copper
//! stays away from it, and what says nothing is joined. We cut the same copper out, so that nothing
//! changes, and keep it as a zone.

use ecad_say::word;
use crate::read::{Design, Kind, Thing};
use crate::{far, layer, pads, place, texts};
use ecad_geom::{Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, Report, outline};
use ecad_poly::{Corners, PolySet, Ring};
use std::collections::HashMap;

const ERROR: Nm = outline::ERROR;

/// How far the copper stays from the edge of the board, which it went up to there.
const FROM_EDGE: Nm = 300_000;

/// The least distance to a hole without copper.
const FROM_HOLE: Nm = 250_000;

/// Half of the narrowest copper that is left.
const THIN: Nm = 75_000;

/// Makes a zone of each plane, and gives back which ones they are.
pub fn pour(board: &mut Board, d: &Design, report: &mut Report) -> Vec<usize> {
    let mut out = Vec::new();
    let mut inside = None;
    for number in [1u8, 3, 5, 6] {
        if !d.planes[usize::from(number) - 1] {
            continue;
        }
        let Some(on) = layer(number) else { continue };
        let area = inside.get_or_insert_with(|| {
            let mut a = region(board);
            a.inflate(-FROM_EDGE, Corners::RoundAll, ERROR);
            a
        });
        let mut copper = area.clone();
        copper.subtract(&kept_free(d, number));
        copper.inflate(-THIN, Corners::RoundAll, ERROR);
        copper.inflate(THIN, Corners::RoundAll, ERROR);
        // If it is poured anew, everything gets the least distance.
        let copper_there = d.things.iter().filter(|t| (t.layer == number || t.is_plated) && t.apart > 0);
        let clearance = copper_there.map(|t| far(f64::from(t.apart))).min().unwrap_or(400_000);
        let mut whole = area.clone();
        whole.simplify();
        for part in &whole.polygons {
            let own = PolySet { polygons: vec![part.clone()] };
            let mut fill = copper.clone();
            fill.intersect(&own);
            fill.fracture();
            out.push(board.zones.len());
            board.zones.push(Zone {
                name: if number == 1 { "Plane on top".to_owned() } else if number == 3 { "Plane below".to_owned() } else { format!("Plane inside {}", number - 4) },
                clearance,
                thermal_gap: clearance,
                min_thickness: THIN * 2,
                // What is joined with spokes says so itself.
                connect: Connect::Solid,
                empty: fill.is_empty(),
                fills: fill.polygons.into_iter().map(|p| (on, p.outline)).collect(),
                islands: Islands::Keep,
                ..Zone::new(outline::chains(part), LayerSet::of(&[on]))
            });
        }
    }
    if !out.is_empty() {
        report.item(Level::Changed, word!("Planes are zones now. They have the same copper, but stay 0.3 mm away from the edge of the board"), out.len().to_string());
    }
    out
}

/// Gives the planes that join something the name GND.
pub fn name(board: &mut Board, planes: &[usize]) {
    let mut done = Vec::new();
    for i in planes {
        let net = board.zones[*i].net;
        if net == 0 || done.contains(&net) {
            continue;
        }
        let pads = board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.net == net).count();
        if pads == 0 && !board.tracks.iter().any(|t| t.net == net) && !board.vias.iter().any(|v| v.net == net) {
            board.zones[*i].net = 0;
            continue;
        }
        done.push(net);
        let name = if done.len() == 1 { "GND".to_owned() } else { format!("GND{}", done.len()) };
        if !board.nets.contains(&name) {
            board.nets[net] = name;
        }
    }
}

/// What the copper of a plane keeps away from.
fn kept_free(d: &Design, number: u8) -> PolySet {
    let on = layer(number).unwrap_or(Layer::F_CU);
    let mut out = PolySet::new();
    for t in &d.things {
        let own = t.layer == number;
        let mut gap = far(f64::from(t.apart));
        let is_pad = matches!(t.kind, Kind::Pad | Kind::Flat);
        if !own && !(t.kind == Kind::Pad && t.inner > 0.0) {
            continue;
        }
        if t.kind == Kind::Area && t.is_cut {
            if let Some(ring) = ring(t) {
                let mut area = PolySet::from(ring);
                area.simplify();
                area.inflate(2 * ERROR, Corners::RoundAll, ERROR);
                out.append(area);
            }
            continue;
        }
        let is_hole = t.kind == Kind::Pad && t.inner >= t.outer;
        let mut area = if t.kind == Kind::Text {
            // Our letters are a little different from theirs, and it is ours that are there.
            texts::text(t, on).lines()
        } else if !is_pad {
            drawn(t)
        } else if !is_hole && (own || t.is_plated) {
            let (copper, angle, at) = pads::copper(t);
            copper.area(at, angle)
        } else {
            // Only the hole comes through.
            gap = gap.clamp(FROM_HOLE, FROM_EDGE);
            outline::filled(&Geometry::Circle { center: place((t.x, t.y)), radius: far(t.inner) })
        };
        if gap == 0 || area.is_empty() {
            continue;
        }
        let middle = area.bounds();
        // A little more, as curves are cut into lines.
        area.inflate(gap + 2 * ERROR, Corners::RoundAll, ERROR);
        if is_pad && t.first {
            area.subtract(&spokes(t, on, middle.min + pt((middle.max.x - middle.min.x) / 2, (middle.max.y - middle.min.y) / 2), gap));
        }
        out.append(area);
    }
    out.simplify();
    out
}

/// The spokes of a pad, which reach from its middle over the gap.
fn spokes(t: &Thing, on: Layer, at: Pt, gap: Nm) -> PolySet {
    let turn = pads::copper(t).1;
    let long = far(t.outer.max(t.inner)) * 2 + gap * 2;
    let mut out = PolySet::new();
    for angle in pads::spokes(t, usize::from(on == Layer::B_CU)) {
        let end = at + pt(long, 0).rotated(ecad_geom::Angle(angle + if t.kind == Kind::Flat { turn.0 } else { 0.0 }));
        out.append(outline::stroke(&Geometry::Line(at, end), far(f64::from(t.width)).max(100_000)));
    }
    out.simplify();
    out
}

fn ring(t: &Thing) -> Option<Ring> {
    let ring: Ring = t.points.iter().map(|p| place(*p)).collect();
    (ring.len() > 2).then_some(ring)
}

/// The copper of a line, an area or a circle.
fn drawn(t: &Thing) -> PolySet {
    let mut out = PolySet::new();
    let mut all = crate::board::Drawn::default();
    all.add(t);
    all.drawings.iter().for_each(|d| out.append(d.area()));
    all.tracks.iter().for_each(|t| out.append(outline::stroke(&crate::board::way(t), t.width)));
    out.simplify();
    out
}

/// What the outline encloses, without its cut-outs.
fn region(board: &Board) -> PolySet {
    let mut ends: HashMap<Pt, Vec<usize>> = HashMap::new();
    let sides = board.edge();
    for (i, s) in sides.iter().enumerate() {
        ends.entry(s.a).or_default().push(i);
        ends.entry(s.b).or_default().push(i);
    }
    let mut used = vec![false; sides.len()];
    let mut out = PolySet::new();
    for i in 0..sides.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let (start, mut at) = (sides[i].a, sides[i].b);
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            let Some(next) = ends[&at].iter().find(|n| !used[**n]) else { break };
            used[*next] = true;
            at = if sides[*next].a == at { sides[*next].b } else { sides[*next].a };
        }
        if at == start && ring.len() > 2 {
            // One inside of another is a cut-out.
            out.xor(&PolySet::from(ring));
        }
    }
    out
}
