//! Makes a board of the files of a factory: tracks, pads, vias, copper areas and nets, as far as
//! the files know them. Whatever is not known stays a drawing, so the picture is always whole.

use ecad_say::{Said, say, word};
use crate::drill::Hole;
use crate::edge::{self, Edge};
use crate::model::{Object, Path, Plot, Shape, Step, What, geometry};
use crate::names::{Level, Role};
use crate::nets::{self, Joint, Nets};
use crate::set::{Grid, Remark, Set, middle};
use ecad_geom::{Angle, Chain, Geometry, Nm, Pt, Rect, Vec2, pt};
use ecad_import::board::{
    Board, Connect, Copper, Drawing, Field, Footprint, Hole as PadHole, Layer, LayerDef, LayerKind, LayerSet, Mounting, Net,
    Pad, PadKind, PadShape, Text, Track, Unconnected, Via, Zone,
};
use ecad_import::{Import, Level as Weight, Report, Severity, growth, lone, outline, polygon_pad, stack};
use ecad_poly::PolySet;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Copper areas without holes that are smaller than this are drawings, which stay as they are.
const SMALL: f64 = 4e12;

/// A hole with what is known about it.
struct Bored {
    hole: Hole,
    at: Pt,
    from: usize,
    to: usize,
    plated: bool,
}

/// An opening in the mask or the paste.
struct Openings {
    layer: Layer,
    objects: Vec<Object>,
    grid: Grid<usize>,
    used: Vec<bool>,
    exists: bool,
}

struct Pads {
    /// With the part it belongs to.
    all: Vec<(Option<Arc<str>>, Pad)>,
}

pub fn import(set: &Set) -> Import {
    let mut report = Report::default();
    let mut board = Board { thickness: 1_600_000, tented: (true, true), origin: Some(Pt::default()), ..Board::default() };

    // ---- What the holes and the edge are
    let holes: Vec<Pt> = set.bores.iter().flat_map(|b| &b.drills.holes).map(middle).collect();
    let edge = edge::find(set, (!holes.is_empty()).then(|| Rect::of(holes)));
    let sheets: Vec<usize> = (0..set.sheets.len()).filter(|i| matches!(set.sheets[*i].role, Some(Role::Copper(_)))).collect();
    let (stackup, mut layers) = copper(set, &sheets, &edge, &mut board, &mut report);
    layers.iter_mut().for_each(|l| fat_areas(l));

    let grids: Vec<Grid<usize>> = layers.iter().map(|l| flashes(l)).collect();
    let bored = bores(set, &layers, &grids);
    let joints: Vec<Joint> =
        bored.iter().filter(|b| b.plated).map(|b| Joint { at: b.at, size: b.hole.size, from: b.from, to: b.to }).collect();
    let count = layers.len();
    let known = set.points.iter().filter_map(|p| {
        let layer = match p.layer {
            0 => None,
            n => Some((n as usize - 1).min(count - 1)),
        };
        Some((p.at, layer, p.net.clone()?))
    });
    let nets = nets::find(&layers, &joints, &known.collect::<Vec<_>>());
    board.nets.clone_from(&nets.names);

    // ---- Pads and vias
    let mut mask = [false, true].map(|b| Openings::new(set, Role::Mask(b), if b { Layer::B_MASK } else { Layer::F_MASK }));
    let mut paste = [false, true].map(|b| Openings::new(set, Role::Paste(b), if b { Layer::B_PASTE } else { Layer::F_PASTE }));
    let mut used: Vec<Vec<bool>> = layers.iter().map(|l| vec![false; l.len()]).collect();
    let mut pads = Pads { all: Vec::new() };
    let points = Grid::new(set.points.iter().enumerate().map(|(i, p)| (p.at, i)));
    let mut joint = nets.joints.iter();
    for b in &bored {
        let net = if b.plated { *joint.next().expect("each plated hole has a net") } else { 0 };
        drilled(b, net, &nets.alone, set, &layers, &grids, &stackup, &points, &mask, &mut used, &mut board, &mut pads);
    }
    flat(set, &layers, &stackup, &nets, &points, &mask, &mut used, &mut board, &mut pads);
    margins(&mut board, &mut pads, &mut mask, &mut paste);
    parts(set, &mut board, pads);

    // ---- All other copper
    let mut poured = false;
    for (l, objects) in layers.iter().enumerate() {
        for (i, o) in objects.iter().enumerate().filter(|(i, _)| !used[l][*i]) {
            poured |= conductor(o, stackup[l], nets.objects[l][i], &mut board);
        }
    }

    // ---- What has no copper
    for o in mask.iter().chain(&paste) {
        for (i, x) in o.objects.iter().enumerate().filter(|(i, _)| !o.used[*i]) {
            let _ = i;
            draw(&x.what, o.layer, 0, &mut board.drawings);
        }
    }
    others(set, &edge, &mut board);
    let sure = edge.sheet.is_none_or(|s| set.sheets[s].role == Some(Role::Outline));
    if sure {
        edge.repair.tell(&mut report);
    }
    let is_guess = edge.is_guess;
    let outline = edge.sheet.map(|s| set.sheets[s].file.clone());
    board.drawings.extend(edge.drawings);
    for b in bored.iter().filter(|b| !b.plated) {
        if let Some(way) = b.hole.way.as_ref().filter(|w| straight(w).is_none()) {
            board.drawings.extend(edge::milled(way, b.hole.size));
        }
    }
    if let Some(job) = &set.job {
        board.stackup = job.stackup(&stackup);
        board.thickness = job.thickness.unwrap_or(board.thickness);
        board.title.title.clone_from(&job.name);
        board.title.revision.clone_from(&job.revision);
    }

    tell(set, &nets, &board, is_guess, outline, poured, &mut report);
    finish(set, board, report)
}

