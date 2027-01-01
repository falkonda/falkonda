//! Draws the stage with WebGL 2, as the window does it with `app-draw`: shadow, dark corners, faces, cuts, lines, see-through things.
//! What stands there several times is drawn at once. See `stage.glsl`.
use super::js::{self, H};
use app_stage::cam::{Eye, corners};
use app_stage::{EdgeLine, Look, Mesh};
use kern_math::{Aabb3, Transform, Vec3};

// the names of WebGL
const ARRAY: u32 = 0x8892; const ELEMENTS: u32 = 0x8893; const STATIC: u32 = 0x88E4; const STREAM: u32 = 0x88E8;
const FLOAT: u32 = 0x1406; const SHORT: u32 = 0x1402; const UINT: u32 = 0x1405; const BYTE: u32 = 0x1401;
const TRIANGLES: u32 = 4; const STRIP: u32 = 5;
const DEPTH_TEST: u32 = 0x0B71; const CULL: u32 = 0x0B44; const BLEND: u32 = 0x0BE2; const FRONT: u32 = 0x0404; const BACK: u32 = 0x0405; const OFFSET: u32 = 0x8037;
const LESS: u32 = 0x0201; const EQUAL: u32 = 0x0203; const ALWAYS: u32 = 0x0207; const ONE: u32 = 1; const REST: u32 = 0x0303;
const COLOR: u32 = 0x8CE0; const DEPTH: u32 = 0x8D00; const COLOR_BIT: u32 = 0x4000; const DEPTH_BIT: u32 = 0x100;
const RGBA: u32 = 0x1908; const RGBA8: u32 = 0x8058; const RGBA32F: u32 = 0x8814; const DEPTH_FORMAT: u32 = 0x1902; const DEPTH24: u32 = 0x81A6;

const STAGE: &str = include_str!("stage.glsl");
fn part(name: &str) -> &'static str { STAGE.split("#part ").find_map(|p| p.strip_prefix(name).filter(|r| r.starts_with('\n'))).unwrap_or("") }

struct Program { g: H, f: H, more: H }
impl Program {
    fn new(v: &str, f: &str, lit: bool, define: &str) -> Self {
        let head = part("head").trim_start();
        let (first, rest) = head.split_once('\n').unwrap_or((head, ""));
        let top = format!("{first}\n{define}\n{rest}");
        let g = js::program(&format!("{top}{}", part(v)), &format!("{top}{}{}", if lit { part("light") } else { "" }, part(f)));
        js::take(g);
        for (unit, n) in ["looks", "dark", "deep", "normals", "pic"].into_iter().enumerate() { let l = js::place(g, n); js::uniform1i(l, unit as i32); js::drop(l); }
        let more = js::place(g, match f { "blur_fs" | "spread_fs" => "way", _ => "it" });
        Self { g, f: js::place(g, "f"), more }
    }
    fn take(&self, f: &[[f32; 4]; 27]) { js::take(self.g); js::uniform4(self.f, f); }
}

/// A shape on the card. What is solid and what one looks through stand in two rows of places, as they are drawn at different times.
struct Shape { corners: H, tri: H, rows: [H; 2], from: [u32; 2], now: [u32; 2], count: u32, /** With fewer triangles, for moving it quickly: how many boxes wide, where they begin and how many. The finest first. */ light: Vec<(f64, u32, u32)>, /** How many points of the picture the largest of them is wide. */ wide: f64, lines: H, pieces: u32 }
struct Target { frame: H, tex: [H; 2], store: [H; 2] }
impl Target {
    const NONE: Self = Self { frame: 0, tex: [0; 2], store: [0; 2] };
    fn free(&mut self) { for t in self.tex { if t > 0 { js::free(0, t); } } for t in self.store { if t > 0 { js::free(1, t); } } if self.frame > 0 { js::free(2, self.frame); } *self = Self::NONE; }
}
struct Programs { back: Program, solid: Program, glass: Program, deep: Program, low: Program, dark: Program, blur: Program, spread: Program, floor: Program, edge: Program, cap: Program }

