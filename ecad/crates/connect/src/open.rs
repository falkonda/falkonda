//! Joins what is not connected yet, for lines that follow the mouse. See [`Network::gaps`] for the
//! list as KiCad has it.

use crate::{Network, Part};
use ecad_board::{Board, NetId};
use ecad_geom::{Nm, Pt};
use ecad_sexpr::NodeId;
use ecad_shape::item::Outlines;
use rayon::prelude::*;
use std::collections::HashMap;

/// A place where a net can be reached: the middle of a pad or via, or the end of a track or
/// drawing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Anchor {
    pub node: NodeId,
    pub at: Pt,
    /// The same for all that are connected.
    pub group: u32,
    /// A zone is among what it is connected to.
    pub poured: bool,
}

impl Anchor {
    pub fn place(&self) -> Place {
        (self.at, self.group)
    }
}

/// A point and the group that it is in.
pub type Place = (Pt, u32);

/// The places of each net, or of one of them.
pub fn anchors(board: &Board, max_error: Nm, net: Option<NetId>) -> HashMap<NetId, Vec<Anchor>> {
    anchors_in(&Network::new(&Outlines::without_rules(board, max_error)), net)
}

/// The same where the network is known already.
pub fn anchors_in(network: &Network, net: Option<NetId>) -> HashMap<NetId, Vec<Anchor>> {
    let mut nets: HashMap<NetId, Vec<Anchor>> = HashMap::new();
    for (group, parts) in (0..).zip(network.clusters()) {
        let of = network.net(parts[0]);
        if net.is_some_and(|n| n != of) {
            continue;
        }
        let poured = matches!(parts[0], Part::Piece(_));
        for part in parts {
            let Some(node) = network.node(part) else { continue };
            let new = |at| Anchor { node, at, group, poured };
            let places = network.anchors(part).into_iter().map(new);
            nets.entry(of).or_default().extend(places);
        }
    }
    nets.retain(|_, all| !all.is_empty());
    nets
}

/// Pairs of places that are worth more than one thread.
const MANY: usize = 100_000;

/// The square of the distance. Only what is over 4 m apart counts as equally far.
fn far(a: Pt, b: Pt) -> u64 {
    let [dx, dy] = [a.x.abs_diff(b.x), a.y.abs_diff(b.y)].map(u64::from);
    (dx * dx).saturating_add(dy * dy)
}

/// The shortest set of connections that joins all groups, each as the places of its ends in the
/// list.
pub fn missing(places: &[Place]) -> Vec<[usize; 2]> {
    let mut out = Vec::new();
    let Some(first) = places.first() else { return out };
    // Those not joined yet, each with the nearest one that is.
    let mut left: Vec<(u64, usize, usize)> = (0..places.len()).map(|i| (u64::MAX, i, 0)).collect();
    let mut group = first.1;
    loop {
        let is_new = |i: usize| places[i].1 == group;
        let new: Vec<usize> = left.iter().map(|l| l.1).filter(|&i| is_new(i)).collect();
        left.retain(|l| !is_new(l.1));
        let there: Vec<Pt> = new.iter().map(|&j| places[j].0).collect();
        let look = |(d, i, near): &mut (u64, usize, usize)| {
            let at = places[*i].0;
            for (to, j) in there.iter().zip(&new) {
                let to = far(at, *to);
                if to < *d {
                    (*d, *near) = (to, *j);
                }
            }
        };
        // The ground of a large board has thousands of places, and somebody waits for this with a part in the hand.
        if left.len() * new.len() > MANY {
            left.par_iter_mut().with_min_len(1 + MANY / 8 / new.len()).for_each(look);
        } else {
            left.iter_mut().for_each(look);
        }
        let Some(&(_, next, from)) = left.iter().min() else { return out };
        out.push([from, next]);
        group = places[next].1;
    }
}
