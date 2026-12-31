//! Lays rectangles of any size close together, as a carton is packed.

/// A rectangle that wants a place, in one or two ways to lie.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub ways: Vec<[i64; 2]>,
}

/// Where a rectangle went, and which of its ways was taken.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Spot {
    pub at: [i64; 2],
    pub way: usize,
    pub size: [i64; 2],
}

/// All of them in the order they were given, and how much room they take.
#[derive(Clone, Debug)]
pub(crate) struct Packed {
    pub spots: Vec<Spot>,
    pub size: [i64; 2],
}

/// Puts one after the other where it reaches down the least, below what lies there already.
fn fill(items: &[Item], order: &[usize], width: i64, may: impl Fn([i64; 2], &[[i64; 2]]) -> bool) -> Option<Packed> {
    // The lower edge of what is there: from x on, y, for so far.
    let mut edge = vec![[0, 0, width]];
    let mut spots = vec![None; items.len()];
    let mut size = [0, 0];
    for &i in order {
        let mut best: Option<([i64; 3], Spot)> = None;
        for (way, &[w, h]) in items[i].ways.iter().enumerate() {
            if !may([w, h], &items[i].ways) {
                continue;
            }
            for from in 0..edge.len() {
                let x = edge[from][0];
                if x + w > width {
                    break;
                }
                let below = edge[from..].iter().take_while(|e| e[0] < x + w);
                let y = below.clone().map(|e| e[1]).max().unwrap_or(0);
                let lost: i64 = below.map(|e| (y - e[1]) * (e[2].min(x + w - e[0]))).sum();
                let rank = [y + h, lost, x];
                if best.is_none_or(|b| rank < b.0) {
                    best = Some((rank, Spot { at: [x, y], way, size: [w, h] }));
                }
            }
        }
        let spot = best?.1;
        let ([x, y], [w, h]) = (spot.at, spot.size);
        let mut new = Vec::with_capacity(edge.len() + 2);
        for e in &edge {
            let end = e[0] + e[2];
            if e[0] < x {
                new.push([e[0], e[1], e[2].min(x - e[0])]);
            }
            if e[0] <= x && x < end {
                new.push([x, y + h, w]);
            }
            if end > x + w {
                let from = e[0].max(x + w);
                new.push([from, e[1], end - from]);
            }
        }
        new.dedup_by(|b, a| a[1] == b[1] && a[0] + a[2] == b[0] && { a[2] += b[2]; true });
        edge = new;
        size = [size[0].max(x + w), size[1].max(y + h)];
        spots[i] = Some(spot);
    }
    Some(Packed { spots: spots.into_iter().collect::<Option<_>>()?, size })
}

/// The best of many tries, no wider or taller than `most`. `rank` says how good one is, less is better, or that it is of no use.
pub(crate) fn pack<R: PartialOrd>(items: &[Item], most: [i64; 2], rank: impl Fn(&Packed) -> Option<R>) -> Option<Packed> {
    if items.is_empty() {
        return None;
    }
    let area: i128 = items.iter().map(|i| i128::from(i.ways[0][0]) * i128::from(i.ways[0][1])).sum();
    if area > i128::from(most[0]) * i128::from(most[1]) {
        return None;
    }
    let long = |i: usize| items[i].ways[0].into_iter().max().unwrap_or(0);
    let short = |i: usize| items[i].ways[0].into_iter().min().unwrap_or(0);
    let mut orders: Vec<Vec<usize>> = Vec::new();
    let keys: [&dyn Fn(usize) -> [i64; 2]; 4] = [
        &|i| [long(i), short(i)],
        &|i| [short(i), long(i)],
        &|i| [items[i].ways[0][1], items[i].ways[0][0]],
        // Square millimetres are fine enough, and don't overflow.
        &|i| [long(i) / 1000 * (short(i) / 1000), long(i)],
    ];
    for key in keys {
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|&i| key(i).map(|k| -k));
        if !orders.contains(&order) {
            orders.push(order);
        }
    }
    // Widths at which something ends exactly, and some between them.
    let least = (0..items.len()).map(|i| items[i].ways.iter().map(|w| w[0]).min().unwrap_or(0)).max()?;
    let all: i64 = (0..items.len()).map(long).sum();
    let top = most[0].min(all).max(least);
    let mut single: Vec<i64> = items.iter().flat_map(|i| i.ways.iter().map(|w| w[0])).collect();
    single.sort_unstable();
    single.dedup();
    let mut widths: Vec<i64> = (0..=24).map(|k| least + (top - least) * k / 24).collect();
    for (n, a) in single.iter().take(12).enumerate() {
        widths.extend((1..=items.len() as i64).map(|k| a * k).take_while(|w| *w <= top));
        for b in single.iter().take(12).skip(n + 1) {
            widths.extend((1..=6).flat_map(|k| (1..=6).map(move |l| a * k + b * l)));
        }
    }
    widths.retain(|w| (least..=most[0]).contains(w));
    widths.sort_unstable();
    widths.dedup();
    let free = |_: [i64; 2], _: &[[i64; 2]]| true;
    let upright = |w: [i64; 2], all: &[[i64; 2]]| all.len() == 1 || w[1] >= w[0];
    let flat = |w: [i64; 2], all: &[[i64; 2]]| all.len() == 1 || w[0] >= w[1];
    let given = |w: [i64; 2], all: &[[i64; 2]]| w == all[0];
    let mays: [&dyn Fn([i64; 2], &[[i64; 2]]) -> bool; 4] = [&given, &free, &upright, &flat];
    let mut best: Option<(R, Packed)> = None;
    for order in &orders {
        for &width in &widths {
            for may in mays {
                let Some(found) = fill(items, order, width, may).filter(|p| p.size[1] <= most[1]) else { continue };
                let Some(new) = rank(&found) else { continue };
                if best.as_ref().is_none_or(|b| new < b.0) {
                    best = Some((new, found));
                }
            }
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_apart(p: &Packed) -> bool {
        let over = |a: &Spot, b: &Spot, k: usize| a.at[k] < b.at[k] + b.size[k] && b.at[k] < a.at[k] + a.size[k];
        p.spots.iter().enumerate().all(|(n, a)| p.spots[..n].iter().all(|b| !(over(a, b, 0) && over(a, b, 1))))
    }

    #[test]
    fn what_fits_exactly_is_found() {
        let one = |w, h| Item { ways: vec![[w, h], [h, w]] };
        // 60 x 40, 40 x 40 and 100 x 20 make a rectangle of 100 x 60.
        let items = [one(60, 40), one(20, 100), one(40, 40)];
        let p = pack(&items, [200, 200], |p| Some(p.size[0] * p.size[1])).unwrap();
        assert_eq!(p.size[0] * p.size[1], 6000);
        assert!(is_apart(&p));
    }

    #[test]
    fn nothing_lies_on_something_else() {
        let items: Vec<Item> = (0..60).map(|i| Item { ways: vec![[10 + i * 7 % 23, 8 + i * 5 % 31]] }).collect();
        let p = pack(&items, [300, 300], |p| Some(p.size[0] * p.size[1])).unwrap();
        assert!(is_apart(&p));
        let area: i64 = items.iter().map(|i| i.ways[0][0] * i.ways[0][1]).sum();
        let used = area as f64 / (p.size[0] * p.size[1]) as f64;
        assert!(used > 0.85, "{used}");
        assert!(pack(&items, [50, 50], |p| Some(p.size[0])).is_none());
    }
}
