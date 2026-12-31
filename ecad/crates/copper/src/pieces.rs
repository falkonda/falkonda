//! Large webs of conductances, solved piece by piece.
//!
//! The board is halved again and again, always at the same lines. Nodes at the line between two halves
//! belong to both, so whatever happens in one half reaches the other one only through them. So each half
//! can be taken out of the web by itself: what is left of it is links between the nodes at its rim. Two
//! halves without their insides are put together to one, and the nodes at the line between them are taken
//! out next, until nothing is left (A. George, Nested dissection of a regular finite element mesh, 1973).
//! After that, any currents are solved in one go forth and one back.
//!
//! A change somewhere changes the piece that it is in, and those that this one is a part of. All others are
//! found in the [`Memory`]. As lines, orders and names depend on nothing but the web itself, what comes out
//! is the same to the last digit whether it is found there or made.
//!
//! Nodes are taken out as in W. Grassmann, M. Taksar and D. Heyman, Regenerative analysis and steady state
//! distributions for Markov chains, 1985: nothing is ever subtracted, so that nothing gets lost between large
//! and small conductances.

use crate::memory::{Digest, Key, Memory};
use rayon::prelude::*;
use std::sync::Arc;

/// A node of a web.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Node {
    /// Where it is, in nanometres. Nodes that hang together should be close together.
    pub at: [i32; 2],
    /// Something that no other node at the same place has, and that stays as long as the node does.
    pub name: u64,
}

/// Pieces with no more nodes than this aren't halved any more.
const LEAF: usize = 16;
/// Pieces with up to so many nodes are kept as one.
const WHOLE: usize = 3000;
/// Large webs are split into about so many branches or some more, which several threads work on.
const BRANCHES: usize = 12;
/// So many rows are added to another at once, so many are done before all below them are, and those are worked
/// on in pieces of so many rows and columns.
const AT_ONCE: usize = 8;
const BLOCK: usize = 64;
const ROWS: usize = 16;
const COLUMNS: usize = 512;
/// From so many nodes on, several threads work on what is left.
const MANY: usize = 384;

/// Half as exact as other numbers, which is far better than anybody knows copper, and half as large.
type Part = f32;

/// Nobody.
const NONE: u32 = u32::MAX;

/// Some nodes that are taken out together, with all that they hang on by then.
#[derive(Clone, Copy, Debug)]
struct Front {
    /// How many are taken out, and the first of them.
    count: u32,
    first: u32,
    /// Where the numbers of the others start in the list, and how many there are.
    others: u32,
    rest: u32,
    /// Where its values start.
    values: usize,
}

/// A part of the web, taken out of it. Nodes have numbers of their own: first those that are taken out, in
/// this order, then those at the rim.
#[derive(Debug)]
struct Piece {
    fronts: Vec<Front>,
    lists: Vec<u32>,
    /// For each node that is taken out, how much of what comes into it goes on to each later one.
    parts: Vec<Part>,
    /// One over all that a node lets through when it is taken out.
    ohms: Vec<Part>,
    /// How many nodes are at the rim, and the links between them that are left: for each one those to all
    /// after it.
    rim: usize,
    left: Vec<Part>,
}

/// A piece with the numbers that its nodes have in the web.
struct Placed {
    piece: Arc<Piece>,
    nodes: Vec<u32>,
}

/// Some pieces that can be worked on while others work on the rest.
struct Branch {
    /// First those that are taken out here, then those at the rim of all of it.
    nodes: Vec<u32>,
    own: usize,
    /// Their nodes are places in `nodes`.
    placed: Vec<Placed>,
}

/// A web, ready to be solved for any currents.
pub struct Pieces {
    count: usize,
    branches: Vec<Branch>,
    /// What comes after all branches. Halves come before what they are a part of.
    trunk: Vec<Placed>,
    /// The nodes that are never taken out.
    stay: Vec<u32>,
}

/// One of the halves of halves.
struct Tile {
    /// The nodes that are taken out here, by their place in the order.
    own: Vec<u32>,
    halves: Option<[u32; 2]>,
    /// The first tile of those that are a part of it. All up to itself are.
    first: u32,
    /// How many nodes are taken out here and in all of its parts.
    all: usize,
}

/// The web in the order of the places of its nodes.
struct Sorted {
    /// The number of each node in the web that was given.
    nodes: Vec<u32>,
    codes: Vec<u64>,
    names: Vec<u64>,
    start: Vec<u32>,
    links: Vec<(u32, f64)>,
    /// Where the links of each node end.
    end: Vec<u32>,
    /// The first line that a node lies at, by how often the board was halved before.
    home: Vec<u8>,
    /// The tile where a node is taken out. [`NONE`] for those that stay.
    tile: Vec<u32>,
}

