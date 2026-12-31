//! Samtec HLE: sockets for pins of 2.54 mm pitch that lie flat on the board, by the maker's drawing
//! "HLE-DV-FOOTPRINT", revision F, and the drawing of the part, revision AY.

use crate::plug::{Pad, Plug};

/// What holds the socket in place: nothing but solder, two pins of plastic, two clips of metal.
const HOLDS: [(&str, &str, f64); 3] = [
    ("", "", 0.0),
    ("-A", ", with pins that place it", 1.78),
    ("-LC", ", with clips that hold it", 1.19),
];
const PITCH: f64 = 2.54;

pub(crate) fn sockets() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for from_below in [false, true] {
        for hold in HOLDS {
            // The plastic pins need four contacts in a row.
            let least = if hold.0 == "-A" { 4 } else { 2 };
            out.extend((least..=50).map(|count| socket(count, from_below, hold)));
        }
    }
    out
}

fn socket(
    count: usize,
    from_below: bool,
    (hold, held, peg): (&str, &str, f64),
) -> (String, String) {
    let (below, words) =
        if from_below { ("-BE", ", pins come through the board from below") } else { ("", "") };
    // Length of a pad, and from the middle of one row of pads to the other: from end to end it is 7.34
    // and 7.12 mm.
    let (long, apart) = if from_below { (1.68, 5.44) } else { (2.29, 5.05) };
    let middle = (count - 1) as f64 / 2.0;
    let x = |i: usize| (i as f64 - middle) * PITCH;
    let mut pads: Vec<Pad> = (0..count)
        .flat_map(|i| [(2 * i + 1, x(i), -apart / 2.0), (2 * i + 2, x(i), apart / 2.0)])
        .map(|(number, x, y)| Pad {
            number: number.to_string(),
            at: (x, y),
            size: (1.27, long),
            hole: None,
        })
        .collect();
    if from_below {
        let places = (0..count).flat_map(|i| [(x(i), -PITCH / 2.0), (x(i), PITCH / 2.0)]);
        pads.extend(places.map(|at| Pad::boss(at, 0.97)));
    }
    if peg > 0.0 {
        // Between the last two contacts at both ends, which is the same place if there are only two.
        let end = (count - 2) as f64 / 2.0 * PITCH;
        let places = if count == 2 { vec![0.0] } else { vec![-end, end] };
        pads.extend(places.into_iter().map(|x| Pad::boss((x, 0.0), peg)));
    }
    let half = count as f64 * PITCH / 2.0;
    Plug {
        library: "Connector_Samtec_HLE_SMD",
        name: format!(
            "Samtec_HLE-{}-02-xxx-DV{below}{hold}_2x{count:02}_P2.54mm_Horizontal",
            100 + count
        ),
        about: format!(
            "Low socket for pins of 0.64 mm, Samtec HLE-{}-02-DV{below}{hold}, 2 rows of {count}, \
             2.54 mm pitch{words}{held}",
            100 + count
        ),
        tags: "samtec socket",
        body: [(-half, -2.54), (half, 2.54)],
        pads,
        has_model: false,
        key: 0.0,
    }
    .file()
}
