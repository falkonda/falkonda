//! Chips with bent leads at all four sides: LQFP and TQFP, as JEDEC MS-026 fixes them, and
//! the thicker PQFP of MS-022, MS-029 and MO-112. Pads by IPC-7351B.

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

/// Metal below, with what stands before the name, and where the lacquer covers its edge the opening in it.
type Metal = (&'static str, Chip, [f64; 2], Option<[f64; 2]>);

const METAL: &[Metal] = &[
    ("EQFP", (144, [20.0, 20.0], 0.5), [4.0, 4.0], None),
    ("EQFP", (144, [20.0, 20.0], 0.5), [5.0, 5.0], None),
    ("EQFP", (144, [20.0, 20.0], 0.5), [6.61, 5.615], None),
    ("EQFP", (144, [20.0, 20.0], 0.5), [7.2, 6.35], None),
    ("EQFP", (144, [20.0, 20.0], 0.5), [8.93, 8.7], None),
    ("LQFP", (48, [7.0, 7.0], 0.5), [3.6, 3.6], None),
    ("LQFP", (52, [10.0, 10.0], 0.65), [4.8, 4.8], None),
    ("LQFP", (64, [10.0, 10.0], 0.5), [5.0, 5.0], None),
    ("LQFP", (64, [10.0, 10.0], 0.5), [6.5, 6.5], None),
    ("LQFP", (100, [14.0, 14.0], 0.5), [6.9, 6.9], None),
    ("LQFP", (144, [20.0, 20.0], 0.5), [6.5, 6.5], None),
    ("LQFP", (176, [24.0, 24.0], 0.5), [6.6, 6.6], None),
    ("TQFP", (44, [10.0, 10.0], 0.8), [4.5, 4.5], None),
    ("TQFP", (48, [7.0, 7.0], 0.5), [3.5, 3.5], None),
    ("TQFP", (48, [7.0, 7.0], 0.5), [4.11, 4.11], None),
    ("TQFP", (48, [7.0, 7.0], 0.5), [5.0, 5.0], None),
    ("TQFP", (52, [10.0, 10.0], 0.65), [6.5, 6.5], None),
    ("TQFP", (64, [10.0, 10.0], 0.5), [5.305, 5.305], None),
    ("TQFP", (80, [14.0, 14.0], 0.65), [9.5, 9.5], None),
    ("TQFP", (100, [14.0, 14.0], 0.5), [5.0, 5.0], None),
    ("Texas_PHP0048E_HTQFP", (48, [7.0, 7.0], 0.5), [6.5, 6.5], Some([3.62, 3.62])),
    ("Texas_TQFP", (64, [10.0, 10.0], 0.5), [8.0, 8.0], Some([4.44, 4.44])),
    ("Texas_TQFP", (64, [10.0, 10.0], 0.5), [8.0, 8.0], Some([5.0, 5.0])),
];

/// How far the leads stand out at both sides together, their feet and widths by pitch, and the standard.
struct Leads {
    out: f64,
    foot: [f64; 2],
    widths: &'static [(f64, [f64; 2])],
    standard: &'static str,
}

const MS_026: Leads = Leads { out: 2.0, foot: [0.45, 0.75], widths: &WIDTHS, standard: "MS-026" };
const MS_022: Leads = Leads {
    out: 3.2,
    foot: [0.73, 1.03],
    widths: &[(0.65, [0.22, 0.38]), (0.8, [0.29, 0.45])],
    standard: "MS-022",
};
const MS_029: Leads =
    Leads { out: 2.6, foot: [0.45, 0.75], widths: &[(0.5, [0.17, 0.27])], standard: "MS-029" };
const MO_112: Leads = Leads {
    out: 3.9,
    foot: [0.73, 1.03],
    widths: &[(0.65, [0.22, 0.38]), (0.8, [0.29, 0.45])],
    standard: "MO-112",
};

const THICK: &[(&str, Chip, &Leads)] = &[
    ("PQFP", (44, [10.0, 10.0], 0.8), &MS_022),
    ("PQFP", (64, [14.0, 14.0], 0.8), &MS_022),
    ("PQFP", (80, [14.0, 14.0], 0.65), &MS_022),
    ("PQFP", (80, [14.0, 20.0], 0.8), &MS_022),
    ("PQFP", (100, [14.0, 20.0], 0.65), &MS_022),
    ("PQFP", (128, [28.0, 28.0], 0.8), &MS_022),
    ("PQFP", (144, [28.0, 28.0], 0.65), &MS_022),
    ("PQFP", (160, [28.0, 28.0], 0.65), &MS_022),
    ("PQFP", (208, [28.0, 28.0], 0.5), &MS_029),
    ("Microchip_PQFP", (44, [10.0, 10.0], 0.8), &MO_112),
    ("MO112AC1_PQFP", (52, [10.0, 10.0], 0.65), &MO_112),
];

/// There is no 3D file for these. The program draws a body by their size.
const BODILESS: [&str; 9] = [
    "PQFP-64_14x14mm_P0.8mm",
    "PQFP-80_14x14mm_P0.65mm",
    "PQFP-128_28x28mm_P0.8mm",
    "TQFP-32_5x5mm_P0.5mm",
    "TQFP-40_5x5mm_P0.4mm",
    "TQFP-52_10x10mm_P0.65mm",
    "TQFP-80_10x10mm_P0.4mm",
    "TQFP-52_14x14mm_P1mm",
    "TQFP-176_20x20mm_P0.4mm",
];

pub(crate) fn all() -> Vec<(String, String)> {
    let of = |name, chips: &[Chip]| {
        chips.iter().flat_map(|&chip| files(name, chip, &MS_026, None)).collect::<Vec<_>>()
    };
    let metal = METAL.iter().flat_map(|m| files(m.0, m.1, &MS_026, Some((m.2, m.3))));
    let thick = THICK.iter().flat_map(|t| files(t.0, t.1, t.2, None));
    [of("LQFP", LOW), of("TQFP", THIN), metal.collect(), thick.collect()].concat()
}

/// One, or two with metal below, where vias can lead its heat away.
fn files(
    first: &str,
    (leads, body, pitch): Chip,
    form: &Leads,
    metal: Option<([f64; 2], Option<[f64; 2]>)>,
) -> Vec<(String, String)> {
    let [across, down] = body;
    let size_of = format!("_{across}x{down}mm_P{pitch}mm");
    let name = match metal {
        None => format!("{first}-{leads}{size_of}"),
        Some(([x, y], None)) => format!("{first}-{leads}-1EP{size_of}_EP{x}x{y}mm"),
        Some(([x, y], Some([a, b]))) => {
            format!("{first}-{leads}-1EP{size_of}_EP{x}x{y}mm_Mask{a}x{b}mm")
        }
    };
    let width = form.widths.iter().find(|(p, _)| *p == pitch).expect("a pitch of the standard").1;
    // A longer side has as many more leads as fit.
    let more = ((down - across) / pitch - 1e-6).ceil() as u32;
    let columns = (leads / 2 - more) / 2;
    let kind = first.rsplit('_').next().unwrap_or(first);
    // Paste and vias only where the lacquer is open.
    let bare = metal.map(|(whole, open)| open.unwrap_or(whole));
    let package = Package::GullWing {
        name: kind.to_owned(),
        body: body.map(|b| Size::within(b, 0.1)),
        span: body.map(|b| Size::within(b + form.out, 0.15)),
        lead_length: Size::between(form.foot[0], form.foot[1]),
        lead_width: Size::between(width[0], width[1]),
        pitch,
        pins: Pins { rows: columns + more, columns, ..Pins::default() },
        middle: bare.map(|m| m.map(Size::exact)),
        is_flat: false,
        first: None,
    };
    let made = package.footprint(Density::Nominal).expect("the sizes above are those of chips");
    let below = match metal {
        None => String::new(),
        Some(([x, y], None)) => format!(", metal of {x} x {y} mm below"),
        Some(([x, y], Some([a, b]))) => {
            format!(", metal of {x} x {y} mm below, free of lacquer on {a} x {b} mm")
        }
    };
    let about = format!(
        "{kind}, {leads} leads, {across} x {down} mm, pitch {pitch} mm{below}, JEDEC {}, pads by IPC-7351B",
        form.standard
    );
    // Metal below does not show, so those chips look like the ones without it.
    let looks = match kind {
        "EQFP" => "LQFP",
        "HTQFP" => "TQFP",
        // These have a body of their own.
        "PQFP" => first,
        kind => kind,
    };
    let looks = format!("{looks}-{leads}{size_of}");
    // For this one there is a body only with metal below.
    let looks =
        if looks == "TQFP-52_10x10mm_P0.65mm" && metal.is_some() { name.clone() } else { looks };
    let model = match BODILESS.contains(&looks.as_str()) {
        true => String::new(),
        false => format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_QFP.3dshapes/{looks}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        ),
    };
    let write = |text: &str, name: String, about: &str| {
        let text = match metal {
            Some((whole, Some(open))) => crate::so::widened(text, leads + 1, whole, open),
            _ => text.to_owned(),
        };
        let texts = [[&made.name, name.as_str()], [&made.description, about]];
        (name.clone(), crate::draw::renamed(&text, texts[0], texts[1], &model))
    };
    let mut out = vec![write(&made.text, name.clone(), &about)];
    if let Some(text) = bare.and_then(|m| crate::vias::with(&made.text, leads + 1, m)) {
        out.push(write(&text, name + "_ThermalVias", &format!("{about}, vias for its heat")));
    }
    out
}
