//! What a page holds of a design, and how that becomes few bytes. Only what was chosen to be shown is in here at all.
//!
//! Lengths are in mm, Z looks up, as everywhere. Corners lie on a grid (`Form::grid`), so that equal places stay equal and neighbours differ
//! by small numbers. Directions of faces whose surface is known are not written down: they are worked out again.
use kern_math::{Transform, Vec3};

/// The first bytes, with the number of this way of writing. The program and what it reads lie in one file, so old ones are never needed.
const MAGIC: &[u8; 8] = b"FALKPG\x00\x01";

/// A colour and how it takes the light, as on the stage of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub color: [u8; 3], pub metal: f32, pub rough: f32, /** One looks through it. */ pub clear: bool }

/// The surface a face lies on. Without it only its triangles are known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On { Free, Flat { o: Vec3, n: Vec3 }, Cylinder { o: Vec3, axis: Vec3, r: f64 }, Cone { tip: Vec3, axis: Vec3, half: f64 }, Ball { o: Vec3, r: f64 }, Ring { o: Vec3, axis: Vec3, major: f64, minor: f64 } }
impl On {
    /// The direction out of the material at a place on it.
    pub fn out(&self, p: Vec3, hollow: bool) -> Option<Vec3> {
        let side = |o: Vec3, axis: Vec3| { let d = p - o; (d - axis * d.dot(axis)).normalized() };
        let n = match *self {
            On::Free => return None,
            On::Flat { n, .. } => return Some(n),
            On::Cylinder { o, axis, .. } => side(o, axis)?,
            On::Cone { tip, axis, half } => side(tip, axis)? * half.cos() - axis * half.sin(),
            On::Ball { o, .. } => (p - o).normalized()?,
            On::Ring { o, axis, major, .. } => (p - o - side(o, axis)? * major).normalized()?,
        };
        Some(if hollow { -n } else { n })
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Face { pub on: On, /** It bends towards the outside, like the wall of a hole. */ pub hollow: bool, /** In mm², if it may be known. */ pub area: f64, /** Its own look, else that of the whole. */ pub look: Option<u32>, pub at: Vec<[i32; 3]>, pub out: Vec<[i16; 2]>, pub tri: Vec<[u32; 3]> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Free, Line, Circle { o: Vec3, axis: Vec3, r: f64 } }
#[derive(Clone, Debug, PartialEq)]
pub struct Edge { pub kind: Kind, /** In mm, if it may be known. */ pub len: f64, pub sharp: bool, pub at: Vec<[i32; 3]> }
/// A shape. However often it stands somewhere, it is in here once.
#[derive(Clone, Debug, PartialEq)]
pub struct Form { pub grid: f64, /** It has no inside. */ pub open: bool, pub faces: Vec<Face>, pub edges: Vec<Edge> }
impl Form { pub fn place(&self, p: [i32; 3]) -> Vec3 { Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])) * self.grid } }

#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub name: String, /** What it is made of, if that is known. */ pub stuff: String, /** In grams, 0 if it is not known. */ pub grams: f64,
    pub form: u32, pub look: u32, /** Which group holds it. */ pub group: Option<u32>,
    /// The component it moves with. `place` counts from there then, else from the middle of everything.
    pub comp: Option<u32>, pub place: [f64; 12],
    /// Where it goes when everything is pulled apart as far as it goes.
    pub apart: Vec3,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Group { pub name: String, pub up: Option<u32> }
#[derive(Clone, Debug, PartialEq)]
pub struct Pose { pub name: String, pub secs: f64, pub at: Vec<(u32, u32, f64)> }
/// Words that point at a place of something, counted from its own shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub text: String, pub stand: u32, pub at: Vec3, pub out: Vec3 }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub title: String, /** Sizes may be measured. Without it no surface and no size is in the file, and the shape is rounded. */ pub exact: bool,
    pub looks: Vec<Look>, pub forms: Vec<Form>, pub groups: Vec<Group>, pub stands: Vec<Stand>,
    /// The joints, as `app-joint` writes them. Empty without any.
    pub joints: String, pub poses: Vec<Pose>, pub notes: Vec<Note>,
    /// From where one looks first.
    /** How many parts it has, where that is known better than from what is listed. */ pub count: u32,
    pub yaw: f64, pub pitch: f64,
}

