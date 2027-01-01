//! Fills the planes of a routed board as it is really done, and compares.
//!
//! While it routes, the router only estimates where the copper of planes will be. That is wrong in
//! some places, such as in planes that are hatched, or at corners that are cut.

use crate::bridge::bridges;
use crate::route::Router;
use crate::solid::Outline;
use crate::tidy::Tidy;
use crate::world::Piece;
use ecad_board::{Board, NetId};
use ecad_connect::{Gap, Joins, may_lose_copper};
use ecad_fill::filled;
use ecad_geom::Vec2;
use ecad_poly::{Polygon, PolySet};
use ecad_rules::{Item, Rules};
use std::collections::{BTreeSet, HashMap};

/// What a board looks like with its planes filled.
pub struct Seen {
    /// The connections that are open.
    pub gaps: Vec<Gap>,
    /// Short tracks for pads that too few spokes join to their planes, or that are far from their capacitors.
    pub bridges: Vec<Piece>,
}

/// Finds the connections that are really open with some copper on the board, and tells the router
/// where the planes of their nets have no copper, though it seemed so.
pub fn look<'a>(router: &mut Router<'a>, tidy: &Tidy<'a>, board: &Board, rules: &Rules) -> Seen {
    let mut board = board.clone();
    if crate::copper(tidy, router.task).add_to(&mut board).is_err() {
        return Seen { gaps: Vec::new(), bridges: Vec::new() };
    }
    let (board, mut gaps) = filled(&board, rules);
    let task = router.task;
    // What is open in nets that nobody asked for is no reason to try again.
    let own: BTreeSet<u32> = router.nets().into_iter().map(|n| task.on_board(n)).collect();
    gaps.retain(|g| own.contains(&g.net.0));
    for g in &gaps {
        router.say(|| format!("open: {} from {:?} to {:?}{}", board.nets[g.net.0 as usize], g.ends[0], g.ends[1], beside(tidy, g)));
        if (g.ends[0].at.vec() - g.ends[1].at.vec()).length() < 500_000.0 {
            router.say(|| router.told_of(g.net.0, g.ends[0].at.vec()));
        }
    }
    let nets: BTreeSet<NetId> = gaps.iter().map(|g| g.net).collect();
    // A pin that keeps no copper on inner layers has only a hole there if no plane comes close enough to its middle.
    let joins = Joins::of(&board);
    let pads: HashMap<_, Item> = board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (p.node, Item::Pad(f, p)))).collect();
    let is_bare = |pin: u32, layer| {
        let pad = task.pins[pin as usize].node.and_then(|n| pads.get(&n).map(|&p| (n, p)));
        pad.is_some_and(|(n, p)| may_lose_copper(p, layer) && joins.of_hole(n).none.contains(layer))
    };
    for net in nets {
        let pieces = |zone: usize, layer| {
            let fills = board.zones[zone].fills.iter().filter(|f| f.layer == layer);
            let polygons = fills.map(|f| Polygon { outline: ecad_shape::item::ring_of(&f.outline), holes: Vec::new() });
            polygons.map(|p| Outline::new(&PolySet { polygons: vec![p] })).collect()
        };
        router.correct(net.0, pieces, is_bare);
    }
    gaps.retain(|g| task.plan.counts(g.ends[0].at, g.ends[1].at));
    let mut bridges = bridges(router.task, &board, tidy);
    bridges.extend(crate::loops::shortcuts(router.task, &board, tidy));
    Seen { gaps, bridges }
}

/// What copper of the net is drawn at a gap that is so short that something must have moved away from there.
fn beside(tidy: &Tidy, gap: &Gap) -> String {
    const SHORT: f64 = 500_000.0;
    let [a, b] = gap.ends.map(|e| e.at.vec());
    if (b - a).length() > SHORT {
        return String::new();
    }
    let is_own = |n: u32| tidy.task.on_board(n) == gap.net.0;
    let is_near = |p: &Vec2| (*p - a).length().min((*p - b).length()) < SHORT;
    let strands = tidy.strands.iter().filter(|s| is_own(s.net) && s.points.iter().any(is_near));
    let strands = strands.map(|s| format!("\n    track of {} on {} through {:?}", s.net, s.layer, s.points));
    let vias = tidy.vias.iter().filter(|v| is_own(v.net) && is_near(&v.at));
    strands.chain(vias.map(|v| format!("\n    via of {} at {:?} on layers {:b}", v.net, v.at, tidy.task.layers_of(v.kind)))).collect()
}
