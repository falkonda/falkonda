//! What stands on the stage while a part is milled: the vise or the board with the block in it, the tool with its holder, and its ways.
use app_mill::{Kind, Machine, Side, Stuff, Tool};
use app_stage::mesh::corner;
use app_stage::{EdgeLine, Item, Mesh, Surface};
use kern_math::Vec3;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint { color: [f32; 3], metal: f32, rough: f32 }
const fn paint(c: u32, metal: f32, rough: f32) -> Paint { Paint { color: [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0], metal, rough } }
impl Paint {
    pub fn surface(self) -> Surface { Surface { color: self.color, metal: self.metal, rough: self.rough } }
    /// Only looked at: nothing cuts it, picks it or falls on it.
    pub fn item(self, m: Arc<Mesh>) -> Item { Item { surface: self.surface(), cut: false, cap: false, shadow: false, ghost: true, show_edges: false, ..Item::new(m) } }
}
/// The colours of the page. The block as it came is darker than the part, and what still has to go is warm: so it is seen what is finished.
pub struct Inks { pub raw: Paint, pub cut: Paint, vise: Paint, rest: Paint, board: Paint, edge: Paint, shank: Paint, holder: Paint, /** Through the material, and through the air. */ pub way: [f32; 4], pub air: [f32; 4] }
const fn ink(c: u32, a: f32) -> [f32; 4] { let p = paint(c, 0.0, 0.0); [p.color[0], p.color[1], p.color[2], a] }
static DAY: Inks = Inks { raw: paint(0x8d959c, 0.25, 0.62), cut: paint(0xd6a867, 0.1, 0.55), vise: paint(0x6f8494, 0.35, 0.5), rest: paint(0x9aa3aa, 0.5, 0.4), board: paint(0xdcd8cf, 0.0, 0.8), edge: paint(0xd9b54a, 0.8, 0.3), shank: paint(0xc3c8cc, 0.85, 0.28), holder: paint(0x4a5157, 0.6, 0.4), way: ink(0x1766c2, 1.0), air: ink(0xc0641d, 0.55) };
static NIGHT: Inks = Inks { raw: paint(0x7b838b, 0.25, 0.62), cut: paint(0xcf9f5d, 0.1, 0.55), vise: paint(0x566a79, 0.35, 0.5), rest: paint(0x7f888f, 0.5, 0.4), board: paint(0x8d8a83, 0.0, 0.8), edge: paint(0xd9b54a, 0.8, 0.3), shank: paint(0xc3c8cc, 0.85, 0.28), holder: paint(0x3f464c, 0.6, 0.4), way: ink(0x6fb1f5, 1.0), air: ink(0xe09a5b, 0.6) };
pub fn inks(dark: bool) -> &'static Inks { if dark { &NIGHT } else { &DAY } }
impl Inks {
    /// The finished part, in the colour of its material but always light.
    pub fn part(&self, s: &Stuff) -> Surface {
        match s.id { "brass" => paint(0xe3cf95, 0.45, 0.4), "wood" => paint(0xe6d2ab, 0.0, 0.7), "plastic" => paint(0xecebe6, 0.0, 0.5), "fibre" => paint(0xb9c0c2, 0.05, 0.5), "steel" | "iron" | "ti" => paint(0xd5d8db, 0.5, 0.4), _ => paint(0xe4e8ec, 0.45, 0.38) }.surface()
    }
}

/// A box with its twelve edges.
fn chest(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let at = |i: usize| Vec3::new(if i & 1 > 0 { hi[0] } else { lo[0] }, if i & 2 > 0 { hi[1] } else { lo[1] }, if i & 4 > 0 { hi[2] } else { lo[2] });
    let sides = [([0, 2, 3, 1], -Vec3::Z), ([4, 5, 7, 6], Vec3::Z), ([0, 1, 5, 4], -Vec3::Y), ([2, 6, 7, 3], Vec3::Y), ([0, 4, 6, 2], -Vec3::X), ([1, 3, 7, 5], Vec3::X)];
    let (mut v, mut tri) = (vec![], vec![]);
    for (f, (q, n)) in sides.iter().enumerate() { let k = v.len() as u32; v.extend(q.map(|i| corner(at(i), *n, f as u32))); tri.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]); }
    // the two sides that meet at each edge
    let of = |a: usize, b: usize| { let l: Vec<u32> = (0..6).filter(|f| sides[*f as usize].0.contains(&a) && sides[*f as usize].0.contains(&b)).collect(); [l[0], l[1]] };
    let edges = (0..8).flat_map(|a: usize| [1usize, 2, 4].into_iter().filter(move |b| a & b == 0).map(move |b| (a, a | b))).map(|(a, b)| EdgeLine { pts: vec![at(a), at(b)], sharp: true, faces: of(a, b) }).collect();
    Mesh::new(v, tri, 6, edges)
}
fn solid(p: Paint, lo: [f64; 3], hi: [f64; 3]) -> Item { Item { shadow: true, ghost: false, show_edges: true, edge_alpha: 0.4, ..p.item(Arc::new(chest(lo, hi))) } }

