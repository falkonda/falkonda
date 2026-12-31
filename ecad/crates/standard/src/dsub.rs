//! D-sub connectors. The sheets of NorComp (182, 183), Adam Tech (DPL, HDL), Assmann (4955), Amphenol
//! (io_dsub, LxxxHD), Kycon (K66X), Conec and Spectrum Control agree on these numbers within 0.1 mm.

use crate::draw::{Page, Point, ROOM, mm};
use crate::plug::Pad;

/// How wide the flange is, how far apart the screws are, and how wide the shell is of pins and of sockets.
struct Shell {
    flange: f64,
    screws: f64,
    pins: f64,
    socket: f64,
    /// Contacts in two rows, and in three.
    normal: usize,
    dense: usize,
    /// From one contact to the next with three rows, and how far the middle of the first row is beside
    /// that of the screws.
    pitch: f64,
    beside: f64,
}

const SHELLS: [Shell; 4] = [
    Shell {
        flange: 30.81,
        screws: 24.99,
        pins: 16.92,
        socket: 16.33,
        normal: 9,
        dense: 15,
        pitch: 2.29,
        beside: 0.25,
    },
    Shell {
        flange: 39.14,
        screws: 33.32,
        pins: 25.25,
        socket: 24.66,
        normal: 15,
        dense: 26,
        pitch: 2.29,
        beside: 0.51,
    },
    Shell {
        flange: 53.04,
        screws: 47.04,
        pins: 38.96,
        socket: 38.38,
        normal: 25,
        dense: 44,
        pitch: 2.29,
        beside: 0.51,
    },
    Shell {
        flange: 69.32,
        screws: 63.5,
        pins: 55.42,
        socket: 54.84,
        normal: 37,
        dense: 62,
        pitch: 2.41,
        beside: 0.58,
    },
];

/// How the connector stands.
#[derive(Clone, Copy)]
enum Stand {
    /// Straight up, with holes for screws or without.
    Up { has_screws: bool },
    /// Over the edge of the board, from the last row to the edge, and to the front of the flange. The
    /// sheets give the second one, the name the first.
    Over { edge: f64, front: f64, has_housing: bool },
}

/// How far the shell stands out of the flange.
const OUT: f64 = 6.0;
/// How high the flange is, which is how deep the straight ones are.
const HIGH: f64 = 12.55;

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for shell in &SHELLS {
        for is_socket in [false, true] {
            let mut add = |is_dense: bool, rows: f64, stand: Stand| {
                out.push(draw(shell, is_socket, is_dense, rows, stand));
            };
            for has_screws in [false, true] {
                add(false, 2.84, Stand::Up { has_screws });
            }
            add(true, 1.98, Stand::Up { has_screws: true });
            for rows in [2.54, 2.84] {
                add(false, rows, Stand::Over { edge: 9.4, front: 10.4, has_housing: false });
            }
            // The longer one is that of Europe: 10.3 to 10.4 mm.
            for (edge, front) in [(7.7, 8.08), (9.9, 10.3)] {
                add(false, 2.84, Stand::Over { edge, front, has_housing: true });
            }
            add(true, 2.54, Stand::Over { edge: 8.35, front: 8.89, has_housing: true });
        }
    }
    out
}

