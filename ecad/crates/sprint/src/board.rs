//! Makes one of our boards out of one of theirs.

use ecad_say::{Said, say, word};
use crate::read::{Design, Kind, Project, Thing};
use crate::{PROGRAM, far, layer, pads, parts, place, plane, texts};
use ecad_geom::{Arc, Chain, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Import, Level, NO_COPPER, NetClass, Report, Severity, lone, outline};
use ecad_poly::{PolySet, Ring};
use std::collections::HashMap;

pub const NUMBERS: &str = word!("Sprint-Layout has no numbers for pads. They are numbered in the order in which they are in the file, so check them before you add a schematic");

/// Free pads with a hole up to this wide are vias if they have copper in it, and wider ones only if
/// tracks end there on two layers.
const SURELY_VIA: Nm = 500_000;
const MAYBE_VIA: Nm = 1_000_000;

/// The distance of an ordinary board, which is only lowered to what is there.
const USUAL: Nm = 200_000;

/// The usual distance of copper from holes without copper.
const HOLE: Nm = 250_000;

/// What the lines, areas and circles became.
#[derive(Default)]
pub struct Drawn {
    pub drawings: Vec<Drawing>,
    pub tracks: Vec<Track>,
    /// Tracks that end flat.
    flat: usize,
    unknown: usize,
}

/// Where a pad of theirs is on our board.
#[derive(Clone, Copy)]
enum Spot {
    Pad(usize, usize),
    Via(usize),
}

pub fn layers(has_inside: bool) -> Vec<LayerDef> {
    let inside = [Layer::inner(1), Layer::inner(2)].into_iter().flatten().filter(|_| has_inside);
    let all = [Layer::F_CU].into_iter().chain(inside).chain([Layer::B_CU]);
    all.map(|layer| LayerDef { layer, name: None, kind: LayerKind::Signal }).collect()
}

/// A track as a drawing, for the library.
pub fn drawn(t: &Track) -> Drawing {
    Drawing::line(way(t), t.width, t.layer)
}

pub fn way(t: &Track) -> Geometry {
    match t.mid {
        Some(mid) => Geometry::Arc(Arc { start: t.start, mid, end: t.end }),
        None => Geometry::Line(t.start, t.end),
    }
}

impl Drawn {
    pub fn add(&mut self, t: &Thing) {
        let Some(on) = layer(t.layer) else {
            self.unknown += 1;
            return;
        };
        let mut points: Vec<Pt> = t.points.iter().map(|p| place(*p)).collect();
        points.dedup();
        let width = far(f64::from(t.width));
        match t.kind {
            Kind::Track => {
                self.flat += usize::from(t.shape != 0 && on.is_copper());
                match points[..] {
                    [] => {}
                    [center] => self.drawings.push(Drawing::filled(Geometry::Circle { center, radius: width / 2 }, on)),
                    _ => points.windows(2).for_each(|w| self.line(Geometry::Line(w[0], w[1]), width, on)),
                }
            }
            Kind::Area => {
                if points.len() > 1 && points.first() == points.last() {
                    points.pop();
                }
                if points.len() < 3 {
                    return;
                }
                if on == Layer::EDGE {
                    let ends = points.iter().zip(points.iter().cycle().skip(1));
                    ends.for_each(|(a, b)| self.line(Geometry::Line(*a, *b), width, on));
                    return;
                }
                let mut d = Drawing { width, ..Drawing::filled(Geometry::Polygon(Chain::from_points(points)), on) };
                if t.is_open && let Some(mask) = [(Layer::F_CU, Layer::F_MASK), (Layer::B_CU, Layer::B_MASK)].iter().find(|m| m.0 == on) {
                    d.layers = LayerSet::of(&[on, mask.1]);
                }
                self.drawings.push(d);
            }
            Kind::Circle => self.circle(t, on),
            _ => {}
        }
    }