/// How one thing is drawn in this frame.
#[derive(Clone, Copy, Debug)]
pub struct Thing { pub form: u32, pub place: Transform, pub look: u32, /** How strongly it is marked. */ pub mark: f32, pub glass: bool, pub seen: bool }
/// How much trouble a picture takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fine { /** Points of the picture for each of the screen. */ pub scale: f64, pub smooth: bool, pub corners: bool, pub lines: bool, /** So many points wide may a mistake in the shape be. */ pub rough: f64 }

/// What a shadow was made of: the cut, and every solid thing with its place.
type Shaded = (Option<[f64; 4]>, Vec<(u32, [f32; 12])>);
/// So many faces can be marked at once.
const MARKS: usize = 3;

pub struct Gl {
    p: Programs, shapes: Vec<Shape>, places: H, all: u32, looks: H, empty: H,
    main: Target, flat: Target, deep: Target, dark: [Target; 2], shadow: [Target; 2], of: (u32, u32, bool), shadow_of: Option<Shaded>,
    cap: (H, H, u32), mark: H,
    /// Drawn in the last picture: triangles and calls.
    pub told: (u32, u32),
}

fn rows(t: &Transform) -> [f32; 12] { let (x, y, z, o) = (t.vector(Vec3::X), t.vector(Vec3::Y), t.vector(Vec3::Z), t.point(Vec3::ZERO)); [x.x, y.x, z.x, o.x, x.y, y.y, z.y, o.y, x.z, y.z, z.z, o.z].map(|v| v as f32) }

/// The places of all lines in a row, as in `app-draw`: a gap before the first and after the last, and a round one goes on a little at both ends.
fn lines(l: &[EdgeLine]) -> Vec<[u32; 4]> {
    const SHARP: u32 = 1 << 31; const BEYOND: u32 = 1 << 30; const NONE: u32 = BEYOND - 1;
    let mut out = vec![[0, 0, 0, NONE]];
    for (n, e) in l.iter().enumerate() {
        let k = e.pts.len();
        if k < 2 { continue; }
        let mut put = |j: usize, beyond: bool| { let p = e.pts[j]; out.push([(p.x as f32).to_bits(), (p.y as f32).to_bits(), (p.z as f32).to_bits(), n as u32 | if e.sharp { SHARP } else { 0 } | if beyond { BEYOND } else { 0 }]); };
        let ring = k > 3 && e.pts[0].dist(e.pts[k - 1]) < 1e-6;
        if ring { put(k - 2, true); }
        for j in 0..k { put(j, false); }
        if ring { put(1, true); }
    }
    out.push([0, 0, 0, NONE]);
    out
}