impl Model {
    /// How many parts it has: what moves as one component is one, also if it has several bodies.
    pub fn parts(&self) -> usize { if self.count > 0 { return self.count as usize; } let of: std::collections::BTreeSet<u32> = self.stands.iter().filter_map(|s| s.comp).collect(); of.len() + self.stands.iter().filter(|s| s.comp.is_none()).count() }
}

pub fn rows(t: &Transform) -> [f64; 12] { let (x, y, z, o) = (t.vector(Vec3::X), t.vector(Vec3::Y), t.vector(Vec3::Z), t.point(Vec3::ZERO)); [x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z, o.x, o.y, o.z] }

/// A direction folded onto a square, as the graphics card takes it.
pub fn folded(n: Vec3) -> [i16; 2] {
    let s = n.x.abs() + n.y.abs() + n.z.abs();
    if !(s > 0.0 && s.is_finite()) { return [0, 0]; }
    let (mut x, mut y) = (n.x / s, n.y / s);
    if n.z < 0.0 { (x, y) = ((1.0 - y.abs()) * 1f64.copysign(x), (1.0 - x.abs()) * 1f64.copysign(y)); }
    [x, y].map(|v| (v * 32767.0).round() as i16)
}
pub fn unfolded(q: [i16; 2]) -> Vec3 {
    let (x, y) = (f64::from(q[0]) / 32767.0, f64::from(q[1]) / 32767.0);
    let z = 1.0 - x.abs() - y.abs();
    let t = (-z).max(0.0);
    Vec3::new(x - t.copysign(x), y - t.copysign(y), z).normalized().unwrap_or(Vec3::Z)
}
/// Written directions are rounded to these steps.
const TURN: i32 = 16;

// ---- writing ----

/// Numbers of one kind lie together: they are alike, and what is alike packs well.
#[derive(Default)]
struct Out { head: Vec<u8>, at: [Vec<u8>; 3], out: [Vec<u8>; 2], tri: Vec<u8>, line: Vec<u8> }
fn put(o: &mut Vec<u8>, mut v: u64) { loop { let b = (v & 127) as u8; v >>= 7; if v == 0 { o.push(b); return; } o.push(b | 128); } }
fn sign(v: i64) -> u64 { ((v << 1) ^ (v >> 63)) as u64 }
fn text(o: &mut Vec<u8>, s: &str) { put(o, s.len() as u64); o.extend(s.as_bytes()); }
fn real(o: &mut Vec<u8>, v: f64) { o.extend(v.to_le_bytes()); }
fn vec3(o: &mut Vec<u8>, v: Vec3) { for v in [v.x, v.y, v.z] { real(o, v); } }
fn maybe(o: &mut Vec<u8>, v: Option<u32>) { put(o, v.map_or(0, |v| u64::from(v) + 1)); }

