//! Printed parts as slabs that lie on each other. Each edge of a slab is either exactly above one of the slab below or
//! well inside it, so their surface closes without a gap, and nothing hangs in the air while it is printed.

use ecad_geom::{Nm, Pt};
use ecad_poly::{Corners, PolySet};
use ecad_solid::{Material, Piece, Solid};
use std::collections::HashMap;

pub(crate) const ERROR: Nm = 8_000;
/// So far a slab stands out under the next one where their edges would touch in only some places.
const STEP: Nm = 50_000;

/// From one height to another, in millimetres.
#[derive(Clone, PartialEq, Debug)]
pub struct Slab {
    pub z: [f64; 2],
    pub area: PolySet,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Printed {
    /// Also the name of its file.
    pub name: &'static str,
    /// From below to above, where it belongs in the frame.
    pub slabs: Vec<Slab>,
    /// Whether it lies on its upper side while it is printed.
    pub is_turned: bool,
}

/// Triangles that share their corners, in nanometres, so that whether it is closed can be counted.
struct Mesh {
    points: Vec<[i64; 3]>,
    known: HashMap<[i64; 3], u32>,
    triangles: Vec<[u32; 3]>,
}

impl Mesh {
    fn point(&mut self, p: Pt, z: f64) -> u32 {
        let key = [i64::from(p.x), i64::from(p.y), (z * 1e6).round() as i64];
        *self.known.entry(key).or_insert_with(|| {
            self.points.push(key);
            self.points.len() as u32 - 1
        })
    }

    fn face(&mut self, area: &PolySet, z: f64, is_up: bool) {
        for p in &area.polygons {
            let all: Vec<Pt> = p.rings().flatten().copied().collect();
            let mut at = 0;
            let starts: Vec<u32> = p.rings().map(|r| { at += r.len(); at as u32 }).take(p.holes.len()).collect();
            let mut corners: Vec<u32> = Vec::new();
            earcut::Earcut::new().earcut(all.iter().map(|p| [f64::from(p.x), f64::from(p.y)]), &starts, &mut corners);
            for t in corners.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| all[i as usize]);
                let d = |v: i32, w: i32| i128::from(v) - i128::from(w);
                let turn = d(b.x, a.x) * d(c.y, a.y) - d(b.y, a.y) * d(c.x, a.x);
                let [a, b, c] = [a, b, c].map(|p| self.point(p, z));
                self.triangles.push(if (turn > 0) == is_up { [a, b, c] } else { [a, c, b] });
            }
        }
    }

    fn walls(&mut self, area: &PolySet, [low, high]: [f64; 2]) {
        for p in &area.polygons {
            for (k, ring) in p.rings().enumerate() {
                // The body lies to the left of each edge.
                let is_left = (ecad_poly::ring_area(ring) > 0.0) == (k == 0);
                for (i, &a) in ring.iter().enumerate() {
                    let b = ring[(i + 1) % ring.len()];
                    let (a, b) = if is_left { (a, b) } else { (b, a) };
                    let [al, bl, bh, ah] = [(a, low), (b, low), (b, high), (a, high)].map(|(p, z)| self.point(p, z));
                    self.triangles.extend([[al, bl, bh], [al, bh, ah]]);
                }
            }
        }
    }
}

fn without(a: &PolySet, b: &PolySet) -> PolySet {
    let mut a = a.clone();
    a.subtract(b);
    a
}

impl Printed {
    /// `slabs` from the one that is printed first. Each of them gets what the next one stands on, and then `holes` go
    /// through those that they name by their heights.
    pub(crate) fn new(name: &'static str, mut slabs: Vec<Slab>, is_turned: bool) -> Printed {
        slabs.iter_mut().for_each(|s| s.area.simplify());
        for i in (1..slabs.len()).rev() {
            let (below, above) = slabs.split_at_mut(i);
            let (below, above) = (&mut below[i - 1].area, &above[0].area);
            if *below != *above {
                let mut wide = above.clone();
                wide.inflate(STEP, Corners::ChamferAcute, ERROR);
                below.union(&wide);
            }
        }
        if is_turned {
            slabs.reverse();
        }
        Printed { name, slabs, is_turned }
    }

    /// Cuts the same out of all slabs.
    pub(crate) fn cut(&mut self, holes: &PolySet) {
        self.slabs.iter_mut().for_each(|s| s.area.subtract(holes));
    }

