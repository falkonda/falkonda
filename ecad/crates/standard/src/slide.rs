//! DIP switches for the surface, by the sheets of the makers.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

struct Switch {
    /// Of the name, `{02}` and `{n}` stand for the number of switches, `{long}` for the length of the body.
    name: &'static str,
    about: &'static str,
    counts: &'static [u32],
    pitch: f64,
    /// Across the rows, and how much longer than the pitch times the number.
    body: [f64; 2],
    /// Where a pad begins and ends from the middle line, and how wide it is.
    pad: [f64; 3],
    /// Copper at the corners that holds the switch.
    has_corners: bool,
}

const SMALL: &[u32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const ALL: &[u32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const HALF: &[u32] = &[1, 2, 4, 6, 8, 10];

const SWITCHES: [Switch; 8] = [
    // CTS 204, sheet of 2017: pads as those of the 219, below a body that is wider.
    Switch {
        name: "9.78x{long}mm_W8.61mm_P2.54mm",
        about: "legs bent outwards",
        counts: ALL,
        pitch: 2.54,
        body: [9.78, 2.18],
        pad: [3.085, 5.52, 1.13],
        has_corners: false,
    },
    // CTS 219, sheet of 2017: 6.17, 11.04 and 1.13 mm for legs, 4.57 and 8.89 mm for legs bent inwards.
    Switch {
        name: "6.7x{long}mm_W8.61mm_P2.54mm_LowProfile",
        about: "low, legs bent outwards",
        counts: ALL,
        pitch: 2.54,
        body: [6.7, 1.56],
        pad: [3.085, 5.52, 1.13],
        has_corners: false,
    },
    Switch {
        name: "6.7x{long}mm_W6.73mm_P2.54mm_LowProfile_JPin",
        about: "low, legs bent inwards",
        counts: ALL,
        pitch: 2.54,
        body: [6.7, 1.56],
        pad: [2.285, 4.445, 1.13],
        has_corners: false,
    },
    // Omron A6S-H, A211-E1, and A6H, A117-E1.
    Switch {
        name: "Omron_A6S-{n}10x_W8.9mm_P2.54mm",
        about: "Omron A6S",
        counts: SMALL,
        pitch: 2.54,
        body: [6.2, 0.94],
        pad: [3.7, 5.2, 1.1],
        has_corners: false,
    },
    Switch {
        name: "Omron_A6H-{n}101_W6.15mm_P1.27mm",
        about: "Omron A6H",
        counts: &[2, 4, 6, 8, 10],
        pitch: 1.27,
        body: [4.5, 1.23],
        pad: [2.45, 3.7, 0.76],
        has_corners: false,
    },
    // Nidec Copal CHS and CVS.
    Switch {
        name: "Copal_CHS-{02}A_W5.08mm_P1.27mm_JPin",
        about: "Nidec Copal CHS, legs bent inwards",
        counts: HALF,
        pitch: 1.27,
        body: [5.4, 1.55],
        pad: [1.74, 3.34, 0.76],
        has_corners: false,
    },
    // KiCad's pads are as long as those of the A, which the sheet doesn't have here.
    Switch {
        name: "Copal_CHS-{02}B_W7.62mm_P1.27mm",
        about: "Nidec Copal CHS, legs bent outwards",
        counts: HALF,
        pitch: 1.27,
        body: [5.4, 1.55],
        pad: [3.175, 4.445, 0.76],
        has_corners: false,
    },
    Switch {
        name: "Copal_CVS-{02}xB_W5.9mm_P1mm",
        about: "Nidec Copal CVS",
        counts: &[1, 2, 3, 4, 8],
        pitch: 1.0,
        body: [4.7, 1.0],
        pad: [2.35, 3.55, 0.5],
        has_corners: true,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    SWITCHES.iter().flat_map(|s| s.counts.iter().map(|&n| s.file(n))).collect()
}

impl Switch {
    fn file(&self, count: u32) -> (String, String) {
        let [across, more] = self.body;
        let long = count as f64 * self.pitch + more;
        let kind = self.name.replace("{02}", &format!("{count:02}"));
        let kind = kind.replace("{n}", &count.to_string()).replace("{long}", &mm(long));
        let name = format!("SW_DIP_SPSTx{count:02}_Slide_{kind}");
        let about = format!(
            "DIP switch for the surface, {count} x on and off, {}, body {} x {} mm",
            self.about,
            mm(across),
            mm(long)
        );
        let [inner, outer, wide] = self.pad;
        // One alone has wider pads.
        let wide = if kind.starts_with("Copal_CHS-01") { 1.0 } else { wide };
        let at = |i: u32| (i as f64 - (count - 1) as f64 / 2.0) * self.pitch;
        let corner = [2.15, count as f64 / 2.0 + if count == 1 { 0.55 } else { 0.45 }, 0.7];
        let (x, y) = (across / 2.0, long / 2.0);
        let mut end = [x.max(outer) + ROOM, y + ROOM];
        if self.has_corners {
            end[1] = end[1].max(corner[1] + corner[2] / 2.0 + ROOM);
        }
        let mut page = Page::flat(&name, &about, "DIP switch slide SPST", 1.0, [-end[1], end[1]]);
        let cut = 1.0;
        let body = [(-x + cut, -y), (x, -y), (x, y), (-x, y), (-x, -y + cut)];
        page.shape(&body, 0.1, "F.Fab");
        let [a, b] = end;
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
        let line = y + 0.11;
        let to = if self.has_corners { corner[0] - corner[2] / 2.0 - 0.27 } else { x };
        for y in [-line, line] {
            page.line((-to, y), (to, y), 0.12, "F.SilkS");
        }
        // Points at the first pad.
        let (tip, first) = (-outer - 0.2, at(0));
        page.fill(
            &[(tip, first), (tip - 0.34, first - 0.24), (tip - 0.34, first + 0.24)],
            "F.SilkS",
        );
        let mut out = String::new();
        let mut pad = |number: u32, [x, y]: [f64; 2], [w, h]: [f64; 2]| {
            let _ = write!(
                out,
                "(pad \"{number}\" smd roundrect (at {} {}) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
                mm(x),
                mm(y),
                mm(w),
                mm(h),
                mm((0.25 / w.min(h)).min(0.25))
            );
        };
        let middle = (inner + outer) / 2.0;
        for i in 0..count {
            pad(i + 1, [-middle, at(i)], [outer - inner, wide]);
            pad(2 * count - i, [middle, at(i)], [outer - inner, wide]);
        }
        if self.has_corners {
            let [x, y, size] = corner;
            for (sx, sy) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                pad(2 * count + 1, [sx * x, sy * y], [size, size]);
            }
        }
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Button_Switch_SMD.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        page.add(&out);
        (name, page.write())
    }
}