fn finish(set: &Set, mut board: Board, mut report: Report) -> Import {
    let mut out = Import { name: set.name.clone(), source: "Gerber files".to_owned(), ..Import::default() };
    board.name_parts(&mut report);
    board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    board.name_variants();
    board.allow_mask_bridges();
    board.center_on_page();
    out.rules.minimum.allow_present(&board);
    // Nobody can say what these were meant to be.
    for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance", "lib_footprint_issues", "lib_footprint_mismatch"] {
        out.severities.push((kind.to_owned(), Severity::Ignore));
    }
    out.board = Some(board);
    out.report = report;
    out
}

/// The copper layers of the board and what lies on each. An odd number gets an empty one.
fn copper(set: &Set, sheets: &[usize], edge: &Edge, board: &mut Board, report: &mut Report) -> (Vec<Layer>, Vec<Vec<Object>>) {
    let level = |i: usize| if let Some(Role::Copper(l)) = set.sheets[i].role { l } else { Level::Somewhere };
    let outer = |l: Level| sheets.iter().copied().filter(move |i| level(*i) == l).collect::<Vec<_>>();
    let mut stack: Vec<Vec<usize>> = vec![outer(Level::Front)];
    let mut before = None;
    for &i in sheets.iter().filter(|i| !matches!(level(**i), Level::Front | Level::Back)) {
        let own = level(i);
        // Two files with one number are one layer.
        if own != Level::Somewhere && before == Some(own) {
            stack.last_mut().expect("the front is there").push(i);
        } else {
            stack.push(vec![i]);
        }
        before = Some(own);
    }
    stack.truncate(31);
    if !stack.len().is_multiple_of(2) {
        // With the back it is even.
    } else {
        let text = word!("Boards have an even number of copper layers here, so an empty one was added");
        report.item(Weight::Changed, text, format!("In{}.Cu", stack.len()));
        stack.push(Vec::new());
    }
    stack.push(outer(Level::Back));
    let count = stack.len();
    let mut layers = Vec::new();
    let mut objects = Vec::new();
    for (n, own) in stack.into_iter().enumerate() {
        let layer = match n {
            0 => Layer::F_CU,
            n if n == count - 1 => Layer::B_CU,
            n => Layer::inner(n as u32).unwrap_or(Layer::B_CU),
        };
        let is_plane = own.iter().any(|i| is_negative(set, *i));
        let kind = if is_plane { LayerKind::Power } else { LayerKind::Signal };
        board.layers.push(LayerDef { layer, name: None, kind });
        let mut all: Vec<Object> = Vec::new();
        for i in own {
            let plot = &set.sheets[i].plot;
            if is_negative(set, i) {
                let mut left = edge.area.clone();
                left.subtract(&plot.picture());
                all.push(Object { what: What::Shape(Arc::new(left)), dark: true, tag: Default::default() });
            } else {
                all.extend(plot.clone().flattened().objects);
            }
        }
        layers.push(layer);
        objects.push(all.into_iter().flat_map(pieces).collect());
    }
    (layers, objects)
}

fn is_negative(set: &Set, sheet: usize) -> bool {
    let s = &set.sheets[sheet];
    s.plot.negative || matches!(s.role, Some(Role::Copper(Level::Plane(_))))
}

/// Pieces that hang together only by their history are objects of their own.
fn pieces(o: Object) -> Vec<Object> {
    match &o.what {
        What::Shape(set) if set.polygons.len() > 1 => {
            let one = |p: &ecad_poly::Polygon| Object { what: What::Shape(Arc::new(PolySet::from(p.clone()))), ..o.clone() };
            set.polygons.iter().map(one).collect()
        }
        _ => vec![o],
    }
}

/// Some programs fill an area and then draw along its edge with a pen. Both are one area.
fn fat_areas(objects: &mut Vec<Object>) {
    let is_pen = |area: &Object, pen: &Object| match (&area.what, &pen.what) {
        (What::Area(a), What::Line(w, b)) => {
            *w > 0 && a.steps.len() > 2 && b.start == b.end() && a.steps.len().abs_diff(b.steps.len()) <= 1 && a.bounds() == b.bounds() && a.ring() == b.ring()
        }
        _ => false,
    };
    let mut out: Vec<Object> = Vec::with_capacity(objects.len());
    let mut all = std::mem::take(objects).into_iter().peekable();
    while let Some(o) = all.next() {
        match all.next_if(|n| is_pen(&o, n)) {
            Some(pen) => {
                let mut area = o.what.area();
                area.append(pen.what.area());
                area.simplify();
                out.extend(pieces(Object { what: What::Shape(Arc::new(area)), ..o }));
            }
            None => out.push(o),
        }
    }
    *objects = out;
}

fn flashes(objects: &[Object]) -> Grid<usize> {
    Grid::new(objects.iter().enumerate().filter_map(|(i, o)| if let What::Flash(at, _) = &o.what { Some((*at, i)) } else { None }))
}

