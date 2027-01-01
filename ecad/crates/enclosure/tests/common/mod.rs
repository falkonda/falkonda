//! A small device: a board with plugs, a button, a lamp and a screen, and a case for it as a STEP file.
#![allow(dead_code)]

use earcut::Earcut;
use ecad_board::Board;
use ecad_compute::Compute;
use ecad_enclosure::{Case, Fitted, Found, Meeting, Want, meetings, seats, wants};
use ecad_roles::Roles;
use ecad_solid::{Material, Piece, Solid};
use ecad_space::{Finder, Shelf, Space};

pub mod set;

pub type P2 = [f64; 2];
pub type P3 = [f64; 3];

/// A hole of a wall: its middle, its size and how round its corners are.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub at: P2,
    pub size: P2,
    pub round: f64,
}

impl Hole {
    pub fn ring(&self) -> Vec<P2> {
        let [w, h] = self.size.map(|v| v / 2.0);
        let r = self.round.min(w).min(h);
        if r < 0.01 {
            return [[-w, -h], [w, -h], [w, h], [-w, h]].map(|[x, y]| [self.at[0] + x, self.at[1] + y]).to_vec();
        }
        let mut out: Vec<P2> = Vec::new();
        for (cx, cy, from) in [(w - r, h - r, 0.0), (r - w, h - r, 90.0), (r - w, r - h, 180.0), (w - r, r - h, 270.0)] {
            for n in 0..=8 {
                let a = f64::to_radians(from + 90.0 * f64::from(n) / 8.0);
                let p = [self.at[0] + cx + r * a.cos(), self.at[1] + cy + r * a.sin()];
                if out.iter().all(|o| (o[0] - p[0]).hypot(o[1] - p[1]) > 1e-3) {
                    out.push(p);
                }
            }
        }
        out
    }
}

pub fn circle(at: P2, wide: f64) -> Hole {
    Hole { at, size: [wide; 2], round: wide / 2.0 }
}

pub fn slab(low: P2, high: P2) -> Hole {
    Hole { at: [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0], size: [high[0] - low[0], high[1] - low[1]], round: 0.0 }
}

