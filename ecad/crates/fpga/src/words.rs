//! Puts a design into words: cells that do alike for the bits of one number come to stand side by side, so that one
//! step works all of them out at once. Nothing in here changes what comes out, only how quickly.

use crate::design::*;
use crate::simplify::{Simple, ordered};
use std::collections::HashMap;
use std::ops::Range;

/// Where a net is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub word: u32,
    pub bit: u8,
}

/// Bits that are taken from one word, turned to the left.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Piece {
    pub word: u32,
    pub turn: u8,
    pub mask: u64,
}

/// A word put together from others.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Gather {
    /// Mostly it is one piece, so the first has its place here; the others follow in the list.
    pub one: Piece,
    pub first: u32,
    pub count: u32,
    /// Bits that are always high.
    pub ones: u64,
}

fn all_of<'a>(gather: &'a Gather, pieces: &'a [Piece]) -> impl Iterator<Item = &'a Piece> {
    std::iter::once(&gather.one).chain(&pieces[gather.first as usize..(gather.first + gather.count) as usize])
}

/// A table for itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Single {
    pub words: [u32; 4],
    pub bits: [u8; 4],
    pub table: u16,
    pub to: u8,
}

/// The tables of up to 64 cells: for each state of the inputs but the last a word, and what the last one turns
/// round in it.
pub(crate) type Tables = [[u64; 2]; 8];

#[derive(Clone, Debug)]
pub(crate) enum Op {
    Wide { from: [Gather; 4], inputs: u8, tables: u32 },
    Singles { first: u32, count: u32 },
    Carries { a: Gather, b: Gather, carry: Gather, mask: u64 },
    /// Signed: how far each number has to be pushed up so that its highest bit is the sign.
    Product { a: Gather, b: Gather, up: [Option<u8>; 2], count: u8 },
    Sum { a: Gather, b: Gather, carry: Gather, count: u8 },
    Latch { from: Gather, open: Gather, mask: u64 },
    Read { port: u32 },
    /// Flip-flops that are set back at once.
    Clear { bank: u32 },
}

/// Flip-flops with the same clock, enable and reset.
#[derive(Clone, Debug)]
pub(crate) struct Bank {
    pub from: Gather,
    /// Always enabled without.
    pub enable: Option<Place>,
    pub reset: Option<Place>,
    pub how: Reset,
    pub sets: u64,
    pub mask: u64,
    pub to: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct PortPlan {
    pub memory: u32,
    pub enable: Gather,
    /// How the enables have to be.
    pub all: u64,
    /// In bits.
    pub address: Gather,
    /// Of a port that reads: the word that it gives, its lines and the reset of them.
    pub to: u32,
    pub lines: u64,
    pub clear: Option<Place>,
    /// Of a port that writes.
    pub data: Gather,
    pub mask: Gather,
    pub writes: bool,
}

/// What happens at an edge: its flip-flops and ports have numbers that follow on each other.
#[derive(Clone, Debug)]
pub(crate) struct Domain {
    pub banks: Range<u32>,
    pub ports: Range<u32>,
    /// The number of the first bank among what can be marked, a multiple of 64. The ports come right behind.
    pub mark: u32,
}

/// A net that flip-flops take as their clock.
#[derive(Clone, Debug)]
pub(crate) struct ClockNet {
    pub place: Place,
    pub rises: Option<u32>,
    pub falls: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) words: usize,
    places: Vec<Option<Place>>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) singles: Vec<Single>,
    pub(crate) tables: Vec<Tables>,
    pub(crate) ops: Vec<Op>,
    /// The word that each step gives.
    pub(crate) to: Vec<u32>,
    pub(crate) banks: Vec<Bank>,
    pub(crate) ports: Vec<PortPlan>,
    pub(crate) domains: Vec<Domain>,
    pub(crate) clocks: Vec<ClockNet>,
    /// For each word, who has to look when which of its bits change.
    pub(crate) readers: Vec<(u64, u32)>,
    pub(crate) readers_of: Vec<Range<u32>>,
    /// For each memory the marks of those that read it.
    pub(crate) memory_readers: Vec<Vec<u32>>,
    /// Marks from here on are for clock nets, then come the pins and the nets that steer clocks.
    pub(crate) special: u32,
    pub(crate) marks: u32,
    pub simple: Simple,
}

/// Cells that are worked out together.
type Group = Vec<u32>;

/// What can be told of a table apart from its data: its truth, and the nets that many share.
type Key = (u16, [Net; 4]);

/// More cells than this have a net in common: then it steers, and is no data.
const STEERS: usize = 7;

struct Finder<'a> {
    design: &'a Design,
    /// Inputs and tables in the order that makes those of one number alike.
    luts: Vec<(Lut, Key)>,
    chains: Vec<Vec<u32>>,
    /// Who drives a net.
    lut_of: HashMap<Net, u32>,
    flip_of: HashMap<Net, u32>,
    /// Which tables, and which flip-flops by their data, take a net.
    luts_from: Vec<Vec<u32>>,
    flips_from: Vec<Vec<u32>>,
    /// Steps of the search for ways round: tables, chains, sums, products; and where each leads to.
    next: Vec<Vec<u32>>,
    group_of: Vec<u32>,
    groups: Vec<Group>,
    seen: Vec<u32>,
    round: u32,
    flip_rows: Vec<Vec<u32>>,
    has_row: Vec<bool>,
}