/// What holds the block on this side. Without a plan only the size of the part is known, and nothing holds it.
pub fn stands(s: Option<&Side>, q: &Inks) -> Vec<Item> {
    let Some(s) = s else { return vec![] };
    let [x0, y0, z0] = s.lo;
    let [x1, y1, _] = s.hi;
    let Some((a, b)) = s.jaws.first().zip(s.jaws.get(1)) else { return vec![solid(q.board, [x0 - 14.0, y0 - 14.0, z0 - 12.0], [x1 + 14.0, y1 + 14.0, z0])] };
    let foot = a.0[2];
    let mut l = vec![solid(q.vise, a.0, a.1), solid(q.vise, b.0, b.1), solid(q.vise, [a.0[0] + 6.0, a.0[1] - 10.0, foot - 14.0], [a.1[0] - 6.0, b.1[1] + 10.0, foot])];
    // on two bars it rests as high as it should
    let (front, back) = (a.1[1], b.0[1]);
    let thick = ((back - front) * 0.2).clamp(0.5, 5.0);
    for y in [front + 0.2, back - thick - 0.2] { l.push(solid(q.rest, [x0.max(a.0[0]) + 4.0, y, foot], [x1.min(a.1[0]) - 4.0, y + thick, z0])); }
    l
}

/// Something round, from its outline: distance from the axis and height, with a crease wherever two pieces meet.
fn turned(line: &[[f64; 2]]) -> Mesh {
    let (n, m) = (40u32, (line.len() as u32 - 1) * 2);
    let mut prof: Vec<([f64; 2], [f64; 2])> = vec![];
    for w in line.windows(2) { let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]]; let l = d[0].hypot(d[1]).max(1e-12); let out = [d[1] / l, -d[0] / l]; prof.extend([(w[0], out), (w[1], out)]); }
    let (mut v, mut tri) = (vec![], vec![]);
    for i in 0..=n { let (s, c) = (f64::from(i) / f64::from(n) * TAU).sin_cos(); for (p, o) in &prof { v.push(corner(Vec3::new(c * p[0], s * p[0], p[1]), Vec3::new(c * o[0], s * o[0], o[1]), 0)); } }
    for i in 0..n { for j in (0..m).step_by(2) { let (a, b) = (i * m + j, (i + 1) * m + j); tri.extend([[a, b, b + 1], [a, b + 1, a + 1]]); } }
    Mesh::bare(v, tri, 1, vec![])
}
/// A tool with its tip at 0: the edges, the shank, and the nut or holder of this machine, as the simulation takes them.
pub fn tool_mesh(t: &Tool, m: &Machine, q: &Inks) -> Vec<(Arc<Mesh>, Paint)> {
    let (r, top) = (t.d / 2.0, (t.flute + 2.0).ceil());
    let mut l = vec![[0.0, 0.0]];
    match t.kind {
        Kind::Flat => l.push([r, 0.0]),
        Kind::Ball => l.extend((1..=10).map(|i| { let (s, c) = (f64::from(i) / 10.0 * FRAC_PI_2).sin_cos(); [r * s, r - r * c] })),
        Kind::Point => l.extend([[app_mill::TIP, 0.0], [r, r - app_mill::TIP]]),
        Kind::Drill => l.push([r, t.d * app_mill::POINT]),
    }
    let from = l.last().map_or(0.0, |p| p[1]).max(t.flute);
    l.push([r, from]);
    let h = m.holder;
    let (hr, c) = (h[0] / 2.0, (h[0] * 0.06).min(2.0));
    vec![(Arc::new(turned(&l)), q.edge), (Arc::new(turned(&[[r, from], [r, top.max(from + 0.5)]])), q.shank), (Arc::new(turned(&[[0.0, top], [hr - c, top], [hr, top + c], [hr, top + h[1]], [0.0, top + h[1]]])), q.holder)]
}
pub fn ways_mesh(l: Vec<Vec<[f64; 3]>>) -> Mesh { Mesh::bare(vec![], vec![], 1, l.into_iter().filter(|l| l.len() > 1).map(|l| EdgeLine { pts: l.into_iter().map(|p| Vec3::new(p[0], p[1], p[2] + 0.02)).collect(), sharp: true, faces: [0, 0] }).collect()) }
/// The zero point and the ends of X, Y and Z.
pub fn axis(s: &Side) -> [Vec3; 4] {
    let o = Vec3::new(s.zero[0], s.zero[1], s.zero[2]);
    let l = ((s.hi[0] - s.lo[0]).max(s.hi[1] - s.lo[1]) * 0.22).clamp(8.0, 60.0);
    [o, o + Vec3::X * l, o + Vec3::Y * l, o + Vec3::Z * l * 0.8]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_has_twelve_edges_and_looks_outside() {
        let m = chest([0.0; 3], [2.0, 3.0, 4.0]);
        assert_eq!((m.edges.len(), m.tri.len()), (12, 12));
        for t in &m.tri { let [a, b, c] = t.map(|i| m.at(i)); let n = (b - a).cross(c - a); let q = m.v[t[0] as usize]; assert!(n.dot(Vec3::new(q[3].into(), q[4].into(), q[5].into())) > 0.0); }
    }
    #[test]
    fn round_things_look_outside() {
        let m = turned(&[[0.0, 0.0], [3.0, 0.0], [3.0, 5.0], [0.0, 5.0]]);
        for t in &m.tri { let [a, b, c] = t.map(|i| m.at(i)); let n = (b - a).cross(c - a); if n.norm() > 1e-9 { let q = m.v[t[0] as usize]; assert!(n.dot(Vec3::new(q[3].into(), q[4].into(), q[5].into())) > 0.0, "{t:?}"); } }
    }
}
