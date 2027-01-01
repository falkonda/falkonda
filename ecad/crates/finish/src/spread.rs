//! Copper that carries the heat of lights away. An LED gives its heat to its two pads, and a thin track takes nearly
//! nothing of it along. So the nets of the string share the front among them: each place belongs to the pad or
//! track that is nearest to it.

use crate::doubts::CURVES;
use crate::ground::zone_with;
use ecad_board::{Board, EditError, Layer, NetId};
use ecad_lamp::Bands;
use ecad_geom::{MM, Nm, Vec2, pt};
use ecad_poly::{Corners, PolySet, Ring};
use ecad_roles::{Kind, NetKind, Roles};
use ecad_shape::closed::board_area;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};

/// The name of such an area. Those with it are ours, and are made anew.
pub use ecad_arrange::spreading::HEAT;
/// Copper is looked at in steps of this, and each area reaches so far from its own at most.
const STEP: f64 = 0.25;
const REACH: f64 = 25.0;
/// Between two areas. Wide enough for thick copper, too.
const GAP: Nm = 400_000;
/// So far from the middle of its tracks a net reaches between the drivers, in millimetres.
const WIDE: f64 = 1.3;
/// Bends between the drivers are filled up to this radius.
const EVEN: Nm = 700_000;
/// Two pieces of one area that are so near to each other become one.
const SEAM: Nm = 20_000;
/// Smaller pieces do nothing, in square millimetres.
const LEAST: f64 = 4.0;

struct Site {
    at: Vec2,
    net: NetId,
}

fn mm(p: ecad_geom::Pt) -> Vec2 {
    p.vec().scaled(1.0 / f64::from(MM))
}

/// The middles of the two pads of a light, with their nets.
fn ends(f: &ecad_board::Footprint) -> Option<((Vec2, NetId), (Vec2, NetId))> {
    let at = |p: &ecad_board::Pad| (mm(ecad_shape::item::pad_center(p, p.stack.on(Layer::F_CU))), p.net);
    match &f.pads[..] {
        [a, b] if a.net != b.net => Some((at(a), at(b))),
        _ => None,
    }
}

/// All copper on the front that shares it, as points with their nets. Short nets between a driver and its resistor get
/// no more than their tracks.
fn sites(board: &Board, lights: &HashSet<usize>, shares: &dyn Fn(NetId) -> bool) -> Vec<Site> {
    let mut out = Vec::new();
    let mut along = |a: Vec2, b: Vec2, net: NetId| {
        // Bare holes and pads without a net own nothing. Areas keep their distance to them anyway.
        if net == NetId::NONE || !shares(net) {
            return;
        }
        let count = ((b - a).length() / STEP).ceil().max(1.0) as usize;
        out.extend((0..=count).map(|i| Site { at: a + (b - a).scaled(i as f64 / count as f64), net }));
    };
    for t in board.tracks.iter().filter(|t| t.layer == Layer::F_CU) {
        match t.mid {
            Some(mid) => {
                let points = ecad_geom::Arc { start: t.start, mid, end: t.end }.points(2_000.0);
                points.windows(2).for_each(|w| along(mm(w[0]), mm(w[1]), t.net));
            }
            None => along(mm(t.start), mm(t.end), t.net),
        }
    }
    for (i, f) in board.footprints.iter().enumerate().filter(|f| lights.contains(&f.0)) {
        // Only the line from one pad to the other counts, cut in its middle. So the gap runs straight through between the
        // pads, whichever of them is the larger one, and the next ring or row sees one even line of lights.
        let Some((a, b)) = ends(f) else { continue };
        let middle = ecad_lamp::between(board, i).unwrap_or((a.0 + b.0).scaled(0.5));
        for (at, net) in [a, b] {
            let d = at - middle;
            along(middle + d.scaled((0.3 / d.length()).min(1.0)), at, net);
        }
    }
    for p in board.footprints.iter().enumerate().filter(|(i, f)| !lights.contains(i) || ends(f).is_none()).flat_map(|f| &f.1.pads).filter(|p| p.layers.contains(Layer::F_CU)) {
        let copper = p.stack.on(Layer::F_CU);
        let (middle, [x, y]) = (mm(ecad_shape::item::pad_center(p, copper)), [mm(copper.size).x, mm(copper.size).y]);
        let arm = |x: f64, y: f64| ecad_poly::angle::turned(Vec2::new(x / 2.0, y / 2.0), p.angle.0);
        // A cross says enough about where a pad ends.
        along(middle - arm(x, 0.0), middle + arm(x, 0.0), p.net);
        along(middle - arm(0.0, y), middle + arm(0.0, y), p.net);
    }
    board.vias.iter().for_each(|v| along(mm(v.position), mm(v.position), v.net));
    out
}

