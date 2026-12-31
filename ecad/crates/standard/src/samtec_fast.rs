//! Samtec's connectors for fast signals and for cables, each by the maker's drawing of the board:
//! ERF8/ERM8 "FOOTPRINT" revisions K and G, FSI revision J, HSEC8-DV revision AG, T1M single row revision C.

use crate::draw::{Page, mm};
use crate::plug::{Pad, Plug};
use std::fmt::Write;

/// Where the contacts of one row are. A key takes the place of four, after contact number `key`.
fn row(count: usize, key: usize) -> Vec<f64> {
    let gap = if key > 0 { 4 } else { 0 };
    let middle = (count - 1 + gap) as f64 / 2.0;
    let step = |i: usize| if key > 0 && i >= key { i + gap } else { i };
    (0..count).map(|i| step(i) as f64 - middle).collect()
}

fn pad(number: usize, at: (f64, f64), size: (f64, f64)) -> Pad {
    Pad { number: number.to_string(), at, size, hole: None }
}

/// Two rows of pads, `y` from the middle, with the odd numbers above if `is_above`.
fn two_rows(xs: &[f64], y: f64, size: (f64, f64), is_above: bool) -> Vec<Pad> {
    let y = if is_above { -y } else { y };
    let both =
        |(i, &x): (usize, &f64)| [pad(2 * i + 1, (x, y), size), pad(2 * i + 2, (x, -y), size)];
    xs.iter().enumerate().flat_map(both).collect()
}

/// ERF8 and ERM8. Only those without a latch: its holes are in a table that we have not read.
pub(crate) fn edge_rate() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (kind, word, what, is_above) in
        [("ERF8", "Socket", "Socket", false), ("ERM8", "Terminal", "Header", true)]
    {
        for count in [5, 10, 11, 13, 20, 25, 30, 35, 40, 49, 50, 60, 70, 75, 100] {
            let xs: Vec<f64> = row(count, 0).iter().map(|x| x * 0.8).collect();
            let end = xs[count - 1];
            // From end to end the pads are 4.90 mm apart.
            let mut pads = two_rows(&xs, (4.9 - 1.1) / 2.0, (0.5, 1.1), is_above);
            let y = if is_above { 1.5 } else { -1.5 };
            pads.extend([-1.0, 1.0].map(|s| Pad::boss((s * (end + 1.8), y), 1.45)));
            let half = end + 3.4;
            out.push(
                Plug {
                    library: "Connector_Samtec_EdgeRate",
                    name: format!("Samtec_{kind}-{count:03}-XX.X-DV_2x{count:02}_P0.8mm_{word}"),
                    about: format!(
                        "{what} from board to board, Samtec {kind}-{count:03}, 2 rows of {count}, \
                         0.8 mm pitch, for fast signals"
                    ),
                    tags: "samtec edge rate board to board",
                    body: [(-half, -2.8), (half, 2.8)],
                    pads,
                    has_model: false,
                    key: 0.0,
                }
                .file(),
            );
        }
    }
    out
}

/// FSI: springs soldered to one board that press on bare pads of the other one.
pub(crate) fn springs() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for count in (5..=50).step_by(5) {
        for height in ["03", "XX"] {
            for is_screwed in [false, true] {
                if is_screwed && !(count % 10 == 0) {
                    continue;
                }
                out.extend(
                    [false, true].map(|has_pins| spring(count, height, is_screwed, has_pins)),
                );
            }
        }
    }
    out
}