/// Bits of both numbers in turn, the highest first.
fn code(at: [i32; 2]) -> u64 {
    let spread = |v: i32| {
        let mut v = u64::from((v as u32) ^ 0x8000_0000);
        for (shift, mask) in [
            (16, 0x0000_FFFF_0000_FFFF),
            (8, 0x00FF_00FF_00FF_00FF),
            (4, 0x0F0F_0F0F_0F0F_0F0F),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ] {
            v = (v | v << shift) & mask;
        }
        v
    };
    spread(at[0]) << 1 | spread(at[1])
}

/// How often the board is halved until two places lie in different halves.
fn apart(a: u64, b: u64) -> u8 {
    (a ^ b).leading_zeros() as u8
}

impl Sorted {
    fn new(nodes: &[Node], links: &[(u32, u32, f64)], stays: &[u32]) -> Sorted {
        let count = nodes.len();
        let mut order: Vec<(u64, u64, u32)> =
            nodes.iter().zip(0..).map(|(n, i)| (code(n.at), n.name, i)).collect();
        order.par_sort_unstable();
        // Nobody has to see to it that all names differ.
        let mut same = 0;
        for i in 1..count {
            let is_same = (order[i - 1].0, order[i - 1].1) == (order[i].0, order[i].1.wrapping_add(same));
            same = if is_same { same + 1 } else { 0 };
            order[i].1 = order[i].1.wrapping_add(same);
        }
        let mut place = vec![0_u32; count];
        order.iter().zip(0..).for_each(|(o, i)| place[o.2 as usize] = i);

        let real = || links.iter().filter(|l| l.0 != l.1 && l.2 > 0.0);
        let mut start = vec![0_u32; count + 1];
        for l in real() {
            start[place[l.0 as usize] as usize + 1] += 1;
            start[place[l.1 as usize] as usize + 1] += 1;
        }
        for i in 0..count {
            start[i + 1] += start[i];
        }
        let mut end = start[..count].to_vec();
        let mut own = vec![(0_u32, 0.0_f64); start[count] as usize];
        for &(a, b, value) in real() {
            let (a, b) = (place[a as usize], place[b as usize]);
            for (a, b) in [(a, b), (b, a)] {
                own[end[a as usize] as usize] = (b, value);
                end[a as usize] += 1;
            }
        }
        // Links between the same two nodes are one.
        for i in 0..count {
            let first = start[i] as usize;
            let own = &mut own[first..end[i] as usize];
            own.sort_unstable_by_key(|l| (l.0, l.1.to_bits()));
            let mut kept = 0;
            for at in 0..own.len() {
                if kept > 0 && own[kept - 1].0 == own[at].0 {
                    own[kept - 1].1 += own[at].1;
                } else {
                    own[kept] = own[at];
                    kept += 1;
                }
            }
            end[i] = (first + kept) as u32;
        }
        let mut out = Sorted {
            nodes: order.iter().map(|o| o.2).collect(),
            codes: order.iter().map(|o| o.0).collect(),
            names: order.iter().map(|o| o.1).collect(),
            start,
            links: own,
            end,
            home: vec![u8::MAX; count],
            tile: vec![0; count],
        };
        stays.iter().for_each(|&n| out.tile[place[n as usize] as usize] = NONE);
        out.find_homes();
        out
    }

    fn links(&self, node: u32) -> &[(u32, f64)] {
        &self.links[self.start[node as usize] as usize..self.end[node as usize] as usize]
    }

    fn stays(&self, node: u32) -> bool {
        self.tile[node as usize] == NONE
    }

    /// Of two nodes with a link across a line, one has to lie at the line. It is the one with more links, such
    /// as a pad, and else the first.
    fn find_homes(&mut self) {
        let size = |n: u32| self.end[n as usize] - self.start[n as usize];
        let is_hub = |a: u32, b: u32| size(a) > size(b);
        let all = 0..self.nodes.len() as u32;
        let mut home = vec![u8::MAX; self.nodes.len()];
        for a in all.clone().filter(|&a| !self.stays(a)) {
            for &(b, _) in self.links(a).iter().filter(|l| is_hub(a, l.0) && !self.stays(l.0)) {
                let line = apart(self.codes[a as usize], self.codes[b as usize]);
                home[a as usize] = home[a as usize].min(line);
            }
        }
        let hubs = home.clone();
        for a in all.filter(|&a| !self.stays(a)) {
            for &(b, _) in self.links(a).iter().filter(|l| l.0 > a && !self.stays(l.0)) {
                let line = apart(self.codes[a as usize], self.codes[b as usize]);
                if hubs[a as usize] > line && hubs[b as usize] > line {
                    home[a as usize] = home[a as usize].min(line);
                }
            }
        }
        self.home = home;
    }

