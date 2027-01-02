//! The program inside of the page: what stands there, and what fingers, mouse and keys do with it.
#![allow(clippy::too_many_arguments)]
mod gl;
mod js;

use crate::pack::{self, Kind, Model, On};
use app_joint::{Assembly, CompId, Drag, JointId, Leg, Target, Track, Unit, Val};
use app_stage::cam::{Cam, DEEP, Eye, FLAT};
use app_stage::gauge::{self, Hull, Thing};
use app_stage::mesh::corner;

use app_stage::{Cut, EdgeLine, Item, Look, Mesh, Scene};
use gl::{Fine, Gl, Marks};
use js::H;
use kern_math::{Aabb3, Transform, Vec3};
use std::cell::RefCell;
use std::sync::Arc;

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
fn with(f: impl FnOnce(&mut App)) { APP.with_borrow_mut(|a| if let Some(a) = a { f(a); }); }
fn begin(b: &[u8], coarse: bool, calm: bool) -> bool {
    std::panic::set_hook(Box::new(|i| js::sorry(&format!("Something went wrong in this page. Load it again to go on. ({i})"))));
    let Some(m) = Model::read(b) else { js::sorry("The design in this file is damaged."); return false };
    let a = App::new(m, coarse, calm);
    APP.with_borrow_mut(|o| *o = Some(a));
    js::next();
    true
}

/// What a button does is its kind in the upper eight bits, and which one it is below.
mod does {
    pub const TOOL: u32 = 1; pub const SIDE: u32 = 2; pub const AXIS: u32 = 3; pub const FLIP: u32 = 4; pub const DEEP: u32 = 5; pub const WHOLE: u32 = 6;
    pub const APART: u32 = 7; pub const PULL: u32 = 8; pub const SLIDE: u32 = 9; pub const PLAY: u32 = 10; pub const POSE: u32 = 11; pub const POSES: u32 = 12;
    pub const PART: u32 = 13; pub const EYE: u32 = 14; pub const GROUP_EYE: u32 = 15; pub const FOLD: u32 = 16; pub const NOTE: u32 = 17; pub const AGAIN: u32 = 18;
    pub const HIDE: u32 = 19; pub const ONLY: u32 = 20; pub const SHUT: u32 = 21; pub const ALL: u32 = 22; pub const CLOSE: u32 = 23; pub const OVER: u32 = 24; pub const OUT: u32 = 25;
    pub const BACK: u32 = 26; pub const SEE: u32 = 27; pub const PARTS: u32 = 28; pub const FIT: u32 = 29;
}
const CLICK: u32 = 0; const INPUT: u32 = 1; const ENTER: u32 = 3; const LEAVE: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool { View = 0, Cut = 1, Measure = 2, Apart = 3, Move = 4, Notes = 5 }
const TOOLS: [(Tool, &str, &str); 6] = [(Tool::View, "view", "View"), (Tool::Cut, "cut", "Cut open"), (Tool::Measure, "measure", "Measure"), (Tool::Apart, "apart", "Pull apart"), (Tool::Move, "move", "Move"), (Tool::Notes, "notes", "Notes")];

/// A finger or the mouse on the stage: where it is, and where it came down.
struct Hand { id: i32, at: (f64, f64), from: (f64, f64), button: u32, moved: bool, when: f64 }
/// A place that was picked for measuring: of which part, which face or edge.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pick { part: usize, face: Option<usize>, edge: Option<usize>, at: Vec3 }
/// A number of a joint that can be moved here.
struct Slide { joint: usize, k: u8, unit: Unit, lo: f64, hi: f64, bar: H, say: H }
/// One joint with all its numbers, and its button.
struct Mover { joint: JointId, play: H }
enum Flow { /** The joints go on by themselves. */ Joints { t: Track, at: f64, again: bool, play: H }, Apart { to: f64 } }
struct Row { all: H, eye: H, name: String }
struct Flag { all: H, row: H, far: bool }

pub struct App {
    m: Model, scene: Scene, gl: Gl,
    /// Where the triangles of each face of each shape lie, and the look each face has of its own.
    faces: Vec<Vec<(u32, u32)>>, own: Vec<Vec<u32>>, table: Vec<[[f32; 4]; 2]>, forms: Vec<u32>,
    /// Where everything stands while the joints do not move and nothing is pulled apart.
    home: Vec<Transform>, bounds: Vec<Aabb3>,
    asm: Option<Assembly>, first: Option<Assembly>, comps: Vec<CompId>, slides: Vec<Slide>, movers: Vec<Mover>, moves_made: bool,
    hidden: Vec<bool>, sel: Option<usize>, hot: Option<Pick>, over: Option<usize>, picks: Vec<Pick>, read: Option<(Vec3, Vec3)>,
    tool: Option<Tool>, parts: bool, cut: Option<(usize, bool, f64)>, apart: f64, flow: Option<Flow>, fly: Option<(Cam, Cam, f64)>,
    hands: Vec<Hand>, pivot: Vec3, pull: Option<Drag>, tapped: f64, chosen_note: Option<usize>,
    size: (f64, f64, f64), coarse: bool, calm: bool, slow: bool,
    now: f64, dirty: bool, stirred: bool, moved_at: f64, drawn_at: f64, level: usize, floor: usize, pace: f64, good: u32, full: bool, moving: bool,
    rows: Vec<Row>, groups: Vec<(H, H, H, bool)>, flags: Vec<Flag>, told_hint: bool, /** The view follows what is pulled apart, until somebody turns it. */ follows: bool,
}

fn num(v: f64, digits: usize) -> String {
    if !v.is_finite() { return "–".into(); }
    let s = format!("{:.*}", digits, v.abs());
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if v < 0.0 && s != "0" { format!("−{s}") } else { s }
}
fn grams(g: f64) -> String { if g >= 1000.0 { format!("{} kg", num(g / 1000.0, 2)) } else { format!("{} g", num(g, if g < 10.0 { 1 } else { 0 })) } }
fn unit(v: f64, u: Unit, exact: bool) -> String { match u { Unit::Degrees => format!("{}°", num(v, 0)), Unit::Mm if exact => format!("{} mm", num(v, 1)), Unit::Mm => String::new() } }
fn button(up: H, class: &str, words: &str, code: u32) -> H { let b = js::make("button", up, class); js::say(b, "type", "button"); js::text(b, words); js::on(b, CLICK, code); b }
fn code(kind: u32, which: usize) -> u32 { kind << 24 | which as u32 & 0xff_ffff }
fn middle(p: &[Hand]) -> (f64, f64) { ((p[0].at.0 + p[1].at.0) / 2.0, (p[0].at.1 + p[1].at.1) / 2.0) }
fn apart(p: &[Hand]) -> f64 { (p[0].at.0 - p[1].at.0).hypot(p[0].at.1 - p[1].at.1).max(1.0) }

/// Triangles and lines of a shape, where the triangles of each face lie, and which look each face has of its own.
fn mesh(f: &pack::Form) -> (Mesh, Vec<(u32, u32)>, Vec<u32>) {
    let (mut v, mut tri, mut at, mut own) = (vec![], vec![], vec![], vec![]);
    for (i, q) in f.faces.iter().enumerate() {
        let first = v.len() as u32;
        at.push((tri.len() as u32, q.tri.len() as u32));
        own.push(q.look.map_or(0, |l| l + 1));
        v.extend(q.at.iter().zip(&q.out).map(|(p, n)| corner(f.place(*p), pack::unfolded(*n), i as u32)));
        tri.extend(q.tri.iter().map(|t| t.map(|i| i + first)));
    }
    let edges = f.edges.iter().map(|e| EdgeLine { pts: e.at.iter().map(|p| f.place(*p)).collect(), sharp: e.sharp, faces: [0; 2] }).collect();
    (Mesh::new(v, tri, f.faces.len(), edges), at, own)
}

