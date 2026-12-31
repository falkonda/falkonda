//! Chips with balls of solder below them.
//!
//! The name tells the body, the grid and the pitch. Balls by NXP's AN10778 for each pitch, pads for these
//! by IPC-7351 (the ball melts into a round pad that is about a fifth smaller, the mask stays away from
//! it). NXP and AMD (UG1099, and Xilinx' table for wire bonded ones) come to the same within 0.05 mm.

use crate::draw::{Page, Point, ROOM, mm};
use std::fmt::Write;

/// Balls on the whole grid.
const FULL: [&str; 63] = [
    "BGA-100_11.0x11.0mm_Layout10x10_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-1156_35.0x35.0mm_Layout34x34_P1.0mm",
    "BGA-121_9.0x9.0mm_Layout11x11_P0.8mm_Ball0.4mm_Pad0.35mm_NSMD",
    "BGA-144_13.0x13.0mm_Layout12x12_P1.0mm",
    "BGA-169_11.0x11.0mm_Layout13x13_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-196_15x15mm_Layout14x14_P1.0mm",
    "BGA-256_14.0x14.0mm_Layout16x16_P0.8mm_Ball0.45mm_Pad0.32mm_NSMD",
    "BGA-256_17.0x17.0mm_Layout16x16_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15.0x15.0mm_Layout18x18_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15x15mm_Layout18x18_P0.8mm",
    "BGA-324_19.0x19.0mm_Layout18x18_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-400_21.0x21.0mm_Layout20x20_P1.0mm",
    "BGA-484_23.0x23.0mm_Layout22x22_P1.0mm",
    "BGA-48_8.0x9.0mm_Layout6x8_P0.8mm",
    "BGA-529_19x19mm_Layout23x23_P0.8mm",
    "BGA-625_21.0x21.0mm_Layout25x25_P0.8mm",
    "BGA-676_27.0x27.0mm_Layout26x26_P1.0mm_Ball0.6mm_Pad0.5mm_NSMD",
    "BGA-16_1.92x1.92mm_Layout4x4_P0.5mm",
    "BGA-9_1.6x1.6mm_Layout3x3_P0.5mm",
    "BGA-36_3.396x3.466mm_Layout6x6_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-81_4.496x4.377mm_Layout9x9_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-90_8.0x13.0mm_Layout2x3x15_P0.8mm",
    "BGA-96_9.0x13.0mm_Layout2x3x16_P0.8mm",
    "FBGA-78_7.5x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_7.5x10.6mm_Layout9x13_P0.8mm",
    "FBGA-78_7.5x11mm_Layout2x3x13_P0.8mm",
    "FBGA-78_8x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_9x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_9x10.6mm_Layout9x13_P0.8mm",
    "FBGA-96_7.5x13.5mm_Layout9x16_P0.8mm",
    "FBGA-96_7.5x13mm_Layout9x16_P0.8mm",
    "FBGA-96_8x13mm_Layout9x16_P0.8mm",
    "FBGA-96_8x14mm_Layout9x16_P0.8mm",
    "FBGA-96_9x13mm_Layout9x16_P0.8mm",
    "FBGA-96_9x14mm_Layout9x16_P0.8mm",
    "LFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "LFBGA-289_14x14mm_Layout17x17_P0.8mm",
    "LFBGA-400_16x16mm_Layout20x20_P0.8mm",
    "LFBGA-484_18x18mm_Layout22x22_P0.8mm",
    "TFBGA-100_5.5x5.5mm_Layout10x10_P0.5mm",
    "TFBGA-100_8x8mm_Layout10x10_P0.8mm",
    "TFBGA-100_9.0x9.0mm_Layout10x10_P0.8mm",
    "TFBGA-121_10x10mm_Layout11x11_P0.8mm",
    "TFBGA-169_9x9mm_Layout13x13_P0.65mm",
    "TFBGA-225_10x10mm_Layout15x15_P0.65mm",
    "TFBGA-256_13x13mm_Layout16x16_P0.8mm",
    "TFBGA-289_9x9mm_Layout17x17_P0.5mm",
    "TFBGA-324_12x12mm_Layout18x18_P0.65mm",
    "TFBGA-361_13x13mm_Layout19x19_P0.65mm",
    "TFBGA-49_3x3mm_Layout7x7_P0.4mm",
    "TFBGA-576_16x16mm_Layout24x24_P0.65mm",
    "TFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "TFBGA-81_5x5mm_Layout9x9_P0.5mm",
    "UCBGA-36_2.5x2.5mm_Layout6x6_P0.4mm",
    "UCBGA-49_3x3mm_Layout7x7_P0.4mm",
    "UCBGA-81_4x4mm_Layout9x9_P0.4mm",
    "UFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "UFBGA-144_7x7mm_Layout12x12_P0.5mm",
    "UFBGA-169_7x7mm_Layout13x13_P0.5mm",
    "UFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "VFBGA-100_7.0x7.0mm_Layout10x10_P0.65mm",
    "VFBGA-49_5.0x5.0mm_Layout7x7_P0.65mm",
    "XBGA-121_10x10mm_Layout11x11_P0.8mm",
];

