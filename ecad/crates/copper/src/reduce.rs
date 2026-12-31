//! Takes nodes out of a web without changing what the others see of it.
//!
//! A node with its links is as good as links straight between all its neighbours (a star and its
//! mesh, for three of them the triangle that everybody knows). One node after the other goes that way,
//! those with few neighbours first, until only the ones that somebody asks for are left.

use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// With no more nodes than this, a table is quicker than lists. With up to `LARGE` it is if a third
/// of all is linked.
const SMALL: usize = 1600;
const LARGE: usize = 4000;

/// Links to neighbours, by their numbers.
type Links = Vec<(u32, f64)>;

/// The neighbours of each node, by their numbers.
fn web(count: usize, links: &[(u32, u32, f64)]) -> Vec<Links> {
    let mut web: Vec<Links> = vec![Vec::new(); count];
    for &(a, b, value) in links.iter().filter(|l| l.0 != l.1) {
        web[a as usize].push((b, value));
        web[b as usize].push((a, value));
    }
    for own in &mut web {
        own.sort_unstable_by_key(|l| l.0);
        own.dedup_by(|next, kept| {
            let is_same = next.0 == kept.0;
            kept.1 += if is_same { next.1 } else { 0.0 };
            is_same
        });
    }
    web
}

/// Puts links between all neighbours of a node in its place.
fn take_out(web: &mut [Links], node: u32, merged: &mut Links) {
    let star = std::mem::take(&mut web[node as usize]);
    let sum: f64 = star.iter().map(|l| l.1).sum();
    for &(one, value) in &star {
        let factor = if sum > 0.0 { value / sum } else { 0.0 };
        merge(&web[one as usize], &star, node, one, factor, merged);
        std::mem::swap(&mut web[one as usize], merged);
    }
}

/// Leaves only the nodes from `first` on. Gives what flows between them: a row for each, with the
/// sum of its links on the diagonal and the links themselves below zero.
pub(crate) fn reduce(count: usize, links: &[(u32, u32, f64)], first: usize) -> Vec<f64> {
    let mut web = web(count, links);
    let mut next: BinaryHeap<Reverse<(u32, u32)>> =
        (0..first as u32).map(|n| Reverse((web[n as usize].len() as u32, n))).collect();
    let mut merged: Links = Vec::new();
    let mut left = count;
    while let Some(Reverse((size, node))) = next.pop() {
        let now = web[node as usize].len() as u32;
        // It got more or fewer neighbours since then.
        if now != size {
            next.push(Reverse((now, node)));
            continue;
        }
        if left <= SMALL || left <= LARGE && 3 * size as usize > left {
            let mut inner: Vec<u32> = next.into_iter().map(|n| n.0.1).collect();
            inner.push(node);
            return dense(&web, &inner, first);
        }
        left -= 1;
        take_out(&mut web, node, &mut merged);
    }
    let size = count - first;
    let mut out = vec![0.0; size * size];
    for (i, own) in web[first..].iter().enumerate() {
        for &(other, value) in own {
            out[i * size + other as usize - first] = -value;
            out[i * size + i] += value;
        }
    }
    out
}

/// Takes out only nodes with up to `most` neighbours. What is left is as exact, but stays a web in which each
/// node has few links, where a table of everything would be far too large. The nodes from `first` on stay and
/// come first in the new numbers. Gives how many nodes are left, and their links.
pub(crate) fn thin(count: usize, links: &[(u32, u32, f64)], first: usize, most: usize) -> (usize, Vec<(u32, u32, f64)>) {
    let mut web = web(count, links);
    let mut next: BinaryHeap<Reverse<(u32, u32)>> =
        (0..first as u32).map(|n| Reverse((web[n as usize].len() as u32, n))).collect();
    let mut merged: Links = Vec::new();
    let mut gone = vec![false; count];
    while let Some(Reverse((size, node))) = next.pop() {
        let now = web[node as usize].len() as u32;
        if now != size {
            next.push(Reverse((now, node)));
            continue;
        }
        if size as usize > most {
            break;
        }
        gone[node as usize] = true;
        take_out(&mut web, node, &mut merged);
    }
    let kept = (first..count).chain((0..first).filter(|&n| !gone[n]));
    let mut place = vec![u32::MAX; count];
    let mut left = 0;
    for node in kept {
        place[node] = left;
        left += 1;
    }
    let mut out = Vec::new();
    for (node, own) in web.iter().enumerate().filter(|(n, _)| !gone[*n]) {
        let more = own.iter().filter(|l| l.0 as usize > node);
        out.extend(more.map(|&(other, value)| (place[node], place[other as usize], value)));
    }
    (left as usize, out)
}

