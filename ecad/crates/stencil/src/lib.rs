//! A stencil for solder paste from a 3D printer: a thin plate with the openings, and a low wall around the board that
//! holds it in its place. Or the openings alone, for whoever cuts them out of foil.
//!
//! It is printed with the plate down, so that the side on which the paste is drawn gets as flat as the bed. One looks
//! at the side that will touch the board, which is why the openings of the front are mirrored there.

use earcut::Earcut;
use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Pt, format_mm};
use ecad_poly::{Corners, PolySet, Ring};
use std::fmt::Write;

const ERROR: Nm = 5_000;
/// The usual nozzle lays lines this wide, and nothing thinner can stand between two openings.
const LINE: Nm = 400_000;
/// Paste does not leave narrower openings of a printed stencil.
const NARROW: Nm = 300_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct How {
    pub is_back: bool,
    /// How thick the paste will lie.
    pub thick: Nm,
    /// Between the board and the wall around it.
    pub gap: Nm,
    /// How wide that wall is, or 0 for a flat plate.
    pub wall: Nm,
    /// How high it is, at most as high as the board is thick.
    pub high: Nm,
}

impl Default for How {
    fn default() -> How {
        How { is_back: false, thick: 200_000, gap: 200_000, wall: 5_000_000, high: 1_200_000 }
    }
}

/// What is on one side of a board.
#[derive(Clone, Debug)]
pub struct Stencil {
    how: How,
    /// Openings without what would hang free in them.
    openings: Vec<Ring>,
    /// The inside of the wall and its outside.
    inner: Vec<Ring>,
    outer: Vec<Ring>,
    /// Places between two openings that the usual printer can't print.
    pub thin: usize,
    /// Openings that paste hardly leaves.
    pub narrow: usize,
}

/// `None` if the board has no closed outline or no paste on this side.
pub fn stencil(board: &Board, how: How) -> Option<Stencil> {
    let area: PolySet = ecad_shape::closed::board_area(board, ERROR).area;
    let grown = |from: &PolySet, by: Nm| {
        let mut g = from.clone();
        g.inflate(by, Corners::RoundAll, ERROR);
        g
    };
    let outlines = |set: PolySet| set.polygons.into_iter().map(|p| p.outline).filter(|r| r.len() > 2).collect::<Vec<Ring>>();
    // Cut-outs of the board don't matter here: the plate goes over them.
    let whole = {
        let mut whole = PolySet::new();
        outlines(area).into_iter().for_each(|r| whole.push(r));
        whole
    };
    if whole.is_empty() {
        return None;
    }
    let mut paste = ecad_u3d::area_on(board, if how.is_back { Layer::B_PASTE } else { Layer::F_PASTE });
    // Pads that stand over the edge would open the wall.
    paste.intersect(&whole);
    let count = |by: Nm| outlines(grown(&paste, by)).len();
    let openings = outlines(paste.clone());
    if openings.is_empty() {
        return None;
    }
    let (thin, narrow) = (openings.len() - count(LINE / 2).min(openings.len()), openings.len() - count(-NARROW / 2).min(openings.len()));
    let inner = outlines(grown(&whole, how.gap.max(50_000)));
    let outer = outlines(grown(&whole, how.gap.max(50_000) + how.wall.max(1_000_000)));
    Some(Stencil { how, openings, inner, outer, thin, narrow })
}

impl Stencil {
    pub fn count(&self) -> usize {
        self.openings.len()
    }

    /// What to know before one prints it.
    pub fn says(&self) -> Vec<String> {
        let mut out = vec!["Print it as it lies, in layers of 0.1 mm, with thin walls allowed (\"detect thin walls\")".to_owned()];
        if self.thin > 0 {
            out.push(format!("{} walls between openings are thinner than 0.4 mm: a usual nozzle leaves them out, and the paste of these pads flows together", self.thin));
        }
        if self.narrow > 0 {
            out.push(format!("{} openings are narrower than 0.3 mm, where paste stays in a printed stencil. A factory cuts such ones out of steel", self.narrow));
        }
        out
    }

    /// Width and height of the whole plate.
    pub fn size(&self) -> [Nm; 2] {
        let r = ecad_geom::Rect::of(self.outer.iter().flatten().copied());
        [r.max.x - r.min.x, r.max.y - r.min.y]
    }