/// A circle, as a ring that goes the same way around as the cells.
fn disc(at: Vec2, radius: f64) -> Ring {
    (0..48).map(|k| {
        let a = f64::from(k) / 48.0 * std::f64::consts::TAU;
        (at + Vec2::new(a.cos(), a.sin()).scaled(radius)).scaled(f64::from(MM)).round()
    }).collect()
}

fn discs(at: impl Iterator<Item = Vec2>, radius: f64) -> PolySet {
    let mut out = PolySet::new();
    at.for_each(|p| out.push(disc(p, radius)));
    out.simplify();
    out
}

/// Takes the corners out of the areas between the drivers, and gives what ground can't reach to who is beside it.
fn settle_core(pieces: &mut [(NetId, PolySet, PolySet)], core: &PolySet, ground: &[Vec2]) {
    let keep = discs(ground.iter().copied(), 0.5);
    for i in 0..pieces.len() {
        let mut own = pieces[i].2.clone();
        if own.is_empty() {
            continue;
        }
        own.inflate(EVEN, Corners::RoundAll, 5_000);
        own.inflate(-EVEN, Corners::RoundAll, 5_000);
        own.subtract(&keep);
        (0..pieces.len()).filter(|k| *k != i).for_each(|k| own.subtract(&pieces[k].2));
        own.append(std::mem::take(&mut pieces[i].2));
        own.simplify();
        own.intersect(core);
        pieces[i].2 = own;
    }
    let mut rest = core.clone();
    pieces.iter().for_each(|p| rest.subtract(&p.2));
    // Ground needs some width to get anywhere.
    let mut open = rest.clone();
    open.inflate(-GAP, Corners::RoundAll, 5_000);
    open.inflate(GAP, Corners::RoundAll, 5_000);
    let has_ground = |p: &ecad_poly::Polygon| {
        let own = PolySet { polygons: vec![p.clone()] };
        ground.iter().any(|g| own.contains(g.scaled(f64::from(MM)).round()))
    };
    for p in open.polygons.iter().filter(|p| !has_ground(p)) {
        let own = PolySet { polygons: vec![p.clone()] };
        let mut near = own.clone();
        near.inflate(50_000, Corners::RoundAll, 5_000);
        let border = |piece: &(NetId, PolySet, PolySet)| {
            let mut all = piece.1.clone();
            all.append(piece.2.clone());
            all.simplify();
            all.intersect(&near);
            all.area().abs()
        };
        let best = (0..pieces.len()).map(|i| (i, border(&pieces[i]))).max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = best.filter(|b| b.1 > 0.0) {
            pieces[i].2.append(own);
            pieces[i].2.simplify();
        }
    }
}

/// What of a box around a point is nearer to it than to any of the others, which come with the nearest first.
fn cell(own: Vec2, others: &[(f64, Vec2)]) -> Vec<Vec2> {
    let corner = |x: f64, y: f64| own + Vec2::new(x * REACH, y * REACH);
    let mut shape = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
    let mut far = 2.0f64.sqrt() * REACH;
    for &(away, other) in others {
        if away > 2.0 * far || shape.is_empty() {
            break;
        }
        let (middle, way) = ((own + other).scaled(0.5), other - own);
        let side = |p: Vec2| (p - middle).dot(way);
        let mut next = Vec::with_capacity(shape.len() + 1);
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let (u, v) = (side(a), side(b));
            if u <= 0.0 {
                next.push(a);
            }
            if (u < 0.0 && v > 0.0) || (u > 0.0 && v < 0.0) {
                next.push(a + (b - a).scaled(u / (u - v)));
            }
        }
        shape = next;
        far = shape.iter().map(|p| (*p - own).length()).fold(0.0, f64::max);
    }
    shape
}

