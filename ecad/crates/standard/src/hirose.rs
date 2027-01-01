//! Hirose DF40: small connectors from board to board, by the catalogue of September 2022. The receptacles
//! without metal at their ends; the pads of the headers are not in the text of any sheet.
//! DF11: upright headers in two rows. FH26: sockets for flat cables.

use crate::plug::{Pad, Plug};

/// The kind, how high the two are together, how deep the plastic is, and which ones there are.
const KINDS: [(&str, &str, f64, &[usize]); 6] = [
    ("C", "1.5", 2.88, &[20, 24, 30, 34, 40, 50, 60, 70, 80, 90, 100]),
    ("C(2.0)", "2.0", 2.94, &[20, 24, 30, 40, 50, 60, 70, 80]),
    ("HC(2.5)", "2.5", 2.94, &[20, 30, 40, 50, 60]),
    ("HC(3.0)", "3.0", 2.94, &[30, 40, 44, 50, 60, 70, 80, 90, 100]),
    ("HC(3.5)", "3.5", 2.94, &[20, 30, 40, 50, 60, 80]),
    ("HC(4.0)", "4.0", 2.94, &[40, 50, 60, 80, 90]),
];

pub(crate) fn small() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (kind, high, deep, counts) in KINDS {
        for &all in counts {
            let count = all / 2;
            let end = (count - 1) as f64 * 0.2;
            // The two rows of pads are 2.38 mm apart inside and 3.78 mm outside.
            let y = (2.38 + 3.78) / 4.0;
            let pad = |number: usize, x: f64, y: f64| Pad {
                number: number.to_string(),
                at: (x, y),
                size: (0.2, (3.78 - 2.38) / 2.0),
                hole: None,
            };
            let pads = (0..count).flat_map(|i| {
                let x = i as f64 * 0.4 - end;
                [pad(2 * i + 1, x, y), pad(2 * i + 2, x, -y)]
            });
            let half = end + 1.5;
            let order = format!("DF40{kind}-{all}DS-0.4V");
            out.push(
                Plug {
                    library: "Connector_Hirose_DF40",
                    name: format!("Hirose_{order}_2x{count:02}_P0.4mm"),
                    about: format!(
                        "Receptacle from board to board, Hirose {order}, 2 rows of {count}, 0.4 mm pitch, \
                         {high} mm between the boards"
                    ),
                    tags: "hirose df40 board to board mezzanine",
                    body: [(-half, -deep / 2.0), (half, deep / 2.0)],
                    pads: pads.collect(),
                    has_model: false,
                    key: 0.0,
                }
                .file(),
            );
        }
    }
    out
}

/// DF11: the plastic is 5 mm deep and 2 mm longer at both ends than the contacts, the holes are 0.8 to 0.9 mm.
pub(crate) fn boxes() -> Vec<(String, String)> {
    const PITCH: f64 = 2.0;
    [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        .map(|columns: usize| {
            let count = 2 * columns;
            let order = format!("DF11-{count}DP-2DSA");
            let pads = (0..count).map(|i| Pad {
                number: (i + 1).to_string(),
                at: ((i / 2) as f64 * PITCH, (i % 2) as f64 * PITCH),
                size: (1.2, 1.65),
                hole: Some(0.85),
            });
            Plug {
                library: "Connector_Hirose",
                name: format!("Hirose_{order}_2x{columns:02}_P2.00mm_Vertical"),
                about: format!("Header, Hirose {order}, 2 rows of {columns}, 2 mm pitch, upright"),
                tags: "connector Hirose DF11 header",
                body: [(-2.0, -1.5), ((columns - 1) as f64 * PITCH + 2.0, 3.5)],
                pads: pads.collect(),
                has_model: false,
                key: 0.0,
            }
            .file()
        })
        .to_vec()
}

/// FH26 by its catalogue D49355: the odd contacts at one side, the even ones at the other, 3.6 mm over
/// both and 2.15 mm between them. The metal at the ends starts 0.2 mm further in than the odd ones and
/// 0.5 mm from the middle of the last one.
pub(crate) fn flat() -> Vec<(String, String)> {
    [13, 15, 17, 19, 21, 23, 25, 27, 29, 31, 33, 35, 37, 39, 41, 45, 51, 57, 61, 71]
        .map(|count: usize| {
            let end = (count - 1) as f64 * 0.15;
            let mut pads: Vec<Pad> = (0..count)
                .map(|i| {
                    let (x, long) = if i % 2 == 0 { (-1.4, 0.8) } else { (1.475, 0.65) };
                    Pad {
                        number: (i + 1).to_string(),
                        at: (x, i as f64 * 0.3 - end),
                        size: (long, 0.3),
                        hole: None,
                    }
                })
                .collect();
            pads.extend([-1.0, 1.0].map(|side| Pad {
                number: "MP".to_owned(),
                at: (-1.125, side * (end + 0.7)),
                size: (0.95, 0.4),
                hole: None,
            }));
            let half = (count as f64 * 0.3 + 1.5) / 2.0;
            Plug {
                library: "Connector_FFC-FPC",
                name: format!("Hirose_FH26-{count}S-0.3SHW_2Rows-{count}Pins-1MP_P0.60mm_Horizontal"),
                about: format!(
                    "Socket for flat cables, Hirose FH26-{count}S-0.3SHW, {count} contacts, 0.3 mm pitch"
                ),
                tags: "connector Hirose FH26 FFC FPC",
                body: [(-1.6, -half), (1.6, half)],
                pads,
                has_model: true,
                key: 0.0,
            }
            .file()
        })
        .to_vec()
}
