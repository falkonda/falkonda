//! Resettable fuses with wires: Bourns MF-RG and MF-RHT, Bel 0ZRE, by the tables in the sheets. The wires are
//! at both sides of the disc, so the second one is not in line with the first: 1.2 mm, and 1.4 mm where the
//! disc is thicker, by the sheets of Littelfuse RGEF and RHEF, which have the same discs; Bel's has it itself.

use crate::draw::mm;
use crate::plug::{Pad, Plug};

struct Disc {
    /// Of the name, after `Fuse_`.
    name: String,
    about: String,
    /// Along the wires and across them, and its height.
    size: [f64; 3],
    /// From the first wire to the second.
    step: (f64, f64),
    wire: f64,
}

/// What it carries for ever in hundredths of an ampere, width, height, wire.
type Row = (u32, f64, f64, f64);

/// Sheet of the MF-RG.
const STRONG: [Row; 10] = [
    (300, 7.1, 11.0, 0.81),
    (400, 9.9, 12.8, 0.81),
    (500, 10.4, 14.3, 0.81),
    (600, 10.7, 17.1, 0.81),
    (650, 11.2, 19.7, 0.81),
    (700, 11.2, 19.7, 0.81),
    (800, 12.7, 20.9, 0.81),
    (900, 14.0, 21.7, 0.81),
    (1000, 16.5, 21.7, 0.81),
    (1100, 17.5, 26.0, 0.81),
];
/// Sheet of the MF-RHT, revision L of October 2017.
const HOT: [Row; 18] = [
    (50, 7.4, 12.7, 0.51),
    (70, 6.86, 10.8, 0.51),
    (100, 9.7, 13.6, 0.81),
    (200, 9.4, 14.0, 0.51),
    (300, 8.8, 13.8, 0.81),
    (400, 10.0, 15.0, 0.81),
    (450, 10.4, 15.6, 0.81),
    (500, 11.2, 18.9, 0.81),
    (550, 11.2, 18.9, 0.81),
    (600, 11.2, 21.0, 0.81),
    (650, 12.7, 22.2, 0.81),
    (700, 14.0, 21.9, 0.81),
    (750, 14.0, 23.5, 0.81),
    (800, 16.5, 22.5, 0.81),
    (900, 16.5, 25.7, 0.81),
    (1000, 17.5, 26.7, 0.81),
    (1100, 21.0, 26.1, 0.81),
    (1300, 23.5, 28.7, 1.0),
];
/// Bel 0ZRE for the mains: what it carries in hundredths of an ampere, size, pitch, step and wire. The sheet of
/// 2019 has no wire for the last five. The first ones have 24, 22 and 20 AWG by an older one, and from 0.75 A on
/// the hole is for up to 18 AWG.
const MAINS: [(u32, [f64; 3], f64, f64, f64); 13] = [
    (5, [8.3, 3.8, 10.7], 5.1, 1.6, 0.51),
    (8, [8.3, 3.8, 10.7], 5.1, 1.6, 0.51),
    (12, [8.3, 3.8, 10.7], 5.1, 1.6, 0.51),
    (16, [9.9, 3.8, 12.5], 5.1, 1.6, 0.51),
    (25, [9.6, 3.8, 17.4], 5.1, 1.8, 0.64),
    (33, [11.4, 3.8, 16.5], 5.1, 1.8, 0.64),
    (40, [11.5, 3.8, 19.5], 5.1, 1.8, 0.64),
    (55, [14.0, 4.1, 21.7], 5.1, 1.9, 0.81),
    (75, [11.5, 4.8, 23.4], 5.1, 1.9, 1.02),
    (100, [18.7, 5.1, 24.4], 10.2, 1.9, 1.02),
    (125, [21.2, 5.3, 27.4], 10.2, 1.9, 1.02),
    (150, [23.4, 5.3, 30.9], 10.2, 1.9, 1.02),
    (200, [24.9, 6.1, 33.8], 10.2, 1.9, 1.02),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut discs = Vec::new();
    for (kind, rows) in [("MF-RG", &STRONG[..]), ("MF-RHT", &HOT[..])] {
        for &(holds, wide, high, wire) in rows {
            let order = format!("{kind}{holds:03}");
            let pitch = if kind == "MF-RHT" && holds >= 1000 { 10.2 } else { 5.1 };
            let (thick, step) = if wire > 0.9 { (3.6, 1.4) } else { (3.0, 1.2) };
            let amperes = holds as f64 / 100.0;
            discs.push(Disc {
                about: format!("Bourns {order}, carries {} A", mm(amperes)),
                name: format!("Bourns_{order}"),
                size: [wide, thick, high],
                step: (pitch, step),
                wire,
            });
        }
    }
    for (holds, size, pitch, step, wire) in MAINS {
        let order = format!("0ZRE{holds:04}FF");
        let amperes = holds as f64 / 100.0;
        discs.push(Disc {
            about: format!("Bel {order}, carries {} A, for up to 240 V", mm(amperes)),
            name: format!("BelFuse_{order}_L{:.1}mm_W{:.1}mm", size[0], size[1]),
            size,
            step: (pitch, step),
            wire,
        });
    }
    discs.iter().map(Disc::file).collect()
}

impl Disc {
    fn file(&self) -> (String, String) {
        let [wide, thick, high] = self.size;
        let (x, y) = self.step;
        let hole = ((self.wire + 0.2) * 20.0).round() / 20.0;
        let pad = |number: u32, at| Pad {
            number: number.to_string(),
            at,
            size: (hole + 0.8, hole + 0.8),
            hole: Some(hole),
        };
        let (name, file) = Plug {
            library: "Fuse",
            name: format!("Fuse_{}", self.name),
            about: format!(
                "Resettable fuse with wires, {}, {} mm wide, {} mm thick and {} mm high at most",
                self.about,
                mm(wide),
                mm(thick),
                mm(high)
            ),
            tags: "PTC resettable fuse polyfuse",
            body: [((x - wide) / 2.0, (y - thick) / 2.0), ((x + wide) / 2.0, (y + thick) / 2.0)],
            pads: vec![pad(1, (0.0, 0.0)), pad(2, (x, y))],
            // Only Bel's have a body, with the series twice in its name.
            has_model: self.name.contains("0ZRE"),
            key: 0.0,
        }
        .file();
        (name, file.replace("3dshapes/Fuse_BelFuse_", "3dshapes/Fuse_BelFuse_0ZRE_"))
    }
}
