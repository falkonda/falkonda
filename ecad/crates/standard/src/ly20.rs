//! JAE LY20: box headers with two rows of 2 mm pitch, by JAE's sheet of the LY series. The table there has the
//! length as 3.6 mm more than from the first contact to the last; the plastic is 5.3 mm deep and begins 1.7 mm
//! before a row, so the two rows, 2 mm apart, are in its middle. Pins of 0.5 mm square stand in holes of 0.8 mm.

use crate::plug::{Pad, Plug, ring};

pub(crate) fn all() -> Vec<(String, String)> {
    (2..=22).map(|columns| plug(columns).file()).collect()
}

fn plug(columns: usize) -> Plug {
    let row = |letter: char, x: f64| {
        (0..columns).map(move |i| Pad {
            number: format!("{letter}{}", i + 1),
            at: (x, i as f64 * 2.0),
            size: (ring(0.8, 2.0), ring(0.8, 2.0)),
            hole: Some(0.8),
        })
    };
    let end = (columns - 1) as f64 * 2.0;
    let order = format!("LY20-{}P-DT1", 2 * columns);
    Plug {
        library: "Connector_JAE",
        name: format!("JAE_{order}_2x{columns:02}_P2.00mm_Vertical"),
        about: format!("Box header, JAE {order}, 2 rows of {columns}, 2 mm pitch, upright"),
        tags: "connector JAE LY20 header",
        body: [(1.0 - 5.3 / 2.0, -1.8), (1.0 + 5.3 / 2.0, end + 1.8)],
        pads: row('a', 0.0).chain(row('b', 2.0)).collect(),
        has_model: false,
        key: 0.0,
    }
}