fn draw(
    shell: &Shell,
    is_socket: bool,
    is_dense: bool,
    rows: f64,
    stand: Stand,
) -> (String, String) {
    let (count, pitch) = match is_dense {
        true => (shell.dense, shell.pitch),
        false => (shell.normal, 2.77),
    };
    // Contact 1 is at the left of pins and at the right of sockets.
    let side = if is_socket { -1.0 } else { 1.0 };
    let long = if is_dense { count.div_ceil(3) } else { count.div_ceil(2) };
    let mut pads: Vec<Pad> = (0..count)
        .map(|i| {
            let (row, x) = (i / long, (i % long) as f64);
            // The second row lies between the first, to the other side with three rows.
            let shift = match (row, is_dense) {
                (1, false) => 0.5,
                (1, true) => -0.5,
                _ => 0.0,
            };
            Pad {
                number: (i + 1).to_string(),
                at: (side * pitch * (x + shift), row as f64 * rows),
                size: (1.6, 1.6),
                hole: Some(1.0),
            }
        })
        .collect();
    let beside = if is_dense { shell.beside } else { 0.0 };
    let middle = side * ((long - 1) as f64 / 2.0 * pitch - beside);
    let (last, center) = if is_dense { (2.0 * rows, rows) } else { (rows, rows / 2.0) };
    let has_screws = match stand {
        Stand::Up { has_screws } => has_screws,
        Stand::Over { has_housing, .. } => has_housing,
    };
    if has_screws {
        pads.extend([-0.5, 0.5].map(|s| Pad {
            number: "SH".to_owned(),
            at: (middle + s * shell.screws, center),
            size: (4.0, 4.0),
            hole: Some(3.2),
        }));
    }

    let what = if is_socket { "Socket" } else { "Pins" };
    let dense = if is_dense { "-HD" } else { "" };
    let start = format!("DSUB-{count}{dense}_{what}");
    let (name, how) = match stand {
        Stand::Up { has_screws } => (
            format!(
                "{start}_Vertical_P{pitch}x{rows}mm{}",
                if has_screws { "_MountingHoles" } else { "" }
            ),
            format!("straight{}", if has_screws { ", with holes for screws" } else { "" }),
        ),
        Stand::Over { edge, has_housing, .. } => {
            let holes = last - center + edge;
            let housed = match has_housing {
                true => format!("_Housed_MountingHolesOffset{holes:.2}mm"),
                false => String::new(),
            };
            (
                format!("{start}_Horizontal_P{pitch}x{rows}mm_EdgePinOffset{edge:.2}mm{housed}"),
                format!(
                    "angled, the edge of the board {edge} mm in front of the last row{}",
                    if has_housing { ", with holes for its feet" } else { "" }
                ),
            )
        }
    };
    let about = format!(
        "D-sub {}, {count} contacts{}, {how}",
        if is_socket { "socket" } else { "plug" },
        if is_dense { " in 3 rows" } else { "" }
    );

    let half = shell.flange / 2.0;
    let wide = if is_socket { shell.socket } else { shell.pins } / 2.0;
    let [left, right] = [middle - half, middle + half];
    let (top, bottom, end) = match stand {
        Stand::Up { .. } => (center - HIGH / 2.0, center + HIGH / 2.0, center + HIGH / 2.0),
        Stand::Over { front, has_housing, .. } => {
            let front = last + front;
            // The housing reaches 12.4 mm back with two rows, and 16.3 mm with three.
            let back = match (has_housing, is_dense) {
                (false, _) => -1.1,
                (true, false) => (front - 12.4).min(-1.5),
                (true, true) => front - 16.3,
            };
            (back, front, front + OUT)
        }
    };
    let room = 0.5;
    let first = top.min(-0.8);
    // The mark stands above contact 1.
    let tip = first - 0.11 - 0.06 - ROOM / 2.0;
    let (y0, y1) = (tip - 0.4 - ROOM, end + room);
    let mut page =
        Page::part(&name, &about, "d-sub dsub sub-d vga serial connector", middle, [y0, y1]);
    let corners = |[(x0, y0), (x1, y1)]: [Point; 2]| [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    page.shape(&corners([(left - room, y0), (right + room, y1)]), 0.05, "F.CrtYd");
    page.shape(&corners([(left, top), (right, bottom)]), 0.1, "F.Fab");
    page.line((-0.5, top), (0.0, top + 0.7), 0.1, "F.Fab");
    page.line((0.0, top + 0.7), (0.5, top), 0.1, "F.Fab");
    let (a, b) = (left - 0.11, right + 0.11);
    match stand {
        Stand::Up { .. } => {
            page.shape(&corners([(a, top - 0.11), (b, bottom + 0.11)]), 0.12, "F.SilkS");
        }
        Stand::Over { edge, .. } => {
            let edge = last + edge;
            page.shape(&corners([(middle - wide, bottom), (middle + wide, end)]), 0.1, "F.Fab");
            page.line((left, edge), (right, edge), 0.1, "F.Fab");
            // Print ends before the edge.
            page.line((a, edge - 0.5), (a, top - 0.11), 0.12, "F.SilkS");
            page.line((a, top - 0.11), (b, top - 0.11), 0.12, "F.SilkS");
            page.line((b, top - 0.11), (b, edge - 0.5), 0.12, "F.SilkS");
            page.line((left - room, edge), (right + room, edge), 0.1, "Dwgs.User");
            page.add(&format!(
                "(fp_text user \"Edge of the board\" (at {} {}) (layer \"Dwgs.User\") \
                 (effects (font (size 0.8 0.8) (thickness 0.12))))",
                mm(middle),
                mm(edge - 0.8)
            ));
        }
    }
    page.fill(&[(0.0, tip), (-0.25, tip - 0.4), (0.25, tip - 0.4)], "F.SilkS");
    for pad in &pads {
        page.add(&pad.write(pad.number == "1"));
    }
    page.add(&format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Connector_Dsub.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    ));
    (name, page.write())
}