fn bores(set: &Set, layers: &[Vec<Object>], grids: &[Grid<usize>]) -> Vec<Bored> {
    let last = layers.len() - 1;
    let mut out = Vec::new();
    for b in &set.bores {
        let (from, to) = b.drills.span.map_or((0, last), |(a, b)| {
            let (a, b) = (a.min(b) as usize, a.max(b) as usize);
            (a.saturating_sub(1).min(last), b.saturating_sub(1).min(last))
        });
        for hole in b.drills.holes.iter().filter(|h| h.size > 0) {
            let at = middle(hole);
            let mut hole = hole.clone();
            if let Some((wide, along)) = hole.way.as_ref().filter(|w| straight(w).is_none()).and_then(|w| around(w, hole.size)) {
                hole.way = (along.start != along.end()).then_some(along);
                hole.size = wide;
                hole.at = at;
            }
            let ring = |l: usize| {
                grids[l].at(at).iter().any(|(_, i)| match &layers[l][*i].what {
                    What::Flash(_, s) => s.shape.width() > hole.size + 20_000,
                    _ => false,
                })
            };
            let plated = hole.plated.unwrap_or_else(|| (from..=to).any(ring));
            out.push(Bored { hole, at, from, to, plated });
        }
    }
    out
}

/// A tool that goes around the inside of a slot. Gives the slot's width and the way along it.
fn around(way: &Path, size: Nm) -> Option<(Nm, Path)> {
    if way.steps.iter().all(|s| s.arc.is_none()) {
        // To and fro on one line.
        let all: Vec<Vec2> = std::iter::once(way.start).chain(way.steps.iter().map(|s| s.to)).map(Pt::vec).collect();
        let far = |from: Vec2| all.iter().copied().max_by(|a, b| (*a - from).length().total_cmp(&(*b - from).length())).unwrap_or(from);
        let a = far(all[0]);
        let b = far(a);
        let long = (b - a).length().max(1.0);
        if all.iter().all(|p| ((*p - a).cross(b - a) / long).abs() < 5_000.0) {
            return Some((size, Path { start: a.round(), steps: vec![Step { to: b.round(), arc: None }] }));
        }
    }
    if way.start.distance(way.end()) > 10_000.0 {
        return None;
    }
    let mut closed = way.clone();
    if closed.end() != closed.start {
        closed.steps.push(Step { to: closed.start, arc: None });
    }
    let mut area = What::Area(closed).area();
    area.append(What::Line(size, way.clone()).area());
    area.simplify();
    let b = area.bounds();
    let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
    let wide = w.min(h);
    let middle = nets::between(b.min, b.max);
    let half = pt((w - wide) / 2, (h - wide) / 2);
    let along = Path { start: middle - half, steps: vec![Step { to: middle + half, arc: None }] };
    let mut other = What::Line(wide, along.clone()).area();
    let whole = other.area();
    other.xor(&area);
    (area.polygons.len() == 1 && other.area() < whole * 0.08).then_some((wide, along))
}

/// Both ends, if the way is one straight line.
fn straight(way: &Path) -> Option<(Pt, Pt)> {
    let mut all = way.pieces();
    match (all.next(), all.next()) {
        (Some((a, None, b)), None) => Some((a, b)),
        _ => None,
    }
}

/// The same shape around 0, 0 as it is once the pad is turned by `turn`.
fn turned(shape: &Shape, turn: f64, layer: Layer) -> Copper {
    let (copper, own) = shape.copper(layer);
    let is_free = matches!(shape, Shape::Free(_));
    if matches!(copper.shape, PadShape::Circle) || !is_free && near_turn(own, turn, 180.0) || is_free && near_turn(0.0, turn, 360.0) {
        return copper;
    }
    if !is_free && near_turn(own, turn + 90.0, 180.0) {
        return Copper { size: pt(copper.size.y, copper.size.x), ..copper };
    }
    let mut area = crate::model::Stamp::new(shape.clone()).area().clone();
    area.rotate(Angle(-turn));
    let shapes = area.polygons.iter().flat_map(|p| outline::solid(p, layer)).collect();
    Copper { shape: PadShape::Custom { round_anchor: true, shapes }, size: pt(1_000, 1_000), offset: Pt::default() }
}

fn near_turn(a: f64, b: f64, whole: f64) -> bool {
    let d = (a - b).rem_euclid(whole);
    d.min(whole - d) < 0.01
}

/// Turns between 0 and 90 degrees for shapes that look the same after half a turn, so that pads
/// and their openings can be compared.
fn turn_of(shape: &Shape) -> f64 {
    match shape {
        Shape::Circle(_) | Shape::Free(_) => 0.0,
        Shape::Rect(_, t) | Shape::Oval(_, t) | Shape::RoundRect(_, _, t) => {
            let t = t.rem_euclid(180.0);
            if t > 179.995 { 0.0 } else { t }
        }
    }
}

fn function(o: &Object) -> &str {
    o.tag.function.as_deref().unwrap_or("")
}

