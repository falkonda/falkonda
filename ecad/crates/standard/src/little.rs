//! Diodes and very small transistors, and SOT-143 with one wide lead, with the pads that their makers want: Diodes SOT523,
//! SOT553, SOT563, SOT963 and SOT143, Nexperia SOT143B, SOT665, SOT666 and SOT883.

use crate::plug::{Pad, Plug};

const DIODE: &str = "Diode_SMD";

/// Middle and size of a pad.
type Land = [f64; 4];

struct Kind {
    library: &'static str,
    name: &'static str,
    source: &'static str,
    /// The body, across the leads and along them.
    body: [f64; 2],
    pads: &'static [Land],
    has_model: bool,
    /// How large the openings for solder paste are, where they are smaller than the pads.
    paste: Option<[f64; 2]>,
}

const fn kind(
    name: &'static str,
    source: &'static str,
    body: [f64; 2],
    pads: &'static [Land],
    has_model: bool,
) -> Kind {
    Kind { library: "Package_TO_SOT_SMD", name, source, body, pads, has_model, paste: None }
}

const fn diode(
    name: &'static str,
    source: &'static str,
    body: [f64; 2],
    pads: &'static [Land],
    has_model: bool,
) -> Kind {
    Kind { library: DIODE, name, source, body, pads, has_model, paste: None }
}

/// The wide lead is number 1.
const SOT_143: &[Land] = &[
    [-1.0, -0.75, 0.7, 1.0],
    [-1.0, 0.95, 0.7, 0.6],
    [1.0, 0.95, 0.7, 0.6],
    [1.0, -0.95, 0.7, 0.6],
];
/// The same from the other side.
const SOT_143R: &[Land] = &[
    [-0.75, -1.0, 1.0, 0.7],
    [0.95, -1.0, 0.6, 0.7],
    [0.95, 1.0, 0.6, 0.7],
    [-0.95, 1.0, 0.6, 0.7],
];
/// 1 mm longer, to the outside.
const BY_HAND: &[Land] = &[
    [-1.5, -0.75, 1.7, 1.0],
    [-1.5, 0.95, 1.7, 0.6],
    [1.5, 0.95, 1.7, 0.6],
    [1.5, -0.95, 1.7, 0.6],
];
const BY_HAND_R: &[Land] = &[
    [-0.75, -1.5, 1.0, 1.7],
    [0.95, -1.5, 0.6, 1.7],
    [0.95, 1.5, 0.6, 1.7],
    [-0.95, 1.5, 0.6, 1.7],
];

