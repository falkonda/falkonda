//! Chips with bent leads at all four sides: LQFP and TQFP, as JEDEC MS-026 fixes them. Pads by IPC-7351B.

use ecad_package::{Density, Package, Pins, Size};

/// For each pitch, how wide a lead is.
const WIDTHS: [(f64, [f64; 2]); 5] = [
    (0.4, [0.13, 0.23]),
    (0.5, [0.17, 0.27]),
    (0.65, [0.22, 0.38]),
    (0.8, [0.3, 0.45]),
    (1.0, [0.34, 0.5]),
];

/// Leads, body across and down, pitch.
type Chip = (u32, [f64; 2], f64);

const LOW: &[Chip] = &[
    (32, [5.0, 5.0], 0.5),
    (32, [7.0, 7.0], 0.8),
    (36, [7.0, 7.0], 0.65),
    (48, [7.0, 7.0], 0.5),
    (64, [7.0, 7.0], 0.4),
    (44, [10.0, 10.0], 0.8),
    (52, [10.0, 10.0], 0.65),
    (64, [10.0, 10.0], 0.5),
    (80, [10.0, 10.0], 0.4),
    (80, [12.0, 12.0], 0.5),
    (52, [14.0, 14.0], 1.0),
    (64, [14.0, 14.0], 0.8),
    (80, [14.0, 14.0], 0.65),
    (100, [14.0, 14.0], 0.5),
    (128, [14.0, 14.0], 0.4),
    (128, [14.0, 20.0], 0.5),
    (144, [20.0, 20.0], 0.5),
    (176, [20.0, 20.0], 0.4),
    (160, [24.0, 24.0], 0.5),
    (176, [24.0, 24.0], 0.5),
    (216, [24.0, 24.0], 0.4),
    (208, [28.0, 28.0], 0.5),
];

const THIN: &[Chip] = &[
    (32, [5.0, 5.0], 0.5),
    (40, [5.0, 5.0], 0.4),
    (32, [7.0, 7.0], 0.8),
    (48, [7.0, 7.0], 0.5),
    (64, [7.0, 7.0], 0.4),
    (44, [10.0, 10.0], 0.8),
    (52, [10.0, 10.0], 0.65),
    (64, [10.0, 10.0], 0.5),
    (80, [10.0, 10.0], 0.4),
    (80, [12.0, 12.0], 0.5),
    (100, [12.0, 12.0], 0.4),
    (52, [14.0, 14.0], 1.0),
    (64, [14.0, 14.0], 0.8),
    (80, [14.0, 14.0], 0.65),
    (100, [14.0, 14.0], 0.5),
    (120, [14.0, 14.0], 0.4),
    (128, [14.0, 14.0], 0.4),
    (144, [16.0, 16.0], 0.4),
    (144, [20.0, 20.0], 0.5),
    (176, [20.0, 20.0], 0.4),
    (176, [24.0, 24.0], 0.5),
];

/// There is no 3D file for these. The program draws a body by their size.
const BODILESS: [&str; 6] = [
    "TQFP-32_5x5mm_P0.5mm",
    "TQFP-40_5x5mm_P0.4mm",
    "TQFP-52_10x10mm_P0.65mm",
    "TQFP-80_10x10mm_P0.4mm",
    "TQFP-52_14x14mm_P1mm",
    "TQFP-176_20x20mm_P0.4mm",
];

pub(crate) fn all() -> Vec<(String, String)> {
    let of = |name, chips: &[Chip]| chips.iter().map(|&chip| file(name, chip)).collect::<Vec<_>>();
    [of("LQFP", LOW), of("TQFP", THIN)].concat()
}

fn file(first: &str, (leads, body, pitch): Chip) -> (String, String) {
    let [across, down] = body;
    let name = format!("{first}-{leads}_{across}x{down}mm_P{pitch}mm");
    let width = WIDTHS.iter().find(|(p, _)| *p == pitch).expect("a pitch of the standard").1;
    // A longer side has as many more leads as fit.
    let more = ((down - across) / pitch).round() as u32;
    let columns = (leads / 2 - more) / 2;
    let package = Package::GullWing {
        name: first.to_owned(),
        body: body.map(|b| Size::within(b, 0.1)),
        // The leads stand out by 1 mm at each side.
        span: body.map(|b| Size::within(b + 2.0, 0.15)),
        lead_length: Size::between(0.45, 0.75),
        lead_width: Size::between(width[0], width[1]),
        pitch,
        pins: Pins { rows: columns + more, columns, ..Pins::default() },
        middle: None,
        is_flat: false,
        first: None,
    };
    let made = package.footprint(Density::Nominal).expect("the sizes above are those of chips");
    let about = format!(
        "{first}, {leads} leads, {across} x {down} mm, pitch {pitch} mm, JEDEC MS-026, pads by IPC-7351B"
    );
    let model = match BODILESS.contains(&name.as_str()) {
        true => String::new(),
        false => format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_QFP.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        ),
    };
    let text =
        crate::draw::renamed(&made.text, [&made.name, &name], [&made.description, &about], &model);
    (name, text)
}
