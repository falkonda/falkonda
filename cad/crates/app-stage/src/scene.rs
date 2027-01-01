//! The things on the stage with their colours, and what the pointer finds among them.
use crate::cam::{Cam, Eye};
use crate::mesh::{Cut, Mesh, Ray};
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How a surface takes the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface { pub color: [f32; 3], pub metal: f32, pub rough: f32 }
impl Default for Surface { fn default() -> Self { Self { color: [0.80, 0.81, 0.825], metal: 0.55, rough: 0.42 } } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Mode { #[default] Normal = 0, /** See-through. */ Glass = 1, /** Stripes that show how smooth faces join. */ Stripes = 2, /** Colours by the angle to the pull direction. */ Draft = 3, /** Colours by the value of each corner. */ Values = 4, /** Reflections of long lamps that turn with the part, so that they stay where they are on it. */ Lines = 5 }

/// Colours laid over faces or edges: red, green, blue and how much. They fade in and out.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    pub now: Vec<[f32; 4]>, goal: Vec<[f32; 4]>, moving: bool, /** Something has a colour, or gets one. */ any: bool,
    /// Another number whenever `now` changes. No two states of any paint share one: whoever keeps the colours somewhere
    /// else (the graphics card does) sees from it alone whether they still hold, even when a new thing takes the place of an old one.
    pub turn: u64,
}

/// A number that was never given out before.
fn fresh() -> u64 { static NEXT: AtomicU64 = AtomicU64::new(1); NEXT.fetch_add(1, Ordering::Relaxed) }

impl Paint {
    fn sized(n: usize) -> Self { Self { now: vec![[0.0; 4]; n.max(1)], goal: vec![[0.0; 4]; n.max(1)], moving: false, any: false, turn: fresh() } }
    /// The colour that covers most, for something that shows in place of this.
    pub fn strongest(&self) -> [f32; 4] { self.goal.iter().copied().fold([0.0; 4], |a, c| if c[3] > a[3] { c } else { a }) }
    /// Nothing is coloured, and nothing fades any more.
    pub fn is_plain(&self) -> bool { !self.moving && !self.any }
    /// New colours; `at_once` skips the fading.
    pub fn set(&mut self, c: impl IntoIterator<Item = (usize, [f32; 4])>, at_once: bool) {
        let mut goal = vec![[0.0; 4]; self.goal.len()];
        for (i, c) in c { if let Some(g) = goal.get_mut(i) { *g = c; } }
        if at_once { self.now.clone_from(&goal); self.turn = fresh(); self.moving = false; } else if goal != self.goal { self.moving = true; }
        self.any = goal.iter().any(|c| c[3] > 0.0);
        self.goal = goal;
    }
    /// Goes on for `ms`. True while something still moves.
    fn step(&mut self, ms: f32) -> bool {
        if !self.moving { return false; }
        let k = 1.0 - (-ms / 45.0).exp();
        let mut far = false;
        for (c, g) in self.now.iter_mut().zip(&self.goal) {
            if g[3] > 0.0 && c[3] < 0.004 { c[..3].copy_from_slice(&g[..3]); }
            // what fades away keeps its colour
            for j in if g[3] > 0.0 { 0 } else { 3 }..4 { let d = g[j] - c[j]; if d.abs() > 0.003 { c[j] += d * k; far = true; } else { c[j] = g[j]; } }
        }
        self.turn = fresh();
        self.moving = far;
        far
    }
}

/// How a thing bends: a value and a movement, x, y, z, for each corner of its mesh, and the same for the places of all its lines, one after another.
#[derive(Debug)]
pub struct Bent { /** Different for every one ever made. */ pub id: u64, pub v: Vec<[f32; 4]>, pub lines: Vec<[f32; 4]> }
impl Bent { pub fn new(v: Vec<[f32; 4]>, lines: Vec<[f32; 4]>) -> Self { Self { id: fresh(), v, lines } } }

/// Surfaces of single faces, those that are not like the rest of the thing.
#[derive(Debug)]
pub struct Skins { /** Different for every one ever made. */ pub id: u64, /** By the number of the face. */ pub of: Vec<Option<Surface>> }
impl Skins {
    /// None if all faces are like the rest.
    pub fn new(of: Vec<Option<Surface>>) -> Option<Arc<Self>> { of.iter().any(Option::is_some).then(|| Arc::new(Self { id: fresh(), of })) }
}

/// One thing on the stage.
#[derive(Clone, Debug)]
pub struct Item {
    pub mesh: Arc<Mesh>, pub place: Transform, pub surface: Surface, pub skins: Option<Arc<Skins>>, pub mode: Mode,
    pub alpha: f32, /** Where `alpha` goes to. */ pub alpha_goal: f32, /** Steps back behind something else for a while: see-through, and the pointer takes others first. */ pub faint: bool,
    pub tint: [f32; 4], pub faces: Paint, pub edges: Paint,
    /// Colour of the edge lines instead of the usual one, and their width in logical pixels.
    pub ink: Option<[f32; 4]>, pub width: f32, pub edge_alpha: f32,
    pub show_edges: bool, pub visible: bool, /** Cut by the section plane. */ pub cut: bool, /** What is cut is hatched. */ pub cap: bool, pub shadow: bool,
    /// Cannot be picked.
    pub ghost: bool, /** Can be picked, but something else shows what is there. */ pub veil: bool, /** Hidden edges shine through this much. */ pub hidden: f32,
    /// How it bends, how many times larger that is shown, and the values where the colours begin and end.
    pub bent: Option<Arc<Bent>>, pub swell: f32, pub low: f32, pub top: f32,
    /// Only these corners of its list of triangles are drawn. None = all.
    pub parts: Option<Vec<std::ops::Range<u32>>>,
}

impl Item {
    pub fn new(mesh: Arc<Mesh>) -> Self {
        let (f, e) = (Paint::sized(mesh.faces), Paint::sized(mesh.edges.len()));
        Self { mesh, place: Transform::IDENTITY, surface: Surface::default(), skins: None, mode: Mode::Normal, alpha: 1.0, alpha_goal: 1.0, faint: false, tint: [0.0; 4], faces: f, edges: e, ink: None, width: 1.25, edge_alpha: 1.0, show_edges: true, visible: true, cut: true, cap: true, shadow: true, ghost: false, veil: false, hidden: 0.0, bent: None, swell: 0.0, low: 0.0, top: 1.0, parts: None }
    }
    /// Another shape in the same place; its faces start without colours.
    pub fn set_mesh(&mut self, mesh: Arc<Mesh>) { (self.faces, self.edges) = (Paint::sized(mesh.faces), Paint::sized(mesh.edges.len())); (self.bent, self.skins, self.parts) = (None, None, None); self.mesh = mesh; }
    pub fn bounds(&self) -> Aabb3 {
        let b = self.mesh.bounds;
        if b.is_empty() || self.place == Transform::IDENTITY { return b; }
        // the same as the box around its eight corners, without moving each of them
        let (c, h) = (self.place.point(b.center()), b.size() / 2.0);
        let (x, y, z) = (self.place.vector(Vec3::X * h.x), self.place.vector(Vec3::Y * h.y), self.place.vector(Vec3::Z * h.z));
        let r = Vec3::new(x.x.abs() + y.x.abs() + z.x.abs(), x.y.abs() + y.y.abs() + z.y.abs(), x.z.abs() + y.z.abs() + z.z.abs());
        Aabb3 { min: c - r, max: c + r }
    }
    /// A ball around it: its middle and how far it reaches.
    fn ball(&self) -> (Point3, f64) {
        let b = self.mesh.bounds;
        let grown = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| self.place.vector(d).norm()).into_iter().fold(1.0, f64::max);
        (self.place.point(b.center()), b.size().norm() / 2.0 * grown * (1.0 + 1e-9) + 1e-6)
    }
    /// Whether a ray comes nearer to it than `more`. Quickly asked before its triangles are looked at; now and then true although it misses.
    fn on_way(&self, r: &Ray, more: impl Fn(Point3, f64) -> f64) -> bool {
        if self.mesh.bounds.is_empty() { return false; }
        let (c, far) = self.ball();
        let (d, l) = (c - r.o, r.d.dot(r.d).max(1e-300));
        let off = d - r.d * (d.dot(r.d) / l);
        let most = far + more(c, far);
        off.dot(off) <= most * most
    }
    /// How much of it shows once nothing fades any more.
    pub fn goal(&self) -> f32 { if self.faint { self.alpha_goal * 0.16 } else { self.alpha_goal } }
    pub fn solid(&self, all: Mode) -> bool { self.alpha >= 1.0 && self.mode != Mode::Glass && all != Mode::Glass }
}