    fn mesh(&self) -> Mesh {
        let mut out = Mesh { points: Vec::new(), known: HashMap::new(), triangles: Vec::new() };
        let none = PolySet::new();
        for (i, s) in self.slabs.iter().enumerate() {
            out.walls(&s.area, s.z);
            let below = if i == 0 { &none } else { &self.slabs[i - 1].area };
            let above = self.slabs.get(i + 1).map_or(&none, |s| &s.area);
            out.face(&without(&s.area, below), s.z[0], false);
            out.face(&without(&s.area, above), s.z[1], true);
        }
        out.triangles.retain(|[a, b, c]| a != b && b != c && a != c);
        out
    }

    /// Whether its surface has no gap and no edge with more than two faces, and encloses something.
    pub fn is_closed(&self) -> bool {
        let mesh = self.mesh();
        let mut edges: HashMap<[u32; 2], i32> = HashMap::new();
        for t in &mesh.triangles {
            for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                *edges.entry([a, b]).or_default() += 1;
            }
        }
        !edges.is_empty() && edges.iter().all(|([a, b], n)| *n == 1 && edges.get(&[*b, *a]) == Some(&1)) && self.volume() > 0.0
    }

    /// In cubic centimetres.
    pub fn volume(&self) -> f64 {
        self.slabs.iter().map(|s| s.area.area() * 1e-12 * (s.z[1] - s.z[0])).sum::<f64>() * 1e-3
    }

    /// How many pieces it falls into: one, or something is loose.
    pub fn pieces(&self) -> usize {
        // Slabs only get smaller in the order of printing, so the first one tells.
        let first = if self.is_turned { self.slabs.last() } else { self.slabs.first() };
        first.map_or(0, |s| s.area.polygons.len())
    }

    /// How much of a slab hangs over the one below it, in mm², while it is printed.
    pub fn hangs(&self) -> f64 {
        let mut all: Vec<&PolySet> = self.slabs.iter().map(|s| &s.area).collect();
        if self.is_turned {
            all.reverse();
        }
        all.windows(2).map(|w| without(w[1], w[0]).area() * 1e-12).sum()
    }

    /// Where it belongs in the frame: x to the right, y up, and zero at the lower side of the board.
    pub fn solid(&self, color: [f32; 3]) -> Solid {
        let mesh = self.mesh();
        let mut piece = Piece { material: Material::of(color, 1.0), ..Piece::default() };
        for t in &mesh.triangles {
            let p = t.map(|i| mesh.points[i as usize].map(|v| (v as f64 * 1e-6) as f32));
            let normal = ecad_space::vector::normal(ecad_space::vector::cross(ecad_space::vector::sub(p[1], p[0]), ecad_space::vector::sub(p[2], p[0])));
            let first = piece.points.len() as u32;
            piece.points.extend(p);
            piece.normals.extend([normal; 3]);
            piece.triangles.push([first, first + 1, first + 2]);
        }
        Solid { pieces: vec![piece], warnings: Vec::new() }
    }

    /// For the program of the printer: it lies as it is printed, with its first corner at zero.
    pub fn stl(&self) -> Vec<u8> {
        let mesh = self.mesh();
        let turned = |[x, y, z]: [i64; 3]| if self.is_turned { [x, -y, -z] } else { [x, y, z] };
        let points: Vec<[i64; 3]> = mesh.points.iter().map(|p| turned(*p)).collect();
        let least: [i64; 3] = std::array::from_fn(|k| points.iter().map(|p| p[k]).min().unwrap_or(0));
        let mut out = vec![0u8; 80];
        let title = format!("Falkonda test frame: {}", self.name);
        out[..title.len()].copy_from_slice(title.as_bytes());
        out.extend((mesh.triangles.len() as u32).to_le_bytes());
        for t in &mesh.triangles {
            out.extend([0u8; 12]);
            for i in t {
                let p = points[*i as usize];
                (0..3).for_each(|k| out.extend((((p[k] - least[k]) as f64 * 1e-6) as f32).to_le_bytes()));
            }
            out.extend([0u8; 2]);
        }
        out
    }

    /// In millimetres.
    pub fn size(&self) -> [f64; 3] {
        let all = self.slabs.iter().fold(None, |r: Option<ecad_geom::Rect>, s| Some(r.map_or(s.area.bounds(), |r| r.union(s.area.bounds()))));
        let r = all.unwrap_or_default();
        let (low, high) = (self.slabs.first().map_or(0.0, |s| s.z[0]), self.slabs.last().map_or(0.0, |s| s.z[1]));
        [f64::from(r.max.x - r.min.x) * 1e-6, f64::from(r.max.y - r.min.y) * 1e-6, high - low]
    }
}
