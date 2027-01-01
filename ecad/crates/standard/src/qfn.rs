//! Chips with contacts under all four edges and metal in the middle: QFN, as JEDEC MO-220 fixes them.
//! Pads by IPC-7351B.

use crate::draw::renamed;
use ecad_package::{Density, Package, Pins, Size};

/// For each pitch, how wide a contact is, and how long.
pub(crate) const CONTACTS: [(f64, [f64; 2], [f64; 2]); 5] = [
    (0.4, [0.15, 0.25], [0.3, 0.5]),
    // Vishay's MLP44-24.
    (0.45, [0.2, 0.3], [0.35, 0.45]),
    (0.5, [0.18, 0.3], [0.3, 0.5]),
    (0.65, [0.23, 0.35], [0.45, 0.75]),
    (0.8, [0.28, 0.4], [0.35, 0.75]),
];

/// The first name tells how thick they are; then the metal in the middle, which each maker makes as he likes.
type Middle = (&'static str, [f64; 2]);

/// Contacts, body across and down, pitch. Those that KiCad counts from another corner, or with contacts
/// of another length, are not among them: their pads would not fit the numbers or the chip.
const CHIPS: &[(u32, [f64; 2], f64, &[Middle])] = &[
    (12, [2.0, 2.0], 0.4, &[("UQFN", [1.1, 1.1])]),
    (12, [3.0, 3.0], 0.5, &[("QFN", [1.45, 1.45]), ("QFN", [1.6, 1.6]), ("QFN", [1.65, 1.65])]),
    (
        16,
        [3.0, 3.0],
        0.5,
        &[
            ("QFN", [1.45, 1.45]),
            ("QFN", [1.675, 1.675]),
            ("QFN", [1.7, 1.7]),
            ("QFN", [1.75, 1.75]),
            ("QFN", [1.9, 1.9]),
            ("UQFN", [1.75, 1.75]),
            ("VQFN", [1.1, 1.1]),
            ("VQFN", [1.45, 1.45]),
            ("VQFN", [1.6, 1.6]),
            ("VQFN", [1.68, 1.68]),
            ("VQFN", [1.8, 1.8]),
            ("WQFN", [1.6, 1.6]),
            ("WQFN", [1.68, 1.68]),
            ("WQFN", [1.75, 1.75]),
        ],
    ),
    (
        20,
        [3.0, 3.0],
        0.4,
        &[
            ("QFN", [1.65, 1.65]),
            ("UQFN", [1.7, 1.7]),
            ("UQFN", [1.85, 1.85]),
            ("VQFN", [1.7, 1.7]),
            ("WQFN", [1.7, 1.7]),
        ],
    ),
    (20, [3.0, 4.0], 0.5, &[("QFN", [1.65, 2.65])]),
    (28, [3.0, 6.0], 0.5, &[("QFN", [1.7, 4.75])]),
    (20, [3.5, 3.5], 0.5, &[("QFN", [2.0, 2.0])]),
    (12, [4.0, 4.0], 0.8, &[("VQFN", [2.1, 2.1])]),
    (16, [4.0, 4.0], 0.5, &[("QFN", [2.45, 2.45]), ("WQFN", [2.6, 2.6])]),
    (
        16,
        [4.0, 4.0],
        0.65,
        &[
            ("QFN", [2.1, 2.1]),
            ("QFN", [2.15, 2.15]),
            ("QFN", [2.5, 2.5]),
            ("QFN", [2.7, 2.7]),
            ("UQFN", [2.6, 2.6]),
            ("UQFN", [2.7, 2.7]),
        ],
    ),
    (
        20,
        [4.0, 4.0],
        0.5,
        &[
            ("QFN", [2.5, 2.5]),
            ("QFN", [2.6, 2.6]),
            ("QFN", [2.7, 2.7]),
            ("UQFN", [2.8, 2.8]),
            ("WQFN", [2.7, 2.7]),
        ],
    ),
    (
        24,
        [4.0, 4.0],
        0.5,
        &[
            ("QFN", [2.15, 2.15]),
            ("QFN", [2.5, 2.5]),
            ("QFN", [2.6, 2.6]),
            ("QFN", [2.65, 2.65]),
            ("QFN", [2.7, 2.6]),
            ("QFN", [2.7, 2.7]),
            ("QFN", [2.75, 2.75]),
            ("QFN", [2.8, 2.8]),
            ("VQFN", [2.45, 2.45]),
            ("VQFN", [2.5, 2.5]),
            ("WQFN", [2.45, 2.45]),
            ("WQFN", [2.6, 2.6]),
        ],
    ),
    (
        28,
        [4.0, 4.0],
        0.4,
        &[("QFN", [2.3, 2.3]), ("QFN", [2.4, 2.4]), ("UQFN", [2.35, 2.35]), ("WQFN", [2.7, 2.7])],
    ),
    (32, [4.0, 4.0], 0.4, &[("QFN", [2.65, 2.65]), ("QFN", [2.9, 2.9]), ("VQFN", [2.8, 2.8])]),
    (20, [4.0, 5.0], 0.5, &[("QFN", [2.65, 3.65])]),
    (24, [4.0, 5.0], 0.5, &[("QFN", [2.65, 3.65])]),
    (28, [4.0, 5.0], 0.5, &[("QFN", [2.65, 3.65]), ("VQFN", [2.55, 3.55])]),
    (38, [4.0, 6.0], 0.4, &[("QFN", [2.65, 4.65])]),
    (16, [5.0, 5.0], 0.8, &[("QFN", [2.7, 2.7])]),
    (20, [5.0, 5.0], 0.65, &[("QFN", [3.35, 3.35])]),
    (
        24,
        [5.0, 5.0],
        0.65,
        &[("QFN", [3.2, 3.2]), ("QFN", [3.25, 3.25]), ("QFN", [3.4, 3.4]), ("QFN", [3.6, 3.6])],
    ),
    (
        28,
        [5.0, 5.0],
        0.5,
        &[
            ("QFN", [2.7, 2.7]),
            ("QFN", [3.1, 3.1]),
            ("QFN", [3.25, 3.25]),
            ("QFN", [3.35, 3.35]),
            ("QFN", [3.75, 3.75]),
            ("VQFN", [3.25, 3.25]),
            ("VQFN", [3.7, 3.7]),
        ],
    ),
    (
        32,
        [5.0, 5.0],
        0.5,
        &[
            ("QFN", [3.1, 3.1]),
            ("QFN", [3.3, 3.3]),
            ("QFN", [3.45, 3.45]),
            ("QFN", [3.6, 3.6]),
            ("QFN", [3.65, 3.65]),
            ("QFN", [3.7, 3.7]),
            ("VQFN", [3.1, 3.1]),
            ("VQFN", [3.15, 3.15]),
            ("VQFN", [3.5, 3.5]),
        ],
    ),
    (
        40,
        [5.0, 5.0],
        0.4,
        &[
            ("QFN", [3.6, 3.6]),
            ("QFN", [3.8, 3.8]),
            ("UQFN", [3.8, 3.8]),
            ("VQFN", [3.3, 3.3]),
            ("VQFN", [3.5, 3.5]),
            ("VQFN", [3.6, 3.6]),
            ("VQFN", [3.7, 3.7]),
        ],
    ),
    (28, [5.0, 6.0], 0.5, &[("QFN", [3.65, 4.65])]),
    (36, [5.0, 6.0], 0.5, &[("QFN", [3.6, 4.1]), ("QFN", [3.6, 4.6])]),
    (28, [6.0, 6.0], 0.65, &[("QFN", [4.25, 4.25]), ("QFN", [4.8, 4.8])]),
    (36, [6.0, 6.0], 0.5, &[("QFN", [3.7, 3.7]), ("QFN", [4.1, 4.1])]),
    (40, [6.0, 6.0], 0.5, &[("QFN", [4.6, 4.6]), ("VQFN", [3.5, 3.5])]),
    (
        48,
        [6.0, 6.0],
        0.4,
        &[
            ("QFN", [4.2, 4.2]),
            ("QFN", [4.3, 4.3]),
            ("QFN", [4.4, 4.4]),
            ("QFN", [4.6, 4.6]),
            ("QFN", [4.66, 4.66]),
            ("UQFN", [4.45, 4.45]),
            ("UQFN", [4.62, 4.62]),
            ("VQFN", [4.1, 4.1]),
        ],
    ),
    (52, [6.0, 6.0], 0.4, &[("VQFN", [4.7, 4.7])]),
    (32, [7.0, 7.0], 0.65, &[("QFN", [4.65, 4.65]), ("QFN", [4.7, 4.7]), ("QFN", [5.4, 5.4])]),
    (44, [7.0, 7.0], 0.5, &[("QFN", [5.15, 5.15]), ("QFN", [5.2, 5.2])]),
    (
        48,
        [7.0, 7.0],
        0.5,
        &[
            ("QFN", [3.5, 3.5]),
            ("QFN", [5.1, 5.1]),
            ("QFN", [5.15, 5.15]),
            ("QFN", [5.3, 5.3]),
            ("QFN", [5.45, 5.45]),
            ("QFN", [5.6, 5.6]),
            ("QFN", [5.7, 5.7]),
            ("VQFN", [2.6, 2.6]),
            ("VQFN", [4.1, 4.1]),
            ("VQFN", [4.2, 4.2]),
            ("VQFN", [5.15, 5.15]),
        ],
    ),
    (56, [7.0, 7.0], 0.4, &[("QFN", [3.2, 3.2]), ("QFN", [4.0, 4.0]), ("QFN", [5.6, 5.6])]),
    (60, [7.0, 7.0], 0.4, &[("QFN", [3.4, 3.4])]),
    (52, [7.0, 8.0], 0.5, &[("QFN", [5.41, 6.45])]),
    (44, [8.0, 8.0], 0.65, &[("QFN", [6.45, 6.45])]),
    (48, [8.0, 8.0], 0.5, &[("QFN", [6.2, 6.2])]),
    (
        56,
        [8.0, 8.0],
        0.5,
        &[
            ("QFN", [4.3, 4.3]),
            ("QFN", [4.5, 5.2]),
            ("QFN", [5.6, 5.6]),
            ("QFN", [5.9, 5.9]),
            ("QFN", [6.1, 6.1]),
            ("VQFN", [5.1, 4.96]),
            ("VQFN", [5.5, 5.06]),
        ],
    ),
    (64, [8.0, 8.0], 0.4, &[("QFN", [6.5, 6.5])]),
    (68, [8.0, 8.0], 0.4, &[("QFN", [5.2, 5.2]), ("QFN", [6.4, 6.4]), ("VQFN", [4.3, 4.3])]),
    (
        64,
        [9.0, 9.0],
        0.5,
        &[
            ("QFN", [3.4, 3.4]),
            ("QFN", [3.8, 3.8]),
            ("QFN", [4.1, 4.1]),
            ("QFN", [4.35, 4.35]),
            ("QFN", [4.7, 4.7]),
            ("QFN", [5.2, 5.2]),
            ("QFN", [5.4, 5.4]),
            ("QFN", [5.45, 5.45]),
            ("QFN", [5.7, 5.7]),
            ("QFN", [6.0, 6.0]),
            ("QFN", [7.15, 7.15]),
            ("QFN", [7.25, 7.25]),
            ("QFN", [7.3, 7.3]),
            ("QFN", [7.35, 7.35]),
            ("QFN", [7.5, 7.5]),
            ("QFN", [7.65, 7.65]),
            ("VQFN", [5.4, 5.4]),
            ("VQFN", [7.15, 7.15]),
        ],
    ),
    (76, [9.0, 9.0], 0.4, &[("QFN", [3.8, 3.8]), ("QFN", [5.81, 6.31])]),
    (72, [10.0, 10.0], 0.5, &[("QFN", [6.0, 6.0])]),
    (80, [10.0, 10.0], 0.4, &[("QFN", [3.4, 3.4])]),
    (100, [12.0, 12.0], 0.4, &[("VQFN", [8.0, 8.0])]),
];

/// 3D files that there are. A chip without one gets that of the same size that is as thick, or nearly, as only
/// under it differs.
const BODIES: &[&str] = &[
    "QFN-12-1EP_3x3mm_P0.5mm_EP1.65x1.65mm",
    "QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
    "QFN-16-1EP_3x3mm_P0.5mm_EP1.8x1.8mm",
    "QFN-16-1EP_4x4mm_P0.65mm_EP2.15x2.15mm",
    "QFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "QFN-16-1EP_4x4mm_P0.65mm_EP2.5x2.5mm",
    "QFN-16-1EP_5x5mm_P0.8mm_EP2.7x2.7mm",
    "QFN-20-1EP_3x4mm_P0.5mm_EP1.65x2.65mm",
    "QFN-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
    "QFN-20-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
    "QFN-20-1EP_5x5mm_P0.65mm_EP3.35x3.35mm",
    "QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
    "QFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "QFN-24-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
    "QFN-24-1EP_5x5mm_P0.65mm_EP3.2x3.2mm",
    "QFN-24-1EP_5x5mm_P0.65mm_EP3.6x3.6mm",
    "QFN-28-1EP_3x6mm_P0.5mm_EP1.7x4.75mm",
    "QFN-28-1EP_4x4mm_P0.4mm_EP2.4x2.4mm",
    "QFN-28-1EP_4x5mm_P0.5mm_EP2.65x3.25mm",
    "QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm",
    "QFN-28-1EP_5x6mm_P0.5mm_EP3.65x4.65mm",
    "QFN-28-1EP_6x6mm_P0.65mm_EP4.25x4.25mm",
    "QFN-28-1EP_6x6mm_P0.65mm_EP4.8x4.8mm",
    "QFN-32-1EP_4x4mm_P0.4mm_EP2.65x2.65mm",
    "QFN-32-1EP_4x4mm_P0.4mm_EP2.9x2.9mm",
    "QFN-32-1EP_5x5mm_P0.5mm_EP3.3x3.3mm",
    "QFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm",
    "QFN-32-1EP_5x5mm_P0.5mm_EP3.7x3.7mm",
    "QFN-32-1EP_7x7mm_P0.65mm_EP5.46x5.46mm",
    "QFN-36-1EP_5x6mm_P0.5mm_EP3.6x4.6mm",
    "QFN-36-1EP_6x6mm_P0.5mm_EP3.7x3.7mm",
    "QFN-38-1EP_4x6mm_P0.4mm_EP2.65x4.65mm",
    "QFN-40-1EP_5x5mm_P0.4mm_EP3.6x3.6mm",
    "QFN-40-1EP_6x6mm_P0.5mm_EP4.6x4.6mm",
    "QFN-44-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
    "QFN-44-1EP_8x8mm_P0.65mm_EP6.6x6.6mm",
    "QFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
    "QFN-52-1EP_7x8mm_P0.5mm_EP5.41x6.45mm",
    "QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm",
    "QFN-56-1EP_7x7mm_P0.4mm_EP4x4mm",
    "QFN-56-1EP_7x7mm_P0.4mm_EP5.6x5.6mm",
    "QFN-56-1EP_8x8mm_P0.5mm_EP4.5x5.2mm",
    "QFN-64-1EP_8x8mm_P0.4mm_EP6.5x6.5mm",
    "QFN-64-1EP_9x9mm_P0.5mm_EP4.1x4.1mm",
    "QFN-64-1EP_9x9mm_P0.5mm_EP6x6mm",
    "QFN-64-1EP_9x9mm_P0.5mm_EP7.35x7.35mm",
    "QFN-68-1EP_8x8mm_P0.4mm_EP5.2x5.2mm",
    "QFN-76-1EP_9x9mm_P0.4mm_EP3.8x3.8mm",
    "QFN-76-1EP_9x9mm_P0.4mm_EP5.81x6.31mm",
    "UQFN-12-1EP_2x2mm_P0.4mm_EP1.1x1.1mm",
    "UQFN-16-1EP_3x3mm_P0.5mm_EP1.75x1.75mm",
    "UQFN-16-1EP_4x4mm_P0.65mm_EP2.7x2.7mm",
    "UQFN-20-1EP_3x3mm_P0.4mm_EP1.85x1.85mm",
    "UQFN-20-1EP_4x4mm_P0.5mm_EP2.8x2.8mm",
    "UQFN-28-1EP_4x4mm_P0.4mm_EP2.35x2.35mm",
    "UQFN-40-1EP_5x5mm_P0.4mm_EP3.8x3.8mm",
    "UQFN-48-1EP_6x6mm_P0.4mm_EP4.45x4.45mm",
    "VQFN-12-1EP_4x4mm_P0.8mm_EP2.1x2.1mm",
    "VQFN-40-1EP_5x5mm_P0.4mm_EP3.7x3.7mm",
    "VQFN-48-1EP_7x7mm_P0.5mm_EP4.1x4.1mm",
    "VQFN-52-1EP_6x6mm_P0.4mm_EP4.7x4.7mm",
    "VQFN-68-1EP_8x8mm_P0.4mm_EP4.3x4.3mm",
    "WQFN-16-1EP_3x3mm_P0.5mm_EP1.68x1.68mm",
    "WQFN-16-1EP_3x3mm_P0.5mm_EP1.6x1.6mm",
    "WQFN-20-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &(contacts, body @ [across, down], pitch, kinds) in CHIPS {
        let (_, width, length) =
            CONTACTS.into_iter().find(|(p, ..)| *p == pitch).expect("a pitch of the standard");
        let rows = rows(contacts, body, pitch);
        let same = format!("-{contacts}-1EP_{across}x{down}mm_P{pitch}mm_");
        for &(first, metal) in kinds {
            // QFN and VQFN are both 0.9 mm thick, WQFN 0.75 mm.
            let near: &[&str] = match first {
                "QFN" | "VQFN" => &["QFN", "VQFN"],
                "WQFN" => &["WQFN", "QFN", "VQFN"],
                _ => &["UQFN"],
            };
            let own = format!("{first}{same}EP{}x{}mm", metal[0], metal[1]);
            let like = |kind: &&str| {
                let is_like = |b: &&str| b.strip_prefix(kind).is_some_and(|b| b.starts_with(&same));
                BODIES.iter().copied().find(is_like)
            };
            let model = BODIES.iter().copied().find(|b| *b == own);
            let model =
                model.or_else(|| near.iter().find_map(like)).map(|b| ("Package_DFN_QFN", b));
            out.extend(files(&Look {
                first,
                name: None,
                contacts,
                body,
                pitch,
                metal,
                width,
                length,
                rows,
                between: None,
                standard: "MO-220",
                model,
            }));
        }
    }
    out
}

