//! Chips without leads that carry the name of their maker, or a name of their own for the kind of `qfn` and
//! `son`. The name tells all but the contacts, which are those of the standard for the pitch.

use crate::qfn::{self, Look, files};
use crate::son;

const FLAT: &[&str] = &[
    "AO_AOZ666xDI_DFN-8-1EP_3x3mm_P0.65mm_EP1.25x2.7mm",
    "ArtInChip_QFN-100-1EP_12x12mm_P0.4mm_EP7.4x7.4mm",
    "HVQFN-16-1EP_3x3mm_P0.5mm_EP1.5x1.5mm",
    "HVQFN-24-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "HVQFN-24-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
    "HVQFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
    "HVQFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm",
    "HVQFN-36-1EP_6x6mm_P0.5mm_EP3.9x3.9mm",
    "HVQFN-40-1EP_6x6mm_P0.5mm_EP4.1x4.1mm",
    "HXQFN-16-1EP_3x3mm_P0.5mm_EP1.85x1.85mm",
    "IDT_QFN-12-1EP_2x2mm_P0.5mm_EP1.1x1.1mm",
    "LQFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
    "MLF-20-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
    "MLF-6-1EP_1.6x1.6mm_P0.5mm_EP0.5x1.26mm",
    "MLPQ-16-1EP_4x4mm_P0.65mm_EP2.8x2.8mm",
    "Maxim_TDFN-10-1EP_3x3mm_P0.5mm_EP1.58x2.35mm",
    "Maxim_TDFN-12-1EP_3x3mm_P0.5mm_EP1.7x2.5mm",
    "Maxim_WSON-8-1EP_3x2mm_P0.5mm_EP1.75x1.63mm",
    "Micrel_MLF-8-1EP_2x2mm_P0.5mm_EP0.6x1.2mm",
    "Micrel_MLF-8-1EP_2x2mm_P0.5mm_EP0.8x1.3mm",
    "NXP_VQFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "OnSemi_DFN-14-1EP_4x4mm_P0.5mm_EP2.7x3.4mm",
    "QFN-24-1EP_3x4mm_P0.4mm_EP1.65x2.65mm",
    "QFN-42-1EP_5x6mm_P0.4mm_EP3.7x4.7mm",
    "ST_UFDFPN-12-1EP_3x3mm_P0.5mm_EP1.4x2.55mm",
    "TDFN-8-1EP_3x2mm_P0.5mm_EP1.80x1.65mm",
    "TQFN-16-1EP_3x3mm_P0.5mm_EP1.23x1.23mm",
    "TQFN-16-1EP_3x3mm_P0.5mm_EP1.6x1.6mm",
    "TQFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "TQFN-16-1EP_5x5mm_P0.8mm_EP2.29x2.29mm",
    "TQFN-16-1EP_5x5mm_P0.8mm_EP3.1x3.1mm",
    "TQFN-20-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "TQFN-20-1EP_4x4mm_P0.5mm_EP2.9x2.9mm",
    "TQFN-20-1EP_5x5mm_P0.65mm_EP3.1x3.1mm",
    "TQFN-20-1EP_5x5mm_P0.65mm_EP3.25x3.25mm",
    "TQFN-28-1EP_5x5mm_P0.5mm_EP2.7x2.7mm",
    "TQFN-28-1EP_5x5mm_P0.5mm_EP3.25x3.25mm",
    "TQFN-32-1EP_5x5mm_P0.5mm_EP2.1x2.1mm",
    "TQFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm",
    "TQFN-32-1EP_5x5mm_P0.5mm_EP3.4x3.4mm",
    "TQFN-40-1EP_5x5mm_P0.4mm_EP3.5x3.5mm",
    "TQFN-44-1EP_7x7mm_P0.5mm_EP4.7x4.7mm",
    "TQFN-48-1EP_7x7mm_P0.5mm_EP5.1x5.1mm",
    "Texas_DLH0010A_WSON-10-1EP_2.2x2mm_P0.4mm_EP0.9x1.5mm",
    "Texas_DSQ0010A_WSON-10-1EP_2x2mm_P0.4mm_EP0.9x1.5mm",
    "Texas_REE0036A_WQFN-36-1EP_4x5mm_P0.4mm_EP2.7x3.7mm",
    "Texas_RGC0064B_VQFN-64-1EP_9x9mm_P0.5mm_EP4.25x4.25mm",
    "Texas_RGE0024C_VQFN-24-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "Texas_RGE0024H_VQFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "Texas_RGP0020D_VQFN-20-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "Texas_RGP0020H_VQFN-20-1EP_4x4mm_P0.5mm_EP2.4x2.4mm",
    "Texas_RGV0016A_VQFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "Texas_RGW0020A_VQFN-20-1EP_5x5mm_P0.65mm_EP3.15x3.15mm",
    "Texas_RGZ0048A_VQFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
    "Texas_RHA0040B_VQFN-40-1EP_6x6mm_P0.5mm_EP4.15x4.15mm",
    "Texas_RHA0040D_VQFN-40-1EP_6x6mm_P0.5mm_EP2.9x2.9mm",
    "Texas_RHA0040E_VQFN-40-1EP_6x6mm_P0.5mm_EP3.52x2.62mm",
    "Texas_RHA_VQFN-40-1EP_6x6mm_P0.5mm_EP4.6x4.6mm",
    "Texas_RHB0032E_VQFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm",
    "Texas_RHB0032M_VQFN-32-1EP_5x5mm_P0.5mm_EP2.1x2.1mm",
    "Texas_RHF0024A_VQFN-24-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
    "Texas_RHH0036C_VQFN-36-1EP_6x6mm_P0.5mm_EP4.4x4.4mm",
    "Texas_RSA_VQFN-16-1EP_4x4mm_P0.65mm_EP2.7x2.7mm",
    "Texas_RSN_WQFN-32-1EP_4x4mm_P0.4mm_EP2.8x2.8mm",
    "Texas_RTE0016D_WQFN-16-1EP_3x3mm_P0.5mm_EP0.8x0.8mm",
    "Texas_RTE_WQFN-16-1EP_3x3mm_P0.5mm_EP1.2x0.8mm",
    "Texas_RTW_WQFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "Texas_RTY_WQFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "Texas_RUM0016A_WQFN-16-1EP_4x4mm_P0.65mm_EP2.6x2.6mm",
    "Texas_RVA_VQFN-16-1EP_3.5x3.5mm_P0.5mm_EP2.14x2.14mm",
    "UFQFPN-32-1EP_5x5mm_P0.5mm_EP3.5x3.5mm",
    "VQFN-46-1EP_5x6mm_P0.4mm_EP2.8x3.8mm",
    "WCH_QFN-16-1EP_3x3mm_P0.5mm_EP1.8x1.8mm",
    "WFDFPN-8-1EP_3x2mm_P0.5mm_EP1.25x1.35mm",
    "WQFN-14-1EP_2.5x2.5mm_P0.5mm_EP1.45x1.45mm",
];

