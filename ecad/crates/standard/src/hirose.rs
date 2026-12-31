//! Hirose DF40: small connectors from board to board, by the catalogue of September 2022. The receptacles
//! without metal at their ends; the pads of the headers are not in the text of any sheet.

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