/// What flows out of each of the first `count` nodes of a web at one volt, with all others of them at none.
pub(crate) fn alone(size: usize, count: usize, links: &[(u32, u32, f64)]) -> Vec<f64> {
    /// So much of what flows may be left over.
    const LEFT: f64 = 1e-6;
    let web = web(size, links);
    let sums: Vec<f64> = web.iter().map(|own| own.iter().map(|l| l.1).sum()).collect();
    // What flows out of each node between the places, if those are at no voltage.
    let flow = |volts: &[f64], out: &mut [f64]| {
        for node in count..size {
            let into: f64 = web[node].iter().map(|l| l.1 * volts[l.0 as usize]).sum();
            out[node] = sums[node] * volts[node] - into;
        }
    };
    let dot = |a: &[f64], b: &[f64]| a[count..].iter().zip(&b[count..]).map(|(a, b)| a * b).sum::<f64>();
    let even = |rest: &[f64], out: &mut [f64]| {
        (count..size).for_each(|n| out[n] = if sums[n] > 0.0 { rest[n] / sums[n] } else { 0.0 });
    };
    let of = |place: usize| {
        // Conjugate gradients, each node by its own sum.
        let (mut volts, mut rest) = (vec![0.0; size], vec![0.0; size]);
        web[place].iter().for_each(|l| rest[l.0 as usize] = l.1);
        let (mut step, mut through) = (vec![0.0; size], vec![0.0; size]);
        even(&rest, &mut step);
        let mut way = step.clone();
        let mut now = dot(&rest, &step);
        let first = now;
        for _ in 0..size {
            flow(&way, &mut through);
            let power = dot(&way, &through);
            if power <= 0.0 {
                break;
            }
            let far = now / power;
            for n in count..size {
                volts[n] += far * way[n];
                rest[n] -= far * through[n];
            }
            even(&rest, &mut step);
            let next = dot(&rest, &step);
            if next <= LEFT * LEFT * first {
                break;
            }
            (count..size).for_each(|n| way[n] = step[n] + next / now * way[n]);
            now = next;
        }
        web[place].iter().map(|l| l.1 * (1.0 - volts[l.0 as usize])).sum()
    };
    (0..count).into_par_iter().map(of).collect()
}

/// The same as a full table, for when nearly everything is linked with everything. `inner` are those
/// that still have to go.
fn dense(web: &[Links], inner: &[u32], first: usize) -> Vec<f64> {
    let nodes: Vec<u32> = inner.iter().copied().chain(first as u32..web.len() as u32).collect();
    let mut place = HashMap::with_capacity(nodes.len());
    nodes.iter().enumerate().for_each(|(i, &n)| {
        place.insert(n, i);
    });
    let n = nodes.len();
    // What flows into each node, with the sum of its links on the diagonal.
    let mut table = vec![0.0; n * n];
    for (i, &node) in nodes.iter().enumerate() {
        for (other, value) in &web[node as usize] {
            table[i * n + place[other]] -= value;
            table[i * n + i] += value;
        }
    }
    for out in 0..inner.len() {
        let (above, below) = table.split_at_mut((out + 1) * n);
        let row = &above[out * n + out..];
        // The sum of the links, which is less exact on the diagonal itself.
        let own = -row[1..].iter().sum::<f64>();
        if own <= 0.0 {
            continue;
        }
        // Only the half behind the diagonal is kept.
        below.par_chunks_mut(n).with_min_len(64).enumerate().for_each(|(k, line)| {
            let factor = row[k + 1] / own;
            if factor != 0.0 {
                let from = out + 1 + k;
                line[from..].iter_mut().zip(&row[k + 1..]).for_each(|(a, b)| *a -= factor * b);
            }
        });
    }
    let size = n - inner.len();
    let mut out = vec![0.0; size * size];
    for i in 0..size {
        for j in i + 1..size {
            let value = table[(inner.len() + i) * n + inner.len() + j];
            (out[i * size + j], out[j * size + i]) = (value, value);
            out[i * size + i] -= value;
            out[j * size + j] -= value;
        }
    }
    out
}

