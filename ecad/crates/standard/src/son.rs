//! Chips with contacts under two edges and metal in the middle: DFN and SON, as JEDEC MO-229 fixes them.
//! Pads by IPC-7351B.

use crate::qfn::{Look, files};

/// For each pitch, how wide a contact is, and how long. From drawings of NXP (SOT908, SOT782), Nexperia
/// (SOT8047), Renesas (L10.3x3D, L8.4x4B), Alpha & Omega (DFN2x2) and Diodes (W-DFN2020, U-DFN1610).
pub(crate) const CONTACTS: [(f64, [f64; 2], [f64; 2]); 6] = [
    (0.4, [0.15, 0.25], [0.3, 0.5]),
    (0.45, [0.2, 0.3], [0.35, 0.45]),
    (0.5, [0.18, 0.3], [0.3, 0.5]),
    (0.65, [0.25, 0.35], [0.3, 0.5]),
    (0.8, [0.25, 0.35], [0.3, 0.5]),
    // Micron's memories of 6 x 5 mm.
    (1.27, [0.35, 0.45], [0.55, 0.65]),
];

/// Contacts, body across and down, pitch, and then what the maker chose: the name and the metal. Those
/// with contacts of another length, or away from the edge, are not among them.
type Chip = (u32, [f64; 2], f64, &'static [(&'static str, [f64; 2])]);

const DFN: &[Chip] = &[
    (8, [1.5, 1.5], 0.4, &[("DFN", [0.7, 1.2])]),
    (6, [2.0, 1.6], 0.5, &[("DFN", [1.15, 1.3])]),
    (6, [2.0, 1.8], 0.5, &[("DFN", [1.2, 1.6])]),
    (6, [2.0, 2.0], 0.5, &[("DFN", [0.61, 1.42]), ("DFN", [0.6, 1.37]), ("DFN", [0.7, 1.6])]),
    (6, [2.0, 2.0], 0.65, &[("DFN", [1.01, 1.7]), ("DFN", [1.0, 1.6])]),
    (
        8,
        [2.0, 2.0],
        0.5,
        &[
            ("DFN", [0.6, 1.2]),
            ("DFN", [0.86, 1.55]),
            ("DFN", [0.8, 1.6]),
            ("DFN", [0.9, 1.3]),
            ("DFN", [0.9, 1.5]),
            ("DFN", [0.9, 1.6]),
            ("DFN", [0.9, 1.7]),
            ("TDFN", [0.8, 1.2]),
            ("VDFN", [0.9, 1.7]),
            ("WDFN", [0.8, 1.2]),
        ],
    ),
    (6, [3.0, 2.0], 0.5, &[("DFN", [1.65, 1.35])]),
    (8, [2.0, 3.0], 0.5, &[("DFN", [0.61, 2.2])]),
    (
        8,
        [3.0, 2.0],
        0.5,
        &[
            ("DFN", [1.36, 1.46]),
            ("DFN", [1.3, 1.5]),
            ("DFN", [1.75, 1.45]),
            ("DFN", [1.7, 1.4]),
            ("DFN", [1.7, 1.6]),
            ("TDFN", [1.3, 1.4]),
            ("TDFN", [1.4, 1.4]),
            ("WDFN", [1.3, 1.4]),
        ],
    ),
    (10, [2.0, 3.0], 0.5, &[("TDFN", [0.9, 2.0])]),
    (6, [2.5, 2.5], 0.65, &[("TDFN", [1.3, 2.0])]),
    (10, [2.6, 2.6], 0.5, &[("DFN", [1.3, 2.2])]),
    (8, [3.0, 3.0], 0.5, &[("DFN", [1.65, 2.38]), ("DFN", [1.66, 2.38]), ("DFN", [1.7, 2.4])]),
    (
        8,
        [3.0, 3.0],
        0.65,
        &[
            ("DFN", [1.2, 2.15]),
            ("DFN", [1.55, 2.4]),
            ("DFN", [1.5, 2.25]),
            ("DFN", [1.6, 2.56]),
            ("DFN", [1.7, 2.05]),
        ],
    ),
    (
        10,
        [3.0, 3.0],
        0.5,
        &[
            ("DFN", [1.55, 2.48]),
            ("DFN", [1.58, 2.35]),
            ("DFN", [1.646, 3.1]),
            ("DFN", [1.65, 2.38]),
            ("DFN", [1.75, 2.7]),
            ("DFN", [1.7, 2.5]),
            ("WDFN", [1.8, 2.5]),
        ],
    ),
    (12, [3.0, 3.0], 0.4, &[("TDFN", [1.7, 2.45])]),
    (12, [3.0, 3.0], 0.5, &[("DFN", [1.6, 2.5]), ("DFN", [2.05, 2.86])]),
    (14, [3.0, 3.0], 0.4, &[("DFN", [1.78, 2.35]), ("TDFN", [1.78, 2.35])]),
    (8, [4.0, 3.0], 0.65, &[("WDFN", [2.4, 1.8])]),
    (12, [3.0, 4.0], 0.5, &[("DFN", [1.7, 3.3])]),
    (8, [4.0, 4.0], 0.8, &[("DFN", [2.3, 3.24]), ("DFN", [2.5, 3.6])]),
    (12, [4.0, 4.0], 0.5, &[("DFN", [2.66, 3.38])]),
    (16, [4.0, 5.0], 0.5, &[("DFN", [2.44, 4.34])]),
    (16, [5.0, 5.0], 0.5, &[("DFN", [3.46, 4.0])]),
];