const KINDS: [Kind; 14] = [
    kind("SOT-143", "Nexperia SOT143B", [1.4, 3.0], SOT_143, true),
    kind("SOT-143R", "pins the other way round", [3.0, 1.4], SOT_143R, true),
    kind("SOT-143_Handsoldering", "Nexperia SOT143B, longer pads", [1.4, 3.0], BY_HAND, false),
    kind(
        "SOT-143R_Handsoldering",
        "pins the other way round, longer pads",
        [3.0, 1.4],
        BY_HAND_R,
        false,
    ),
    kind(
        "SOT-523",
        "Diodes SOT523",
        [0.85, 1.7],
        &[[-0.645, -0.5, 0.51, 0.4], [-0.645, 0.5, 0.51, 0.4], [0.645, 0.0, 0.51, 0.4]],
        false,
    ),
    // Diodes SOT523 has the same places for its leads.
    kind(
        "SOT-416",
        "NXP SOT416 (SC-75)",
        [0.9, 1.8],
        &[[-0.65, -0.5, 0.6, 0.5], [-0.65, 0.5, 0.6, 0.5], [0.65, 0.0, 0.6, 0.5]],
        false,
    ),
    kind(
        "SC-59",
        "Diodes SC59, Renesas PLSP0003ZB-A",
        [1.7, 3.1],
        &[[-1.2, -0.95, 1.0, 0.8], [-1.2, 0.95, 1.0, 0.8], [1.2, 0.0, 1.0, 0.8]],
        true,
    ),
    kind(
        "SC-59_Handsoldering",
        "Diodes SC59, Renesas PLSP0003ZB-A, longer pads",
        [1.7, 3.1],
        &[[-1.7, -0.95, 2.0, 0.8], [-1.7, 0.95, 2.0, 0.8], [1.7, 0.0, 2.0, 0.8]],
        false,
    ),
    kind(
        "Diodes_SOT-553",
        "Diodes SOT553",
        [1.25, 1.7],
        &[
            [-0.85, -0.5, 0.5, 0.375],
            [-0.85, 0.0, 0.5, 0.375],
            [-0.85, 0.5, 0.5, 0.375],
            [0.85, 0.5, 0.5, 0.375],
            [0.85, -0.5, 0.5, 0.375],
        ],
        false,
    ),
    kind(
        "SOT-563",
        "Diodes SOT563",
        [1.25, 1.7],
        &[
            [-0.635, -0.5, 0.67, 0.3],
            [-0.635, 0.0, 0.67, 0.3],
            [-0.635, 0.5, 0.67, 0.3],
            [0.635, 0.5, 0.67, 0.3],
            [0.635, 0.0, 0.67, 0.3],
            [0.635, -0.5, 0.67, 0.3],
        ],
        true,
    ),
    kind(
        "SOT-665",
        "Nexperia SOT665",
        [1.3, 1.7],
        &[
            [-0.85, -0.5375, 0.5, 0.375],
            [-0.9, 0.0, 0.65, 0.3],
            [-0.85, 0.5375, 0.5, 0.375],
            [0.85, 0.5375, 0.5, 0.375],
            [0.85, -0.5375, 0.5, 0.375],
        ],
        true,
    ),
    kind(
        "SOT-666",
        "Nexperia SOT666",
        [1.3, 1.7],
        &[
            [-0.85, -0.5375, 0.5, 0.375],
            [-0.9, 0.0, 0.65, 0.3],
            [-0.85, 0.5375, 0.5, 0.375],
            [0.85, 0.5375, 0.5, 0.375],
            [0.9, 0.0, 0.65, 0.3],
            [0.85, -0.5375, 0.5, 0.375],
        ],
        true,
    ),
    kind(
        "SOT-883",
        "Nexperia SOT883",
        [1.02, 0.62],
        &[[-0.35, -0.225, 0.4, 0.25], [-0.35, 0.225, 0.4, 0.25], [0.35, 0.0, 0.4, 0.7]],
        false,
    ),
    kind(
        "SOT-963",
        "Diodes SOT963",
        [0.85, 1.05],
        &[
            [-0.45, -0.35, 0.2, 0.2],
            [-0.45, 0.0, 0.2, 0.2],
            [-0.45, 0.35, 0.2, 0.2],
            [0.45, 0.35, 0.2, 0.2],
            [0.45, 0.0, 0.2, 0.2],
            [0.45, -0.35, 0.2, 0.2],
        ],
        true,
    ),
];

/// Diodes with one large pad for the heat. In each sheet the pads and the room between them add up to the
/// whole: SMPA 3.1 + 0.92 + 1.5 = 5.52 mm, PowerDI5 4.86 + 0.852 + 1.4 = 7.112 mm. Where the large one is the
/// cathode it is number 1, else the small one.
/// Vishay 88573 and 88874 want pads of at least 1.52 by 1.2 mm, 10.26 mm from end to end at most, with
/// leads 5.1 mm apart.
const DFS: &[Land] = &[
    [-4.37, -2.55, 1.52, 1.2],
    [-4.37, 2.55, 1.52, 1.2],
    [4.37, 2.55, 1.52, 1.2],
    [4.37, -2.55, 1.52, 1.2],
];