impl App {
    fn new(m: Model, coarse: bool, calm: bool) -> Self {
        let made: Vec<_> = m.forms.iter().map(mesh).collect();
        let (mut meshes, mut faces, mut own) = (vec![], vec![], vec![]);
        for (a, b, c) in made { meshes.push(Arc::new(a)); faces.push(b); own.push(c); }
        let table: Vec<[[f32; 4]; 2]> = m.looks.iter().map(|l| { let c = l.color.map(|c| f32::from(c) / 255.0); [[c[0], c[1], c[2], l.metal], [l.rough, 0.0, 0.0, 0.0]] }).collect();
        let forms: Vec<u32> = m.stands.iter().map(|s| s.form).collect();
        let gl = Gl::new(&meshes, &own, &forms, &table);
        let asm = (!m.joints.is_empty()).then(|| Assembly::from_text(&m.joints).ok()).flatten();
        let comps = asm.as_ref().map_or(vec![], |a| a.components().iter().map(|c| c.id).collect());
        let mut scene = Scene { look: if js::dark() { Look::DARK } else { Look::LIGHT }, ..Scene::default() };
        for s in &m.stands {
            let mut i = Item::new(meshes[s.form as usize].clone());
            i.cap = !m.forms[s.form as usize].open;
            if m.looks[s.look as usize].clear { (i.alpha, i.alpha_goal) = (0.5, 0.5); }
            scene.items.push(i);
        }
        let n = m.stands.len();
        let home = m.stands.iter().map(|s| pack::placed(&s.place).unwrap_or(Transform::IDENTITY)).collect();
        let slow = js::slow();
        scene.cam = Cam { yaw: m.yaw, pitch: m.pitch, ..Cam::default() };
        let mut a = Self {
            faces, own, table, forms, scene, gl, home, bounds: vec![Aabb3::EMPTY; n], first: asm.clone(), asm, comps, slides: vec![], movers: vec![], moves_made: false, hidden: vec![false; n], sel: None, hot: None, over: None, picks: vec![], read: None,
            tool: None, parts: false, cut: None, apart: 0.0, flow: None, fly: None, hands: vec![], pivot: Vec3::ZERO, pull: None, tapped: -1e9, chosen_note: None, size: (0.0, 0.0, 1.0), coarse, calm, slow,
            now: 0.0, dirty: true, stirred: false, moved_at: -1e9, drawn_at: 0.0, level: if slow { 3 } else if coarse { 1 } else { 0 }, floor: 0, pace: 16.0, good: 0, full: false, moving: false, rows: vec![], groups: vec![], flags: vec![], told_hint: false, follows: false, m,
        };
        a.settle();
        a.build();
        a
    }

    // ---- the page around the stage ----