    /// Halves all from one place in the order to another. Gives the nodes that lie at lines further up.
    fn halve(&mut self, from: usize, to: usize, tiles: &mut Vec<Tile>) -> Vec<u32> {
        let first = tiles.len() as u32;
        let line = apart(self.codes[from], self.codes[to - 1]);
        let (mut own, up): (Vec<u32>, Vec<u32>);
        let halves;
        if to - from <= LEAF || line >= 64 {
            let all = (from as u32..to as u32).filter(|&n| !self.stays(n));
            // Lines further in don't count any more.
            (up, own) = all.partition(|&n| self.home[n as usize] < line);
            halves = None;
        } else {
            let bit = 1 << (63 - line);
            let middle = from + self.codes[from..to].partition_point(|c| c & bit == 0);
            let mut open = self.halve(from, middle, tiles);
            let one = tiles.len() as u32 - 1;
            open.extend(self.halve(middle, to, tiles));
            halves = Some([one, tiles.len() as u32 - 1]);
            (up, own) = open.into_iter().partition(|&n| self.home[n as usize] < line);
        }
        own.sort_unstable();
        let number = tiles.len() as u32;
        own.iter().for_each(|&n| self.tile[n as usize] = number);
        let below: usize = halves.iter().flatten().map(|&h| tiles[h as usize].all).sum();
        tiles.push(Tile { all: below + own.len(), own, halves, first });
        up
    }
}

/// Takes the first `count` nodes out of a full table of links between `n` nodes, of which only the half
/// behind the diagonal counts. In their rows is then how much goes on to each later node.
fn take_out(table: &mut [Part], n: usize, count: usize, ohms: &mut Vec<Part>) {
    for from in (0..count).step_by(BLOCK) {
        let to = (from + BLOCK).min(count);
        let mut sums = [0.0; BLOCK];
        // The block by itself, then all rows below it. Those are worked on in short pieces, which stay close
        // at hand for the processor until all of the block is done with them.
        for first in (from..to).step_by(AT_ONCE) {
            let last = (first + AT_ONCE).min(to);
            for node in first..last {
                let (above, row) = table.split_at_mut(node * n);
                let row = &mut row[node + 1..n];
                for before in first..node {
                    let other = &above[before * n + node..(before + 1) * n];
                    let factor = other[0] * sums[before - from];
                    row.iter_mut().zip(&other[1..]).for_each(|(r, o)| *r += factor * o);
                }
                let sum = sum(row);
                let one = if sum > 0.0 { 1.0 / sum } else { 0.0 };
                row.iter_mut().for_each(|r| *r *= one);
                sums[node - from] = sum;
                ohms.push(one);
            }
            let (above, below) = table.split_at_mut(last * n);
            for (i, line) in (last..to).zip(below.chunks_mut(n)) {
                pass_on(&above[first * n..], n, &sums[first - from..last - from], i, line, i + 1..n);
            }
        }
        let (above, below) = table.split_at_mut(to * n);
        let above = &above[from * n..];
        let several = |(at, lines): (usize, &mut [Part])| {
            let first = to + at * ROWS;
            for column in (first..n).step_by(COLUMNS) {
                let end = (column + COLUMNS).min(n);
                for (i, line) in (first..).zip(lines.chunks_mut(n)).take_while(|l| l.0 + 1 < end) {
                    pass_on(above, n, &sums[..to - from], i, line, column.max(i + 1)..end);
                }
            }
        };
        if n - to >= MANY {
            below.par_chunks_mut(n * ROWS).enumerate().for_each(several);
        } else {
            below.chunks_mut(n * ROWS).enumerate().for_each(several);
        }
    }
}

/// Adds what the nodes of some rows that are done pass on from node `i` to those of a range.
fn pass_on(done: &[Part], n: usize, sums: &[Part], i: usize, line: &mut [Part], range: std::ops::Range<usize>) {
    let line = &mut line[range.clone()];
    let (groups, rest) = sums.as_chunks::<AT_ONCE>();
    for (g, sums) in groups.iter().enumerate() {
        let row = |k: usize| &done[(g * AT_ONCE + k) * n..][..n];
        let factors = std::array::from_fn(|k| row(k)[i] * sums[k]);
        add(line, factors, std::array::from_fn(|k| &row(k)[range.clone()]));
    }
    for (k, sum) in rest.iter().enumerate() {
        let row = &done[(groups.len() * AT_ONCE + k) * n..][..n];
        let factor = row[i] * sum;
        line.iter_mut().zip(&row[range.clone()]).for_each(|(l, r)| *l += factor * r);
    }
}

