//! Parts with two wires through the board: resistors, capacitors, diodes. The name says how large the
//! body is and how far apart the wires are; how thick these are comes from data sheets.

use crate::draw::{Page, ROOM, mm};
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

enum Body {
    /// Its wires are bent down at both ends.
    Lying { long: f64, thick: f64 },
    /// One wire is bent back down along it. It stands at lead 1 or 2.
    Standing { thick: f64, at_second: bool },
    /// An upright can between the wires.
    Can { thick: f64 },
    /// A box or a disc, as it looks from above.
    Block { long: f64, wide: f64 },
}

struct Part {
    library: &'static str,
    name: String,
    about: String,
    tags: &'static str,
    body: Body,
    pitch: f64,
    /// The thickest that the wire can be.
    wire: f64,
    hole: f64,
    /// Each lead has a second hole so much nearer to the other lead, for parts with a smaller pitch.
    second: f64,
    /// Lead 1 is the plus of a capacitor or the cathode of a diode.
    mark: Mark,
}

#[derive(PartialEq)]
enum Mark {
    None,
    Plus,
    Cathode,
}

/// Size by DIN, length, thickness, wire, hole, and how far apart the wires are, lying and standing.
/// Vishay MBA, MBB, MBE (28766) and BCcomponents; the two small ones also Yageo MF0.
type Axial = (&'static str, [f64; 4], &'static [&'static str], &'static [&'static str]);
const RESISTORS: [Axial; 8] = [
    ("0204_L3.6mm_D1.6mm", [3.6, 1.6, 0.5, 0.7], &["5.08", "7.62"], &["1.90", "2.54", "5.08"]),
    ("0207_L6.3mm_D2.5mm", [6.5, 2.5, 0.6, 0.8], &["7.62", "10.16", "15.24"], &["2.54", "5.08"]),
    ("0414_L11.9mm_D4.5mm", [11.9, 4.5, 0.8, 1.2], &["15.24", "20.32", "25.40"], &["5.08", "7.62"]),
    // Vishay PR02 (28729), PR03, WR5 (20128) and WK8: wires of 0.78 mm, up to 0.05 mm more.
    (
        "0411_L9.9mm_D3.6mm",
        [10.0, 3.9, 0.83, 1.2],
        &["12.70", "15.24", "17.78", "20.32", "25.40"],
        &["5.08", "7.62"],
    ),
    (
        "0617_L17.0mm_D6.0mm",
        [17.0, 6.0, 0.83, 1.2],
        &["20.32", "25.40", "30.48"],
        &["5.08", "7.62"],
    ),
    ("0922_L20.0mm_D9.0mm", [20.0, 9.0, 0.83, 1.2], &["25.40", "30.48"], &["7.62"]),
    // Yageo CFR-50 and CFR200.
    (
        "0309_L9.0mm_D3.2mm",
        [9.0, 3.3, 0.6, 0.8],
        &["12.70", "15.24", "20.32", "25.40"],
        &["2.54", "5.08"],
    ),
    (
        "0516_L15.5mm_D5.0mm",
        [15.5, 5.0, 0.85, 1.2],
        &["20.32", "25.40", "30.48"],
        &["5.08", "7.62"],
    ),
];

/// Resistors in a box: name, what it is, size, how far apart the wires are, the thickest wire, hole. Vishay
/// CPCP and CPCF (30218): wires of 0.813 mm, up to 0.127 mm more. CNS 020 (60051): flat, 0.51 x 0.25 mm.
type Block = (&'static str, &'static str, [f64; 2], &'static str, f64, f64);
const BLOCKS: [Block; 4] = [
    (
        "Radial_Power_L11.0mm_W7.0mm",
        "Resistor for 2 W, Vishay CPCP02 and CPCF02",
        [11.0, 7.0],
        "5.00",
        0.94,
        1.2,
    ),
    (
        "Radial_Power_L12.0mm_W8.0mm",
        "Resistor for 3 W, Vishay CPCP03 and CPCF03",
        [12.0, 8.0],
        "5.00",
        0.94,
        1.2,
    ),
    (
        "Radial_Power_L13.0mm_W9.0mm",
        "Resistor for 5 W, Vishay CPCP05 and CPCF05",
        [13.0, 9.0],
        "5.00",
        0.94,
        1.2,
    ),
    ("Box_L8.4mm_W2.5mm", "Exact resistor, Vishay CNS 020", [8.4, 2.5], "5.08", 0.57, 0.8),
];

/// Wound resistors in cement: length, width and height, and how far apart the wires are, lying and standing.
/// Vitrohm lists the sizes; the wires are those of Yageo SQP, 0.8 mm, up to 0.05 mm more.
type Cement = (&'static str, &'static str, &'static [&'static str], &'static [&'static str]);
const CEMENT: [Cement; 9] = [
    ("20.0", "6.4", &["22.40", "25.40", "30.48"], &["5.08", "7.62"]),
    ("25.0", "6.4", &["27.94", "30.48"], &[]),
    ("25.0", "9.0", &["27.94", "30.48"], &["7.62", "10.16"]),
    ("38.0", "6.4", &["40.64", "45.72"], &[]),
    ("38.0", "9.0", &["40.64", "45.72"], &[]),
    ("48.0", "12.5", &["55.88", "60.96"], &["7.62", "10.16"]),
    ("50.0", "9.0", &["55.88", "60.96"], &[]),
    ("60.0", "14.0", &["66.04", "71.12"], &["10.16"]),
    ("75.0", "9.0", &["81.28", "86.36"], &[]),
];

/// The same, by JEDEC DO-204 (AG, AH, AL, AC). DO-41 also by MCC.
const DIODES: [Axial; 10] = [
    ("DO-34_SOD68", [3.04, 1.9, 0.55, 0.75], &["7.62", "10.16", "12.70"], &["2.54", "5.08"]),
    (
        "DO-35_SOD27",
        [5.08, 2.28, 0.55, 0.8],
        &["7.62", "10.16", "12.70"],
        &["2.54", "3.81", "5.08"],
    ),
    ("DO-41_SOD81", [5.2, 2.71, 0.9, 1.1], &["7.62", "10.16", "12.70"], &["2.54", "3.81", "5.08"]),
    ("DO-15", [7.62, 3.55, 0.88, 1.2], &["10.16", "12.70", "15.24"], &["2.54", "3.81", "5.08"]),
    // Vishay 1.5KE (88301), 1N5820 (88526) and P600 (88692), which differ in their wires.
    ("DO-201", [9.5, 5.3, 1.07, 1.3], &["12.70", "15.24"], &["3.81", "5.08"]),
    ("DO-201AD", [9.5, 5.3, 1.32, 1.6], &["12.70", "15.24"], &["3.81", "5.08"]),
    ("P600_R-6", [9.1, 9.1, 1.32, 1.6], &["12.70", "20.00"], &["7.62"]),
    // The 5KP series of Vishay (88308) is in the case P600. KiCad has them 10.16 mm apart too, too near for its length.
    ("5KP", [9.1, 9.1, 1.32, 1.5], &["12.70"], &["7.62"]),
    // 1N5400 of Bytes. KiCad's holes of 1.2 mm are smaller than the thickest wire.
    ("DO-27", [9.5, 5.6, 1.3, 1.5], &["12.70", "15.24"], &["5.08"]),
    // 1N4001S to 1N4007S of Hongjiacheng.
    ("A-405", [5.2, 2.7, 0.64, 0.9], &["7.62", "10.16", "12.70"], &["2.54", "5.08"]),
];

/// Thickness, the thickest wire, hole, and how far apart the wires are. Panasonic FC, FR and M: 0.45, 0.5,
/// 0.6 or 0.8 mm of wire, each up to 0.05 mm more.
type Can = (&'static str, f64, f64, &'static [&'static str]);
const CANS: [Can; 10] = [
    ("4.0", 0.5, 0.7, &["1.50", "2.00"]),
    ("5.0", 0.55, 0.8, &["2.00", "2.50"]),
    ("6.3", 0.55, 0.8, &["2.50"]),
    // Between two sizes that the makers have: the wire of the thicker one.
    ("7.5", 0.65, 0.8, &["2.50"]),
    ("8.0", 0.65, 0.8, &["2.50", "3.50", "3.80", "5.00"]),
    ("10.0", 0.65, 1.0, &["2.50", "3.50", "3.80", "5.00", "7.50"]),
    ("12.5", 0.85, 1.2, &["2.50", "5.00", "7.50"]),
    ("13.0", 0.85, 1.2, &["2.50", "5.00", "7.50"]),
    ("14.0", 0.85, 1.2, &["5.00", "7.50"]),
    ("16.0", 0.85, 1.2, &["7.50"]),
];

/// Those that work either way round: thickness, heights, pitch, wire and hole.
type Plain = (&'static str, &'static [&'static str], &'static str, f64, f64);
const PLAIN_CANS: [Plain; 8] = [
    ("4.0", &["5.0", "7.0"], "1.50", 0.5, 0.7),
    ("5.0", &["5.0", "7.0"], "2.00", 0.5, 0.7),
    ("5.0", &["11.0"], "2.00", 0.55, 0.8),
    ("6.3", &["5.0", "7.0", "11.0"], "2.50", 0.55, 0.8),
    ("8.0", &["7.0", "11.5"], "3.50", 0.65, 0.8),
    ("10.0", &["12.5", "16.0", "20.0"], "5.00", 0.65, 0.8),
    ("12.5", &["20.0", "25.0"], "5.00", 0.65, 0.8),
    ("16.0", &["25.0", "31.5"], "7.50", 0.85, 1.0),
];

/// Film capacitors: length, widths, pitch, what stands after the name, wire and hole. Wima MKS 4 with
/// MKP 10, and MKS 2; without a name after it Vishay MKT370. Wima prints 18 mm where the name says 19.
type Film = (&'static str, &'static [&'static str], &'static str, &'static str, f64, f64);
const FILMS: [Film; 9] = [
    ("7.2", &["2.5", "3.5", "4.5", "6.0"], "5.00", "", 0.55, 0.75),
    (
        "7.2",
        &["2.5", "3.0", "3.5", "4.5", "5.5", "7.2", "11.0"],
        "5.00",
        "_FKS2_FKP2_MKS2_MKP2",
        0.55,
        0.8,
    ),
    ("10.0", &["2.5", "3.0", "4.0"], "7.50", "_MKS4", 0.6, 1.0),
    ("10.3", &["4.5", "5.0", "5.7", "7.2"], "7.50", "_MKS4", 0.6, 1.0),
    ("13.0", &["4.0", "5.0", "6.0"], "10.00", "_FKS3_FKP3_MKS4", 0.6, 1.0),
    ("19.0", &["5.0", "6.0", "7.0", "8.0", "9.0"], "15.00", "_MKS4", 0.8, 1.2),
    ("26.5", &["6.0", "7.0", "8.5", "10.5"], "22.50", "_MKS4", 0.8, 1.2),
    ("31.5", &["9.0", "11.0", "13.0", "15.0", "17.0", "20.0"], "27.50", "_MKS4", 0.8, 1.2),
    (
        "41.5",
        &["13.0", "15.0", "17.0", "19.0", "20.0", "24.0", "31.0", "35.0", "40.0"],
        "37.50",
        "_MKS4",
        1.0,
        1.4,
    ),
];

/// More of them. MKT: EPCOS B32560 to B32564, wires of 0.5, 0.5, 0.8, 0.8 and 0.8 mm. The others: Wima
/// FKP 3 (05.25), MKS 02 (02.14) and MKS 4.
const MORE_FILMS: [Film; 18] = [
    ("4.6", &["2.0", "3.0", "3.8", "4.6", "5.5"], "2.50", "_MKS02_FKP02", 0.45, 0.7),
    ("7.0", &["2.0", "2.5", "3.5", "4.5", "6.0"], "5.00", "", 0.55, 0.8),
    ("7.5", &["6.5"], "5.00", "", 0.55, 0.8),
    (
        "9.0",
        &[
            "2.5", "2.6", "2.7", "3.2", "3.3", "3.4", "3.6", "3.8", "3.9", "4.0", "4.2", "4.9",
            "5.1", "5.7", "6.4", "6.7", "7.7", "8.5", "9.5", "9.8",
        ],
        "7.50",
        "_MKT",
        0.55,
        0.8,
    ),
    ("10.0", &["3.0", "4.0"], "7.50", "_FKS3_FKP3", 0.65, 1.0),
    (
        "11.0",
        &["2.8", "3.4", "3.5", "4.2", "4.3", "5.1", "5.3", "6.3", "6.4", "7.3", "8.8"],
        "10.00",
        "_MKT",
        0.55,
        0.8,
    ),
    (
        "11.5",
        &[
            "2.0", "2.6", "2.8", "3.2", "3.5", "3.6", "4.0", "4.3", "4.5", "5.0", "5.1", "5.2",
            "5.6", "6.4", "6.6", "6.9", "7.3", "7.5", "7.8", "8.0", "8.8", "9.5", "9.8",
        ],
        "10.00",
        "_MKT",
        0.55,
        0.8,
    ),
    ("13.0", &["3.0", "8.0"], "10.00", "_FKS3_FKP3_MKS4", 0.65, 1.0),
    ("13.5", &["4.0", "5.0"], "10.00", "_FKS3_FKP3_MKS4", 0.65, 1.0),
    (
        "16.5",
        &[
            "4.7", "4.9", "5.0", "6.0", "7.0", "7.3", "8.7", "8.9", "9.0", "9.2", "10.7", "10.9",
            "11.2", "11.8", "13.5", "13.7", "13.9",
        ],
        "15.00",
        "_MKT",
        0.85,
        1.1,
    ),
    ("18.0", &["5.0", "6.0", "7.0", "8.0", "9.0", "11.0"], "15.00", "_FKS3_FKP3", 0.85, 1.2),
    ("19.0", &["11.0"], "15.00", "_MKS4", 0.85, 1.2),
    (
        "24.0",
        &["7.0", "8.3", "8.6", "10.1", "10.3", "10.9", "12.2", "12.6", "12.8"],
        "22.50",
        "_MKT",
        0.85,
        1.2,
    ),
    ("26.5", &["5.0", "11.5"], "22.50", "_MKS4", 0.85, 1.2),
    ("28.0", &["8.0", "10.0", "12.0"], "22.50", "_MKS4", 0.85, 1.2),
    (
        "29.0",
        &[
            "7.6", "7.8", "7.9", "9.1", "9.6", "11.0", "11.9", "12.2", "13.0", "13.8", "14.2",
            "16.0",
        ],
        "27.50",
        "_MKT",
        0.85,
        1.2,
    ),
    ("33.0", &["13.0", "15.0", "20.0"], "27.50", "_MKS4", 0.85, 1.2),
    ("41.5", &["9.0", "11.0"], "37.50", "_MKS4", 1.05, 1.4),
];

/// With two holes for each wire: length, width, the smaller and the larger pitch.
const TWO_PITCHES: [[&str; 4]; 3] = [
    ["7.0", "3.5", "2.50", "5.00"],
    ["10.0", "5.0", "5.00", "7.50"],
    ["13.0", "6.5", "7.50", "10.00"],
];

/// Drops of tantalum: Kyocera AVX TAP, wires of 0.5 mm up to 0.05 mm more, 2.5 or 5 mm apart.
const DROPS: [&str; 8] = ["4.5", "5.0", "5.5", "6.0", "7.0", "8.0", "9.0", "10.5"];

/// Large cans that snap in: thickness. Kemet ELX, Nichicon and Vishay 093 PMG-SI want holes of 2.0 mm,
/// 10 mm apart; the leads are 1.5 by 0.8 mm.
const SNAP_IN: [&str; 7] = ["22.0", "24.0", "25.0", "26.0", "30.0", "35.0", "40.0"];

/// Lying: length, thicknesses, pitch, wire and hole.
type Long = (&'static str, &'static [&'static str], &'static str, f64, f64);

/// Ceramic ones. Kemet Aximax: 0.51 mm, up to 0.025 mm more.
const LYING_CERAMIC: [Long; 8] = [
    ("3.8", &["2.6"], "7.50", 0.54, 0.8),
    ("3.8", &["2.6"], "10.00", 0.54, 0.8),
    ("3.8", &["2.6"], "12.50", 0.54, 0.8),
    ("3.8", &["2.6"], "15.00", 0.54, 0.8),
    ("5.1", &["3.1"], "7.50", 0.54, 0.8),
    ("5.1", &["3.1"], "10.00", 0.54, 0.8),
    ("5.1", &["3.1"], "12.50", 0.54, 0.8),
    ("5.1", &["3.1"], "15.00", 0.54, 0.8),
];

/// Electrolytic ones. Vishay 021 ASM, 118 AHT and 138 AML have wires of 0.6 mm, 0.8 mm from 18 mm of length
/// on. Kemet PEG124 and PEG130 have 0.8 mm, and 1.0 mm if the can is 20 mm thick.
const LYING_CANS: [Long; 18] = [
    ("10.0", &["4.5", "6.0"], "15.00", 0.65, 1.0),
    ("11.0", &["8.0"], "15.00", 0.65, 1.0),
    ("11.0", &["5.0", "6.0"], "18.00", 0.85, 1.2),
    ("18.0", &["6.5", "8.0", "10.0"], "25.00", 0.85, 1.2),
    ("20.0", &["10.0", "13.0"], "26.00", 0.85, 1.2),
    ("21.0", &["8.0"], "28.00", 0.85, 1.2),
    ("25.0", &["10.0"], "30.00", 0.85, 1.2),
    ("26.5", &["20.0"], "33.00", 1.03, 1.4),
    ("29.0", &["10.0", "13.0", "16.0"], "35.00", 0.85, 1.2),
    ("29.0", &["20.0"], "35.00", 1.03, 1.4),
    ("30.0", &["10.0", "12.5", "15.0", "18.0"], "35.00", 0.85, 1.2),
    ("34.5", &["20.0"], "41.00", 1.03, 1.4),
    ("37.0", &["13.0", "16.0"], "43.00", 0.85, 1.2),
    ("37.0", &["20.0"], "43.00", 1.03, 1.4),
    ("38.0", &["18.0", "21.0"], "44.00", 0.85, 1.2),
    ("40.0", &["16.0"], "48.00", 0.85, 1.2),
    ("42.5", &["20.0"], "49.00", 1.03, 1.4),
    ("46.0", &["20.0"], "52.00", 1.03, 1.4),
];

/// Also electrolytic, Vishay 53D: No. 18 AWG, 1.016 mm, for all sizes.
const LARGE_CANS: [(&str, &str); 5] = [
    ("42.0", "45.00"),
    ("55.0", "60.00"),
    ("67.0", "75.00"),
    ("80.0", "85.00"),
    ("93.0", "100.00"),
];

/// Polystyrene ones: 0.6 mm where they are longer than 10 mm, by a sheet that has other lengths too.
const LYING_FILMS: [Long; 6] = [
    ("12.0", &["6.5", "7.5", "8.5", "9.5", "10.5"], "15.00", 0.6, 0.8),
    ("12.0", &["6.5", "7.5", "8.5", "9.5", "10.5"], "20.00", 0.6, 0.8),
    ("17.0", &["6.5", "7.0"], "20.00", 0.6, 0.8),
    ("17.0", &["6.5", "7.0"], "25.00", 0.6, 0.8),
    ("19.0", &["7.5", "8.0", "9.0", "9.5"], "25.00", 0.6, 0.8),
    ("22.0", &["9.5", "10.5"], "27.50", 0.6, 0.8),
];

/// Ceramic discs: thickness of the disc from the side, its diameters, and pitches. The wires are up to
/// 0.65 mm thick at Vishay (D series, 561R) and Murata (DE2).
type Disc = (&'static str, &'static [&'static str], &'static [&'static str]);
const DISCS: [Disc; 16] = [
    ("1.6", &["3.0"], &["2.50"]),
    ("2.0", &["3.0"], &["2.50"]),
    ("2.1", &["3.4"], &["2.50"]),
    ("2.6", &["3.8"], &["2.50"]),
    ("1.9", &["4.3"], &["5.00"]),
    ("2.5", &["5.0"], &["2.50"]),
    ("2.5", &["4.7", "5.0", "6.0", "7.0", "7.5", "8.0", "9.0", "10.0"], &["5.00"]),
    ("3.2", &["5.1"], &["5.00"]),
    ("4.4", &["6.0", "7.5"], &["5.00"]),
    ("5.0", &["7.5"], &["5.00", "7.50", "10.00"]),
    ("5.0", &["8.0"], &["5.00", "7.50", "10.00"]),
    ("5.0", &["9.0"], &["5.00", "7.50", "10.00"]),
    ("5.0", &["10.5"], &["5.00", "7.50", "10.00"]),
    ("5.0", &["11.0"], &["5.00", "7.50", "10.00"]),
    ("5.0", &["12.5"], &["7.50", "10.00"]),
    ("5.0", &["14.5", "16.0"], &["7.50", "10.00"]),
];

fn number(text: &str) -> f64 {
    text.parse().expect("the tables above hold numbers")
}

pub(crate) fn resistors() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (size, [long, thick, wire, hole], lying, standing) in RESISTORS {
        let part = |pitch: &str, way: &str, body: Body| Part {
            library: "Resistor_THT",
            name: format!("R_Axial_DIN{size}_P{pitch}mm_{way}"),
            about: format!("Resistor with wires, DIN {}, {pitch} mm apart", &size[..4]),
            tags: "resistor axial",
            body,
            pitch: number(pitch),
            wire,
            hole,
            second: 0.0,
            mark: Mark::None,
        };
        out.extend(lying.iter().map(|p| part(p, "Horizontal", Body::Lying { long, thick })));
        let up = |p: &&str| part(p, "Vertical", Body::Standing { thick, at_second: false });
        out.extend(standing.iter().map(up));
    }
    for (long, wide, lying, standing) in CEMENT {
        let part = |pitch: &str, way: &str, body: Body| Part {
            library: "Resistor_THT",
            name: format!("R_Axial_Power_L{long}mm_W{wide}mm_P{pitch}mm{way}"),
            about: format!("Wound resistor in cement, {long} x {wide} mm, {pitch} mm apart"),
            tags: "resistor axial power",
            body,
            pitch: number(pitch),
            wire: 0.85,
            hole: 1.2,
            second: 0.0,
            mark: Mark::None,
        };
        let (long, thick) = (number(long), number(wide));
        out.extend(lying.iter().map(|p| part(p, "", Body::Lying { long, thick })));
        let up = |p: &&str| part(p, "_Vertical", Body::Standing { thick, at_second: false });
        out.extend(standing.iter().map(up));
    }
    for (name, about, [long, wide], pitch, wire, hole) in BLOCKS {
        out.push(Part {
            library: "Resistor_THT",
            name: format!("R_{name}_P{pitch}mm"),
            about: format!("{about}, wires {pitch} mm apart"),
            tags: "resistor",
            body: Body::Block { long, wide },
            pitch: number(pitch),
            wire,
            hole,
            second: 0.0,
            mark: Mark::None,
        });
    }
    out.iter().map(Part::file).collect()
}

/// Citizen HC-49/U-S, ECS HC-49US and another maker's HC-49S: up to 11.5 by 4.66 mm, wires of 0.43 mm,
/// up to 0.05 mm more.
pub(crate) fn crystals() -> Vec<(String, String)> {
    let part = Part {
        library: "Crystal",
        name: "Crystal_HC49-4H_Vertical".to_owned(),
        about: "Crystal with wires, HC-49 of low height, wires 4.88 mm apart".to_owned(),
        tags: "crystal",
        body: Body::Block { long: 11.5, wide: 4.66 },
        pitch: 4.88,
        wire: 0.48,
        hole: 0.8,
        second: 0.0,
        mark: Mark::None,
    };
    vec![part.file()]
}

pub(crate) fn diodes() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (size, [long, thick, wire, hole], lying, standing) in DIODES {
        let part = |pitch: &str, way: &str, body: Body| Part {
            library: "Diode_THT",
            name: format!("D_{size}_P{pitch}mm_{way}"),
            about: format!(
                "Diode with wires, {}, {pitch} mm apart, cathode is number 1",
                size.replace('_', ", ")
            ),
            tags: "diode axial",
            body,
            pitch: number(pitch),
            wire,
            hole,
            second: 0.0,
            mark: Mark::Cathode,
        };
        for p in lying {
            out.push(part(p, "Horizontal", Body::Lying { long, thick }));
        }
        for p in standing {
            for (way, at_second) in [("Vertical_AnodeUp", false), ("Vertical_CathodeUp", true)] {
                out.push(part(p, way, Body::Standing { thick, at_second }));
            }
        }
    }
    out.iter().map(Part::file).collect()
}

/// Inductors with a wire at each end: length, thickness, maker and series, the thickest wire, hole, and
/// how far apart the wires are, lying and standing. Vishay 34014 (IHA), 34030 (IM) and 34035 (IM-10).
type Coil = (
    &'static str,
    &'static str,
    &'static str,
    f64,
    f64,
    &'static [&'static str],
    &'static [&'static str],
);
const COILS: [Coil; 16] = [
    // Fastron prints the largest body and the wire: 0.6, 0.6, 0.7, 0.7 and 0.8 mm.
    ("9.5", "4.0", "Fastron_SMCC", 0.65, 1.0, &["12.70", "15.24"], &["2.54", "5.08"]),
    ("14.0", "4.5", "Fastron_LACC", 0.65, 1.0, &["15.24"], &["5.08", "7.62"]),
    ("16.0", "6.3", "Fastron_VHBCC", 0.75, 1.1, &["20.32", "25.40"], &["5.08", "7.62"]),
    ("16.0", "7.5", "Fastron_XHBCC", 0.75, 1.1, &["20.32", "25.40"], &["5.08", "7.62"]),
    ("24.0", "7.5", "Fastron_MESC", 0.85, 1.2, &["27.94"], &["5.08", "7.62"]),
    ("5.3", "2.2", "Vishay_IM-1", 0.55, 0.8, &["7.62", "10.16"], &["2.54"]),
    ("6.6", "2.7", "Vishay_IM-2", 0.55, 0.8, &["10.16"], &["2.54"]),
    ("24.0", "7.1", "Vishay_IM-10-28", 0.77, 1.0, &["30.48"], &["5.08"]),
    ("16.0", "9.5", "Vishay_IM-10-37", 0.77, 1.0, &["20.32"], &["5.08"]),
    ("17.5", "12.0", "Vishay_IM-10-46", 0.77, 1.0, &["20.32"], &["7.62"]),
    ("20.3", "12.1", "Vishay_IHA-101", 0.87, 1.2, &["28.50"], &["7.62"]),
    ("20.3", "12.7", "Vishay_IHA-201", 0.87, 1.2, &["25.40"], &["7.62"]),
    ("23.4", "12.7", "Vishay_IHA-203", 0.87, 1.2, &["32.00"], &["7.62"]),
    ("26.7", "12.1", "Vishay_IHA-103", 0.87, 1.2, &["35.00"], &["7.62"]),
    ("26.7", "14.0", "Vishay_IHA-104", 0.87, 1.2, &["35.00"], &["7.62"]),
    ("29.9", "14.0", "Vishay_IHA-105", 0.87, 1.2, &["38.00"], &["7.62"]),
];

/// Upright ones: thickness, pitch, maker and series, the thickest wire with this pitch, hole. Vishay 34015
/// (IHB), Murata KMP_1400C, Fastron 07HCP.
type Drum = (&'static str, &'static str, &'static str, f64, f64);
const DRUMS: [Drum; 37] = [
    // Murata KMP_1900RC, which prints the hole of 1.6 mm.
    ("12.0", "6.00", "Murata_1900R", 0.9, 1.6),
    // Fastron 07M; Abracon AISR-01, AIUR-15 and AIRD-02 (without a series in KiCad's name, and with too small a hole).
    ("10.0", "5.00", "Fastron_07M", 0.7, 1.3),
    ("10.5", "5.00", "Abacron_AISR-01", 0.75, 1.3),
    ("18.0", "10.00", "", 1.05, 1.3),
    ("21.0", "19.00", "", 1.01, 1.3),
    ("16.8", "11.43", "Vishay_IHB-1", 1.15, 1.4),
    ("16.8", "12.07", "Vishay_IHB-1", 0.723, 1.0),
    ("16.8", "12.70", "Vishay_IHB-1", 0.644, 1.0),
    ("21.0", "14.61", "Vishay_IHB-2", 0.912, 1.3),
    ("21.0", "15.00", "Vishay_IHB-2", 0.51, 0.8),
    ("21.0", "15.24", "Vishay_IHB-2", 0.912, 1.2),
    ("21.0", "15.75", "Vishay_IHB-2", 1.29, 1.6),
    ("27.9", "18.29", "Vishay_IHB-3", 0.912, 1.8),
    ("27.9", "19.05", "Vishay_IHB-3", 1.45, 1.8),
    ("27.9", "20.07", "Vishay_IHB-3", 1.83, 2.1),
    ("40.6", "27.18", "Vishay_IHB-4", 0.573, 1.0),
    ("40.6", "27.94", "Vishay_IHB-4", 1.83, 2.2),
    ("40.6", "26.16", "Vishay_IHB-5", 0.912, 1.3),
    ("40.6", "27.94", "Vishay_IHB-5", 1.83, 2.2),
    ("40.6", "28.70", "Vishay_IHB-5", 2.05, 2.4),
    ("50.8", "33.27", "Vishay_IHB-6", 1.15, 1.6),
    ("50.8", "34.29", "Vishay_IHB-6", 1.45, 1.9),
    ("50.8", "35.81", "Vishay_IHB-6", 1.83, 2.1),
    ("50.8", "36.32", "Vishay_IHB-6", 2.59, 2.9),
    ("50.8", "38.86", "Vishay_IHB-6", 2.59, 2.9),
    ("24.4", "22.90", "Murata_1400series", 0.34, 0.8),
    ("24.4", "23.10", "Murata_1400series", 0.54, 1.0),
    ("24.4", "23.40", "Murata_1400series", 0.76, 1.5),
    ("24.4", "23.70", "Murata_1400series", 1.08, 2.1),
    ("24.4", "23.90", "Murata_1400series", 1.3, 2.6),
    ("29.8", "28.30", "Murata_1400series", 0.34, 0.8),
    ("29.8", "28.50", "Murata_1400series", 0.54, 1.0),
    ("29.8", "28.80", "Murata_1400series", 0.79, 1.5),
    ("29.8", "29.00", "Murata_1400series", 1.02, 2.0),
    ("29.8", "29.30", "Murata_1400series", 1.3, 2.6),
    ("7.8", "5.00", "Fastron_07HCP", 0.7, 1.3),
    ("8.7", "5.00", "Fastron_07HCP", 0.7, 1.3),
];

/// Ring cores that lie: Vishay 34079, Bourns 2300 of 07/09.
const LYING_RINGS: [Drum; 15] = [
    // Bourns 2200: wires of 0.034 and 0.027 inch.
    ("24.1", "21.80", "Bourns_2200", 0.95, 1.3),
    ("24.1", "23.10", "Bourns_2200", 0.75, 1.3),
    // Bourns 2100: wires of up to 1.07 mm 19.1 mm apart, and of up to 1.35 mm 19.6 mm apart.
    ("21.8", "19.10", "Bourns_2100", 1.12, 1.5),
    ("21.8", "19.60", "Bourns_2100", 1.4, 1.8),
    ("16.8", "14.70", "Vishay_TJ3", 0.813, 1.2),
    ("16.8", "14.70", "Vishay_TJ3_BigPads", 0.813, 1.5),
    ("22.4", "19.80", "Vishay_TJ4", 0.813, 1.5),
    ("25.4", "22.90", "Vishay_TJ5", 0.813, 1.2),
    ("25.4", "22.90", "Vishay_TJ5_BigPads", 0.813, 1.5),
    ("35.1", "31.00", "Vishay_TJ6", 1.14, 1.5),
    ("41.9", "37.60", "Vishay_TJ7", 1.14, 1.5),
    ("49.3", "44.60", "Vishay_TJ8", 1.3, 1.7),
    ("69.1", "63.20", "Vishay_TJ9", 1.63, 2.0),
    ("32.5", "28.90", "Bourns_2300", 1.35, 1.5),
    ("32.5", "30.00", "Bourns_2300", 1.68, 2.0),
];

pub(crate) fn inductors() -> Vec<(String, String)> {
    let part = |name, about, body, pitch: &str, wire, hole| Part {
        library: "Inductor_THT",
        name,
        about,
        tags: "inductor choke",
        body,
        pitch: number(pitch),
        wire,
        hole,
        second: 0.0,
        mark: Mark::None,
    };
    let mut out = Vec::new();
    for (l, d, series, wire, hole, lying, standing) in COILS {
        let (long, thick, who) = (number(l), number(d), series.replace('_', " "));
        for (way, pitches) in [("Horizontal", lying), ("Vertical", standing)] {
            for pitch in pitches {
                let name = format!("L_Axial_L{l}mm_D{d}mm_P{pitch}mm_{way}_{series}");
                let about = format!(
                    "Inductor with a wire at each end, {who}, {l} x {d} mm, wires {pitch} mm apart"
                );
                let body = match way {
                    "Horizontal" => Body::Lying { long, thick },
                    _ => Body::Standing { thick, at_second: false },
                };
                out.push(part(name, about, body, pitch, wire, hole));
            }
        }
    }
    for (thick, pitch, series, wire, hole) in DRUMS {
        let name = format!("L_Radial_D{thick}mm_P{pitch}mm_{series}");
        let name = name.trim_end_matches('_').to_owned();
        let series = match (series, thick) {
            ("", "18.0") => "Abracon AIUR-15",
            ("", _) => "Abracon AIRD-02",
            _ => series,
        };
        let about = format!(
            "Inductor with wires, {}, {thick} mm thick, wires {pitch} mm apart",
            series.replace('_', " ")
        );
        out.push(part(name, about, Body::Can { thick: number(thick) }, pitch, wire, hole));
    }
    for (thick, pitch, series, wire, hole) in LYING_RINGS {
        let name = format!("L_Toroid_Horizontal_D{thick}mm_P{pitch}mm_{series}");
        let about = format!(
            "Inductor on a ring core that lies on the board, {}, {thick} mm across, wires {pitch} mm \
             apart",
            series.replace("_BigPads", ", large pads").replace('_', " ")
        );
        out.push(part(name, about, Body::Can { thick: number(thick) }, pitch, wire, hole));
    }
    out.iter().map(Part::file).collect()
}

pub(crate) fn capacitors() -> Vec<(String, String)> {
    let part = |name: String, about: String, body, pitch: &str, wire, hole| Part {
        library: "Capacitor_THT",
        name,
        about,
        tags: "capacitor radial",
        body,
        pitch: number(pitch),
        wire,
        hole,
        second: 0.0,
        mark: Mark::None,
    };
    let mut out = Vec::new();
    let large: [Can; 2] = [("17.0", 0.85, 1.2, &["7.50"]), ("18.0", 0.85, 1.2, &["7.50"])];
    for (thick, wire, hole, pitches) in CANS.into_iter().chain(large) {
        for pitch in pitches {
            // Wires that are bent so near to each other leave no room for a larger ring.
            let hole = if thick == "10.0" && *pitch == "2.50" { 0.8 } else { hole };
            let name = format!("CP_Radial_D{thick}mm_P{pitch}mm");
            let about = format!(
                "Electrolytic capacitor with wires, {thick} mm thick, {pitch} mm apart, plus at 1"
            );
            let body = Body::Can { thick: number(thick) };
            out.push(Part { mark: Mark::Plus, ..part(name, about, body, pitch, wire, hole) });
        }
    }
    let large: Plain = ("18.0", &["35.5"], "7.50", 0.85, 1.0);
    for (thick, heights, pitch, wire, hole) in PLAIN_CANS.into_iter().chain([large]) {
        for high in heights {
            let name = format!("C_Radial_D{thick}mm_H{high}mm_P{pitch}mm");
            let about = format!(
                "Electrolytic capacitor with wires that works either way round, {thick} mm thick, \
                 {high} mm high, {pitch} mm apart"
            );
            out.push(part(name, about, Body::Can { thick: number(thick) }, pitch, wire, hole));
        }
    }
    for thick in DROPS {
        for pitch in ["2.50", "5.00"] {
            let name = format!("CP_Radial_Tantal_D{thick}mm_P{pitch}mm");
            let about = format!(
                "Tantalum capacitor with wires, {thick} mm thick, {pitch} mm apart, plus at 1"
            );
            let body = Body::Can { thick: number(thick) };
            out.push(Part { mark: Mark::Plus, ..part(name, about, body, pitch, 0.55, 0.8) });
        }
    }
    for thick in SNAP_IN {
        let name = format!("CP_Radial_D{thick}mm_P10.00mm_SnapIn");
        let about = format!(
            "Electrolytic capacitor that snaps in, {thick} mm thick, leads 10 mm apart, plus at 1"
        );
        let body = Body::Can { thick: number(thick) };
        // From corner to corner of the lead.
        let lead = 1.5_f64.hypot(0.8);
        out.push(Part { mark: Mark::Plus, ..part(name, about, body, "10.00", lead, 2.0) });
    }
    for (long, sizes, pitch, wire, hole) in LYING_CANS {
        for thick in sizes {
            let name = format!("CP_Axial_L{long}mm_D{thick}mm_P{pitch}mm_Horizontal");
            let about = format!(
                "Electrolytic capacitor with a wire at each end, {long} x {thick} mm, {pitch} mm \
                 apart, plus at 1"
            );
            let body = Body::Lying { long: number(long), thick: number(thick) };
            out.push(Part { mark: Mark::Plus, ..part(name, about, body, pitch, wire, hole) });
        }
    }
    for (long, sizes, pitch, wire, hole) in LYING_CERAMIC {
        for thick in sizes {
            let name = format!("C_Axial_L{long}mm_D{thick}mm_P{pitch}mm_Horizontal");
            let about = format!(
                "Ceramic capacitor with a wire at each end, {long} x {thick} mm, {pitch} mm apart"
            );
            let body = Body::Lying { long: number(long), thick: number(thick) };
            out.push(part(name, about, body, pitch, wire, hole));
        }
    }
    for (long, pitch) in LARGE_CANS {
        for thick in ["23.0", "26.0", "29.0", "32.0", "35.0"] {
            let name = format!("CP_Axial_L{long}mm_D{thick}mm_P{pitch}mm_Horizontal");
            let about = format!(
                "Electrolytic capacitor with a wire at each end, {long} x {thick} mm, {pitch} mm \
                 apart, plus at 1"
            );
            let body = Body::Lying { long: number(long), thick: number(thick) };
            out.push(Part { mark: Mark::Plus, ..part(name, about, body, pitch, 1.016, 1.2) });
        }
    }
    for (long, sizes, pitch, wire, hole) in LYING_FILMS {
        for thick in sizes {
            let name = format!("C_Axial_L{long}mm_D{thick}mm_P{pitch}mm_Horizontal");
            let about = format!(
                "Polystyrene capacitor with a wire at each end, {long} x {thick} mm, {pitch} mm \
                 apart"
            );
            let body = Body::Lying { long: number(long), thick: number(thick) };
            out.push(part(name, about, body, pitch, wire, hole));
        }
    }
    for [long, wide, near, far] in TWO_PITCHES {
        let name = format!("C_Rect_L{long}mm_W{wide}mm_P{near}mm_P{far}mm");
        let about = format!(
            "Film capacitor with wires, {long} x {wide} mm, wires {near} or {far} mm apart"
        );
        let body = Body::Block { long: number(long), wide: number(wide) };
        let second = (number(far) - number(near)) / 2.0;
        out.push(Part { second, ..part(name, about, body, far, 0.55, 0.8) });
    }
    let widest: Film = ("7.2", &["8.5"], "5.00", "_FKP2_FKP2_MKS2_MKP2", 0.55, 0.8);
    for (long, widths, pitch, series, wire, hole) in
        FILMS.into_iter().chain(MORE_FILMS).chain([widest])
    {
        for wide in widths {
            let name = format!("C_Rect_L{long}mm_W{wide}mm_P{pitch}mm{series}");
            let about =
                format!("Film capacitor with wires, {long} x {wide} mm, wires {pitch} mm apart");
            let body = Body::Block { long: number(long), wide: number(wide) };
            out.push(part(name, about, body, pitch, wire, hole));
        }
    }
    for (wide, sizes, pitches) in DISCS {
        for size in sizes {
            for pitch in pitches {
                let name = format!("C_Disc_D{size}mm_W{wide}mm_P{pitch}mm");
                let about = format!(
                    "Ceramic disc capacitor with wires, {size} mm across, {wide} mm thick, \
                     wires {pitch} mm apart"
                );
                let body = Body::Block { long: number(size), wide: number(wide) };
                // KiCad has one thin disc with the larger hole, and boards may rely on it.
                let is_large = wide == "5.0" || (wide == "2.5" && *size == "7.5");
                out.push(part(name, about, body, pitch, 0.65, if is_large { 1.0 } else { 0.8 }));
            }
        }
    }
    out.iter().map(Part::file).collect()
}

fn circle(page: &mut Page, middle: f64, radius: f64, width: f64, layer: &str) {
    page.add(&format!(
        "(fp_circle (center {0} 0) (end {1} 0) (stroke (width {width}) (type solid)) (fill none) \
         (layer \"{layer}\"))",
        mm(middle),
        mm(middle + radius)
    ));
}

impl Part {
    /// A ring half as wide as the hole, but never less than 0.3 mm from one pad to the other.
    fn pad(&self) -> f64 {
        (2.0 * self.hole).min(self.pitch - 0.3)
    }

    fn file(&self) -> (String, String) {
        assert!(self.hole - self.wire > 0.149, "{}: the wire does not fit", self.name);
        let ring = self.pad() / 2.0;
        // What is printed stays so far from the middle of a pad.
        let clear = ring + 0.26;
        let middle = self.pitch / 2.0;
        // Of the body: its middle, and half of its size.
        let (at, half) = match self.body {
            Body::Lying { long, thick } => (middle, [long / 2.0, thick / 2.0]),
            Body::Standing { thick, at_second } => {
                (if at_second { self.pitch } else { 0.0 }, [thick / 2.0; 2])
            }
            Body::Can { thick } => (middle, [thick / 2.0; 2]),
            Body::Block { long, wide } => (middle, [long / 2.0, wide / 2.0]),
        };
        let left = (at - half[0]).min(-ring) - ROOM;
        let right = (at + half[0]).max(self.pitch + ring) + ROOM;
        let up = half[1].max(ring) + ROOM;
        let mut page = Page::part(&self.name, &self.about, self.tags, middle, [-up, up]);
        let is_round = matches!(self.body, Body::Can { .. } | Body::Standing { .. });
        if let Body::Can { .. } = self.body {
            circle(&mut page, at, up, 0.05, "F.CrtYd");
        } else {
            page.shape(&[(left, -up), (right, -up), (right, up), (left, up)], 0.05, "F.CrtYd");
        }
        let [x, y] = half;
        if is_round {
            circle(&mut page, at, x, 0.1, "F.Fab");
        } else {
            page.shape(&[(at - x, -y), (at + x, -y), (at + x, y), (at - x, y)], 0.1, "F.Fab");
        }
        if is_round {
            self.print_round(&mut page, at, (x + 0.11).max(clear), clear);
        } else {
            self.print_frame(&mut page, [x + 0.11, (y + 0.11).max(clear)], clear);
        }
        match self.body {
            Body::Lying { .. } => {
                for (a, b) in [(0.0, at - x), (self.pitch, at + x)] {
                    if (a - b).abs() > 0.05 {
                        page.line((a, 0.0), (b, 0.0), 0.1, "F.Fab");
                    }
                }
            }
            Body::Standing { .. } => page.line((0.0, 0.0), (self.pitch, 0.0), 0.1, "F.Fab"),
            _ => {}
        }
        self.print_mark(&mut page, at, half, clear);
        let mut text = String::new();
        let mut pads = vec![("1", 0.0), ("2", self.pitch)];
        if self.second > 0.0 {
            pads.extend([("1", self.second), ("2", self.pitch - self.second)]);
        }
        for (name, x) in pads {
            let (shape, round) = match name {
                "1" if self.mark != Mark::None => ("roundrect", " (roundrect_rratio 0.15)"),
                _ => ("circle", ""),
            };
            let _ = write!(
                text,
                "(pad \"{name}\" thru_hole {shape} (at {} 0) (size {2} {2}) (drill {1}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){round})",
                mm(x),
                mm(self.hole),
                mm(self.pad())
            );
        }
        // KiCad has no body for some that stand. The program then makes one from the drawing.
        let lacks = matches!(self.body, Body::Standing { .. })
            && ["DO-34", "P3.81"].iter().any(|n| self.name.contains(n))
            || ["_IHA-", "L_Toroid"].iter().any(|n| self.name.contains(n));
        if !lacks {
            let _ = write!(
                text,
                "(model \"${{KICAD10_3DMODEL_DIR}}/{}.3dshapes/{}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
                self.library, self.name
            );
        }
        page.add(&text);
        (self.name.clone(), page.write())
    }

    /// Around a body with corners, open where a pad is in the way.
    fn print_frame(&self, page: &mut Page, [x, y]: [f64; 2], clear: f64) {
        let middle = self.pitch / 2.0;
        for side in [-1.0, 1.0] {
            page.line((middle - x, side * y), (middle + x, side * y), 0.12, "F.SilkS");
            let edge = middle + side * x;
            let pad = middle + side * middle;
            if (edge - pad).abs() >= clear {
                page.line((edge, -y), (edge, y), 0.12, "F.SilkS");
                // The wire, where it can be seen.
                let from = pad - side * clear;
                if matches!(self.body, Body::Lying { .. }) && (from - edge) * side > 0.15 {
                    page.line((from, 0.0), (edge, 0.0), 0.12, "F.SilkS");
                }
            } else if y - clear > 0.1 {
                page.line((edge, -y), (edge, -clear), 0.12, "F.SilkS");
                page.line((edge, clear), (edge, y), 0.12, "F.SilkS");
            }
        }
    }

    /// Around a round body, open where a pad is in the way.
    fn print_round(&self, page: &mut Page, at: f64, radius: f64, clear: f64) {
        // Half of the opening that a pad needs, as an angle.
        let open = |pad: f64| {
            let far = (pad - at).abs();
            let is_near = (far - radius).abs() < clear && far > 0.0;
            let turn = (radius * radius + far * far - clear * clear) / (2.0 * radius * far);
            if is_near { turn.clamp(-1.0, 1.0).acos() } else { 0.0 }
        };
        let [first, second] = [open(0.0), open(self.pitch)];
        if first == 0.0 && second == 0.0 {
            circle(page, at, radius, 0.12, "F.SilkS");
        } else {
            let point =
                |turn: f64| format!("{} {}", mm(at + radius * turn.cos()), mm(radius * turn.sin()));
            let mut arc = |from: f64, to: f64| {
                page.add(&format!(
                    "(fp_arc (start {}) (mid {}) (end {}) (stroke (width 0.12) (type solid)) \
                     (layer \"F.SilkS\"))",
                    point(from),
                    point((from + to) / 2.0),
                    point(to)
                ));
            };
            // The first pad is at the left of the body, the second at the right.
            if first == 0.0 {
                arc(second, TAU - second);
            } else if second == 0.0 {
                arc(PI + first, 3.0 * PI - first);
            } else {
                arc(second, PI - first);
                arc(PI + first, TAU - second);
            }
        }
        if matches!(self.body, Body::Standing { .. }) {
            // The wire that comes back down.
            let side = if at == 0.0 { 1.0 } else { -1.0 };
            let (from, to) = (at + side * radius, self.pitch - at - side * clear);
            if (to - from) * side > 0.15 {
                page.line((from, 0.0), (to, 0.0), 0.12, "F.SilkS");
            }
        }
    }

    /// What shows how a part goes in.
    fn print_mark(&self, page: &mut Page, at: f64, [x, y]: [f64; 2], clear: f64) {
        match (&self.mark, &self.body) {
            (Mark::Plus, Body::Lying { .. }) => {
                // Above the hole, or further to the left if the can reaches so far.
                let a = (at - x - 0.11 - 0.65).min(0.0);
                let b = -clear - 0.5;
                let arm = 0.25 * y;
                for (a, b, arm, width, layer) in
                    [(a, b, 0.4, 0.12, "F.SilkS"), (at - x + 2.0 * arm, 0.0, arm, 0.1, "F.Fab")]
                {
                    page.line((a - arm, b), (a + arm, b), width, layer);
                    page.line((a, b - arm), (a, b + arm), width, layer);
                }
            }
            (Mark::Plus, _) => {
                // Above lead 1 and outside of the can.
                let far = x + 0.11 + 0.65;
                let (a, b) = (at - 0.87 * far, -0.5 * far);
                for layer in ["F.SilkS", "F.Fab"] {
                    // On the drawing of the factory inside.
                    let (a, b, arm) = match layer {
                        "F.Fab" => (at - 0.6 * x, -0.45 * x, 0.15 * x),
                        _ => (a, b, 0.4),
                    };
                    let width = if layer == "F.Fab" { 0.1 } else { 0.12 };
                    page.line((a - arm, b), (a + arm, b), width, layer);
                    page.line((a, b - arm), (a, b + arm), width, layer);
                }
            }
            (Mark::Cathode, Body::Lying { .. }) => {
                let bar = at - 0.7 * x;
                page.line((bar, -y), (bar, y), 0.1, "F.Fab");
                let (bar, y) = (bar.max(clear), (y + 0.11).max(clear));
                for shift in [0.0, 0.12] {
                    page.line((bar + shift, -y), (bar + shift, y), 0.12, "F.SilkS");
                }
            }
            (Mark::Cathode, _) => {
                let edge = if at == 0.0 { (x + 0.17).max(clear) } else { clear };
                for layer in ["F.SilkS", "F.Fab"] {
                    page.add(&format!(
                        "(fp_text user \"K\" (at {} 0 0) (layer \"{layer}\") \
                         (effects (font (size 1 1) (thickness 0.15))))",
                        mm(-edge - 0.65)
                    ));
                }
            }
            _ => {}
        }
    }
}