const SMALL: &[&str] = &[
    "Microchip_USON-10-1EP_3x3mm_P0.5mm_EP1.8x2.5mm",
    "Nexperia_HUSON-12_USON-12-1EP_1.35x2.5mm_P0.4mm_EP0.4x2mm",
    "Nexperia_HUSON-16_USON-16-1EP_1.35x3.3mm_P0.4mm_EP0.4x2.8mm",
    "Nexperia_HUSON-8_USON-8-1EP_1.35x1.7mm_P0.4mm_EP0.4x1.2mm",
    "Texas_DSG0008A_WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm",
    "Texas_R-PUSON-N8_USON-8-1EP_1.6x2.1mm_P0.5mm_EP0.4x1.7mm",
    "Winbond_USON-8-1EP_3x2mm_P0.5mm_EP0.2x1.6mm",
];

const LFCSP: &[&str] = &[
    "Analog_LFCSP-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "Analog_LFCSP-16-1EP_4x4mm_P0.65mm_EP2.35x2.35mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.3x1.3mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.5x1.5mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.6x1.6mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.854x1.854mm",
    "LFCSP-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "LFCSP-16-1EP_4x4mm_P0.65mm_EP2.4x2.4mm",
    "LFCSP-16-1EP_4x4mm_P0.65mm_EP2.6x2.6mm",
    "LFCSP-20-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "LFCSP-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
    "LFCSP-20-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
    "LFCSP-24-1EP_4x4mm_P0.5mm_EP0.5x0.5mm",
    "LFCSP-24-1EP_4x4mm_P0.5mm_EP2.3x2.3mm",
    "LFCSP-24-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
    "LFCSP-28-1EP_5x5mm_P0.5mm_EP3.14x3.14mm",
    "LFCSP-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm",
    "LFCSP-32-1EP_5x5mm_P0.5mm_EP3.25x3.25mm",
    "LFCSP-32-1EP_5x5mm_P0.5mm_EP3.5x3.5mm",
    "LFCSP-32-1EP_5x5mm_P0.5mm_EP3.6x3.6mm",
    "LFCSP-40-1EP_6x6mm_P0.5mm_EP3.9x3.9mm",
    "LFCSP-40-1EP_6x6mm_P0.5mm_EP4.65x4.65mm",
    "LFCSP-40-1EP_6x6mm_P0.5mm_EP4.6x4.6mm",
    "LFCSP-48-1EP_7x7mm_P0.5mm_EP4.1x4.1mm",
    "LFCSP-56-1EP_8x8mm_P0.5mm_EP6.6x6.6mm",
    "LFCSP-6-1EP_2x2mm_P0.65mm_EP1x1.6mm",
    "LFCSP-64-1EP_9x9mm_P0.5mm_EP5.21x5.21mm",
    "LFCSP-72-1EP_10x10mm_P0.5mm_EP5.3x5.3mm",
    "LFCSP-72-1EP_10x10mm_P0.5mm_EP6.15x6.15mm",
    "LFCSP-8-1EP_3x3mm_P0.5mm_EP1.45x1.74mm",
    "LFCSP-8-1EP_3x3mm_P0.5mm_EP1.6x2.34mm",
    "LFCSP-VQ-24-1EP_4x4mm_P0.5mm_EP2.642x2.642mm",
    "LFCSP-WD-10-1EP_3x3mm_P0.5mm_EP1.64x2.38mm",
    "LFCSP-WD-8-1EP_3x3mm_P0.65mm_EP1.6x2.44mm",
];

