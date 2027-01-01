//! The end of a cable as one sees it who pushes the wires in: where the place for each contact is.
//!
//! A plug that stands on its board is looked into from above. The housing of the cable sits on it, and its wires come
//! towards whoever looks. So its places lie just as the pads do from above, and not mirrored.

use crate::member::{Part, is_contact};

/// The places of a housing, seen from the side of the wires.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Face {
    /// The number of each, with its place to the right and down, in millimetres.
    pub holes: Vec<(String, [f64; 2])>,
    /// It was worked out from the plug on the board. Else they are only in their order.
    pub is_sure: bool,
}

/// Millimetres between two places where nobody knows.
const APART: f64 = 2.5;

pub fn face(part: &Part) -> Face {
    let Some(stands) = &part.stands else { return in_order(&part.footprint, part.contacts().map(|(_, p)| p.number.clone()).collect()) };
    let mut holes: Vec<(String, [f64; 2])> = Vec::new();
    for p in stands.pads.iter().filter(|p| is_contact(&p.number)) {
        if !holes.iter().any(|h| h.0 == p.number) {
            holes.push((p.number.clone(), [p.at[0], -p.at[1]]));
        }
    }
    let reach = |i: usize| {
        let all = holes.iter().map(|h| h.1[i]);
        all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
    };
    let name = part.footprint.to_uppercase();
    let lies = ["HORIZONTAL", "RIGHTANGLE", "RIGHT_ANGLE", "ANGLED"].iter().any(|w| name.contains(w));
    if lies && reach(1) > reach(0) {
        // It opens to the right, as such headers are drawn in the libraries. Who looks into it has pin 1 at the right.
        holes.iter_mut().for_each(|h| h.1 = [-h.1[1], h.1[0]]);
    } else if !lies && reach(1) > reach(0) {
        // Long ones are drawn lying, turned to the left.
        holes.iter_mut().for_each(|h| h.1 = [h.1[1], -h.1[0]]);
    }
    let least = |i: usize| holes.iter().map(|h| h.1[i]).fold(f64::MAX, f64::min);
    let corner = [least(0), least(1)];
    holes.iter_mut().for_each(|h| h.1 = [0, 1].map(|i| ((h.1[i] - corner[i]) * 100.0).round() / 100.0));
    // With two rows that lie flat nobody sees from the pads which one is the upper.
    let rows = { let mut y: Vec<i64> = holes.iter().map(|h| (h.1[1] * 10.0) as i64).collect(); y.sort_unstable(); y.dedup(); y.len() };
    Face { is_sure: !lies || rows == 1, holes }
}

/// Places for these numbers where only the name of the plug is known.
pub fn in_order(kind: &str, pins: Vec<String>) -> Face {
    let name = kind.to_uppercase().replace([' ', '-', '_'], "");
    let n = pins.len();
    let is_dsub = ["DSUB", "SUBD", "DB9", "DE9", "DB25", "DB15"].iter().any(|w| name.contains(w)) && [9, 15, 25, 37, 50].contains(&n);
    let at = |i: usize| -> [f64; 2] {
        if is_dsub {
            // The longer row is above. From the side of the wires a female has pin 1 at the left, a male at the right.
            let long = n.div_ceil(2);
            let (x, y) = if i < long { (i as f64, 0.0) } else { ((i - long) as f64 + 0.5, 1.0) };
            let is_male = !name.contains("FEMALE") && name.contains("MALE");
            return [2.77 * if is_male { (long - 1) as f64 - x } else { x }, 2.84 * y];
        }
        if ["2X", "02X"].iter().any(|w| name.contains(w)) && n % 2 == 0 {
            return [APART * (i / 2) as f64, APART * (i % 2) as f64];
        }
        [APART * i as f64, 0.0]
    };
    Face { holes: pins.into_iter().enumerate().map(|(i, p)| (p, at(i))).collect(), is_sure: is_dsub }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::member::{Pad, Sort, Stands};

    fn part(footprint: &str, pads: &[[f64; 2]]) -> Part {
        let pads = pads.iter().enumerate().map(|(i, at)| Pad { number: (i + 1).to_string(), at: *at, is_through: true }).collect();
        Part {
            reference: "J1".into(),
            value: String::new(),
            footprint: footprint.into(),
            symbol: String::new(),
            sort: Sort::Plug,
            pins: Vec::new(),
            stands: Some(Stands { at: [0.0; 2], degrees: 0.0, is_behind: false, pads }),
        }
    }

    fn holes(f: &Face) -> Vec<[f64; 2]> {
        f.holes.iter().map(|h| h.1).collect()
    }

    #[test]
    fn a_standing_plug_is_seen_as_from_above() {
        // KiCad draws JST PH with pin 1 at the left. A 2x2 header has pin 2 to the right of pin 1, and lies here.
        let ph = face(&part("Connector_JST:JST_PH_B3B-PH-K_1x03_P2.00mm_Vertical", &[[0.0, 0.0], [2.0, 0.0], [4.0, 0.0]]));
        assert_eq!((holes(&ph), ph.is_sure), (vec![[0.0, 0.0], [2.0, 0.0], [4.0, 0.0]], true));
        let box_header = face(&part("x:IDC-Header_2x03_P2.54mm_Vertical", &[[0.0, 0.0], [2.54, 0.0], [0.0, -2.54], [2.54, -2.54], [0.0, -5.08], [2.54, -5.08]]));
        // Turned a quarter to the left: pin 1 at the left below, pin 2 above it, and nothing is mirrored.
        assert_eq!(holes(&box_header)[..3], [[0.0, 2.54], [0.0, 0.0], [2.54, 2.54]]);
    }

    #[test]
    fn sockets_for_computers_have_two_rows() {
        let pins = || (1..=9).map(|i| i.to_string()).collect::<Vec<_>>();
        let (female, male) = (in_order("D-Sub female", pins()), in_order("D-Sub male", pins()));
        assert!(holes(&female)[0][0] < holes(&female)[4][0] && holes(&male)[0][0] > holes(&male)[4][0]);
        assert!(female.is_sure && holes(&female)[5][1] > 0.0);
        assert!(!in_order("Molex KK", pins()).is_sure);
    }
}
