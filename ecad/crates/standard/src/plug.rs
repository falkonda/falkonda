//! Shrouded headers for cables. The tables of a maker give how far apart the contacts are and how large
//! the body is around them; this draws the pads, and the lines where no pad is.

use crate::draw::{Page, Point, ROOM, mm};
use std::fmt::Write;

/// The name of pads for the shell of a connector.
pub(crate) const SHELL: &str = "SH";

/// A pad: number, place, size, and its hole. Number and copper are missing at a hole for a boss.
pub(crate) struct Pad {
    pub number: String,
    pub at: Point,
    pub size: Point,
    /// Across the slot, at the feet of a shell that are longer than wide.
    pub hole: Option<f64>,
}

pub(crate) struct Plug {
    pub library: &'static str,
    pub name: String,
    pub about: String,
    pub tags: &'static str,
    /// The body from corner to corner.
    pub body: [Point; 2],
    pub pads: Vec<Pad>,
    pub has_model: bool,
    /// How wide the slot for the key of the cable is, in the middle of the left side.
    pub key: f64,
}

/// Holes for contacts in a row, or in two rows, with as much copper around as the pitch allows.
pub(crate) fn ring(hole: f64, pitch: f64) -> f64 {
    // Factories want 0.15 mm of copper around a hole at least.
    (hole + 1.0).min(pitch - 0.8).max(hole + 0.3)
}

impl Pad {
    pub fn boss(at: Point, hole: f64) -> Pad {
        Pad { number: String::new(), at, size: (hole, hole), hole: Some(hole) }
    }

    /// A hole with metal, for a tab that only holds. The solder comes with that of the pads.
    pub fn tab(at: Point, size: f64, hole: f64) -> Pad {
        Pad { number: String::new(), at, size: (size, size), hole: Some(hole) }
    }

    /// An opening for solder paste alone, that flows into a hole nearby.
    pub fn paste(at: Point, size: Point) -> Pad {
        Pad { number: String::new(), at, size, hole: None }
    }

    pub fn write(&self, is_first: bool) -> String {
        let (x, y) = self.at;
        let (w, h) = self.size;
        if self.hole.is_none() && self.number.is_empty() {
            return format!(
                "(pad \"\" smd rect (at {} {}) (size {} {}) (layers \"F.Paste\"))",
                mm(x),
                mm(y),
                mm(w),
                mm(h)
            );
        }
        let Some(hole) = self.hole else {
            return format!(
                "(pad \"{}\" smd roundrect (at {} {}) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
                self.number,
                mm(x),
                mm(y),
                mm(w),
                mm(h),
                mm((0.25 / w.min(h)).min(0.25))
            );
        };
        if self.number.is_empty() && w > hole {
            return format!(
                "(pad \"\" thru_hole circle (at {} {}) (size {2} {2}) (drill {3}) \
                 (layers \"*.Cu\" \"*.Mask\" \"F.Paste\"))",
                mm(x),
                mm(y),
                mm(w),
                mm(hole)
            );
        }
        if self.number.is_empty() {
            return format!(
                "(pad \"\" np_thru_hole circle (at {} {}) (size {2} {2}) (drill {2}) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                mm(x),
                mm(y),
                mm(hole)
            );
        }
        // The feet of a shell are flat: their holes are slots, with the same copper all around.
        if self.number == SHELL && w != h {
            let (across, along) = (hole, (w - h).abs() + hole);
            let (a, b) = if w < h { (across, along) } else { (along, across) };
            return format!(
                "(pad \"{SHELL}\" thru_hole oval (at {} {}) (size {} {}) (drill oval {} {}) \
                 (property pad_prop_mechanical) (layers \"*.Cu\" \"*.Mask\" \"F.Paste\"))",
                mm(x),
                mm(y),
                mm(w),
                mm(h),
                mm(a),
                mm(b)
            );
        }
        let (shape, corners) = match is_first {
            true => {
                ("roundrect", format!(" (roundrect_rratio {})", mm((0.25 / w.min(h)).min(0.25))))
            }
            false if w == h => ("circle", String::new()),
            false => ("oval", String::new()),
        };
        format!(
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}) \
             (layers \"*.Cu\" \"*.Mask\"){corners})",
            self.number,
            mm(x),
            mm(y),
            mm(w),
            mm(h),
            mm(hole)
        )
    }

    /// Its corners, `room` further out.
    fn around(&self, room: f64) -> [Point; 2] {
        let [w, h] = [self.size.0, self.size.1].map(|v| v / 2.0 + room);
        [(self.at.0 - w, self.at.1 - h), (self.at.0 + w, self.at.1 + h)]
    }
}

