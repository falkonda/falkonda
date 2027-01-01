//! Lines that belong together lie together.
//!
//! An engineer lays the lines from one chip to another side by side. One then sees them as one, they stay alike in length, and
//! leave the rest of the board to others. A router that only counts length and vias has no reason to do that: any of many ways of
//! the same length is as good. So each line looks for its way once more, with the places beside its mates cheaper than others.

use crate::route::Router;
use crate::tidy::{Strand, Tidy};
use crate::world::Piece;
use ecad_board::NetId;
use ecad_geom::{MM, Vec2};
use ecad_roles::{Kind, NetKind, PadRef, Roles};
use std::collections::{BTreeMap, BTreeSet};

/// So many lines between two parts are a group.
const LEAST: usize = 4;
/// What a way beside a mate costs, compared with one alone.
const BESIDE: f32 = 0.5;
/// A via beside one of a mate.
const VIA_BESIDE: f32 = 0.8;
/// Up to so much room between two lines, in nanometres.
const ROOM: f64 = 0.6 * MM as f64;
const ROUNDS: usize = 2;
/// What a track is worth for each part of it that lies beside a mate when it is straightened. Below 1, or no way would be too long.
const TIE: f64 = 0.7;

/// The nets that join the same two chips or plugs, by their numbers on the board.
pub fn find(roles: &Roles) -> Vec<Vec<u32>> {
    let mut found: BTreeMap<[u32; 2], Vec<u32>> = BTreeMap::new();
    let is_end = |p: &PadRef| {
        let kind = roles.parts[p.part as usize].kind;
        kind.is_chip() || kind == Kind::Connector
    };
    for (i, net) in roles.nets.iter().enumerate().skip(1) {
        if matches!(roles.kind(NetId(i as u32)), NetKind::Ground | NetKind::Supply) {
            continue;
        }
        let parts: BTreeSet<u32> = net.pads.iter().filter(|p| is_end(p)).map(|p| p.part).collect();
        if let [a, b] = parts.into_iter().collect::<Vec<_>>()[..] {
            found.entry([a, b]).or_default().push(i as u32);
        }
    }
    found.into_values().filter(|g| g.len() >= LEAST).collect()
}

/// What a track saves because it lies beside others of its group, so that nothing pulls them apart again.
pub fn saved(tidy: &Tidy<'_>, s: &Strand, points: &[Vec2]) -> f64 {
    let bus = |net: u32| tidy.task.bus_of.get(&tidy.task.on_board(net)).copied();
    let Some(own) = bus(s.net) else { return 0.0 };
    let beside = points.windows(2).filter(|w| w[0] != w[1]).map(|w| {
        let piece = Piece { net: s.net, layers: 1 << s.layer, a: w[0], b: w[1], half: s.half, drill: 0.0 };
        tidy.world.beside(&piece, 2.0 * s.half + ROOM, |n| bus(n) == Some(own))
    });
    TIE * beside.sum::<f64>()
}

/// The places beside the lines of a group.
struct Beside {
    /// How many of the lines each place is close to.
    count: Vec<u16>,
    /// Those that one of them is or was close to.
    known: Vec<u32>,
    /// What each line is close to.
    of_net: BTreeMap<u32, Vec<u32>>,
}

impl Beside {
    fn add(&mut self, router: &Router<'_>, net: u32) {
        let places = router.places_beside(net, &mut self.count);
        for &i in &places {
            self.count[i as usize] += 1;
        }
        self.known.extend(&places);
        self.of_net.insert(net, places);
    }

    fn remove(&mut self, net: u32) {
        for i in self.of_net.remove(&net).unwrap_or_default() {
            self.count[i as usize] -= 1;
        }
    }

    /// Those that a line is close to now.
    fn now(&mut self) -> Vec<u32> {
        self.known.sort_unstable();
        self.known.dedup();
        self.known.retain(|&i| self.count[i as usize] > 0);
        self.known.clone()
    }

    fn clear(&mut self) {
        while let Some((&net, _)) = self.of_net.first_key_value() {
            self.remove(net);
        }
        self.known.clear();
    }
}