    fn circle(&mut self, t: &Thing, on: Layer) {
        let center = place((t.x, t.y));
        let (outer, inner) = (far(t.outer), far(t.inner));
        let (radius, width) = (outer + (inner - outer) / 2, (outer - inner).abs());
        let (from, to) = (f64::from(t.width) / 1000.0, f64::from(t.end) / 1000.0);
        let round = (to - from).rem_euclid(360.0);
        let out = |turn: f64, radius: Nm| {
            let (y, x) = turn.to_radians().sin_cos();
            center + pt((f64::from(radius) * x).round() as Nm, -(f64::from(radius) * y).round() as Nm)
        };
        if t.shape == 1 && round < 0.01 {
            self.drawings.push(Drawing::filled(Geometry::Circle { center, radius: outer }, on));
        } else if t.shape == 1 {
            // Filled up to the line from one end to the other, like the mark at the minus of a capacitor.
            let steps = (round / 3.0).ceil().max(1.0);
            let ring = (0..=steps as usize).map(|i| out(from + round * i as f64 / steps, outer)).collect();
            self.drawings.push(Drawing::filled(Geometry::Polygon(Chain::from_points(ring)), on));
        } else if round < 0.01 {
            self.drawings.push(Drawing::line(Geometry::Circle { center, radius }, width, on));
        } else {
            let at = |turn: f64| out(turn, radius);
            self.line(Geometry::Arc(Arc { start: at(from), mid: at(from + round / 2.0), end: at(from + round) }), width, on);
        }
    }

    /// A line is a track if it is copper.
    fn line(&mut self, way: Geometry, width: Nm, on: Layer) {
        if !on.is_copper() || width == 0 {
            self.drawings.push(Drawing::line(way, width, on));
            return;
        }
        let (start, mid, end) = match way {
            Geometry::Line(a, b) => (a, None, b),
            Geometry::Arc(a) => (a.start, Some(a.mid), a.end),
            _ => return,
        };
        self.tracks.push(Track { start, mid, end, width, layer: on, net: 0, locked: false, mask_opening: None, group: None });
    }

    fn append(&mut self, other: Drawn) {
        self.drawings.extend(other.drawings);
        self.tracks.extend(other.tracks);
        self.flat += other.flat;
        self.unknown += other.unknown;
    }
}

/// A pad that only joins the layers, if it is one.
fn via(t: &Thing, d: &Design) -> Option<Via> {
    let (hole, size) = (far(t.inner) * 2, far(t.outer) * 2);
    let is_plain = t.kind == Kind::Pad && t.is_plated && t.shape <= 1 && t.groups.is_empty() && !t.first;
    if !is_plain || hole <= 0 || hole >= size || hole > MAYBE_VIA {
        return None;
    }
    if hole > SURELY_VIA {
        let ends = |layers: &[u8]| {
            let on = d.things.iter().filter(|o| o.kind == Kind::Track && layers.contains(&o.layer));
            on.flat_map(|o| &o.points).any(|p| (p.0 - t.x).hypot(p.1 - t.y) < t.outer)
        };
        let count = [&[1][..], &[3], &[5], &[6]].into_iter().filter(|l| ends(l)).count();
        if count < 2 {
            return None;
        }
    }
    let covered = Some(!t.is_open);
    Some(Via {
        position: place((t.x, t.y)),
        hole,
        size,
        sizes: Vec::new(),
        top: Layer::F_CU,
        bottom: Layer::B_CU,
        micro: false,
        net: 0,
        locked: false,
        tented: (covered, covered),
        filled: false,
        capped: false,
        unconnected: Unconnected::Keep,
        group: None,
        joined: Default::default(),
    })
}

/// If a circle of copper lies in the pad or in its hole.
fn hides(pad: &Thing, circle: &Thing) -> bool {
    pad.kind == Kind::Pad
        && matches!(circle.layer, 1 | 3 | 5 | 6)
        && (pad.layer == circle.layer || pad.is_plated)
        && (pad.x - circle.x).hypot(pad.y - circle.y) + circle.outer.max(circle.inner) <= pad.outer.max(pad.inner)
}