fn sum(row: &[Part]) -> Part {
    let (eights, rest) = row.as_chunks::<8>();
    let mut sums = [0.0; 8];
    eights.iter().for_each(|e| (0..8).for_each(|k| sums[k] += e[k]));
    sums.iter().chain(rest).sum()
}

/// Adds several rows to one, each so many times.
#[inline]
fn add(to: &mut [Part], f: [Part; AT_ONCE], rows: [&[Part]; AT_ONCE]) {
    let n = to.len();
    let [a, b, c, d, e, g, h, i] = rows.map(|r| &r[..n]);
    for k in 0..n {
        to[k] += (f[0] * a[k] + f[1] * b[k])
            + (f[2] * c[k] + f[3] * d[k])
            + ((f[4] * e[k] + f[5] * g[k]) + (f[6] * h[k] + f[7] * i[k]));
    }
}

/// Where the links of a row start in the half behind the diagonal of a table with `n` rows, less one.
fn row(n: usize, i: usize) -> usize {
    i * (2 * n - i - 1) / 2
}

/// A table that is used again and again.
#[derive(Default)]
struct Bench {
    table: Vec<Part>,
    /// The place of a node in the table.
    place: Vec<u32>,
}

/// What is left of a piece that was taken out, until it is put together with the other half.
struct Left {
    key: Key,
    rim: Vec<u32>,
    piece: Arc<Piece>,
}

impl Pieces {
    /// Nodes in `stays` are never taken out: [`Pieces::left`] tells what flows between them. Links between the
    /// same nodes add up.
    pub fn new(nodes: &[Node], links: &[(u32, u32, f64)], stays: &[u32], memory: &Memory) -> Pieces {
        let count = nodes.len();
        if count == 0 {
            return Pieces { count, branches: Vec::new(), trunk: Vec::new(), stay: Vec::new() };
        }
        let mut web = Sorted::new(nodes, links, stays);
        let mut tiles = Vec::new();
        let up = web.halve(0, count, &mut tiles);
        debug_assert!(up.is_empty());
        let last = tiles.len() as u32 - 1;
        let branch = if count < WHOLE * BRANCHES { 0 } else { count / BRANCHES };
        let mut out = Taken::default();
        let left = take(&Task { web: &web, tiles: &tiles, memory, branch }, last, &mut out);
        let stay = left.rim.iter().map(|&n| web.nodes[n as usize]).collect();
        out.branches.par_iter_mut().for_each(|b| b.number(count));
        Pieces { count, branches: out.branches, trunk: out.trunk, stay }
    }

    /// How many numbers it holds.
    pub fn size(&self) -> usize {
        let all = self.branches.iter().flat_map(|b| &b.placed).chain(&self.trunk);
        all.map(|p| p.piece.parts.len() + p.piece.left.len()).sum()
    }

    /// The voltages at all nodes when these currents flow into them. What flows into a part of the web has to
    /// flow out of it again, and one of its nodes is at zero. If nodes stay, all of them are at zero.
    pub fn solve(&self, amps: &[f64]) -> Vec<f64> {
        assert_eq!(amps.len(), self.count);
        let mut volts = amps.to_vec();
        let mut insides: Vec<Vec<f64>> = self
            .branches
            .par_iter()
            .map(|b| {
                let mut own: Vec<f64> = b.nodes[..b.own].iter().map(|&n| amps[n as usize]).collect();
                own.resize(b.nodes.len(), 0.0);
                b.placed.iter().for_each(|p| p.forth(&mut own));
                own
            })
            .collect();
        for (b, inside) in self.branches.iter().zip(&insides) {
            b.nodes[b.own..].iter().zip(&inside[b.own..]).for_each(|(&n, v)| volts[n as usize] += v);
        }
        self.trunk.iter().for_each(|p| p.forth(&mut volts));
        self.stay.iter().for_each(|&n| volts[n as usize] = 0.0);
        self.trunk.iter().rev().for_each(|p| p.back(&mut volts));
        self.branches.par_iter().zip(&mut insides).for_each(|(b, own)| {
            b.nodes[b.own..].iter().zip(&mut own[b.own..]).for_each(|(&n, v)| *v = volts[n as usize]);
            b.placed.iter().rev().for_each(|p| p.back(own));
        });
        for (b, inside) in self.branches.iter().zip(&insides) {
            b.nodes[..b.own].iter().zip(inside).for_each(|(&n, v)| volts[n as usize] = *v);
        }
        volts
    }