/// Colours of the stage itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub mid: [f32; 3], pub rim: [f32; 3], pub ink: [f32; 4], pub shade: [f32; 4], pub cap: [f32; 3], pub cap_line: [f32; 3], pub dark: f32 }

impl Look {
    pub const LIGHT: Look = Look { mid: [0.962, 0.962, 0.958], rim: [0.822, 0.830, 0.838], ink: [0.085, 0.095, 0.11, 0.88], shade: [0.10, 0.11, 0.13, 0.66], cap: [0.985, 0.985, 0.98], cap_line: [0.36, 0.38, 0.41], dark: 0.0 };
    pub const DARK: Look = Look { mid: [0.330, 0.345, 0.368], rim: [0.168, 0.177, 0.192], ink: [0.035, 0.04, 0.05, 0.94], shade: [0.0, 0.0, 0.0, 0.78], cap: [0.80, 0.81, 0.83], cap_line: [0.24, 0.25, 0.28], dark: 1.0 };
}

/// Loose coloured triangles in space, for planes and previews: place and colour of each corner.
#[derive(Clone, Debug, Default)]
pub struct Tris { pub v: Vec<[f32; 7]>, /** Drawn above everything. */ pub top: bool }

/// A picture as the card takes it: its points, then half as many across, and so on. The number never changes and stands for it.
#[derive(Debug)]
pub struct Print { pub id: u64, pub levels: Vec<(u32, u32, Vec<u8>)> }
/// A picture that lies in space, from its lower left corner around to the upper left one.
#[derive(Clone, Debug)]
pub struct Sheet { pub print: Arc<Print>, pub at: [Point3; 4], pub alpha: f32, /** Also in front of what hides it. */ pub over: bool }

