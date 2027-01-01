//! Vias in the metal under a chip, which lead its heat to the other side.
//!
//! Solder that runs into a hole is missing under the chip. So the openings for paste leave lanes free, and
//! the vias stand in these.

use crate::draw::mm;
use std::fmt::Write;

/// Hole and copper of a via, as every maker of boards has them at no extra price.
const HOLE: f64 = 0.2;
const RING: f64 = 0.5;
/// Between openings for paste.
const LANE: f64 = 0.35;
/// The nearest that vias stand to each other.
const APART: f64 = 0.6;
/// Metal that is smaller has no room for vias and paste.
const LEAST: f64 = 1.1;
/// From this size on, openings are divided by lanes.
const DIVIDED: f64 = 2.0;

/// The same footprint with vias. `None` where the metal is too small.
pub(crate) fn with(text: &str, number: u32, metal: [f64; 2]) -> Option<String> {
    if metal.iter().any(|m| *m < LEAST) {
        return None;
    }
    let is_paste = |pad: &str| pad.starts_with("(pad \"\" ");
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("(pad ") {
        let end = at + length(&rest[at..]);
        let end = if is_paste(&rest[at..]) { (at, end) } else { (end, end) };
        out.push_str(&rest[..end.0]);
        rest = &rest[end.1..];
    }
    let (openings, vias) = under(metal);
    let size = metal.map(mm);
    let mut more = String::new();
    let _ = write!(
        more,
        "(pad \"{number}\" smd rect (at 0 0) (size {} {}) (property pad_prop_heatsink) \
         (layers \"B.Cu\") (zone_connect 2))",
        size[0], size[1]
    );
    for v in vias {
        let _ = write!(
            more,
            "(pad \"{number}\" thru_hole circle (at {} {}) (size {RING} {RING}) (drill {HOLE}) \
             (property pad_prop_heatsink) (layers \"*.Cu\") (remove_unused_layers no) (zone_connect 2))",
            mm(v[0]),
            mm(v[1])
        );
    }
    for [at, size] in openings {
        let _ = write!(
            more,
            "(pad \"\" smd roundrect (at {} {}) (size {} {}) (layers \"F.Paste\") (roundrect_rratio {}))",
            mm(at[0]),
            mm(at[1]),
            mm(size[0]),
            mm(size[1]),
            mm((0.1 / size[0].min(size[1])).min(0.25))
        );
    }
    let end = rest.rfind(')')?;
    Some(format!("{out}{}{more}{}", &rest[..end], &rest[end..]))
}

/// How long the first bracket is, up to the one that closes it.
pub(crate) fn length(text: &str) -> usize {
    let mut depth = 0;
    let end = text.find(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth == 0
    });
    end.expect("brackets are in pairs") + 1
}

type Opening = [[f64; 2]; 2];

/// Openings for paste, by middle and size, and vias.
fn under(metal: [f64; 2]) -> (Vec<Opening>, Vec<[f64; 2]>) {
    let cells = metal.map(|m| if m < DIVIDED { 1 } else { ((m / 1.4).round() as u32).max(2) });
    if cells == [1, 1] {
        // No lane: one via in each corner, and a cross of paste between them.
        let corner = metal.map(|m| m / 2.0 - RING / 2.0);
        let bar = metal.map(|m| m - RING - HOLE - 0.1);
        let whole = metal.map(|m| m - 0.1);
        let openings = vec![[[0.0; 2], [whole[0], bar[1]]], [[0.0; 2], [bar[0], whole[1]]]];
        let vias = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
        return (openings, vias.map(|s| [s[0] * corner[0], s[1] * corner[1]]).to_vec());
    }
    let cell = [0, 1].map(|i| metal[i] / cells[i] as f64);
    let place = |i: usize, n: u32| (n as f64 + 0.5) * cell[i] - metal[i] / 2.0;
    let mut openings = Vec::new();
    for (y, x) in (0..cells[1]).flat_map(|y| (0..cells[0]).map(move |x| (y, x))) {
        openings.push([[place(0, x), place(1, y)], cell.map(|c| c - LANE)]);
    }
    let lanes = |i: usize| {
        (1..cells[i]).map(move |n| n as f64 * cell[i] - metal[i] / 2.0).collect::<Vec<_>>()
    };
    // At each crossing and at the ends, and evenly between these.
    let along = |i: usize| {
        let reach = metal[i] / 2.0 - RING / 2.0;
        let mut stops = vec![-reach];
        stops.extend(lanes(i));
        stops.push(reach);
        let mut all = vec![-reach];
        for pair in stops.windows(2) {
            let count = ((pair[1] - pair[0]) / APART + 1e-9).floor().max(1.0);
            let step = (pair[1] - pair[0]) / count;
            all.extend((1..=count as u32).map(|n| pair[0] + n as f64 * step));
        }
        all
    };
    let mut vias: Vec<[f64; 2]> = Vec::new();
    let mut add = |v: [f64; 2]| {
        if vias.iter().all(|o| (o[0] - v[0]).hypot(o[1] - v[1]) > 0.3) {
            vias.push(v);
        }
    };
    for x in lanes(0) {
        along(1).into_iter().for_each(|y| add([x, y]));
    }
    for y in lanes(1) {
        along(0).into_iter().for_each(|x| add([x, y]));
    }
    (openings, vias)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the size: no hole under paste, enough paste but not so much that the chip swims, and
    /// copper and holes with room between them.
    #[test]
    fn paste_and_holes_are_apart() {
        let sizes: Vec<f64> = (22..=200).map(|n| n as f64 * 0.05).collect();
        for metal in sizes.iter().flat_map(|x| sizes.iter().map(|y| [*x, *y])) {
            let (openings, vias) = under(metal);
            assert!(vias.len() >= 2, "{metal:?}: {vias:?}");
            for (n, v) in vias.iter().enumerate() {
                assert!(
                    (0..2).all(|i| v[i].abs() + RING / 2.0 < metal[i] / 2.0 + 1e-6),
                    "{metal:?}"
                );
                for o in &vias[..n] {
                    let apart = (o[0] - v[0]).hypot(o[1] - v[1]);
                    assert!(apart > HOLE + 0.25, "{metal:?}: {v:?} {o:?}");
                }
                for [at, size] in &openings {
                    let out = [0, 1].map(|i| ((v[i] - at[i]).abs() - size[i] / 2.0).max(0.0));
                    assert!(out[0].hypot(out[1]) > HOLE / 2.0 + 0.04, "{metal:?}: {v:?}");
                }
            }
            let area = |s: &[f64; 2]| s[0] * s[1];
            let twice =
                if vias.len() == 4 && openings.len() == 2 && openings[0][0] == openings[1][0] {
                    openings[1][1][0] * openings[0][1][1]
                } else {
                    0.0
                };
            let part = (openings.iter().map(|[_, s]| area(s)).sum::<f64>() - twice) / area(&metal);
            assert!((0.4..0.8).contains(&part), "{metal:?}: {part}");
        }
    }
}
