//! Finds the outline of the board in the layers that could have it.

use crate::model::{Plot, What, geometry};
use crate::names::Role;
use crate::set::{Set, Sheet};
use ecad_geom::{Chain, Geometry, Nm, Pt, Rect, pt};
use ecad_import::board::{Board, Drawing, Layer};
use ecad_import::{EdgeRepair, outline};
use ecad_poly::{PolySet, Polygon, Ring};
use std::collections::HashMap;

/// More lines than this are a drawing and no outline.
const MOST: usize = 6_000;

#[derive(Default)]
pub struct Edge {
    /// On the edge, and what else was on that layer.
    pub drawings: Vec<Drawing>,
    pub area: PolySet,
    /// The place of its sheet in the set.
    pub sheet: Option<usize>,
    pub repair: EdgeRepair,
    /// There was none, so it is a rectangle around everything.
    pub is_guess: bool,
}

/// All lines of a plot on a layer.
pub fn lines(plot: &Plot, layer: Layer) -> Vec<Drawing> {
    let mut out = Vec::new();
    for o in plot.objects.iter().filter(|o| o.dark) {
        match &o.what {
            What::Line(w, path) => out.extend(
                path.pieces().filter(|(a, mid, b)| a != b || mid.is_some()).map(|(a, mid, b)| Drawing::line(geometry(a, mid, b), *w, layer)),
            ),
            What::Area(path) => out.push(Drawing::line(Geometry::Polygon(open(path.chain())), 0, layer)),
            _ => {}
        }
    }
    out
}

/// Without the first corner again at the end.
pub fn open(c: Chain) -> Chain {
    let n = c.points().len();
    if n < 2 || c.points()[0] != c.points()[n - 1] {
        return c;
    }
    let mut out = Chain::from_points(vec![c.points()[0]]);
    let arc = |i: usize| c.arcs().iter().find(|a| a.0 as usize == i).map(|a| a.1);
    // An arc that closes it keeps the corner, as it has to end somewhere.
    let last = if arc(n - 2).is_some() { n } else { n - 1 };
    for i in 1..last {
        match arc(i - 1) {
            Some(mid) => out.push_arc(ecad_geom::Arc { start: c.points()[i - 1], mid, end: c.points()[i] }),
            None => out.push(c.points()[i]),
        }
    }
    out
}

/// Closed ways, each with the drawings it is made of.
fn loops(all: &[Drawing]) -> Vec<(Ring, Vec<usize>)> {
    let mut out: Vec<(Ring, Vec<usize>)> = Vec::new();
    let mut ends: HashMap<Pt, Vec<usize>> = HashMap::new();
    let end = |g: &Geometry| match g {
        Geometry::Line(a, b) => Some((*a, *b)),
        Geometry::Arc(a) => Some((a.start, a.end)),
        _ => None,
    };
    for (i, d) in all.iter().enumerate() {
        match end(&d.geometry) {
            Some((a, b)) => [a, b].into_iter().for_each(|p| ends.entry(p).or_default().push(i)),
            None => {
                let area = outline::filled(&d.geometry);
                out.extend(area.polygons.into_iter().map(|p| (p.outline, vec![i])));
            }
        }
    }
    let mut used = vec![false; all.len()];
    for i in 0..all.len() {
        let Some((start, mut at)) = end(&all[i].geometry).filter(|_| !used[i]) else { continue };
        used[i] = true;
        let mut ring: Ring = vec![start];
        let mut own = vec![i];
        let add = |ring: &mut Ring, i: usize, from: Pt| {
            if let Geometry::Arc(a) = &all[i].geometry {
                let mut points = a.points(crate::model::ERROR);
                if from == a.end {
                    points.reverse();
                }
                let inner = points.len().saturating_sub(1);
                ring.extend(points.into_iter().take(inner).skip(1));
            }
        };
        add(&mut ring, i, start);
        while at != start {
            ring.push(at);
            let Some(next) = ends.get(&at).into_iter().flatten().copied().find(|n| !used[*n]) else { break };
            used[next] = true;
            own.push(next);
            add(&mut ring, next, at);
            let (a, b) = end(&all[next].geometry).expect("only lines and arcs have ends");
            at = if a == at { b } else { a };
        }
        if at == start && ring.len() > 2 {
            out.push((ring, own));
        }
    }
    out
}

/// What closed ways enclose, with those inside of others as holes.
fn area(loops: &[&Ring]) -> PolySet {
    let mut sets: Vec<PolySet> = loops.iter().map(|r| PolySet::from(Polygon::new((*r).clone()))).collect();
    sets.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let mut out = PolySet::new();
    for s in sets {
        out.xor(&s);
    }
    out
}

fn wide(r: Rect) -> f64 {
    let (w, h) = r.size();
    w as f64 * h as f64
}