/// The links of `one` without that to `node`, and with those that `star` makes between them.
fn merge(own: &Links, star: &Links, node: u32, one: u32, factor: f64, out: &mut Links) {
    out.clear();
    out.reserve(own.len() + star.len());
    let mut a = own.iter().copied().filter(|l| l.0 != node).peekable();
    let mut b = star.iter().filter(|l| l.0 != one).map(|l| (l.0, l.1 * factor)).peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.0 == y.0 => {
                out.push((x.0, x.1 + y.1));
                a.next();
                b.next();
            }
            (Some(x), Some(y)) if x.0 < y.0 => {
                out.push(x);
                a.next();
            }
            (_, Some(y)) => {
                out.push(y);
                b.next();
            }
            (Some(x), None) => {
                out.push(x);
                a.next();
            }
            (None, None) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::{Solver, Web};

    /// Four corners of a sheet, against the solver.
    #[test]
    fn corners_of_a_sheet() {
        let side = 40_u32;
        let count = side * side;
        let mut links = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let (i, value) = (y * side + x, 1.0 + f64::from((x * y) % 5));
                links.extend((x + 1 < side).then_some((i, i + 1, value)));
                links.extend((y + 1 < side).then_some((i, i + side, value)));
            }
        }
        let corners = [0, side - 1, count - side, count - 1];
        let mut with = links.clone();
        with.extend(corners.iter().zip(count..).map(|(&c, new)| (c, new, 10.0)));
        let left = reduce(count as usize + 4, &with, count as usize);
        // 1 A into the first corner, out of the last one.
        let mut amps = vec![0.0; count as usize + 4];
        (amps[count as usize], amps[count as usize + 3]) = (1.0, -1.0);
        let mut ground = vec![0.0; count as usize + 4];
        ground[count as usize + 1] = 1.0;
        let volts = Solver::new(Web::new(count as usize + 4, &with, ground)).solve(&amps);
        for i in 0..4 {
            let flows: f64 = (0..4).map(|j| left[i * 4 + j] * volts[count as usize + j]).sum();
            assert!((flows - amps[count as usize + i]).abs() < 1e-6, "{i}: {flows}");
        }
    }

    #[test]
    fn a_web_that_is_thinned_out_is_as_exact() {
        // A sheet of squares with a place at each of its corners.
        let wide = 30;
        let at = |x: u32, y: u32| y * wide + x;
        let mut links = Vec::new();
        for y in 0..wide {
            for x in 0..wide {
                links.extend((x + 1 < wide).then(|| (at(x, y), at(x + 1, y), 1.0 + f64::from(x % 3))));
                links.extend((y + 1 < wide).then(|| (at(x, y), at(x, y + 1), 1.0 + f64::from(y % 5))));
            }
        }
        let first = wide * wide;
        let corners = [at(0, 0), at(wide - 1, 0), at(0, wide - 1), at(wide - 1, wide - 1)];
        links.extend(corners.iter().zip(first..).map(|(&c, place)| (c, place, 100.0)));
        let count = first as usize + 4;
        let whole = reduce(count, &links, first as usize);
        let (size, thinned) = thin(count, &links, first as usize, 8);
        assert!(size < count / 2, "{size} of {count}");
        // The places are the first ones now, and here have to be the last.
        let turned = |n: u32| size as u32 - 1 - n;
        let again: Vec<(u32, u32, f64)> = thinned.iter().map(|&(a, b, v)| (turned(a), turned(b), v)).collect();
        let again = reduce(size, &again, size - 4);
        for i in 0..4 {
            for j in 0..4 {
                let (a, b) = (whole[i * 4 + j], again[(3 - i) * 4 + 3 - j]);
                assert!((a - b).abs() < 1e-9, "{a} {b}");
            }
        }
        for (i, own) in alone(size, 4, &thinned).into_iter().enumerate() {
            assert!((own - whole[i * 4 + i]).abs() < 1e-4 * own, "{own} {}", whole[i * 4 + i]);
        }
    }
}