const NONE: u32 = u32::MAX;

/// How flip-flops are steered. Only those that are alike in this can stand in one word.
type Steering = (Edge, Net, Net, Reset);

fn steering(flip: &Flip) -> Steering {
    (flip.edge, flip.enable, flip.reset, if flip.reset == LOW { Reset::Enabled } else { flip.how })
}

/// The first `count` numbers in every order.
fn orders(count: usize) -> &'static [[usize; 4]] {
    const ALL: [[usize; 4]; 24] = [
        [0, 1, 2, 3], [1, 0, 2, 3], [0, 2, 1, 3], [1, 2, 0, 3], [2, 0, 1, 3], [2, 1, 0, 3],
        [0, 1, 3, 2], [1, 0, 3, 2], [0, 2, 3, 1], [1, 2, 3, 0], [2, 0, 3, 1], [2, 1, 3, 0],
        [0, 3, 1, 2], [1, 3, 0, 2], [0, 3, 2, 1], [1, 3, 2, 0], [2, 3, 0, 1], [2, 3, 1, 0],
        [3, 0, 1, 2], [3, 1, 0, 2], [3, 0, 2, 1], [3, 1, 2, 0], [3, 2, 0, 1], [3, 2, 1, 0],
    ];
    &ALL[..[1, 1, 2, 6, 24][count]]
}

fn inputs(lut: &Lut) -> usize {
    lut.from.iter().rposition(|n| *n != LOW).map_or(0, |k| k + 1)
}