pub struct Scene { pub cam: Cam, pub items: Vec<Item>, pub look: Look, pub cut: Option<Cut>, pub mode: Mode, pub floor: bool, pub edges: bool, pub pull: Point3, pub tris: Vec<Tris>, pub sheets: Vec<Sheet>, pub scale: f64, /** For [`Mode::Lines`]: the axis the lamps lie along, 0 to 2, and how many there are around the part. */ pub lamps: u8, pub lines: u32 }

impl Default for Scene { fn default() -> Self { Self { cam: Cam::default(), items: vec![], look: Look::LIGHT, cut: None, mode: Mode::Normal, floor: true, edges: true, pull: Point3::Z, tris: vec![], sheets: vec![], scale: 1.0, lamps: 0, lines: 16 } } }

#[derive(Clone, Copy, Debug)]
pub struct PickedEdge { pub item: usize, pub edge: usize, pub p: Point3, /** Distance from the pointer in pixels. */ pub off: f64 }
#[derive(Clone, Copy, Debug)]
pub struct Picked { pub item: usize, pub face: u32, pub p: Point3, pub t: f64 }

impl Scene {
    pub fn bounds(&self) -> Aabb3 { self.items.iter().filter(|i| i.visible && !i.mesh.bounds.is_empty()).fold(Aabb3::from_points([]), |b, i| b.union(i.bounds())) }
    pub fn eye(&self, w: f64, h: f64) -> Eye { self.cam.eye(w, h, self.bounds()) }

    /// Lets colours and see-through things go on for `ms`. True while something still changes.
    pub fn step(&mut self, ms: f32) -> bool {
        let mut busy = false;
        for i in &mut self.items {
            busy |= i.faces.step(ms) | i.edges.step(ms);
            let goal = i.goal();
            let d = goal - i.alpha;
            if d.abs() > 0.004 { i.alpha += d * (1.0 - (-ms / 45.0).exp()); busy = true; } else { i.alpha = goal; }
        }
        busy
    }

    fn cast(&self, r: Ray, item: &Item) -> Option<crate::mesh::Hit> {
        if !item.on_way(&r, |_, _| 0.0) { return None; }
        let back = item.place.inverse();
        let cut = self.cut.filter(|_| item.cut).map(|c| { let n = back.direction(c.n); Cut { n, d: c.d - c.n.dot(item.place.point(Point3::ZERO)) } });
        item.mesh.ray(Ray { o: back.point(r.o), d: back.direction(r.d) }, cut).map(|mut h| { h.p = item.place.point(h.p); h.normal = item.place.direction(h.normal); h })
    }