/// 3D files that there are of these.
const BODIES: &[&str] = &[
    "ArtInChip_QFN-100-1EP_12x12mm_P0.4mm_EP7.4x7.4mm",
    "HVQFN-24-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "HVQFN-36-1EP_6x6mm_P0.5mm_EP3.9x3.9mm",
    "HXQFN-16-1EP_3x3mm_P0.5mm_EP1.85x1.85mm",
    "MLF-6-1EP_1.6x1.6mm_P0.5mm_EP0.5x1.26mm",
    "Maxim_WSON-8-1EP_3x2mm_P0.5mm_EP1.75x1.63mm",
    "Micrel_MLF-8-1EP_2x2mm_P0.5mm_EP0.6x1.2mm",
    "OnSemi_DFN-14-1EP_4x4mm_P0.5mm_EP2.7x3.4mm",
    "QFN-24-1EP_3x4mm_P0.4mm_EP1.65x2.65mm",
    "QFN-42-1EP_5x6mm_P0.4mm_EP3.7x4.7mm",
    "TQFN-16-1EP_3x3mm_P0.5mm_EP1.6x1.6mm",
    "TQFN-20-1EP_5x5mm_P0.65mm_EP3.1x3.1mm",
    "TQFN-40-1EP_5x5mm_P0.4mm_EP3.5x3.5mm",
    "TQFN-44-1EP_7x7mm_P0.5mm_EP4.7x4.7mm",
    "TQFN-48-1EP_7x7mm_P0.5mm_EP5.1x5.1mm",
    "Texas_DLH0010A_WSON-10-1EP_2.2x2mm_P0.4mm_EP0.9x1.5mm",
    "Texas_DSQ0010A_WSON-10-1EP_2x2mm_P0.4mm_EP0.9x1.5mm",
    "Texas_REE0036A_WQFN-36-1EP_4x5mm_P0.4mm_EP2.7x3.7mm",
    "Texas_RGC0064B_VQFN-64-1EP_9x9mm_P0.5mm_EP4.25x4.25mm",
    "Texas_RGE0024C_VQFN-24-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "Texas_RGE0024H_VQFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "Texas_RGP0020H_VQFN-20-1EP_4x4mm_P0.5mm_EP2.4x2.4mm",
    "Texas_RGW0020A_VQFN-20-1EP_5x5mm_P0.65mm_EP3.15x3.15mm",
    "Texas_RGZ0048A_VQFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
    "Texas_RHB0032E_VQFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm",
    "Texas_RHF0024A_VQFN-24-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
    "Texas_RHH0036C_VQFN-36-1EP_6x6mm_P0.5mm_EP4.4x4.4mm",
    "Texas_RSA_VQFN-16-1EP_4x4mm_P0.65mm_EP2.7x2.7mm",
    "Texas_RTW_WQFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
    "Microchip_USON-10-1EP_3x3mm_P0.5mm_EP1.8x2.5mm",
    "Nexperia_HUSON-12_USON-12-1EP_1.35x2.5mm_P0.4mm_EP0.4x2mm",
    "Nexperia_HUSON-16_USON-16-1EP_1.35x3.3mm_P0.4mm_EP0.4x2.8mm",
    "Nexperia_HUSON-8_USON-8-1EP_1.35x1.7mm_P0.4mm_EP0.4x1.2mm",
    "Winbond_USON-8-1EP_3x2mm_P0.5mm_EP0.2x1.6mm",
    "Analog_LFCSP-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
    "Analog_LFCSP-16-1EP_4x4mm_P0.65mm_EP2.35x2.35mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.3x1.3mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.5x1.5mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.6x1.6mm",
    "LFCSP-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
    "LFCSP-16-1EP_4x4mm_P0.65mm_EP2.6x2.6mm",
    "LFCSP-20-1EP_4x4mm_P0.5mm_EP2.1x2.1mm",
    "LFCSP-24-1EP_4x4mm_P0.5mm_EP2.3x2.3mm",
    "LFCSP-32-1EP_5x5mm_P0.5mm_EP3.6x3.6mm",
    "LFCSP-40-1EP_6x6mm_P0.5mm_EP4.65x4.65mm",
    "LFCSP-40-1EP_6x6mm_P0.5mm_EP4.6x4.6mm",
    "LFCSP-6-1EP_2x2mm_P0.65mm_EP1x1.6mm",
    "LFCSP-8-1EP_3x3mm_P0.5mm_EP1.45x1.74mm",
    "LFCSP-WD-10-1EP_3x3mm_P0.5mm_EP1.64x2.38mm",
];

