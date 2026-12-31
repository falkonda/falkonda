//! Copper that carries the heat of lights away. An LED gives its heat to its two pads, and a thin track takes nearly
//! nothing of it along. So the nets of the string share the front among them: each place belongs to the pad or
//! track that is nearest to it.

use crate::doubts::CURVES;
use crate::ground::zone_with;
use ecad_board::{Board, EditError, Layer, NetId};
use ecad_geom::{MM, Nm, Vec2, pt};
use ecad_poly::{Corners, PolySet, Ring};
use ecad_roles::{Kind, NetKind, Roles};
use ecad_shape::closed::board_area;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};

/// The name of such an area. Those with it are ours, and are made anew.
pub use ecad_arrange::spreading::HEAT;
/// Copper is looked at in steps of this, and each area reaches so far from its own at most.
const STEP: f64 = 0.5;
const REACH: f64 = 25.0;
/// Between two areas. Wide enough for thick copper, too.
const GAP: Nm = 250_000;
/// Smaller pieces do nothing, in square millimetres.
const LEAST: f64 = 4.0;

struct Site {
    at: Vec2,
    net: NetId,
}

fn mm(p: ecad_geom::Pt) -> Vec2 {
    p.vec().scaled(1.0 / f64::from(MM))
}

/// All copper on the front as points with their nets.
fn sites(board: &Board) -> Vec<Site> {
    let mut out = Vec::new();
    let mut along = |a: Vec2, b: Vec2, net: NetId| {
        // Bare holes and pads without a net own nothing. Areas keep their distance to them anyway.
        if net == NetId::NONE {
            return;
        }
        let count = ((b - a).length() / STEP).ceil().max(1.0) as usize;
        out.extend((0..=count).map(|i| Site { at: a + (b - a).scaled(i as f64 / count as f64), net }));
    };
    for t in board.tracks.iter().filter(|t| t.layer == Layer::F_CU) {
        along(mm(t.start), mm(t.end), t.net);
    }
    for p in board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.layers.contains(Layer::F_CU)) {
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
    let lights = ecad_pattern::groups(board, roles, &|_| false).into_iter().flat_map(|g| g.parts);
    let lights = lights.filter(|&i| roles.parts[i].kind == Kind::Led && board.footprints[i].side == Layer::F_CU);
    let nets: HashSet<NetId> = lights.flat_map(|i| board.footprints[i].pads.iter().map(|p| p.net)).collect();
    let area = board_area(board, CURVES).area;
    let mut found: Vec<(f64, NetId, PolySet)> = Vec::new();
    if !area.is_empty() {
        let sites = sites(board);
        let mut own: BTreeMap<u32, Vec<&Site>> = BTreeMap::new();
        for s in sites.iter().filter(|s| nets.contains(&s.net) && roles.kind(s.net) != NetKind::Ground) {
            own.entry(s.net.0).or_default().push(s);
        }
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
            all.intersect(&area);
            // Steps of the points leave small teeth, which this takes off as well.
            all.inflate(-GAP / 2 - 100_000, Corners::RoundAll, 20_000);
            all.inflate(100_000, Corners::RoundAll, 20_000);
            let size = all.area().abs() / f64::from(MM).powi(2);
            (size, NetId(net), all)
        });
        found = cells.collect();
    }
    // Where one lies within another, the smaller one goes first.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let first = board.zones.iter().filter(|z| z.layers.contains(Layer::F_CU) && z.name != HEAT).map(|z| z.priority).max().map_or(0, |p| p + 1);
    let names = board.nets.clone();
    let rings: Vec<_> = found.iter().flat_map(|(_, net, all)| all.polygons.iter().map(move |p| (*net, p)))
        .filter(|(_, p)| ecad_poly::ring_area(&p.outline).abs() > LEAST * f64::from(MM).powi(2))
        .map(|(net, p)| (net, ecad_poly::simplify_ring(&p.outline, 40_000)))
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