const SON: &[Chip] = &[
    (10, [2.0, 3.0], 0.5, &[("WSON", [0.84, 2.4])]),
    (10, [2.5, 2.5], 0.5, &[("WSON", [1.2, 2.0])]),
    (8, [3.0, 3.0], 0.5, &[("WSON", [1.2, 2.0]), ("WSON", [1.45, 2.4])]),
    (8, [3.0, 3.0], 0.65, &[("HVSON", [1.6, 2.4]), ("VSON", [1.65, 2.4]), ("VSON", [1.6, 2.4])]),
    (10, [3.0, 3.0], 0.5, &[("VSON", [1.2, 2.0])]),
    (12, [3.0, 3.0], 0.5, &[("WSON", [1.5, 2.5])]),
    (8, [4.0, 4.0], 0.8, &[("HVSON", [2.2, 3.1]), ("WSON", [1.98, 3.0]), ("WSON", [2.6, 3.0])]),
    (10, [4.0, 4.0], 0.8, &[("WSON", [2.6, 3.0])]),
    (12, [4.0, 4.0], 0.5, &[("WSON", [2.6, 3.0])]),
];

/// 3D files that there are. A chip without one gets that of the same size.
const BODIES: &[&str] = &[
    "DFN-10-1EP_2x3mm_P0.5mm_EP0.64x2.4mm",
    "DFN-10-1EP_3x3mm_P0.5mm_EP1.55x2.48mm",
    "DFN-10-1EP_3x3mm_P0.5mm_EP1.65x2.38mm",
    "DFN-12-1EP_3x4mm_P0.5mm_EP1.7x3.3mm",
    "DFN-12-1EP_4x4mm_P0.5mm_EP2.66x3.38mm",
    "DFN-14-1EP_3x3mm_P0.4mm_EP1.78x2.35mm",
    "DFN-16-1EP_4x5mm_P0.5mm_EP2.44x4.34mm",
    "DFN-16-1EP_5x5mm_P0.5mm_EP3.46x4mm",
    "DFN-6-1EP_2x2mm_P0.5mm_EP0.61x1.42mm",
    "DFN-6-1EP_2x2mm_P0.65mm_EP1x1.6mm",
    "DFN-8-1EP_2x2mm_P0.5mm_EP0.6x1.2mm",
    "DFN-8-1EP_2x2mm_P0.5mm_EP1.05x1.75mm",
    "DFN-8-1EP_2x3mm_P0.5mm_EP0.61x2.2mm",
    "DFN-8-1EP_3x2mm_P0.5mm_EP1.3x1.5mm",
    "DFN-8-1EP_3x2mm_P0.5mm_EP1.75x1.45mm",
    "DFN-8-1EP_3x2mm_P0.5mm_EP1.7x1.6mm",
    "DFN-8-1EP_3x3mm_P0.5mm_EP1.66x2.38mm",
    "DFN-8-1EP_3x3mm_P0.65mm_EP1.55x2.4mm",
    "DFN-8-1EP_3x3mm_P0.65mm_EP1.5x2.25mm",
    "DFN-8-1EP_4x4mm_P0.8mm_EP2.5x3.6mm",
    "DFN-8_2x2mm_P0.5mm",
    "TDFN-6-1EP_2.5x2.5mm_P0.65mm_EP1.3x2mm",
    "VDFN-8-1EP_2x2mm_P0.5mm_EP0.9x1.7mm",
    "VSON-10-1EP_3x3mm_P0.5mm_EP1.2x2mm",
    "VSON-10-1EP_3x3mm_P0.5mm_EP1.65x2.4mm",
    "WDFN-8-1EP_4x3mm_P0.65mm_EP2.4x1.8mm",
    "WSON-10-1EP_2.5x2.5mm_P0.5mm_EP1.2x2mm",
    "WSON-10-1EP_2x3mm_P0.5mm_EP0.84x2.4mm",
    "WSON-10-1EP_4x4mm_P0.8mm_EP2.6x3mm",
    "WSON-6-1EP_2x2mm_P0.65mm_EP1x1.6mm",
    "WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm",
    "WSON-8-1EP_3x3mm_P0.5mm_EP1.6x2.0mm",
    "WSON-8_4x4mm_P0.8mm",
];

pub(crate) fn dfn() -> Vec<(String, String)> {
    all(DFN)
}

pub(crate) fn son() -> Vec<(String, String)> {
    all(SON)
}

fn all(chips: &[Chip]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &(contacts, body @ [across, down], pitch, kinds) in chips {
        let (_, width, length) =
            CONTACTS.into_iter().find(|(p, ..)| *p == pitch).expect("a pitch of the standard");
        let size = format!("_{across}x{down}mm_P{pitch}mm");
        for &(first, metal) in kinds {
            let own = format!("{first}-{contacts}-1EP{size}_EP{}x{}mm", metal[0], metal[1]);
            let is_same = |b: &&str| {
                let kind = b.split('-').next().unwrap_or_default();
                b.strip_prefix(kind).is_some_and(|b| {
                    let b = b.strip_prefix(&format!("-{contacts}")).unwrap_or_default();
                    b.strip_prefix("-1EP").unwrap_or(b).starts_with(&size)
                })
            };
            let model = BODIES
                .iter()
                .copied()
                .find(|b| *b == own)
                .or_else(|| BODIES.iter().copied().find(is_same))
                .map(|b| {
                    let library =
                        if b.contains("SON-") { "Package_SON" } else { "Package_DFN_QFN" };
                    (library, b)
                });
            out.extend(files(&Look {
                first,
                name: None,
                contacts,
                body,
                pitch,
                metal,
                width,
                length,
                rows: contacts / 2,
                between: None,
                standard: "MO-229",
                model,
            }));
        }
    }
    out
}
