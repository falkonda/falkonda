//! The files themselves.

use crate::{File, How, Run, Way};
use std::fmt::Write;

/// Above the board while it goes from one place to the next, in mm.
const SAFE: f64 = 2.0;
/// How fast machines of this size go through the air, in mm a minute. Only for the time it takes.
const FAST: f64 = 1500.0;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Always the nearest one next. Ways that go through the board keep their order: the outline is last.
pub fn in_order(ways: &mut Vec<Way>) {
    if ways.len() > 20_000 || ways.iter().any(|w| w.first().zip(w.last()).is_some_and(|(a, b)| a[2] != b[2])) {
        return;
    }
    let mut left = std::mem::take(ways);
    left.retain(|w| !w.is_empty());
    let mut at = [0.0; 3];
    while !left.is_empty() {
        let next = (0..left.len()).min_by(|a, b| far(at, left[*a][0]).total_cmp(&far(at, left[*b][0]))).unwrap_or(0);
        let way = left.swap_remove(next);
        at = *way.last().unwrap_or(&at);
        ways.push(way);
    }
}

fn digits(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

pub fn file(run: &Run, how: &How) -> File {
    let [copper, board, down] = how.feeds.map(|f| f.max(1));
    let is_outline = run.ways.iter().any(|w| w.first().zip(w.last()).is_some_and(|(a, b)| a[2] != b[2]));
    let along = if is_outline { board } else { copper };
    let mut out = format!("(Falkonda: {})\n(Tool: {})\n", run.name, run.tool);
    out += "(Zero is the lower left corner of the board and its surface)\nG21\nG90\nG17\nG94\n";
    _ = writeln!(out, "G0 Z{}\nM3 S{}\nG4 P2", digits(SAFE), how.spindle);
    let (mut at, mut minutes) = ([0.0, 0.0, SAFE], 0.0);
    for way in &run.ways {
        let Some(first) = way.first() else { continue };
        _ = writeln!(out, "G0 X{} Y{}", digits(first[0]), digits(first[1]));
        minutes += (far(at, *first) + 2.0 * SAFE) / FAST;
        _ = writeln!(out, "G1 Z{} F{down}", digits(first[2]));
        minutes += (SAFE - first[2]) / f64::from(down);
        at = *first;
        let mut feed = down;
        for p in &way[1..] {
            let (flat, deeper) = (far(at, *p), at[2] - p[2]);
            if flat > 0.0 {
                _ = write!(out, "G1 X{} Y{}", digits(p[0]), digits(p[1]));
                if feed != along {
                    _ = write!(out, " F{along}");
                }
                out.push('\n');
                (feed, minutes) = (along, minutes + flat / f64::from(along));
            }
            if deeper != 0.0 {
                _ = writeln!(out, "G1 Z{} F{down}", digits(p[2]));
                (feed, minutes) = (down, minutes + deeper.abs() / f64::from(down));
            }
            at = *p;
        }
        _ = writeln!(out, "G0 Z{}", digits(SAFE));
    }
    out += "M5\nG0 X0 Y0\nM30\n";
    File { name: run.name.clone(), tool: run.tool.clone(), text: out, minutes }
}