/// Contacts at the left side: a longer side has as many more as fit, a shorter one has as many less.
pub(crate) fn rows(contacts: u32, [across, down]: [f64; 2], pitch: f64) -> u32 {
    let more = ((down - across) / pitch).round() as i32;
    ((contacts as i32 / 2 - more) / 2 + more) as u32
}

/// What makes one chip without leads.
pub(crate) struct Look {
    pub first: &'static str,
    /// If it is not made of the sizes alone.
    pub name: Option<&'static str>,
    pub contacts: u32,
    /// Across and down, as the metal.
    pub body: [f64; 2],
    pub pitch: f64,
    /// 0 without.
    pub metal: [f64; 2],
    /// Of a contact.
    pub width: [f64; 2],
    pub length: [f64; 2],
    /// Contacts at the left, and as many at the right. The others are at the top and bottom.
    pub rows: u32,
    /// JEDEC MO-241: the first contact is at the top, beside the left corner, and at the top and bottom
    /// there is room for so many contacts between the two.
    pub between: Option<u32>,
    pub standard: &'static str,
    /// Library and name of a 3D file.
    pub model: Option<(&'static str, &'static str)>,
}

/// Without vias in the metal, and with them.
pub(crate) fn files(chip: &Look) -> Vec<(String, String)> {
    let &Look {
        first,
        contacts,
        body,
        pitch,
        metal,
        width,
        length,
        rows,
        between,
        standard,
        model,
        ..
    } = chip;
    let ([across, down], [x, y]) = (body, metal);
    let room = between.unwrap_or(0);
    let columns = contacts / 2 - rows + room;
    let gaps =
        [rows, 2 * rows + columns].into_iter().flat_map(|at| at + 2..at + 2 + room).collect();
    let has_metal = x > 0.0;
    let name = chip.name.map_or_else(
        || format!("{first}-{contacts}-1EP_{across}x{down}mm_P{pitch}mm_EP{x}x{y}mm"),
        str::to_owned,
    );
    let package = Package::NoLead {
        name: first.to_owned(),
        body: body.map(|b| Size::within(b, 0.1)),
        lead_length: [Size::between(length[0], length[1]); 2],
        lead_width: Size::between(width[0], width[1]),
        inset: Size::default(),
        pitch,
        pins: Pins { rows, columns, gaps, ..Pins::default() },
        middle: has_metal.then(|| metal.map(Size::exact)),
        is_turned: false,
    };
    let mut made = package
        .footprint(Density::Nominal)
        .unwrap_or_else(|e| panic!("the sizes of {name} are not those of a chip: {e:?}"));
    if between.is_some() {
        made.text = one_further(&made.text, contacts);
    }
    let middle = match has_metal {
        true => format!("metal of {x} x {y} mm in the middle, "),
        false => String::new(),
    };
    let about = format!(
        "{first}, {contacts} contacts, {across} x {down} mm, pitch {pitch} mm, {middle}JEDEC {standard}, \
         pads by IPC-7351B"
    );
    let model = model.map_or(String::new(), |(library, body)| {
        format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/{library}.3dshapes/{body}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        )
    });
    let write = |text: &str, name: String, about: &str| {
        let text = renamed(text, [&made.name, &name], [&made.description, about], &model);
        (name, text)
    };
    let mut out = vec![write(&made.text, name.clone(), &about)];
    let vias =
        has_metal.then_some(()).and_then(|()| crate::vias::with(&made.text, contacts + 1, metal));
    if let Some(text) = vias {
        out.push(write(&text, name + "_ThermalVias", &format!("{about}, vias for its heat")));
    }
    out
}

/// The last contact becomes the first, and all others have the next number.
fn one_further(text: &str, contacts: u32) -> String {
    let mut parts = text.split("(pad \"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (number, rest) = part.split_once('"').expect("a number in quotes");
        let number = match number.parse::<u32>() {
            Ok(n) if n <= contacts => (n % contacts + 1).to_string(),
            _ => number.to_owned(),
        };
        out += &format!("(pad \"{number}\"{rest}");
    }
    out
}