pub fn import(name: &str, d: &Design, project: &Project) -> Import {
    let has_inside = d.has_inside || d.things.iter().any(|t| matches!(t.layer, 5 | 6)) || d.planes[4] || d.planes[5];
    let mut report = Report::default();
    let mut board = Board {
        title: TitleBlock {
            title: [d.name.trim(), project.name.trim()].into_iter().find(|t| !t.is_empty()).unwrap_or_default().to_owned(),
            company: project.company.trim().to_owned(),
            comments: [&project.author, &project.comment].into_iter().flat_map(|t| t.lines()).map(|l| l.trim().to_owned()).filter(|t| !t.is_empty()).take(9).collect(),
            ..TitleBlock::default()
        },
        nets: vec![String::new()],
        layers: layers(has_inside),
        // Places are stored with about seven digits.
        precision: 1_000,
        thickness: 1_600_000,
        tented: (true, true),
        origin: Some(place(d.origin)).filter(|p| *p != pt(0, 0)),
        ..Board::default()
    };
    let copper = board.copper_set();
    let sorted = parts::sort(d);
    let mut spots: HashMap<usize, Spot> = HashMap::new();
    let mut drawn = Drawn::default();
    for (n, own) in sorted.parts.iter().enumerate() {
        let things: Vec<(usize, &Thing)> = own.iter().map(|i| (*i, &d.things[*i])).collect();
        let (f, pads, left) = parts::part(format!("part {n}"), &things, &copper);
        spots.extend(pads.into_iter().map(|(i, p)| (i, Spot::Pad(board.footprints.len(), p))));
        board.footprints.push(f);
        drawn.append(left);
    }
    if board.footprints.iter().any(|f| f.pads.len() > 1) {
        report.add(Level::Info, NUMBERS);
    }
    let mut count = 0;
    for i in sorted.free {
        let t = &d.things[i];
        match t.kind {
            Kind::Pad | Kind::Flat => {
                if let Some(via) = via(t, d) {
                    spots.insert(i, Spot::Via(board.vias.len()));
                    board.vias.push(via);
                    continue;
                }
                count += 1;
                let pad = pads::pad(t, "1", &copper);
                let mut f = lone(pad, count);
                f.mounting = Mounting::of(&f.pads);
                spots.insert(i, Spot::Pad(board.footprints.len(), 0));
                board.footprints.push(f);
            }
            Kind::Text if !t.text.trim().is_empty() => match layer(t.layer) {
                Some(l) => board.texts.push(texts::text(t, if l == Layer::EDGE { Layer::CMTS } else { l })),
                None => drawn.unknown += 1,
            },
            Kind::Text => {}
            Kind::Area if t.is_cut => {
                // It only says something where there is a plane.
                let on = layer(t.layer).filter(|l| l.is_copper() && d.planes[usize::from(t.layer) - 1]);
                if let Some(on) = on {
                    // Its lines can cross each other, and each program fills that in its own way.
                    let mut area = PolySet::from(t.points.iter().map(|p| place(*p)).collect::<Ring>());
                    area.simplify();
                    for part in &area.polygons {
                        board.zones.push(Zone { keepout: Some(NO_COPPER), ..Zone::new(outline::chains(part), LayerSet::of(&[on])) });
                    }
                }
            }
            // It changes nothing, but other programs find it joined with nothing.
            Kind::Circle if d.things.iter().any(|p| hides(p, t)) => {}
            _ => drawn.add(t),
        }
    }
    if drawn.flat > 0 {
        report.item(Level::Changed, word!("Tracks with flat ends, which are round here"), drawn.flat.to_string());
    }
    if drawn.unknown > 0 {
        report.item(Level::Lost, word!("Things on layers that are not known"), drawn.unknown.to_string());
    }
    for p in &d.pictures {
        report.item(Level::Lost, word!("Pictures behind the board. The file only has their names"), p.as_str());
    }
    board.drawings = drawn.drawings;
    board.tracks = drawn.tracks;
    edge(&mut board, d, &mut report);
    board.name_parts(&mut report);
    let planes = plane::pour(&mut board, d, &mut report);
    nets(&mut board, d, &spots, planes, &mut report);
    finish(name, board, report)
}

