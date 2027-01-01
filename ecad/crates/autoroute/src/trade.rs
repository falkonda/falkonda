//! A better way for one net at the expense of another, if both together gain.
//!
//! When each net only looks for a better way between all others, a line stays below the board because of a neighbour that could
//! just as well go elsewhere. So a net whose way is much longer than it would be alone gets the way it wants, those in its way look
//! for another one, and all of that is kept only if the sum is better.

use crate::route::{NetRoute, Router};
use rayon::prelude::*;
use std::collections::{BTreeMap, VecDeque};

/// What crossing another net costs, in steps for each point. It has to be worth it, as the other one has to go elsewhere.
const PRICE: f32 = 5.0;
/// So many nets may look for another way because of one, and so many may wait for theirs.
const STEPS: usize = 10;
const WAITING: usize = 4;
/// All of it may look at so many times more points than all did before.
const TIMES: u64 = 2;
const ROUNDS: usize = 2;

impl Router<'_> {
    fn trade(&mut self, nets: &[u32]) {
        let limit = self.looked * (1 + TIMES);
        let before = self.cost();
        let usual = self.costs.conflict;
        // Leads that stand too close to something count as well. They are not the business of others, and would stop every try.
        let stuck = self.fighting(nets, &[]);
        for _ in 0..ROUNDS {
            let (mut tried, mut better) = (0, 0);
            let at_first = self.cost();
            for net in self.wishes_of(nets) {
                if self.is_stopped() || self.looked > limit {
                    break;
                }
                tried += 1;
                better += usize::from(self.try_trade(net, nets, &stuck));
            }
            self.say(|| format!("traded: {better} of {tried} nets better, {at_first:.0} to {:.0}, {:.0} mm, {} vias", self.cost(), self.length(), self.via_count()));
            if self.cost() > 0.995 * at_first {
                break;
            }
        }
        self.costs.conflict = usual;
        if self.cost() < before {
            self.price_these(nets);
        }
    }

    /// The nets that would have a better way without others, those with the most to gain first.
    fn wishes_of(&mut self, nets: &[u32]) -> Vec<u32> {
        self.costs.conflict = 0.0;
        self.look_at_prices();
        let worth = f64::from(self.costs.via);
        let this = &*self;
        let gain = |&net: &u32| {
            let route = &this.routes[net as usize];
            if route.missing > 0 || route.wires.is_empty() || this.has_planes(net) {
                return None;
            }
            let alone = this.work(net, |scratch, own| this.connect(net, NetRoute::default(), &mut Vec::new(), None, scratch, own));
            let gain = sum(route) - sum(&alone);
            (alone.missing == 0 && gain > 0.5 * worth).then_some((net, gain))
        };
        let mut wishes: Vec<(u32, f64)> = nets.par_iter().filter_map(gain).collect();
        wishes.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        wishes.into_iter().map(|w| w.0).collect()
    }

    fn try_trade(&mut self, net: u32, nets: &[u32], stuck: &[u32]) -> bool {
        let mut changed: BTreeMap<u32, NetRoute> = BTreeMap::from([(net, self.routes[net as usize].clone())]);
        let mut queue = VecDeque::from([net]);
        self.costs.conflict = PRICE;
        self.clear(net);
        for _ in 0..STEPS {
            let Some(next) = queue.pop_front() else { break };
            self.route(&[(next, self.routes[next as usize].wires.clone())]);
            for other in self.fighting(nets, &[next]) {
                if other != next && !stuck.contains(&other) && self.fights(other).iter().any(|&f| f > 0) {
                    changed.entry(other).or_insert_with(|| self.routes[other as usize].clone());
                    self.clear_fights(other);
                    if !queue.contains(&other) {
                        queue.push_back(other);
                    }
                }
            }
            if queue.len() > WAITING || self.is_stopped() {
                break;
            }
        }
        let all: Vec<u32> = changed.keys().copied().collect();
        self.price_these(&all);
        let is_whole = queue.is_empty() && all.iter().all(|&n| self.routes[n as usize].missing <= changed[&n].missing && (stuck.contains(&n) || !self.fights(n).iter().any(|&f| f > 0)));
        let now: f64 = all.iter().map(|&n| sum(&self.routes[n as usize])).sum();
        if is_whole && now < changed.values().map(sum).sum::<f64>() - 1.0 {
            return true;
        }
        for (net, route) in changed {
            self.put_back(net, route);
        }
        false
    }

    /// Better ways that no net finds alone.
    pub(crate) fn better_together(&mut self, nets: &[u32]) {
        // Some connections may only have a way by vias that go less deep. They keep the right to them.
        let short = self.costs.short;
        if !self.is_full() && self.goes_less_deep && self.task.plan.shorts.most.is_none() && self.short_vias() > 0 {
            self.costs.short = crate::search::SHORT_VIA;
            self.price_these(nets);
        }
        self.fight_for_better(nets);
        self.trade(nets);
        if self.costs.short != short {
            self.costs.short = short;
            self.price_these(nets);
        }
    }

    /// Lets all nets that would have a better way without the others fight for it once more, now that everything has its real price:
    /// the first time, each ball of a large chip went down for nearly nothing. It is kept only if all of it together is better.
    fn fight_for_better(&mut self, nets: &[u32]) {
        /// Fewer than these are left to [`Router::trade`].
        const LEAST: usize = 20;
        /// What crossing another net costs in the first round.
        const START: f32 = 3.0;
        const ROUNDS: usize = 40;
        /// If more than these are left open, there is no room for what they all want.
        const FEW: u32 = 8;
        let wishes = self.wishes_of(nets);
        self.costs.conflict = f32::INFINITY;
        if wishes.len() < LEAST || self.is_stopped() {
            return;
        }
        let (before, missing, vias) = (self.cost(), self.missing(), self.via_count());
        let old = self.routes.clone();
        // Which places many nets want is known from the first time.
        if self.learned.len() == self.maps.history.len() {
            let learned = std::mem::take(&mut self.learned);
            self.maps.set_history(&learned);
        }
        self.costs.conflict = START;
        wishes.iter().for_each(|&n| self.clear(n));
        self.route(&wishes.iter().map(|&n| (n, Vec::new())).collect::<Vec<_>>());
        self.negotiate(nets, ROUNDS);
        self.settle_fights(nets);
        self.mend(nets);
        // One or two that are left over are no reason to give up what all others gained.
        if (missing + 1..=missing + FEW).contains(&self.missing()) {
            self.make_room_singly(nets, nets, &|r| r.missing());
            self.costs.conflict = f32::INFINITY;
        }
        self.price_these(nets);
        self.improve(nets, None);
        self.mend(nets);
        let (now, open) = (self.cost(), self.missing());
        self.say(|| format!("fought once more: {} nets, {before:.0} to {now:.0}, {vias} to {} vias, {missing} missing to {open}", wishes.len(), self.via_count()));
        if open > missing || open == missing && now >= before {
            self.restore(old);
            self.price_these(nets);
        }
    }

    fn via_count(&self) -> usize {
        let sheet = self.maps.grid.sheet as u32;
        let wires = self.routes.iter().flat_map(|r| &r.wires);
        wires.map(|w| w.nodes.windows(2).filter(|n| n[0] / sheet != n[1] / sheet).count()).sum()
    }
}