/// A plate with holes: `at` puts a point of its plane, and one so far above it, into space.
pub fn plate(outline: &Hole, holes: &[Hole], from: f64, to: f64, at: impl Fn(P2, f64) -> P3, color: [f32; 3]) -> Solid {
    let rings: Vec<Vec<P2>> = std::iter::once(outline.ring()).chain(holes.iter().map(Hole::ring)).collect();
    let flat: Vec<P2> = rings.concat();
    let mut starts = Vec::new();
    let mut count = 0;
    for r in &rings {
        starts.push(count as u32);
        count += r.len();
    }
    let mut cut: Vec<u32> = Vec::new();
    Earcut::new().earcut(flat.iter().copied(), &starts[1..], &mut cut);
    let mut points: Vec<[f32; 3]> = Vec::new();
    for high in [from, to] {
        points.extend(flat.iter().map(|p| at(*p, high).map(|v| v as f32)));
    }
    let n = flat.len() as u32;
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for t in cut.chunks(3) {
        let [a, b, c] = [flat[t[0] as usize], flat[t[1] as usize], flat[t[2] as usize]];
        let left = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0;
        let [i, j, k] = if left { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] };
        triangles.extend([[i + n, j + n, k + n], [i, k, j]]);
    }
    for (ring, start) in rings.iter().zip(&starts) {
        let is_outer = *start == 0;
        for i in 0..ring.len() as u32 {
            let (a, b) = (start + i, start + (i + 1) % ring.len() as u32);
            // All rings run to the left, so walls of holes are the other way round.
            let (a, b) = if is_outer { (a, b) } else { (b, a) };
            triangles.extend([[a, b, b + n], [a, b + n, a + n]]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; points.len()];
    Solid { pieces: vec![Piece { material: Material::of(color, 1.0), points, normals, triangles }], warnings: Vec::new() }
}

/// A box.
pub fn block(low: P3, high: P3) -> Solid {
    plate(&slab([low[0], low[1]], [high[0], high[1]]), &[], low[2], high[2], |p, z| [p[0], p[1], z], [0.2; 3])
}

pub fn step(pieces: &[(String, Solid)]) -> String {
    ecad_step::write_all(&[], pieces, "case", "2026-12-31T00:00:00", Default::default()).text
}

pub fn case_of(pieces: &[(&str, Solid)]) -> Case {
    let own: Vec<(String, Solid)> = pieces.iter().map(|(n, s)| ((*n).to_owned(), s.clone())).collect();
    Case::read("case.step", step(&own).as_bytes()).unwrap()
}

/// The board is 60 × 40 mm, and these stand on it, `y` up from the lower left corner.
pub const BOARD: P2 = [60.0, 40.0];
pub const HOLES: [P2; 4] = [[3.5, 3.5], [56.5, 3.5], [56.5, 36.5], [6.5, 36.5]];

pub fn footprint(lib: &str, name: &str, at: P2, turn: f64, body: [f64; 4], high: f64, pads: &str) -> String {
    let [a, b, c, d] = body;
    format!(
        "(footprint \"{lib}\" (layer \"F.Cu\") (at {} {} {turn}) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.Fab\")) \
         (property \"Height\" \"{high} mm\" (at 0 0) (layer \"F.Fab\")) \
         (fp_rect (start {a} {b}) (end {c} {d}) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\")) {pads})",
        at[0],
        BOARD[1] - at[1]
    )
}

const TWO: &str = "(pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\"))";

pub fn board_with(footprints: &[String]) -> Board {
    Board::parse(text_with(footprints)).unwrap()
}

pub fn text_with(footprints: &[String]) -> String {
    let holes = HOLES.iter().enumerate().map(|(i, h)| {
        format!(
            "(footprint \"MountingHole:MountingHole_3.2mm_M3\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"H{}\" (at 0 0) (layer \"F.Fab\")) \
             (pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))",
            h[0],
            BOARD[1] - h[1],
            i + 1
        )
    });
    format!(
        "(kicad_pcb (version 20241229) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) \
         (35 \"F.Fab\" user)) (net 0 \"\") {} {} (gr_rect (start 0 0) (end {} {}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))",
        holes.collect::<String>(),
        footprints.concat(),
        BOARD[0],
        BOARD[1]
    )
}

/// The board of the device. Every plug ends at the edge of the board.
pub fn board() -> Board {
    board_with(&parts())
}

pub fn parts() -> Vec<String> {
    let edge = |lib: &str, name: &str, at: P2, turn: f64, wide: f64, deep: f64, high: f64| {
        // The socket opens to the bottom of its footprint, with its pads behind.
        let pads = format!("(pad \"1\" smd rect (at -1 {0}) (size 1 1) (layers \"F.Cu\")) (pad \"2\" smd rect (at 1 {0}) (size 1 1) (layers \"F.Cu\"))", -deep + 0.6);
        footprint(lib, name, at, turn, [-wide / 2.0, -deep, wide / 2.0, 0.0], high, &pads)
    };
    let above = |lib: &str, name: &str, at: P2, wide: f64, deep: f64, high: f64| footprint(lib, name, at, 0.0, [-wide / 2.0, -deep / 2.0, wide / 2.0, deep / 2.0], high, TWO);
    vec![
        edge("Own:USB_C_Receptacle_Horizontal", "J1", [0.0, 20.0], -90.0, 8.94, 7.3, 3.2),
        edge("Own:USB_A_Horizontal", "J2", [60.0, 20.0], 90.0, 13.1, 14.0, 5.7),
        edge("Own:Jack_3.5mm_Horizontal", "J3", [20.0, 0.0], 0.0, 6.0, 12.0, 5.0),
        edge("Own:USB_Micro-B_Horizontal", "J4", [40.0, 0.0], 0.0, 7.5, 5.0, 2.8),
        above("Button_Switch_SMD:SW_SPST_Own", "SW1", [15.0, 32.0], 3.5, 3.5, 12.0),
        above("LED_THT:LED_Own", "D1", [25.0, 32.0], 3.0, 3.0, 9.0),
        above("Own:OLED_Display", "DS1", [42.0, 28.0], 14.0, 10.0, 9.4),
    ]
}

/// An opening: which part it is for, where its middle is in its wall, and the size of what goes through.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub of: &'static str,
    /// Which wall: left, right, front, back or lid.
    pub wall: usize,
    pub at: P2,
    pub size: P2,
    pub round: f64,
}

/// The floor of the case is at zero, its walls are 2 mm thick, and the board lies on posts of 5 mm.
pub const WALL: f64 = 2.0;
pub const FLOOR: f64 = 2.0;
pub const POST: f64 = 5.0;
pub const TOP: f64 = FLOOR + POST + 1.6;
pub const INNER: f64 = TOP + 10.2;
/// Air around the board.
pub const AIR: f64 = 0.4;

/// Openings that are right. Walls count to the right as one sees them from outside, but in the coordinates of the board.
pub fn openings() -> [Opening; 7] {
    [
        Opening { of: "J1", wall: 0, at: [20.0, TOP + 1.6], size: [12.35, 6.5], round: 2.6 },
        Opening { of: "J2", wall: 1, at: [20.0, TOP + 2.85], size: [16.0, 8.0], round: 1.5 },
        Opening { of: "J3", wall: 2, at: [20.0, TOP + 2.5], size: [8.0, 8.0], round: 4.0 },
        Opening { of: "J4", wall: 2, at: [40.0, TOP + 1.4], size: [10.6, 8.5], round: 1.5 },
        Opening { of: "SW1", wall: 4, at: [15.0, 32.0], size: [3.5, 3.5], round: 0.0 },
        Opening { of: "D1", wall: 4, at: [25.0, 32.0], size: [3.0, 3.0], round: 1.5 },
        Opening { of: "DS1", wall: 4, at: [42.0, 28.0], size: [12.0, 8.0], round: 0.0 },
    ]
}