#[allow(clippy::too_many_arguments)]
fn drilled(
    b: &Bored,
    net: Net,
    alone: &[Vec<bool>],
    set: &Set,
    layers: &[Vec<Object>],
    grids: &[Grid<usize>],
    stackup: &[Layer],
    points: &Grid<usize>,
    mask: &[Openings; 2],
    used: &mut [Vec<bool>],
    board: &mut Board,
    pads: &mut Pads,
) {
    let slot = b.hole.way.as_ref().map(straight);
    if slot == Some(None) && !b.plated {
        return;
    }
    let last = layers.len() - 1;
    // What is flashed at it on each layer: the pad of a part first, else the largest.
    let all: Vec<Vec<usize>> = (b.from..=b.to).map(|l| grids[l].at(b.at).into_iter().map(|f| f.1).filter(|i| !used[l][*i]).collect()).collect();
    let point = points.at(b.at).into_iter().map(|p| &set.points[p.1]).find(|p| p.has_hole);
    let each = || all.iter().enumerate().flat_map(|(n, own)| own.iter().map(move |i| &layers[b.from + n][*i]));
    let said = b.hole.function.as_deref().unwrap_or("");
    let is_via = if !b.plated || slot.is_some() || said.contains("ComponentDrill") || said.contains("Castellated") {
        false
    } else if said.contains("ViaDrill") || b.from > 0 || b.to < last {
        true
    } else if each().any(|o| o.tag.pad.is_some() || function(o).starts_with("ComponentPad")) {
        false
    } else if each().any(|o| function(o).starts_with("ViaPad")) {
        true
    } else if let Some(p) = point {
        p.pad.is_none()
    } else {
        let round = each().all(|o| matches!(&o.what, What::Flash(_, s) if matches!(s.shape, Shape::Circle(_))));
        let is_open = mask.iter().any(|m| m.exists && !m.grid.at(b.at).is_empty());
        round && (b.hole.size < 600_000 || !is_open && b.hole.size < 900_000 && mask.iter().any(|m| m.exists))
    };
    let circle = |l: usize, i: usize| match &layers[l][i].what {
        What::Flash(_, s) => if let Shape::Circle(d) = s.shape { Some(d) } else { None },
        _ => None,
    };
    if is_via {
        // A pad for a part can lie on the same place, so the via has the smallest round one.
        let own: Vec<Option<(usize, Nm)>> = all
            .iter()
            .enumerate()
            .map(|(n, own)| {
                let l = b.from + n;
                let round = own.iter().filter_map(|i| Some((*i, circle(l, *i)?)));
                let is_said = |i: usize| function(&layers[l][i]).starts_with("ViaPad");
                round.filter(|(_, d)| *d > b.hole.size).min_by_key(|(i, d)| (!is_said(*i), *d))
            })
            .collect();
        if let Some((_, size)) = own.iter().flatten().copied().max_by_key(|o| o.1).filter(|_| own.iter().flatten().count() > 0) {
            let size = own[0].or(own[own.len() - 1]).map_or(size, |o| o.1);
            let mut sizes = Vec::new();
            for (n, o) in own.iter().enumerate() {
                let Some((i, d)) = o else { continue };
                used[b.from + n][*i] = true;
                if *d != size {
                    sizes.push((stackup[b.from + n], *d));
                }
            }
            let has_ends = own[0].is_some() && own[own.len() - 1].is_some();
            let is_whole = own.iter().all(Option::is_some);
            // Pads that touch nothing would go too if those not needed were left out. A pad as
            // large as the hole is none.
            let last_own = own.len() - 1;
            let is_mixed = !is_whole && own.iter().enumerate().any(|(n, o)| n > 0 && n < last_own && o.is_some_and(|o| alone[b.from + n][o.0]));
            if is_mixed {
                sizes.extend(own.iter().enumerate().filter(|o| o.1.is_none()).map(|(n, _)| (stackup[b.from + n], b.hole.size)));
            }
            board.vias.push(Via {
                position: b.at,
                hole: b.hole.size,
                size,
                sizes,
                top: stackup[b.from],
                bottom: stackup[b.to],
                micro: b.to - b.from == 1 && last > 1 && b.hole.size <= 150_000,
                net,
                locked: false,
                tented: (None, None),
                filled: false,
                capped: false,
                unconnected: match (is_whole || is_mixed, has_ends) {
                    (true, _) => Unconnected::Keep,
                    (_, true) => Unconnected::KeepEnds,
                    _ => Unconnected::Remove,
                },
                joined: own.iter().enumerate().filter(|o| o.1.is_some()).map(|(n, _)| stackup[b.from + n]).collect(),
                group: None,
            });
            return;
        }
    }

    // The largest shape on each layer is the pad.
    let width = |l: usize, i: usize| if let What::Flash(_, s) = &layers[l][i].what { s.shape.width() } else { 0 };
    let own: Vec<Option<usize>> = all
        .iter()
        .enumerate()
        .map(|(n, own)| {
            let l = b.from + n;
            own.iter().copied().max_by_key(|i| (layers[l][*i].tag.pad.is_some(), width(l, *i)))
        })
        .collect();
    let shape = |n: usize| own[n].and_then(|i| if let What::Flash(_, s) = &layers[b.from + n][i].what { Some(&s.shape) } else { None });
    let first = (0..own.len()).find_map(shape);
    let mut turn = first.map_or(0.0, turn_of);
    let (mut size, mut is_slot) = (pt(b.hole.size, b.hole.size), false);
    let mut at = own.iter().enumerate().find_map(|(n, i)| if let What::Flash(at, _) = layers[b.from + n][(*i)?].what { Some(at) } else { None });
    match slot {
        Some(Some((p, q))) => {
            let way = q.vec() - p.vec();
            let along = Angle((-way.y).atan2(way.x).to_degrees()).normalized().0;
            let long = ecad_geom::round(way.length()) + b.hole.size;
            is_slot = true;
            if !near_turn(along, turn, 90.0) {
                turn = along.rem_euclid(180.0);
            }
            size = if near_turn(along, turn, 180.0) { pt(long, b.hole.size) } else { pt(b.hole.size, long) };
        }
        Some(None) => {
            // A hole of any shape does not exist here, so the board is cut along it.
            board.drawings.extend(edge::milled(b.hole.way.as_ref().expect("a slot has a way"), b.hole.size));
            return;
        }
        None => {}
    }
    let at = at.take().unwrap_or(b.at);
    let mut has: Vec<(Layer, Copper)> = Vec::new();
    let mut of: Option<&Object> = None;
    for (n, i) in own.iter().enumerate() {
        let (Some(i), Some(shape)) = (i, shape(n)) else { continue };
        let l = b.from + n;
        used[l][*i] = true;
        of = of.or(Some(&layers[l][*i]));
        has.push((stackup[l], turned(shape, turn, stackup[l])));
    }
    let bare = Copper { shape: if is_slot { PadShape::Oval } else { PadShape::Circle }, size, offset: Pt::default() };
    // KiCad gives a plated hole copper on every layer, whatever its list of layers says. Where
    // the files have no pad, it is as large as the hole: only the wall.
    if b.plated && !has.is_empty() {
        let bald = stackup.iter().filter(|l| !has.iter().any(|h| h.0 == **l)).map(|l| (*l, bare.clone())).collect::<Vec<_>>();
        has.extend(bald);
        has.sort_by_key(|h| h.0.copper_depth());
    }
    let mut set_of: LayerSet = has.iter().map(|h| h.0).collect();
    if has.is_empty() && b.plated {
        set_of = stackup.iter().copied().collect();
    }
    let is_bare = has.is_empty();
    let copper = match has.len() {
        0 => ecad_import::board::Stack::Same(bare),
        n if n == stackup.len() => stack(has.into_iter()),
        // A list of layers has to be whole.
        _ => {
            let fill = has[0].1.clone();
            let all = stackup.iter().map(|l| (*l, has.iter().find(|h| h.0 == *l).map_or_else(|| fill.clone(), |h| h.1.clone())));
            stack(all)
        }
    };
    let tag = of.and_then(|o| o.tag.pad.clone()).or_else(|| point.and_then(|p| p.pad.clone()).map(|(a, b)| (a.into(), b.into())));
    let kind = if b.plated { PadKind::ThroughHole } else { PadKind::Mechanical };
    let mut size_of = copper;
    let mut margin = None;
    if is_bare && !b.plated && !is_slot {
        // The opening around it is all there is to such a pad.
        let open = mask.iter().map(|m| m.circle(b.at)).collect::<Vec<_>>();
        if let (Some(a), Some(c)) = (open[0], open[1])
            && a == c
            && a > b.hole.size
        {
            size_of = ecad_import::board::Stack::Same(Copper { shape: PadShape::Circle, size: pt(a, a), offset: Pt::default() });
            margin = Some(0);
        }
    }
    let pad = Pad {
        kind,
        angle: Angle(turn),
        hole: Some(PadHole { size, slot: is_slot }),
        net,
        copper: size_of,
        mask_margin: margin,
        pin_name: of.and_then(|o| o.tag.pin.as_deref()).unwrap_or("").to_owned(),
        ..Pad::smd(tag.as_ref().map_or("", |t| &*t.1), at, size, set_of)
    };
    pads.all.push((tag.map(|t| t.0), pad));
}