/// So many boxes along the longest side have the lighter kinds of a shape.
const BOXES: [f64; 5] = [96.0, 48.0, 24.0, 12.0, 6.0];
/// Fewer triangles of the same shape: corners that share a box of a grid become one of them. Only for while it moves, and only as indices.
fn lighter(m: &Mesh, boxes: f64) -> Vec<u32> {
    let s = m.bounds.size();
    let cell = s.x.max(s.y).max(s.z) / boxes;
    if cell <= 0.0 { return vec![]; }
    let mut of = std::collections::HashMap::with_capacity(m.v.len() / 4);
    let lo = [m.bounds.min.x, m.bounds.min.y, m.bounds.min.z];
    let to: Vec<u32> = m.v.iter().enumerate().map(|(i, c)| {
        let b = [0, 1, 2].map(|k| ((f64::from(c[k]) - lo[k]) / cell) as u16);
        // faces that look to different sides stay apart, so that the light on them stays right
        let n = (0..3).map(|k| if c[3 + k] > 0.6 { 1 } else if c[3 + k] < -0.6 { 2 } else { 0 }).fold(0u8, |a, v| a * 3 + v);
        *of.entry((b, n)).or_insert(i as u32)
    }).collect();
    let mut seen = std::collections::HashSet::new();
    let t = m.tri.iter().map(|t| t.map(|i| to[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
    // the same triangle only once, however it is told
    t.filter(|t| { let k = (0..3).min_by_key(|k| t[*k]).unwrap_or(0); seen.insert([t[k], t[(k + 1) % 3], t[(k + 2) % 3]]) }).flatten().collect()
}

impl Gl {
    /// `own` says which look a face has: 0 that of the whole, else one of the table, counted from 1.
    pub fn new(meshes: &[std::sync::Arc<Mesh>], own: &[Vec<u32>], forms: &[u32], table: &[[[f32; 4]; 2]]) -> Self {
        let p = Programs {
            back: Program::new("full_vs", "back_fs", false, ""), solid: Program::new("mesh_vs", "mesh_fs", true, ""), glass: Program::new("mesh_vs", "mesh_fs", true, "#define GLASS"), deep: Program::new("mesh_vs", "deep_fs", false, ""), low: Program::new("mesh_vs", "low_fs", false, "#define LOW_DOWN"),
            dark: Program::new("full_vs", "dark_fs", false, ""), blur: Program::new("full_vs", "blur_fs", false, ""), spread: Program::new("full_vs", "spread_fs", false, ""), floor: Program::new("floor_vs", "floor_fs", false, ""), edge: Program::new("edge_vs", "edge_fs", false, ""), cap: Program::new("cap_vs", "cap_fs", false, ""),
        };
        let high = table.len().div_ceil(1024).max(1) as u32 * 2;
        let looks = js::texture(RGBA32F, 1024, high, RGBA, FLOAT, false);
        let mut t = vec![[0f32; 4]; 1024 * high as usize];
        for (i, l) in table.iter().enumerate() { let at = i % 1024 + i / 1024 * 2048; t[at] = l[0]; t[at + 1024] = l[1]; }
        js::paint(looks, 1024, high, &t);
        let places = js::buffer();
        let mut from = 0;
        let shapes = meshes.iter().zip(own).enumerate().map(|(k, (m, own))| {
            let many = forms.iter().filter(|f| **f as usize == k).count() as u32;
            let (corners, tri, lines_b) = (js::buffer(), js::buffer(), js::buffer());
            let v: Vec<[u32; 5]> = m.v.iter().map(|c| { let n = crate::pack::folded(Vec3::new(f64::from(c[3]), f64::from(c[4]), f64::from(c[5]))); [c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), u32::from(n[0] as u16) | u32::from(n[1] as u16) << 16, own.get(c[6].to_bits() as usize).copied().unwrap_or(0)] }).collect();
            js::hold(0);
            js::bind(ARRAY, corners);
            js::fill(ARRAY, &v, STATIC);
            let mut idx: Vec<u32> = m.tri.iter().flatten().copied().collect();
            let count = idx.len() as u32;
            let (mut light, mut last) = (vec![], idx.len());
            for boxes in BOXES {
                if last < 180 { break; }
                let l = lighter(m, boxes);
                if l.is_empty() || l.len() * 10 > last * 7 { continue; }
                last = l.len();
                light.push((boxes, idx.len() as u32, l.len() as u32));
                idx.extend(l);
            }
            js::bind(ELEMENTS, tri);
            js::fill(ELEMENTS, &idx, STATIC);
            let rows = [0, 1].map(|g| held(corners, tri, places, from + g * many));
            let l = lines(&m.edges);
            js::hold(0);
            js::bind(ARRAY, lines_b);
            js::fill(ARRAY, &l, STATIC);
            let lines = js::array();
            js::hold(lines);
            for i in 0..4 { js::point(i * 2, 3, FLOAT, false, 16, i * 16, 1); js::point(i * 2 + 1, 1, UINT, false, 16, i * 16 + 12, 1); }
            js::hold(0);
            let s = Shape { corners, tri, rows, from: [from, from + many], now: [0; 2], count, light, wide: 0.0, lines, pieces: (l.len() as u32).saturating_sub(3) };
            from += many * 2;
            s
        }).collect();
        let empty = js::array();
        let cap = (js::array(), js::buffer(), 0);
        js::hold(cap.0);
        js::bind(ARRAY, cap.1);
        js::point(0, 3, FLOAT, false, 24, 0, 0);
        js::point(1, 3, FLOAT, false, 24, 12, 0);
        js::hold(0);
        let shadow_store = js::store(0, DEPTH24, 256, 256);
        let shadow = [0, 1].map(|i| { let t = js::texture(RGBA8, 256, 256, RGBA, BYTE, true); let f = js::sheet(); js::into(f); js::hang(COLOR, t); if i == 0 { js::hang_store(DEPTH, shadow_store); } Target { frame: f, tex: [t, 0], store: [0; 2] } });
        js::turn_on(DEPTH_TEST);
        Self { p, shapes, places, all: from, looks, empty, main: Target::NONE, flat: Target::NONE, deep: Target::NONE, dark: [Target::NONE, Target::NONE], shadow, of: (0, 0, false), shadow_of: None, cap, mark: 0, told: (0, 0) }
    }

    /// The triangles that show what was cut: place, and where on the plane, and how it is hatched.
    pub fn caps(&mut self, v: &[[f32; 6]]) { js::bind(ARRAY, self.cap.1); js::fill(ARRAY, v, STREAM); self.cap.2 = v.len() as u32; }

    fn sized(&mut self, w: u32, h: u32, smooth: bool) {
        if self.of == (w, h, smooth) { return; }
        for t in [&mut self.main, &mut self.flat, &mut self.deep] { t.free(); }
        for t in &mut self.dark { t.free(); }
        let n = if smooth { 4 } else { 0 };
        let (c, d) = (js::store(n, RGBA8, w, h), js::store(n, DEPTH24, w, h));
        let f = js::sheet();
        js::into(f); js::hang_store(COLOR, c); js::hang_store(DEPTH, d);
        self.main = Target { frame: f, tex: [0; 2], store: [c, d] };
        // pictures with several samples in a point can only go to one of the same size
        let t = js::texture(RGBA8, w, h, RGBA, BYTE, true);
        let f = js::sheet();
        js::into(f); js::hang(COLOR, t);
        self.flat = Target { frame: f, tex: [t, 0], store: [0; 2] };
        let (a, b) = ((w / 2).max(1), (h / 2).max(1));
        let (t, z) = (js::texture(RGBA8, a, b, RGBA, BYTE, false), js::texture(DEPTH24, a, b, DEPTH_FORMAT, UINT, false));
        let f = js::sheet();
        js::into(f); js::hang(COLOR, t); js::hang(DEPTH, z);
        self.deep = Target { frame: f, tex: [t, z], store: [0; 2] };
        self.dark = [0, 1].map(|_| { let t = js::texture(RGBA8, a, b, RGBA, BYTE, true); let f = js::sheet(); js::into(f); js::hang(COLOR, t); Target { frame: f, tex: [t, 0], store: [0; 2] } });
        self.of = (w, h, smooth);
    }

    /// One picture of `w` by `h` points on the screen.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, things: &[Thing], e: &Eye, size: (u32, u32), fine: Fine, look: &Look, cut: Option<app_stage::Cut>, marks: &Marks<'_>, dpr: f64) {
        if js::lost() { return; }
        let (w, h) = (((f64::from(size.0) * fine.scale) as u32).max(1), ((f64::from(size.1) * fine.scale) as u32).max(1));
        self.sized(w, h, fine.smooth);
        self.told = (0, 0);
        let m = e.matrix();
        // where everything stands: those that show come first in their rows
        let mut all = vec![[[0f32; 4]; 4]; self.all as usize + MARKS];
        // what lies outside of the picture throws a shadow too, so a new one needs all of them in their rows
        let of: Shaded = (cut.map(|c| [c.n.x, c.n.y, c.n.z, c.d]), things.iter().filter(|t| t.seen && !t.glass).map(|t| (t.form, rows(&t.place))).collect());
        let shade = fine.rough < 2.0 && self.shadow_of.as_ref() != Some(&of);
        for s in &mut self.shapes { (s.now, s.wide) = ([0; 2], 0.0); }
        let mut shown: Vec<(usize, bool)> = vec![];
        let mut b = Aabb3::EMPTY;
        for (i, t) in things.iter().enumerate().filter(|t| t.1.seen) {
            let s = &mut self.shapes[t.form as usize];
            let bounds = marks.bounds[i];
            if !t.glass { b = b.union(bounds); }
            let wide = in_sight(&m, bounds, w, h);
            let seen = wide > 0.5 + fine.rough;
            shown.push((i, wide > 4.0 + fine.rough * 4.0));
            s.wide = s.wide.max(wide);
            if !seen && !shade { continue; }
            let g = usize::from(t.glass);
            let r = rows(&t.place);
            let at = (s.from[g] + s.now[g]) as usize;
            s.now[g] += 1;
            all[at] = [[r[0], r[1], r[2], r[3]], [r[4], r[5], r[6], r[7]], [r[8], r[9], r[10], r[11]], [t.look as f32, 1.0, t.mark, if cut.is_some() { 1.0 } else { 0.0 }]];
        }
        for (k, (i, _)) in marks.faces.iter().take(MARKS).enumerate() { let t = &things[*i]; let r = rows(&t.place); all[self.all as usize + k] = [[r[0], r[1], r[2], r[3]], [r[4], r[5], r[6], r[7]], [r[8], r[9], r[10], r[11]], [t.look as f32, 1.0, 1.0, if cut.is_some() { 1.0 } else { 0.0 }]]; }
        js::bind(ARRAY, self.places);
        js::fill(ARRAY, &all, STREAM);

        // the numbers of the frame, as in `app-draw`
        let floor = !b.is_empty();
        let ground = if floor { b.min.z } else { 0.0 };
        let side = (b.max.x - b.min.x).max(b.max.y - b.min.y);
        let r = if floor { side / 2.0 + side * 0.55 + 10.0 } else { 1.0 };
        let c = if floor { b.center() } else { Vec3::ZERO };
        let high = if floor { (b.max.z - ground).max(1.0) } else { 1.0 };
        let reach = if floor { side.max(high) } else { 1.0 };
        let up = if floor { ((e.at.z - ground) / (e.dist * 0.06)).clamp(0.0, 1.0) } else { 0.0 };
        let v4 = |v: Vec3, w: f64| [v.x, v.y, v.z, w].map(|v| v as f32);
        let n4 = |a: f64, b: f64, c: f64, d: f64| [a, b, c, d].map(|v| v as f32);
        let col = |k: usize| [m[k * 4], m[k * 4 + 1], m[k * 4 + 2], m[k * 4 + 3]];
        let (clip, cap, cap_line) = (cut.map_or([0.0, 0.0, 0.0, 1e9], |c| v4(c.n, c.d)), look.cap, look.cap_line);
        let px = f64::from(h) / f64::from(size.1);
        let mut f = [
            col(0), col(1), col(2), col(3), n4(1.0 / r, 0.0, 0.0, 0.0), n4(0.0, 1.0 / r, 0.0, 0.0), n4(0.0, 0.0, 1.0 / (high + 2.0), 0.0), n4(-c.x / r, -c.y / r, -(ground - 1.0) / (high + 2.0), 1.0),
            v4(e.at, 1.0), n4(e.cam.yaw.cos(), e.cam.yaw.sin(), f64::from(look.dark), 2.0 * e.cam.h / f64::from(h)), n4(f64::from(w), f64::from(h), f64::from((w / 2).max(1)), f64::from((h / 2).max(1))),
            n4(e.near, e.far, e.reach, (e.cam.h * 0.16).min(26.0)), clip, look.ink, [look.mid[0], look.mid[1], look.mid[2], 0.0], [look.rim[0], look.rim[1], look.rim[2], 0.0], look.shade,
            n4(c.x - r, c.y - r, c.x + r, c.y + r), n4(ground, reach * 0.05 + 1.0, reach * 0.22 + 4.0, up), n4(e.tan * e.w / e.high, e.tan, 0.0, 0.0), v4(e.x, 0.0), v4(e.y, 0.0), v4(e.z, 0.0),
            [cap[0], cap[1], cap[2], 1.0], [cap_line[0], cap_line[1], cap_line[2], 1.0], [marks.color[0], marks.color[1], marks.color[2], 1.0], n4(if fine.corners { 1.0 } else { 0.0 }, 1.25 * dpr * px, 0.0, 0.0),
        ];
        js::look(0, self.looks);
        js::turn_off(BLEND);
        js::turn_on(DEPTH_TEST);

        // the shadow stays the same while only the camera moves
        if floor && shade {
            js::view(256, 256);
            js::into(self.shadow[0].frame);
            js::depth(LESS, true);
            js::turn_off(CULL);
            js::clear(0.0, 0.0, 0.0, 1.0, COLOR_BIT | DEPTH_BIT);
            self.p.low.take(&f);
            self.faces(false, 0.0);
            js::hold(self.empty);
            js::turn_off(DEPTH_TEST);
            self.p.spread.take(&f);
            for (to, way) in [(1, [1.0 / 256.0, 0.0, 0.0, 0.0]), (0, [0.0, 1.0 / 256.0, 0.0, 0.0])] { js::into(self.shadow[to].frame); js::look(4, self.shadow[1 - to].tex[0]); js::uniform4(self.p.spread.more, &[way]); js::strip(TRIANGLES, 3, 1); }
            js::turn_on(DEPTH_TEST);
            self.shadow_of = Some(of);
        }
        js::turn_on(CULL);
        js::cull(BACK);
        if cut.is_some() { js::turn_off(CULL); }
        if fine.corners {
            js::view((w / 2).max(1), (h / 2).max(1));
            js::into(self.deep.frame);
            js::depth(LESS, true);
            js::clear(0.5, 0.5, 1.0, 1.0, COLOR_BIT | DEPTH_BIT);
            self.p.deep.take(&f);
            self.faces(false, 0.0);
            js::hold(self.empty);
            js::turn_off(DEPTH_TEST);
            js::look(2, self.deep.tex[1]);
            js::look(3, self.deep.tex[0]);
            js::into(self.dark[0].frame);
            self.p.dark.take(&f);
            js::strip(TRIANGLES, 3, 1);
            self.p.blur.take(&f);
            for (to, way) in [(1, [1.0, 0.0, 0.0, 0.0]), (0, [0.0, 1.0, 0.0, 0.0])] { js::into(self.dark[to].frame); js::look(4, self.dark[1 - to].tex[0]); js::uniform4(self.p.blur.more, &[way]); js::strip(TRIANGLES, 3, 1); }
            js::turn_on(DEPTH_TEST);
            js::look(1, self.dark[0].tex[0]);
        }

        // the picture itself
        js::view(w, h);
        js::into(self.main.frame);
        js::depth(LESS, true);
        js::clear(0.0, 0.0, 0.0, 1.0, DEPTH_BIT);
        js::depth(ALWAYS, false);
        js::hold(self.empty);
        self.p.back.take(&f);
        js::turn_off(CULL);
        js::strip(TRIANGLES, 3, 1);
        js::blend(ONE, REST);
        if floor && up > 0.01 { js::turn_on(BLEND); js::look(4, self.shadow[0].tex[0]); self.p.floor.take(&f); js::strip(STRIP, 4, 1); js::turn_off(BLEND); }
        if cut.is_none() { js::turn_on(CULL); }
        js::depth(LESS, true);
        self.p.solid.take(&f);
        self.faces(false, fine.rough);
        js::turn_off(CULL);
        if self.cap.2 > 0 { js::hold(self.cap.0); self.p.cap.take(&f); js::turn_on(OFFSET); js::push(-1.0, -1.0); js::strip(TRIANGLES, self.cap.2, 1); js::turn_off(OFFSET); }
        for (k, (i, (from, count))) in marks.faces.iter().take(MARKS).enumerate() {
            let s = &self.shapes[things[*i].form as usize];
            if self.mark > 0 { js::free(4, self.mark); }
            self.mark = held(s.corners, s.tri, self.places, self.all + k as u32);
            js::hold(self.mark);
            js::depth(EQUAL, false);
            self.p.solid.take(&f);
            js::draw(TRIANGLES, count * 3, UINT, from * 12, 1);
        }
        js::turn_on(BLEND);
        js::depth(EQUAL, false);
        if fine.lines { self.lines(things, &shown, false, &f, marks, cut.is_some()); }
        if self.shapes.iter().any(|s| s.now[1] > 0) {
            f[26][0] = 0.0;
            self.p.glass.take(&f);
            js::turn_on(CULL);
            js::cull(FRONT);
            js::depth(LESS, false);
            self.faces(true, fine.rough);
            js::cull(BACK);
            self.faces(true, fine.rough);
            js::turn_off(CULL);
            js::depth(EQUAL, false);
            if fine.lines { self.lines(things, &shown, true, &f, marks, cut.is_some()); }
        }
        js::turn_off(BLEND);
        js::depth(LESS, true);
        // to the screen
        if (w, h) == size { js::blit(self.main.frame, 0, w, h, w, h, false); } else { js::blit(self.main.frame, self.flat.frame, w, h, w, h, false); js::blit(self.flat.frame, 0, w, h, size.0, size.1, true); }
        js::into(0);
        js::hold(0);
    }
    fn faces(&mut self, glass: bool, rough: f64) {
        let g = usize::from(glass);
        for s in self.shapes.iter().filter(|s| s.now[g] > 0 && s.count > 0) {
            let (from, n) = s.light.iter().rev().find(|l| s.wide < l.0 * rough).map_or((0, s.count), |l| (l.1, l.2));
            js::hold(s.rows[g]);
            js::draw(TRIANGLES, n, UINT, from * 4, s.now[g]);
            self.told = (self.told.0 + n / 3 * s.now[g], self.told.1 + 1);
        }
    }
    fn lines(&mut self, things: &[Thing], shown: &[(usize, bool)], glass: bool, f: &[[f32; 4]; 27], marks: &Marks<'_>, cut: bool) {
        self.p.edge.take(f);
        for i in shown.iter().filter(|s| s.1 && things[s.0].glass == glass).map(|s| s.0) {
            let t = &things[i];
            let s = &self.shapes[t.form as usize];
            if s.pieces == 0 { continue; }
            let r = rows(&t.place);
            js::hold(s.lines);
            let mut ones = marks.edges.iter().filter(|e| e.0 == i).map(|e| e.1 as f32);
            let mut one = Some(ones.next().unwrap_or(-1.0));
            while let Some(k) = one {
                js::uniform4(self.p.edge.more, &[[r[0], r[1], r[2], r[3]], [r[4], r[5], r[6], r[7]], [r[8], r[9], r[10], r[11]], [1.0, if cut { 1.0 } else { 0.0 }, k, 0.0]]);
                js::strip(STRIP, 4, s.pieces);
                one = ones.next();
            }
            self.told.1 += 1;
        }
    }
}
/// What is marked, and how far everything reaches.
pub struct Marks<'a> { pub color: [f32; 3], /** A thing, and its triangles from where and how many. */ pub faces: &'a [(usize, (u32, u32))], /** And one of its lines. */ pub edges: &'a [(usize, usize)], pub bounds: &'a [Aabb3] }