pub(crate) fn flat() -> Vec<(String, String)> {
    all("Package_DFN_QFN", FLAT)
}

pub(crate) fn small() -> Vec<(String, String)> {
    all("Package_SON", SMALL)
}

/// Analog Devices calls its chips without leads LFCSP.
pub(crate) fn lfcsp() -> Vec<(String, String)> {
    all("Package_CSP", LFCSP)
}

fn all(library: &'static str, names: &[&'static str]) -> Vec<(String, String)> {
    names.iter().flat_map(|name| files(&read(library, name))).collect()
}

fn read(library: &'static str, name: &'static str) -> Look {
    let (front, back) = name.split_once("-1EP_").expect("metal in the middle");
    let (first, contacts) = front.rsplit_once('-').expect("the count");
    let first = first.rsplit_once('_').map_or(first, |(_, kind)| kind);
    let contacts: u32 = contacts.parse().expect("a count");
    let number = |text: &str| -> f64 { text.parse().expect("a number") };
    let two = |text: &str| {
        let (x, y) = text.trim_end_matches("mm").split_once('x').expect("two sides");
        [number(x), number(y)]
    };
    let mut parts = back.split('_');
    let mut part = |start: &str| parts.next().and_then(|p| p.strip_prefix(start)).expect("a part");
    let body @ [across, down] = two(part(""));
    let pitch = number(part("P").trim_end_matches("mm"));
    let metal = two(part("EP"));
    // Two rows, or contacts all around: LFCSP and MLF are the names for both.
    let is_two = first.contains("DF") || first.contains("SON") || contacts <= 10;
    let (table, standard) =
        if is_two { (son::CONTACTS, "MO-229") } else { (qfn::CONTACTS, "MO-220") };
    let (_, width, length) =
        table.into_iter().find(|(p, ..)| *p == pitch).expect("a pitch of the standard");
    let rows = if is_two { contacts / 2 } else { qfn::rows(contacts, [across, down], pitch) };
    let model = BODIES.contains(&name).then_some((library, name));
    Look {
        first,
        name: Some(name),
        contacts,
        body,
        pitch,
        metal,
        width,
        length,
        rows,
        standard,
        model,
    }
}