impl Model {
    pub fn write(&self) -> Vec<u8> {
        let mut o = Out::default();
        let h = &mut o.head;
        text(h, &self.title);
        h.push(u8::from(self.exact));
        real(h, self.yaw); real(h, self.pitch);
        put(h, self.count.into());
        put(h, self.looks.len() as u64);
        for l in &self.looks { h.extend(l.color); h.extend(l.metal.to_le_bytes()); h.extend(l.rough.to_le_bytes()); h.push(u8::from(l.clear)); }
        put(h, self.groups.len() as u64);
        for g in &self.groups { text(h, &g.name); maybe(h, g.up); }
        put(h, self.stands.len() as u64);
        for s in &self.stands { text(h, &s.name); text(h, &s.stuff); real(h, s.grams); put(h, u64::from(s.form)); put(h, u64::from(s.look)); maybe(h, s.group); maybe(h, s.comp); for v in s.place { real(h, v); } vec3(h, s.apart); }
        text(h, &self.joints);
        put(h, self.poses.len() as u64);
        for p in &self.poses { text(h, &p.name); real(h, p.secs); put(h, p.at.len() as u64); for (j, k, v) in &p.at { put(h, u64::from(*j)); put(h, u64::from(*k)); real(h, *v); } }
        put(h, self.notes.len() as u64);
        for n in &self.notes { text(h, &n.text); put(h, u64::from(n.stand)); vec3(h, n.at); vec3(h, n.out); }
        put(h, self.forms.len() as u64);
        for f in &self.forms { f.write(&mut o); }
        let all = [&o.head, &o.at[0], &o.at[1], &o.at[2], &o.out[0], &o.out[1], &o.tri, &o.line];
        let mut out = MAGIC.to_vec();
        for s in all { out.extend((s.len() as u32).to_le_bytes()); }
        for s in all { out.extend(s); }
        out
    }
}
impl Form {
    fn write(&self, o: &mut Out) {
        real(&mut o.head, self.grid);
        o.head.push(u8::from(self.open));
        put(&mut o.head, self.faces.len() as u64);
        put(&mut o.head, self.edges.len() as u64);
        let mut was = [0i32; 3];
        let mut known = std::collections::HashMap::new();
        let mut first = 0u32;
        for f in &self.faces {
            let h = &mut o.head;
            let same = f.at.iter().zip(&f.out).all(|(p, n)| f.on.out(self.place(*p), f.hollow).is_some_and(|m| m.dot(unfolded(*n)) > 0.9999));
            match f.on {
                On::Free => h.push(0), On::Flat { o, n } => { h.push(1); vec3(h, o); vec3(h, n); } On::Cylinder { o, axis, r } => { h.push(2); vec3(h, o); vec3(h, axis); real(h, r); }
                On::Cone { tip, axis, half } => { h.push(3); vec3(h, tip); vec3(h, axis); real(h, half); } On::Ball { o, r } => { h.push(4); vec3(h, o); real(h, r); }
                On::Ring { o, axis, major, minor } => { h.push(5); vec3(h, o); vec3(h, axis); real(h, major); real(h, minor); }
            }
            h.push(u8::from(f.hollow) | u8::from(same) << 1);
            real(h, f.area);
            maybe(h, f.look);
            put(h, f.at.len() as u64);
            put(h, f.tri.len() as u64);
            for p in &f.at { for k in 0..3 { put(&mut o.at[k], sign(i64::from(p[k]) - i64::from(was[k]))); } was = *p; known.entry(*p).or_insert(first); first += 1; }
            if !same { let mut was = [0i32; 2]; for n in &f.out { for k in 0..2 { let v = (i32::from(n[k]) + if n[k] < 0 { -TURN / 2 } else { TURN / 2 }) / TURN; put(&mut o.out[k], sign(i64::from(v - was[k]))); was[k] = v; } } }
            let mut was = 0i64;
            for i in f.tri.iter().flatten() { put(&mut o.tri, sign(i64::from(*i) - was)); was = i64::from(*i); }
        }
        // a line runs along the corners of its faces, so it only says which
        let mut was = 0i64;
        for e in &self.edges {
            let h = &mut o.head;
            match e.kind { Kind::Free => h.push(0), Kind::Line => h.push(1), Kind::Circle { o, axis, r } => { h.push(2); vec3(h, o); vec3(h, axis); real(h, r); } }
            h.push(u8::from(e.sharp));
            real(h, e.len);
            put(h, e.at.len() as u64);
            for p in &e.at { match known.get(p) { Some(i) => { put(&mut o.line, sign(i64::from(*i) - was) << 1); was = i64::from(*i); } None => { put(&mut o.line, 1); for v in p { put(&mut o.line, sign(i64::from(*v))); } } } }
        }
    }
}

