//! Says in plain words what keeps a connection open, and which parts break the rules by themselves, whatever the tracks do.

use ecad_say::{Said, say};
use crate::{Open, Why};
use ecad_board::{Board, Footprint, Layer, NetId, Pad, Zone};
use ecad_geom::{Nm, Pt, format_mm};
use ecad_poly::{Fit, PolySet, ring_contains};
use ecad_rules::{Checker, Item, Kind, Limit, Rules};
use ecad_shape::item::Outlines;
use ecad_shape::{Places, Shape};
use std::collections::BTreeSet;

/// Two pads that are closer to each other than a rule allows.
struct TooClose<'a> {
    pads: [(&'a Footprint, &'a Pad); 2],
    is: Nm,
    limit: Limit<'a>,
}

/// For each open connection, why it is open and what would help. `is_stopped` says that there was no time for more.
pub fn of(board: &Board, rules: &Rules, open: &[Open], is_stopped: bool) -> Vec<Said> {
    let places = Places::new(board);
    let checker = rules.on(board, &places);
    let outlines = Outlines::new(board, rules);
    let mm = |v: Nm| Said::measure(format!("{} mm", format_mm(v)));
    let words = |o: &Open| match o.why {
        Why::Apart(gap) => match too_close(board, rules, &checker, &outlines, o) {
            Some(TooClose { pads: [a, b], is, limit }) => say!(
                "{} and {} are {} apart, but the {} asks for {} between them. No track can change that: move the parts apart, or change the rule",
                name(a.0, Some(a.1)), name(b.0, Some(b.1)), mm(is / 10_000 * 10_000), limit.title(), mm(limit.min()),
            ),
            None => say!("The rules ask for {} to other nets, and there is no way that keeps so far away from all of them", mm(gap)),
        },
        Why::NoRoom => say!("What is on the board already leaves no way through: parts, holes, edges or old tracks"),
        Why::Forbidden => match forbidding(board, &copper(board), &outlines, o) {
            Some(((f, p), z)) => {
                let what = name(f, Some(p));
                let area = if z.name.is_empty() { say!("a rule area") } else { say!("the rule area {}", z.name) };
                match z.keepout.as_ref().is_some_and(|k| k.vias) {
                    true => say!("{what} lies in {area}, which forbids tracks and vias. Allow them there, or make the area smaller"),
                    false => say!("{what} lies in {area}, which forbids tracks. Allow them there, or make the area smaller"),
                }
            }
            None => say!("A rule or a wish allows no tracks or vias where it would need them"),
        },
        Why::Crowded if is_stopped => say!("Not found in the time"),
        Why::Crowded => say!("No way was found past the other tracks"),
    };
    open.iter().map(words).collect()
}

fn name(f: &Footprint, p: Option<&Pad>) -> Said {
    let pad = p.map(|p| &p.number).filter(|n| !n.is_empty());
    match (f.reference(), pad) {
        ("", None) => say!("a part without a name"),
        ("", Some(pad)) => say!("a part without a name.{}", Said::name(pad.clone())),
        (part, None) => Said::name(part.to_owned()),
        (part, Some(pad)) => Said::name(format!("{part}.{pad}")),
    }
}

fn pads(board: &Board) -> impl Iterator<Item = (&Footprint, &Pad)> {
    board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)))
}

fn copper(board: &Board) -> Vec<Layer> {
    board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect()
}

/// The pads at the ends of an open connection.
fn ends<'a>(board: &'a Board, layers: &[Layer], outlines: &Outlines<'a>, o: &Open) -> Vec<(&'a Footprint, &'a Pad)> {
    let is_at = |(f, p): &(&'a Footprint, &'a Pad), at: Pt| layers.iter().any(|&l| p.layers.contains(l) && outlines.shape(Item::Pad(f, p), l).contains(at));
    pads(board).filter(|p| p.1.net == o.net && (is_at(p, o.from) || is_at(p, o.to))).collect()
}

/// The area that allows no tracks at one of them, on any of its layers.
fn forbidding<'a>(board: &'a Board, layers: &[Layer], outlines: &Outlines<'a>, o: &Open) -> Option<((&'a Footprint, &'a Pad), &'a Zone)> {
    const ROUND: f64 = 2_000.0;
    let is_in = |z: &Zone, at: Pt| {
        let mut rings = z.outline.iter().map(|c| c.flat(ROUND));
        rings.next().is_some_and(|r| ring_contains(&r, at)) && !rings.any(|r| ring_contains(&r, at))
    };
    let areas = || board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones)).filter(|z| z.keepout.as_ref().is_some_and(|k| k.tracks));
    let is_shut = |p: &Pad, z: &Zone| layers.iter().all(|&l| !p.layers.contains(l) || z.layers.contains(l)) && is_in(z, p.position);
    ends(board, layers, outlines, o).into_iter().find_map(|e| areas().find(|z| is_shut(e.1, z)).map(|z| (e, z)))
}

