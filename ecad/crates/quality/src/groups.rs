//! Lines that belong together. An engineer lays the lines from one part to another side by side, so that one sees them as one,
//! they stay alike in length, and leave the rest of the board to others.

use crate::{along, from_line, mm};
use ecad_advice::Advisor;
use ecad_board::{Board, NetId, Track};
use ecad_roles::{Kind, NetKind};
use std::collections::BTreeMap;

/// So many lines between two parts are a group.
const LEAST: usize = 4;
/// Two lines are together if there is at most this between their edges, in millimetres.
const BESIDE: f64 = 0.6;

/// Lines that join the same two chips or plugs.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub parts: [u32; 2],
    pub nets: Vec<NetId>,
    /// Of all its tracks, in millimetres, and how much of that has another line of the group beside it.
    pub length: f64,
    pub together: f64,
}

pub fn of(board: &Board, advisor: &Advisor) -> Vec<Group> {
    let roles = &advisor.roles;
    let mut found: BTreeMap<[u32; 2], Vec<NetId>> = BTreeMap::new();
    for (i, net) in roles.nets.iter().enumerate() {
        let id = NetId(i as u32);
        if id == NetId::NONE || matches!(roles.kind(id), NetKind::Ground | NetKind::Supply) {
            continue;
        }
        let is_end = |p: &u32| roles.parts[*p as usize].kind.is_chip() || roles.parts[*p as usize].kind == Kind::Connector;
        let mut parts: Vec<u32> = net.pads.iter().map(|p| p.part).filter(is_end).collect();
        parts.sort_unstable();
        parts.dedup();
        if let [a, b] = parts[..] {
            found.entry([a, b]).or_default().push(id);
        }
    }
    let found = found.into_iter().filter(|g| g.1.len() >= LEAST);
    let of_group = |(parts, nets): ([u32; 2], Vec<NetId>)| {
        let own: Vec<&Track> = board.tracks.iter().filter(|t| nets.contains(&t.net)).collect();
        let mut group = Group { parts, nets, length: own.iter().map(|t| mm(t)).sum(), together: 0.0 };
        for t in &own {
            let others: Vec<&&Track> = own.iter().filter(|o| o.net != t.net && o.layer == t.layer).collect();
            let is_near = |at| others.iter().any(|o| from_line(at, o) - f64::from(t.width + o.width) / 2.0 < BESIDE * 1e6);
            group.together += along(t).filter(|(at, _)| is_near(*at)).map(|a| a.1).sum::<f64>();
        }
        group
    };
    found.map(of_group).filter(|g| g.length > 0.0).collect()
}
