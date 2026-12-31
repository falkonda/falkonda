//! Leaves out steps for as long as the same thing still breaks.

use crate::{End, Row, child};
use std::time::{Duration, Instant};

/// Nobody waits longer than this for a shorter way.
const LONGEST: Duration = Duration::from_secs(400);

pub fn shorten(row: &Row, end: End) -> (Row, End) {
    let from = Instant::now();
    let number = |d: &String| d.split(' ').next().and_then(|n| n.parse::<usize>().ok());
    let mut steps: Vec<usize> = end.done.iter().filter_map(number).collect();
    let mut best = end;
    let mut size = steps.len().div_ceil(2).max(1);
    while !steps.is_empty() {
        let (mut at, mut shorter) = (0, false);
        while at < steps.len() {
            if from.elapsed() > LONGEST {
                return (Row { only: Some(steps), ..row.clone() }, best);
            }
            let to = (at + size).min(steps.len());
            let fewer: Vec<usize> = steps[..at].iter().chain(&steps[to..]).copied().collect();
            let end = child(&Row { only: Some(fewer.clone()), ..row.clone() });
            if end.kind == best.kind {
                // What came after the fault was not needed either.
                steps = fewer.into_iter().take(end.done.len()).collect();
                (best, shorter) = (end, true);
            } else {
                at = to;
            }
        }
        if size == 1 && !shorter {
            break;
        }
        size = (size / 2).max(1);
    }
    (Row { only: Some(steps), ..row.clone() }, best)
}