impl<'a> Finder<'a> {
    fn new(design: &'a Design) -> Finder<'a> {
        let nets = design.nets as usize;
        let mut count = vec![0usize; nets];
        design.luts.iter().flat_map(|l| l.from).for_each(|n| count[n as usize] += 1);
        // What drives a net tells inputs apart that are worth the same.
        let mut kind = vec![0u8; nets];
        design.carries.iter().for_each(|c| kind[c.to as usize] = 1);
        design.flips.iter().for_each(|f| kind[f.to as usize] = 2);
        design.luts.iter().for_each(|l| kind[l.to as usize] = 3);
        let alike = |lut: &Lut| {
            let best = orders(inputs(lut)).iter().map(|order| {
                let from = order.map(|k| lut.from[k]);
                let steers = from.map(|n| if n != LOW && count[n as usize] >= STEERS { n } else { LOW });
                ((ordered(lut.table, *order), steers), from.map(|n| kind[n as usize]), from)
            });
            let ((table, steers), _, from) = best.min().unwrap_or(((lut.table, [LOW; 4]), [0; 4], lut.from));
            (Lut { from, table, to: lut.to }, (table, steers))
        };
        let luts: Vec<(Lut, Key)> = design.luts.iter().map(alike).collect();
        let mut luts_from = vec![Vec::new(); nets];
        for (k, (lut, _)) in luts.iter().enumerate() {
            lut.from.iter().filter(|n| **n > HIGH).for_each(|n| luts_from[*n as usize].push(k as u32));
        }
        let mut flips_from = vec![Vec::new(); nets];
        design.flips.iter().enumerate().for_each(|(k, f)| flips_from[f.from as usize].push(k as u32));
        let chains = chains(design);
        let (l, c, s) = (luts.len(), chains.len(), design.sums.len());
        let all = l + c + s + design.products.len();
        // Who works with a net, as steps.
        let mut users: Vec<Vec<u32>> = luts_from.clone();
        for (k, chain) in chains.iter().enumerate() {
            let first = design.carries[chain[0] as usize].carry;
            let nets = chain.iter().flat_map(|c| design.carries[*c as usize].from).chain([first]);
            nets.for_each(|n| users[n as usize].push((l + k) as u32));
        }
        for (k, sum) in design.sums.iter().enumerate() {
            sum.a.iter().chain(&sum.b).chain([&sum.carry]).for_each(|n| users[*n as usize].push((l + c + k) as u32));
        }
        for (k, product) in design.products.iter().enumerate() {
            product.a.iter().chain(&product.b).for_each(|n| users[*n as usize].push((l + c + s + k) as u32));
        }
        let mut next: Vec<Vec<u32>> = Vec::with_capacity(all);
        luts.iter().for_each(|(lut, _)| next.push(users[lut.to as usize].clone()));
        let many = |nets: &mut dyn Iterator<Item = Net>| {
            let mut to: Vec<u32> = nets.flat_map(|n| users[n as usize].iter().copied()).collect();
            to.sort_unstable();
            to.dedup();
            to
        };
        chains.iter().enumerate().for_each(|(k, c)| {
            let mut to = many(&mut c.iter().map(|c| design.carries[*c as usize].to));
            to.retain(|t| *t != (l + k) as u32);
            next.push(to);
        });
        design.sums.iter().for_each(|s| next.push(many(&mut s.to.iter().copied())));
        design.products.iter().for_each(|p| next.push(many(&mut p.to.iter().copied())));
        Finder {
            lut_of: luts.iter().enumerate().map(|(k, l)| (l.0.to, k as u32)).collect(),
            flip_of: design.flips.iter().enumerate().map(|(k, f)| (f.to, k as u32)).collect(),
            design,
            luts,
            chains,
            luts_from,
            flips_from,
            next,
            group_of: vec![NONE; all],
            groups: Vec::new(),
            seen: vec![0; all],
            round: 0,
            flip_rows: Vec::new(),
            has_row: vec![false; design.flips.len()],
        }
    }

    /// Whether one of these works with what another one gives, be it through others.
    fn is_round(&mut self, group: &[u32]) -> bool {
        self.round += 1;
        let round = self.round;
        let mut next: Vec<u32> = group.iter().flat_map(|k| self.next[*k as usize].iter().copied()).collect();
        let is_own: Vec<u32> = {
            let mut own = group.to_vec();
            own.sort_unstable();
            own
        };
        while let Some(k) = next.pop() {
            if std::mem::replace(&mut self.seen[k as usize], round) == round {
                continue;
            }
            if is_own.binary_search(&k).is_ok() {
                return true;
            }
            match self.group_of[k as usize] {
                NONE => next.extend(&self.next[k as usize]),
                // The others of its group are worked out with it.
                group => {
                    for k in &self.groups[group as usize] {
                        self.seen[*k as usize] = round;
                        next.extend(&self.next[*k as usize]);
                    }
                }
            }
        }
        false
    }

    /// Makes groups of tables that stand in this order, if they aren't in one, and gives rows of nets that
    /// look like numbers because of them.
    fn take(&mut self, luts: Vec<u32>, rows: &mut Vec<Vec<Net>>) {
        let mut luts: Vec<u32> = luts;
        let mut own = std::collections::HashSet::new();
        luts.retain(|k| self.group_of[*k as usize] == NONE && own.insert(*k));
        for part in luts.chunks(64) {
            if part.len() < 2 || self.is_round(part) {
                continue;
            }
            for k in part {
                self.group_of[*k as usize] = self.groups.len() as u32;
            }
            self.groups.push(part.to_vec());
            rows.push(part.iter().map(|k| self.luts[*k as usize].0.to).collect());
            for slot in 0..4 {
                let row: Vec<Net> = part.iter().map(|k| self.luts[*k as usize].0.from[slot]).collect();
                if row.iter().any(|n| *n != row[0]) {
                    rows.push(row);
                }
            }
        }
    }

    fn take_flips(&mut self, flips: Vec<u32>, rows: &mut Vec<Vec<Net>>) {
        let free: Vec<u32> = flips.into_iter().filter(|k| !std::mem::replace(&mut self.has_row[*k as usize], true)).collect();
        for part in free.chunks(64) {
            self.flip_rows.push(part.to_vec());
            rows.push(part.iter().map(|k| self.design.flips[*k as usize].to).collect());
            rows.push(part.iter().map(|k| self.design.flips[*k as usize].from).collect());
        }
    }

    /// Goes from rows of nets that are numbers to the cells on both sides of them, and on from there.
    fn spread(&mut self, mut rows: Vec<Vec<Net>>) {
        let mut at = 0;
        while at < rows.len() {
            let row = std::mem::take(&mut rows[at]);
            at += 1;
            let mut luts: Vec<((Key, usize), Vec<u32>)> = Vec::new();
            let mut flips: Vec<((Steering, usize), Vec<u32>)> = Vec::new();
            fn put<K: PartialEq>(all: &mut Vec<(K, Vec<u32>)>, key: K, one: u32) {
                match all.iter_mut().find(|a| a.0 == key) {
                    Some(own) => own.1.push(one),
                    None => all.push((key, vec![one])),
                }
            }
            for net in row.iter().filter(|n| **n > HIGH) {
                if let Some(k) = self.lut_of.get(net).filter(|k| self.group_of[**k as usize] == NONE) {
                    put(&mut luts, (self.luts[*k as usize].1, 4), *k);
                }
                if let Some(k) = self.flip_of.get(net).filter(|k| !self.has_row[**k as usize]) {
                    put(&mut flips, (steering(&self.design.flips[*k as usize]), 0), *k);
                }
                let users = &self.luts_from[*net as usize];
                for k in users.iter().filter(|k| users.len() < STEERS && self.group_of[**k as usize] == NONE) {
                    let (lut, key) = &self.luts[*k as usize];
                    let slot = lut.from.iter().position(|n| n == net).unwrap_or(0);
                    put(&mut luts, (*key, slot), *k);
                }
                for k in self.flips_from[*net as usize].iter().filter(|k| !self.has_row[**k as usize]) {
                    put(&mut flips, (steering(&self.design.flips[*k as usize]), 1), *k);
                }
            }
            luts.into_iter().filter(|l| l.1.len() > 1).for_each(|(_, own)| self.take(own, &mut rows));
            flips.into_iter().filter(|f| f.1.len() > 1).for_each(|(_, own)| self.take_flips(own, &mut rows));
        }
    }

    fn find(&mut self) {
        let design = self.design;
        let mut rows: Vec<Vec<Net>> = Vec::new();
        for chain in &self.chains {
            // Which number is which the chip doesn't care about, so they are told apart by what drives them.
            let sign = |net: Net| match (self.lut_of.get(&net), self.flip_of.get(&net)) {
                (Some(k), _) => (3, Some(self.luts[*k as usize].1), None),
                (_, Some(k)) => (2, None, Some(steering(&design.flips[*k as usize]))),
                _ => (i32::from(net > HIGH), None, None),
            };
            let (mut a, mut b): (Vec<Net>, Vec<Net>) = (Vec::new(), Vec::new());
            for cell in chain {
                let [mut one, mut two] = design.carries[*cell as usize].from;
                let is_turned = match (a.last(), b.last()) {
                    (Some(a), Some(b)) if sign(*a) != sign(*b) => sign(one) == sign(*b) || sign(two) == sign(*a),
                    _ => sign(one) < sign(two),
                };
                if is_turned {
                    std::mem::swap(&mut one, &mut two);
                }
                a.push(one);
                b.push(two);
            }
            rows.extend([chain.iter().map(|c| design.carries[*c as usize].to).collect(), a, b]);
        }
        rows.extend(design.sums.iter().flat_map(|s| [&s.a, &s.b, &s.to]).cloned());
        rows.extend(design.products.iter().flat_map(|p| [&p.a, &p.b, &p.to]).cloned());
        for port in design.memories.iter().flat_map(|m| &m.ports) {
            rows.push(port.data.iter().map(|d| d.0).collect());
            rows.push(port.address.iter().map(|a| a.0).collect());
        }
        self.spread(rows);
        // Then tables that are alike, the most first.
        let mut alike: HashMap<Key, Vec<u32>> = HashMap::new();
        for (k, (_, key)) in self.luts.iter().enumerate() {
            if self.group_of[k] == NONE {
                alike.entry(*key).or_default().push(k as u32);
            }
        }
        let mut alike: Vec<(Key, Vec<u32>)> = alike.into_iter().filter(|a| a.1.len() > 3).collect();
        alike.sort_by_key(|(key, own)| (std::cmp::Reverse(own.len()), *key));
        for (_, own) in alike {
            let mut rows = Vec::new();
            self.take(own, &mut rows);
            self.spread(rows);
        }
        let mut left: HashMap<Steering, Vec<u32>> = HashMap::new();
        for (k, flip) in design.flips.iter().enumerate() {
            if !self.has_row[k] {
                left.entry(steering(flip)).or_default().push(k as u32);
            }
        }
        let mut left: Vec<_> = left.into_iter().collect();
        left.sort_by_key(|l| l.0);
        for (_, own) in left {
            self.take_flips(own, &mut Vec::new());
        }
    }

    /// Puts every step into an order in which each stands behind those that it needs, as far as there is one,
    /// and the tables that are left into groups.
    fn order(&mut self) -> Vec<Group> {
        for k in 0..self.next.len() {
            if self.group_of[k] == NONE {
                self.group_of[k] = self.groups.len() as u32;
                self.groups.push(vec![k as u32]);
            }
        }
        let count = self.groups.len();
        let mut next: Vec<Vec<u32>> = Vec::with_capacity(count);
        for (k, group) in self.groups.iter().enumerate() {
            let mut to: Vec<u32> = group.iter().flat_map(|k| self.next[*k as usize].iter().map(|n| self.group_of[*n as usize])).collect();
            to.sort_unstable();
            to.dedup();
            to.retain(|t| *t != k as u32);
            next.push(to);
        }
        let mut waits = vec![0u32; count];
        next.iter().flatten().for_each(|n| waits[*n as usize] += 1);
        let mut level = vec![0u32; count];
        let mut ready: Vec<u32> = (0..count as u32).filter(|k| waits[*k as usize] == 0).collect();
        let (mut at, mut done, mut stuck) = (0, vec![false; count], 0);
        while ready.len() < count || at < ready.len() {
            if at == ready.len() {
                // They go round in a circle: one of them has to be the first.
                while done[stuck] || waits[stuck] == 0 {
                    stuck += 1;
                }
                waits[stuck] = 0;
                ready.push(stuck as u32);
            }
            let k = ready[at] as usize;
            at += 1;
            done[k] = true;
            for n in &next[k] {
                let n = *n as usize;
                if waits[n] > 0 {
                    level[n] = level[n].max(level[k] + 1);
                    waits[n] -= 1;
                    if waits[n] == 0 {
                        ready.push(n as u32);
                    }
                }
            }
        }
        let tables = self.luts.len() as u32;
        let mut out: Vec<(u32, u32, Group)> = Vec::new();
        let mut alone: Vec<(u32, [Net; 4], u32)> = Vec::new();
        for (k, group) in std::mem::take(&mut self.groups).into_iter().enumerate() {
            if group.len() < 4 && group[0] < tables {
                alone.extend(group.iter().map(|l| {
                    let mut from = self.luts[*l as usize].0.from;
                    from.sort_unstable_by(|a, b| b.cmp(a));
                    (level[k], from, *l)
                }));
            } else {
                out.push((level[k], group[0], group));
            }
        }
        // Those of one step can't need each other.
        alone.sort_unstable();
        for same in alone.chunk_by(|a, b| a.0 == b.0) {
            out.extend(same.chunks(TOGETHER).map(|own| (own[0].0, own[0].2, own.iter().map(|a| a.2).collect())));
        }
        out.sort_unstable_by_key(|o| (o.0, o.1));
        out.into_iter().map(|o| o.2).collect()
    }
}

/// So many tables that have little in common are worked out together.
const TOGETHER: usize = 12;

/// Carries that lead into each other, at most so many that the sum of their numbers fits into a word.
fn chains(design: &Design) -> Vec<Vec<u32>> {
    let of: HashMap<Net, u32> = design.carries.iter().enumerate().map(|(k, c)| (c.to, k as u32)).collect();
    let mut next = vec![NONE; design.carries.len()];
    let mut is_first = vec![true; design.carries.len()];
    for (k, carry) in design.carries.iter().enumerate() {
        if let Some(before) = of.get(&carry.carry).filter(|b| next[**b as usize] == NONE && **b != k as u32) {
            next[*before as usize] = k as u32;
            is_first[k] = false;
        }
    }
    let mut out = Vec::new();
    let mut is_in = vec![false; next.len()];
    // Beginning with those that have none before them; a circle has none, and is cut anywhere.
    let firsts = (0..next.len()).filter(|k| is_first[*k]).chain(0..next.len()).collect::<Vec<_>>();
    for first in firsts {
        let (mut chain, mut k) = (Vec::new(), first as u32);
        while k != NONE && !std::mem::replace(&mut is_in[k as usize], true) {
            chain.push(k);
            k = next[k as usize];
        }
        out.extend(chain.chunks(63).map(<[u32]>::to_vec));
    }
    out
}

impl Plan {
    /// Where a net is, or else its level, which never changes.
    pub fn place(&self, net: Net) -> Result<Place, bool> {
        let net = self.simple.of(net);
        self.places[net as usize].ok_or(net == HIGH)
    }