/// Pads without holes.
#[allow(clippy::too_many_arguments)]
fn flat(
    set: &Set,
    layers: &[Vec<Object>],
    stackup: &[Layer],
    nets: &Nets,
    points: &Grid<usize>,
    mask: &[Openings; 2],
    used: &mut [Vec<bool>],
    board: &mut Board,
    pads: &mut Pads,
) {
    let last = layers.len() - 1;
    for (l, side) in [(0, 0), (last, 1)] {
        // Round ends of lines, by their place and width.
        let mut ends: HashMap<(Pt, Nm), ()> = HashMap::new();
        for o in &layers[l] {
            if let What::Line(w, path) = &o.what {
                ends.insert((path.start, *w), ());
                path.steps.iter().for_each(|s| _ = ends.insert((s.to, *w), ()));
            }
        }
        for (i, o) in layers[l].iter().enumerate() {
            if used[l][i] {
                continue;
            }
            let net = nets.objects[l][i];
            match &o.what {
                What::Flash(at, stamp) => {
                    let is_open = !mask[side].grid.at(*at).is_empty();
                    let is_said = o.tag.pad.is_some() || function(o).contains("Pad") && !function(o).starts_with("ViaPad");
                    if !is_open && !is_said
                        && let Shape::Circle(d) = stamp.shape
                        && ends.contains_key(&(*at, d))
                    {
                        // It hides under the round end of a track.
                        used[l][i] = true;
                        continue;
                    }
                    used[l][i] = true;
                    let point = points.at(*at).into_iter().map(|p| &set.points[p.1]).find(|p| !p.has_hole && (p.layer == 0 || (p.layer == 1) == (l == 0)));
                    let tag = o.tag.pad.clone().or_else(|| point.and_then(|p| p.pad.clone()).map(|(a, b)| (a.into(), b.into())));
                    let turn = turn_of(&stamp.shape);
                    let layer = stackup[l];
                    let pad = Pad {
                        angle: Angle(turn),
                        net,
                        copper: ecad_import::board::Stack::Same(turned(&stamp.shape, turn, layer)),
                        pin_name: o.tag.pin.as_deref().unwrap_or("").to_owned(),
                        ..Pad::smd(tag.as_ref().map_or("", |t| &*t.1), *at, Pt::default(), LayerSet::of(&[layer]))
                    };
                    pads.all.push((tag.map(|t| t.0), pad));
                }
                What::Area(_) | What::Shape(_) if o.tag.pad.is_some() => {
                    let (part, number) = o.tag.pad.clone().expect("just looked");
                    used[l][i] = true;
                    let mut area = o.what.area();
                    area.simplify();
                    pads.all.extend(area.polygons.iter().map(|p| (Some(part.clone()), polygon_pad(p, stackup[l], &number, net))));
                }
                _ => {}
            }
        }
    }
    let _ = board;
}

impl Openings {
    fn new(set: &Set, role: Role, layer: Layer) -> Openings {
        let own: Vec<&Plot> = set.sheets.iter().filter(|s| s.role == Some(role)).map(|s| &s.plot).collect();
        let objects: Vec<Object> = own.iter().flat_map(|p| (*p).clone().flattened().objects).collect();
        Openings { layer, grid: flashes(&objects), used: vec![false; objects.len()], objects, exists: !own.is_empty() }
    }

