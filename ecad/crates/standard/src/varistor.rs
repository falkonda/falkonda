//! Varistors with wires: EPCOS SIOV S05 to S20, by the tables in B722 (June 2017 and December 2007). The
//! wires are at both sides of the disc, so the second one is not in line with the first.

use crate::plug::{Pad, Plug};

/// Diameter, pitch, the thickest wire, hole. Then for each voltage how thick it is and how far the wires
/// are apart in that direction, both in tenths of a millimetre.
type Discs = (&'static str, f64, f64, f64, &'static [(u32, u32)]);
#[rustfmt::skip]
const DISCS: [Discs; 5] = [
    ("7", 5.0, 0.65, 0.8, &[
        (33, 12), (34, 13), (35, 14), (35, 12), (36, 13), (36, 15), (37, 16), (39, 18), (33, 12), (33, 12), (34, 13),
        (34, 13), (36, 15), (36, 16), (37, 17), (38, 18), (39, 20), (40, 18), (42, 18), (43, 20), (45, 21), (51, 25),
        (54, 28), (55, 28), (57, 30),
    ]),
    ("9", 5.0, 0.65, 0.8, &[
        (34, 12), (35, 13), (36, 14), (36, 12), (37, 13), (37, 15), (39, 16), (41, 18), (33, 12), (33, 12), (36, 13),
        (34, 13), (36, 15), (36, 16), (37, 17), (38, 18), (40, 20), (40, 18), (42, 18), (44, 20), (45, 21), (52, 25),
        (54, 28), (55, 28), (57, 30),
    ]),
    ("12", 7.5, 0.85, 1.0, &[
        (40, 14), (42, 15), (44, 16), (45, 18), (42, 16), (44, 17), (44, 18), (48, 21), (39, 14), (40, 14), (42, 15),
        (40, 15), (42, 16), (42, 18), (43, 19), (44, 20), (46, 22), (47, 20), (48, 20), (50, 22), (51, 23), (54, 24),
        (58, 27), (61, 29), (62, 30), (63, 31), (67, 34), (71, 37), (75, 40), (79, 44),
    ]),
    ("15.5", 7.5, 0.85, 1.0, &[
        (40, 14), (42, 15), (44, 17), (46, 19), (42, 17), (44, 18), (45, 20), (49, 22), (39, 14), (40, 15), (42, 15),
        (40, 15), (42, 17), (42, 19), (43, 20), (44, 21), (46, 22), (47, 20), (48, 20), (50, 22), (52, 23), (54, 24),
        (59, 27), (61, 29), (63, 30), (64, 31), (68, 34), (72, 37), (75, 40), (80, 44), (110, 67),
    ]),
    ("21.5", 10.0, 1.05, 1.2, &[
        (45, 15), (46, 16), (48, 18), (51, 21), (47, 18), (49, 20), (51, 22), (54, 24), (43, 15), (44, 16), (46, 16),
        (45, 16), (46, 18), (47, 20), (48, 21), (49, 22), (50, 23), (51, 21), (53, 22), (54, 23), (56, 24), (58, 26),
        (63, 28), (65, 31), (67, 31), (68, 33), (71, 35), (75, 39), (79, 42), (84, 45), (114, 69),
    ]),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (across, pitch, wire, hole, kinds) in DISCS {
        assert!(hole - wire > 0.149, "the wire does not fit");
        let mut thick: Vec<u32> = kinds.iter().map(|k| k.0).collect();
        thick.sort();
        thick.dedup();
        for wide in thick {
            // Some voltages have the same thickness and other places for the wires. These may be 1 mm off
            // anyway, so the mean of them is good for all.
            let steps: Vec<f64> =
                kinds.iter().filter(|k| k.0 == wide).map(|k| k.1 as f64 / 10.0).collect();
            let step = steps.iter().sum::<f64>() / steps.len() as f64;
            let wide = wide as f64 / 10.0;
            let half = across.parse::<f64>().expect("a number") / 2.0;
            let pad = |n: usize, at| Pad {
                number: n.to_string(),
                at,
                size: (hole + 0.8, hole + 0.8),
                hole: Some(hole),
            };
            let name = format!("RV_Disc_D{across}mm_W{wide}mm_P{pitch}mm");
            out.push(Plug {
                library: "Varistor",
                about: format!(
                    "Varistor with wires, {across} mm across, {wide} mm thick, wires {pitch} mm apart"
                ),
                tags: "varistor SIOV",
                body: [
                    (pitch / 2.0 - half, (step - wide) / 2.0),
                    (pitch / 2.0 + half, (step + wide) / 2.0),
                ],
                pads: vec![pad(1, (0.0, 0.0)), pad(2, (pitch, step))],
                // KiCad has no body for this one.
                has_model: name != "RV_Disc_D7mm_W3.3mm_P5mm",
                key: 0.0,
                name,
            });
        }
    }
    out.into_iter().map(Plug::file).collect()
}
