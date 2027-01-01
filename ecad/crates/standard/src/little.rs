//! Very small transistors, and SOT-143 with one wide lead, with the pads that their makers want: Diodes SOT523,
//! SOT553, SOT563, SOT963 and SOT143, Nexperia SOT143B, SOT665, SOT666 and SOT883.

use crate::plug::{Pad, Plug};

/// Middle and size of a pad.
type Land = [f64; 4];

struct Kind {
    name: &'static str,
    source: &'static str,
    /// The body, across the leads and along them.
    body: [f64; 2],
    pads: &'static [Land],
    has_model: bool,
}

const fn kind(
    name: &'static str,
    source: &'static str,
    body: [f64; 2],
    pads: &'static [Land],
    has_model: bool,
) -> Kind {
    Kind { name, source, body, pads, has_model }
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

const KINDS: [Kind; 11] = [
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

pub(crate) fn all() -> Vec<(String, String)> {
    KINDS.iter().map(Kind::file).collect()
}

impl Kind {
    fn file(&self) -> (String, String) {
        let [across, along] = self.body.map(|v| v / 2.0);
        let pads = self.pads.iter().enumerate().map(|(i, &[x, y, w, h])| Pad {
            number: (i + 1).to_string(),
            at: (x, y),
            size: (w, h),
            hole: None,
        });
        let name = self.name.replace("Diodes_", "").replace("_Handsoldering", "");
        Plug {
            library: "Package_TO_SOT_SMD",
            name: self.name.to_owned(),
            about: format!("{name}, {} leads, pads by the maker: {}", self.pads.len(), self.source),
            tags: "transistor SOT",
            body: [(-across, -along), (across, along)],
            pads: pads.collect(),
            has_model: self.has_model,
            key: 0.0,
        }
        .file()
    }
}
