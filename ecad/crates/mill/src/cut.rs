//! Gaps around the copper of one side.

use crate::{ERROR, How, Joined};
use ecad_board::{Board, Layer, NetId};
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_poly::{Corners, Fit, PolySet, Ring, Segment, edges};
use ecad_rules::Item;
use ecad_shape::item::{Outlines, poured};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Front,
    Back,
}

impl Side {
    pub fn layer(self) -> Layer {
        match self {
            Side::Front => Layer::F_CU,
            Side::Back => Layer::B_CU,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
        }
    }
}

/// The copper of each net. What has none counts as one net for each thing.
fn copper(board: &Board, side: Side) -> Vec<(NetId, PolySet)> {
    let (layer, outlines) = (side.layer(), Outlines::without_rules(board, ERROR));
    let (mut nets, mut alone): (BTreeMap<u32, PolySet>, Vec<PolySet>) = Default::default();
    let mut add = |net: NetId, set: PolySet| {
        if set.is_empty() {
        } else if net == NetId::NONE {
            alone.push(set);
        } else {
            nets.entry(net.0).or_default().append(set);
        }
    };
    for i in outlines.on(layer).filter(|i| !matches!(i, Item::Zone(..))) {
        if matches!(i, Item::Pad(..) | Item::Via(_)) && !outlines.has_copper(i, layer) {
            continue;
        }
        add(i.net().unwrap_or(NetId::NONE), outlines.polygons(i, layer, 0, Fit::Inside));
    }
    for z in board.zones.iter().filter(|z| z.keepout.is_none()) {
        add(z.net, poured(z, layer));
    }
    let mut all: Vec<(NetId, PolySet)> = nets.into_iter().map(|(n, s)| (NetId(n), s)).chain(alone.into_iter().map(|s| (NetId::NONE, s))).collect();
    all.iter_mut().for_each(|(_, s)| s.simplify());
    all
}

/// The copper that stays on one side, with what is left standing between the cuts.
pub fn left(board: &Board, side: Side, how: &How) -> PolySet {
    let mut left = ecad_shape::closed::board_area(board, ERROR).area;
    let mut all = PolySet::new();
    copper(board, side).into_iter().for_each(|(_, s)| all.append(s));
    if all.is_empty() {
        return all;
    }
    all.simplify();
    let (cut, rounds) = rounds(how);
    let grown = |from: &PolySet, by: Nm| {
        let mut g = from.clone();
        g.inflate(by, Corners::RoundAll, ERROR);
        g
    };
    // What the cutter sweeps lies between its first way, half a cut inwards, and its last one, half a cut outwards.
    let (kept, mut gone) = (grown(&grown(&all, cut / 2), -cut / 2), grown(&all, rounds.last().unwrap_or(&0) + cut / 2));
    gone.subtract(&kept);
    left.subtract(&gone);
    left
}

/// How wide one cut is, and how far from the copper the cutter goes in each round.
fn rounds(how: &How) -> (Nm, Vec<Nm>) {
    let cut = how.cut.max(10_000);
    // Each round covers a little of the one before.
    let next = f64::from(cut) * 0.8;
    let more = (f64::from((how.clear - cut).max(0)) / next).ceil() as Nm;
    (cut, (0..=more.min(200)).map(|k| cut / 2 + next as Nm * k).collect())
}

/// The ways of the cutter's middle, those next to the copper first, and the nets it can't keep apart.
pub fn isolate(board: &Board, side: Side, how: &How) -> (Vec<Ring>, Vec<Joined>) {
    let nets = copper(board, side);
    let mut all = PolySet::new();
    nets.iter().for_each(|(_, s)| all.append(s.clone()));
    if all.is_empty() {
        return Default::default();
    }
    all.simplify();
    let (cut, rounds) = rounds(how);
    let mut ways = Vec::new();
    for by in rounds {
        let mut grown = all.clone();
        grown.inflate(by, Corners::RoundAll, ERROR);
        ways.extend(grown.rings().filter(|r| r.len() > 2).cloned());
    }
    (ways, joined(board, &nets, side, cut))
}

/// Nets that are closer to each other than the cutter is wide.
fn joined(board: &Board, nets: &[(NetId, PolySet)], side: Side, cut: Nm) -> Vec<Joined> {
    let bounds: Vec<Rect> = nets.iter().map(|n| n.1.bounds()).collect();
    let name = |n: NetId| if n == NetId::NONE { "copper without a net".to_owned() } else { ecad_fab::unescape(&board.nets[n.0 as usize]) };
    let mut out = Vec::new();
    for (i, (a, one)) in nets.iter().enumerate() {
        for (k, (b, other)) in nets.iter().enumerate().skip(i + 1) {
            let near = bounds[i].grown(cut);
            if !near.touches(&bounds[k]) {
                continue;
            }
            let next = bounds[k].grown(cut);
            let both = Rect { min: pt(near.min.x.max(next.min.x), near.min.y.max(next.min.y)), max: pt(near.max.x.min(next.max.x), near.max.y.min(next.max.y)) };
            let of = |s: &PolySet| -> Vec<Segment> {
                let all = s.rings().flat_map(|r| edges(r));
                all.filter(|e| Rect::of([e.a, e.b]).touches(&both)).collect()
            };
            let (one, other) = (of(one), of(other));
            let found = one.iter().flat_map(|e| other.iter().map(move |o| (e, o))).filter(|(e, o)| Rect::of([e.a, e.b]).grown(cut).touches(&Rect::of([o.a, o.b])));
            let least = found.map(|(e, o)| (e.distance_sq(o), e, o)).min_by_key(|d| d.0);
            if let Some((far, e, o)) = least
                && (far as f64).sqrt() < f64::from(cut) - f64::from(ERROR)
                // Drawn copper that touches a pad is meant to, as in an antenna or a net tie.
                && !(far == 0 && (*a == NetId::NONE || *b == NetId::NONE))
            {
                out.push(Joined { side, nets: [name(*a), name(*b)], at: nearest(e, o), gap: (far as f64).sqrt() as Nm });
            }
        }
    }
    out.sort_by_key(|j| j.gap);
    out
}

fn nearest(a: &Segment, b: &Segment) -> Pt {
    let ends = [(a.nearest(b.a), b.a), (a.nearest(b.b), b.b), (a.a, b.nearest(a.a)), (a.b, b.nearest(a.b))];
    let far = |p: &(Pt, Pt)| f64::from(p.0.x - p.1.x).hypot(f64::from(p.0.y - p.1.y));
    let (p, q) = ends.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((a.a, a.a));
    pt(p.x / 2 + q.x / 2, p.y / 2 + q.y / 2)
}