fn spring(count: usize, height: &str, is_screwed: bool, has_pins: bool) -> (String, String) {
    let n = count as f64;
    // Long ones have a third screw in the middle, and no contacts beside it.
    let is_long = is_screwed && count >= 40;
    let mut xs = row(count, 0);
    if is_long {
        xs.iter_mut().for_each(|x| *x += 4.0 * x.signum());
    }
    let end = xs[count - 1];
    // Over the tips of the leads; the low kind is shorter by 0.13 mm on each side, and so are its pads.
    let (tips, inner) = if height == "03" { (8.76, 3.97) } else { (9.02, 4.1) };
    let mut pads = two_rows(&xs, inner + 1.26 / 2.0, (0.61, 1.26), true);
    let screw = if is_long { n / 2.0 + 7.62 } else { (n + 7.24) / 2.0 };
    if is_screwed {
        pads.extend([-1.0, 1.0].map(|s| Pad::boss((s * screw, 0.0), 2.54)));
    }
    if is_long {
        pads.push(Pad::boss((0.0, 0.0), 2.54));
    }
    if has_pins {
        pads.extend([-1.0, 1.0].map(|s| Pad::boss((s * end, 0.0), 1.19)));
    }
    let half = match (is_screwed, is_long) {
        (false, _) => (n + 0.76) / 2.0,
        (true, false) => (n + 14.1) / 2.0,
        (true, true) => (n + 22.1) / 2.0,
    };
    let options = [(is_screwed, "-M"), (has_pins, "-AD")];
    let options: String = options.iter().filter(|o| o.0).map(|o| o.1).collect();
    let mut words = String::new();
    if is_long {
        let _ = write!(words, "_Pol{}", count / 2);
    }
    words += "_Socket";
    for (_, word) in [(is_screwed, "_Threaded"), (has_pins, "_AlignmentPin")].iter().filter(|w| w.0)
    {
        words += word;
    }
    let tall = if height == "03" { "3 mm high" } else { "6 or 10 mm high" };
    let mut held = String::new();
    if is_screwed {
        held += ", with threads for screws";
    }
    if has_pins {
        held += ", with pins that place it";
    }
    Plug {
        library: "Connector_Samtec_FSI",
        name: format!(
            "Samtec_FSI-{}-{height}-X-D{options}_2x{count:02}_P1.0mm{words}",
            100 + count
        ),
        about: format!(
            "Springs that press on another board, Samtec FSI-{}, {tall}, 2 rows of {count}, \
             1 mm pitch{held}",
            100 + count
        ),
        tags: "samtec spring board to board one piece interface",
        body: [(-half, -tips / 2.0), (half, tips / 2.0)],
        pads,
        has_model: false,
        key: 0.0,
    }
    .file()
}

/// Contacts in a row of HSEC8, and after which one the key is.
const EDGES: [(usize, usize); 15] = [
    (9, 4),
    (10, 0),
    (13, 6),
    (20, 0),
    (25, 6),
    (30, 0),
    (37, 21),
    (40, 22),
    (49, 27),
    (50, 27),
    (60, 32),
    (70, 32),
    (80, 32),
    (90, 32),
    (100, 32),
];

pub(crate) fn edges() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (count, key) in EDGES {
        for is_thick in [false, true] {
            // Boards of 2.36 mm go into these only.
            if is_thick && [9, 13, 25, 37, 49].contains(&count) {
                continue;
            }
            for hold in ["", "-A", "-A-WT", "-A-BL"] {
                if (count == 9 && hold.len() < 3) || (is_thick && hold == "-A-BL") {
                    continue;
                }
                out.push(edge_socket(count, key, is_thick, hold));
            }
        }
        out.extend([false, true].map(|is_wing| edge(count, key, is_wing)));
    }
    out
}

fn edge_socket(count: usize, key: usize, is_thick: bool, hold: &str) -> (String, String) {
    let xs: Vec<f64> = row(count, key).iter().map(|x| x * 0.8).collect();
    let end = xs[count - 1];
    // From end to end the pads are 4.60 mm apart, for thicker boards by the difference more.
    let more = if is_thick { 2.36 - 1.57 } else { 0.0 };
    let mut pads = two_rows(&xs, (4.6 + more - 1.2) / 2.0, (0.5, 1.2), false);
    let pin = end + 1.5;
    if hold.starts_with("-A") {
        pads.extend([Pad::boss((-pin, 1.5), 1.27), Pad::boss((pin, 0.0), 1.27)]);
    }
    if hold.len() > 2 {
        pads.extend([-1.0, 1.0].map(|s| Pad::tab((s * (end + 3.85), 0.0), 2.54, 0.84)));
    }
    let (reach, words, held) = match hold {
        "" => (2.7, "", ""),
        "-A" => (2.7, "_AlignmentPins", ", with pins that place it"),
        "-A-WT" => (1.5 + 3.5, "_WeldTabs", ", with pins that place it and tabs to solder"),
        _ => (
            1.5 + 6.825,
            "_WeldTabs_BoardLocks",
            ", with pins that place it, tabs to solder and locks for the board",
        ),
    };
    let half = end + reach;
    let wide = (7.0 + more) / 2.0;
    let (code, thick) = if is_thick { ("03", "2.36") } else { ("01", "1.57") };
    let polarised = if key > 0 { format!("_Pol{key:02}") } else { String::new() };
    Plug {
        library: "Connector_Samtec_HSEC8",
        name: format!(
            "Samtec_HSEC8-1{count:02}-{code}-X-DV{hold}_2x{count:02}_P0.8mm{polarised}_Socket{words}"
        ),
        about: format!(
            "Socket for the edge of a board of {thick} mm, Samtec HSEC8-1{count:02}-{code}-DV{hold}, \
             2 rows of {count}, 0.8 mm pitch{held}"
        ),
        tags: "samtec edge card socket",
        body: [(-half, -wide), (half, wide)],
        pads,
        has_model: false,
        key: 0.0,
    }
    .file()
}

