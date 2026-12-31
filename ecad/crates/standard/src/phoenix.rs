//! Headers of Phoenix Contact for terminals that are plugged in: MC and MCV 1,5, MSTB and MSTBV 2,5,
//! GMSTB and GMSTBV 2,5. And terminals with springs, SPT 1,5, 2,5 and 5. All sizes by the drawings and drilling plans of the maker.

use crate::plug::{Pad, Plug};

/// One size of plug, lying or upright.
struct Family {
    library: &'static str,
    /// Of the plain ones, and of those with a nut for the screws of the plug at both ends.
    names: [&'static str; 2],
    is_upright: bool,
    /// Pins, and the hole that the maker wants for them.
    pin: &'static str,
    hole: f64,
    /// From the middle of the pins to the back and to the side where the plug comes from. For upright
    /// ones, to both sides.
    depth: [f64; 2],
    /// From the pins to the screws that hold the flanges on the board, further to the front.
    screw: f64,
    most: usize,
    pitches: &'static [Pitch],
}

/// Pitch as in the name and with two digits, from the outer pin to the end without a flange, and with a
/// flange to the screw and to the end.
type Pitch = (&'static str, &'static str, f64, Option<[f64; 2]>);

const MC: &[Pitch] =
    &[("-3.5", "3.50", 2.45, Some([4.3, 6.9])), ("-3.81", "3.81", 2.6, Some([4.5, 7.1]))];
const MC_HIGH: &[Pitch] = &[("-5.08", "5.08", 2.54, Some([4.5, 7.1]))];
const MSTB: &[Pitch] =
    &[("", "5.00", 3.5, Some([5.0, 7.5])), ("-5,08", "5.08", 3.54, Some([5.08, 7.62]))];
const GMSTB: &[Pitch] = &[("", "7.50", 3.75, None), ("-7,62", "7.62", 3.81, Some([6.1, 9.1]))];

const FAMILIES: [Family; 8] = [
    Family {
        library: "Connector_Phoenix_MC",
        names: ["MC_1,5", "MC_1,5"],
        is_upright: false,
        pin: "0.8 x 0.8",
        hole: 1.2,
        depth: [1.2, 8.0],
        screw: 0.9,
        most: 16,
        pitches: MC,
    },
    Family {
        library: "Connector_Phoenix_MC",
        names: ["MCV_1,5", "MCV_1,5"],
        is_upright: true,
        pin: "0.8 x 0.8",
        hole: 1.2,
        depth: [4.25, 3.0],
        screw: 0.0,
        most: 16,
        pitches: MC,
    },
    Family {
        library: "Connector_Phoenix_MC_HighVoltage",
        names: ["MC_1,5", "MC_1,5"],
        is_upright: false,
        pin: "0.8 x 0.8",
        hole: 1.2,
        depth: [1.2, 8.0],
        screw: 0.9,
        most: 12,
        pitches: MC_HIGH,
    },
    Family {
        library: "Connector_Phoenix_MC_HighVoltage",
        names: ["MCV_1,5", "MCV_1,5"],
        is_upright: true,
        pin: "0.8 x 0.8",
        hole: 1.2,
        depth: [4.35, 2.9],
        screw: 0.0,
        most: 12,
        pitches: MC_HIGH,
    },
    Family {
        library: "Connector_Phoenix_MSTB",
        names: ["MSTBA_2,5", "MSTB_2,5"],
        is_upright: false,
        pin: "1 x 1",
        hole: 1.4,
        depth: [2.0, 10.0],
        screw: 2.5,
        most: 16,
        pitches: MSTB,
    },
    Family {
        library: "Connector_Phoenix_MSTB",
        names: ["MSTBVA_2,5", "MSTBV_2,5"],
        is_upright: true,
        pin: "1 x 1",
        hole: 1.4,
        depth: [4.8, 3.8],
        screw: 0.0,
        most: 16,
        pitches: MSTB,
    },
    Family {
        library: "Connector_Phoenix_GMSTB",
        names: ["GMSTBA_2,5", "GMSTB_2,5"],
        is_upright: false,
        pin: "1 x 1",
        hole: 1.4,
        depth: [2.0, 10.0],
        screw: 2.5,
        most: 12,
        pitches: GMSTB,
    },
    Family {
        library: "Connector_Phoenix_GMSTB",
        names: ["GMSTBVA_2,5", "GMSTBV_2,5"],
        is_upright: true,
        pin: "1 x 1",
        hole: 1.4,
        depth: [4.8, 3.8],
        screw: 0.0,
        most: 12,
        pitches: GMSTB,
    },
];

#[derive(Clone, Copy, PartialEq)]
enum End {
    Plain,
    /// With nuts for the plug.
    Flange,
    /// These also have a hole, so that a screw holds the header on the board.
    Screwed,
}

pub(crate) fn all(library: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for family in FAMILIES.iter().filter(|f| f.library == library) {
        for pitch in family.pitches {
            for end in [End::Plain, End::Flange, End::Screwed] {
                if end == End::Plain || pitch.3.is_some() {
                    out.extend((2..=family.most).map(|n| family.header(pitch, n, end)));
                }
            }
        }
    }
    out
}

impl Family {
    fn header(
        &self,
        &(kind, pitch, side, flange): &Pitch,
        count: usize,
        end: End,
    ) -> (String, String) {
        let step: f64 = pitch.parse().expect("the pitch is a number");
        let long = (count - 1) as f64 * step;
        let [screw, side] = flange.filter(|_| end != End::Plain).unwrap_or([0.0, side]);
        let way = if self.is_upright { "Vertical" } else { "Horizontal" };
        let (letters, ending, words) = match end {
            End::Plain => ("G", "", ""),
            End::Flange => ("GF", "_ThreadedFlange", ", with nuts for the screws of the plug"),
            End::Screwed => (
                "GF",
                "_ThreadedFlange_MountHole",
                ", with nuts for the screws of the plug, and holes to screw it to the board",
            ),
        };
        let series = self.names[usize::from(end != End::Plain)];
        // 0.3 mm of copper around the hole at the sides, more where nothing is beside it.
        let size = (self.hole + 0.6, 3.6);
        let mut pads: Vec<Pad> = (0..count)
            .map(|i| Pad {
                number: (i + 1).to_string(),
                at: (i as f64 * step, 0.0),
                size,
                hole: Some(self.hole),
            })
            .collect();
        if end == End::Screwed {
            // For M2 screws.
            pads.extend([-screw, long + screw].map(|x| Pad::boss((x, self.screw), 2.4)));
        }
        Plug {
            library: self.library,
            name: format!(
                "PhoenixContact_{series}_{count}-{letters}{kind}_1x{count:02}_P{pitch}mm_{way}{ending}"
            ),
            about: format!(
                "Header for a plug with terminals, Phoenix Contact {} {count}-{letters}{}, {count} \
                 contacts, {pitch} mm pitch, pins {} mm{words}",
                series.replace('_', " "),
                kind.replace('.', ","),
                self.pin
            ),
            tags: "phoenix contact combicon header",
            body: [(-side, -self.depth[0]), (long + side, self.depth[1])],
            pads,
            has_model: true,
            key: 0.0,
        }
        .file()
    }
}

/// Terminals with springs. Two pins hold each contact, one behind the other. In the kind ZB each has one
/// pin only, every other one at the back.
struct Spring {
    name: &'static str,
    /// What follows the number of contacts.
    kind: [&'static str; 2],
    pitch: f64,
    counts: &'static [usize],
    /// How far the box stands out beside the first and the last contact.
    side: [f64; 2],
    /// Where it begins and ends in y.
    depth: [f64; 2],
    /// From pin to pin.
    apart: f64,
    is_zigzag: bool,
}

const LYING: Spring = Spring {
    name: "2.5",
    kind: ["H-5.0", ""],
    pitch: 5.0,
    counts: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
    side: [2.3, 4.1],
    depth: [-2.53, 11.87],
    apart: 8.2,
    is_zigzag: false,
};

const LARGE: Spring = Spring {
    name: "5",
    kind: ["H-7.5", ""],
    pitch: 7.5,
    counts: &[1, 3],
    side: [6.55, 2.75],
    depth: [-1.9, 22.25],
    apart: 13.2,
    is_zigzag: false,
};

const FROM_2: &[usize] = &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

const SPRINGS: [Spring; 8] = [
    LYING,
    Spring { kind: ["H-5.0", "-EX"], counts: FROM_2, ..LYING },
    Spring { kind: ["V-5.0", "-EX"], counts: FROM_2, depth: [-2.75, 10.75], ..LYING },
    Spring {
        name: "1.5",
        kind: ["H-3.5", ""],
        pitch: 3.5,
        counts: FROM_2,
        side: [1.3, 3.6],
        ..LYING
    },
    LARGE,
    Spring { kind: ["H-7.5", "-ZB"], counts: FROM_2, is_zigzag: true, ..LARGE },
    Spring { kind: ["V-7.5", ""], counts: &[1, 2], depth: [-2.58, 15.92], apart: 14.0, ..LARGE },
    Spring {
        kind: ["V-7.5", "-ZB"],
        counts: &[3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        depth: [-2.58, 15.92],
        apart: 14.0,
        is_zigzag: true,
        ..LARGE
    },
];

/// The pins are 0.8 mm square (1.13 mm from corner to corner), those of the large ones 1.7 by 0.8 mm.
pub(crate) fn springs() -> Vec<(String, String)> {
    SPRINGS.iter().flat_map(|s| s.counts.iter().map(|&n| s.plug(n).file())).collect()
}

impl Spring {
    fn plug(&self, count: usize) -> Plug {
        let &Spring { name, kind, pitch, side, depth, apart, .. } = self;
        let (hole, size) = if name == "5" { (2.1, (2.8, 4.3)) } else { (1.2, (1.8, 3.3)) };
        let mut pads = Vec::new();
        for i in 0..count {
            for (row, y) in [0.0, apart].into_iter().enumerate() {
                if !self.is_zigzag || i % 2 == row {
                    let at = (i as f64 * pitch, y);
                    pads.push(Pad { number: (i + 1).to_string(), at, size, hole: Some(hole) });
                }
            }
        }
        let lies = kind[0].starts_with('H');
        let way = if lies { "Horizontal" } else { "Vertical" };
        let long = (count - 1) as f64 * pitch;
        Plug {
            library: "Connector_Phoenix_SPT",
            name: format!(
                "PhoenixContact_SPT_{name}_{count}-{}{}_1x{count:02}_P{pitch:.1}mm_{way}",
                kind[0], kind[1]
            ),
            about: format!(
                "Terminals with springs, Phoenix Contact SPT {} {count}-{}{}, {count} contacts, {} mm \
                 pitch, the wires come {}",
                name.replace('.', ","),
                kind[0].replace('.', ","),
                kind[1],
                pitch,
                if lies { "along the board" } else { "from above" }
            ),
            tags: "phoenix contact terminal block spring",
            body: [(-side[0], depth[0]), (long + side[1], depth[1])],
            pads,
            // There is no body for the one that KiCad lacks.
            has_model: !(kind[0].starts_with('V') && self.is_zigzag && count == 4),
            key: 0.0,
        }
    }
}