    /// The size of a round opening at a place.
    fn circle(&self, at: Pt) -> Option<Nm> {
        self.grid.at(at).into_iter().find_map(|(_, i)| match &self.objects[i].what {
            What::Flash(_, s) => if let Shape::Circle(d) = s.shape { Some(d) } else { None },
            _ => None,
        })
    }

    /// How much larger the opening around a pad is.
    fn around(&self, at: Pt, copper: &Copper, turn: f64) -> Option<(usize, Nm)> {
        self.grid.at(at).into_iter().find_map(|(p, i)| {
            let What::Flash(_, stamp) = &self.objects[i].what else { return None };
            if p.distance(at) > 1_500.0 {
                return None;
            }
            let own = turned(&stamp.shape, turn, Layer::F_CU);
            // A mask with round corners around a rectangle grew by the radius.
            if let (PadShape::Rect, Shape::RoundRect(size, r, _)) = (&copper.shape, &stamp.shape) {
                let by = (own.size.x - copper.size.x) / 2;
                return ((by - r).abs() < 1_500 && (own.size.y - copper.size.y - 2 * by).abs() < 1_500 && size.x > 0).then_some((i, by));
            }
            Some((i, growth(copper, &own)?))
        })
    }
}

/// Finds which openings belong to pads and vias, and gives these their margins. What is left is
/// drawn.
fn margins(board: &mut Board, pads: &mut Pads, mask: &mut [Openings; 2], paste: &mut [Openings; 2]) {
    let mut found: Vec<(usize, Nm)> = Vec::new();
    let mut counts: HashMap<Nm, usize> = HashMap::new();
    let outer = [Layer::F_CU, Layer::B_CU];
    // Openings of both sides have to be the same, as a pad has one margin.
    for (n, (_, pad)) in pads.all.iter_mut().enumerate() {
        let mut margin: Option<Nm> = None;
        let through = pad.hole.is_some();
        for side in 0..2 {
            if !pad.layers.contains(outer[side]) && !(through && pad.kind == PadKind::Mechanical) {
                continue;
            }
            if !mask[side].exists {
                pad.layers.insert(mask[side].layer);
                continue;
            }
            let copper = pad.copper_on(outer[side]).unwrap_or(pad.copper.front()).clone();
            let is_fixed = pad.mask_margin;
            if let Some((i, by)) = mask[side].around(pad.position, &copper, pad.angle.0)
                && is_fixed.is_none_or(|m| (m - by).abs() < 2)
                && margin.is_none_or(|m| (m - by).abs() < 2)
            {
                mask[side].used[i] = true;
                margin = Some(by);
                pad.layers.insert(mask[side].layer);
            }
        }
        if let Some(m) = margin.filter(|_| pad.mask_margin.is_none()) {
            found.push((n, m));
            *counts.entry(m).or_default() += 1;
        }
        let mut margin: Option<Nm> = None;
        for side in 0..2 {
            if !pad.layers.contains(outer[side]) || !paste[side].exists {
                continue;
            }
            let copper = pad.copper_on(outer[side]).unwrap_or(pad.copper.front()).clone();
            if let Some((i, by)) = paste[side].around(pad.position, &copper, pad.angle.0)
                && margin.is_none_or(|m| (m - by).abs() < 2)
            {
                paste[side].used[i] = true;
                margin = Some(by);
                pad.layers.insert(paste[side].layer);
            }
        }
        pad.paste_margin = margin.filter(|m| *m != 0);
    }
    let mut of_vias: Vec<[Option<(usize, Nm)>; 2]> = Vec::new();
    for v in &board.vias {
        let own = |side: usize| {
            let ends = if side == 0 { v.top } else { v.bottom };
            if ends != outer[side] {
                return None;
            }
            let size = v.sizes.iter().find(|s| s.0 == outer[side]).map_or(v.size, |s| s.1);
            mask[side].around(v.position, &Copper { shape: PadShape::Circle, size: pt(size, size), offset: Pt::default() }, 0.0)
        };
        of_vias.push([own(0), own(1)]);
    }
    // Vias have no margin of their own.
    of_vias.iter().flatten().flatten().for_each(|(_, m)| *counts.entry(*m).or_default() += 2);
    let usual = counts.into_iter().max_by_key(|(m, count)| (*count, -m)).map_or(0, |c| c.0);
    board.mask_margin = usual;
    for (n, m) in found {
        pads.all[n].1.mask_margin = (m != usual).then_some(m);
    }
    for (v, own) in board.vias.iter_mut().zip(of_vias) {
        let mut open = [None; 2];
        for side in 0..2 {
            if let Some((i, _)) = own[side].filter(|o| o.1 == usual) {
                mask[side].used[i] = true;
                open[side] = Some(false);
            } else if !mask[side].exists {
                open[side] = None;
            }
        }
        v.tented = (open[0], open[1]);
    }
}