    fn put(&mut self, nets: impl IntoIterator<Item = (Net, u8)>) -> u32 {
        let word = self.words as u32;
        self.words += 1;
        for (net, bit) in nets {
            if net > HIGH {
                self.places[net as usize] = Some(Place { word, bit });
            }
        }
        word
    }

    /// A word of nets, each with its bit.
    fn gather(&mut self, nets: impl IntoIterator<Item = (Net, u8)>) -> Gather {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut ones = 0;
        for (net, bit) in nets {
            match self.places[net as usize] {
                Some(place) => {
                    let turn = (bit.wrapping_sub(place.bit)) & 63;
                    match pieces.iter_mut().find(|p| p.word == place.word && p.turn == turn) {
                        Some(own) => own.mask |= 1 << bit,
                        None => pieces.push(Piece { word: place.word, turn, mask: 1 << bit }),
                    }
                }
                None if net == HIGH => ones |= 1 << bit,
                None => {}
            }
        }
        let first = self.pieces.len() as u32;
        let one = pieces.first().copied().unwrap_or_default();
        self.pieces.extend(pieces.iter().skip(1));
        Gather { one, first, count: pieces.len().saturating_sub(1) as u32, ones }
    }

    fn bit(&mut self, net: Net) -> Gather {
        self.gather([(net, 0)])
    }

