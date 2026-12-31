//! Chips with leads bent below the body at all four sides (PLCC, JEDEC MO-047 and MO-052), by the outlines of
//! NXP, and sockets for them: Augat PCS, Kycon P, E-tec PLE for the board drilled, Precidip 540 and E-tec PLS
//! for the surface.

use crate::draw::{Page, Point, ROOM, mm};
use std::fmt::Write;

const PITCH: f64 = 1.27;

/// Leads at the top and at the left, how far apart the tips of the leads are at most and where they touch the
/// board at least, body, all from left to right. From top to bottom it is more by the leads that are more.
struct Chip {
    leads: [u32; 2],
    names: &'static [&'static str],
    tips: f64,
    touch: f64,
    body: f64,
}

const fn chip(
    leads: [u32; 2],
    names: &'static [&'static str],
    [tips, touch, body]: [f64; 3],
) -> Chip {
    Chip { leads, names, tips, touch, body }
}

const CHIPS: [Chip; 7] = [
    chip([5, 5], &["PLCC-20_9.0x9.0mm_P1.27mm"], [10.03, 7.37, 9.04]),
    chip([7, 7], &["PLCC-28"], [12.57, 9.91, 11.58]),
    chip([7, 9], &["PLCC-32_11.4x14.0mm_P1.27mm"], [12.57, 9.91, 11.51]),
    chip([11, 11], &["PLCC-44", "PLCC-44_16.6x16.6mm_P1.27mm"], [17.65, 14.99, 16.66]),
    chip([13, 13], &["PLCC-52", "MO047AD_PLCC-52_19.1x19.1mm_P1.27mm"], [20.19, 17.53, 19.2]),
    chip([17, 17], &["PLCC-68", "PLCC-68_24.2x24.2mm_P1.27mm"], [25.27, 22.61, 24.33]),
    chip([21, 21], &["PLCC-84", "PLCC-84_29.3x29.3mm_P1.27mm"], [30.35, 27.69, 29.41]),
];

/// Sockets on the surface: leads at a side, the largest body of Adam Tech, E-tec and Augat, the inner ends of
/// the feet of Precidip's, and the outer ends of the pads that E-tec wants.
const FLAT: [(u32, f64, f64, f64); 6] = [
    (5, 15.65, 7.02, 10.5),
    (7, 18.16, 9.5, 12.61),
    (11, 23.28, 14.5, 18.12),
    (13, 25.84, 17.24, 20.86),
    (17, 30.95, 22.26, 25.74),
    (21, 36.0, 27.34, 30.39),
];

/// Sockets with pins: leads at the top and at the left, the largest body of Kycon, E-tec, Multicomp and Augat.
const DRILLED: [([u32; 2], [f64; 2]); 7] = [
    ([5, 5], [15.56, 15.56]),
    ([7, 7], [18.04, 18.04]),
    ([7, 9], [18.1, 20.64]),
    ([11, 11], [23.58, 23.58]),
    ([13, 13], [26.01, 26.01]),
    ([17, 17], [31.8, 31.8]),
    ([21, 21], [36.7, 36.7]),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let chips = CHIPS.iter().flat_map(|c| c.names.iter().map(|n| c.file(n)));
    chips.chain(FLAT.into_iter().map(flat)).chain(DRILLED.into_iter().map(drilled)).collect()
}

/// Which side a lead is at, and how far it is from the middle of that, seen from above: number 1 is in the
/// middle of the top, and they are counted against the clock.
#[derive(Clone, Copy)]
struct Place {
    /// Outwards, and the way that the counting goes.
    out: Point,
    on: Point,
    along: f64,
    /// Counted from where the side begins.
    index: u32,
}