/// A shape with its places from `from` on.
fn held(corners: H, tri: H, places: H, from: u32) -> H {
    let a = js::array();
    js::hold(a);
    js::bind(ARRAY, corners);
    js::point(0, 3, FLOAT, false, 20, 0, 0);
    js::point(1, 2, SHORT, true, 20, 12, 0);
    js::point(2, 1, UINT, false, 20, 16, 0);
    js::bind(ARRAY, places);
    for i in 0..4 { js::point(3 + i, 4, FLOAT, false, 64, from * 64 + i * 16, 1); }
    js::bind(ELEMENTS, tri);
    js::hold(0);
    a
}
/// How many points wide a box is in the picture, 0 if it is beside it.
fn in_sight(m: &[f32; 16], b: Aabb3, w: u32, h: u32) -> f64 {
    if b.is_empty() { return 0.0; }
    let (mut lo, mut hi, mut out, mut near) = ([f64::MAX; 2], [f64::MIN; 2], [0; 4], false);
    for p in corners(b) {
        let c = |r: usize| f64::from(m[r]) * p.x + f64::from(m[4 + r]) * p.y + f64::from(m[8 + r]) * p.z + f64::from(m[12 + r]);
        let (x, y, k) = (c(0), c(1), c(3));
        for (n, past) in [x < -k, x > k, y < -k, y > k].into_iter().enumerate() { if past { out[n] += 1; } }
        if k <= 1e-9 { near = true; continue; }
        for (j, v) in [x / k * f64::from(w) / 2.0, y / k * f64::from(h) / 2.0].into_iter().enumerate() { lo[j] = lo[j].min(v); hi[j] = hi[j].max(v); }
    }
    if out.contains(&8) { return 0.0; }
    if near { f64::INFINITY } else { (hi[0] - lo[0]).max(hi[1] - lo[1]) }
}