impl Plug {
    /// The parts of a line, along x or y, that are not on a pad.
    fn clear(&self, a: Point, b: Point) -> Vec<[Point; 2]> {
        let is_flat = a.1 == b.1;
        let along = |p: Point| if is_flat { p.0 } else { p.1 };
        let across = |p: Point| if is_flat { p.1 } else { p.0 };
        let mut taken: Vec<[f64; 2]> = (self.pads.iter())
            // Half of the line and 0.2 mm beside the opening in the mask.
            .map(|p| p.around(0.27))
            .filter(|[low, high]| across(*low) < across(a) && across(a) < across(*high))
            .map(|[low, high]| [along(low), along(high)])
            .collect();
        taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let end = along(b);
        taken.push([end, end]);
        let (mut from, mut out) = (along(a), Vec::new());
        for [low, high] in taken {
            let to = low.min(end);
            if to - from > 0.2 {
                let point = |v| if is_flat { (v, a.1) } else { (a.0, v) };
                out.push([point(from), point(to)]);
            }
            from = from.max(high);
        }
        out
    }

    pub fn file(self) -> (String, String) {
        self.file_up_to((f64::INFINITY, f64::INFINITY))
    }

    /// The same for one at the edge of the board, which is at the right or below: print ends before it.
    pub fn file_up_to(self, end: Point) -> (String, String) {
        let [(left, top), (right, bottom)] = self.body;
        let mut all = self.body;
        for [low, high] in self.pads.iter().map(|p| p.around(0.0)) {
            all[0] = (all[0].0.min(low.0), all[0].1.min(low.1));
            all[1] = (all[1].0.max(high.0), all[1].1.max(high.1));
        }
        // Some have no contact 1, and begin with 2.
        let first = self.pads.iter().find(|p| p.number == "1").unwrap_or(&self.pads[0]);
        // The mark points at contact 1 from the side, where it is seen beside the body.
        let [(near, up), (_, down)] = first.around(0.0);
        let (tip, mut height) = if first.hole.is_some() {
            ((left - 0.11 - 0.06 - ROOM / 2.0).min(near - 0.3), first.at.1)
        } else if up < top {
            (near - 0.3, up + 0.3)
        } else {
            (near - 0.3, down - 0.3)
        };
        // Not on a hole that is there.
        let is_near = |height: f64| {
            let holes = self.pads.iter().filter(|p| p.number.is_empty());
            holes.into_iter().any(|p| {
                let (x, y) = (p.at.0 - (tip - 0.2), p.at.1 - height);
                (x.abs() - 0.2).max(0.0).hypot((y.abs() - 0.25).max(0.0)) < p.size.0 / 2.0 + 0.2
            })
        };
        let out = if first.at.1 < (top + bottom) / 2.0 { -0.1 } else { 0.1 };
        while first.hole.is_none() && is_near(height) {
            height += out;
        }
        // From the side it would point at the contact before it, if there is one: then from above or below.
        let is_before = |p: &Pad| {
            !p.number.is_empty()
                && p.number != first.number
                && p.at.0 < first.at.0
                && (p.at.1 - first.at.1).abs() < p.size.1 / 2.0
        };
        // Neither on the foot of a shell.
        let is_foot = |p: &Pad| {
            let [low, high] = p.around(0.2);
            p.number == SHELL
                && low.0 < tip
                && high.0 > tip - 0.4
                && low.1 < height + 0.25
                && high.1 > height - 0.25
        };
        let is_taken = first.hole.is_some() && self.pads.iter().any(is_before)
            || self.pads.iter().any(is_foot);
        let from_edge = is_taken.then(|| {
            let away = 0.11 + 0.06 + ROOM / 2.0;
            if first.at.1 < (top + bottom) / 2.0 {
                ((top - away).min(up - 0.3), -0.4)
            } else {
                ((bottom + away).max(down + 0.3), 0.4)
            }
        });
        match from_edge {
            Some((y, out)) if out < 0.0 => all[0].1 = all[0].1.min(y + out - ROOM),
            Some((y, out)) => all[1].1 = all[1].1.max(y + out + ROOM),
            None => all[0].0 = all[0].0.min(tip - 0.4 - ROOM),
        }
        let room = 0.5;
        let [(x0, y0), (x1, y1)] =
            [(all[0].0 - room, all[0].1 - room), (all[1].0 + room, all[1].1 + room)];
        let through = first.hole.is_some();
        let kind = if through { Page::part } else { Page::flat_at };
        let middle = (left + right) / 2.0;
        let mut page = kind(&self.name, &self.about, self.tags, middle, [y0, y1]);
        page.shape(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], 0.05, "F.CrtYd");
        page.shape(&[(left, top), (right, top), (right, bottom), (left, bottom)], 0.1, "F.Fab");
        // A corner at the body beside contact 1.
        let near_top = first.at.1 < (top + bottom) / 2.0;
        let (edge, inward) = if near_top { (top, 0.7) } else { (bottom, -0.7) };
        let x = first.at.0;
        if x - 0.5 >= left && x + 0.5 <= right {
            page.line((x - 0.5, edge), (x, edge + inward), 0.1, "F.Fab");
            page.line((x, edge + inward), (x + 0.5, edge), 0.1, "F.Fab");
        } else {
            // Beside the body: the nearer corner cut off.
            let cut = ((right - left).min(bottom - top) / 4.0).min(1.0);
            let (side, to) = if x < middle { (left, cut) } else { (right, -cut) };
            page.line((side, edge + cut * inward.signum()), (side + to, edge), 0.1, "F.Fab");
        }
        let [a, b] = [(left - 0.11, top - 0.11), (right + 0.11, bottom + 0.11)];
        // The slot leaves the line on the left open.
        let slot = [-1.0, 1.0].map(|s| (a.1 + b.1 + s * self.key) / 2.0);
        if self.key > 0.0 {
            for y in slot {
                page.line((left, y), (left + 1.2, y), 0.1, "F.Fab");
            }
        }
        let up = [[a, (a.0, slot[0])], [(a.0, slot[1]), (a.0, b.1)]];
        let sides = [[a, (b.0, a.1)], [(a.0, b.1), b], [(b.0, a.1), b]];
        let left = if self.key > 0.0 { up.to_vec() } else { vec![[a, (a.0, b.1)]] };
        for [from, to] in sides.into_iter().chain(left) {
            let last = (end.0 - 0.5, end.1 - 0.5);
            if from.0 > last.0 || from.1 > last.1 {
                continue;
            }
            let to = (to.0.min(last.0), to.1.min(last.1));
            for [from, to] in self.clear(from, to) {
                page.line(from, to, 0.12, "F.SilkS");
            }
        }
        if end.1.is_finite() {
            page.line((x0, end.1), (x1, end.1), 0.1, "Dwgs.User");
            page.add(&format!(
                "(fp_text user \"Edge of the board\" (at {} {}) (layer \"Dwgs.User\") \
                 (effects (font (size 0.5 0.5) (thickness 0.08))))",
                mm(middle),
                mm(end.1 - 0.5)
            ));
        }
        let mark = match from_edge {
            Some((y, out)) => [(x, y), (x - 0.25, y + out), (x + 0.25, y + out)],
            None => [(tip, height), (tip - 0.4, height - 0.25), (tip - 0.4, height + 0.25)],
        };
        page.fill(&mark, "F.SilkS");
        let mut out = String::new();
        for pad in &self.pads {
            out += &pad.write(pad.number == first.number);
        }
        if self.has_model {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/{}.3dshapes/{}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
                self.library, self.name
            );
        }
        page.add(&out);
        (self.name, page.write())
    }
}
