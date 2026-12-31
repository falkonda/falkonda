//! Where tracks go over a bend: each straight across, in the order in which they come, as near to their old place as the
//! others leave room. And how they get from there back to where they were, on both sides, without coming too close.
//!
//! Everything here is in the frame of one bend, in nanometres: `u` along its line and `w` away from it to one side.

/// One track, or the two of a pair, which stay together.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Lane {
    /// The number of the copper layer, from the front.
    pub layer: usize,
    /// Where its middle would best be.
    pub want: f64,
    /// Half of what it takes, with the copper of both if it is a pair.
    pub half: f64,
}

/// Places for lanes in the order given, as near to where they want to be as possible. `apart` tells how far the middles
/// of two have to be from each other. Gives `None` if they don't fit between the ends.
pub(crate) fn places(lanes: &[Lane], ends: [f64; 2], apart: impl Fn(usize, usize) -> f64) -> Option<Vec<f64>> {
    let first = lanes.first()?;
    let last = lanes.last()?;
    // The least that lies between the first one and each of the others.
    let mut from_first = vec![0.0_f64; lanes.len()];
    for j in 1..lanes.len() {
        from_first[j] = (0..j).map(|i| from_first[i] + apart(i, j)).fold(from_first[j - 1], f64::max);
    }
    // Without that they only have to be in order, and those that are not share the middle of what they want.
    let mut blocks: Vec<(f64, usize)> = Vec::new();
    for (l, off) in lanes.iter().zip(&from_first) {
        blocks.push((l.want - off, 1));
        while let [.., a, b] = blocks[..] {
            if a.0 <= b.0 {
                break;
            }
            let count = a.1 + b.1;
            blocks.truncate(blocks.len() - 2);
            blocks.push(((a.0 * a.1 as f64 + b.0 * b.1 as f64) / count as f64, count));
        }
    }
    let low = ends[0] + first.half;
    let high = ends[1] - last.half - from_first[lanes.len() - 1];
    if low > high {
        return None;
    }
    let at = blocks.iter().flat_map(|&(at, count)| std::iter::repeat_n(at.clamp(low, high), count));
    Some(at.zip(&from_first).map(|(at, off)| at + off).collect())
}

/// A track on its way from the bend back to where it was, on one side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Way {
    /// Where it goes over the bend.
    pub at: f64,
    /// Where it was, and how far away from the bend that is.
    pub from: [f64; 2],
}

/// How far away from the bend each one turns aside, if all do that at one angle and those of one layer stay `apart` from
/// their neighbours. They are given in their order. `start` is where they may begin with it. `None` if that takes more
/// room than there is.
pub(crate) fn turns(ways: &[Way], start: f64, degrees: f64, apart: impl Fn(usize) -> f64) -> Option<Vec<f64>> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let side = |w: &Way| w.from[0] - w.at;
    let mut out = vec![start; ways.len()];
    // Who is ahead gets out of the way first: from the right for those that go to the right.
    let wait = |out: &mut [f64], i: usize, ahead: usize, between: usize| {
        let gap = (ways[i].at - ways[ahead].at).abs();
        out[i] = start.max(out[ahead] + (apart(between) - gap * cos) / sin);
    };
    for i in (0..ways.len().saturating_sub(1)).rev() {
        if side(&ways[i]) > 0.0 && side(&ways[i + 1]) > 0.0 {
            wait(&mut out, i, i + 1, i);
        }
    }
    for i in 1..ways.len() {
        if side(&ways[i]) < 0.0 && side(&ways[i - 1]) < 0.0 {
            wait(&mut out, i, i - 1, i - 1);
        }
    }
    let has_room = |(w, turn): (&Way, &f64)| side(w) == 0.0 || turn + side(w).abs() * cos / sin <= w.from[1];
    ways.iter().zip(&out).all(has_room).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(layer: usize, want: f64) -> Lane {
        Lane { layer, want, half: 1.0 }
    }

    #[test]
    fn lanes_stay_where_they_are_if_there_is_room() {
        let all = [lane(0, 10.0), lane(0, 20.0), lane(1, 30.0)];
        assert_eq!(places(&all, [0.0, 40.0], |_, _| 5.0), Some(vec![10.0, 20.0, 30.0]));
    }

    #[test]
    fn lanes_above_each_other_go_apart_to_both_sides() {
        let all = [lane(0, 10.0), lane(1, 10.0), lane(0, 20.0)];
        assert_eq!(places(&all, [0.0, 40.0], |_, _| 3.0), Some(vec![8.5, 11.5, 20.0]));
        // At the edge both go to the same side.
        let all = [lane(0, 1.0), lane(1, 1.0)];
        assert_eq!(places(&all, [0.0, 40.0], |_, _| 3.0), Some(vec![1.0, 4.0]));
        assert_eq!(places(&all, [0.0, 4.0], |_, _| 3.0), None);
        // Two of one layer need more than their neighbours of another one between them.
        let all = [lane(0, 10.0), lane(1, 10.0), lane(0, 10.0)];
        let found = places(&all, [0.0, 40.0], |i, j| if (i, j) == (0, 2) { 9.0 } else { 3.0 }).unwrap();
        assert!((found[2] - found[0] - 9.0).abs() < 1e-9 && found[1] - found[0] >= 3.0);
    }

    #[test]
    fn neighbours_turn_one_after_the_other() {
        // Three at the least distance, all to the right by 5.
        let way = |at: f64| Way { at, from: [at + 5.0, 20.0] };
        let all = [way(0.0), way(1.0), way(2.0)];
        let found = turns(&all, 2.0, 45.0, |_| 1.0).unwrap();
        assert_eq!(found[2], 2.0);
        // The distance of slanted neighbours is what it was.
        for i in 0..2 {
            let late = found[i] - found[i + 1];
            assert!((late - (22.5_f64).to_radians().tan()).abs() < 1e-9);
            assert!(((1.0 + late) * (0.5_f64).sqrt() - 1.0).abs() < 1e-9);
        }
        assert!(turns(&all.map(|w| Way { from: [w.from[0], 7.5], ..w }), 2.0, 45.0, |_| 1.0).is_none());
        // To the left it is the other way round.
        let way = |at: f64| Way { at, from: [at - 5.0, 20.0] };
        let found = turns(&[way(0.0), way(1.0)], 2.0, 45.0, |_| 1.0).unwrap();
        assert!(found[1] > found[0] && found[0] == 2.0);
    }
}
