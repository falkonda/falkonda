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

/// LTMM: pins of 2.00 mm pitch in a box, for the surface. By the maker's drawing of the part and the layout
/// on its sheet F-202-1: the pads are 1.01 mm wide, 8.05 mm from end to end, with 1.27 mm between them (as
/// long as the leads, 7.79 mm, and an eighth more at each side), the holes for clips 1.19 mm.
pub(crate) fn boxes() -> Vec<(String, String)> {
    const PITCH: f64 = 2.0;
    let counts = [4, 5, 6, 7, 8, 10, 12, 13, 15, 17, 20, 22, 25];
    let mut out = Vec::new();
    for (count, clips) in counts.into_iter().flat_map(|n| [(n, false), (n, true)]) {
        let (long, away) = ((8.05 - 1.27) / 2.0, (8.05 + 1.27) / 4.0);
        let mut pads: Vec<Pad> = (0..count)
            .flat_map(|i| [(2 * i + 1, i, away), (2 * i + 2, i, -away)])
            .map(|(number, i, y)| Pad {
                number: number.to_string(),
                at: ((i as f64 - (count - 1) as f64 / 2.0) * PITCH, y),
                size: (1.01, long),
                hole: None,
            })
            .collect();
        let whole = count as f64 * PITCH;
        if clips {
            let x = (whole + 1.52) / 2.0;
            pads.extend([-x, x].map(|x| Pad::boss((x, 0.0), 1.19)));
        }
        let (part, clip, held) =
            if clips { ("-LC", "_LockingClip", ", with clips that hold it") } else { ("", "", "") };
        // The key of 0.51 mm stands out at one side; which one is not said, so there is room at both.
        let half = ((whole + 2.383) / 2.0, 6.03 / 2.0 + 0.51);
        let file = Plug {
            library: "Connector_Samtec_LTMM",
            name: format!(
                "Samtec_LTMM-{}-02-X-D-SM{part}_2x{count:02}_P2.0mm_Header_Vertical{clip}",
                100 + count
            ),
            about: format!(
                "Low header in a box, Samtec LTMM-{}-02-D-SM{part}, 2 rows of {count}, 2 mm pitch, \
                 for the surface{held}",
                100 + count
            ),
            tags: "samtec header",
            body: [(-half.0, -half.1), half],
            pads,
            has_model: false,
            key: 0.0,
        };
        out.push(file.file());
    }
    out
}

/// HLE with leads through the board, by the drawings of the part (HLE-1XX-02-XX-DV-XE, revision AL, and the
/// sheet F-219): leads of 0.51 x 0.25 mm in rows 7.62 mm apart, with the socket between them (PE), or 2.54 mm
/// apart below it (TE). The drawing of the board is a picture, so the holes are ours.
pub(crate) fn through() -> Vec<(String, String)> {
    /// The lead is 0.57 mm from corner to corner.
    const HOLE: f64 = 0.71;
    /// For pins from below: 0.91 mm from corner to corner, 0.07 mm of play of the leads in their holes, and
    /// 0.1 mm that pin and hole are out of place, all at both sides.
    const ENTRY: f64 = 1.25;
    let mut out = Vec::new();
    for (kind, clips) in [("PE", false), ("PE", true), ("TE", false)] {
        for count in 4..=50 {
            let apart = if kind == "PE" { 7.62 } else { PITCH };
            let x = |i: usize| i as f64 * PITCH;
            let copper = HOLE + 0.6;
            let mut pads: Vec<Pad> = (0..count)
                .flat_map(|i| [(2 * i + 1, (x(i), 0.0)), (2 * i + 2, (x(i), apart))])
                .map(|(number, at)| Pad {
                    number: number.to_string(),
                    at,
                    size: (copper, copper),
                    hole: Some(HOLE),
                })
                .collect();
            if kind == "PE" {
                let places = (0..count).flat_map(|i| [(x(i), 2.54), (x(i), 5.08)]);
                pads.extend(places.map(|at| Pad::boss(at, ENTRY)));
            }
            let (part, held) = if clips { ("-LC", ", with clips that hold it") } else { ("", "") };
            if clips {
                let places = [PITCH / 2.0, x(count - 1) - PITCH / 2.0];
                pads.extend(places.map(|x| Pad::boss((x, apart / 2.0), 1.19)));
            }
            let words =
                if kind == "PE" { "pins pass through the board" } else { "pins from above" };
            let file = Plug {
                library: "Connector_Samtec_HLE_THT",
                name: format!(
                    "Samtec_HLE-{}-02-xx-DV-{kind}{part}_2x{count:02}_P2.54mm_Horizontal",
                    100 + count
                ),
                about: format!(
                    "Low socket for pins of 0.64 mm, Samtec HLE-{}-02-DV-{kind}{part}, 2 rows of {count}, \
                     2.54 mm pitch, {words}{held}",
                    100 + count
                ),
                tags: "samtec socket",
                body: [
                    (-PITCH / 2.0, apart / 2.0 - 2.54),
                    (x(count - 1) + PITCH / 2.0, apart / 2.0 + 2.54),
                ],
                pads,
                has_model: false,
                key: 0.0,
            };
            out.push(file.file());
        }
    }
    out
}