/// Puts the pads of a part together. All others lie on the board by themselves.
fn parts(set: &Set, board: &mut Board, pads: Pads) {
    let mut groups: BTreeMap<Arc<str>, Vec<Pad>> = BTreeMap::new();
    let mut count = 0;
    for (part, pad) in pads.all {
        match part {
            Some(part) => groups.entry(part).or_default().push(pad),
            None => {
                count += 1;
                let mut f = lone(pad, count);
                f.mounting = Mounting::Other;
                if f.pads[0].kind == PadKind::Mechanical {
                    f.name = "Hole".to_owned();
                }
                board.footprints.push(f);
            }
        }
    }
    for (name, pads) in groups {
        let facts = set.sheets.iter().filter_map(|s| s.plot.parts.get(&name)).max_by_key(|p| (p.at.is_some(), !p.value.is_empty()));
        let facts = facts.cloned().unwrap_or_default();
        let around = Rect::of(pads.iter().map(|p| p.position));
        let position = facts.at.unwrap_or_else(|| nets::between(around.min, around.max));
        let angle = Angle(facts.turn.unwrap_or(0.0));
        let back = facts.back.unwrap_or_else(|| pads.iter().all(|p| p.layers.contains(Layer::B_CU) && !p.layers.contains(Layer::F_CU)));
        let field = |n: &str, text: &str| Field { name: n.to_owned(), text: Text::hidden(text, back) };
        let mut fields = vec![field("Reference", &name), field("Value", &facts.value)];
        fields.extend([("Manufacturer", &facts.maker), ("MPN", &facts.order_number)].into_iter().filter(|f| !f.1.is_empty()).map(|f| field(f.0, f.1)));
        let mut f = Footprint {
            key: format!("part {name}"),
            name: if facts.package.is_empty() { name.to_string() } else { facts.package.clone() },
            position,
            angle,
            back,
            fields,
            mounting: Mounting::of(&pads),
            ..Footprint::default()
        };
        f.pads = pads
            .into_iter()
            .map(|mut p| {
                p.position = f.local(p.position);
                p.angle = Angle((p.angle.0 - angle.0).rem_euclid(360.0));
                p
            })
            .collect();
        board.footprints.push(f);
    }
}

/// Copper that is no pad. Says whether it was an area that can be poured again.
fn conductor(o: &Object, layer: Layer, net: Net, board: &mut Board) -> bool {
    match &o.what {
        What::Line(width, path) if *width > 0 => {
            for (start, mid, end) in path.pieces() {
                if start == end && mid.is_none() {
                    continue;
                }
                // Tracks have two ends.
                if start == end {
                    let d = Drawing::line(geometry(start, mid, end), *width, layer);
                    board.drawings.push(Drawing { net, ..d });
                    continue;
                }
                board.tracks.push(Track { start, mid, end, width: *width, layer, net, locked: false, mask_opening: None, group: None });
            }
            if path.pieces().all(|(a, mid, b)| a == b && mid.is_none()) {
                let dot = Geometry::Circle { center: path.start, radius: width / 2 };
                board.drawings.push(Drawing { net, ..Drawing::filled(dot, layer) });
            }
            false
        }
        What::Area(_) | What::Shape(_) => {
            let mut area = o.what.area();
            let is_plain = if let What::Area(path) = &o.what { path.ring().len() < 5 } else { false };
            if !is_plain {
                area.simplify();
            }
            let is_small = area.polygons.iter().all(|p| p.holes.is_empty()) && area.area() < SMALL;
            if is_small {
                draw(&o.what, layer, net, &mut board.drawings);
                return false;
            }
            for p in &area.polygons {
                let mut whole = PolySet::from(p.clone());
                whole.fracture();
                let fills = whole.polygons.into_iter().map(|p| (layer, p.outline)).collect();
                let zone = Zone { net, fills, connect: Connect::Solid, min_thickness: 100_000, islands: ecad_import::board::Islands::Keep, ..Zone::new(outline::chains(p), LayerSet::of(&[layer])) };
                board.zones.push(zone);
            }
            true
        }
        _ => {
            draw(&o.what, layer, net, &mut board.drawings);
            false
        }
    }
}

/// As drawings, whatever it is.
fn draw(what: &What, layer: Layer, net: Net, out: &mut Vec<Drawing>) {
    let own = |d: Drawing| Drawing { net, ..d };
    match what {
        // A pen without a width leaves nothing on the board, but people can see it.
        What::Line(width, _) if *width <= 0 && !layer.is_user() => {}
        What::Line(width, path) => {
            let width = &if *width > 0 { *width } else { 20_000 };
            let mut has_any = false;
            for (a, mid, b) in path.pieces().filter(|(a, mid, b)| a != b || mid.is_some()) {
                has_any = true;
                out.push(own(Drawing::line(geometry(a, mid, b), *width, layer)));
            }
            if !has_any {
                out.push(own(Drawing::filled(Geometry::Circle { center: path.start, radius: width / 2 }, layer)));
            }
        }
        What::Flash(at, stamp) => match &stamp.shape {
            Shape::Circle(d) => out.push(own(Drawing::filled(Geometry::Circle { center: *at, radius: d / 2 }, layer))),
            Shape::Rect(size, turn) => {
                let half = Vec2::new(f64::from(size.x) / 2.0, f64::from(size.y) / 2.0);
                let corner = |x: f64, y: f64| Vec2::new(x * half.x, y * half.y).rotated(Angle(*turn)).round() + *at;
                let ring = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
                out.push(own(Drawing::filled(Geometry::Polygon(Chain::from_points(ring)), layer)));
            }
            _ => {
                let mut area = stamp.area().clone();
                area.shift(*at);
                out.extend(area.polygons.iter().flat_map(|p| outline::solid(p, layer)).map(own));
            }
        },
        What::Area(path) => {
            let c = edge::open(path.chain());
            if c.points().len() > 2 {
                out.push(own(Drawing::filled(Geometry::Polygon(c), layer)));
            } else if let (Some((a, Some(mid), b)), 1) = (path.pieces().next(), path.steps.len()) {
                if a == b {
                    out.push(own(Drawing::filled(geometry(a, Some(mid), b), layer)));
                }
            } else if path.steps.len() > 1 && path.ring().len() > 2 {
                out.push(own(Drawing::filled(Geometry::Polygon(Chain::from_points(path.ring())), layer)));
            }
        }
        What::Shape(set) => out.extend(set.polygons.iter().flat_map(|p| outline::solid(p, layer)).map(own)),
    }
}

