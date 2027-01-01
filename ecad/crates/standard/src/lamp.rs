//! Strong LEDs of Cree LED: a contact at each side and mostly metal for the heat between them. Pads by the
//! sheets; the numbers there add up to the whole (XP-G: 0.5 + 0.5 + 1.3 + 0.5 + 0.5 = 3.3 mm).

use crate::plug::{Pad, Plug};

struct Lamp {
    name: &'static str,
    about: &'static str,
    body: f64,
    /// How long a contact is, how wide, and how far its middle is from that of the LED.
    contact: [f64; 3],
    /// The metal in the middle.
    heat: Option<[f64; 2]>,
}

const LAMPS: [Lamp; 2] = [
    // CLD-DS20, revision 12A.
    Lamp {
        name: "XP-G",
        about: "XLamp XP-G",
        body: 3.45,
        contact: [0.5, 3.3, 1.4],
        heat: Some([1.3, 3.3]),
    },
    // CLD-DS57, revision 2B: 0.65 + 0.3 + 0.65 = 1.6 mm.
    Lamp { name: "XQ", about: "XLamp XQ-B", body: 1.6, contact: [0.65, 1.6, 0.475], heat: None },
];

pub(crate) fn all() -> Vec<(String, String)> {
    LAMPS.iter().map(|lamp| lamp.plug().file()).map(|(name, text)| (name, bare(text))).collect()
}

/// The large middle gets less solder, so that the LED does not swim on it: the openings are pads of their own.
fn bare(text: String) -> String {
    let Some(start) = text.find("(pad \"3\"") else { return text };
    let (before, from) = text.split_at(start);
    format!("{before}{}", from.replacen(" \"F.Paste\")", ")", 1))
}

impl Lamp {
    fn plug(&self) -> Plug {
        let [long, wide, middle] = self.contact;
        let mut pads = vec![
            Pad { number: "1".to_owned(), at: (-middle, 0.0), size: (long, wide), hole: None },
            Pad { number: "2".to_owned(), at: (middle, 0.0), size: (long, wide), hole: None },
        ];
        pads.extend(self.heat.map(|[x, y]| Pad {
            number: "3".to_owned(),
            at: (0.0, 0.0),
            size: (x, y),
            hole: None,
        }));
        if let Some([x, y]) = self.heat {
            let each = y / 3.0;
            pads.extend([-each, 0.0, each].map(|at| Pad::paste((0.0, at), (x - 0.25, each - 0.2))));
        }
        let half = self.body / 2.0;
        Plug {
            library: "LED_SMD",
            name: format!("LED_Cree-{}", self.name),
            about: format!("LED, Cree {}, cathode is 1, pads as the maker wants them", self.about),
            tags: "LED Cree",
            body: [(-half, -half), (half, half)],
            pads,
            has_model: false,
            key: 0.0,
        }
    }
}