/// The bodies of the case, with these openings, all with so much room at each side.
pub fn bodies(openings: &[Opening], room: f64) -> Vec<(&'static str, Solid)> {
    let [w, d] = BOARD;
    let (low, high) = (-AIR - WALL, AIR + WALL);
    let grey = [0.3; 3];
    let of = |wall: usize| -> Vec<Hole> {
        let own = openings.iter().filter(|o| o.wall == wall);
        own.map(|o| Hole { at: o.at, size: o.size.map(|v| v + 2.0 * room), round: if o.round > 0.0 { o.round + room } else { 0.0 } }).collect()
    };
    let posts = HOLES.map(|h| plate(&circle(h, 6.0), &[circle(h, 2.6)], FLOOR - 0.01, FLOOR + POST, |p, z| [p[0], p[1], z], grey));
    let side = |from: f64, to: f64| slab([from, FLOOR], [to, INNER]);
    let mut out = vec![
        ("floor", plate(&slab([low, low], [w + high, d + high]), &[], 0.0, FLOOR, |p, z| [p[0], p[1], z], grey)),
        ("left wall", plate(&side(low, d + high), &of(0), low, -AIR, |p, x| [x, p[0], p[1]], grey)),
        ("right wall", plate(&side(low, d + high), &of(1), w + AIR, w + high, |p, x| [x, p[0], p[1]], grey)),
        // Seen from the other side, so that they are not inside out.
        ("front wall", plate(&side(-AIR, w + AIR), &of(2), low, -AIR, |p, y| [p[0], y, p[1]], grey)),
        ("back wall", plate(&side(-AIR, w + AIR), &of(3), d + AIR, d + high, |p, y| [p[0], y, p[1]], grey)),
        ("lid", plate(&slab([low, low], [w + high, d + high]), &of(4), INNER, INNER + WALL, |p, z| [p[0], p[1], z], grey)),
    ];
    out.extend(posts.into_iter().map(|p| ("post", p)));
    out
}

/// The same, turned a quarter to the left around z and shifted, as cases are never drawn where the board is.
pub fn turned(mut all: Vec<(&'static str, Solid)>, shift: P3) -> Vec<(&'static str, Solid)> {
    for p in all.iter_mut().flat_map(|b| &mut b.1.pieces).flat_map(|p| &mut p.points) {
        *p = [-p[1] + shift[0] as f32, p[0] + shift[1] as f32, p[2] + shift[2] as f32];
    }
    all
}

pub struct Device {
    pub board: Board,
    pub roles: Roles,
    pub space: Space,
    pub shelf: Shelf,
}

impl Device {
    pub fn new(board: Board) -> Device {
        let roles = Roles::of(&board);
        let space = Space::new(&board, &mut Finder::default());
        let mut shelf = Shelf::new(None, Compute::new(Default::default()), || {});
        shelf.fetch(&board, &space);
        shelf.finish();
        Device { board, roles, space, shelf }
    }

    pub fn fitted(&self) -> Fitted<'_> {
        Fitted::new(&self.board, &self.roles, &self.space, &self.shelf)
    }
}

pub fn look(fitted: &Fitted, case: &Case) -> (Vec<Want>, Found, Vec<Meeting>) {
    let wants = wants(fitted);
    let found = seats(case, fitted, &wants).remove(0);
    let all = meetings(case, &found.seat, &wants, &found.own);
    (wants, found, all)
}

/// Writes the device into a folder, as `device.kicad_pcb` and `case.step`. The opening of its plug J4 is so far too far to
/// the right, and C1 is too tall for the lid.
pub fn write(folder: &std::path::Path, off: f64) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut parts = parts();
    let two = "(pad \"1\" smd rect (at -2 0) (size 2 2) (layers \"F.Cu\")) (pad \"2\" smd rect (at 2 0) (size 2 2) (layers \"F.Cu\"))";
    parts.push(footprint("Own:CP_Elec_6.3", "C1", [30.0, 18.0], 0.0, [-3.0, -3.0, 3.0, 3.0], 10.8, two));
    std::fs::write(folder.join("device.kicad_pcb"), text_with(&parts))?;
    write_case(&folder.join("case.step"), off)
}

/// Only its case.
pub fn write_case(file: &std::path::Path, off: f64) -> std::io::Result<()> {
    let mut openings = openings();
    openings[3].at[0] += off;
    let case: Vec<(String, Solid)> = turned(bodies(&openings, 0.5), [12.0, 3.0, 0.0]).into_iter().map(|(n, s)| (n.to_owned(), s)).collect();
    std::fs::write(file, step(&case))
}