    fn place_or(&self, net: Net, usual: Net) -> Option<Place> {
        match net {
            _ if net == usual => None,
            // The first two words never change.
            LOW | HIGH => Some(Place { word: net, bit: 0 }),
            _ => self.places[net as usize],
        }
    }

    /// Chooses the order of the inputs of each table so that they are quickly put together. Gives them, the tables,
    /// and the count of pieces.
    fn sorted(&self, luts: &[Lut], count: usize) -> ([Vec<(Net, u8)>; 4], [u64; 16], usize) {
        let mut known: [Vec<(u32, u8)>; 4] = Default::default();
        let mut tables = [0u64; 16];
        let mut from: [Vec<(Net, u8)>; 4] = Default::default();
        for (bit, lut) in luts.iter().enumerate() {
            let source = |net: Net| self.places[net as usize].map(|p| (p.word, (bit as u8).wrapping_sub(p.bit) & 63));
            let price = |order: &[usize; 4]| -> usize {
                (0..count).filter(|k| source(lut.from[order[*k]]).is_some_and(|s| !known[*k].contains(&s))).count()
            };
            let order = *orders(count).iter().min_by_key(|o| price(o)).unwrap_or(&[0, 1, 2, 3]);
            for k in 0..count {
                let net = lut.from[order[k]];
                from[k].push((net, bit as u8));
                if let Some(own) = source(net).filter(|s| !known[k].contains(s)) {
                    known[k].push(own);
                }
            }
            let table = ordered(lut.table, order);
            tables.iter_mut().enumerate().for_each(|(k, t)| *t |= u64::from(table >> k & 1) << bit);
        }
        (from, tables, known.iter().map(Vec::len).sum())
    }

    /// Tables side by side.
    fn wide(&mut self, luts: &[Lut]) -> Op {
        let count = luts.iter().map(inputs).max().unwrap_or(0);
        let (from, tables, pieces) = self.sorted(luts, count);
        // By the time of each, roughly.
        if pieces * 3 + (2 << count) + 4 > luts.len() * 9 {
            let first = self.singles.len() as u32;
            for (bit, lut) in luts.iter().enumerate() {
                // Inputs that never change read a bit that is always low.
                let places = lut.from.map(|n| self.places[n as usize].unwrap_or(Place { word: 0, bit: 0 }));
                self.singles.push(Single { words: places.map(|p| p.word), bits: places.map(|p| p.bit), table: lut.table, to: bit as u8 });
            }
            return Op::Singles { first, count: luts.len() as u32 };
        }
        let from = from.map(|own| self.gather(own));
        // The last input chooses between the two halves.
        let half = if count == 0 { 1 } else { 1 << (count - 1) };
        let own: Tables = std::array::from_fn(|k| if k < half { [tables[k], tables[k] ^ tables[(k + half) & 15]] } else { [0; 2] });
        self.tables.push(own);
        Op::Wide { from, inputs: count as u8, tables: self.tables.len() as u32 - 1 }
    }