fn places([top, left]: [u32; 2]) -> Vec<Place> {
    let sides = [
        (top, (0.0, -1.0), (-1.0, 0.0)),
        (left, (-1.0, 0.0), (0.0, 1.0)),
        (top, (0.0, 1.0), (1.0, 0.0)),
        (left, (1.0, 0.0), (0.0, -1.0)),
    ];
    let mut all: Vec<Place> = sides
        .into_iter()
        .flat_map(|(count, out, on)| {
            (0..count).map(move |index| {
                let along = (f64::from(index) - f64::from(count - 1) / 2.0) * PITCH;
                Place { out, on, along, index }
            })
        })
        .collect();
    all.rotate_left((top / 2) as usize);
    all
}

impl Place {
    fn at(&self, out: f64, along: f64) -> Point {
        (self.out.0 * out + self.on.0 * along, self.out.1 * out + self.on.1 * along)
    }
}

fn count([top, left]: [u32; 2]) -> u32 {
    2 * (top + left)
}

/// Pads from `inner` to `outer`, both from the middle, at the left and right. Those above and below lie further out by
/// `more`.
fn pads(leads: [u32; 2], [inner, outer]: [f64; 2], more: f64, wide: f64) -> String {
    let mut text = String::new();
    for (i, place) in places(leads).iter().enumerate() {
        let is_side = place.out.1 == 0.0;
        let far = (inner + outer) / 2.0 + if is_side { 0.0 } else { more };
        let (x, y) = place.at(far, place.along);
        let long = outer - inner;
        let (w, h) = if is_side { (long, wide) } else { (wide, long) };
        let _ = write!(
            text,
            "(pad \"{}\" smd roundrect (at {} {}) (size {} {}) \
             (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25))",
            i + 1,
            mm(x),
            mm(y),
            mm(w),
            mm(h)
        );
    }
    text
}

fn model(name: &str) -> String {
    format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Package_LCC.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    )
}

/// The outline with the corner cut that tells how the chip lies.
fn cut((cx, cy): Point, [x, y]: [f64; 2], cut: f64) -> [Point; 5] {
    [
        (cx - x + cut, cy - y),
        (cx + x, cy - y),
        (cx + x, cy + y),
        (cx - x, cy + y),
        (cx - x, cy - y + cut),
    ]
}

impl Chip {
    fn file(&self, name: &str) -> (String, String) {
        let count = count(self.leads);
        let more = f64::from(self.leads[1] - self.leads[0]) * PITCH / 2.0;
        // 0.35 mm for solder outside, and inside half of what lies on the board and a little more.
        let (inner, outer) = (self.touch / 2.0 - 0.5, self.tips / 2.0 + 0.35);
        let (x, y) = (self.body / 2.0, self.body / 2.0 + more);
        let about = format!(
            "PLCC, {count} leads bent below the body at four sides, {} x {} mm, pitch {PITCH} mm, JEDEC MO-0{}",
            mm(self.body),
            mm(self.body + 2.0 * more),
            if more == 0.0 { "47" } else { "52" }
        );
        let (a, b) = (outer + ROOM, outer + more + ROOM);
        let mut page = Page::flat(name, &about, "PLCC", 1.0, [-b - 0.5, b]);
        page.shape(&cut((0.0, 0.0), [x, y], 1.15), 0.1, "F.Fab");
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
        // Print at the corners, between the pads of the two sides.
        let wide = 0.6;
        let [top, left] = self.leads.map(|n| f64::from(n - 1) * PITCH / 2.0 + wide / 2.0 + 0.26);
        let (sx, sy) = (x + 0.11, y + 0.11);
        for (h, v) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            page.line((h * top, v * sy), (h * sx, v * sy), 0.12, "F.SilkS");
            page.line((h * sx, v * sy), (h * sx, v * left), 0.12, "F.SilkS");
        }
        // At the corner that is cut, only the cut.
        let end = (sx - top).min(sy - left);
        page.line((end - sx, -sy), (-sx, end - sy), 0.12, "F.SilkS");
        mark(&mut page, (0.0, -outer - more - 0.2));
        page.add(&(pads(self.leads, [inner, outer], more, wide) + &model(name)));
        (name.to_owned(), page.write())
    }
}