/// Smaller families of the same.
const MORE: [&str; 6] = [
    "XFBGA-121_8x8mm_Layout11x11_P0.65mm",
    "XFBGA-36_3.5x3.5mm_Layout6x6_P0.5mm",
    "XFBGA-64_5.0x5.0mm_Layout8x8_P0.5mm",
    "csBGA-64_5x5mm_Layout8x8_P0.5mm",
    "BGA-24_6x8mm_Layout5x5_P1.0mm",
    "BGA-24_8x8mm_Layout5x5_P1.0mm",
];

/// Those whose 3D body the program has. The others get one that is estimated.
const WITH_BODY: [&str; 27] = [
    "BGA-100_11.0x11.0mm_Layout10x10_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-1156_35.0x35.0mm_Layout34x34_P1.0mm",
    "BGA-144_13.0x13.0mm_Layout12x12_P1.0mm",
    "BGA-169_11.0x11.0mm_Layout13x13_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-16_1.92x1.92mm_Layout4x4_P0.5mm",
    "BGA-24_8x8mm_Layout5x5_P1.0mm",
    "BGA-256_14.0x14.0mm_Layout16x16_P0.8mm_Ball0.45mm_Pad0.32mm_NSMD",
    "BGA-256_17.0x17.0mm_Layout16x16_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15.0x15.0mm_Layout18x18_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_19.0x19.0mm_Layout18x18_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-400_21.0x21.0mm_Layout20x20_P1.0mm",
    "BGA-484_23.0x23.0mm_Layout22x22_P1.0mm",
    "BGA-48_8.0x9.0mm_Layout6x8_P0.8mm",
    "BGA-625_21.0x21.0mm_Layout25x25_P0.8mm",
    "BGA-81_4.496x4.377mm_Layout9x9_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-90_8.0x13.0mm_Layout2x3x15_P0.8mm",
    "BGA-96_9.0x13.0mm_Layout2x3x16_P0.8mm",
    "BGA-9_1.6x1.6mm_Layout3x3_P0.5mm",
    "FBGA-78_7.5x11mm_Layout2x3x13_P0.8mm",
    "LFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "TFBGA-100_8x8mm_Layout10x10_P0.8mm",
    "TFBGA-100_9.0x9.0mm_Layout10x10_P0.8mm",
    "TFBGA-121_10x10mm_Layout11x11_P0.8mm",
    "TFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "UCBGA-36_2.5x2.5mm_Layout6x6_P0.4mm",
    "UCBGA-49_3x3mm_Layout7x7_P0.4mm",
    "csBGA-64_5x5mm_Layout8x8_P0.5mm",
];

pub(crate) fn all() -> Vec<(String, String)> {
    FULL.iter().chain(&MORE).map(|name| ((*name).to_owned(), Grid::read(name).file())).collect()
}

/// JEDEC names rows by letters, without those that look like others: A to Y, then AA.
fn row(i: usize) -> String {
    const LETTERS: &[u8; 20] = b"ABCDEFGHJKLMNPRTUVWY";
    let last = char::from(LETTERS[i % 20]);
    match i / 20 {
        0 => last.to_string(),
        n => format!("{}{last}", char::from(LETTERS[n - 1])),
    }
}

struct Grid {
    name: &'static str,
    balls: usize,
    body: [f64; 2],
    /// Numbers of the columns that have balls, and how many rows.
    columns: Vec<usize>,
    rows: usize,
    pitch: f64,
    ball: f64,
    pad: f64,
}

