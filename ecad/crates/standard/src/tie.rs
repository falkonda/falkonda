//! Pads of several nets that are one piece of copper.

use crate::draw::{Page, Point, ROOM, mm};
use std::fmt::Write;

struct Tie {
    /// As the name says it: the pad, or the hole of one that goes through.
    size: f64,
    pad: f64,
    pitch: f64,
    is_through: bool,
}

/// The hole of 1 mm takes a wire, that of 0.3 mm is a via.
const TIES: [Tie; 4] = [
    Tie { size: 0.5, pad: 0.5, pitch: 1.0, is_through: false },
    Tie { size: 2.0, pad: 2.0, pitch: 4.0, is_through: false },
    Tie { size: 0.3, pad: 0.6, pitch: 1.2, is_through: true },
    Tie { size: 1.0, pad: 1.3, pitch: 2.6, is_through: true },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let some = TIES.iter().flat_map(|t| [2, 3, 4].map(|n| t.file(n)));
    some.collect()
}

impl Tie {
    /// Two and three stand in a row, four in a square. What goes through begins at its first pad.
    fn file(&self, count: u32) -> (String, String) {
        let (columns, rows) = if count == 4 { (2, 2) } else { (count, 1) };
        let reach = |n: u32| (n - 1) as f64 * self.pitch;
        let from: Point = match self.is_through {
            true => (0.0, 0.0),
            false => (-reach(columns) / 2.0, -reach(rows) / 2.0),
        };
        let to = (from.0 + reach(columns), from.1 + reach(rows));
        let half = self.pad / 2.0;
        // The copper ends where the pads end, and is as wide as they are.
        let (l, h) = ((from.0 - half, from.1 - half), (to.0 + half, to.1 + half));
        let end = if count == 4 { half } else { 0.0 };
        let (cl, ch) = ((from.0 - end, l.1), (to.0 + end, h.1));
        let (kind, number) = if self.is_through { ("THT", "through") } else { ("SMD", "flat") };
        let name = format!("NetTie-{count}_{kind}_Pad{:.1}mm", self.size);
        let about = match self.is_through {
            true => {
                format!("Net tie, {count} pads {number} the board, holes of {} mm", mm(self.size))
            }
            false => format!("Net tie, {count} {number} pads of {} mm", mm(self.size)),
        };
        let middle = (from.0 + to.0) / 2.0;
        let mut page = Page::new(&name, &about, "net tie", middle, [l.1 - ROOM, h.1 + ROOM]);
        let numbers: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
        let mut text = format!("(net_tie_pad_groups \"{}\")", numbers.join(", "));
        let layers = if self.is_through { &["F.Cu", "B.Cu"][..] } else { &["F.Cu"] };
        for layer in layers {
            let _ = write!(text, "(fp_poly (pts");
            for (x, y) in [cl, (ch.0, cl.1), ch, (cl.0, ch.1)] {
                let _ = write!(text, " (xy {} {})", mm(x), mm(y));
            }
            let _ =
                write!(text, ") (stroke (width 0) (type solid)) (fill solid) (layer \"{layer}\"))");
        }
        for i in 0..count {
            let at = (
                from.0 + (i % columns) as f64 * self.pitch,
                from.1 + (i / columns) as f64 * self.pitch,
            );
            let (x, y, size) = (mm(at.0), mm(at.1), mm(self.pad));
            let place = format!("(at {x} {y}) (size {size} {size})");
            let _ = match self.is_through {
                true => write!(
                    text,
                    "(pad \"{}\" thru_hole circle {place} (drill {}) (layers \"*.Cu\") \
                     (remove_unused_layers no))",
                    i + 1,
                    mm(self.size)
                ),
                false => {
                    write!(text, "(pad \"{}\" smd circle {place} (layers \"F.Cu\"))", i + 1)
                }
            };
        }
        page.add(&text);
        (name, page.write())
    }
}