fn common(a: Rect, b: Rect) -> f64 {
    let r = Rect { min: pt(a.min.x.max(b.min.x), a.min.y.max(b.min.y)), max: pt(a.max.x.min(b.max.x), a.max.y.min(b.max.y)) };
    if r.min.x >= r.max.x || r.min.y >= r.max.y { 0.0 } else { wide(r) }
}

/// Takes one sheet for the outline. The number says how much of the copper is in it.
fn take(sheet: &Sheet, copper: Rect) -> Option<(f64, Edge)> {
    let all = lines(&sheet.plot, Layer::EDGE);
    if all.is_empty() || all.len() > MOST {
        return None;
    }
    let mut board = Board { drawings: all, ..Board::default() };
    let repair = board.repair_edge();
    let on_edge = |d: &Drawing| d.layers.contains(Layer::EDGE);
    let (mut edge, mut rest): (Vec<Drawing>, Vec<Drawing>) = board.drawings.into_iter().partition(on_edge);
    let found = loops(&edge);
    // Drawings have a frame around the board. The smallest that holds all of the copper is it.
    let holds = |r: &Ring| common(Rect::of(r.iter().copied()), copper) > 0.97 * wide(copper);
    let of_board = found.iter().filter(|(r, _)| holds(r)).min_by(|a, b| wide(Rect::of(a.0.iter().copied())).total_cmp(&wide(Rect::of(b.0.iter().copied()))));
    if let Some((ring, _)) = of_board {
        let around = Rect::of(ring.iter().copied()).grown(1_000);
        let is_in = |d: &Drawing| {
            let b = ecad_import::geometry_bounds(&d.geometry);
            around.contains(b.min) && around.contains(b.max)
        };
        let (own, outside): (Vec<Drawing>, Vec<Drawing>) = edge.into_iter().partition(is_in);
        edge = own;
        rest.extend(outside.into_iter().map(|d| Drawing { layers: ecad_import::board::LayerSet::of(&[Layer::DWGS]), ..d }));
    }
    let found = loops(&edge);
    let area = area(&found.iter().map(|(r, _)| r).collect::<Vec<_>>());
    let share = if area.is_empty() { 0.0 } else { common(area.bounds(), copper) / wide(copper).max(1.0) };
    // The line has a middle, and its width says nothing.
    edge.iter_mut().for_each(|d| d.width = d.width.clamp(10_000, 150_000));
    edge.extend(rest);
    Some((share, Edge { drawings: edge, area, sheet: None, repair, is_guess: false }))
}

pub fn find(set: &Set, holes: Option<Rect>) -> Edge {
    let copper = set.copper().filter_map(|s| s.plot.bounds()).chain(holes).reduce(Rect::union);
    let all = set.sheets.iter().filter_map(|s| s.plot.bounds()).reduce(Rect::union);
    let Some(copper) = copper.or(all) else { return Edge::default() };
    let rank = |s: &Sheet| match s.role {
        Some(Role::Outline) => Some(0),
        Some(Role::Mechanical(n)) => Some(n),
        None => Some(1_000),
        Some(Role::Assembly(_) | Role::Drawing) => Some(2_000),
        _ => None,
    };
    let mut order: Vec<(u32, usize)> = set.sheets.iter().enumerate().filter_map(|(i, s)| Some((rank(s)?, i))).collect();
    order.sort_unstable();
    let mut best: Option<(f64, Edge)> = None;
    for (rank, i) in order {
        let Some((share, edge)) = take(&set.sheets[i], copper) else { continue };
        // What is called an outline is one, also if some copper lies outside.
        let needed = if rank == 0 { 0.5 } else { 0.97 };
        let edge = Edge { sheet: Some(i), ..edge };
        if share > needed {
            return edge;
        }
        if rank == 0 && best.as_ref().is_none_or(|b| share > b.0) {
            best = Some((share, edge));
        }
    }
    if let Some((_, edge)) = best.filter(|b| b.0 > 0.0) {
        return edge;
    }
    let around = copper.grown(500_000);
    let (a, b) = (around.min, around.max);
    let corners = vec![a, pt(b.x, a.y), b, pt(a.x, b.y)];
    let line = |i: usize| Drawing::line(Geometry::Line(corners[i], corners[(i + 1) % 4]), 100_000, Layer::EDGE);
    Edge {
        drawings: (0..4).map(line).collect(),
        area: PolySet::from(Polygon::new(corners.clone())),
        is_guess: true,
        ..Edge::default()
    }
}

/// The way of a tool that takes the board away, as lines on its edge.
pub fn milled(way: &crate::model::Path, size: Nm) -> Vec<Drawing> {
    let mut area = What::Line(size, way.clone()).area();
    area.simplify();
    let ring = |r: &Ring| Drawing::line(Geometry::Polygon(Chain::from_points(r.clone())), 50_000, Layer::EDGE);
    area.rings().map(ring).collect()
}
