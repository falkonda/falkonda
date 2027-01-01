//! What has to stand away from what on a board, from all that knows it: the placement (see
//! [`ecad_arrange::distance`]) and the insulation between mains and what people touch ([`ecad_isolation`]).

use ecad_advice::{Because, Verdict};
use ecad_arrange::{Kept, Why};
use ecad_board::{Board, Footprint, NetId, Pad};
use ecad_geom::{MM, Rect};
use ecad_isolation::{Need, SOURCE, circuits};
use ecad_roles::Roles;
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;
use ecad_shape::item::pad_copper;

/// Two parts that have to stand apart.
#[derive(Clone, Debug)]
pub struct Distance {
    /// The one that is disturbed, and the one that disturbs.
    pub names: [String; 2],
    pub nodes: [NodeId; 2],
    /// What it should be and what it is, in millimetres.
    pub needs: f64,
    pub is: f64,
    /// Why, as the end of a sentence, and where the number is from.
    pub reason: Said,
    pub source: Said,
    /// What it costs that they are nearer, and nothing if they aren't.
    pub loses: Option<Said>,
    /// All of it in one sentence.
    pub says: Said,
    /// Nothing for insulation.
    pub why: Option<Why>,
}

impl From<Kept> for Distance {
    fn from(k: Kept) -> Distance {
        let says = k.says();
        Distance { names: k.names, nodes: k.nodes, needs: k.needs, is: k.is, reason: Said::known(k.why.reason()), source: Said::known(k.why.source()), loses: k.loses, says, why: Some(k.why) }
    }
}

/// All distances of a board, those that are not kept first. `roles` are best made with the schematic.
pub fn distances(board: &Board, roles: &Roles) -> Vec<Distance> {
    let mut out: Vec<Distance> = insulation(board, roles).into_iter().collect();
    out.extend(ecad_arrange::distances(board, roles.clone()).into_iter().map(Distance::from));
    out.sort_by_key(|d| d.loses.is_none());
    out
}

/// What is to say about one part. Its warmth and its insulation have reasons of their own (`ecad_advice`, `ecad_isolation`).
pub fn distances_of(all: &[Distance], board: &Board, part: u32) -> Vec<Because> {
    let Some(f) = board.footprints.get(part as usize) else { return Vec::new() };
    let is_told = |d: &&Distance| d.nodes.contains(&f.node) && d.why.is_some_and(|w| !matches!(w, Why::Sensor { .. } | Why::Ages { .. }));
    let one = |d: &Distance| Because {
        verdict: if d.loses.is_some() { Verdict::Flaw } else { Verdict::Good }, says: say!("{}.", d.says), marks: Vec::new(), fix: None,
    };
    all.iter().filter(is_told).map(one).collect()
}

/// So many of them are told after a board was made.
const FEW: usize = 6;

/// What a board gives up because parts stand too near to each other, for people.
pub fn told_of_distances(board: &Board, roles: &Roles) -> Vec<Said> {
    let mut all: Vec<Said> = distances(board, roles).into_iter().filter(|d| d.loses.is_some()).map(|d| d.says).collect();
    let more = all.len().saturating_sub(FEW);
    all.truncate(FEW);
    all.extend((more > 0).then(|| say!("and {more} more part is nearer to others than it should be; `ecad distances` lists them|and {more} more parts are nearer to others than they should be; `ecad distances` lists them")));
    all
}

/// The two parts between which the least is left of what the insulation takes. Tracks and areas are up to the design checks.
fn insulation(board: &Board, roles: &Roles) -> Option<Distance> {
    let circuits = circuits(board, roles);
    let apart = circuits.mains().is_some() || !circuits.barriers.is_empty();
    let pads: Vec<(&Footprint, NetId, Rect)> = board.footprints.iter().filter(|_| apart).flat_map(|f| f.pads.iter().map(move |p| (f, p.net, copper(p)))).collect();
    let mut worst: Option<(f64, f64, Need, [&Footprint; 2])> = None;
    for (i, (f, net, own)) in pads.iter().enumerate() {
        for (g, other, there) in pads[i + 1..].iter().filter(|p| p.0.node != f.node) {
            let Some(need) = circuits.need(*net, *other) else { continue };
            let (is, needs) = (ecad_arrange::distance::gap(own, there), f64::from(need.creepage) / f64::from(MM));
            if worst.as_ref().is_none_or(|w| is - needs < w.0 - w.1) {
                worst = Some((is, needs, need, [f, g]));
            }
        }
    }
    let (is, needs, need, parts) = worst?;
    let names = parts.map(|f| f.reference().to_owned());
    let reason = need.why();
    let [a, b] = &names;
    let loses = (is + 0.005 < needs).then(|| say!("less than the insulation takes, so don't plug it in"));
    let says = match &loses {
        Some(loses) => say!("{a} is {is:.1} mm from {b} instead of {needs:.1}: {loses}"),
        None => say!("{a} is {is:.1} mm from {b}, and needs {needs:.1}: {reason}"),
    };
    Some(Distance { names, nodes: parts.map(|f| f.node), needs, is, reason, source: Said::known(SOURCE), loses, says, why: None })
}

fn copper(p: &Pad) -> Rect {
    let on = p.layers.iter().filter(|l| l.is_copper()).flat_map(|l| pad_copper(p, p.stack.on(l), 20_000));
    on.fold(Rect::of([p.position]), |r, s| r.union(s.bounds()))
}