    pub fn new(simple: Simple) -> Plan {
        let design = simple.design.clone();
        let mut finder = Finder::new(&design);
        finder.find();
        let groups = finder.order();
        let mut plan = Plan {
            // One that stays low and one that stays high.
            words: 2,
            places: vec![None; design.nets as usize],
            pieces: Vec::new(),
            singles: Vec::new(),
            tables: Vec::new(),
            ops: Vec::new(),
            to: Vec::new(),
            banks: Vec::new(),
            ports: Vec::new(),
            domains: Vec::new(),
            clocks: Vec::new(),
            readers: Vec::new(),
            readers_of: Vec::new(),
            memory_readers: vec![Vec::new(); design.memories.len()],
            special: 0,
            marks: 0,
            simple,
        };

        // First a place for every net.
        let levels: Vec<Net> = design.pads.iter().filter_map(|p| p.level).collect();
        for part in levels.chunks(64) {
            plan.put(part.iter().copied().zip(0..));
        }
        let made = design.clocks.iter().flat_map(|c| match c {
            Clock::Own { to, .. } => vec![*to],
            Clock::Loop(own) => own.to.iter().map(|t| t.0).chain(own.locked).collect(),
        });
        for part in made.collect::<Vec<_>>().chunks(64) {
            plan.put(part.iter().copied().zip(0..));
        }
        // Rows of flip-flops that are steered alike share words.
        let mut rows = std::mem::take(&mut finder.flip_rows);
        rows.sort_by_key(|r| (steering(&design.flips[r[0] as usize]), std::cmp::Reverse(r.len())));
        let mut words: Vec<Vec<u32>> = Vec::new();
        for same in rows.chunk_by(|a, b| steering(&design.flips[a[0] as usize]) == steering(&design.flips[b[0] as usize])) {
            let begin = words.len();
            for row in same {
                match words[begin..].iter_mut().find(|w| w.len() + row.len() <= 64) {
                    Some(word) => word.extend(row),
                    None => words.push(row.clone()),
                }
            }
        }
        let bank_words: Vec<u32> = words.iter().map(|w| plan.put(w.iter().map(|k| design.flips[*k as usize].to).zip(0..))).collect();
        let ports: Vec<(usize, &Port)> = design.memories.iter().enumerate().flat_map(|(k, m)| m.ports.iter().map(move |p| (k, p))).collect();
        let port_words: Vec<u32> = ports
            .iter()
            .map(|(_, p)| if matches!(p.does, Does::Reads { .. }) { plan.put(p.data.iter().copied()) } else { 0 })
            .collect();
        let latch_words: Vec<u32> = design.latches.iter().map(|l| plan.put([(l.to, 0)])).collect();
        let (l, c, s) = (finder.luts.len(), finder.chains.len(), design.sums.len());
        let many = |plan: &mut Plan, to: &[Net]| {
            let first = plan.words as u32;
            to.chunks(64).for_each(|part| {
                plan.put(part.iter().copied().zip(0..));
            });
            first
        };
        for group in &groups {
            let k = group[0] as usize;
            let word = if k < l {
                plan.put(group.iter().map(|k| finder.luts[*k as usize].0.to).zip(0..))
            } else if k < l + c {
                plan.put(finder.chains[k - l].iter().map(|c| design.carries[*c as usize].to).zip(0..))
            } else if k < l + c + s {
                many(&mut plan, &design.sums[k - l - c].to)
            } else {
                many(&mut plan, &design.products[k - l - c - s].to)
            };
            plan.to.push(word);
        }

        // Then the steps.
        for group in &groups {
            let k = group[0] as usize;
            let op = if k < l {
                let luts: Vec<Lut> = group.iter().map(|k| finder.luts[*k as usize].0).collect();
                plan.wide(&luts)
            } else if k < l + c {
                let cells: Vec<Carry> = finder.chains[k - l].iter().map(|c| design.carries[*c as usize]).collect();
                let pairs: Vec<Lut> = cells.iter().map(|c| Lut { from: [c.from[0], c.from[1], LOW, LOW], table: 0, to: c.to }).collect();
                let [a, b, ..] = plan.sorted(&pairs, 2).0.map(|own| plan.gather(own));
                Op::Carries { a, b, carry: plan.bit(cells[0].carry), mask: u64::MAX >> (64 - cells.len()) }
            } else if k < l + c + s {
                let sum = &design.sums[k - l - c];
                let (a, b) = (plan.gather(sum.a.iter().copied().zip(0..)), plan.gather(sum.b.iter().copied().zip(0..)));
                Op::Sum { a, b, carry: plan.bit(sum.carry), count: sum.to.len() as u8 }
            } else {
                let product = &design.products[k - l - c - s];
                let (a, b) = (plan.gather(product.a.iter().copied().zip(0..)), plan.gather(product.b.iter().copied().zip(0..)));
                let up = |k: usize, own: &[Net]| product.signed[k].then_some(64 - own.len() as u8);
                Op::Product { a, b, up: [up(0, &product.a), up(1, &product.b)], count: product.to.len() as u8 }
            };
            plan.ops.push(op);
        }
        for (latch, word) in design.latches.iter().zip(latch_words) {
            let op = Op::Latch { from: plan.bit(latch.from), open: plan.bit(latch.open), mask: 1 };
            plan.ops.push(op);
            plan.to.push(word);
        }

        // Flip-flops and ports, by the edge at which they work.
        let edge_of = |w: &Vec<u32>| design.flips[w[0] as usize].edge;
        let mut edges: Vec<Edge> = words.iter().map(edge_of).chain(ports.iter().filter_map(|p| p.1.edge)).collect();
        edges.sort_unstable();
        edges.dedup();
        for edge in &edges {
            let (first_bank, first_port) = (plan.banks.len() as u32, plan.ports.len() as u32);
            for (word, to) in words.iter().zip(&bank_words).filter(|w| edge_of(w.0) == *edge) {
                let flips: Vec<&Flip> = word.iter().map(|k| &design.flips[*k as usize]).collect();
                let from = plan.gather(flips.iter().map(|f| f.from).zip(0..));
                let sets = flips.iter().enumerate().fold(0, |s, (k, f)| s | u64::from(f.sets) << k);
                let (enable, reset) = (plan.place_or(flips[0].enable, HIGH), plan.place_or(flips[0].reset, LOW));
                plan.banks.push(Bank { from, enable, reset, how: flips[0].how, sets, mask: u64::MAX >> (64 - flips.len()), to: *to });
            }
            for ((memory, port), to) in ports.iter().zip(&port_words).filter(|p| p.0.1.edge == Some(*edge)) {
                let port = plan.port(*memory as u32, port, *to);
                plan.ports.push(port);
            }
            plan.domains.push(Domain { banks: first_bank..plan.banks.len() as u32, ports: first_port..plan.ports.len() as u32, mark: 0 });
        }
        for ((memory, port), to) in ports.iter().zip(&port_words).filter(|p| p.0.1.edge.is_none()) {
            let own = plan.port(*memory as u32, port, *to);
            if matches!(port.does, Does::Reads { .. }) {
                plan.ops.push(Op::Read { port: plan.ports.len() as u32 });
                plan.to.push(*to);
            }
            plan.ports.push(own);
        }
        for bank in 0..plan.banks.len() {
            if plan.banks[bank].how == Reset::AtOnce && plan.banks[bank].reset.is_some() {
                plan.ops.push(Op::Clear { bank: bank as u32 });
                plan.to.push(plan.banks[bank].to);
            }
        }
        plan.watch(&design, &edges);
        plan
    }

