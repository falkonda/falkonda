//! Compares two versions of a board by what the factory would print: files with files, or files
//! with a board of ours.

use crate::drill::Hole;
use crate::model::{Motion, What};
use crate::names::{Level, Role};
use crate::set::{self, Grid, Set, middle};
use ecad_board::Board;
use ecad_fab::{ExcellonOptions, GerberOptions, Job, Stamp};
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_import::board::Layer;
use ecad_poly::{Corners, PolySet};
use rayon::prelude::*;

/// What is narrower than this comes from rounding.
pub const FINE: Nm = 5_000;

/// A layer of which the two versions show different things.
#[derive(Clone, Debug)]
pub struct Difference {
    /// `None` for the holes.
    pub layer: Option<Layer>,
    pub name: String,
    /// What only one of them has: the first, and the second.
    pub only: [PolySet; 2],
    /// One of them does not have the layer at all.
    pub missing: [bool; 2],
}

impl Difference {
    pub fn is_none(&self) -> bool {
        self.only.iter().all(PolySet::is_empty) && self.missing == [false; 2]
    }

    /// The places where they differ, those near each other as one.
    pub fn places(&self) -> Vec<Rect> {
        let mut out: Vec<Rect> = Vec::new();
        for p in self.only.iter().flat_map(|o| &o.polygons) {
            let mut own = Rect::of(p.outline.iter().copied()).grown(250_000);
            // One can join several.
            while let Some(i) = out.iter().position(|o| o.touches(&own)) {
                own = own.union(out.swap_remove(i));
            }
            out.push(own);
        }
        out.iter_mut().for_each(|r| *r = Rect { min: r.min + pt(250_000, 250_000), max: r.max - pt(250_000, 250_000) });
        out.sort_by_key(|r| (r.min.y, r.min.x));
        out
    }
}

/// The files that would be made of a board, read again.
pub fn of_board(board: &Board, name: &str) -> Set {
    let stamp = Stamp::at(0);
    let job = Job { board, name, stamp: &stamp };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let origin = ecad_fab::origin(board);
    let options = GerberOptions { origin, ..GerberOptions::to_make() };
    let drills = ExcellonOptions { origin, ..ExcellonOptions::default() };
    let texts = ecad_fab::gerbers(&job, &options).into_iter().chain(ecad_fab::excellon(&job, &drills));
    files.extend(texts.map(|f| (f.name, f.text.into_bytes())));
    set::read(name, &files).into_iter().next().unwrap_or_default()
}

/// The copper layers in order, then all others that a factory needs.
fn layers(set: &Set, drilled: &PolySet) -> Vec<(Layer, PolySet)> {
    let mut depth = 0;
    let mut before = None;
    let mut out: Vec<(Layer, Vec<usize>)> = Vec::new();
    for (i, s) in set.sheets.iter().enumerate() {
        let side = |b: bool, f: Layer, back: Layer| if b { back } else { f };
        let layer = match s.role {
            Some(Role::Copper(Level::Front)) => Layer::F_CU,
            Some(Role::Copper(Level::Back)) => Layer::B_CU,
            Some(Role::Copper(own)) => {
                // Two files with one number are one layer.
                if own == Level::Somewhere || before != Some(own) {
                    depth += 1;
                }
                before = Some(own);
                let Some(l) = Layer::inner(depth) else { continue };
                l
            }
            Some(Role::Mask(b)) => side(b, Layer::F_MASK, Layer::B_MASK),
            Some(Role::Paste(b)) => side(b, Layer::F_PASTE, Layer::B_PASTE),
            Some(Role::Silk(b)) => side(b, Layer::F_SILK, Layer::B_SILK),
            _ => continue,
        };
        match out.iter_mut().find(|o| o.0 == layer) {
            Some(o) => o.1.push(i),
            None => out.push((layer, vec![i])),
        }
    }
    let picture = |(layer, own): (Layer, Vec<usize>)| {
        let mut all = PolySet::new();
        own.iter().for_each(|i| all.append(set.sheets[*i].plot.picture()));
        if own.len() > 1 {
            all.simplify();
        }
        if layer.is_copper() && !drilled.is_empty() {
            all.subtract(drilled);
        }
        (layer, all)
    };
    out.into_par_iter().map(picture).collect()
}

fn holes(set: &Set) -> Vec<&Hole> {
    set.bores.iter().flat_map(|b| &b.drills.holes).filter(|h| h.size > 0).collect()
}

fn hole_area(h: &Hole) -> PolySet {
    let path = h.way.clone().unwrap_or(crate::model::Path { start: h.at, steps: Vec::new() });
    What::Line(h.size, path).area()
}