fn sum(route: &NetRoute) -> f64 {
    route.wires.iter().map(|w| f64::from(w.cost)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Task;
    use ecad_board::Board;
    use ecad_compute::Watch;
    use ecad_rules::Rules;
    use ecad_shape::Places;

    #[test]
    fn who_loses_less_by_it_goes_around() {
        // A wall with a gap at y = 20 and one at y = 8. A could take either, for B the upper one is far away.
        let pad = |i: usize, (x, y): (f64, f64), size: (f64, f64), kind: &str, net: &str| {
            format!(r#"(footprint "P" (layer "F.Cu") (uuid "f{i}") (at {x} {y}) (pad "1" {kind} rect (at 0 0) (size {} {}) {net} (uuid "p{i}")))"#, size.0, size.1)
        };
        let own = |net: &str| format!(r#"(layers "F.Cu") (net "{net}")"#);
        let wall = r#"(drill 0.2) (layers "*.Cu")"#;
        let parts = [
            pad(0, (2.0, 14.5), (1.0, 1.0), "smd", &own("A")),
            pad(1, (18.0, 14.5), (1.0, 1.0), "smd", &own("A")),
            pad(2, (2.0, 21.0), (1.0, 1.0), "smd", &own("B")),
            pad(3, (18.0, 21.0), (1.0, 1.0), "smd", &own("B")),
            pad(4, (10.0, 3.65), (0.4, 7.9), "thru_hole", wall),
            pad(5, (10.0, 14.0), (0.4, 11.2), "thru_hole", wall),
            pad(6, (10.0, 22.4), (0.4, 4.0), "thru_hole", wall),
        ];
        let board = Board::parse(format!(
            r#"(kicad_pcb (version 20260710) (generator "x")
            (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (gr_rect (start 0 0) (end 20 24) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts")){})"#,
            parts.concat()
        ))
        .unwrap();
        let places = Places::new(&board);
        let task = Task::new(&board, &Rules::load(&board, &places), &places);
        let watch = Watch::default();
        let mut router = Router::new(&task, task.grid_step(), &watch);
        router.costs.conflict = f32::INFINITY;
        let nets = ["A", "B"].map(|n| (0..task.nets.len() as u32).find(|&i| board.nets[task.on_board(i) as usize] == n).unwrap());
        for net in nets {
            router.route(&[(net, Vec::new())]);
        }
        assert_eq!(router.missing(), 0);
        router.price_these(&nets);
        let (before, long) = (router.cost(), router.length_of(nets[0]));
        assert_eq!(router.via_count(), 2);
        router.trade(&nets);
        assert_eq!((router.missing(), nets.iter().flat_map(|&n| router.fights(n)).sum::<u32>()), (0, 0));
        let now = router.length_of(nets[0]);
        assert!(router.cost() < before && router.via_count() == 0 && now > long, "{before} to {}, {long:?} to {now:?}", router.cost());
    }
}