/// A triangle above lead 1.
fn mark(page: &mut Page, (x, y): Point) {
    page.fill(&[(x, y), (x - 0.25, y - 0.35), (x + 0.25, y - 0.35)], "F.SilkS");
}

/// What the two kinds of socket have around them.
fn around(page: &mut Page, middle: Point, [x, y]: [f64; 2], one: f64) {
    let (a, b) = (x + ROOM, y + ROOM);
    let (cx, cy) = middle;
    // The mark lies in it too.
    page.shape(
        &[(cx - a, cy - b - 0.45), (cx + a, cy - b - 0.45), (cx + a, cy + b), (cx - a, cy + b)],
        0.05,
        "F.CrtYd",
    );
    page.shape(&cut(middle, [x, y], 1.5), 0.1, "F.Fab");
    page.shape(&cut(middle, [x + 0.11, y + 0.11], 1.5), 0.12, "F.SilkS");
    mark(page, (one, cy - y - 0.32));
}

fn flat((side, body, inner, outer): (u32, f64, f64, f64)) -> (String, String) {
    let leads = [side, side];
    let name = format!("PLCC-{}_SMD-Socket", count(leads));
    let about = format!(
        "Socket on the surface for PLCC with {} leads, {body} x {body} mm, by Precidip 540, E-tec PLS, Adam Tech",
        count(leads)
    );
    let half = body / 2.0;
    let ends = [-half - ROOM - 0.45, half + ROOM];
    let mut page = Page::flat(&name, &about, "PLCC socket", 1.0, ends);
    around(&mut page, (0.0, 0.0), [half, half], 0.0);
    page.add(&(pads(leads, [inner / 2.0 - 0.35, outer / 2.0], 0.0, 0.7) + &model(&name)));
    (name, page.write())
}

/// Two rows of pins at each side, 2.54 mm apart. The outer ones are just below their lead, the
/// inner ones beside, as they stand on one grid with the others.
fn drilled((leads, body): ([u32; 2], [f64; 2])) -> (String, String) {
    let name = format!("PLCC-{}_THT-Socket", count(leads));
    let about = format!(
        "Socket for PLCC with {} leads, {} x {} mm, pins on a grid of 2.54 mm, by Augat PCS, Kycon P, E-tec PLE",
        count(leads),
        body[0],
        body[1]
    );
    let hole = |place: &Place| {
        // The row at the left lies as far out as the last pin at the top and one step more.
        let across = if place.out.1 == 0.0 { leads[0] } else { leads[1] };
        let outer = f64::from(across + 3) * PITCH / 2.0;
        match place.index % 2 {
            0 => place.at(outer, place.along),
            _ => place.at(outer - 2.0 * PITCH, place.along - PITCH),
        }
    };
    let all: Vec<Point> = places(leads).iter().map(hole).collect();
    let first = all[0];
    let middle = (-first.0, -first.1);
    let half = body.map(|v| v / 2.0);
    let ends = [middle.1 - half[1] - ROOM - 0.45, middle.1 + half[1] + ROOM];
    let mut page = Page::part(&name, &about, "PLCC socket", middle.0, ends);
    around(&mut page, middle, half, middle.0);
    let mut text = String::new();
    for (i, (x, y)) in all.iter().enumerate() {
        let shape = if i == 0 { ("roundrect", " (roundrect_rratio 0.15)") } else { ("circle", "") };
        // Augat: hole of 0.89 mm in copper of 1.57 mm.
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {} (at {} {}) (size 1.57 1.57) (drill 0.89) \
             (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){})",
            i + 1,
            shape.0,
            mm(x - first.0),
            mm(y - first.1),
            shape.1
        );
    }
    page.add(&(text + &model(&name)));
    (name, page.write())
}