/// `a` without `b`, but nothing narrower than `fine`.
fn left(a: &PolySet, b: &PolySet, fine: Nm) -> PolySet {
    let mut out = a.clone();
    if b.is_empty() {
        return out;
    }
    out.subtract(b);
    if out.is_empty() {
        return out;
    }
    let mut core = out.clone();
    core.inflate(-fine / 2, Corners::AllowAcute, 1_000);
    out.polygons.retain(|p| {
        let around = Rect::of(p.outline.iter().copied());
        core.polygons.iter().any(|c| c.outline.first().is_some_and(|q| around.contains(*q)) && c.outline.iter().any(|q| p.contains(*q)))
    });
    out
}

/// How the second has to be moved to lie on the first.
pub fn offset(a: &Set, b: &Set) -> Pt {
    let own = |s: &Set| -> Vec<Pt> {
        let outer = s.copper().filter(|s| matches!(s.role, Some(Role::Copper(Level::Front | Level::Back))));
        outer.flat_map(|s| &s.plot.objects).filter_map(|o| if let What::Flash(at, _) = &o.what { Some(*at) } else { None }).collect()
    };
    let (p, q) = (own(a), own(b));
    if p.is_empty() || q.is_empty() {
        return Pt::default();
    }
    let grid = Grid::new(p.iter().map(|p| (*p, ())));
    let hits = |by: Pt| q.iter().filter(|q| !grid.at(**q + by).is_empty()).count();
    let least = |all: &[Pt]| Rect::of(all.iter().copied());
    let (r, s) = (least(&p), least(&q));
    let mut best = (hits(Pt::default()), Pt::default());
    for by in [r.min - s.min, r.max - s.max] {
        let count = hits(by);
        if count > best.0 + q.len() / 10 {
            best = (count, by);
        }
    }
    if best.0 * 2 < q.len()
        && let Some(by) = set::shift(&p, &q)
        && hits(by) > best.0
    {
        return by;
    }
    best.1
}

/// Every layer that one of them has, also if nothing differs.
pub fn compare(a: &Set, b: &Set, fine: Nm) -> Vec<Difference> {
    let by = offset(a, b);
    // Copper that is drilled away in one of them makes no difference.
    let mut drilled = PolySet::new();
    holes(b).into_iter().for_each(|h| drilled.append(hole_area(h)));
    drilled.shift(by);
    holes(a).into_iter().for_each(|h| drilled.append(hole_area(h)));
    drilled.simplify();
    let first = layers(a, &drilled);
    drilled.shift(-by);
    let mut second = layers(b, &drilled);
    second.iter_mut().for_each(|l| l.1.shift(by));
    let mut all: Vec<Layer> = first.iter().chain(&second).map(|l| l.0).collect();
    all.sort_by_key(|l| (!l.is_copper(), l.copper_depth(), l.index()));
    all.dedup();
    let nothing = PolySet::new();
    let mut out: Vec<Difference> = all
        .into_par_iter()
        .map(|layer| {
            let find = |of: &[(Layer, PolySet)]| of.iter().position(|l| l.0 == layer);
            let (p, q) = (find(&first), find(&second));
            let missing = [p.is_none(), q.is_none()];
            let (p, q) = (p.map_or(&nothing, |i| &first[i].1), q.map_or(&nothing, |i| &second[i].1));
            let only = if missing == [false; 2] { [left(p, q, fine), left(q, p, fine)] } else { [p.clone(), q.clone()] };
            // An empty file is as good as none.
            let missing = if p.is_empty() && q.is_empty() { [false; 2] } else { missing };
            Difference { layer: Some(layer), name: layer.name(), only, missing }
        })
        .collect();
    // Holes count one by one, as their edges say little.
    let (p, q) = (holes(a), holes(b));
    let grids = [Grid::new(p.iter().map(|h| (middle(h), *h))), Grid::new(q.iter().map(|h| (middle(h) + by, *h)))];
    let same = |a: &Hole, b: &Hole| {
        let size = |h: &Hole| hole_area(h).bounds().size();
        (a.size - b.size).abs() <= fine.max(10_000) && (size(a).0 - size(b).0).abs() <= 60_000 && (size(a).1 - size(b).1).abs() <= 60_000
    };
    let mut only = [PolySet::new(), PolySet::new()];
    for h in &p {
        if !grids[1].at(middle(h)).iter().any(|o| same(h, o.1)) {
            only[0].append(hole_area(h));
        }
    }
    for h in &q {
        if !grids[0].at(middle(h) + by).iter().any(|o| same(h, o.1)) {
            let way = h.way.as_ref().map(|w| w.moved(&Motion::default(), by));
            only[1].append(hole_area(&Hole { at: h.at + by, way, ..(*h).clone() }));
        }
    }
    let missing = [p.is_empty() && !q.is_empty(), q.is_empty() && !p.is_empty()];
    if !p.is_empty() || !q.is_empty() {
        out.push(Difference { layer: None, name: "Holes".to_owned(), only, missing });
    }
    out
}