/// The outline. Without one the board is as large as the drawing.
fn edge(board: &mut Board, d: &Design, report: &mut Report) {
    let has = |b: &Board| b.drawings.iter().any(|d| d.layers.contains(Layer::EDGE));
    let was = has(board);
    let done = was.then(|| board.repair_edge());
    let is_open = done.is_none_or(|r| r.open);
    if !is_open {
        done.unwrap_or_default().tell(report);
        return;
    }
    if was {
        // What was drawn there stays to be seen.
        for d in board.drawings.iter_mut().filter(|d| d.layers.contains(Layer::EDGE)) {
            d.layers = LayerSet::of(&[Layer::CMTS]);
        }
    }
    let (w, h) = (far(d.width), far(d.height));
    if w > 0 && h > 0 {
        let corners = [pt(0, 0), pt(w, 0), pt(w, h), pt(0, h)];
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        board.drawings.extend(sides.map(|(a, b)| Drawing::line(Geometry::Line(*a, *b), 100_000, Layer::EDGE)));
        let text = if was { word!("The lines on the outline layer enclose nothing, so the board is as large as its drawing. The lines are on the layer for comments") } else { word!("There is no outline in the file, so the board is as large as its drawing") };
        report.add(Level::Changed, text);
    }
}

/// Finds the nets, by copper and by the air wires.
fn nets(board: &mut Board, d: &Design, spots: &HashMap<usize, Spot>, planes: Vec<usize>, report: &mut Report) {
    let found = board.find_nets();
    let mut wires = 0;
    for (a, b) in &d.wires {
        let (Some(a), Some(b)) = (spots.get(a), spots.get(b)) else { continue };
        let of = |board: &Board, s: &Spot| match *s {
            Spot::Pad(f, p) => board.footprints[f].pads[p].net,
            Spot::Via(v) => board.vias[v].net,
        };
        let (mut one, other) = (of(board, a), of(board, b));
        if one != 0 && one == other {
            continue;
        }
        wires += 1;
        if one == 0 && other == 0 {
            one = board.net(&format!("Wire-{wires}"));
        }
        let (keep, gone) = if one == 0 { (other, one) } else { (one, other) };
        for s in [a, b] {
            match *s {
                Spot::Pad(f, p) if board.footprints[f].pads[p].net == 0 => board.footprints[f].pads[p].net = keep,
                Spot::Via(v) if board.vias[v].net == 0 => board.vias[v].net = keep,
                _ => {}
            }
        }
        if gone != 0 {
            board.join_nets(keep, gone);
        }
    }
    if found > 0 {
        report.item(Level::Changed, word!("The file has no nets. What copper joins is one net now, with a name like Net-(R1-Pad1)"), say!("{found} nets"));
    }
    if wires > 0 {
        report.item(Level::Info, word!("Air wires, which are connections still to be routed"), wires.to_string());
    }
    plane::name(board, &planes);
}

fn finish(name: &str, mut board: Board, report: Report) -> Import {
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), report, ..Import::default() };
    board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    board.name_variants();
    board.allow_mask_bridges();
    board.center_on_page();
    out.report.add(Level::Info, word!("Sprint-Layout keeps no rules for silkscreen in the file, so those checks of KiCad are off"));
    for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance"] {
        out.severities.push((kind.to_owned(), Severity::Ignore));
    }
    out.severities.push(("solder_mask_bridge".to_owned(), Severity::Warning));
    let m = &mut out.rules.minimum;
    m.allow_present(&board);
    m.track_width = board.tracks.iter().map(|t| t.width).min().filter(|w| *w < 200_000);
    let least = board.closest_nets(USUAL);
    m.clearance = least;
    m.edge_clearance = board.closest_copper_to_edge(500_000);
    if m.edge_clearance == Some(0) {
        out.report.add(Level::Info, word!("Copper reaches the edge of the board, there too, so the check of it only warns"));
        out.severities.push(("copper_edge_clearance".to_owned(), Severity::Warning));
    }
    if board.has_copper_at_holes(HOLE) {
        out.report.add(Level::Info, word!("Copper reaches holes without copper in them, there too, so the check of it only warns"));
        out.severities.push(("hole_clearance".to_owned(), Severity::Warning));
    }
    let (_, holes) = board.close_holes(250_000);
    m.hole_to_hole = Some(holes).filter(|h| *h < 245_000);
    if let Some(least) = least {
        out.report.item(Level::Info, word!("The file has no rules. The smallest distance between two nets is allowed"), Said::measure(format!("{} mm", ecad_geom::format_mm(least))));
    }
    out.rules.classes.push(NetClass { name: "Default".to_owned(), clearance: Some(least.unwrap_or(USUAL)), ..NetClass::default() });

    out.board = Some(board);
    out
}