    fn build(&mut self) {
        let n = self.m.stands.len();
        let all: f64 = self.m.stands.iter().map(|s| s.grams).sum();
        let mut told = if n == 1 { self.m.stands[0].stuff.clone() } else { match self.m.parts() { 1 => String::new(), n => format!("{n} parts") } };
        if all > 0.0 && self.m.stands.iter().all(|s| s.grams > 0.0) { if !told.is_empty() { told.push_str(" · "); } told.push_str(&grams(all)); }
        js::text(js::find("told"), &told);
        let some = |t: Tool| match t { Tool::View | Tool::Cut => true, Tool::Measure => self.m.exact, Tool::Apart => self.m.stands.iter().any(|s| s.apart.norm() > 1e-6), Tool::Move => self.asm.as_ref().is_some_and(|a| a.joints().iter().any(|j| j.kind.free() > 0)), Tool::Notes => !self.m.notes.is_empty() };
        for (t, id, _) in TOOLS { let b = js::find(&format!("to-{id}")); js::show(b, some(t)); js::on(b, CLICK, code(does::TOOL, t as usize)); }
        let b = js::find("to-parts");
        js::show(b, n > 1);
        js::on(b, CLICK, code(does::PARTS, 0));
        js::on(js::find("to-fit"), CLICK, code(does::FIT, 0));
        for (i, s) in ["tilted", "front", "back", "left", "right", "top", "bottom"].into_iter().enumerate() { js::on(js::find(s), CLICK, code(does::SIDE, i)); }
        for (i, s) in ["side-x", "side-y", "side-z"].into_iter().enumerate() { js::on(js::find(s), CLICK, code(does::AXIS, i)); }
        for (s, k) in [("flip", does::FLIP), ("whole", does::WHOLE), ("pull", does::PULL), ("poses", does::POSES), ("back-again", does::BACK), ("again", does::AGAIN), ("hide", does::HIDE), ("only", does::ONLY), ("see", does::SEE), ("shut", does::SHUT), ("all", does::ALL), ("close", does::CLOSE), ("list-close", does::PARTS)] { js::on(js::find(s), CLICK, code(k, 0)); }
        js::on(js::find("deep"), INPUT, code(does::DEEP, 0));
        js::on(js::find("far"), INPUT, code(does::APART, 0));
        js::span(js::find("far"), 0.0, 1.0, 0.001, 0.0);
        self.list();
        for (i, n) in self.m.notes.iter().enumerate() {
            let all = js::make("div", js::find("flags"), "flag");
            let b = button(all, "dot", &format!("{}", i + 1), code(does::NOTE, i));
            js::say(b, "aria-label", &format!("Note {}", i + 1));
            js::text(js::make("p", all, ""), &n.text);
            let row = button(js::find("note-rows"), "note", "", code(does::NOTE, i));
            js::text(js::make("b", row, ""), &format!("{}", i + 1));
            js::text(js::make("span", row, ""), &n.text);
            self.flags.push(Flag { all, row, far: false });
        }
        js::text(js::find("hint"), if self.coarse { "Drag to turn. Two fingers move and zoom. Tap a part to see what it is." } else { "Drag to turn, with the right button to move, scroll to zoom. Click a part to see what it is." });
    }
    /// The parts by their groups. What is called the same stands together, as it came.
    fn list(&mut self) {
        let up = js::find("rows");
        let mut of: Vec<Vec<usize>> = vec![vec![]; self.m.groups.len() + 1];
        for (i, s) in self.m.stands.iter().enumerate() { of[s.group.map_or(0, |g| g as usize + 1)].push(i); }
        let mut inner: Vec<Vec<usize>> = vec![vec![]; self.m.groups.len() + 1];
        for (i, g) in self.m.groups.iter().enumerate() { inner[g.up.map_or(0, |g| g as usize + 1)].push(i); }
        self.rows = self.m.stands.iter().map(|s| Row { all: 0, eye: 0, name: s.name.to_lowercase() }).collect();
        self.groups = vec![(0, 0, 0, true); self.m.groups.len()];
        let mut work = vec![(0usize, up, 0u32, true)];
        while let Some((at, up, deep, parts)) = work.pop() {
            if !parts {
                let g = at - 1;
                let all = js::make("div", up, "row group");
                js::deep(all, deep - 1);
                let fold = button(all, "fold", "", code(does::FOLD, g));
                js::say(fold, "aria-expanded", "true");
                js::text(js::make("span", fold, ""), &self.m.groups[g].name);
                let eye = button(all, "eye", "", code(does::GROUP_EYE, g));
                js::say(eye, "aria-label", "Show or hide all of it");
                js::say(eye, "aria-pressed", "true");
                let kids = js::make("div", up, "kids");
                self.groups[g] = (all, eye, kids, true);
                work.push((at, kids, deep, true));
                continue;
            }
            for i in &of[at] {
                let all = js::make("div", up, "row");
                js::deep(all, deep);
                let b = button(all, "name", "", code(does::PART, *i));
                let c = self.m.looks[self.m.stands[*i].look as usize].color;
                js::hue(js::make("i", b, ""), u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]));
                js::text(js::make("span", b, ""), &self.m.stands[*i].name);
                if !self.coarse { js::on(all, ENTER, code(does::OVER, *i)); js::on(all, LEAVE, code(does::OUT, *i)); }
                let eye = button(all, "eye", "", code(does::EYE, *i));
                js::say(eye, "aria-label", "Show or hide it");
                js::say(eye, "aria-pressed", "true");
                (self.rows[*i].all, self.rows[*i].eye) = (all, eye);
            }
            for g in inner[at].iter().rev() { work.push((g + 1, up, deep + 1, false)); }
        }
    }
    /// What the search leaves of the list. A group shows if anything in it does.
    fn seek(&mut self, s: &str) {
        let s = s.trim().to_lowercase();
        let mut any = vec![false; self.groups.len()];
        for (i, r) in self.rows.iter().enumerate() {
            let on = s.split_whitespace().all(|w| r.name.contains(w));
            js::show(r.all, on);
            let mut g = self.m.stands[i].group;
            while let Some(k) = g.filter(|_| on) { any[k as usize] = true; g = self.m.groups[k as usize].up; }
        }
        for (i, g) in self.groups.iter().enumerate() { js::show(g.0, any[i]); js::show(g.2, any[i] && (g.3 || !s.is_empty())); }
    }
    fn in_group(&self, part: usize, g: usize) -> bool { let mut at = self.m.stands[part].group; while let Some(k) = at { if k as usize == g { return true; } at = self.m.groups[k as usize].up; } false }
    fn hide(&mut self, which: impl Fn(usize) -> Option<bool>) {
        for i in 0..self.hidden.len() { if let Some(h) = which(i) && h != self.hidden[i] { self.hidden[i] = h; js::say(self.rows[i].eye, "aria-pressed", if h { "false" } else { "true" }); } }
        for g in 0..self.groups.len() { let on = (0..self.hidden.len()).any(|i| !self.hidden[i] && self.in_group(i, g)); js::say(self.groups[g].1, "aria-pressed", if on { "true" } else { "false" }); }
        js::show(js::find("all"), self.hidden.iter().any(|h| *h));
        if self.sel.is_some_and(|s| self.hidden[s]) { self.select(None); }
        if self.picks.iter().any(|p| self.hidden[p.part]) { self.measure_again(); }
        self.hot = None;
        self.settle();
    }
    fn select(&mut self, s: Option<usize>) { let was = self.free(); if s.is_some() && self.parts && self.size.0 < 720.0 { self.parts = false; self.show_parts(); } self.choose(s); self.make_room(was); }
    fn choose(&mut self, s: Option<usize>) {
        if let Some(o) = self.sel { js::say(self.rows[o].all, "class", "row"); }
        self.sel = s;
        js::show(js::find("card"), s.is_some());
        if let Some(i) = s {
            js::say(self.rows[i].all, "class", "row on");
            if self.parts { js::reveal(self.rows[i].all); }
            let p = &self.m.stands[i];
            js::text(js::find("part-name"), &p.name);
            let up = js::find("part-rows");
            js::wipe(up);
            let put = |k: &str, v: &str| { let r = js::make("div", up, "fact"); js::text(js::make("span", r, ""), k); js::text(js::make("b", r, ""), v); };
            let mut names = vec![];
            let mut g = p.group;
            while let Some(k) = g { names.push(self.m.groups[k as usize].name.as_str()); g = self.m.groups[k as usize].up; }
            names.reverse();
            if !names.is_empty() { put("In", &names.join(" / ")); }
            if !p.stuff.is_empty() { put("Material", &p.stuff); }
            if p.grams > 0.0 { put("Weight", &grams(p.grams)); }
            if self.m.exact { let b = self.scene.items[i].mesh.bounds.size(); put("Size", &format!("{} × {} × {} mm", num(b.x, 2), num(b.y, 2), num(b.z, 2))); }
        }
        js::show(js::find("only"), self.m.stands.len() > 1);
        js::show(js::find("hide"), self.m.stands.len() > 1);
        self.dirty = true;
    }
    /// Opens a tool, or closes it if it is open.
    fn open(&mut self, t: Option<Tool>) {
        let t = if t == self.tool { None } else { t };
        let was = self.free();
        if self.tool == Some(Tool::Measure) { self.measure_again(); self.hot = None; }
        self.tool = t;
        if t.is_some() && self.size.0 < 720.0 && self.parts { self.parts = false; self.show_parts(); }
        js::show(js::find("panel"), t.is_some());
        for (k, id, words) in TOOLS {
            js::show(js::find(&format!("p-{id}")), t == Some(k));
            js::say(js::find(&format!("to-{id}")), "aria-pressed", if t == Some(k) { "true" } else { "false" });
            if t == Some(k) { js::text(js::find("panel-name"), words); }
        }
        match t {
            Some(Tool::Cut) if self.cut.is_none() => { let d = self.scene.eye(self.size.0, self.size.1).z; self.cut = Some((1, d.y >= 0.0, self.cut_start(1))); self.settle(); }
            Some(Tool::Measure) => { self.select(None); self.tell_reading(); }
            Some(Tool::Move) => self.make_moves(),
            _ => {}
        }
        self.cut_told();
        self.make_room(was);
        self.dirty = true;
    }
    fn show_parts(&mut self) { js::show(js::find("list"), self.parts); js::say(js::find("to-parts"), "aria-pressed", if self.parts { "true" } else { "false" }); if self.parts && self.size.0 < 720.0 && let Some(t) = self.tool { self.open(Some(t)); } }

    // ---- where everything stands ----

    /// How far everything reaches that shows, in one box.
    fn reach(&self) -> Aabb3 { self.bounds.iter().enumerate().filter(|(i, _)| !self.hidden[*i]).fold(Aabb3::EMPTY, |a, (_, b)| a.union(*b)) }
    /// Puts everything to its place after joints, pulling apart, hiding or cutting changed something.
    fn settle(&mut self) {
        let world: Vec<Transform> = self.asm.as_ref().map_or(vec![], |a| self.comps.iter().map(|c| a.world(*c).transform()).collect());
        for (i, s) in self.m.stands.iter().enumerate() {
            let mut t = match s.comp.and_then(|c| world.get(c as usize)) { Some(w) => self.home[i].then(w), None => self.home[i] };
            if self.apart > 0.0 { t = t.then(&Transform::translation(s.apart * self.apart)); }
            let o = &mut self.scene.items[i];
            (o.place, o.visible) = (t, !self.hidden[i]);
            self.bounds[i] = o.bounds();
        }
        self.cut_now();
        self.dirty = true;
    }
    /// Where a cut begins: in the middle, unless that is a gap or only a small thing is there. Then it goes through the middle of what shows most.
    fn cut_start(&self, axis: usize) -> f64 {
        let of = |p: Vec3| [p.x, p.y, p.z][axis];
        let b = self.reach();
        let (lo, wide) = (of(b.min), of(b.max) - of(b.min));
        if wide <= 0.0 { return 0.5; }
        let all: Vec<(f64, f64, f64)> = self.scene.items.iter().zip(&self.bounds).filter(|(i, _)| i.visible && i.cap).map(|(_, b)| { let s = b.size(); (of(b.min), of(b.max), s.x * s.y * s.z) }).collect();
        let worth = |d: f64| all.iter().filter(|q| q.0 < d && d < q.1).map(|q| q.2).sum::<f64>();
        let mid = lo + wide / 2.0;
        // the largest ones are enough to ask, as with thousands of parts nobody wants to wait
        let mut big = all.clone();
        big.sort_by(|a, b| b.2.total_cmp(&a.2));
        let (best, d) = big.iter().take(64).map(|q| (q.0 + q.1) / 2.0).fold((0.0, mid), |m, d| { let w = worth(d); if w > m.0 { (w, d) } else { m } });
        if worth(mid) * 3.0 >= best { 0.5 } else { ((d - lo) / wide).clamp(0.0, 1.0) }
    }
    fn cut_now(&mut self) {
        let was = self.scene.cut.is_some();
        self.scene.cut = self.cut.map(|(axis, up, at)| {
            let b = self.reach();
            let (n, lo, hi) = match axis { 0 => (Vec3::X, b.min.x, b.max.x), 1 => (Vec3::Y, b.min.y, b.max.y), _ => (Vec3::Z, b.min.z, b.max.z) };
            // a little less than all, so that something is left at both ends
            let d = lo + (hi - lo) * (0.0005 + at * 0.999);
            if up { Cut { n, d } } else { Cut { n: -n, d: -d } }
        });
        let Some(c) = self.scene.cut else { if was { self.gl.caps(&[]); } return };
        let x = (if c.n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).cross(c.n).normalized().unwrap_or(Vec3::X);
        let y = c.n.cross(x);
        let mut out = vec![];
        for (k, i) in self.scene.items.iter().enumerate().filter(|(_, i)| i.visible && i.cap) {
            let n = i.place.inverse().direction(c.n);
            let here = Cut { n, d: c.d - c.n.dot(i.place.point(Vec3::ZERO)) };
            let gap = (6.5 + (k % 3) as f64 * 1.5) * if k % 2 == 0 { 1.0 } else { -1.0 };
            for (_, t) in app_stage::filled(&i.mesh.slice(here), here) { for p in t { let p = i.place.point(p); out.push([p.x, p.y, p.z, p.dot(x), p.dot(y), gap].map(|v| v as f32)); } }
        }
        self.gl.caps(&out);
    }
    fn cut_told(&self) {
        let on = self.cut.is_some();
        js::say(js::find("to-cut"), "data-on", if on { "1" } else { "0" });
        let Some((axis, up, at)) = self.cut else { return };
        for (i, s) in ["side-x", "side-y", "side-z"].into_iter().enumerate() { js::say(js::find(s), "aria-pressed", if i == axis { "true" } else { "false" }); }
        let at = if up { at } else { 1.0 - at };
        js::span(js::find("deep"), 0.0, 1.0, 0.001, 1.0 - at);
    }
    fn busy(&mut self) { (self.stirred, self.dirty) = (true, true); }
    fn free(&self) -> [f64; 4] {
        // what the panels cover, as the style of the page lays them out
        let (w, h, _) = self.size;
        if w < 720.0 { let up = [("panel", self.tool.is_some()), ("card", self.tool.is_none() && self.sel.is_some()), ("list", self.parts)].into_iter().filter(|p| p.1).map(|p| js::high(js::find(p.0))).fold(0.0, f64::max); return [0.0, 64.0, 0.0, (84.0 + up).min(h * 0.7)]; }
        [if self.parts { 310.0 } else { 0.0 }, 64.0, if self.tool.is_some() || self.sel.is_some() { 310.0 } else { 0.0 }, 84.0]
    }
    /// On a small screen what was seen moves into what a panel leaves free.
    fn make_room(&mut self, was: [f64; 4]) {
        let (w, h, _) = self.size;
        if !(1.0..720.0).contains(&w) { return; }
        let now = self.free();
        let k = (h - was[1] - was[3]) / (h - now[1] - now[3]);
        if (k - 1.0).abs() < 1e-3 { return; }
        let c = self.fly.map_or(self.scene.cam, |f| f.1);
        let e = c.eye(w, h, Aabb3::EMPTY);
        let (a, b) = ((was[1] - was[3]) * c.h / h, (now[1] - now[3]) * c.h * k / h);
        self.fly(Cam { h: c.h * k, t: c.t + e.y * (b - a), ..c });
    }
    fn fly(&mut self, to: Cam) { if self.calm || self.size.0 < 1.0 { self.scene.cam = to; self.busy(); } else { self.fly = Some((self.scene.cam, to, self.now)); self.dirty = true; } self.follows = false; }
    fn fit(&mut self, b: Aabb3, side: Option<(f64, f64)>, fov: f64) { let (w, h, _) = self.size; if b.is_empty() { return; } let c = self.fly.map_or(self.scene.cam, |f| f.1); let (yaw, pitch) = side.unwrap_or((c.yaw, c.pitch)); let to = Cam { yaw, pitch, fov, ..c }.fit(b, w, h, self.free(), 1.12); self.fly(Cam { fov, ..to }); }
    fn side(&mut self, i: usize) {
        let d = match i { 1 => -Vec3::Y, 2 => Vec3::Y, 3 => -Vec3::X, 4 => Vec3::X, 5 => Vec3::Z, 6 => -Vec3::Z, _ => { let (y, p) = (self.m.yaw, self.m.pitch); return self.fit(self.reach(), Some((y, p)), DEEP); } };
        let s = if d.z.abs() > 0.5 { (-std::f64::consts::FRAC_PI_2, d.z * std::f64::consts::FRAC_PI_2) } else { self.scene.cam.facing(d) };
        self.fit(self.reach(), Some(s), FLAT);
    }

    // ---- joints ----

    fn make_moves(&mut self) {
        if self.moves_made { return; }
        self.moves_made = true;
        let Some(a) = &self.asm else { return };
        let up = js::find("joints");
        for (n, j) in a.joints().iter().enumerate().filter(|(_, j)| j.on && j.kind.free() > 0) {
            let mut list = vec![];
            for (k, ((u, word), v)) in j.kind.values().iter().zip(j.values()).enumerate() {
                let free = if *u == Unit::Degrees { 180.0 } else { a.size() * 0.15 };
                let Ok(r) = a.range(j.id.val(k as u8)) else { continue };
                let (lo, hi) = (r.lo.unwrap_or(v.now - free).max(v.now - 2.0 * free), r.hi.unwrap_or(v.now + free).min(v.now + 2.0 * free));
                if hi - lo > 1e-6 { list.push((k as u8, *u, *word, lo, hi)); }
            }
            if list.is_empty() { continue; }
            let all = js::make("div", up, "joint");
            let head = js::make("div", all, "joint-head");
            let name = if j.name.trim().is_empty() { let who = |c: CompId| a.component(c).map_or("the ground", |c| c.name.as_str()); format!("{} to {}", who(j.a.on), who(j.b.on)) } else { j.name.trim().to_string() };
            js::text(js::make("b", head, ""), &name);
            let play = button(head, "play", "", code(does::PLAY, self.movers.len()));
            js::say(play, "aria-label", "Move it to and fro");
            self.movers.push(Mover { joint: j.id, play });
            let many = list.len() > 1;
            for (k, unit, word, lo, hi) in list {
                let l = js::make("label", all, "slide");
                if many { js::text(js::make("span", l, ""), word); }
                let bar = js::make("input", l, "");
                js::say(bar, "type", "range");
                js::say(bar, "aria-label", &format!("{name}, {word}"));
                js::on(bar, INPUT, code(does::SLIDE, self.slides.len()));
                js::span(bar, lo, hi, (hi - lo) / 1000.0, lo);
                let say = js::make("output", l, "");
                self.slides.push(Slide { joint: n, k, unit, lo, hi, bar, say });
            }
        }
        js::show(js::find("still"), self.slides.is_empty());
        for (i, p) in self.m.poses.iter().enumerate() { button(js::find("pose-rows"), "chip", &p.name, code(does::POSE, i)); }
        js::show(js::find("poses"), self.m.poses.len() > 1);
        self.tell_joints(None);
    }
    /// Writes where the joints are. The slider that is being moved stays under the finger.
    fn tell_joints(&self, but: Option<usize>) {
        let Some(a) = &self.asm else { return };
        for (i, s) in self.slides.iter().enumerate() {
            let Some(v) = a.joints().get(s.joint).and_then(|j| j.values().get(s.k as usize)).map(|v| v.now) else { continue };
            // a wheel that went around several times stands where it would without them
            let v = if s.unit == Unit::Degrees && s.hi - s.lo >= 359.9 { s.lo + (v - s.lo).rem_euclid(360.0) } else { v };
            if but != Some(i) { js::span(s.bar, s.lo, s.hi, (s.hi - s.lo) / 1000.0, v); }
            js::text(s.say, &unit(v, s.unit, self.m.exact));
        }
    }
    fn why(&self, s: &str) { js::text(js::find("why"), s); }
    fn slide(&mut self, i: usize, to: f64) {
        self.stop();
        let (Some(a), Some(s)) = (&mut self.asm, self.slides.get(i)) else { return };
        let Some(j) = a.joints().get(s.joint) else { return };
        let v = j.id.val(s.k);
        let mut why = String::new();
        if let Err(e) = a.go(v, to) { if let Some(r) = e.reach { a.go(v, r).ok(); } why = e.why.into(); }
        self.why(&why);
        self.tell_joints(Some(i));
        self.joints_moved();
    }
    fn joints_moved(&mut self) { if !self.picks.is_empty() { self.measure_again(); } self.settle(); self.busy(); }
    fn run(&mut self, t: Track, again: bool, play: H) { js::say(play, "aria-pressed", "true"); self.flow = Some(Flow::Joints { t, at: 0.0, again, play }); self.dirty = true; }
    /// Ends what goes on by itself. True if something did.
    fn stop(&mut self) -> bool { match self.flow.take() { Some(Flow::Joints { play, .. }) => { js::say(play, "aria-pressed", "false"); true } Some(Flow::Apart { .. }) => { js::say(js::find("pull"), "aria-pressed", "false"); true } None => false } }
    fn play(&mut self, i: usize) {
        let was = matches!(&self.flow, Some(Flow::Joints { play, .. }) if self.movers.get(i).is_some_and(|m| m.play == *play));
        self.stop();
        if was { return; }
        let (Some(a), Some(m)) = (&self.asm, self.movers.get(i)) else { return };
        let Some(j) = a.joint(m.joint) else { return };
        let (mut legs, free) = (vec![], a.size().max(1.0) * 0.15);
        for (k, v) in j.values().iter().enumerate() {
            let Some(s) = self.slides.iter().find(|s| a.joints().get(s.joint).is_some_and(|q| q.id == m.joint) && usize::from(s.k) == k) else { continue };
            let val = m.joint.val(k as u8);
            if s.unit == Unit::Degrees && s.hi - s.lo >= 359.9 { legs.push(Leg::new(val, v.now + 360.0).seconds(4.0).even()); continue; }
            let time = |by: f64| (by.abs() / if s.unit == Unit::Degrees { 60.0 } else { free }).clamp(0.4, 4.0);
            for (from, to) in [(v.now, s.hi), (s.hi, s.lo), (s.lo, v.now)] { if (to - from).abs() > 1e-6 { legs.push(Leg::new(val, to).seconds(time(to - from))); } }
        }
        let play = m.play;
        match a.motion(&legs, 30.0) { Ok(t) => { self.why(""); self.run(t, true, play); } Err(e) => self.why(&e.why.english()) }
    }
    fn leg(&self, i: usize) -> Option<Leg> {
        let (a, p) = (self.asm.as_ref()?, self.m.poses.get(i)?);
        let to: Vec<(Val, f64)> = p.at.iter().filter_map(|(j, k, v)| Some((a.joints().get(*j as usize)?.id.val(u8::try_from(*k).ok()?), *v))).collect();
        (!to.is_empty()).then_some(Leg { to, seconds: p.secs.clamp(0.1, 60.0), even: false })
    }
    fn pose(&mut self, i: usize) { self.stop(); let (Some(l), Some(a)) = (self.leg(i), &self.asm) else { return }; match a.motion(&[l], 30.0) { Ok(t) => { self.why(""); self.run(t, false, 0); } Err(e) => self.why(&e.why.english()) } }
    fn poses(&mut self) {
        let play = js::find("poses");
        if self.stop() { return; }
        let mut legs: Vec<Leg> = (0..self.m.poses.len()).filter_map(|i| self.leg(i)).collect();
        if legs.len() > 1 { legs.push(legs[0].clone()); }
        let Some(a) = &mut self.asm else { return };
        // it begins at the first one
        if let Some(l) = legs.first() && let Ok(t) = a.motion(std::slice::from_ref(l), 10.0) { t.show(a, t.seconds()); if legs.len() > 1 { legs.remove(0); } }
        match a.motion(&legs, 30.0) { Ok(t) => { self.why(""); self.run(t, true, play); } Err(e) => self.why(&e.why.english()) }
    }

    // ---- measuring ----

    fn eye(&self) -> Eye { self.scene.cam.eye(self.size.0, self.size.1, self.reach()) }
    fn pick(&self, x: f64, y: f64, touch: bool) -> Option<Pick> {
        let e = self.eye();
        if let Some(p) = self.scene.edge(&e, x, y, if touch { 16.0 } else { 7.0 }, false) { return Some(Pick { part: p.item, face: None, edge: Some(p.edge), at: p.p }); }
        self.scene.face(&e, x, y).map(|p| Pick { part: p.item, face: Some(p.face as usize), edge: None, at: p.p })
    }
    fn form(&self, p: &Pick) -> &pack::Form { &self.m.forms[self.m.stands[p.part].form as usize] }
    fn thing(&self, p: &Pick) -> Thing {
        let (t, f) = (&self.scene.items[p.part].place, self.form(p));
        if let Some(i) = p.face {
            return match f.faces[i].on { On::Flat { o, n } => Thing::Flat { o: t.point(o), n: t.direction(n) }, On::Cylinder { o, axis, .. } | On::Ring { o, axis, .. } => Thing::Axis { o: t.point(o), d: t.direction(axis) }, On::Cone { tip, axis, .. } => Thing::Axis { o: t.point(tip), d: t.direction(axis) }, On::Ball { o, .. } => Thing::Ball { o: t.point(o) }, On::Free => Thing::Other };
        }
        let Some(e) = p.edge.map(|i| &f.edges[i]) else { return Thing::Other };
        match e.kind { Kind::Circle { o, axis, .. } => Thing::Axis { o: t.point(o), d: t.direction(axis) }, Kind::Line => { let (a, b) = (f.place(e.at[0]), f.place(e.at[e.at.len() - 1])); (b - a).normalized().map_or(Thing::Other, |d| Thing::Line { o: t.point(a), d: t.direction(d) }) } Kind::Free => Thing::Other }
    }
    fn hull(&self, p: &Pick) -> Hull {
        let i = &self.scene.items[p.part];
        if let Some(f) = p.face { return Hull::face(i.mesh.triangles_of(f as u32).map(|t| t.map(|p| i.place.point(p))).collect()); }
        Hull::edge(&p.edge.map_or(vec![], |e| i.mesh.edges[e].pts.iter().map(|p| i.place.point(*p)).collect::<Vec<_>>()))
    }
    fn straight(&self, p: &Pick) -> bool { let f = self.form(p); p.face.is_some_and(|i| matches!(f.faces[i].on, On::Flat { .. })) || p.edge.is_some_and(|i| f.edges[i].kind == Kind::Line) }
    fn measure_again(&mut self) { self.picks.clear(); self.read = None; self.tell_reading(); self.dirty = true; }
    fn measure(&mut self, x: f64, y: f64, touch: bool) { let p = self.pick(x, y, touch); if self.picks.len() > 1 { self.picks.clear(); } if let Some(p) = p { if self.picks.first().is_some_and(|q| q.part == p.part && q.face == p.face && q.edge == p.edge) { self.picks.clear(); } self.picks.push(p); } else { self.picks.clear(); } self.tell_reading(); self.dirty = true; }
    fn tell_reading(&mut self) {
        let up = js::find("reading");
        js::wipe(up);
        self.read = None;
        let big = |say: &str, v: &str| { js::text(js::make("p", up, "say"), say); js::text(js::make("p", up, "big"), v); };
        let row = |k: &str, v: &str| { let r = js::make("div", up, "fact"); js::text(js::make("span", r, ""), k); js::text(js::make("b", r, ""), v); };
        js::show(js::find("again"), !self.picks.is_empty());
        let (touch, label) = (self.coarse, js::find("size"));
        js::show(label, false);
        js::text(js::find("how"), match (self.picks.len(), touch) { (0, true) => "Tap a face or an edge.", (0, _) => "Click a face or an edge.", (1, true) => "Tap a second one for what lies between them.", (1, _) => "Click a second one for what lies between them.", _ => "" });
        match self.picks[..] {
            [p] => {
                let f = self.form(&p);
                if let Some(i) = p.edge {
                    let e = &f.edges[i];
                    if let Kind::Circle { r, .. } = e.kind { big("Diameter", &format!("⌀{} mm", num(2.0 * r, 3))); row("Length", &format!("{} mm", num(e.len, 3))); } else { big("Length", &format!("{} mm", num(e.len, 3))); }
                } else if let Some(i) = p.face {
                    let q = &f.faces[i];
                    match q.on { On::Cylinder { r, .. } | On::Ball { r, .. } => big("Diameter", &format!("⌀{} mm", num(2.0 * r, 3))), On::Cone { half, .. } => big("Opens by", &format!("{}°", num(2.0 * half.to_degrees(), 2))), On::Ring { minor, .. } => big("Radius", &format!("R{} mm", num(minor, 3))), _ => {} }
                    row("Area", &format!("{} mm²", num(q.area, if q.area < 100.0 { 2 } else { 1 })));
                }
            }
            [p, q] => {
                let close = || gauge::nearest(&self.hull(&p), &self.hull(&q));
                let Some(r) = gauge::between(self.thing(&p), self.thing(&q), [p.at, q.at], close) else { return };
                // places on bent faces come from their triangles, which are a little beside them
                let rough = !(self.straight(&p) && self.straight(&q));
                let tell = |name: &str, v: f64, degrees: bool, digits: usize, from: bool| format!("{}{}{}", if from && rough && !degrees { "about " } else { "" }, num(v, if from && rough { digits.min(2) } else { digits }), if degrees { "°".into() } else { format!(" mm{}", if name.is_empty() { " " } else { "" }) });
                let near = r.say == "Nearest places";
                let v = tell("-", r.value, r.degrees, if r.degrees { 2 } else { 3 }, near);
                big(r.say, &v);
                for q in &r.rows { row(q.name, &tell("-", q.value, q.degrees, q.digits, near || q.name == "Nearest places")); }
                js::text(label, &v);
                self.read = Some((r.a, r.b));
            }
            _ => {}
        }
    }

    // ---- what is pressed on the page ----

    fn act(&mut self, c: u32, v: f64) {
        let i = (c & 0xff_ffff) as usize;
        self.quiet();
        match c >> 24 {
            does::TOOL => { let t = TOOLS.iter().find(|t| t.0 as usize == i).map(|t| t.0); self.open(t); }
            does::CLOSE => self.open(None),
            does::PARTS => { let was = self.free(); if self.size.0 < 720.0 && !self.parts { self.choose(None); } self.parts = !self.parts; self.show_parts(); self.make_room(was); }
            does::FIT => self.fit(self.reach(), None, self.scene.cam.fov),
            does::SIDE => self.side(i),
            does::AXIS => { let d = self.eye().z; let up = [d.x, d.y, d.z][i.min(2)] >= 0.0; self.cut = Some((i.min(2), up, self.cut_start(i.min(2)))); self.cut_told(); self.settle(); }
            does::FLIP => if let Some((_, up, _)) = &mut self.cut { *up = !*up; self.cut_told(); self.settle(); },
            does::DEEP => if let Some((_, up, at)) = &mut self.cut { *at = if *up { 1.0 - v } else { v }.clamp(0.0, 1.0); self.cut_now(); self.busy(); },
            does::WHOLE => { self.cut = None; self.settle(); if self.tool == Some(Tool::Cut) { self.open(None); } else { self.cut_told(); } }
            does::APART => { self.stop(); self.pull_to(v); }
            does::PULL => if !self.stop() { let to = if self.apart > 0.5 { 0.0 } else { 1.0 }; if self.calm { self.pull_to(to); js::span(js::find("far"), 0.0, 1.0, 0.001, to); } else { js::say(js::find("pull"), "aria-pressed", "true"); self.flow = Some(Flow::Apart { to }); self.dirty = true; } },
            does::SLIDE => self.slide(i, v),
            does::PLAY => self.play(i),
            does::POSE => self.pose(i),
            does::POSES => self.poses(),
            does::BACK => { self.stop(); self.asm = self.first.clone(); self.why(""); self.tell_joints(None); self.joints_moved(); }
            does::PART => { let s = if self.sel == Some(i) { None } else { Some(i) }; if s.is_some() && self.hidden.get(i) == Some(&true) { self.hide(|k| (k == i).then_some(false)); } if i < self.rows.len() { self.select(s); } }
            does::EYE => { let h = self.hidden.get(i) == Some(&false); self.hide(|k| (k == i).then_some(h)); }
            does::GROUP_EYE => { let of: Vec<bool> = (0..self.hidden.len()).map(|k| self.in_group(k, i)).collect(); let h = of.iter().zip(&self.hidden).any(|(o, h)| *o && !*h); self.hide(|k| of[k].then_some(h)); }
            does::FOLD => if let Some(g) = self.groups.get_mut(i) { g.3 = !g.3; js::show(g.2, g.3); js::say(g.0, "class", if g.3 { "row group" } else { "row group shut" }); },
            does::NOTE => self.note(i),
            does::AGAIN => self.measure_again(),
            does::HIDE => if let Some(s) = self.sel { self.hide(|k| (k == s).then_some(true)); },
            does::ONLY => if let Some(s) = self.sel { self.hide(|k| Some(k != s)); self.fit(self.reach(), None, self.scene.cam.fov); },
            does::SEE => if let Some(s) = self.sel { self.fit(self.bounds[s], None, self.scene.cam.fov); },
            does::SHUT => self.select(None),
            does::ALL => { self.hide(|_| Some(false)); }
            does::OVER => { self.over = Some(i); self.hover_dirty(); }
            does::OUT => { if self.over == Some(i) { self.over = None; self.hover_dirty(); } }
            _ => {}
        }
    }
    /// The words that say how to turn it have done their work.
    fn quiet(&mut self) { if !self.told_hint { self.told_hint = true; js::say(js::find("hint"), "class", "gone"); } }
    fn hover_dirty(&mut self) { if !self.slow { self.dirty = true; } }
    fn pull_to(&mut self, v: f64) {
        self.apart = v.clamp(0.0, 1.0);
        if !self.picks.is_empty() { self.measure_again(); }
        self.settle();
        let c = self.scene.cam.fit(self.reach(), self.size.0, self.size.1, self.free(), 1.12);
        if self.follows || c.h > self.scene.cam.h { (self.scene.cam, self.follows, self.fly) = (c, true, None); }
        self.busy();
        js::say(js::find("to-apart"), "data-on", if self.apart > 0.0 { "1" } else { "0" }); js::text(js::find("pull"), if self.apart > 0.5 { "Put together" } else { "Pull apart" }); }
    fn note(&mut self, i: usize) {
        let new = if self.chosen_note == Some(i) { None } else { Some(i) };
        self.chosen_note = new;
        for (k, f) in self.flags.iter().enumerate() { js::say(f.row, "aria-pressed", if new == Some(k) { "true" } else { "false" }); }
        let Some(n) = new.and_then(|i| self.m.notes.get(i)) else { self.dirty = true; return };
        let (s, at, out) = (n.stand as usize, n.at, n.out);
        if self.hidden[s] { self.hide(|k| (k == s).then_some(false)); }
        let t = self.scene.items[s].place;
        let (p, d) = (t.point(at), t.direction(out));
        // from where the place is seen: as now if it is, else a little from the side of where it looks
        let c = self.scene.cam;
        let e = self.eye();
        let (x, y, _) = e.project(p);
        let free = self.free();
        if d.dot(e.z) > 0.25 && self.scene.clear(&e, p) && x > free[0] + 20.0 && x < e.w - free[2] - 20.0 && y > free[1] && y < e.high - free[3] - 20.0 { self.dirty = true; return; }
        let d = d.normalized().unwrap_or(Vec3::Z);
        let yaw = if d.z.abs() > 0.95 { c.yaw } else { d.y.atan2(d.x) + 0.35 };
        let to = Cam { yaw, pitch: (d.z.clamp(-1.0, 1.0).asin() * 0.85 + 0.25).clamp(-1.4, 1.4), fov: DEEP, ..c };
        let whole = to.fit(self.reach(), e.w, e.high, free, 1.12);
        let eye = whole.eye(e.w, e.high, Aabb3::EMPTY);
        let h = whole.h * 0.6;
        self.fly(Cam { h, t: p + (eye.y * (free[1] - free[3]) - eye.x * (free[0] - free[2])) * (h / e.high), ..whole });
    }

    // ---- hands and keys ----

    fn resize(&mut self, w: f64, h: f64, dpr: f64) {
        // more than two points for each of the screen cost much and show nothing
        let (first, dpr) = (self.size.0 < 1.0, dpr.clamp(0.5, 2.0));
        self.size = (w.max(1.0), h.max(1.0), dpr);
        self.scene.look = if js::dark() { Look::DARK } else { Look::LIGHT };
        js::canvas((w * dpr).round().max(1.0) as u32, (h * dpr).round().max(1.0) as u32);
        if first {
            let wide = w >= 720.0;
            if wide && !self.m.notes.is_empty() { self.open(Some(Tool::Notes)); }
            if w >= 1000.0 && self.m.stands.len() > 1 { self.parts = true; self.show_parts(); }
            let c = self.scene.cam.fit(self.reach(), w, h, self.free(), 1.12);
            self.scene.cam = c;
        }
        self.dirty = true;
        self.full = false;
        self.moved_at = -1e9;
    }
    fn again(&mut self) { let meshes: Vec<Arc<Mesh>> = { let mut v: Vec<Option<Arc<Mesh>>> = vec![None; self.m.forms.len()]; for (i, f) in self.forms.iter().enumerate() { v[*f as usize] = Some(self.scene.items[i].mesh.clone()); } v.into_iter().map(|m| m.unwrap_or_else(|| Arc::new(Mesh::empty()))).collect() }; self.gl = Gl::new(&meshes, &self.own, &self.forms, &self.table); self.cut_now(); self.dirty = true; self.full = false; }
    fn hand(&mut self, kind: u32, id: i32, x: f64, y: f64, buttons: u32, mods: u32, touch: bool, t: f64) {
        match kind {
            0 => {
                self.quiet();
                (self.fly, self.follows) = (None, false);
                self.hands.retain(|h| h.id != id);
                self.hands.push(Hand { id, at: (x, y), from: (x, y), button: if mods & 1 > 0 && buttons == 0 { 1 } else { buttons }, moved: false, when: t });
                if self.hands.len() > 1 { self.pull = None; for h in &mut self.hands { h.moved = true; } return; }
                let e = self.eye();
                let hit = self.scene.touch(&e, x, y);
                self.pivot = hit.map_or_else(|| { let b = self.reach(); if b.is_empty() { self.scene.cam.t } else { b.center() } }, |h| h.p);
                if self.tool == Some(Tool::Move) && buttons == 0 && self.apart == 0.0 && let Some(h) = hit && let Some(c) = self.m.stands[h.item].comp.and_then(|c| self.comps.get(c as usize)).copied() && self.loose(c) { self.stop(); self.pull = Some(Drag::new(c, h.p)); }
            }
            1 => {
                let Some(k) = self.hands.iter().position(|h| h.id == id) else { if !touch { self.hover(x, y); } return };
                if self.hands.len() == 2 {
                    let (m, d) = (middle(&self.hands), apart(&self.hands));
                    self.hands[k].at = (x, y);
                    let (n, q) = (middle(&self.hands), apart(&self.hands));
                    let e = self.eye();
                    self.scene.cam.pan(n.0 - m.0, n.1 - m.1, &e);
                    let e = self.eye();
                    self.scene.cam.zoom(d / q, n.0, n.1, &e);
                    self.keep_near();
                    self.busy();
                    return;
                }
                let h = &mut self.hands[k];
                if !h.moved && (x - h.from.0).hypot(y - h.from.1) < if touch { 9.0 } else { 4.0 } { return; }
                h.moved = true;
                let (dx, dy, b) = (x - h.at.0, y - h.at.1, h.button);
                h.at = (x, y);
                if self.hands.len() > 2 { return; }
                if let (Some(d), Some(a)) = (&mut self.pull, &mut self.asm) {
                    let r = self.scene.cam.eye(self.size.0, self.size.1, Aabb3::EMPTY).ray(x, y);
                    let s = d.step(a, Target::Line { from: r.o, along: r.d });
                    if s.moved > 1e-9 { self.tell_joints(None); self.joints_moved(); }
                    return;
                }
                if b == 0 { self.scene.cam.orbit(dx, dy, self.pivot); } else { let e = self.eye(); self.scene.cam.pan(dx, dy, &e); }
                self.busy();
            }
            2 | 3 => {
                let Some(k) = self.hands.iter().position(|h| h.id == id) else { return };
                let h = self.hands.remove(k);
                self.pull = None;
                if kind == 2 && !h.moved && h.button == 0 && t - h.when < 700.0 { self.tap(x, y, touch, t); }
                self.stirred = true;
            }
            _ => if self.hands.is_empty() && self.hot.is_some() { self.hot = None; self.hover_dirty(); },
        }
    }
    /// A part that joints let move at all: something holds it, and it does not stand on the ground.
    fn loose(&self, c: CompId) -> bool { self.asm.as_ref().is_some_and(|a| { let mut at = Some(c); while let Some(q) = at.and_then(|q| a.component(q)) { if q.ground { return false; } if a.joints_of(q.id).any(|j| j.on) { return true; } at = q.holder; } false }) }
    fn hover(&mut self, x: f64, y: f64) {
        if self.slow { return; }
        let new = match self.tool { Some(Tool::Measure) => self.pick(x, y, false), _ => self.scene.touch(&self.eye(), x, y).map(|h| Pick { part: h.item, face: None, edge: None, at: h.p }) };
        let same = match (&new, &self.hot) { (Some(a), Some(b)) => (a.part, a.face, a.edge) == (b.part, b.face, b.edge), (None, None) => true, _ => false };
        if !same { self.hot = new; self.dirty = true; }
    }
    fn tap(&mut self, x: f64, y: f64, touch: bool, t: f64) {
        let twice = t - self.tapped < 350.0;
        self.tapped = t;
        if self.tool == Some(Tool::Measure) { return self.measure(x, y, touch); }
        let hit = self.scene.touch(&self.eye(), x, y).map(|h| h.item);
        // twice on a part goes to it, twice beside everything shows all of it
        if twice { self.tapped = -1e9; let b = hit.map_or_else(|| self.reach(), |i| self.bounds[i]); if let Some(i) = hit { self.select(Some(i)); } return self.fit(b, None, self.scene.cam.fov); }
        self.select(if hit == self.sel { None } else { hit });
    }
    /// The middle of the view stays near to the design, so that nobody gets lost.
    fn keep_near(&mut self) {
        let b = self.reach();
        if b.is_empty() { return; }
        let r = b.size().norm().max(1.0);
        let c = &mut self.scene.cam;
        c.h = c.h.clamp(r * 0.002, r * 6.0);
        let (lo, hi) = (b.min - Vec3::new(r, r, r), b.max + Vec3::new(r, r, r));
        c.t = Vec3::new(c.t.x.clamp(lo.x, hi.x), c.t.y.clamp(lo.y, hi.y), c.t.z.clamp(lo.z, hi.z));
    }
    fn wheel(&mut self, x: f64, y: f64, by: f64, pinch: bool) { self.quiet(); (self.fly, self.follows) = (None, false); let e = self.eye(); self.scene.cam.zoom((by.clamp(-240.0, 240.0) * if pinch { 0.01 } else { 0.0016 }).exp(), x, y, &e); self.keep_near(); self.busy(); }
    fn key(&mut self, k: &str, stage: bool, slider: bool) -> bool {
        let turn = |a: &mut Self, x: f64, y: f64| { a.fly = None; let b = a.reach(); let c = if b.is_empty() { a.scene.cam.t } else { b.center() }; a.scene.cam.orbit(x, y, c); a.busy(); true };
        if stage && !slider { match k { "ArrowLeft" => return turn(self, 40.0, 0.0), "ArrowRight" => return turn(self, -40.0, 0.0), "ArrowUp" => return turn(self, 0.0, 40.0), "ArrowDown" => return turn(self, 0.0, -40.0), _ => {} } }
        match k {
            "+" | "=" | "-" => { let (w, h, _) = self.size; self.wheel(w / 2.0, h / 2.0, if k == "-" { 120.0 } else { -120.0 }, false); }
            "f" | "F" => self.fit(self.reach(), None, self.scene.cam.fov),
            "h" | "H" if self.sel.is_some() && self.m.stands.len() > 1 => self.act(code(does::HIDE, 0), 0.0),
            "Escape" => if !self.picks.is_empty() { self.measure_again(); } else if self.sel.is_some() { self.select(None); } else if self.chosen_note.is_some() { if let Some(i) = self.chosen_note { self.note(i); } } else if self.tool.is_some() { self.open(None); } else { return false; },
            _ => return false,
        }
        true
    }

    // ---- time ----

    fn frame(&mut self, t: f64) {
        let dt = (t - self.now).clamp(0.0, 100.0);
        self.now = t;
        if let Some((a, b, from)) = self.fly {
            let k = ((t - from) / 420.0).clamp(0.0, 1.0);
            self.scene.cam = if k >= 1.0 { b } else { a.toward(&b, k) };
            if k >= 1.0 { self.fly = None; }
            self.busy();
        }
        let mut end = false;
        let mut pulled = None;
        match &mut self.flow {
            Some(Flow::Joints { t, at, again, .. }) => { *at += dt / 1000.0; let all = t.seconds(); if *at >= all { if *again && all > 0.0 { *at %= all; } else { *at = all; end = true; } } if let Some(a) = &mut self.asm { t.show(a, *at); } }
            Some(Flow::Apart { to }) => { let step = dt / 1400.0; let v = if *to > self.apart { (self.apart + step).min(*to) } else { (self.apart - step).max(*to) }; end = v == *to; pulled = Some(v); }
            None => {}
        }
        if let Some(v) = pulled { self.pull_to(v); js::span(js::find("far"), 0.0, 1.0, 0.001, v); } else if self.flow.is_some() { self.tell_joints(None); self.joints_moved(); }
        if end { self.stop(); }
        let busy = self.fly.is_some() || self.flow.is_some();
        if std::mem::take(&mut self.stirred) { self.moved_at = t; }
        let calm = t - self.moved_at > 140.0;
        let held = self.hands.iter().any(|h| h.moved);
        if self.dirty && (!calm || busy) {
            // how long the last one took decides how much trouble the next one takes
            // (a second without one is a pause, unless the next one was wanted all the time: then this computer is that slow)
            if self.moving { let took = t - self.drawn_at; if took < 1000.0 || !self.full { let took = took.min(1000.0); self.pace += (took - self.pace) * 0.25; self.adapt(); } }
            self.moving = true;
            self.draw(LEVELS[self.level.max(self.floor)], false);
            self.full = self.level.max(self.floor) == 0;
        } else if calm && (self.dirty || !self.full) && !(held && self.slow && !self.dirty && self.full) {
            self.moving = false;
            self.draw(LEVELS[0], true);
            self.full = true;
        }
        if busy || self.dirty || !self.full { js::next(); }
    }
    fn adapt(&mut self) {
        if self.pace > 45.0 && self.level + 1 < LEVELS.len() { if self.good > 0 { self.floor = self.floor.max((self.level + 1).min(2)); } self.level += if self.pace > 110.0 { 2 } else { 1 }; self.level = self.level.min(LEVELS.len() - 1); self.pace = 30.0; self.good = 0; }
        else if self.pace < 20.0 && self.level > self.floor { self.good += 1; if self.good > 40 { self.level -= 1; self.good = 1; } }
    }
    fn draw(&mut self, fine: Fine, rest: bool) {
        self.dirty = false;
        self.drawn_at = self.now;
        let (w, h, dpr) = self.size;
        if w < 2.0 || h < 2.0 { return; }
        let e = self.eye();
        let measuring = self.tool == Some(Tool::Measure);
        let things: Vec<gl::Thing> = self.scene.items.iter().enumerate().map(|(i, o)| gl::Thing {
            form: self.m.stands[i].form, place: o.place, look: self.m.stands[i].look, glass: self.m.looks[self.m.stands[i].look as usize].clear, seen: o.visible,
            mark: if self.sel == Some(i) { 0.62 } else if !measuring && (self.hot.is_some_and(|h| h.part == i) || self.over == Some(i)) && self.hands.is_empty() { 0.2 } else { 0.0 },
        }).collect();
        let (mut faces, mut edges) = (vec![], vec![]);
        for p in self.picks.iter().chain(self.hot.iter().filter(|_| measuring)) {
            if let Some(f) = p.face { faces.push((p.part, self.faces[self.m.stands[p.part].form as usize][f])); }
            if let Some(k) = p.edge { edges.push((p.part, k)); }
        }
        let size = ((w * dpr).round() as u32, (h * dpr).round() as u32);
        let dark = self.scene.look.dark > 0.5;
        self.gl.draw(&things, &e, size, fine, &self.scene.look, self.scene.cut, &Marks { color: if dark { [0.42, 0.62, 1.0] } else { [0.17, 0.40, 0.90] }, faces: &faces, edges: &edges, bounds: &self.bounds }, dpr);
        // notes and what was measured lie over the picture
        for i in 0..self.flags.len() {
            let n = &self.m.notes[i];
            let s = n.stand as usize;
            let p = self.scene.items[s].place.point(n.at);
            let (x, y, z) = e.project(p);
            let gone = self.hidden[s] || z <= 0.0 || self.scene.cut.is_some_and(|c| p.dot(c.n) > c.d + 1e-3);
            let far = if rest { !gone && !self.scene.clear(&e, p) } else { self.flags[i].far };
            let f = &mut self.flags[i];
            f.far = far;
            js::show(f.all, !gone);
            js::put(f.all, x, y);
            js::say(f.all, "class", match (self.chosen_note == Some(i), far) { (true, _) if x > w * 0.55 => "flag open left", (true, _) => "flag open", (_, true) => "flag far", _ => "flag" });
        }
        let on = self.read.is_some_and(|(a, b)| a.dist(b) > 1e-6);
        js::say(js::find("lines"), "class", if on { "on" } else { "" });
        if let Some((a, b)) = self.read.filter(|_| on) {
            let (a, b) = (e.project(a), e.project(b));
            let rule = js::find("rule");
            for (k, v) in [("x1", a.0), ("y1", a.1), ("x2", b.0), ("y2", b.1)] { js::say(rule, k, &format!("{v:.1}")); }
            for (id, p) in [("from", a), ("till", b)] { let d = js::find(id); js::say(d, "cx", &format!("{:.1}", p.0)); js::say(d, "cy", &format!("{:.1}", p.1)); }
            js::show(js::find("size"), true);
            js::put(js::find("size"), (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        }
    }
}
/// From the best picture down to the one that is drawn quickest, for while it moves.
const LEVELS: [Fine; 5] = [
    Fine { scale: 1.0, smooth: true, corners: true, lines: true, rough: 0.0 },
    Fine { scale: 1.0, smooth: true, corners: false, lines: true, rough: 0.8 },
    Fine { scale: 0.75, smooth: true, corners: false, lines: true, rough: 1.2 },
    Fine { scale: 0.6, smooth: false, corners: false, lines: true, rough: 2.0 },
    Fine { scale: 0.45, smooth: false, corners: false, lines: false, rough: 3.0 },
];