    fn port(&mut self, memory: u32, port: &Port, to: u32) -> PortPlan {
        let enable = self.gather(port.enable.iter().copied().zip(0..));
        let address = self.gather(port.address.iter().map(|(n, by)| (*n, by.trailing_zeros() as u8)));
        let all = if port.enable.is_empty() { 0 } else { u64::MAX >> (64 - port.enable.len()) };
        let lines = port.data.iter().fold(0, |l, d| l | 1 << d.1);
        let mut out = PortPlan { memory, enable, all, address, to, lines, clear: None, data: Gather::default(), mask: Gather::default(), writes: false };
        match &port.does {
            Does::Reads { clear } => out.clear = self.place_or(*clear, LOW),
            Does::Writes { mask } => {
                out.writes = true;
                out.data = self.gather(port.data.iter().copied());
                out.mask = self.gather(mask.iter().zip(&port.data).map(|(n, d)| (*n, d.1)));
            }
        }
        out
    }

    /// Writes down who has to look at what.
    fn watch(&mut self, design: &Design, edges: &[Edge]) {
        let mut readers: Vec<Vec<(u64, u32)>> = vec![Vec::new(); self.words];
        let pieces = std::mem::take(&mut self.pieces);
        let mut by = |gather: &Gather, mark: u32| {
            for piece in all_of(gather, &pieces).filter(|p| p.mask != 0) {
                readers[piece.word as usize].push((piece.mask.rotate_right(u32::from(piece.turn)), mark));
            }
        };
        let mut bits: Vec<(Place, u32)> = Vec::new();
        for (k, op) in self.ops.iter().enumerate() {
            let k = k as u32;
            match op {
                Op::Wide { from, .. } => from.iter().for_each(|g| by(g, k)),
                Op::Singles { first, count } => {
                    for single in &self.singles[*first as usize..(first + count) as usize] {
                        bits.extend(single.words.iter().zip(single.bits).filter(|w| *w.0 > 1).map(|(word, bit)| (Place { word: *word, bit }, k)));
                    }
                }
                Op::Carries { a, b, carry, .. } | Op::Sum { a, b, carry, .. } => [a, b, carry].into_iter().for_each(|g| by(g, k)),
                Op::Product { a, b, .. } => [a, b].into_iter().for_each(|g| by(g, k)),
                Op::Latch { from, open, .. } => [from, open].into_iter().for_each(|g| by(g, k)),
                Op::Read { port } => {
                    let port = &self.ports[*port as usize];
                    [&port.enable, &port.address].into_iter().for_each(|g| by(g, k));
                    self.memory_readers[port.memory as usize].push(k);
                }
                Op::Clear { bank } => bits.extend(self.banks[*bank as usize].reset.map(|r| (r, k))),
            }
        }
        let mut mark = (self.ops.len() as u32).next_multiple_of(64);
        for domain in &mut self.domains {
            domain.mark = mark;
            for bank in &self.banks[domain.banks.start as usize..domain.banks.end as usize] {
                by(&bank.from, mark);
                bits.extend([bank.enable, bank.reset].into_iter().flatten().map(|p| (p, mark)));
                mark += 1;
            }
            for port in &self.ports[domain.ports.start as usize..domain.ports.end as usize] {
                [&port.enable, &port.address, &port.data, &port.mask].into_iter().for_each(|g| by(g, mark));
                bits.extend(port.clear.map(|p| (p, mark)));
                if !port.writes {
                    self.memory_readers[port.memory as usize].push(mark);
                }
                mark += 1;
            }
            mark = mark.next_multiple_of(64);
        }
        self.special = mark;
        for (domain, edge) in edges.iter().enumerate() {
            let Some(place) = self.places[edge.clock as usize] else { continue };
            let known = self.clocks.iter().position(|c| c.place == place).unwrap_or_else(|| {
                self.clocks.push(ClockNet { place, rises: None, falls: None });
                self.clocks.len() - 1
            });
            let clock = &mut self.clocks[known];
            *if edge.falls { &mut clock.falls } else { &mut clock.rises } = Some(domain as u32);
        }
        for clock in &self.clocks {
            bits.push((clock.place, mark));
            mark += 1;
        }
        let mut watch = |net: Net, mark: u32| bits.extend(self.places[net as usize].map(|p| (p, mark)));
        design.pads.iter().for_each(|p| [p.out, p.drives].into_iter().for_each(|n| watch(n, mark + PINS)));
        for clock in &design.clocks {
            match clock {
                Clock::Own { runs, .. } => watch(*runs, mark + STEERED),
                Clock::Loop(own) => [own.runs, own.bypass].into_iter().for_each(|n| watch(n, mark + STEERED)),
            }
        }
        if let Some((boot, _)) = &design.starts_again {
            watch(*boot, mark + STEERED);
        }
        self.marks = mark + 2;
        for (place, mark) in bits {
            readers[place.word as usize].push((1 << place.bit, mark));
        }
        self.pieces = pieces;
        for mut own in readers {
            own.sort_unstable_by_key(|r| r.1);
            let first = self.readers.len() as u32;
            for same in own.chunk_by(|a, b| a.1 == b.1) {
                self.readers.push((same.iter().fold(0, |m, r| m | r.0), same[0].1));
            }
            self.readers_of.push(first..self.readers.len() as u32);
        }
    }

