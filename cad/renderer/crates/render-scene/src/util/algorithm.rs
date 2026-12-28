/* SPDX-License-Identifier: Apache-2.0 */

//! Sorting that leaves equal elements in the same places as the C++ library the reference pictures were made with
//! (`std::sort` and `std::nth_element` of GNU's library). The order of equal lights decides how the light tree is split.
//!
//! Both are the well known introsort and introselect (D. Musser, "Introspective Sorting and Selection Algorithms", 1997):
//! quicksort around the median of three, heaps when that goes too deep, insertion for short pieces. Which three elements,
//! how the two sides are scanned and where pieces count as short is what the order depends on.

/// Shorter pieces are left to insertion sort.
const SHORT: usize = 16;

fn depth_limit(len: usize) -> u32 {
    2 * len.ilog2()
}

/// Splits `v` in two: nothing in the second part, which starts at the returned index, belongs before the first.
fn partition<T>(v: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) -> usize {
    /* The median of three elements goes to the front and is what the others are compared with. */
    let (a, b, c) = (1, v.len() / 2, v.len() - 1);
    let median = if less(&v[a], &v[b]) {
        if less(&v[b], &v[c]) {
            b
        } else if less(&v[a], &v[c]) {
            c
        } else {
            a
        }
    } else if less(&v[a], &v[c]) {
        a
    } else if less(&v[b], &v[c]) {
        c
    } else {
        b
    };
    v.swap(0, median);

    let (mut low, mut high) = (1, v.len());
    loop {
        while less(&v[low], &v[0]) {
            low += 1;
        }
        high -= 1;
        while less(&v[0], &v[high]) {
            high -= 1;
        }
        if low >= high {
            return low;
        }
        v.swap(low, high);
        low += 1;
    }
}

fn insertion_sort<T>(v: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) {
    for i in 1..v.len() {
        let mut to = if less(&v[i], &v[0]) { 0 } else { i };
        while to > 0 && less(&v[i], &v[to - 1]) {
            to -= 1;
        }
        v[to..=i].rotate_right(1);
    }
}

/// Element `hole` of a heap may be too small for its place: lets it sink to the bottom along the larger children, and then
/// rise to where it belongs.
fn sift<T>(heap: &mut [T], mut hole: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    let (top, len) = (hole, heap.len());
    loop {
        let mut child = 2 * hole + 2;
        if child < len {
            if less(&heap[child], &heap[child - 1]) {
                child -= 1;
            }
        } else if child == len {
            child -= 1;
        } else {
            break;
        }
        heap.swap(hole, child);
        hole = child;
    }
    while hole > top {
        let parent = (hole - 1) / 2;
        if !less(&heap[parent], &heap[hole]) {
            break;
        }
        heap.swap(parent, hole);
        hole = parent;
    }
}

/// Makes a heap of the smallest elements in `v[..middle]`.
fn heap_select<T>(v: &mut [T], middle: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    for i in (0..middle / 2).rev() {
        sift(&mut v[..middle], i, less);
    }
    for i in middle..v.len() {
        if less(&v[i], &v[0]) {
            v.swap(0, i);
            sift(&mut v[..middle], 0, less);
        }
    }
}

/// `std::sort`
pub fn sort_unstable_by_less<T>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    fn quicksort<T>(mut v: &mut [T], mut depth: u32, less: &mut impl FnMut(&T, &T) -> bool) {
        while v.len() > SHORT {
            if depth == 0 {
                heap_select(v, v.len(), less);
                for last in (1..v.len()).rev() {
                    v.swap(0, last);
                    sift(&mut v[..last], 0, less);
                }
                return;
            }
            depth -= 1;
            let cut = partition(v, less);
            let (low, high) = v.split_at_mut(cut);
            quicksort(high, depth, less);
            v = low;
        }
    }

    if v.len() < 2 {
        return;
    }
    let depth = depth_limit(v.len());
    quicksort(v, depth, &mut less);
    insertion_sort(v, &mut less);
}

/// `std::nth_element`: element `nth` is the one that would be there if all were sorted, and nothing after it belongs before
/// it.
pub fn nth_element<T>(mut v: &mut [T], mut nth: usize, mut less: impl FnMut(&T, &T) -> bool) {
    if nth >= v.len() {
        return;
    }
    let less = &mut less;
    let mut depth = depth_limit(v.len());
    while v.len() > 3 {
        if depth == 0 {
            heap_select(v, nth + 1, less);
            /* The largest of the smallest. */
            v.swap(0, nth);
            return;
        }
        depth -= 1;
        let cut = partition(v, less);
        if cut <= nth {
            v = &mut v[cut..];
            nth -= cut;
        } else {
            v = &mut v[..cut];
        }
    }
    insertion_sort(v, less);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(len: usize, different: u32, seed: u32) -> Vec<(u32, usize)> {
        let mut state = seed.wrapping_mul(2_654_435_761) | 1;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        (0..len).map(|i| (next() % different, i)).collect()
    }

    #[test]
    fn sorts_and_selects() {
        for seed in 1..400 {
            for different in [1, 3, 50, 1 << 20] {
                let len = (seed * seed) as usize % 700 + 1;
                let v = numbers(len, different, seed);
                let mut sorted = v.clone();
                sorted.sort();
                let mut ours = v.clone();
                sort_unstable_by_less(&mut ours, |a, b| a.0 < b.0);
                assert!(ours.is_sorted_by_key(|a| a.0));
                let nth = seed as usize * 7 % len;
                let mut part = v.clone();
                nth_element(&mut part, nth, |a, b| a.0 < b.0);
                assert_eq!(part[nth].0, sorted[nth].0);
                assert!(part[..nth].iter().all(|a| a.0 <= part[nth].0));
                assert!(part[nth..].iter().all(|a| a.0 >= part[nth].0));
                /* Nothing got lost. */
                ours.sort();
                part.sort();
                assert_eq!(ours, sorted);
                assert_eq!(part, sorted);
            }
        }
    }

    /// Without quicksort: what happens when it goes too deep.
    #[test]
    fn heaps_select() {
        for seed in 1..100 {
            let mut v = numbers(200, 40, seed);
            let mut sorted: Vec<u32> = v.iter().map(|a| a.0).collect();
            sorted.sort();
            heap_select(&mut v, 60, &mut |a, b| a.0 < b.0);
            assert_eq!(v[0].0, sorted[59]);
            assert!(v[60..].iter().all(|a| a.0 >= v[0].0));
        }
    }
}
