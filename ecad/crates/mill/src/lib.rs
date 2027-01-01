//! A board from a small milling machine: gaps around the copper, holes, and the board cut out, as G-code.
//!
//! Everything is in plain moves that every control knows (GRBL, LinuxCNC, Mach3, Marlin), one file for each tool.

mod cut;
mod gcode;
mod holes;

pub use cut::{Side, isolate, left};
pub use holes::wires;

use ecad_board::Board;
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_poly::PolySet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct How {
    /// How wide the cutter for the copper cuts at its depth.
    pub cut: Nm,
    pub depth: Nm,
    /// How much copper goes away around each track, at least as wide as one cut.
    pub clear: Nm,
    /// Diameter of the cutter for the outline and large holes.
    pub edge: Nm,
    /// How deep that one goes at a time.
    pub step: Nm,
    /// Bridges that hold the board until it is broken out.
    pub tabs: usize,
    /// Largest drill. Wider holes are milled.
    pub drill: Nm,
    /// In mm a minute: across the copper, across the board, and into it.
    pub feeds: [u32; 3],
    /// Turns a minute.
    pub spindle: u32,
}

impl Default for How {
    fn default() -> Self {
        How {
            cut: 200_000,
            depth: 80_000,
            clear: 400_000,
            edge: 2_000_000,
            step: 600_000,
            tabs: 4,
            drill: 3_200_000,
            feeds: [300, 200, 60],
            spindle: 12_000,
        }
    }
}

/// The cutter goes along these, in the coordinates of the machine: millimetres, zero at the lower left corner of the
/// board as it lies there, and the surface at zero.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Run {
    /// Such as `front`, and what has to be in the spindle.
    pub name: String,
    pub tool: String,
    pub ways: Vec<Way>,
}

/// Goes down at the first point, along all others, and up again.
pub type Way = Vec<[f64; 3]>;

#[derive(Clone, PartialEq, Debug)]
pub struct File {
    /// What stands between the name of the board and `.nc`.
    pub name: String,
    pub tool: String,
    pub text: String,
    /// Without changing tools.
    pub minutes: f64,
}

/// Two nets that the cutter can't get between.
#[derive(Clone, PartialEq, Debug)]
pub struct Joined {
    pub side: Side,
    pub nets: [String; 2],
    pub at: Pt,
    pub gap: Nm,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Job {
    pub files: Vec<File>,
    pub runs: Vec<Run>,
    /// Boards with these don't work as they are.
    pub joined: Vec<Joined>,
    /// Nothing plates the holes, so a wire has to go through each of these.
    pub wires: usize,
    /// It is turned over for its back.
    pub both: bool,
    /// Inner layers can't be milled.
    pub inner: usize,
}

/// As in the files for other outlines.
const ERROR: Nm = 5_000;

/// Where the corner of the board is, and how its back lies when it is turned over like a page.
#[derive(Clone, Copy)]
struct Frame(Rect);

impl Frame {
    fn place(self, p: Pt, side: Side) -> [f64; 2] {
        let x = match side {
            Side::Front => p.x - self.0.min.x,
            Side::Back => self.0.max.x - p.x,
        };
        [f64::from(x) / 1e6, f64::from(self.0.max.y - p.y) / 1e6]
    }
}

/// `None` if the board has no closed outline.
pub fn job(board: &Board, how: &How) -> Option<Job> {
    let area: PolySet = ecad_shape::closed::board_area(board, ERROR).area;
    if area.is_empty() {
        return None;
    }
    let frame = Frame(area.bounds());
    let mut out = Job::default();
    let mut sides = Vec::new();
    for side in [Side::Front, Side::Back] {
        let (paths, joined) = isolate(board, side, how);
        if paths.is_empty() {
            continue;
        }
        sides.push(side);
        out.joined.extend(joined);
        let depth = -f64::from(how.depth) / 1e6;
        let way = |ring: &Vec<Pt>| ring.iter().chain(ring.first()).map(|p| frame.place(*p, side)).map(|[x, y]| [x, y, depth]).collect();
        let tool = format!("engraving bit that cuts {} mm wide at {} mm", ecad_geom::format_mm(how.cut), ecad_geom::format_mm(how.depth));
        out.runs.push(Run { name: side.word().to_owned(), tool, ways: paths.iter().map(way).collect() });
    }
    out.both = sides.len() == 2;
    // A board with copper only on its back lies with its back up all the time.
    let side = if sides == [Side::Back] { Side::Back } else { Side::Front };
    out.inner = board.layers.iter().filter(|l| l.layer.is_copper() && !l.layer.is_outer_copper()).count();
    out.wires = holes::wires(board);
    let pins = if out.both { beside(frame.0) } else { Vec::new() };
    out.runs.extend(holes::runs(board, how, &area, &pins, |p| frame.place(p, side)));
    out.runs.iter_mut().for_each(|r| gcode::in_order(&mut r.ways));
    out.runs.retain(|r| !r.ways.is_empty());
    out.files = out.runs.iter().map(|r| gcode::file(r, how)).collect();
    Some(out)
}

/// Two holes for pins, left and right of the board at half its height: turned over, each is where the other was.
fn beside(r: Rect) -> Vec<Pt> {
    let y = r.min.y / 2 + r.max.y / 2;
    vec![pt(r.min.x - 6_000_000, y), pt(r.max.x + 6_000_000, y)]
}

impl How {
    /// With a pointed bit: the deeper it goes, the wider it cuts, here up to the next hundredth of a millimetre.
    pub fn with_bit(self, degrees: f64, tip: f64) -> How {
        let wide = tip + 2.0 * f64::from(self.depth) / 1e6 * (degrees.clamp(0.0, 170.0) / 2.0).to_radians().tan();
        How { cut: ecad_geom::round((wide * 100.0 - 1e-6).ceil() * 1e4), ..self }
    }
}

impl Job {
    /// What one has to know before the machine starts.
    pub fn says(&self) -> Vec<String> {
        let mut all = Vec::new();
        if self.both {
            all.push("Front first, then the holes. The two holes of 3 mm beside the board are for pins: turn the board over left to right, and it lies right for its back. The outline comes last".to_owned());
        }
        if self.wires > 0 {
            let s = if self.wires == 1 { "1 via needs".to_owned() } else { format!("{} vias need", self.wires) };
            all.push(format!("Nothing plates the holes: {s} a wire, soldered on both sides"));
        }
        if self.inner > 0 {
            all.push(format!("{} inner layers can't be milled, so what they join stays open", self.inner));
        }
        all
    }
}
