//! Molex Milli-Grid 87832: box headers with two rows for the surface, by the drawing SD-87832-0001.
//!
//! The table there has the length as 2.65 mm more than the number of contacts. The two rows of pads, 2.75 mm
//! long, are 1.5 mm apart, which makes the 7 mm over both that the drawing asks for; the plastic is 6.3 mm deep.
//! The pegs are 0.85 mm thick, in holes of 1 mm.

use crate::plug::{Pad, Plug};

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for columns in 2..=25_usize {
        for has_slot in [false, true] {
            for has_pegs in [false, true] {
                // The drawing has all; these are the ones that are made.
                if !has_slot && columns > 6 || columns == 2 && (has_slot || has_pegs) {
                    continue;
                }
                out.push(plug(columns, has_slot, has_pegs).file());
            }
        }
    }
    out
}

fn plug(columns: usize, has_slot: bool, has_pegs: bool) -> Plug {
    let count = 2 * columns;
    // From the middle to the last contact.
    let end = (columns - 1) as f64;
    let half = (count as f64 + 2.65) / 2.0;
    let [near, far] = [1.5 / 2.0, 1.5 / 2.0 + 2.75];
    let mut pads: Vec<Pad> = (0..count)
        .map(|i| {
            let y = (near + far) / 2.0;
            Pad {
                number: (i + 1).to_string(),
                at: ((i / 2) as f64 * 2.0 - end, if i % 2 == 0 { y } else { -y }),
                size: (1.0, far - near),
                hole: None,
            }
        })
        .collect();
    let mut name = format!("Molex_87832{count:02}xx_2x{columns:02}_P2.0mm_Header_Vertical");
    let mut about = format!(
        "Box header of Molex, Milli-Grid 87832, 2 rows of {columns}, 2 mm pitch, upright, for the surface"
    );
    if has_slot {
        name += "_Polarized";
        about += ", with a slot for the key of the plug";
    }
    if has_pegs {
        name += "_MountingPegs";
        about += ", with pegs";
        // Between the last two columns.
        pads.extend([-1.0, 1.0].map(|side| Pad::boss((side * (end - 1.0), 0.0), 1.0)));
    }
    Plug {
        library: "Connector_Molex_Milligrid",
        name,
        about,
        tags: "connector Molex Milli-Grid header shrouded",
        body: [(-half, -3.15), (half, 3.15)],
        pads,
        has_model: false,
        key: 0.0,
    }
}