    /// Whether anything looks at a net when it changes, apart from flip-flops that it clocks.
    pub(crate) fn is_read(&self, place: Place) -> bool {
        let own = &self.readers_of[place.word as usize];
        let is_clock = |mark: u32| (self.special..self.special + self.clocks.len() as u32).contains(&mark);
        self.readers[own.start as usize..own.end as usize].iter().any(|(mask, mark)| mask >> place.bit & 1 != 0 && !is_clock(*mark))
    }

    pub(crate) fn special_pins(&self) -> u32 {
        self.special + self.clocks.len() as u32 + PINS
    }

    pub(crate) fn special_steered(&self) -> u32 {
        self.special + self.clocks.len() as u32 + STEERED
    }

    /// In words: how many steps there are, and how well the cells stand side by side.
    pub fn tell(&self) -> String {
        let wide = self.ops.iter().filter(|o| matches!(o, Op::Wide { .. })).count();
        let singles = self.ops.iter().filter(|o| matches!(o, Op::Singles { .. })).count();
        let pieces: u32 = self.ops.iter().map(|o| if let Op::Wide { from, .. } = o { from.iter().map(|g| all_of(g, &self.pieces).filter(|p| p.mask != 0).count() as u32).sum() } else { 0 }).sum();
        let tables = self.simple.design.luts.len() - self.singles.len();
        format!(
            "{} steps: {wide} of {tables} tables side by side from {pieces} pieces, {singles} of {} single tables, {} others; {} words of flip-flops from {} pieces",
            self.ops.len(),
            self.singles.len(),
            self.ops.len() - wide - singles,
            self.banks.len(),
            self.banks.iter().map(|b| b.from.count + 1).sum::<u32>()
        )
    }
}

const PINS: u32 = 0;
const STEERED: u32 = 1;

impl Plan {
    /// Every step in a line of its own, to see how well they fit.
    pub fn list(&self) -> String {
        let show = |g: &Gather| {
            let all: Vec<String> = all_of(g, &self.pieces).map(|p| format!("{}<<{}&{:x}", p.word, p.turn, p.mask)).collect();
            format!("[{}|{:x}]", all.join(" "), g.ones)
        };
        let mut out = String::new();
        for (op, to) in self.ops.iter().zip(&self.to) {
            out += &match op {
                Op::Wide { from, inputs, .. } => format!("{to} = wide {inputs} {}\n", from.iter().map(show).collect::<Vec<_>>().join(" ")),
                Op::Singles { count, .. } => format!("{to} = {count} singles\n"),
                Op::Carries { a, b, carry, mask } => format!("{to} = carries {} {} {} {mask:x}\n", show(a), show(b), show(carry)),
                other => format!("{to} = {other:?}\n"),
            };
        }
        for bank in &self.banks {
            out += &format!("{} <= {} enable {:?} reset {:?} {:?} sets {:x}\n", bank.to, show(&bank.from), bank.enable, bank.reset, bank.how, bank.sets);
        }
        out
    }
}