impl Router<'_> {
    /// Lays the lines of each group again, rather beside each other.
    pub(crate) fn keep_together(&mut self, nets: &[u32]) {
        let of_board: BTreeMap<u32, u32> = nets.iter().map(|&n| (self.task.on_board(n), n)).collect();
        let groups = self.task.buses.iter().map(|g| g.iter().filter_map(|n| of_board.get(n).copied()).collect::<Vec<u32>>());
        let groups: Vec<Vec<u32>> = groups.filter(|g| g.len() >= LEAST).map(|g| self.in_order(g)).collect();
        if groups.is_empty() {
            return;
        }
        let mut beside = Beside { count: vec![0; self.maps.history.len()], known: Vec::new(), of_net: BTreeMap::new() };
        let (before, part) = (self.length(), self.share(&groups, &mut beside));
        let vias = self.maps.history_at(self.maps.grid.layers, 0, 0);
        self.costs.least = BESIDE;
        for round in 0..ROUNDS {
            for group in &groups {
                beside.clear();
                // At first only beside those that have their way already, or each would go to another one.
                if round > 0 {
                    group.iter().for_each(|&n| beside.add(self, n));
                }
                for &net in group {
                    if self.is_stopped() {
                        self.costs.least = 1.0;
                        return;
                    }
                    beside.remove(net);
                    let old: Vec<(usize, f32)> = beside.now().into_iter().map(|i| (i as usize, self.maps.history[i as usize])).collect();
                    for &(i, old) in &old {
                        self.maps.learn(i, (if i < vias { BESIDE } else { VIA_BESIDE } - 1.0) * (1.0 + old));
                    }
                    self.price_these(&[net]);
                    self.improve_one(net);
                    for (i, old) in old {
                        self.maps.learn(i, old - self.maps.history[i]);
                    }
                    self.price_these(&[net]);
                    beside.add(self, net);
                }
            }
        }
        self.costs.least = 1.0;
        let share = self.share(&groups, &mut beside);
        self.mend(nets);
        self.say(|| format!("{} groups laid together: {before:.0} to {:.0} mm, beside each other {part:.2} to {share:.2}", groups.len(), self.length()));
    }

    /// How much of the lines of some groups lies beside others of the same.
    fn share(&self, groups: &[Vec<u32>], beside: &mut Beside) -> f64 {
        let sheet = self.maps.grid.sheet;
        let (mut all, mut close) = (0, 0);
        for group in groups {
            beside.clear();
            group.iter().for_each(|&n| beside.add(self, n));
            for &net in group {
                let own = std::mem::take(beside.of_net.get_mut(&net).unwrap());
                for &node in self.routes[net as usize].wires.iter().flat_map(|w| &w.nodes) {
                    let (layer, at) = (node as usize / sheet, node as usize % sheet);
                    let i = self.maps.history_at(layer, at % self.maps.grid.columns, at / self.maps.grid.columns);
                    all += 1;
                    close += usize::from(usize::from(beside.count[i]) > usize::from(own.binary_search(&(i as u32)).is_ok()));
                }
                beside.of_net.insert(net, own);
            }
        }
        close as f64 / all.max(1) as f64
    }

    /// The lines of a group as they lie beside each other, the middle one first and then to both sides.
    fn in_order(&self, group: Vec<u32>) -> Vec<u32> {
        let ends = |n: u32| {
            let pins = &self.task.nets[n as usize].pins;
            let at = |p: Option<&u32>| p.map_or(Vec2::default(), |&p| self.task.pins[p as usize].center);
            [at(pins.first()), at(pins.last())]
        };
        let along = group.iter().map(|&n| ends(n)).fold(Vec2::default(), |sum, [a, b]| {
            // The pins of a net have no order.
            let way = b - a;
            if way.x * sum.x + way.y * sum.y < 0.0 { sum - way } else { sum + way }
        });
        let across = |n: u32| {
            let [a, b] = ends(n);
            let middle = a + b;
            middle.x * along.y - middle.y * along.x
        };
        let mut sorted = group;
        sorted.sort_by(|&a, &b| across(a).total_cmp(&across(b)).then(a.cmp(&b)));
        let middle = sorted.len() / 2;
        let mut out: Vec<(usize, u32)> = sorted.into_iter().enumerate().map(|(i, n)| (i.abs_diff(middle), n)).collect();
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|o| o.1).collect()
    }

    /// The places close to a line, in order. `count` is only used to mark those that are found already, and stays as it is.
    fn places_beside(&self, net: u32, count: &mut [u16]) -> Vec<u32> {
        const FOUND: u16 = 1 << 15;
        let grid = &self.maps.grid;
        let mut out = Vec::new();
        for wire in &self.routes[net as usize].wires {
            for (i, &node) in wire.nodes.iter().enumerate() {
                let (layer, at) = (node as usize / grid.sheet, node as usize % grid.sheet);
                let (x, y) = ((at % grid.columns) as i64, (at / grid.columns) as i64);
                let is_via = wire.nodes.get(i + 1).is_some_and(|&n| n as usize / grid.sheet != layer);
                let reach = ((self.task.nets[net as usize].width[layer] + ROOM) / grid.step).ceil() as i64;
                for dy in -reach.min(y)..=reach.min(grid.rows as i64 - 1 - y) {
                    let wide = ((reach * reach - dy * dy) as f64).sqrt() as i64;
                    for x in (x - wide).max(0)..=(x + wide).min(grid.columns as i64 - 1) {
                        for layer in [Some(layer), is_via.then_some(grid.layers)].into_iter().flatten() {
                            let i = self.maps.history_at(layer, x as usize, (y + dy) as usize);
                            if count[i] & FOUND == 0 {
                                count[i] |= FOUND;
                                out.push(i as u32);
                            }
                        }
                    }
                }
            }
        }
        out.iter().for_each(|&i| count[i as usize] &= !FOUND);
        out.sort_unstable();
        out
    }
}
