//! Holes for screws.
//!
//! How wide the hole of a screw is: ISO 273, the fine series (`3.2mm_M3`) and the medium one
//! (`3.4mm_M3`), which forgives more when a case is not exact. The copper reaches as far as the head
//! of the screw at its largest, or the washer:
//!
//! | | Source |
//! | --- | --- |
//! | Countersunk | DIN 965 |
//! | Cheese head | ISO 14580, the same as the cap heads of ISO 4762 |
//! | Button head | ISO 7380-1, which begins at M3. M2 and M2.5 are what is sold under that name |
//! | Washer | ISO 7089 |
//!
//! Each head was compared in two tables of different sellers. For the button head of M2.5 they say 4.5
//! and 4.7 mm: it is the larger one here, as both screws fit then.

use crate::draw::{Page, ROOM, mm};
use std::f64::consts::TAU;
use std::fmt::Write;

struct Screw {
    name: &'static str,
    /// Of the fine series and of the medium one.
    holes: [f64; 2],
    /// Diameters in the order of [`HEADS`]. 0 where there is none.
    heads: [f64; 4],
}

const HEADS: [(&str, &str); 4] = [
    ("DIN965", "countersunk head by DIN 965"),
    ("ISO7380", "button head by ISO 7380"),
    ("ISO14580", "cheese head by ISO 14580 or cap head by ISO 4762"),
    ("ISO7089", "washer by ISO 7089"),
];

const fn screw(name: &'static str, holes: [f64; 2], heads: [f64; 4]) -> Screw {
    Screw { name, holes, heads }
}

const SCREWS: [Screw; 9] = [
    screw("M1.6", [1.7, 1.8], [3.0, 0.0, 0.0, 4.0]),
    screw("M2", [2.2, 2.4], [3.8, 3.5, 3.8, 5.0]),
    screw("M2.5", [2.7, 2.9], [4.7, 4.7, 4.5, 6.0]),
    screw("M3", [3.2, 3.4], [5.6, 5.7, 5.5, 7.0]),
    screw("M4", [4.3, 4.5], [7.5, 7.6, 7.0, 9.0]),
    screw("M5", [5.3, 5.5], [9.2, 9.5, 8.5, 10.0]),
    screw("M6", [6.4, 6.6], [11.0, 10.5, 10.0, 12.0]),
    screw("M8", [8.4, 9.0], [14.5, 14.0, 13.0, 16.0]),
    screw("M10", [10.5, 11.0], [18.0, 17.5, 16.0, 20.0]),
];

/// Holes without a screw in their name.
const PLAIN: [f64; 13] = [2.0, 2.1, 2.5, 2.7, 3.0, 3.5, 3.7, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5];

/// The copper around the hole where the rest of it is on one side only.
const RING: f64 = 0.25;
/// Between a via and the edge of its copper, and between two holes, at the least.
const APART: f64 = 0.25;

#[derive(Clone, Copy, PartialEq)]
enum Copper {
    None,
    /// On all layers.
    All,
    Top,
    Both,
    /// On all layers, with small vias that carry current and hold the copper when the screw is tight.
    Vias,
}

const COPPERS: [(Copper, &str, &str); 5] = [
    (Copper::None, "", "without copper"),
    (Copper::All, "_Pad", "copper on all layers"),
    (Copper::Top, "_Pad_TopOnly", "copper at the top"),
    (Copper::Both, "_Pad_TopBottom", "copper at the top and at the bottom"),
    (Copper::Vias, "_Pad_Via", "copper on all layers and vias around the hole"),
];

struct Hole {
    /// Across, and how much longer than that a slot is.
    width: f64,
    more: f64,
    /// Of the head, and of the copper.
    outer: f64,
}

/// Drills are multiples of 0.1 mm. `None` if there is no room for them.
fn via(hole: &Hole) -> Option<f64> {
    let ring = (hole.outer - hole.width) / 2.0;
    let drill = ((ring / 4.0 * 10.0).round() / 10.0).clamp(0.3, 0.6);
    ((ring - drill) / 2.0 >= APART - 1e-9).then_some(drill)
}

