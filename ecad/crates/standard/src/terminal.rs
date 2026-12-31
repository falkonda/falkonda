//! Terminal blocks of Phoenix Contact that are soldered in, by the drawings and drilling plans of the maker.

use crate::plug::{Pad, Plug};

struct Block {
    /// The name around the number of contacts.
    names: [&'static str; 2],
    pitch: &'static str,
    how: &'static str,
    pin: &'static str,
    hole: f64,
    pad: f64,
    /// From the outer pin to the end, and from the pins to the back and to the front.
    side: f64,
    depth: [f64; 2],
    most: usize,
}

const MPT: &str = "MPT-0,5-";

const BLOCKS: [Block; 7] = [
    // The sheet is for 5.08 mm, and both are as long as all their pitches.
    Block {
        names: ["MKDS-1,5-", ""],
        pitch: "5.00",
        how: "screws",
        pin: "0.9 x 0.9",
        hole: 1.3,
        pad: 2.6,
        side: 2.5,
        depth: [5.2, 4.6],
        most: 16,
    },
    Block {
        names: ["MKDS-1,5-", "-5.08"],
        pitch: "5.08",
        how: "screws",
        pin: "0.9 x 0.9",
        hole: 1.3,
        pad: 2.6,
        side: 2.54,
        depth: [5.2, 4.6],
        most: 16,
    },
    Block {
        names: ["MKDS-3-", "-5.08"],
        pitch: "5.08",
        how: "screws",
        pin: "0.9 x 0.9",
        hole: 1.3,
        pad: 2.6,
        side: 2.54,
        depth: [5.9, 5.3],
        most: 16,
    },
    Block {
        names: ["MKDS-1-", "-3.81"],
        pitch: "3.81",
        how: "screws",
        pin: "0.5 x 0.9",
        hole: 1.1,
        pad: 2.0,
        side: 1.9,
        depth: [3.7, 3.6],
        most: 12,
    },
    Block {
        names: ["PT-1,5-", "-3.5-H"],
        pitch: "3.50",
        how: "screws",
        pin: "0.9",
        hole: 1.2,
        pad: 2.3,
        side: 1.75,
        depth: [3.1, 4.5],
        most: 16,
    },
    Block {
        names: ["PT-1,5-", "-5.0-H"],
        pitch: "5.00",
        how: "screws",
        pin: "1.0",
        hole: 1.3,
        pad: 2.6,
        side: 2.5,
        depth: [4.0, 5.0],
        most: 16,
    },
    Block {
        names: [MPT, "-2.54"],
        pitch: "2.54",
        how: "screws",
        pin: "0.5 x 0.9",
        hole: 1.1,
        pad: 2.1,
        side: 1.5,
        depth: [3.1, 3.1],
        most: 12,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for block in &BLOCKS {
        // Where the second pin of plastic of MPT with three contacts is does not come out of the sheet.
        let sure = (2..=block.most).filter(|n| *n != 3 || block.names[0] != MPT);
        out.extend(sure.map(|n| block.file(n)));
    }
    out
}

impl Block {
    fn file(&self, count: usize) -> (String, String) {
        let step: f64 = self.pitch.parse().expect("the pitch is a number");
        let long = (count - 1) as f64 * step;
        let mut pads: Vec<Pad> = (0..count)
            .map(|i| Pad {
                number: (i + 1).to_string(),
                at: (i as f64 * step, 0.0),
                size: (self.pad, self.pad),
                hole: Some(self.hole),
            })
            .collect();
        // With two contacts this one would tip over, so it has pins of plastic too.
        if self.names[0] == MPT && count == 2 {
            pads.extend([0.0, long].map(|x| Pad::boss((x, step), self.hole)));
        }
        let [front, end] = self.names;
        let kind = format!("{front}{count}{end}");
        Plug {
            library: "TerminalBlock_Phoenix",
            name: format!(
                "TerminalBlock_Phoenix_{kind}_1x{count:02}_P{}mm_Horizontal",
                self.pitch
            ),
            about: format!(
                "Terminal block with {}, Phoenix Contact {kind}, {count} contacts, {} mm pitch, pins \
                 {} mm",
                self.how, self.pitch, self.pin
            ),
            tags: "terminal block screw phoenix contact",
            body: [(-self.side, -self.depth[0]), (long + self.side, self.depth[1])],
            pads,
            has_model: true,
            key: 0.0,
        }
        .file()
    }
}