    /// The links between those nodes that stay, by the numbers of the nodes.
    pub fn left(&self) -> impl Iterator<Item = (u32, u32, f64)> + '_ {
        let last = self.trunk.last().into_iter();
        last.flat_map(|p| {
            let (rim, n) = (&p.nodes[p.piece.ohms.len()..], p.piece.rim);
            let one = move |i: usize| {
                (i + 1..n).map(move |j| (rim[i], rim[j], f64::from(p.piece.left[row(n, i) + j - i - 1])))
            };
            (0..n).flat_map(one)
        })
    }
}

/// The sum of the products of two rows, always in the same order.
fn dot(a: &[f64], b: &[Part]) -> f64 {
    let (a, b) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    let mut sums = [0.0; 4];
    for (a, b) in a.0.iter().zip(b.0) {
        for k in 0..4 {
            sums[k] += a[k] * f64::from(b[k]);
        }
    }
    let rest: f64 = a.1.iter().zip(b.1).map(|(a, b)| a * f64::from(*b)).sum();
    (sums[0] + sums[1]) + (sums[2] + sums[3]) + rest
}

impl Placed {
    fn nodes_of(&self, f: &Front) -> (&[u32], impl ExactSizeIterator<Item = u32> + '_) {
        let own = &self.nodes[f.first as usize..][..f.count as usize];
        let others = &self.piece.lists[f.others as usize..][..f.rest as usize];
        (own, others.iter().map(|&n| self.nodes[n as usize]))
    }

    /// Passes what flows into the nodes that are taken out here on to those that come later.
    fn forth(&self, volts: &mut [f64]) {
        let mut row = Vec::new();
        for f in &self.piece.fronts {
            let (own, others) = self.nodes_of(f);
            row.clear();
            row.extend(own.iter().map(|&n| volts[n as usize]));
            row.resize(own.len() + others.len(), 0.0);
            let mut at = f.values;
            for i in 0..own.len() {
                let (before, after) = row.split_at_mut(i + 1);
                let amps = before[i];
                let parts = &self.piece.parts[at..at + after.len()];
                if amps != 0.0 {
                    after.iter_mut().zip(parts).for_each(|(a, p)| *a += amps * f64::from(*p));
                }
                at += after.len();
            }
            own.iter().zip(&row).for_each(|(&n, v)| volts[n as usize] = *v);
            others.zip(&row[own.len()..]).for_each(|(n, v)| volts[n as usize] += v);
        }
    }

    /// The voltages of the nodes that are taken out here, when those of all later ones are known.
    fn back(&self, volts: &mut [f64]) {
        let mut row = Vec::new();
        for f in self.piece.fronts.iter().rev() {
            let (own, others) = self.nodes_of(f);
            row.clear();
            row.extend(own.iter().map(|&n| volts[n as usize]));
            row.extend(others.map(|n| volts[n as usize]));
            let all = f.count as usize * (row.len() - 1) - f.count as usize * (f.count as usize - 1) / 2;
            let mut at = f.values + all;
            for i in (0..own.len()).rev() {
                let (before, after) = row.split_at_mut(i + 1);
                at -= after.len();
                let parts = &self.piece.parts[at..at + after.len()];
                before[i] = before[i] * f64::from(self.piece.ohms[f.first as usize + i]) + dot(after, parts);
            }
            own.iter().zip(&row).for_each(|(&n, v)| volts[n as usize] = *v);
        }
    }
}

impl Branch {
    /// Gives the nodes numbers of its own. `count` is how many there are in the whole web.
    fn number(&mut self, count: usize) {
        let mut place = vec![0_u32; count];
        self.nodes.iter().zip(0..).for_each(|(&n, i)| place[n as usize] = i);
        self.placed.iter_mut().flat_map(|p| &mut p.nodes).for_each(|n| *n = place[*n as usize]);
    }
}

/// What it takes to take tiles out.
struct Task<'a> {
    web: &'a Sorted,
    tiles: &'a [Tile],
    memory: &'a Memory,
    /// Tiles with no more nodes than this are branches.
    branch: usize,
}

#[derive(Default)]
struct Taken {
    branches: Vec<Branch>,
    trunk: Vec<Placed>,
}