    /// The face under a pixel. None where the view is cut open and the material inside shows.
    pub fn face(&self, eye: &Eye, x: f64, y: f64) -> Option<Picked> { self.touch(eye, x, y).filter(|p| p.face != crate::mesh::CAP) }

    /// What is there first under a pixel, a face or the cut itself.
    pub fn touch(&self, eye: &Eye, x: f64, y: f64) -> Option<Picked> { self.touch_among(eye, x, y, |n| !self.items[n].ghost) }
    /// The same among some things only, also those that cannot be picked otherwise.
    pub fn touch_among(&self, eye: &Eye, x: f64, y: f64, of: impl Fn(usize) -> bool) -> Option<Picked> {
        let r = eye.ray(x, y);
        self.items.iter().enumerate().filter(|(n, i)| i.visible && of(*n) && i.alpha_goal > 0.0).filter_map(|(n, i)| self.cast(r, i).map(|h| Picked { item: n, face: h.face, p: h.p, t: h.t })).min_by(|a, b| self.items[a.item].faint.cmp(&self.items[b.item].faint).then(a.t.total_cmp(&b.t)))
    }

    /// The nearest edge line no farther than `near` pixels that is not hidden behind something.
    pub fn edge(&self, eye: &Eye, x: f64, y: f64, near: f64, smooth: bool) -> Option<PickedEdge> { self.edge_among(eye, x, y, near, smooth, |n| !self.items[n].ghost) }
    pub fn edge_among(&self, eye: &Eye, x: f64, y: f64, near: f64, smooth: bool, of: impl Fn(usize) -> bool) -> Option<PickedEdge> {
        let seen = self.touch_among(eye, x, y, &of).map_or(f64::INFINITY, |f| f.t);
        let (mut best, mut out) = (near, None);
        let r = eye.ray(x, y);
        // so many pixels around the pointer, where they are largest on the thing
        let more = |c: Point3, far: f64| eye.pixel(c - eye.z * far).abs().max(eye.pixel(c + eye.z * far).abs()) * near * 2.0;
        for (n, i) in self.items.iter().enumerate().filter(|(n, i)| i.visible && of(*n) && !i.faint && i.show_edges && i.on_way(&r, more)) {
            for (k, e) in i.mesh.edges.iter().enumerate().filter(|(_, e)| e.sharp || smooth) {
                let mut last: Option<(Point3, (f64, f64, f64))> = None;
                for p in &e.pts {
                    let p = i.place.point(*p);
                    let b = eye.project(p);
                    if let Some((q, a)) = last {
                        let (ux, uy) = (b.0 - a.0, b.1 - a.1);
                        let t = (((x - a.0) * ux + (y - a.1) * uy) / (ux * ux + uy * uy).max(1e-12)).clamp(0.0, 1.0);
                        let d = (a.0 + ux * t - x).hypot(a.1 + uy * t - y);
                        if d < best && a.2 > 0.0 && b.2 > 0.0 {
                            let at = q.lerp(p, t);
                            let far = at.dist(eye.at);
                            let gone = self.cut.is_some_and(|c| i.cut && at.dot(c.n) > c.d + 1e-3);
                            if !gone && far < seen + eye.pixel(at) * near * 3.0 + 0.05 && self.clear(eye, at) { best = d; out = Some(PickedEdge { item: n, edge: k, p: at, off: d }); }
                        }
                    }
                    last = Some((p, b));
                }
            }
        }
        out
    }