/// The pads at the ends of an open connection, or all of its net if it ends elsewhere, and the pad of another net that is closest
/// to one of them for what the rules ask.
fn too_close<'a>(board: &'a Board, rules: &Rules, checker: &Checker<'a>, outlines: &Outlines<'a>, o: &Open) -> Option<TooClose<'a>> {
    let layers = copper(board);
    let ends = ends(board, &layers, outlines, o);
    let own = if ends.is_empty() { pads(board).filter(|p| p.1.net == o.net).collect() } else { ends };
    let kinds = [Kind::Creepage, Kind::PhysicalClearance, Kind::Clearance].into_iter().filter(|&k| k == Kind::Clearance || rules.has_custom(k));
    let kinds: Vec<Kind> = kinds.collect();
    let mut found: Option<TooClose<'a>> = None;
    for (f, p) in own {
        for (g, q) in pads(board).filter(|q| q.1.net != o.net || q.1.net == NetId::NONE) {
            for &layer in layers.iter().filter(|&&l| p.layers.contains(l) && q.layers.contains(l)) {
                let limits = kinds.iter().filter_map(|&k| checker.eval(k, Item::Pad(f, p), Some(Item::Pad(g, q)), Some(layer)));
                let Some(limit) = limits.max_by_key(Limit::min).filter(|l| l.min() > 0) else { continue };
                let [a, b]: [Shape; 2] = [outlines.shape(Item::Pad(f, p), layer), outlines.shape(Item::Pad(g, q), layer)];
                let Some(hit) = a.hit(&b, limit.min()) else { continue };
                let is_worse = |t: &TooClose| (t.limit.min() - t.is) < limit.min() - hit.distance;
                if hit.distance < limit.min() && found.as_ref().is_none_or(is_worse) {
                    found = Some(TooClose { pads: [(f, p), (g, q)], is: hit.distance, limit });
                }
            }
        }
    }
    found
}

/// Parts whose own copper joins pads of different nets, like some antennas and jumpers, without saying that it is meant. All
/// checks take that for a short circuit, and also the tracks to these pads.
pub struct Joined {
    pub footprint: ecad_sexpr::NodeId,
    pub name: Said,
    pub pads: BTreeSet<String>,
}

impl Joined {
    pub fn words(&self) -> Said {
        let mut pads: Vec<&str> = self.pads.iter().map(String::as_str).collect();
        let last = pads.pop().unwrap_or_default();
        say!("{} joins its pads {} and {last} with copper of its own, but isn't marked as a net tie. So every check calls it a short circuit, and the tracks to it as well. If that is meant, mark it as a net tie", self.name, pads.join(", "))
    }
}

pub fn joined(board: &Board, rules: &Rules) -> Vec<Joined> {
    let outlines = Outlines::new(board, rules);
    let layers = copper(board);
    let mut out = Vec::new();
    for f in board.footprints.iter().filter(|f| rules.net_ties(f).is_empty()) {
        let nets: BTreeSet<u32> = f.pads.iter().map(|p| p.net.0).filter(|&n| n != NetId::NONE.0).collect();
        if nets.len() < 2 {
            continue;
        }
        for &layer in &layers {
            let own = Item::parts(f).filter(|i| matches!(i, Item::Shape(..)) && i.net().is_none_or(|n| n == NetId::NONE) && i.layers(board).contains(layer));
            let mut all = PolySet::default();
            own.for_each(|i| all.append(outlines.polygons(i, layer, 0, Fit::Outside)));
            if all.is_empty() {
                continue;
            }
            all.simplify();
            for piece in all.polygons {
                let piece = PolySet { polygons: vec![piece] };
                let is_on = |p: &&Pad| {
                    let mut both = outlines.polygons(Item::Pad(f, p), layer, 0, Fit::Outside);
                    both.intersect(&piece);
                    !both.is_empty()
                };
                let on: Vec<&Pad> = f.pads.iter().filter(|p| p.net != NetId::NONE && p.layers.contains(layer)).filter(is_on).collect();
                if on.iter().any(|p| p.net != on[0].net) {
                    out.push(Joined { footprint: f.node, name: name(f, None), pads: on.iter().map(|p| p.number.clone()).collect() });
                }
            }
        }
    }
    out
}