impl Hole {
    fn file(&self, name: &str, about: &str, tags: &str, copper: Copper) -> Option<String> {
        let radius = self.outer / 2.0;
        let edge = radius + ROOM;
        let mut page = Page::new(name, about, tags, 0.0, [-edge, edge]);
        page.round(radius, self.more, "Cmts.User", 0.15);
        page.round(edge, self.more, "F.CrtYd", 0.05);
        let two = |v: f64| format!("{} {}", mm(v + self.more), mm(v));
        let (shape, drill) = match self.more {
            0.0 => ("circle", mm(self.width)),
            _ => ("oval", format!("oval {}", two(self.width))),
        };
        // Whole copper, as a screw should hold and lead well: no spokes.
        let end = "(remove_unused_layers no) (zone_connect 2))";
        let through = |outer: f64| {
            format!(
                "(pad \"1\" thru_hole {shape} (at 0 0) (size {}) (drill {drill}) \
                 (layers \"*.Cu\" \"*.Mask\") {end}",
                two(outer)
            )
        };
        let flat = |side: &str| {
            format!(
                "(pad \"1\" connect {shape} (at 0 0) (size {}) \
                 (layers \"{side}.Cu\" \"{side}.Mask\") (zone_connect 2))",
                two(self.outer)
            )
        };
        let small = self.width + 2.0 * RING;
        match copper {
            Copper::None => page.add(&format!(
                "(pad \"\" np_thru_hole {shape} (at 0 0) (size {}) (drill {drill}) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                two(self.width)
            )),
            Copper::All => page.add(&through(self.outer)),
            Copper::Top => page.add(&(through(small) + &flat("F"))),
            Copper::Both => page.add(&(through(small) + &flat("F") + &flat("B"))),
            Copper::Vias => {
                let drill = via(self)?;
                page.add(&through(self.outer));
                let mut all = String::new();
                for (x, y) in self.around((self.width + self.outer) / 4.0) {
                    let (x, y, size, drill) = (mm(x), mm(y), mm(drill + 0.3), mm(drill));
                    let _ = write!(
                        all,
                        "(pad \"1\" thru_hole circle (at {x} {y}) (size {size} {size}) \
                         (drill {drill}) (layers \"*.Cu\" \"*.Mask\") {end}"
                    );
                }
                page.add(&all);
            }
        }
        Some(page.write())
    }

    /// Places on a line around the hole, all as far apart: 8 at a round one, 12 at a slot.
    fn around(&self, radius: f64) -> Vec<(f64, f64)> {
        let count = if self.more == 0.0 { 8 } else { 12 };
        let whole = TAU * radius + 2.0 * self.more;
        let half = self.more / 2.0;
        let place = |i: u32| {
            let mut along = whole * i as f64 / count as f64;
            // From the right end on, by quarter circles and straight lines.
            let bend = TAU / 4.0 * radius;
            let parts = [(half, 0.0, bend), (-half, 1.0, 2.0 * bend), (half, 3.0, bend)];
            for (n, (x, quarter, length)) in parts.into_iter().enumerate() {
                if along <= length {
                    let angle = quarter * TAU / 4.0 + along / radius;
                    return (x + radius * angle.cos(), radius * angle.sin());
                }
                along -= length;
                if n < 2 && along < self.more {
                    let side = if n == 0 { 1.0 } else { -1.0 };
                    return (side * (half - along), side * radius);
                }
                along -= self.more;
            }
            (half + radius, 0.0)
        };
        (0..count).map(place).collect()
    }
}

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |hole: &Hole, name: &str, about: &str, tags: &str, coppers: &[usize]| {
        for (copper, ending, text) in coppers.iter().map(|&i| COPPERS[i]) {
            let name = format!("MountingHole_{name}{ending}");
            let tags = format!("mounting hole {tags}");
            if let Some(file) = hole.file(&name, &format!("{about}, {text}"), tags.trim(), copper) {
                out.push((name, file));
            }
        }
    };
    let every = [0, 1, 2, 3, 4];
    for width in PLAIN {
        let hole = Hole { width, more: 0.0, outer: 2.0 * width };
        let about = format!("Mounting hole {} mm", mm(width));
        add(&hole, &format!("{}mm", mm(width)), &about, "", &every);
    }
    for screw in &SCREWS {
        for (width, series) in screw.holes.into_iter().zip(["fine", "medium"]) {
            let name = format!("{}mm_{}", mm(width), screw.name);
            let about =
                format!("Mounting hole {} mm for {}, ISO 273 {series}", mm(width), screw.name);
            let hole = Hole { width, more: 0.0, outer: 2.0 * width };
            add(&hole, &name, &about, screw.name, &every);
            for ((key, text), outer) in HEADS.into_iter().zip(screw.heads) {
                if outer == 0.0 {
                    continue;
                }
                let about = format!("{about}, {text}: {} mm", mm(outer));
                let tags = format!("{} {key}", screw.name);
                add(
                    &Hole { width, more: 0.0, outer },
                    &format!("{name}_{key}"),
                    &about,
                    &tags,
                    &every,
                );
            }
        }
    }
    // Lets a case be off by a millimetre to each side.
    let slot = Hole { width: 4.3, more: 1.9, outer: 8.6 };
    add(&slot, "4.3x6.2mm_M4", "Slot 4.3 x 6.2 mm for M4", "M4 slot", &every);
    out.push(tooling());
    out
}

/// By the page "How to add tooling holes for PCB assembly order" of JLCPCB: 1.152 mm, and the mask
/// opens 0.148 mm further to each side.
fn tooling() -> (String, String) {
    let name = "ToolingHole_1.152mm";
    let about = "Hole by which JLCPCB holds a board while parts are put on, 1.152 mm";
    let mut page = Page::new(name, about, "tooling hole JLCPCB", 0.0, [-0.8, 0.8]);
    page.round(0.8, 0.0, "F.CrtYd", 0.05);
    page.add(
        "(pad \"\" np_thru_hole circle (at 0 0) (size 1.152 1.152) (drill 1.152) \
         (layers \"*.Cu\" \"*.Mask\") (solder_mask_margin 0.148))",
    );
    (name.to_owned(), page.write())
}