    /// Nothing solid stands between the eye and a place.
    pub fn clear(&self, eye: &Eye, p: Point3) -> bool {
        let far = p.dist(eye.at);
        let r = Ray { o: eye.at, d: (p - eye.at) / far.max(1e-9) };
        !self.items.iter().filter(|i| i.visible && !i.ghost && i.alpha > 0.9).any(|i| self.cast(r, i).is_some_and(|h| h.t < far - (far * 2e-4).max(0.05)))
    }
    /// Something else than the things in `own` stands between the eye and a place, see-through or not.
    pub fn covered(&self, eye: &Eye, p: Point3, own: impl Fn(usize) -> bool) -> bool {
        let far = p.dist(eye.at);
        let r = Ray { o: eye.at, d: (p - eye.at) / far.max(1e-9) };
        self.items.iter().enumerate().filter(|(n, i)| i.visible && !i.ghost && !own(*n)).any(|(_, i)| self.cast(r, i).is_some_and(|h| h.t < far - (far * 2e-4).max(0.05)))
    }
    /// Whether anything of the picture lies on a ray.
    pub fn anything(&self, r: Ray) -> bool { self.items.iter().filter(|i| i.visible).any(|i| self.cast(r, i).is_some()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tests::block;
    use kern_math::Vec3;

    /// A thing that is built anew keeps nothing of the colours the old one had, also where they are kept by number.
    #[test]
    fn new_colours_have_new_numbers() {
        let mesh = Arc::new(block(10.0, 20.0, 5.0));
        let blue = [0.17, 0.23, 0.86, 1.0];
        let mut old = Item::new(mesh.clone());
        old.edges.set([(0, blue)], true);
        let mut new = Item::new(mesh);
        assert_ne!(new.edges.turn, old.edges.turn);
        new.edges.set([], true);
        assert_ne!(new.edges.turn, old.edges.turn);
        let was = old.edges.turn;
        old.edges.set([], false);
        assert!(old.edges.step(20.0) && old.edges.turn != was);
    }

    fn scene() -> Scene {
        let mut s = Scene::default();
        s.items.push(Item::new(Arc::new(block(10.0, 20.0, 5.0))));
        let mut far = Item::new(Arc::new(block(10.0, 20.0, 5.0)));
        far.place = Transform::translation(Vec3::new(40.0, 0.0, 0.0));
        s.items.push(far);
        s.cam = s.cam.fit(s.bounds(), 800.0, 600.0, [0.0; 4], 1.2);
        s
    }

    /// The look ends at a cut: nothing that lies behind it is found through it.
    #[test]
    fn the_pointer_stops_at_the_cut() {
        let mut s = scene();
        let e = s.eye(800.0, 600.0);
        assert!(e.at.y < 0.0, "the eye is not in front");
        let on = |p: Point3| { let (x, y, _) = e.project(p); (x, y) };
        let (x, y) = on(Point3::new(5.0, 10.0, 2.5));
        let top = on(Point3::new(5.0, 15.0, 5.0));
        // the front half goes away
        s.cut = Some(Cut { n: -Vec3::Y, d: -10.0 });
        let t = s.touch(&e, x, y).unwrap();
        assert_eq!((t.item, t.face), (0, crate::mesh::CAP));
        assert!(t.p.dist(Point3::new(5.0, 10.0, 2.5)) < 1e-6, "{:?}", t.p);
        assert!(s.face(&e, x, y).is_none() && s.edge(&e, x, y, 7.0, false).is_none());
        assert_eq!(s.face(&e, top.0, top.1).map(|f| (f.item, f.face)), Some((0, 5)));
        // without the cut the pointer is on the front or the top again
        s.cut = None;
        assert!(s.face(&e, x, y).is_some());
    }

    #[test]
    fn the_pointer_finds_faces_and_edges() {
        let s = scene();
        let e = s.eye(800.0, 600.0);
        let (x, y, _) = e.project(Point3::new(45.0, 10.0, 5.0));
        let f = s.face(&e, x, y).unwrap();
        assert_eq!((f.item, f.face), (1, 5));
        let (x, y, _) = e.project(Point3::new(5.0, 0.0, 5.0));
        let g = s.edge(&e, x + 2.0, y + 1.0, 7.0, false).unwrap();
        assert_eq!((g.item, g.edge), (0, 0));
        assert!(g.off < 3.0 && s.edge(&e, x + 30.0, y + 30.0, 7.0, false).is_none());
    }

    #[test]
    fn colours_fade_to_their_goal() {
        let mut s = scene();
        s.items[0].faces.set([(5, [0.0, 0.0, 1.0, 1.0])], false);
        assert!(s.step(16.0));
        let a = s.items[0].faces.now[5];
        assert!(a[2] == 1.0 && a[3] > 0.1 && a[3] < 0.6);
        for _ in 0..60 { s.step(16.0); }
        assert!(!s.step(16.0) && s.items[0].faces.now[5] == [0.0, 0.0, 1.0, 1.0]);
    }
}