/// Takes a tile out of the web, with all that is a part of it.
fn take(task: &Task, number: u32, out: &mut Taken) -> Left {
    let &Task { web, tiles, memory, branch } = task;
    let tile = &tiles[number as usize];
    if branch > 0 && tile.all <= branch {
        let mut own = Taken::default();
        let left = take(&Task { branch: 0, ..*task }, number, &mut own);
        let inside = own.trunk.iter().flat_map(|p| &p.nodes[..p.piece.ohms.len()]).copied();
        let mut nodes: Vec<u32> = inside.collect();
        let own_nodes = nodes.len();
        nodes.extend(left.rim.iter().map(|&n| web.nodes[n as usize]));
        out.branches.push(Branch { nodes, own: own_nodes, placed: own.trunk });
        return left;
    }
    let (left, placed) = match tile.halves.filter(|_| tile.all > WHOLE) {
        Some([a, b]) => {
            let mut more = Taken::default();
            let (a, b) = rayon::join(|| take(task, a, out), || take(task, b, &mut more));
            out.branches.append(&mut more.branches);
            out.trunk.append(&mut more.trunk);
            together(web, tile, number, [a, b], memory)
        }
        None => whole(web, tiles, number, memory),
    };
    out.trunk.push(placed);
    left
}

/// The nodes behind those of some tiles that they hang on, in order.
fn rim_of(web: &Sorted, own: &[u32], last: u32, more: impl Iterator<Item = u32>) -> Vec<u32> {
    let links = own.iter().flat_map(|&n| web.links(n)).map(|l| l.0);
    let mut rim: Vec<u32> = links.chain(more).filter(|&n| web.tile[n as usize] > last).collect();
    rim.sort_unstable();
    rim.dedup();
    rim
}

/// Everything about a node that counts, with its links to those that aren't taken out before it.
fn describe(web: &Sorted, node: u32, first: u32, to: &mut Digest) {
    let i = node as usize;
    to.word(web.codes[i]).word(web.names[i]);
    for &(other, value) in web.links(node).iter().filter(|l| web.tile[l.0 as usize] >= first) {
        to.word(web.codes[other as usize]).word(web.names[other as usize]).number(value);
    }
}

fn placed(web: &Sorted, own: &[u32], left: &Left) -> Placed {
    let nodes = own.iter().chain(&left.rim).map(|&n| web.nodes[n as usize]).collect();
    Placed { piece: left.piece.clone(), nodes }
}

/// Puts two halves together, and takes the nodes at the line between them out.
fn together(web: &Sorted, tile: &Tile, number: u32, halves: [Left; 2], memory: &Memory) -> (Left, Placed) {
    let own = &tile.own;
    let more = halves.iter().flat_map(|h| &h.rim).copied();
    let rim = rim_of(web, own, number, more);
    let mut key = Digest::new("line");
    halves.iter().for_each(|h| {
        key.key(h.key);
    });
    own.iter().for_each(|&n| describe(web, n, number, &mut key));
    let key = key.done();
    let make = || {
        let n = own.len() + rim.len();
        let place = |node: u32| match own.binary_search(&node) {
            Ok(i) => i,
            Err(_) => own.len() + rim.partition_point(|&r| r < node),
        };
        let mut table = vec![0.0; n * n];
        for h in &halves {
            let places: Vec<usize> = h.rim.iter().map(|&r| place(r)).collect();
            put(&mut table, n, &places, &h.piece.left);
        }
        for (i, &a) in own.iter().enumerate() {
            for &(b, value) in web.links(a).iter().filter(|l| web.tile[l.0 as usize] >= number) {
                let j = place(b);
                if j > i {
                    table[i * n + j] += value as Part;
                }
            }
        }
        let mut ohms = Vec::with_capacity(own.len());
        take_out(&mut table, n, own.len(), &mut ohms);
        let front = Front { count: own.len() as u32, first: 0, others: 0, rest: rim.len() as u32, values: 0 };
        let parts = rows(&table, n, 0..own.len());
        let left = rows(&table, n, own.len()..n);
        let lists = (own.len() as u32..n as u32).collect();
        Piece { fronts: vec![front], lists, parts, ohms, rim: rim.len(), left }
    };
    let left = Left { key, piece: memory.or(key, make), rim };
    let placed = placed(web, own, &left);
    (left, placed)
}

/// The half behind the diagonal of some rows of a table, one after the other.
fn rows(table: &[Part], n: usize, range: std::ops::Range<usize>) -> Vec<Part> {
    let mut out = Vec::with_capacity(row(n, range.end) - row(n, range.start));
    range.for_each(|i| out.extend_from_slice(&table[i * n + i + 1..(i + 1) * n]));
    out
}

/// Adds what is left of a piece to a table.
fn put(table: &mut [Part], n: usize, places: &[usize], left: &[Part]) {
    let mut at = 0;
    for (i, &a) in places.iter().enumerate() {
        for (&b, value) in places[i + 1..].iter().zip(&left[at..]) {
            table[a.min(b) * n + a.max(b)] += value;
        }
        at += places.len() - i - 1;
    }
}