/// The edge of the board that goes into the socket. The end of the board is at 0, the board above it.
fn edge(count: usize, key: usize, is_wing: bool) -> (String, String) {
    const SLOT: f64 = 2.4;
    const DEEP: f64 = 6.4;
    let xs: Vec<f64> = row(count, key).iter().map(|x| x * 0.8).collect();
    let half = xs[count - 1] + 1.025;
    let wing = if is_wing { "_Wing" } else { "" };
    let name = format!("Samtec_HSEC8-1{count:02}-X-X-DV_2x{count:02}_P0.8mm{wing}_Edge");
    let ends = if is_wing { ", the board goes on wider beside it" } else { "" };
    let about = format!(
        "Edge of a board for the socket Samtec HSEC8-1{count:02}-DV, 2 rows of {count}, 0.8 mm pitch{ends}. \
         Gold on the contacts, end of the board cut at 30 degrees, 0.45 mm"
    );
    let room = 0.25;
    let mut page =
        Page::new(&name, &about, "samtec edge card gold fingers", 0.0, [-DEEP - room, room]);
    let out = half + room;
    for side in ["F", "B"] {
        let corners = [(-out, -DEEP - room), (out, -DEEP - room), (out, room), (-out, room)];
        page.shape(&corners, 0.05, &format!("{side}.CrtYd"));
        let corners = [(-half, -DEEP), (half, -DEEP), (half, 0.0), (-half, 0.0)];
        page.shape(&corners, 0.1, &format!("{side}.Fab"));
        // As deep as the board goes into the socket.
        page.line((-half, -DEEP), (half, -DEEP), 0.12, &format!("{side}.SilkS"));
    }
    let cut = |page: &mut Page, a, b| page.line(a, b, 0.1, "Edge.Cuts");
    cut(&mut page, (-half, -5.0), (-half, 0.0));
    cut(&mut page, (half, 0.0), (half, -5.0));
    let mut arcs = Vec::new();
    if key > 0 {
        let middle = (xs[key - 1] + xs[key]) / 2.0;
        let r = SLOT / 2.0;
        let top = r - DEEP;
        cut(&mut page, (-half, 0.0), (middle - r, 0.0));
        cut(&mut page, (middle - r, 0.0), (middle - r, top));
        cut(&mut page, (middle + r, top), (middle + r, 0.0));
        cut(&mut page, (middle + r, 0.0), (half, 0.0));
        arcs.push([(middle - r, top), (middle, -DEEP), (middle + r, top)]);
    } else {
        cut(&mut page, (-half, 0.0), (half, 0.0));
    }
    if is_wing {
        // Round inside, 1 mm, and 6 mm deep.
        let near = std::f64::consts::FRAC_1_SQRT_2;
        let at = |s: f64| {
            [(s * (half + 1.0), -6.0), (s * (half + 1.0 - near), -5.0 - near), (s * half, -5.0)]
        };
        arcs.extend([at(-1.0), at(1.0)]);
    }
    let mut text = String::new();
    for [a, b, c] in arcs {
        let _ = write!(
            text,
            "(fp_arc (start {} {}) (mid {} {}) (end {} {}) (stroke (width 0.1) (type solid)) \
             (layer \"Edge.Cuts\"))",
            mm(a.0),
            mm(a.1),
            mm(b.0),
            mm(b.1),
            mm(c.0),
            mm(c.1)
        );
    }
    let _ = write!(
        text,
        "(fp_text user \"Cut at 30 degrees, 0.45 mm\" (at 0 1.2 0) (layer \"Cmts.User\") \
         (effects (font (size 0.75 0.75) (thickness 0.11))))"
    );
    for (i, x) in xs.iter().enumerate() {
        for (number, side) in [(2 * i + 1, "F"), (2 * i + 2, "B")] {
            // They end 3.80 mm from the end of the board.
            let _ = write!(
                text,
                "(pad \"{number}\" connect rect (at {} {}) (size 0.55 2.8) \
                 (layers \"{side}.Cu\" \"{side}.Mask\"))",
                mm(*x),
                mm(-3.8 + 2.8 / 2.0)
            );
        }
    }
    page.add(&text);
    (name, page.write())
}