/// Gives all lights that are spread in a pattern such areas, in place of those that were there. They still have to be
/// filled. Says how many there are.
pub fn add_heat_areas(board: &mut Board, roles: &Roles) -> Result<usize, EditError> {
    let old: Vec<_> = board.zones.iter().filter(|z| z.name == HEAT).map(|z| z.node).collect();
    let groups = ecad_pattern::groups(board, roles, &|_| false);
    let lights = groups.iter().flat_map(|g| g.parts.iter().copied());
    let lights: HashSet<usize> = lights.filter(|&i| roles.parts[i].kind == Kind::Led && board.footprints[i].side == Layer::F_CU).collect();
    let nets: HashSet<NetId> = lights.iter().flat_map(|&i| board.footprints[i].pads.iter().map(|p| p.net)).collect();
    let area = board_area(board, CURVES).area;
    let mut found: Vec<(f64, NetId, PolySet)> = Vec::new();
    if !area.is_empty() {
        let sites = sites(board, &lights, &|n| nets.contains(&n) || matches!(roles.kind(n), NetKind::Ground | NetKind::Supply));
        // With ground between the drivers, others get no more there than a wide track, in even bends. Ground cools the drivers best.
        let has_ground = ecad_board::is_on_metal(&board.doc);
        let mut own: BTreeMap<u32, Vec<&Site>> = BTreeMap::new();
        for s in sites.iter().filter(|s| nets.contains(&s.net) && roles.kind(s.net) != NetKind::Ground) {
            own.entry(s.net.0).or_default().push(s);
        }
        // Rings and rows are cut straight. What is left, such as the middle with the drivers, is shared out by what is nearest.
        let bands = groups.iter().filter(|g| g.parts.iter().all(|i| lights.contains(i))).max_by_key(|g| g.parts.len()).and_then(|g| Bands::of(board, g, &area));
        let shared = bands.map(|b| b.share(&sites.iter().map(|s| (s.at, s.net.0)).collect::<Vec<_>>()));
        let cells = own.par_iter().map(|(&net, own)| {
            let cells = own.par_iter().filter_map(|s| {
                let others = sites.iter().filter(|o| o.net != s.net).map(|o| ((o.at - s.at).length(), o.at));
                let mut others: Vec<(f64, Vec2)> = others.filter(|o| o.0 < 3.0 * REACH && o.0 > 1e-6).collect();
                others.sort_by(|a, b| a.0.total_cmp(&b.0));
                let ring = cell(s.at, &others).into_iter().map(|p| p.scaled(f64::from(MM)).round());
                let ring: Vec<_> = ring.map(|p| pt(p.x, p.y)).collect();
                (ring.len() > 2).then_some(ring)
            });
            let mut all = PolySet::new();
            cells.collect::<Vec<Ring>>().into_iter().for_each(|r| all.push(r));
            all.simplify();
            let mut core = PolySet::new();
            if let Some(shared) = &shared {
                core = all.clone();
                core.intersect(&shared.core);
                if has_ground {
                    core.intersect(&discs(own.iter().map(|s| s.at), WIDE));
                }
                all.intersect(&shared.left);
                shared.areas.iter().filter(|a| a.0 == net).for_each(|a| all.push(a.1.clone()));
            }
            (NetId(net), all, core)
        });
        let mut pieces: Vec<(NetId, PolySet, PolySet)> = cells.collect();
        if let Some(shared) = shared.filter(|_| has_ground) {
            let ground: Vec<Vec2> = sites.iter().filter(|s| roles.kind(s.net) == NetKind::Ground).map(|s| s.at).collect();
            settle_core(&mut pieces, &shared.core, &ground);
        }
        let done = pieces.into_par_iter().map(|(net, mut all, core)| {
            all.append(core);
            all.simplify();
            // Neighbours that were cut in other steps touch each other nearly everywhere, and nearly is not enough.
            all.inflate(SEAM, Corners::RoundAll, 5_000);
            all.inflate(-SEAM, Corners::RoundAll, 5_000);
            all.intersect(&area);
            // Steps of the points leave small teeth, which this takes off as well.
            all.inflate(-GAP / 2 - 100_000, Corners::RoundAll, 5_000);
            all.inflate(100_000, Corners::RoundAll, 5_000);
            (all.area().abs() / f64::from(MM).powi(2), net, all)
        });
        found = done.collect();
    }
    // Where one lies within another, the smaller one goes first.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let first = board.zones.iter().filter(|z| z.layers.contains(Layer::F_CU) && z.name != HEAT).map(|z| z.priority).max().map_or(0, |p| p + 1);
    let names = board.nets.clone();
    let rings: Vec<_> = found.iter().flat_map(|(_, net, all)| all.polygons.iter().map(move |p| (*net, p)))
        .filter(|(_, p)| ecad_poly::ring_area(&p.outline).abs() > LEAST * f64::from(MM).powi(2))
        .map(|(net, p)| (net, ecad_poly::simplify_ring(&p.outline, 8_000)))
        .collect();
    if rings.is_empty() && old.is_empty() {
        return Ok(0);
    }
    board.edit("Copper for the heat of the lights", |e| {
        e.delete(&old)?;
        for (rank, (net, ring)) in (first..).zip(&rings) {
            let node = e.add(&zone_with(Layer::F_CU, ring, rank, f64::from(GAP) / f64::from(MM), HEAT, true))?;
            e.set_net(node, &names[net.0 as usize])?;
        }
        Ok(())
    })?;
    Ok(rings.len())
}