const DIODES: [Kind; 16] = [
    diode("Diode_Bridge_Vishay_DFS", "Vishay DFS", [6.35, 8.32], DFS, true),
    diode("Diode_Bridge_Vishay_DFSFlat", "Vishay DFS low profile", [6.35, 8.32], DFS, true),
    // MCC: pads of 0.91 by 1.22 mm with 2.36 mm between them.
    diode(
        "D_SOD-123F",
        "MCC SOD-123FL",
        [2.75, 1.75],
        &[[-1.635, 0.0, 0.91, 1.22], [1.635, 0.0, 0.91, 1.22]],
        true,
    ),
    // Paste 1.1, copper 1.2 and mask 1.4 mm; 1.6 mm between the pads, 2.8 mm from middle to middle.
    diode(
        "Nexperia_CFP3_SOD-123W",
        "Nexperia SOD123W, CFP3",
        [2.6, 1.7],
        &[[-1.4, 0.0, 1.2, 1.2], [1.4, 0.0, 1.2, 1.2]],
        true,
    ),
    // Paste 1.2 x 1.9 and copper 1.4 x 2.1 mm, 4.4 mm from middle to middle.
    diode(
        "D_SOD-128",
        "Nexperia SOD128, CFP5",
        [3.8, 2.5],
        &[[-2.2, 0.0, 1.4, 2.1], [2.2, 0.0, 1.4, 2.1]],
        true,
    ),
    // Diodes SOD323F wants pads that end at the same places, 2.7 mm from end to end.
    diode(
        "D_SOD-323F",
        "NXP SOD323F",
        [1.8, 1.35],
        &[[-1.1, 0.0, 0.5, 0.5], [1.1, 0.0, 0.5, 0.5]],
        true,
    ),
    // Two contacts for the anode, 1.84 mm apart.
    diode(
        "D_PowerDI-5",
        "Diodes PowerDI5",
        [5.38, 3.97],
        &[[-1.126, 0.0, 4.86, 3.36], [2.856, -0.92, 1.4, 1.39], [2.856, 0.92, 1.4, 1.39]],
        false,
    ),
    // 2.67 + 0.635 + 0.762 mm.
    diode(
        "D_SMP_DO-220AA",
        "Vishay SMP",
        [3.4, 2.03],
        &[[-0.6985, 0.0, 2.67, 2.54], [1.6525, 0.0, 0.762, 1.27]],
        true,
    ),
    // 2.0 + 0.5 + 0.8 mm. The small contact ends 0.6 mm from the middle of the body, and so does its pad.
    diode(
        "D_MicroSMP_LargeCathode",
        "Vishay MicroSMP",
        [2.2, 1.3],
        &[[-0.9, 0.0, 2.0, 1.1], [1.0, 0.0, 0.8, 0.8]],
        false,
    ),
    diode(
        "D_MicroSMP_LargeAnode",
        "Vishay MicroSMP",
        [2.2, 1.3],
        &[[-1.0, 0.0, 0.8, 0.8], [0.9, 0.0, 2.0, 1.1]],
        false,
    ),
    diode(
        "Vishay_SMPA",
        "Vishay SMPA, DO-221BC",
        [4.25, 2.6],
        &[[-1.21, 0.0, 3.1, 2.2], [2.01, 0.0, 1.5, 1.52]],
        false,
    ),
    Kind {
        paste: Some([0.3, 0.6]),
        ..diode(
            "D_SOD-882",
            "Diodes DFN1006-2",
            [1.0, 0.6],
            &[[-0.35, 0.0, 0.4, 0.7], [0.35, 0.0, 0.4, 0.7]],
            true,
        )
    },
    // 0.5 + 0.3 + 0.5 mm.
    Kind {
        paste: Some([0.4, 0.6]),
        ..diode(
            "D_SOD-882D",
            "Nexperia SOD882D",
            [1.0, 0.6],
            &[[-0.4, 0.0, 0.5, 0.7], [0.4, 0.0, 0.5, 0.7]],
            true,
        )
    },
    // 0.2 + 0.2 + 0.2 mm.
    Kind {
        paste: Some([0.16, 0.256]),
        ..diode(
            "Nexperia_DSN0603-2_0.6x0.3mm_P0.4mm",
            "Nexperia SOD962-2",
            [0.6, 0.3],
            &[[-0.2, 0.0, 0.2, 0.28], [0.2, 0.0, 0.2, 0.28]],
            false,
        )
    },
    // Across the board as the others stand along it: two contacts for the anode, 1.27 + 0.81 + 4.72 = 6.8 mm.
    Kind {
        library: "Package_TO_SOT_SMD",
        name: "TO-277A",
        source: "Vishay SMPC",
        body: [4.3, 6.1],
        pads: &[[-1.04, -2.765, 1.4, 1.27], [1.04, -2.765, 1.4, 1.27], [0.0, 1.04, 4.8, 4.72]],
        has_model: true,
        paste: None,
    },
    // Pads of 0.76 by 0.6 mm at least (Vishay, Diodes), in all not longer than 6.91 mm. The leads are
    // up to 0.74 mm wide.
    Kind {
        library: "Package_TO_SOT_SMD",
        name: "TO-269AA",
        source: "Vishay MBS",
        body: [3.88, 4.75],
        pads: &[
            [-2.955, -1.27, 1.0, 0.8],
            [-2.955, 1.27, 1.0, 0.8],
            [2.955, 1.27, 1.0, 0.8],
            [2.955, -1.27, 1.0, 0.8],
        ],
        has_model: true,
        paste: None,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    KINDS.iter().chain(&DIODES).filter(|k| k.library != DIODE).map(Kind::file).collect()
}

pub(crate) fn diodes() -> Vec<(String, String)> {
    DIODES.iter().filter(|k| k.library == DIODE).map(Kind::file).collect()
}

impl Kind {
    fn file(&self) -> (String, String) {
        let [across, along] = self.body.map(|v| v / 2.0);
        let is_bridge = self.name.contains("Bridge");
        let is_diode = self.library == DIODE && !is_bridge;
        let mut pads: Vec<Pad> = (self.pads.iter().enumerate())
            .map(|(i, &[x, y, w, h])| Pad {
                // Both contacts of an anode are number 2.
                number: (if is_diode { (i + 1).min(2) } else { i + 1 }).to_string(),
                at: (x, y),
                size: (w, h),
                hole: None,
            })
            .collect();
        if let Some([w, h]) = self.paste {
            pads.extend(self.pads.iter().map(|p| Pad::paste((p[0], p[1]), (w, h))));
        }
        let is_large = |&&[_, _, w, h]: &&Land| w.min(h) > 4.0;
        for &[x, y, w, h] in self.pads.iter().filter(is_large) {
            let places = [-1.0, 0.0, 1.0].map(|n| n / 3.0);
            pads.extend(places.iter().flat_map(|a| {
                places.map(|b| Pad::paste((x + a * w, y + b * h), (w / 3.0 - 0.3, h / 3.0 - 0.3)))
            }));
        }
        let name = self.name.replace("Diodes_", "").replace("_Handsoldering", "");
        let (name, mut text) = Plug {
            library: self.library,
            name: self.name.to_owned(),
            about: format!("{name}, {} leads, pads by the maker: {}", self.pads.len(), self.source),
            tags: match (is_bridge, is_diode) {
                (true, _) => "diode bridge rectifier",
                (_, true) => "diode",
                _ => "transistor SOT",
            },
            body: [(-across, -along), (across, along)],
            pads,
            has_model: self.has_model,
            key: 0.0,
        }
        .file();
        // Those have openings of their own for the solder.
        for (i, _) in
            self.pads.iter().enumerate().filter(|(_, p)| self.paste.is_some() || is_large(p))
        {
            let start = text.find(&format!("(pad \"{}\"", i + 1)).expect("it was drawn above");
            let (before, from) = text.split_at(start);
            text = format!("{before}{}", from.replacen(" \"F.Paste\")", ")", 1));
        }
        (name, text)
    }
}