impl Grid {
    fn read(name: &'static str) -> Grid {
        let mut parts = name.split('_');
        let part = parts.next().expect("the kind and the count");
        let balls = part.split_once('-').expect("a count").1.parse().expect("a number");
        let size = parts.next().and_then(|p| p.strip_suffix("mm")).expect("the body");
        let (x, y) = size.split_once('x').expect("two sides");
        let body = [x, y].map(|v| v.parse().expect("a number"));
        let layout = parts.next().and_then(|p| p.strip_prefix("Layout")).expect("the grid");
        let (across, rows) = layout.rsplit_once('x').expect("columns and rows");
        // Memories (JEDEC JESD79): the three columns in the middle are empty.
        let columns = if across == "2x3" || (across == "9" && part.starts_with("FBGA")) {
            vec![1, 2, 3, 7, 8, 9]
        } else {
            (1..=across.parse().expect("a number")).collect()
        };
        let mut value = |before: &str| -> Option<f64> {
            let text = parts.next()?.strip_prefix(before)?.strip_suffix("mm")?;
            Some(text.parse().expect("a number"))
        };
        let pitch = value("P").expect("the pitch");
        let (ball, pad) = match (value("Ball"), value("Pad")) {
            (Some(ball), Some(pad)) => (ball, pad),
            // Flash memories in this grid have smaller balls than others of the pitch.
            _ if balls == 24 => (0.4, 0.3),
            _ => match (pitch * 100.0).round() as u32 {
                100 => (0.5, 0.4),
                80 => (0.45, 0.35),
                65 => (0.4, 0.3),
                50 => (0.3, 0.25),
                40 => (0.25, 0.2),
                _ => unreachable!("no ball is known for {name}"),
            },
        };
        Grid { name, balls, body, columns, rows: rows.parse().expect("a number"), pitch, ball, pad }
    }

    /// Name and place of each ball, seen from above with A1 at the left and the top.
    fn places(&self) -> Vec<(String, Point)> {
        let middle = (self.columns[self.columns.len() - 1] + 1) as f64 / 2.0;
        let mut out = Vec::new();
        for i in 0..self.rows {
            let y = (i as f64 - (self.rows - 1) as f64 / 2.0) * self.pitch;
            for &column in &self.columns {
                // Flash memories lack the ball in the corner.
                if self.balls == 24 && i == 0 && column == 1 {
                    continue;
                }
                let x = (column as f64 - middle) * self.pitch;
                out.push((format!("{}{column}", row(i)), (x, y)));
            }
        }
        assert_eq!(out.len(), self.balls, "{}", self.name);
        out
    }

    fn file(&self) -> String {
        let &Grid { name, balls, body, pitch, ball, pad, .. } = self;
        let [x, y] = body.map(|v| v / 2.0);
        let about = format!(
            "Chip with {balls} balls of {} mm below it, pitch {} mm, body {} x {} mm, pads of {} mm by IPC-7351",
            mm(ball),
            mm(pitch),
            mm(body[0]),
            mm(body[1]),
            mm(pad)
        );
        // Room for the tool that takes it off again: 1 mm, as IPC-7352 wants for balls.
        let [far, high] = [x + 1.0, y + 1.0];
        let text = (x.min(y) / 3.0).clamp(0.25, 1.0);
        let mut page = Page::flat(name, &about, "BGA", text, [-high, high]);
        page.shape(&[(-far, -high), (far, -high), (far, high), (-far, high)], 0.05, "F.CrtYd");
        let cut = (x.min(y) / 2.0).min(1.0);
        page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
        let [x, y] = [x + 0.11, y + 0.11];
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.12, "F.SilkS");
        let places = self.places();
        // A mark beside row A, to be seen when the chip is on the board.
        let (tip, first) = (-x - 0.06 - ROOM / 2.0, -pitch * (self.rows - 1) as f64 / 2.0);
        page.fill(&[(tip, first), (tip - 0.4, first - 0.25), (tip - 0.4, first + 0.25)], "F.SilkS");
        let mut out = String::new();
        for (number, (x, y)) in places {
            let _ = write!(
                out,
                "(pad \"{number}\" smd circle (at {} {}) (size {pad} {pad}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))",
                mm(x),
                mm(y),
            );
        }
        if WITH_BODY.contains(&name) {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/Package_BGA.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&out);
        page.write()
    }
}

#[test]
fn rows_are_named_as_jedec_does() {
    let names: Vec<_> = [0, 7, 8, 13, 14, 19, 20, 33].map(row).into();
    assert_eq!(names, ["A", "H", "J", "P", "R", "Y", "AA", "AP"]);
}