/// Takes a tile out with all its parts, which are kept as one.
fn whole(web: &Sorted, tiles: &[Tile], number: u32, memory: &Memory) -> (Left, Placed) {
    let first = tiles[number as usize].first;
    let all = &tiles[first as usize..=number as usize];
    let own: Vec<u32> = all.iter().flat_map(|t| &t.own).copied().collect();
    let rim = rim_of(web, &own, number, std::iter::empty());
    let mut key = Digest::new("whole");
    for t in all {
        key.word(t.own.len() as u64);
        t.own.iter().for_each(|&n| describe(web, n, first, &mut key));
    }
    let key = key.done();
    let left = Left { key, piece: memory.or(key, || make_whole(web, all, first, &own, &rim)), rim };
    let placed = placed(web, &own, &left);
    (left, placed)
}

fn make_whole(web: &Sorted, tiles: &[Tile], first: u32, own: &[u32], rim: &[u32]) -> Piece {
    // Numbers within the piece.
    let mut numbers: Vec<(u32, u32)> = own.iter().chain(rim).copied().zip(0..).collect();
    numbers.sort_unstable();
    let number = |node: u32| {
        let at = numbers.partition_point(|n| n.0 < node);
        numbers[at].1
    };
    let last = first + tiles.len() as u32 - 1;
    let mut out = Piece {
        fronts: Vec::with_capacity(tiles.len()),
        lists: Vec::new(),
        parts: Vec::new(),
        ohms: Vec::with_capacity(own.len()),
        rim: rim.len(),
        left: vec![0.0; row(rim.len(), rim.len())],
    };
    let mut bench = Bench { table: Vec::new(), place: vec![0; own.len() + rim.len()] };
    // What is left of tiles that aren't put together yet.
    let mut open: Vec<(Vec<u32>, Vec<Part>)> = Vec::new();
    let mut from = 0_u32;
    for (tile, at) in tiles.iter().zip(first..) {
        let halves = open.split_off(open.len() - if tile.halves.is_some() { 2 } else { 0 });
        let count = tile.own.len() as u32;
        // Those with a link to what is taken out here, and those at the rims of both halves.
        let mut others: Vec<u32> = tile.own.iter().flat_map(|&n| web.links(n))
            .filter(|l| web.tile[l.0 as usize] > at).map(|l| number(l.0)).collect();
        others.extend(halves.iter().flat_map(|h| &h.0).filter(|&&n| n >= from + count));
        others.sort_unstable();
        others.dedup();
        let n = count as usize + others.len();
        (0..count).for_each(|i| bench.place[(from + i) as usize] = i);
        others.iter().zip(count..).for_each(|(&o, i)| bench.place[o as usize] = i);
        bench.table.clear();
        bench.table.resize(n * n, 0.0);
        for (list, left) in &halves {
            let places: Vec<usize> = list.iter().map(|&n| bench.place[n as usize] as usize).collect();
            put(&mut bench.table, n, &places, left);
        }
        for (i, &a) in tile.own.iter().enumerate() {
            for &(b, value) in web.links(a).iter().filter(|l| web.tile[l.0 as usize] >= at) {
                let j = bench.place[number(b) as usize] as usize;
                if j > i {
                    bench.table[i * n + j] += value as Part;
                }
            }
        }
        let table = &mut bench.table;
        take_out(table, n, count as usize, &mut out.ohms);
        out.fronts.push(Front {
            count,
            first: from,
            others: out.lists.len() as u32,
            rest: others.len() as u32,
            values: out.parts.len(),
        });
        out.lists.extend(&others);
        for i in 0..count as usize {
            out.parts.extend_from_slice(&table[i * n + i + 1..(i + 1) * n]);
        }
        let left = rows(table, n, count as usize..n);
        if at == last {
            debug_assert_eq!(others.len(), rim.len());
            out.left = left;
        } else {
            open.push((others, left));
        }
        from += count;
    }
    out.parts.shrink_to_fit();
    out.lists.shrink_to_fit();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::{Solver, Web};

    const SIDE: u32 = 70;

    fn at(x: u32, y: u32) -> u32 {
        y * SIDE + x
    }

    /// A sheet with a slit, some large contacts, and links that conduct very well and hardly at all.
    fn sheet() -> (Vec<Node>, Vec<(u32, u32, f64)>) {
        let node = |i: u32| Node { at: [(i % SIDE * 1000) as i32 - 9000, (i / SIDE * 1000) as i32], name: 7 };
        let mut nodes: Vec<Node> = (0..SIDE * SIDE).map(node).collect();
        let mut links = Vec::new();
        for y in 0..SIDE {
            for x in 0..SIDE {
                let value = [1.0, 0.3, 1e3, 1e-3][((x * 7 + y * y) % 4) as usize];
                let is_open = y == 20 && x > 5;
                links.extend((x + 1 < SIDE).then_some((at(x, y), at(x + 1, y), value)));
                links.extend((y + 1 < SIDE && !is_open).then_some((at(x, y + 1), at(x, y), 1.0)));
            }
        }
        for contact in 0..3 {
            let own = nodes.len() as u32;
            nodes.push(Node { at: [30_000 * contact, 25_000], name: 3 });
            links.extend((0..60).map(|i| (own, at(i, 10 + 20 * contact as u32), 2.0)));
        }
        // Two that nothing hangs on, and two that only hang on each other.
        nodes.extend([Node { at: [5, 5], name: 1 }; 4]);
        let last = nodes.len() as u32 - 1;
        links.push((last - 1, last, 5.0));
        (nodes, links)
    }

    fn differ(a: &[f64], b: &[f64]) -> f64 {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn like_the_other_solver() {
        let (nodes, links) = sheet();
        let count = nodes.len();
        let mut amps = vec![0.0; count];
        (amps[0], amps[count - 5], amps[at(60, 60) as usize]) = (3.0, -1.0, -2.0);
        (amps[count - 2], amps[count - 1]) = (0.5, -0.5);
        let pieces = Pieces::new(&nodes, &links, &[], &Memory::default());
        let mut own = pieces.solve(&amps);
        assert!((own[count - 2] - own[count - 1] - 0.1).abs() < 1e-7);
        assert_eq!((own[count - 3], own[count - 4]), (0.0, 0.0));
        let zero = own[0];
        own[..count - 4].iter_mut().for_each(|v| *v -= zero);

        let mut ground = vec![0.0; count];
        [0, count - 4, count - 3, count - 1].into_iter().for_each(|n| ground[n] = 1.0);
        let other = Solver::new(Web::new(count, &links, ground)).solve_until(vec![0.0; count], &amps, 1e-10);
        let other: Vec<f64> = other.iter().map(|v| v - other[0]).collect();
        let most = other.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        assert!(differ(&own[..count - 4], &other[..count - 4]) < 1e-5 * most);
    }

    #[test]
    fn those_that_stay() {
        let (nodes, links) = sheet();
        let count = nodes.len();
        let stays = [0, count as u32 - 5, at(60, 60), count as u32 - 1];
        let left: Vec<_> = Pieces::new(&nodes, &links, &stays, &Memory::default()).left().collect();
        assert!(left.iter().filter(|l| l.0 == stays[3] || l.1 == stays[3]).all(|l| l.2 == 0.0));
        // The same voltage at one of them makes the same currents into the others.
        let mut amps = vec![0.0; count];
        (amps[0], amps[count - 5]) = (1.0, -1.0);
        let volts = Pieces::new(&nodes, &links, &[], &Memory::default()).solve(&amps);
        for &one in &stays[..3] {
            let flows = left.iter().filter_map(|&(a, b, value)| match one {
                _ if a == one => Some((b, value)),
                _ if b == one => Some((a, value)),
                _ => None,
            });
            let sum: f64 = flows.map(|(b, value)| (volts[one as usize] - volts[b as usize]) * value).sum();
            assert!((sum - amps[one as usize]).abs() < 1e-5, "{one}: {sum}");
        }
    }

    /// Whatever was there before, and however nodes and links are numbered, the same comes out to the last
    /// digit.
    #[test]
    fn the_same_with_a_memory() {
        let (nodes, mut links) = sheet();
        let mut amps = vec![0.0; nodes.len()];
        (amps[0], amps[at(60, 60) as usize]) = (1.0, -1.0);
        let memory = Memory::default();
        let before = Pieces::new(&nodes, &links, &[], &memory);
        let held = memory.len();
        links[4000].2 *= 3.0;
        let after = Pieces::new(&nodes, &links, &[], &memory);
        let new = memory.len() - held;
        assert!(new > 0 && new < held, "{new} of {held}");
        let fresh = Pieces::new(&nodes, &links, &[], &Memory::default());
        assert_eq!(after.solve(&amps), fresh.solve(&amps));
        assert_ne!(after.solve(&amps), before.solve(&amps));
        links.reverse();
        links.iter_mut().step_by(3).for_each(|l| (l.0, l.1) = (l.1, l.0));
        let turned = Pieces::new(&nodes, &links, &[], &memory);
        assert_eq!(memory.len(), held + new);
        assert_eq!(turned.solve(&amps), fresh.solve(&amps));
    }
}