    /// For the program that prepares it for a 3D printer, in mm, as it has to lie on the bed.
    pub fn stl(&self, name: &str) -> Vec<u8> {
        let mut body = Body::default();
        let mm = |v: Nm| f64::from(v) / 1e6;
        let (top, rim) = (mm(self.how.thick), mm(self.how.thick + self.how.high));
        let corner = ecad_geom::Rect::of(self.outer.iter().flatten().copied());
        let is_back = self.how.is_back;
        let place = |p: &Pt| [mm(if is_back { p.x - corner.min.x } else { corner.max.x - p.x }), mm(corner.max.y - p.y)];
        // All rings run alike afterwards, counter-clockwise seen from above.
        let laid = |r: &Ring| {
            let mut r: Vec<[f64; 2]> = r.iter().map(place).collect();
            if area(&r) < 0.0 {
                r.reverse();
            }
            r
        };
        let [openings, inner, outer] = [&self.openings, &self.inner, &self.outer].map(|s| s.iter().map(laid).collect::<Vec<_>>());
        let has_wall = self.how.wall > 0;
        for o in &outer {
            let within = |all: &[Vec<[f64; 2]>]| all.iter().filter(|r| contains(o, r[0])).cloned().collect::<Vec<_>>();
            body.face(o, &within(&openings), 0.0, false);
            body.wall(o, 0.0, if has_wall { rim } else { top }, true);
            if has_wall {
                body.face(o, &within(&inner), rim, true);
            } else {
                body.face(o, &within(&openings), top, true);
            }
        }
        for o in &openings {
            body.wall(o, 0.0, top, false);
        }
        if has_wall {
            for i in &inner {
                let within: Vec<_> = openings.iter().filter(|r| contains(i, r[0])).cloned().collect();
                body.face(i, &within, top, true);
                body.wall(i, top, rim, false);
            }
        }
        body.stl(name)
    }

    /// The openings and the edge of the board as lines in true size, seen from above, for a cutter or a laser.
    pub fn svg(&self) -> String {
        let r = ecad_geom::Rect::of(self.inner.iter().flatten().copied());
        let [w, h] = [r.max.x - r.min.x, r.max.y - r.min.y].map(format_mm);
        let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" fill=\"none\" stroke-width=\"0.05\">\n");
        for (rings, color) in [(&self.inner, "blue"), (&self.openings, "red")] {
            for ring in rings {
                let x = |p: &Pt| if self.how.is_back { r.max.x - p.x } else { p.x - r.min.x };
                let points: Vec<String> = ring.iter().map(|p| format!("{},{}", format_mm(x(p)), format_mm(p.y - r.min.y))).collect();
                let _ = writeln!(out, "<polygon points=\"{}\" stroke=\"{color}\"/>", points.join(" "));
            }
        }
        out.push_str("</svg>\n");
        out
    }
}

fn area(r: &[[f64; 2]]) -> f64 {
    r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

fn contains(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let crosses = |(a, b): (&[f64; 2], &[f64; 2])| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
    ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| crosses((a, b))).count() % 2 == 1
}

/// Triangles that close around a body.
#[derive(Default)]
struct Body(Vec<[[f32; 3]; 3]>);

impl Body {
    fn face(&mut self, outline: &[[f64; 2]], holes: &[Vec<[f64; 2]>], z: f64, is_up: bool) {
        let mut points = outline.to_vec();
        let mut starts = Vec::new();
        for h in holes {
            starts.push(points.len() as u32);
            points.extend(h);
        }
        // It leaves out points that lie on a straight line, and then the faces don't meet the walls there. So it gets
        // everything bent by a hundredth of a micrometre on a board of 100 mm.
        let bent: Vec<[f64; 2]> = points.iter().map(|[x, y]| [x + y * y * 1e-9, y + x * x * 1e-9]).collect();
        let mut cut: Vec<u32> = Vec::new();
        Earcut::new().earcut(bent.iter().copied(), &starts, &mut cut);
        for t in cut.as_chunks::<3>().0 {
            let is_left = {
                let [a, b, c] = t.map(|i| bent[i as usize]);
                (b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0])
            };
            let [a, b, c] = t.map(|i| points[i as usize]);
            let all = if is_left == is_up { [a, b, c] } else { [a, c, b] };
            self.0.push(all.map(|p| [p[0] as f32, p[1] as f32, z as f32]));
        }
    }

    /// Along a ring that runs counter-clockwise, seen from outside or from inside.
    fn wall(&mut self, ring: &[[f64; 2]], low: f64, high: f64, is_outside: bool) {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = if is_outside { (a, b) } else { (b, a) };
            let [al, bl, bh, ah] = [(a, low), (b, low), (b, high), (a, high)].map(|(p, z)| [p[0] as f32, p[1] as f32, z as f32]);
            self.0.extend([[al, bl, bh], [al, bh, ah]]);
        }
    }

    fn stl(&self, name: &str) -> Vec<u8> {
        // The first 80 bytes are free, but may not begin with `solid`.
        let mut out = format!("{MARK} for {name}").into_bytes();
        out.resize(80, b' ');
        out.extend((self.0.len() as u32).to_le_bytes());
        for t in &self.0 {
            let [u, v] = [1, 2].map(|i: usize| [0, 1, 2].map(|k: usize| t[i][k] - t[0][k]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let long = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-20);
            let numbers = n.iter().map(|v| v / long).chain(t.iter().flatten().copied());
            out.extend(numbers.flat_map(f32::to_le_bytes));
            out.extend([0, 0]);
        }
        out
    }
}

/// How each file begins, so that one of ours can be told from others.
pub const MARK: &str = "Falkonda stencil";

