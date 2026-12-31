//! Headers of Phoenix Contact for terminals that are plugged in: MC and MCV 1,5, MSTB and MSTBV 2,5,
//! GMSTB and GMSTBV 2,5. All sizes by the drawings and drilling plans of the maker.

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
