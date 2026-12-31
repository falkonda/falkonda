//! Which of its places each net gets, so that all needles have room beside each other.

use crate::spots::Place;
use crate::{Machine, Needle, On, Probe, Wish, wanted};
use ecad_board::{Layer, NetId};
use ecad_geom::{Nm, Pt};
use ecad_roles::NetKind;
use std::collections::{BTreeMap, HashMap};

/// The largest needles want this much.
const WIDE: Nm = 2_093_000;
/// So often all nets may choose again.
const ROUNDS: usize = 6;

pub(crate) struct Chosen<'a> {
    wish: &'a Wish,
    /// By net, the best first.
    places: BTreeMap<NetId, Vec<Place>>,
    taken: BTreeMap<NetId, Vec<Probe>>,
    /// What stands where, in squares as wide as the largest needles need.
    grid: HashMap<(Layer, i32, i32), Vec<(Pt, NetId)>>,
}

fn square(p: Pt) -> (i32, i32) {
    (p.x.div_euclid(WIDE), p.y.div_euclid(WIDE))
}

fn between(a: Pt, b: Pt) -> f64 {
    (a - b).vec().length()
}

impl<'a> Chosen<'a> {
    pub fn new(wish: &'a Wish, nets: &[NetId], all: Vec<Place>) -> Chosen<'a> {
        let mut places: BTreeMap<NetId, Vec<Place>> = nets.iter().map(|n| (*n, Vec::new())).collect();
        for p in all {
            places.entry(p.probe.net).or_default().push(p);
        }
        places.values_mut().for_each(|p| p.sort_by(|a, b| a.cost.total_cmp(&b.cost)));
        Chosen { wish, places, taken: BTreeMap::new(), grid: HashMap::new() }
    }

    pub fn has(&self, net: NetId) -> bool {
        self.count(net) > 0
    }

    pub fn count(&self, net: NetId) -> usize {
        self.taken.get(&net).map_or(0, Vec::len)
    }

    /// Needles near a place, each with its net and how far it is.
    fn near(&self, side: Layer, at: Pt) -> impl Iterator<Item = (NetId, f64)> + '_ {
        let (x, y) = square(at);
        let squares = (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (side, x + i, y + j)));
        squares.filter_map(|s| self.grid.get(&s)).flatten().map(move |(p, n)| (*n, between(*p, at)))
    }

    /// What there is against one more needle here: nothing where the largest fit, and no end where none does.
    pub fn crowd(&self, p: &Probe) -> f64 {
        let mut out = 0.0;
        for (_, d) in self.near(p.side, p.at) {
            if d < f64::from(self.wish.apart) {
                return f64::INFINITY;
            }
            if self.wish.machine == Machine::Bed && d < f64::from(WIDE) {
                out += 1.0 + (f64::from(WIDE) - d) / 1e6;
            }
        }
        out
    }

    pub fn is_near_own(&self, net: NetId, at: Pt, far: Nm) -> bool {
        self.taken.get(&net).is_some_and(|all| all.iter().any(|p| between(p.at, at) < f64::from(far)))
    }

    pub fn take(&mut self, p: Probe) {
        let (x, y) = square(p.at);
        self.grid.entry((p.side, x, y)).or_default().push((p.at, p.net));
        self.taken.entry(p.net).or_default().push(p);
    }

    fn leave(&mut self, net: NetId) -> Option<Probe> {
        let p = self.taken.get_mut(&net)?.pop()?;
        let (x, y) = square(p.at);
        if let Some(all) = self.grid.get_mut(&(p.side, x, y)) {
            all.retain(|o| *o != (p.at, net));
        }
        Some(p)
    }

    fn best(&self, net: NetId) -> Option<(f64, Probe)> {
        let all = self.places.get(&net)?.iter().map(|p| (p.cost + self.crowd(&p.probe), &p.probe));
        let best = all.filter(|p| p.0.is_finite()).min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((best.0, best.1.clone()))
    }

    /// One needle for each net that has a place.
    pub fn each_one(&mut self) {
        let mut nets: Vec<NetId> = self.places.iter().filter(|p| !p.1.is_empty()).map(|p| *p.0).collect();
        // Who has the fewest places chooses first.
        nets.sort_by_key(|n| (self.places[n].len(), *n));
        for _ in 0..ROUNDS {
            let mut is_new = false;
            for &net in &nets {
                let old = self.leave(net);
                let new = self.best(net).map(|b| b.1).or_else(|| self.push_away(net));
                is_new |= new != old;
                if let Some(p) = new {
                    self.take(p);
                }
            }
            if !is_new {
                break;
            }
        }
    }

    /// Makes room for a net by sending those in its way to other places of theirs.
    fn push_away(&mut self, net: NetId) -> Option<Probe> {
        let least = f64::from(self.wish.apart);
        let places: Vec<Probe> = self.places.get(&net)?.iter().map(|p| p.probe.clone()).collect();
        for p in places {
            let mut others: Vec<NetId> = self.near(p.side, p.at).filter(|o| o.1 < least).map(|o| o.0).collect();
            others.sort();
            others.dedup();
            let old: Vec<Probe> = others.iter().filter_map(|n| self.leave(*n)).collect();
            self.take(p.clone());
            let mut moved = Vec::new();
            for &n in &others {
                let Some((_, q)) = self.best(n) else { break };
                self.take(q);
                moved.push(n);
            }
            let is_done = moved.len() == others.len();
            self.leave(net);
            if is_done {
                return Some(p);
            }
            moved.into_iter().for_each(|n| _ = self.leave(n));
            old.into_iter().for_each(|q| self.take(q));
        }
        None
    }

    /// Grounds and supplies get more needles, spread over the board.
    pub fn more(&mut self, kind: impl Fn(NetId) -> NetKind) {
        let nets: Vec<NetId> = self.places.keys().copied().collect();
        for net in nets {
            while (1..wanted(self.wish.machine, kind(net))).contains(&self.count(net)) {
                let own: Vec<Pt> = self.taken[&net].iter().map(|p| p.at).collect();
                let far = |p: &Probe| own.iter().map(|o| between(*o, p.at)).fold(f64::INFINITY, f64::min);
                let free = self.places[&net].iter().map(|p| &p.probe).filter(|p| self.crowd(p).is_finite());
                // Where a thick one fits, and then the farthest.
                let rank = |p: &Probe| (self.crowd(p) == 0.0, far(p));
                let better = |a: &&Probe, b: &&Probe| {
                    let (a, b) = (rank(a), rank(b));
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
                };
                let Some(next) = free.max_by(better).cloned() else { break };
                self.take(next);
            }
        }
    }

    /// All of them, each with the largest needle that has room.
    pub fn done(self) -> Vec<Probe> {
        let mut all: Vec<Probe> = self.taken.into_values().flatten().collect();
        all.sort_by_key(|p| (p.net, !matches!(p.on, On::Spot(_)), p.at.x, p.at.y));
        if self.wish.machine == Machine::Flying {
            return all;
        }
        let mut close: Vec<(usize, usize, f64)> = Vec::new();
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                let d = between(all[i].at, all[j].at);
                if all[i].side == all[j].side && d < f64::from(WIDE) {
                    close.push((i, j, d));
                }
            }
        }
        let mut sizes = vec![Needle::Mil100; all.len()];
        loop {
            let mut tight = vec![0; all.len()];
            for &(i, j, d) in &close {
                if d < f64::from(sizes[i].apart(sizes[j])) {
                    tight[i] += 1;
                    tight[j] += 1;
                }
            }
            // The one that is in most ways gets finer.
            let worst = (0..all.len()).filter(|i| tight[*i] > 0 && sizes[*i] > Needle::Mil50).max_by_key(|i| (tight[*i], sizes[*i]));
            let Some(i) = worst else { break };
            sizes[i] = if sizes[i] == Needle::Mil100 { Needle::Mil75 } else { Needle::Mil50 };
        }
        all.iter_mut().zip(sizes).for_each(|(p, s)| p.needle = Some(s));
        all
    }
}
