//! Chokes for the mains with two windings, and ring cores with one winding that stand on the board.

use crate::plug::{Pad, Plug};

/// Schaffner RN: type, distances between the pins (from 1 to 2, from 1 to 3), the thickness of a pin (up
/// to 0.1 mm more), and the body.
type Mains = (&'static str, [f64; 2], f64, &'static str, &'static str);
const MAINS: [Mains; 17] = [
    ("102", [10.0, 10.0], 0.6, "14.0", "14.0"),
    ("112", [15.0, 10.0], 0.8, "17.7", "17.1"),
    ("114", [20.1, 12.5], 0.8, "22.5", "21.5"),
    ("116", [20.1, 12.5], 0.8, "22.5", "21.5"),
    ("122", [25.0, 15.0], 0.8, "28.0", "27.0"),
    ("142", [30.0, 20.0], 0.8, "33.1", "32.5"),
    ("143", [30.0, 20.0], 0.8, "33.1", "32.5"),
    ("152", [40.0, 15.0], 1.2, "43.0", "41.8"),
    ("202", [5.1, 15.2], 0.8, "8.8", "18.2"),
    ("204", [7.6, 10.0], 0.5, "9.0", "14.0"),
    ("212", [10.0, 15.0], 0.8, "12.5", "18.0"),
    ("214", [12.5, 10.0], 0.8, "15.5", "23.0"),
    ("216", [12.5, 10.0], 0.8, "15.5", "23.0"),
    ("218", [10.0, 12.5], 0.8, "12.5", "18.0"),
    ("222", [15.0, 12.5], 0.8, "18.0", "31.0"),
    ("232", [15.0, 12.5], 0.8, "18.0", "31.0"),
    ("242", [15.0, 12.5], 0.8, "18.0", "31.0"),
];

/// Ring cores: length, width, distance of the wires, maker and series, the thickest wire, hole. Vishay
/// 34079, Bourns 5700 of 07/16.
type Ring = (&'static str, &'static str, &'static str, &'static str, f64, f64);
const RINGS: [Ring; 24] = [
    // Pulse P635 (sizes A to H): wires of 0.51 to 1.63 mm, each up to 0.08 mm more.
    ("14.0", "6.3", "4.57", "Pulse_A", 0.584, 1.0),
    ("17.8", "9.7", "7.11", "Pulse_B", 0.711, 1.0),
    ("21.6", "9.5", "7.11", "Pulse_C", 0.889, 1.2),
    ("26.7", "14.0", "10.16", "Pulse_D", 1.143, 1.5),
    ("35.6", "17.8", "12.70", "Pulse_E", 1.372, 1.8),
    ("41.9", "17.8", "12.70", "Pulse_F", 1.702, 2.0),
    ("21.6", "8.4", "8.38", "Pulse_G", 0.889, 1.2),
    ("16.3", "7.1", "7.11", "Pulse_H", 0.584, 1.0),
    ("16.4", "7.6", "6.60", "Vishay_TJ3", 0.813, 1.2),
    ("16.8", "9.2", "7.10", "Vishay_TJ3", 0.813, 1.2),
    ("16.8", "9.2", "7.10", "Vishay_TJ3_BigPads", 0.813, 1.5),
    ("22.4", "10.2", "7.90", "Vishay_TJ4", 0.813, 1.5),
    // TJ5-HT.
    ("25.4", "14.7", "12.20", "Vishay_TJ5_BigPads", 1.346, 1.5),
    ("35.1", "21.1", "18.50", "Vishay_TJ6", 1.14, 1.5),
    ("41.9", "19.1", "15.80", "Vishay_TJ7", 1.14, 1.5),
    ("48.8", "25.4", "20.80", "Vishay_TJ8", 1.3, 1.7),
    ("67.6", "36.1", "31.80", "Vishay_TJ9", 1.63, 2.0),
    ("14.0", "5.6", "5.30", "Bourns_5700", 0.51, 0.8),
    ("17.8", "8.1", "7.62", "Bourns_5700", 0.64, 0.9),
    ("19.1", "8.1", "7.10", "Bourns_5700", 0.51, 0.8),
    ("21.6", "9.1", "8.40", "Bourns_5700", 0.82, 1.1),
    ("28.6", "14.3", "11.43", "Bourns_5700", 1.63, 1.8),
    ("31.8", "15.9", "13.50", "Bourns_5700", 1.63, 1.8),
    ("54.0", "23.8", "20.10", "Bourns_5700", 1.57, 1.8),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let number = |text: &str| -> f64 { text.parse().expect("the tables hold numbers") };
    let pin = |n: usize, x: f64, y: f64, size: f64, hole: f64| Pad {
        number: n.to_string(),
        at: (x, y),
        size: (size, size),
        hole: Some(hole),
    };
    let mains = MAINS.iter().map(|&(kind, [a, b], thick, long, wide)| {
        // For the thickest pin.
        let hole = thick + 0.25;
        let size = if hole > 1.2 { 2.5 } else { 2.0 };
        let half = (number(long) / 2.0, number(wide) / 2.0);
        Plug {
            library: "Inductor_THT",
            name: format!("Choke_Schaffner_RN{kind}-04-{long}x{wide}mm"),
            about: format!(
                "Choke with two windings against noise on the mains, Schaffner RN{kind}, {long} x \
                 {wide} mm, windings from 1 to 2 and from 3 to 4"
            ),
            tags: "common mode choke",
            body: [(a / 2.0 - half.0, b / 2.0 - half.1), (a / 2.0 + half.0, b / 2.0 + half.1)],
            pads: vec![
                pin(1, 0.0, 0.0, size, hole),
                pin(2, a, 0.0, size, hole),
                pin(3, 0.0, b, size, hole),
                pin(4, a, b, size, hole),
            ],
            has_model: false,
            key: 0.0,
        }
    });
    let rings = RINGS.iter().map(|&(long, wide, pitch, series, wire, hole)| {
        let name = format!("L_Toroid_Vertical_L{long}mm_W{wide}mm_P{pitch}mm_{series}");
        assert!(hole - wire > 0.149, "{name}: the wire does not fit");
        // Pulse prints 10.41 mm for this one, the name has the length of its wires.
        let wide = if series == "Pulse_C" { "10.4" } else { wide };
        let (half, y) = ((number(long) / 2.0, number(wide) / 2.0), number(pitch));
        Plug {
            library: "Inductor_THT",
            name,
            about: format!(
                "Inductor on a ring core that stands on the board, {}, {long} x {wide} mm, wires \
                 {pitch} mm apart",
                series.replace("_BigPads", ", large pads").replace('_', " ")
            ),
            tags: "inductor toroid",
            body: [(-half.0, y / 2.0 - half.1), (half.0, y / 2.0 + half.1)],
            pads: vec![pin(1, 0.0, 0.0, 2.0 * hole, hole), pin(2, 0.0, y, 2.0 * hole, hole)],
            has_model: false,
            key: 0.0,
        }
    });
    mains.chain(rings).map(Plug::file).collect()
}