/// Silkscreen, and layers that are only for people.
fn others(set: &Set, edge: &Edge, board: &mut Board) {
    let mut free = 1;
    for (i, s) in set.sheets.iter().enumerate() {
        let side = |back: bool, f: Layer, b: Layer| if back { b } else { f };
        let layer = match s.role {
            Some(Role::Copper(_) | Role::Mask(_) | Role::Paste(_)) => continue,
            Some(Role::Silk(b)) => side(b, Layer::F_SILK, Layer::B_SILK),
            Some(Role::Glue(b)) => side(b, Layer::F_ADHES, Layer::B_ADHES),
            Some(Role::Assembly(b)) => side(b, Layer::F_FAB, Layer::B_FAB),
            _ => {
                let plain = |o: &Object| matches!(o.what, What::Line(..));
                // Its lines are on the edge already, or beside it.
                let is_taken = edge.sheet == Some(i);
                if is_taken && s.plot.objects.iter().all(plain) || s.plot.objects.is_empty() {
                    continue;
                }
                let layer = Layer::from_name(&format!("User.{free}")).unwrap_or(Layer::CMTS);
                if layer != Layer::CMTS {
                    let name = s.file.rsplit(['/', '\\']).next().unwrap_or(&s.file).to_owned();
                    board.layers.push(LayerDef { layer, name: Some(name), kind: LayerKind::User });
                    free += 1;
                }
                layer
            }
        };
        let plot = s.plot.clone().flattened();
        for o in &plot.objects {
            if edge.sheet == Some(i) && matches!(o.what, What::Line(..) | What::Area(_)) {
                continue;
            }
            draw(&o.what, layer, 0, &mut board.drawings);
        }
    }
}

fn tell(set: &Set, nets: &Nets, board: &Board, is_guess: bool, outline: Option<String>, poured: bool, report: &mut Report) {
    use Weight::{Changed, Info, Lost};
    let files = set.sheets.iter().filter_map(|s| {
        let file = &s.file;
        Some(match s.role? {
            Role::Copper(Level::Front) => say!("{file} is copper, front"),
            Role::Copper(Level::Back) => say!("{file} is copper, back"),
            Role::Copper(_) => say!("{file} is copper, inside"),
            Role::Mask(false) => say!("{file} is solder mask, front"),
            Role::Mask(true) => say!("{file} is solder mask, back"),
            Role::Paste(false) => say!("{file} is solder paste, front"),
            Role::Paste(true) => say!("{file} is solder paste, back"),
            Role::Silk(false) => say!("{file} is silkscreen, front"),
            Role::Silk(true) => say!("{file} is silkscreen, back"),
            _ => return None,
        })
    });
    files.for_each(|f| report.item(Info, word!("Which layer each file is"), f));
    for s in set.sheets.iter().filter(|s| s.role.is_none()) {
        report.item(Changed, word!("Nothing says what these files show, so each is on a layer of its own"), s.file.as_str());
    }
    for (kind, file) in &set.remarks {
        let (weight, text) = match kind {
            Remark::Broken => (Lost, word!("These files can't be read")),
            Remark::Odd => (Lost, word!("Something in these files is not understood")),
            Remark::Order => (Changed, word!("The names of the inner layers don't say their order, so it is a guess. Check it")),
            Remark::Form => (Changed, word!("The numbers in these drill files are not what they say, as the holes missed all pads. They are read so that they fit")),
            Remark::Moved => (Changed, word!("These files start at another place than the copper. They were moved to where the pads are")),
            Remark::Astray => (Lost, word!("The holes in these files don't fit to the pads")),
            Remark::Itself => (Info, word!("The board itself is among these files. Unpacked and opened, it has more to say than files for a factory")),
            Remark::Unknown => (Info, word!("These files are no part of a board")),
        };
        report.item(weight, text, file.clone());
    }
    for b in &set.bores {
        b.drills.faults.iter().for_each(|f| report.item(Lost, word!("Something in the drill files is not understood"), say!("{}: {f}", b.file)));
    }
    if set.bores.is_empty() {
        report.add(Lost, word!("There is no drill file, so the board has no holes and nothing joins its layers"));
    } else if set.bores.iter().flat_map(|b| &b.drills.holes).any(|h| h.plated.is_none()) {
        report.add(Info, word!("The drill files don't say which holes are plated. Holes in a larger pad are taken for plated ones"));
    }
    match outline {
        _ if is_guess => report.add(Changed, word!("No file has the outline of the board, so it is a rectangle around all copper")),
        Some(file) => report.item(Info, word!("Where the outline of the board is from"), file),
        None => {}
    }
    let has_parts = board.footprints.iter().any(|f| !f.board_only);
    if !has_parts {
        report.add(Lost, word!("The files don't know the parts, so each pad stands for itself"));
    }
    if nets.invented > 0 {
        let text = word!("The files don't name all nets. They were found by the copper that touches and have names such as N1");
        report.add(Changed, text);
    }
    for all in nets.touching.iter().take(50) {
        let all = all.iter().map(|n| Said::name(n.to_string())).reduce(|a, b| say!("{a} and {b}"));
        report.item(Lost, word!("The copper of these nets touches"), all.unwrap_or_default());
    }
    if poured {
        report.add(Info, word!("Copper areas are as in the files. Pouring them again changes them, as nobody knows the distances they were made with"));
    }
    report.add(Info, word!("Files for a factory have no schematic, and no rules for distances and widths"));
}
