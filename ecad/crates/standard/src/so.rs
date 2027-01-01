//! Chips with two rows of bent leads that lie on the board, as JEDEC fixes them. Pads by IPC-7351B.

use crate::draw::renamed;
use ecad_package::{Density, Package, Pins, Size};

struct Family {
    /// Words before the number of leads, for each name that people have for it.
    names: &'static [&'static str],
    /// Behind that number.
    more: &'static str,
    /// Across, as names tell it.
    across: &'static str,
    pitch: f64,
    /// Of the body, and from tip to tip.
    body: [f64; 2],
    span: [f64; 2],
    /// Of a lead: how wide, and how much of it lies on the board.
    width: [f64; 2],
    foot: [f64; 2],
    /// Leads and length of the body, which is off by so much at most.
    lengths: &'static [(u32, f64)],
    off: f64,
    standard: &'static str,
    /// Metal under the chip for its heat, for each number of leads. Then only those with metal are made.
    metal: &'static [(u32, [f64; 2])],
}

const FAMILIES: [Family; 51] = [
    Family {
        names: &["SOIC", "SO"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9), (14, 8.65), (16, 9.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[],
    },
    Family {
        names: &["SOIC"],
        more: "W",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(16, 10.3), (18, 11.55), (20, 12.8), (24, 15.4), (28, 17.9)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(8, 3.0), (14, 5.0), (16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(48, 12.5), (56, 14.0), (64, 17.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
    Family {
        names: &["QSOP", "SSOP"],
        more: "",
        across: "3.9",
        pitch: 0.635,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.2, 0.3],
        foot: [0.41, 1.27],
        lengths: &[(16, 4.9), (20, 8.65), (24, 8.65), (28, 9.9)],
        off: 0.1,
        standard: "MO-137",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "5.3",
        pitch: 0.65,
        body: [5.0, 5.6],
        span: [7.4, 8.2],
        width: [0.22, 0.38],
        foot: [0.55, 0.95],
        lengths: &[(14, 6.2), (16, 6.2), (20, 7.2), (24, 8.2), (28, 10.2)],
        off: 0.3,
        standard: "MO-150",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "7.5",
        pitch: 0.635,
        body: [7.4, 7.6],
        span: [10.03, 10.67],
        width: [0.2, 0.34],
        foot: [0.51, 1.02],
        lengths: &[(48, 15.88), (56, 18.42)],
        off: 0.13,
        standard: "MO-118",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.4,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(14, 3.6), (16, 3.6), (20, 5.0), (24, 5.0), (32, 6.5), (36, 7.8), (48, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.5,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[
            (20, 5.0),
            (24, 6.5),
            (28, 7.8),
            (30, 7.8),
            (36, 9.7),
            (38, 9.7),
            (44, 11.0),
            (50, 12.5),
        ],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.4,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(36, 7.8), (48, 9.7), (52, 11.0), (56, 12.5), (64, 14.0), (80, 17.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(28, 7.8), (36, 9.7), (40, 11.0), (44, 11.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.65,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(24, 7.8), (28, 9.7), (30, 9.7), (32, 11.0), (36, 12.5), (38, 12.5), (40, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[
            (16, [3.4, 5.0]),
            (16, [3.0, 3.0]),
            (20, [2.74, 3.86]),
            (20, [2.85, 4.0]),
            (20, [3.4, 6.5]),
            (24, [3.2, 5.0]),
            (28, [2.75, 6.2]),
            (28, [2.85, 5.4]),
            (28, [3.4, 9.5]),
        ],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[
            (16, [3.0, 3.0]),
            (20, [2.15, 3.35]),
            (28, [2.74, 4.75]),
            (28, [2.85, 6.7]),
            (28, [3.05, 7.56]),
        ],
    },
    Family {
        names: &["ETSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(20, 6.5)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(20, [3.0, 4.2])],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.5,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(38, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(38, [1.5, 3.3]), (38, [2.74, 4.75]), (38, [3.05, 6.65])],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(56, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(56, [3.61, 6.35])],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(8, [1.5, 1.8]), (8, [1.68, 1.88]), (8, [1.73, 1.85]), (8, [1.95, 2.15])],
    },
    Family {
        names: &["HVSSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(8, [1.57, 1.89])],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(10, [1.68, 1.88]), (10, [1.73, 1.98])],
    },
    Family {
        names: &["HVSSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(10, [1.83, 1.89])],
    },
    Family {
        names: &["SOIC"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[
            (8, [2.29, 3.0]),
            (8, [2.41, 3.05]),
            (8, [2.41, 3.3]),
            (8, [2.41, 3.81]),
            (8, [2.514, 3.2]),
            (8, [2.62, 3.51]),
            (8, [2.71, 3.7]),
        ],
    },
    Family {
        names: &["HSOP"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[(8, [2.3, 2.3]), (8, [2.41, 3.1])],
    },
    Family {
        names: &["HTSOP"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[(8, [2.4, 3.2])],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "12.4",
        pitch: 0.5,
        body: [12.2, 12.6],
        span: [13.8, 14.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "14.4",
        pitch: 0.5,
        body: [14.2, 14.6],
        span: [15.8, 16.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "16.4",
        pitch: 0.5,
        body: [16.2, 16.6],
        span: [17.8, 18.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "18.4",
        pitch: 0.5,
        body: [18.2, 18.6],
        span: [19.8, 20.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-II"],
        more: "",
        across: "10.16",
        pitch: 0.8,
        body: [10.06, 10.26],
        span: [11.56, 11.96],
        width: [0.25, 0.4],
        foot: [0.4, 0.6],
        lengths: &[(44, 18.41), (54, 22.2)],
        off: 0.1,
        standard: "MS-024",
        metal: &[],
    },
    // Its footprint in the sheet: pads from 2.5 to 3.75 mm from the middle, 0.9 mm wide.
    Family {
        names: &["SOP", "SSOP"],
        more: "",
        across: "4.4",
        pitch: 1.27,
        body: [4.2, 4.6],
        span: [6.3, 7.2],
        width: [0.3, 0.5],
        foot: [0.35, 0.65],
        lengths: &[(4, 2.6)],
        off: 0.3,
        standard: "Vishay VOS618A",
        metal: &[],
    },
    // Its footprint in the sheet: pads from 4.1 to 5.4 mm from the middle.
    Family {
        names: &["SOP"],
        more: "",
        across: "7.5",
        pitch: 2.54,
        body: [7.3, 7.7],
        span: [9.8, 10.5],
        width: [0.35, 0.55],
        foot: [0.3, 1.0],
        lengths: &[(4, 4.1)],
        off: 0.1,
        standard: "Vishay TCLT1000",
        metal: &[],
    },
    Family {
        names: &["SOP"],
        more: "",
        across: "4.4",
        pitch: 1.27,
        body: [4.2, 4.6],
        span: [6.6, 7.3],
        width: [0.35, 0.55],
        foot: [0.3, 1.0],
        lengths: &[(16, 10.4)],
        off: 0.3,
        standard: "Vishay TCMD4000",
        metal: &[],
    },
    // Toshiba's MFSOP6 with 4 leads and its SOP4.
    Family {
        names: &["SO"],
        more: "",
        across: "4.4",
        pitch: 2.54,
        body: [4.15, 4.65],
        span: [6.6, 7.4],
        width: [0.3, 0.5],
        foot: [0.3, 0.9],
        lengths: &[(4, 3.6), (4, 3.9)],
        off: 0.25,
        standard: "Toshiba MFSOP6 and SOP4",
        metal: &[],
    },
    Family {
        names: &["SO"],
        more: "",
        across: "4.4",
        pitch: 1.27,
        body: [4.15, 4.65],
        span: [6.6, 7.4],
        width: [0.3, 0.5],
        foot: [0.3, 0.9],
        lengths: &[(6, 3.6)],
        off: 0.25,
        standard: "Toshiba MFSOP6",
        metal: &[],
    },
    // Toshiba's SO4 and SO16.
    Family {
        names: &["SOIC"],
        more: "",
        across: "4.55",
        pitch: 1.27,
        body: [4.4, 4.8],
        span: [6.6, 7.4],
        width: [0.28, 0.48],
        foot: [0.3, 0.9],
        lengths: &[(4, 2.6), (16, 10.3)],
        off: 0.25,
        standard: "Toshiba SO4 and SO16",
        metal: &[],
    },
    // Renesas has 7.5 to 8.0 mm from tip to tip, ROHM 7.8 mm.
    Family {
        names: &["SO"],
        more: "",
        across: "5.3",
        pitch: 1.27,
        body: [5.0, 5.6],
        span: [7.4, 8.2],
        width: [0.35, 0.51],
        foot: [0.5, 1.05],
        lengths: &[(14, 10.2), (16, 10.2), (20, 12.6), (24, 15.0)],
        off: 0.3,
        standard: "JEITA P-SOP14-5.5x10.06-1.27",
        metal: &[],
    },
    // The same for memories and older logic.
    Family {
        names: &["SOIC"],
        more: "",
        across: "5.3",
        pitch: 1.27,
        body: [5.13, 5.4],
        span: [7.4, 8.26],
        width: [0.35, 0.51],
        foot: [0.5, 1.05],
        lengths: &[(8, 5.3), (8, 6.2)],
        off: 0.3,
        standard: "JEITA P-SOP8-5.3",
        metal: &[],
    },
    // Another name for a wide SOIC.
    Family {
        names: &["SOP"],
        more: "",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(20, 12.8), (24, 15.4)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    // MS-013 AF, and long bodies with fewer leads (isolators).
    Family {
        names: &["SOIC"],
        more: "W",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(14, 9.0), (16, 12.8), (20, 15.4)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    // Memories. The leads are at the short sides.
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "11.8",
        pitch: 0.5,
        body: [11.7, 11.9],
        span: [13.2, 13.6],
        width: [0.16, 0.27],
        foot: [0.3, 0.7],
        lengths: &[(32, 8.0)],
        off: 0.1,
        standard: "ISSI IS61C1024AL",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "8",
        pitch: 0.65,
        body: [7.9, 8.1],
        span: [9.8, 10.2],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(28, 9.7), (32, 11.0), (36, 12.5), (40, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "8",
        pitch: 0.5,
        body: [7.9, 8.1],
        span: [9.8, 10.2],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(36, 9.7), (40, 11.0), (48, 12.5), (56, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "8",
        pitch: 0.4,
        body: [7.9, 8.1],
        span: [9.8, 10.2],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(48, 9.7), (52, 11.0), (56, 12.5), (60, 12.5), (64, 14.0), (68, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.4,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(56, 11.3)],
        off: 0.1,
        standard: "MO-194",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.4,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(100, 20.8)],
        off: 0.1,
        standard: "MO-194",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "5.3",
        pitch: 0.65,
        body: [5.0, 5.6],
        span: [7.4, 8.2],
        width: [0.22, 0.38],
        foot: [0.55, 0.95],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-150",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(20, 6.5)],
        off: 0.1,
        standard: "MO-152",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
    Family {
        names: &["VSSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
];

/// The same chips where the lacquer covers the edge of the metal: name, the family it is of, leads, size of the
/// metal and of the opening in the lacquer. Copper reaches further than the chip's own metal, for its heat.
type Masked = (&'static str, Key, u32, [f64; 2], [f64; 2]);
/// Kind, width as names tell it, and pitch.
type Key = (&'static str, &'static str, f64);

const MASKED: [Masked; 26] = [
    (
        "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask2.46x2.31mm",
        ("TSSOP", "4.4", 0.65),
        16,
        [3.4, 5.0],
        [2.46, 2.31],
    ),
    (
        "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask2.66x2.46mm",
        ("TSSOP", "4.4", 0.65),
        16,
        [3.4, 5.0],
        [2.66, 2.46],
    ),
    (
        "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask2.78x3.37mm",
        ("TSSOP", "4.4", 0.65),
        16,
        [3.4, 5.0],
        [2.78, 3.37],
    ),
    (
        "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask3x3mm",
        ("TSSOP", "4.4", 0.65),
        16,
        [3.4, 5.0],
        [3.0, 3.0],
    ),
    (
        "HTSSOP-20-1EP_4.4x6.5mm_P0.65mm_EP3.4x6.5mm_Mask2.4x3.7mm",
        ("TSSOP", "4.4", 0.65),
        20,
        [3.4, 6.5],
        [2.4, 3.7],
    ),
    (
        "HTSSOP-20-1EP_4.4x6.5mm_P0.65mm_EP3.4x6.5mm_Mask2.75x3.43mm",
        ("TSSOP", "4.4", 0.65),
        20,
        [3.4, 6.5],
        [2.75, 3.43],
    ),
    (
        "HTSSOP-20-1EP_4.4x6.5mm_P0.65mm_EP3.4x6.5mm_Mask2.96x2.96mm",
        ("TSSOP", "4.4", 0.65),
        20,
        [3.4, 6.5],
        [2.96, 2.96],
    ),
    (
        "HTSSOP-24-1EP_4.4x7.8mm_P0.65mm_EP3.4x7.8mm_Mask2.44x3.42mm",
        ("TSSOP", "4.4", 0.65),
        24,
        [3.4, 7.8],
        [2.44, 3.42],
    ),
    (
        "HTSSOP-24-1EP_4.4x7.8mm_P0.65mm_EP3.4x7.8mm_Mask2.4x2.98mm",
        ("TSSOP", "4.4", 0.65),
        24,
        [3.4, 7.8],
        [2.4, 2.98],
    ),
    (
        "HTSSOP-24-1EP_4.4x7.8mm_P0.65mm_EP3.4x7.8mm_Mask2.4x4.68mm",
        ("TSSOP", "4.4", 0.65),
        24,
        [3.4, 7.8],
        [2.4, 4.68],
    ),
    (
        "HTSSOP-32-1EP_6.1x11mm_P0.65mm_EP5.2x11mm_Mask4.11x4.36mm",
        ("TSSOP", "6.1", 0.65),
        32,
        [5.2, 11.0],
        [4.11, 4.36],
    ),
    (
        "HTSSOP-38-1EP_6.1x12.5mm_P0.65mm_EP5.2x12.5mm_Mask3.39x6.35mm",
        ("TSSOP", "6.1", 0.65),
        38,
        [5.2, 12.5],
        [3.39, 6.35],
    ),
    (
        "HTSSOP-44-1EP_6.1x14mm_P0.635mm_EP5.2x14mm_Mask4.31x8.26mm",
        ("TSSOP", "6.1", 0.635),
        44,
        [5.2, 14.0],
        [4.31, 8.26],
    ),
    (
        "MSOP-10-1EP_3x3mm_P0.5mm_EP2.2x3.1mm_Mask1.83x1.89mm",
        ("MSOP", "3", 0.5),
        10,
        [2.2, 3.1],
        [1.83, 1.89],
    ),
    (
        "MSOP-8-1EP_3x3mm_P0.65mm_EP2.5x3mm_Mask1.73x2.36mm",
        ("MSOP", "3", 0.65),
        8,
        [2.5, 3.0],
        [1.73, 2.36],
    ),
    (
        "SO-20-1EP_7.52x12.825mm_P1.27mm_EP6.045x12.09mm_Mask3.56x4.47mm",
        ("SOIC", "7.5", 1.27),
        20,
        [6.045, 12.09],
        [3.56, 4.47],
    ),
    (
        "SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.95x4.9mm_Mask2.34x2.34mm",
        ("SOIC", "3.9", 1.27),
        8,
        [2.95, 4.9],
        [2.34, 2.34],
    ),
    (
        "SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.95x4.9mm_Mask2.71x3.4mm",
        ("SOIC", "3.9", 1.27),
        8,
        [2.95, 4.9],
        [2.71, 3.4],
    ),
    (
        "TSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP3.4x9.7mm_Mask3.1x4.05mm",
        ("TSSOP", "4.4", 0.65),
        28,
        [3.4, 9.7],
        [3.1, 4.05],
    ),
    (
        "Texas_DGN0008B_VSSOP-8-1EP_3x3mm_P0.65mm_EP2x3mm_Mask1.88x1.98mm",
        ("MSOP", "3", 0.65),
        8,
        [2.0, 3.0],
        [1.88, 1.98],
    ),
    (
        "Texas_DGN0008D_VSSOP-8-1EP_3x3mm_P0.65mm_EP2x2.94mm_Mask1.57x1.89mm",
        ("MSOP", "3", 0.65),
        8,
        [2.0, 2.94],
        [1.57, 1.89],
    ),
    (
        "Texas_DGN0008G_VSSOP-8-1EP_3x3mm_P0.65mm_EP2x2.94mm_Mask1.846x2.15mm",
        ("MSOP", "3", 0.65),
        8,
        [2.0, 2.94],
        [1.846, 2.15],
    ),
    (
        "Texas_HTSSOP-14-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask2.94x3.34mm",
        ("TSSOP", "4.4", 0.65),
        14,
        [3.4, 5.0],
        [2.94, 3.34],
    ),
    (
        "Texas_HTSSOP-14-1EP_4.4x5mm_P0.65mm_EP3.4x5mm_Mask3.155x3.255mm",
        ("TSSOP", "4.4", 0.65),
        14,
        [3.4, 5.0],
        [3.155, 3.255],
    ),
    (
        "Texas_PWP0028V_TSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP3.4x9.7mm_Mask2.94x5.62mm",
        ("TSSOP", "4.4", 0.65),
        28,
        [3.4, 9.7],
        [2.94, 5.62],
    ),
    (
        "Texas_R-PDSO-G8_EP2.95x4.9mm_Mask2.4x3.1mm",
        ("SOIC", "3.9", 1.27),
        8,
        [2.95, 4.9],
        [2.4, 3.1],
    ),
];

/// Chips with a name of their own: the family, places for leads, metal below, and the leads that are not there.
type Named = (&'static str, Key, u32, Option<[f64; 2]>, &'static [u32]);

const NAMED: [Named; 19] = [
    ("TSOP-II-32_21.0x10.2mm_P1.27mm", ("TSOP-II", "10.16", 1.27), 32, None, &[]),
    ("TSOP-II-40-44_10.16x18.37mm_P0.8mm", ("TSOP-II", "10.16", 0.8), 44, None, &[11, 12, 33, 34]),
    ("SOIC-4_4.55x3.7mm_P2.54mm", ("SOIC", "4.55", 1.27), 6, None, &[2, 5]),
    ("SOIC-5-6_4.4x3.6mm_P1.27mm", ("SO", "4.4", 1.27), 6, None, &[2]),
    ("SOP-16_4.55x10.3mm_P1.27mm", ("SOIC", "4.55", 1.27), 16, None, &[]),
    ("MSOP-12_3x4.039mm_P0.65mm", ("MSOP", "3", 0.65), 12, None, &[]),
    (
        "MSOP-12-1EP_3x4.039mm_P0.65mm_EP1.651x2.845mm",
        ("MSOP", "3", 0.65),
        12,
        Some([1.651, 2.845]),
        &[],
    ),
    ("MSOP-16_3x4.039mm_P0.5mm", ("MSOP", "3", 0.5), 16, None, &[]),
    (
        "MSOP-16-1EP_3x4.039mm_P0.5mm_EP1.651x2.845mm",
        ("MSOP", "3", 0.5),
        16,
        Some([1.651, 2.845]),
        &[],
    ),
    ("Texas_DGS0020A_TSSOP-20_3x5.1mm_P0.5mm", ("MSOP", "3", 0.5), 20, None, &[]),
    ("Texas_S-PDSO-G8_3x3mm_P0.65mm", ("MSOP", "3", 0.65), 8, None, &[]),
    ("Texas_PW0020A_TSSOP-20_4.4x6.5mm_P0.65mm", ("TSSOP", "4.4", 0.65), 20, None, &[]),
    ("HTSSOP-44_6.1x14mm_P0.635mm_TopEP4.14x7.01mm", ("TSSOP", "6.1", 0.635), 44, None, &[]),
    (
        "Texas_DAD0032A_HTSSOP-32_6.1x11mm_P0.65mm_TopEP3.71x3.81mm",
        ("TSSOP", "6.1", 0.65),
        32,
        None,
        &[],
    ),
    ("SOIC-14-16_3.9x9.9mm_P1.27mm", ("SOIC", "3.9", 1.27), 16, None, &[2, 13]),
    ("SOIC-8-N7_3.9x4.9mm_P1.27mm", ("SOIC", "3.9", 1.27), 8, None, &[7]),
    ("SOIC-16W-12_7.5x10.3mm_P1.27mm", ("SOIC", "7.5", 1.27), 16, None, &[4, 5, 12, 13]),
    ("SO-20_12.8x7.5mm_P1.27mm", ("SOIC", "7.5", 1.27), 20, None, &[]),
    (
        "Linear_HTSSOP-31-38-1EP_4.4x9.7mm_P0.5mm_EP2.74x4.75mm",
        ("TSSOP", "4.4", 0.5),
        38,
        Some([2.74, 4.75]),
        &[23, 25, 27, 29, 31, 33, 35],
    ),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for family in &FAMILIES {
        for &(leads, long) in family.lengths {
            for name in family.names {
                if family.metal.is_empty() {
                    out.extend(family.files(name, leads, long, None));
                }
                for (_, metal) in family.metal.iter().filter(|(n, _)| *n == leads) {
                    out.extend(family.files(name, leads, long, Some(*metal)));
                }
            }
        }
    }
    for &(name, (kind, across, pitch), leads, metal, open) in &MASKED {
        let (family, long) = family_of((kind, across, pitch), leads);
        for (made, text) in family.files(kind, leads, long, Some(open)) {
            // The one with vias has its own ending.
            let ending = if made.ends_with("_ThermalVias") { "_ThermalVias" } else { "" };
            let full = format!("{name}{ending}");
            let text = widened(&text, leads + 1, metal, open);
            let [is, below] =
                [open, metal].map(|m| format!("metal of {} x {} mm below", m[0], m[1]));
            let below = format!("{below}, free of lacquer on {} x {} mm", open[0], open[1]);
            out.push((full.clone(), titled(&text, &made, &full).replacen(&is, &below, 1)));
        }
    }
    for &(name, key, leads, metal, missing) in &NAMED {
        let (family, long) = family_of(key, leads);
        for (made, text) in family.files(key.0, leads, long, metal) {
            let ending = if made.ends_with("_ThermalVias") { "_ThermalVias" } else { "" };
            let full = format!("{name}{ending}");
            let mut text = titled(&without(&text, missing), &made, &full);
            if !missing.is_empty() {
                let [all, there] =
                    [leads, leads - missing.len() as u32].map(|n| format!(", {n} leads"));
                text = text.replacen(&all, &format!("{there} in {leads} places"), 1);
            }
            out.push((full, text));
        }
    }
    out
}

/// With another name, which stands at the top and as the value.
fn titled(text: &str, from: &str, to: &str) -> String {
    text.replace(&format!("\"{from}\""), &format!("\"{to}\""))
}

/// Copper below the chip that reaches under the lacquer, and an opening in that.
pub(crate) fn widened(text: &str, number: u32, metal: [f64; 2], open: [f64; 2]) -> String {
    let start = format!("(pad \"{number}\" smd rect");
    let mut parts = text.split(&start);
    let mut out = parts.next().unwrap_or_default().to_owned();
    let size = |m: [f64; 2]| format!("(size {} {})", crate::draw::mm(m[0]), crate::draw::mm(m[1]));
    for pad in parts {
        let both = "\"F.Cu\" \"F.Mask\"";
        // The copper at the back stays as it is.
        let at_front = pad.find(both).is_some_and(|at| !pad[..at].contains("(pad "));
        if at_front {
            out.push_str(&format!(
                "(pad \"\" smd rect (at 0 0) {} (layers \"F.Mask\"))\n",
                size(open)
            ));
            let pad = pad.replacen(&size(open), &size(metal), 1).replacen(both, "\"F.Cu\"", 1);
            out.push_str(&start);
            out.push_str(&pad);
        } else {
            out.push_str(&start);
            out.push_str(pad);
        }
    }
    out
}

/// Families that no other name leads to than those in the two lists above.
const HIDDEN: [Family; 5] = [
    Family {
        names: &["TSOP-II"],
        more: "",
        across: "10.16",
        pitch: 1.27,
        body: [10.06, 10.26],
        span: [11.56, 11.96],
        width: [0.35, 0.5],
        foot: [0.4, 0.6],
        lengths: &[(32, 20.95)],
        off: 0.1,
        standard: "Renesas PTSB0032DE",
        metal: &[],
    },
    Family {
        names: &["SOIC"],
        more: "",
        across: "4.55",
        pitch: 1.27,
        body: [4.4, 4.8],
        span: [6.6, 7.4],
        width: [0.28, 0.48],
        foot: [0.3, 0.9],
        lengths: &[(6, 3.7)],
        off: 0.25,
        standard: "Toshiba SO6",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.635,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(44, 14.0)],
        off: 0.1,
        standard: "Texas Instruments DDW",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(12, 4.039)],
        off: 0.1,
        standard: "Linear MS12",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(16, 4.039), (20, 5.1)],
        off: 0.1,
        standard: "Linear MS16",
        metal: &[],
    },
];

/// The family of that kind, width and pitch with so many leads, and how long the body then is.
fn family_of((kind, across, pitch): Key, leads: u32) -> (&'static Family, f64) {
    let all = FAMILIES.iter().chain(&HIDDEN).filter(|f| {
        f.names.contains(&kind) && (f.across, f.pitch) == (across, pitch) && f.metal.is_empty()
    });
    all.flat_map(|f| f.lengths.iter().map(move |l| (f, l)))
        .find_map(|(f, l)| (l.0 == leads).then_some((f, l.1)))
        .unwrap_or_else(|| panic!("no {kind}-{leads} is {across} wide with a pitch of {pitch}"))
}

/// Without the pads of these leads, which the chip does not have.
fn without(text: &str, leads: &[u32]) -> String {
    let mut text = text.to_owned();
    for lead in leads {
        let start = text.find(&format!("(pad \"{lead}\"")).expect("each lead has a pad");
        let end = start + crate::vias::length(&text[start..]);
        let end = end + text[end..].len() - text[end..].trim_start().len();
        text.replace_range(start..end, "");
    }
    text
}

impl Family {
    /// One, or two if vias can stand in the metal.
    fn files(
        &self,
        first: &str,
        leads: u32,
        long: f64,
        metal: Option<[f64; 2]>,
    ) -> Vec<(String, String)> {
        // Names have one digit after the point and are rounded up, but for SO-14.
        let told = if ["SO", "TSOP-II"].contains(&first) || long == 4.039 {
            long
        } else {
            (long * 10.0 - 1e-6).ceil() / 10.0
        };
        // The one of memories is named the other way round.
        let size_of = match (first, leads) {
            ("TSOP-II", 32) => "_21.0x10.2mm_P1.27mm".to_owned(),
            ("TSOP-II", 54) => format!("_{told}x{}mm_P{}mm", self.across, self.pitch),
            _ => format!("_{}x{told}mm_P{}mm", self.across, self.pitch),
        };
        let name = match metal {
            Some([x, y]) => format!("{first}-{leads}{}-1EP{size_of}_EP{x}x{y}mm", self.more),
            None => format!("{first}-{leads}{}{size_of}", self.more),
        };
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let package = Package::GullWing {
            name: first.to_owned(),
            body: [size(self.body), Size::within(long, self.off)],
            span: [size(self.span), Size::default()],
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: self.pitch,
            pins: Pins { rows: leads / 2, ..Pins::default() },
            middle: metal.map(|m| m.map(Size::exact)),
            is_flat: false,
            first: None,
        };
        let made = package.footprint(Density::Nominal).expect("the sizes above are those of chips");
        let below = metal.map_or(String::new(), |[x, y]| format!(", metal of {x} x {y} mm below"));
        let about = format!(
            "{first}, {leads} leads, {} x {long} mm, pitch {} mm{below}, {}{}, pads by IPC-7351B",
            self.across,
            self.pitch,
            if self.standard.starts_with('M') { "JEDEC " } else { "" },
            self.standard
        );
        // A QSOP is an SSOP of the same size, and only that one always has a body. Metal below does not
        // show, so those chips look like the ones without it.
        let family = match first {
            "QSOP" => "SSOP",
            "HTSSOP" | "ETSSOP" => "TSSOP",
            "HVSSOP" => "MSOP",
            "HSOP" | "HTSOP" => "SOIC",
            other => other,
        };
        let body = format!("{family}-{leads}{}{size_of}", self.more);
        // There is no 3D file for these, so the program draws a body by their size.
        let lacks = self.pitch == 0.4 && leads <= 20
            || self.pitch == 0.635 && leads == 44
            || self.standard == "MO-194"
            || (first, self.across, leads) == ("SSOP", "5.3", 8)
            || (first, leads) == ("MSOP", 20)
            || (first, self.across) == ("SO", "5.3")
            || (first, self.across) == ("SOP", "7.5")
            || (first, leads) == ("SSOP", 4)
            || (first, self.across) == ("SOIC", "4.55") && leads != 16
            || (first, long) == ("SO", 3.9);
        let model = match lacks {
            true => String::new(),
            false => format!(
                "(model \"${{KICAD10_3DMODEL_DIR}}/Package_SO.3dshapes/{body}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            ),
        };
        let text = narrow(&made.text, leads, ((self.pitch - 0.2) * 20.0 + 1e-6).floor() / 20.0);
        let write = |text: &str, name: String, about: &str| {
            let text = renamed(text, [&made.name, &name], [&made.description, about], &model);
            (name, text)
        };
        let mut out = vec![write(&text, name.clone(), &about)];
        if let Some(text) = metal.and_then(|m| crate::vias::with(&text, leads + 1, m)) {
            out.push(write(&text, name + "_ThermalVias", &format!("{about}, vias for its heat")));
        }
        out
    }
}

/// Pads of leads no wider than this, so that at least 0.2 mm stays free between them.
fn narrow(text: &str, leads: u32, most: f64) -> String {
    let mut parts = text.split("(pad ");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for pad in parts {
        out.push_str("(pad ");
        let number = pad.split('"').nth(1).and_then(|n| n.parse().ok());
        if !number.is_some_and(|n: u32| n <= leads) {
            // The metal below, and its openings for paste.
            out.push_str(pad);
            continue;
        }
        let size = pad.find("(size ").expect("each pad has a size") + 6;
        let end = size + pad[size..].find(')').expect("it is closed");
        let (long, wide) = pad[size..end].split_once(' ').expect("two numbers");
        let wide = wide.parse::<f64>().expect("a number").min(most);
        out.push_str(&format!("{}{long} {}{}", &pad[..size], crate::draw::mm(wide), &pad[end..]));
    }
    out
}