// ---- reading ----

struct In<'a> { b: &'a [u8] }
type Res<T> = Option<T>;
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> { let (a, b) = self.b.split_at_checked(n)?; self.b = b; Some(a) }
    fn byte(&mut self) -> Res<u8> { Some(self.take(1)?[0]) }
    fn n(&mut self) -> Res<u64> { let mut v = 0; for k in 0..10 { let b = self.byte()?; v |= u64::from(b & 127) << (7 * k); if b < 128 { return Some(v); } } None }
    fn i(&mut self) -> Res<i64> { let v = self.n()?; Some((v >> 1) as i64 ^ -((v & 1) as i64)) }
    /// How many follow. Each takes at least a byte somewhere, so a wrong number cannot ask for all memory.
    fn count(&mut self, most: usize) -> Res<usize> { let n = self.n()? as usize; (n <= most).then_some(n) }
    fn text(&mut self) -> Res<String> { let n = self.count(self.b.len())?; String::from_utf8(self.take(n)?.to_vec()).ok() }
    fn real(&mut self) -> Res<f64> { Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn small(&mut self) -> Res<f32> { Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn vec3(&mut self) -> Res<Vec3> { Some(Vec3::new(self.real()?, self.real()?, self.real()?)) }
    fn maybe(&mut self) -> Res<Option<u32>> { let v = self.n()?; Some(if v == 0 { None } else { Some(u32::try_from(v - 1).ok()?) }) }
    fn no(&mut self) -> Res<u32> { u32::try_from(self.n()?).ok() }
}
fn list<T>(n: usize, mut f: impl FnMut() -> Res<T>) -> Res<Vec<T>> { let mut v = Vec::with_capacity(n.min(1 << 16)); for _ in 0..n { v.push(f()?); } Some(v) }

impl Model {
    pub fn read(b: &[u8]) -> Option<Self> {
        let all = b.len();
        let mut i = In { b: b.strip_prefix(MAGIC)? };
        let sizes = list(8, || Some(u32::from_le_bytes(i.take(4)?.try_into().ok()?) as usize))?;
        let mut s = sizes.iter().map(|n| Some(In { b: i.take(*n)? })).collect::<Option<Vec<_>>>()?;
        let [h, x, y, z, u, v, tri, line] = &mut s[..] else { return None };
        let mut m = Model { title: h.text()?, exact: h.byte()? != 0, yaw: h.real()?, pitch: h.real()?, count: h.no()?, ..Self::default() };
        let n = h.count(all)?;
        m.looks = list(n, || Some(Look { color: h.take(3)?.try_into().ok()?, metal: h.small()?, rough: h.small()?, clear: h.byte()? != 0 }))?;
        let n = h.count(all)?;
        m.groups = list(n, || Some(Group { name: h.text()?, up: h.maybe()? }))?;
        let n = h.count(all)?;
        m.stands = list(n, || Some(Stand { name: h.text()?, stuff: h.text()?, grams: h.real()?, form: h.no()?, look: h.no()?, group: h.maybe()?, comp: h.maybe()?, place: list(12, || h.real())?.try_into().ok()?, apart: h.vec3()? }))?;
        m.joints = h.text()?;
        let n = h.count(all)?;
        m.poses = list(n, || { let (name, secs, n) = (h.text()?, h.real()?, h.count(all)?); Some(Pose { name, secs, at: list(n, || Some((h.no()?, h.no()?, h.real()?)))? }) })?;
        let n = h.count(all)?;
        m.notes = list(n, || Some(Note { text: h.text()?, stand: h.no()?, at: h.vec3()?, out: h.vec3()? }))?;
        let n = h.count(all)?;
        m.forms = list(n, || {
            let mut f = Form { grid: h.real()?, open: h.byte()? != 0, faces: vec![], edges: vec![] };
            let (faces, edges) = (h.count(all)?, h.count(all)?);
            let (mut was, mut places) = ([0i64; 3], vec![]);
            for _ in 0..faces {
                let on = match h.byte()? { 0 => On::Free, 1 => On::Flat { o: h.vec3()?, n: h.vec3()? }, 2 => On::Cylinder { o: h.vec3()?, axis: h.vec3()?, r: h.real()? }, 3 => On::Cone { tip: h.vec3()?, axis: h.vec3()?, half: h.real()? }, 4 => On::Ball { o: h.vec3()?, r: h.real()? }, 5 => On::Ring { o: h.vec3()?, axis: h.vec3()?, major: h.real()?, minor: h.real()? }, _ => return None };
                let (bits, area, look, corners, triangles) = (h.byte()?, h.real()?, h.maybe()?, h.count(all)?, h.count(all)?);
                let hollow = bits & 1 != 0;
                let at = list(corners, || { for (w, s) in was.iter_mut().zip([&mut *x, y, z]) { *w = w.checked_add(s.i()?)?; } Some([i32::try_from(was[0]).ok()?, i32::try_from(was[1]).ok()?, i32::try_from(was[2]).ok()?]) })?;
                places.extend(&at);
                let out = if bits & 2 != 0 { at.iter().map(|p| on.out(f.place(*p), hollow).map(folded)).collect::<Option<Vec<_>>>()? } else {
                    let mut was = [0i64; 2];
                    list(corners, || { for (w, s) in was.iter_mut().zip([&mut *u, v]) { *w = w.checked_add(s.i()?)?; } Some(was.map(|v| v.saturating_mul(i64::from(TURN)).clamp(-32767, 32767) as i16)) })?
                };
                let mut last = 0i64;
                let tri = list(triangles, || { let mut t = [0u32; 3]; for t in &mut t { last = last.checked_add(tri.i()?)?; *t = u32::try_from(last).ok().filter(|i| (*i as usize) < corners)?; } Some(t) })?;
                f.faces.push(Face { on, hollow, area, look, at, out, tri });
            }
            let mut last = 0i64;
            f.edges = list(edges, || {
                let kind = match h.byte()? { 0 => Kind::Free, 1 => Kind::Line, 2 => Kind::Circle { o: h.vec3()?, axis: h.vec3()?, r: h.real()? }, _ => return None };
                let (sharp, len, n) = (h.byte()? != 0, h.real()?, h.count(all)?);
                let at = list(n, || { let v = line.n()?; if v & 1 == 1 { let mut p = [0i32; 3]; for p in &mut p { *p = i32::try_from(line.i()?).ok()?; } return Some(p); } let v = v >> 1; last = last.checked_add((v >> 1) as i64 ^ -((v & 1) as i64))?; places.get(usize::try_from(last).ok()?).copied() })?;
                Some(Edge { kind, len, sharp, at })
            })?;
            Some(f)
        })?;
        m.fits().then_some(m)
    }
    /// Every number in it stands for something that is there.
    fn fits(&self) -> bool {
        let (l, f, g, s) = (self.looks.len(), self.forms.len(), self.groups.len(), self.stands.len());
        self.stands.iter().all(|q| (q.form as usize) < f && (q.look as usize) < l && q.group.is_none_or(|i| (i as usize) < g) && q.place.iter().all(|v| v.is_finite()))
            && self.groups.iter().enumerate().all(|(i, q)| q.up.is_none_or(|u| (u as usize) < i))
            && self.forms.iter().all(|q| q.faces.iter().all(|q| q.look.is_none_or(|i| (i as usize) < l)))
            && self.notes.iter().all(|n| (n.stand as usize) < s)
    }
}

/// The place that `rows` wrote down. What is mirrored or has another size is none: whoever makes the page puts that into the shape itself.
pub fn placed(r: &[f64; 12]) -> Option<Transform> { kern_math::Frame::new(Vec3::new(r[9], r[10], r[11]), Vec3::new(r[6], r[7], r[8]), Vec3::new(r[0], r[1], r[2])).map(|f| Transform::from_frame(&f)) }