pub(crate) fn micro_mate() -> Vec<(String, String)> {
    // The end of the pads away from the tabs, all from the first to the last pad, the same with a lock, and
    // the body: how far it reaches at both sides, and how much longer than its contacts it is.
    let kinds = [
        ("S-V", "Vertical", "upright", (2.7, 4.2), [-1.7, 2.15], 2.0),
        ("SV-L", "Vertical_Latch", "upright, with a lock", (2.925, 4.25), [-2.325, 2.125], 2.4),
        ("S-RA", "Horizontal", "lying", (-2.875, 5.55), [-2.475, 2.475], 2.0),
        ("SH-L", "Horizontal_Latch", "lying, with a lock", (-3.55, 5.5), [-2.6, 2.6], 2.4),
    ];
    let mut out = Vec::new();
    for (kind, word, how, (end, all), [top, bottom], more) in kinds {
        let side = f64::signum(end);
        for count in 2..=20 {
            let xs = row(count, 0);
            let mut pads: Vec<Pad> = (xs.iter().enumerate())
                .map(|(i, &x)| pad(i + 1, (x, end - side * 1.55 / 2.0), (0.6, 1.55)))
                .collect();
            let tab = (xs[count - 1] + 0.9 + 0.8 / 2.0, end - side * (all - 1.8 / 2.0));
            pads.extend([-1.0, 1.0].map(|s| Pad {
                number: "MP".to_owned(),
                at: (s * tab.0, tab.1),
                size: (0.8, 1.8),
                hole: None,
            }));
            let half = (count as f64 + more) / 2.0;
            out.push(
                Plug {
                    library: "Connector_Samtec_MicroMate",
                    name: format!(
                        "Samtec_T1M-{count:02}-X-{kind}_1x{count:02}-1MP_P1.0mm_Terminal_{word}"
                    ),
                    about: format!(
                        "Header for a cable, Samtec T1M-{count:02}-{kind}, {count} contacts, 1 mm pitch, {how}"
                    ),
                    tags: "samtec micro mate cable header",
                    body: [(-half, top), (half, bottom)],
                    pads,
                    has_model: false,
                    key: 0.0,
                }
                .file(),
            );
        }
    }
    out
}

/// UMPT and UMPS: blades for power from board to board.
pub(crate) fn micro_power() -> Vec<(String, String)> {
    // How wide the pads are, how much longer than its contacts the body is, and how wide; how far beyond
    // the last contact the holes of the tabs are, where they are at the left and at the right, and the
    // openings for the paste that fills them: how far beyond the contact, and where.
    let kinds = [
        (
            "UMPT",
            "Terminal",
            "Blades",
            1.25,
            7.3,
            7.6,
            3.85,
            [-1.2, -1.7],
            3.85,
            [-1.54, -2.04],
            2.68,
        ),
        (
            "UMPS",
            "Socket",
            "Socket",
            1.3,
            5.05,
            6.2,
            2.0,
            [-1.5, -1.0],
            2.725,
            [-1.89, -0.89 - 0.5],
            2.78,
        ),
    ];
    let mut out = Vec::new();
    for (kind, word, what, wide, more, deep, tab, left, open, paste, apart) in kinds {
        for count in 2..=10 {
            let xs: Vec<f64> = row(count, 0).iter().map(|x| x * 2.0).collect();
            let end = xs[count - 1];
            for is_welded in [false, true] {
                let mut pads: Vec<Pad> = xs
                    .iter()
                    .enumerate()
                    .map(|(i, &x)| pad(i + 1, (x, 0.0), (wide, 3.5)))
                    .collect();
                if is_welded {
                    for (side, i) in [(-1.0, 0), (1.0, 1)] {
                        for y in [left[i], left[i] + 2.0] {
                            pads.push(Pad {
                                number: "MP".to_owned(),
                                at: (side * (end + tab), y),
                                size: (1.3, 1.3),
                                hole: Some(0.8),
                            });
                        }
                        for y in [paste[i], paste[i] + apart] {
                            pads.push(Pad::paste((side * (end + open), y), (2.45, 2.28)));
                        }
                    }
                }
                let half = end + more / 2.0 + 1.0;
                let (weld, tabs, end, held) = match is_welded {
                    true => ("-W", "-1MP", "_WeldTab", ", with tabs to solder"),
                    false => ("", "", "", ""),
                };
                out.push(
                    Plug {
                        library: "Connector_Samtec_MicroPower",
                        name: format!(
                            "Samtec_{kind}-{count:02}-XX.X-X-V-S{weld}_1x{count:02}{tabs}_P2.0mm_{word}{end}"
                        ),
                        about: format!(
                            "{what} for power from board to board, Samtec {kind}-{count:02}, {count} contacts, \
                             2 mm pitch{held}"
                        ),
                        tags: "samtec mpower board to board power",
                        body: [(-half, -deep / 2.0), (half, deep / 2.0)],
                        pads,
                        has_model: false,
                        key: 0.0,
                    }
                    .file(),
                );
            }
        }
    }
    out
}
