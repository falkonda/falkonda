//! What can be done to a form, and what each tool needs before it can.
use ecad_say::{Said, say, word};
use super::{Begin, Last, Session, Start, What};
use crate::app::App;
use crate::kit::{act, divider, entry};
use crate::num::{Info, N};
use crate::table::Tool;
use app_doc::steps::Kind;
use app_ui::el::{Side, To, key};
use kern_form::Cage;
use kern_form::cage::{Done, Edge, Mouth, Trouble, Way, edge};
use kern_math::Vec3;
use std::collections::BTreeSet;
use std::sync::Arc;

const fn t(id: &'static str, icon: &'static str, name: Said, key: &'static str, group: Said, say: Said, also: Said) -> Tool { Tool { id, icon, name, key, group, say, also } }

/// In the order of the work: put something there, pull and divide it, join and close it, give it its edges, keep both sides alike.
pub const FORM: &[Tool] = &[
    t("add", "plus", say!("Add shape"), "", say!("Begin"), say!("A box, a sphere, a cylinder, a torus, a flat piece or the outline of a sketch, as one more piece of clay"), say!("create form, primitive, quadball, insert body, face, plane")),
    t("extrude", "formpull", say!("Extrude"), "E", say!("Pull and divide"), say!("Pulls new faces out of the picked ones. Alt and a handle does the same by hand."), say!("extrude region, pull, alt drag, extend, thicken")),
    t("inset", "forminset", say!("Inset"), "I", say!("Pull and divide"), say!("A smaller face inside each picked one, for a rim, a button or an eye"), say!("inset faces, offset face, insert, border")),
    t("loop", "formloop", say!("Loop"), "L", say!("Pull and divide"), say!("A new row of edges all around, so that there is more to pull on"), say!("insert edge loop, edge loop, loop cut, insert edge, split ring, support loop")),
    t("finer", "formfiner", say!("Subdivide"), "", say!("Pull and divide"), say!("Every face becomes four smaller ones. The shape stays the same."), say!("refine, subdivide, more faces, uniform, split faces, density")),
    t("bridge", "formbridge", say!("Bridge"), "B", say!("Join and close"), say!("A tube between two picked places, through the form or between two pieces"), say!("tunnel, connect, handle, hole through, join")),
    t("fill", "patch", say!("Fill hole"), "F", say!("Join and close"), say!("Closes an opening. With nothing picked: all of them."), say!("cap, close, patch, make watertight")),
    t("weld", "formweld", say!("Weld"), "W", say!("Join and close"), say!("Makes one point of the picked ones. With nothing picked: joins points that lie on each other."), say!("merge, weld vertices, merge edge, collapse, stitch, unweld")),
    t("delete", "trash", say!("Delete"), "Del", say!("Join and close"), say!("Faces leave an opening, edges and points melt into their neighbours"), say!("remove, dissolve, erase")),
    t("crease", "formcrease", say!("Sharpen"), "C", say!("Edges and smoothness"), say!("Makes the picked edges as sharp as wanted, from soft to hard. Again makes them soft."), say!("crease, uncrease, hard edge, corner, bevel edge, semi-sharp")),
    t("smooth", "formsmooth", say!("Smooth"), "", say!("Edges and smoothness"), say!("Lets dents and bumps relax around what is picked, or everywhere"), say!("relax, even out, fair, make uniform, interpolate")),
    t("flatten", "formflat", say!("Flatten"), "", say!("Edges and smoothness"), say!("Puts all picked points into one plane"), say!("planar, align, make flat, level")),
    t("symmetry", "mirror", say!("Symmetry"), "Y", say!("Both sides alike"), say!("What is done on one side happens on the other. It holds until it is switched off."), say!("mirror, symmetric, mirror internal, left and right")),
];
pub const GROUPS: &[Said] = &[say!("Begin"), say!("Pull and divide"), say!("Join and close"), say!("Edges and smoothness"), say!("Both sides alike")];

/// What a tool waits for right now.
pub fn waits(id: &str, s: &Session) -> Option<&'static str> {
    let (f, e, p) = (s.faces().len(), s.edges(), s.dots().len());
    let any = f + e.len() + p > 0;
    match id {
        _ if id != "add" && s.cage.faces.is_empty() => Some(word!("Add a shape first")),
        "extrude" if f == 0 && !(!e.is_empty() && e.iter().all(|e| s.rim(e))) => Some(word!("Pick a face first, or edges at an opening")),
        "inset" if f == 0 => Some(word!("Pick a face first")),
        "loop" if e.is_empty() => Some(word!("Pick an edge first. The new edges cross it")),
        "bridge" if f + e.len() < 2 => Some(word!("Pick two places first: faces, or an edge of each opening. Shift adds the second")),
        "fill" | "weld" if id == "fill" && s.closed() => Some(word!("There is no opening")),
        "weld" if any && s.points().len() < 2 => Some(word!("Pick two points or more")),
        "delete" if !any => Some(word!("Pick something first")),
        "crease" if e.is_empty() && f == 0 => Some(word!("Pick edges first")),
        "flatten" if s.points().len() < 4 => Some(word!("Pick a face or four points first")),
        _ => None,
    }
}

/// The edges that are meant: those picked, or those around the picked faces.
pub fn edges_meant(s: &Session) -> Vec<Edge> {
    let mut l = s.edges();
    if l.is_empty() {
        let mut once = BTreeSet::new();
        for f in s.faces() { let c = &s.cage.faces[f]; for i in 0..c.len() { let e = edge(c[i], c[(i + 1) % c.len()]); if !once.remove(&e) { once.insert(e); } } }
        l = once.into_iter().collect();
    }
    l
}
/// How sharp the picked edges are on average.
pub fn sharpness(s: &Session) -> f64 { let l = edges_meant(s); l.iter().map(|e| s.cage.sharp.get(e).copied().unwrap_or(0.0)).sum::<f64>() / l.len().max(1) as f64 }

/// The usual length for a pull: about as far as the faces are wide.
fn some_way(s: &Session, k: f64) -> f64 {
    let p = &s.cage.points;
    let l: Vec<f64> = s.faces().iter().flat_map(|f| { let c = &s.cage.faces[*f]; (0..c.len()).map(move |i| (c[i], c[(i + 1) % c.len()])) }).chain(s.edges()).map(|e| p[e.0 as usize].dist(p[e.1 as usize])).collect();
    let l = l.iter().sum::<f64>() / l.len().max(1) as f64 * k;
    let step = [0.1, 0.5, 1.0, 5.0, 10.0].into_iter().rev().find(|s| l >= *s * 2.0).unwrap_or(0.01);
    ((l / step).round() * step).max(0.01)
}

fn which(l: &[What]) -> (Vec<usize>, Vec<Edge>, Vec<u32>) {
    let (mut f, mut e, mut p) = (vec![], vec![], vec![]);
    for w in l { match w { What::Face(i) => f.push(*i as usize), What::Edge(i) => e.push(*i), What::Point(i) => p.push(*i) } }
    (f, e, p)
}
/// With symmetry a tool gives both sides. Whoever worked on one of them goes on with that one.
pub(super) fn own_side(was: &Cage, on: &[What], now: &Cage, sel: Vec<What>) -> Vec<What> {
    let Some(m) = now.mirror else { return sel };
    let far = |c: &Cage, w: &What| (match w { What::Face(f) => c.center(*f as usize), What::Edge(e) => (c.points[e.0 as usize] + c.points[e.1 as usize]) * 0.5, What::Point(p) => c.points[*p as usize] } - m.at).dot(m.normal);
    let l: Vec<f64> = on.iter().map(|w| far(was, w)).collect();
    let side = if l.iter().all(|x| *x > 1e-6) { 1.0 } else if l.iter().all(|x| *x < -1e-6) { -1.0 } else { return sel };
    sel.into_iter().filter(|w| far(now, w) * side > -1e-6).collect()
}
fn faces(l: Vec<usize>) -> Vec<What> { l.into_iter().map(|f| What::Face(f as u32)).collect() }
fn no<T>(why: &str, hint: &str) -> Done<T> { Err(Trouble { why: why.into(), hint: hint.into() }) }

/// Does one of the tools that have a number. Gives what is picked after it.
fn again(id: &str, c: &mut Cage, on: &[What], points: &[u32], v: f64) -> Done<Vec<What>> {
    let (f, e, _) = which(on);
    Ok(match id {
        "extrude" if f.is_empty() => c.pull_edges(&e, Way::Out(v))?.into_iter().map(What::Edge).collect(),
        "extrude" => faces(c.pull(&f, Way::Out(v))?),
        "inset" => faces(c.inset(&f, v)?),
        "loop" => {
            let mut out: BTreeSet<Edge> = BTreeSet::new();
            // an edge that an earlier loop has crossed is not there any more
            for e in &e { if c.edges().binary_search(e).is_ok() { out.extend(c.cut_loop(*e, v / 100.0)?.into_iter().map(|e| edge(e.0, e.1))); } }
            let all: BTreeSet<Edge> = c.edges().into_iter().collect();
            out.into_iter().filter(|e| all.contains(e)).map(What::Edge).collect()
        }
        "bridge" => {
            let [a, b] = mouths(c, &f, &e)?;
            c.bridge(&a, &b, v.round().max(0.0) as usize)?;
            vec![]
        }
        "smooth" => { let all: Vec<u32> = if points.is_empty() { (0..c.points.len() as u32).collect() } else { points.to_vec() }; let mut left = v / 100.0; while left > 1e-9 { c.relax(&all, left.min(0.5))?; left -= 0.5; } on.to_vec() }
        _ => return no(word!("This tool has no number"), ""),
    })
}
fn mouths(c: &Cage, f: &[usize], e: &[Edge]) -> Done<[Mouth; 2]> {
    let mut l: Vec<Mouth> = if f.is_empty() { vec![] } else { c.parts(f)?.into_iter().map(Mouth::Faces).collect() };
    // several edges of one opening are one place
    let open = if e.is_empty() { vec![] } else { c.openings()? };
    let mut had = BTreeSet::new();
    for e in e {
        let Some(k) = open.iter().position(|r| (0..r.len()).any(|i| edge(r[i], r[(i + 1) % r.len()]) == *e)) else { return no(word!("One of these edges does not lie at an opening"), word!("Pick faces instead, or delete a face to open the form there")) };
        if had.insert(k) { l.push(Mouth::Rim(*e)); }
    }
    let n = l.len();
    <[Mouth; 2]>::try_from(l).or_else(|_| if n < 2 { no(word!("The picked faces hang together, so they are one place"), word!("Pick a second place somewhere else with Shift")) } else { no(word!("A bridge has two ends, and more places are picked"), word!("Pick only two")) })
}
/// The number of a tool: name, kind, sign, least and most.
fn number_of(id: &str) -> Option<(&'static str, Kind, f64, f64)> {
    Some(match id { "extrude" => (word!("How far"), Kind::Length, -10000.0, 10000.0), "inset" => (word!("How far inside"), Kind::Length, 0.001, 10000.0), "loop" => (word!("Where on the edge"), Kind::Percent, 1.0, 99.0), "bridge" => (word!("Loops in between"), Kind::Count, 0.0, 40.0), "smooth" => (word!("How much"), Kind::Percent, 1.0, 1000.0), _ => return None })
}
pub fn number_name(id: &str) -> &'static str { number_of(id).map_or("", |n| n.0) }

/// Whether two sides are alike already.
fn alike(c: &Cage, at: Vec3, n: Vec3) -> bool { let mut q = c.clone(); q.mirror = None; let k = q.faces.len(); q.symmetric(at, n).is_ok() && q.faces.len() == k && q.points.len() == c.points.len() }
pub const SIDES: [(Vec3, &str, &str); 3] = [(Vec3::X, word!("Left and right"), "X"), (Vec3::Y, word!("Front and back"), "Y"), (Vec3::Z, word!("Top and bottom"), "Z")];

impl App {
    fn form_sorry(&mut self, t: &Trouble) {
        let up = |s: &str| { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) };
        let (why, hint) = (up(t.why.trim_end_matches('.')), up(t.hint.trim_end_matches('.')));
        self.tell(&if hint.is_empty() { why } else { format!("{why}. {hint}.") }, None);
    }
    pub fn form_do(&mut self, id: &'static str) {
        let Some(s) = self.shaping_mut() else { return };
        if let Some(w) = waits(id, s) { self.tell(w, None); return; }
        s.begin = None;
        let on = s.sel.clone();
        let mut c = s.cage.clone();
        let (f, e, p) = which(&on);
        let points = s.points();
        let r: Done<Option<Vec<What>>> = match id {
            "add" => { self.form_add_menu(key(("form", "add"))); return; }
            "symmetry" => { if c.mirror.is_some() { self.form_mirror(None); } else { let k = self.form_best_side(); self.form_mirror(Some(k)); } return; }
            "extrude" | "inset" | "loop" | "bridge" | "smooth" => {
                let v = match id { "extrude" => some_way(s, 0.5), "inset" => some_way(s, 0.25), "loop" => 50.0, "bridge" => 1.0, _ => 50.0 };
                self.form_again(Last { id, v, was: Arc::new(c), on }, points, v, true);
                return;
            }
            "finer" => c.finer().map(|()| Some(vec![])),
            "fill" => {
                let mut at = e.iter().copied().filter(|e| s.rim(e)).collect::<Vec<_>>();
                if at.is_empty() { at = c.openings().unwrap_or_default().iter().filter(|r| r.len() > 2).map(|r| edge(r[0], r[1])).collect(); }
                // an opening that was closed together with its mirror image is not open any more
                let r = at.iter().try_for_each(|e| if c.net()?.edge(e.0, e.1).is_some_and(|i| c.net().is_ok_and(|n| n.beside[i as usize][1] != u32::MAX)) { Ok(()) } else { c.fill(*e) });
                r.map(|()| Some(vec![]))
            }
            "weld" if points.is_empty() => match c.weld_close(1e-3 * s.whole().norm().max(1.0)) { Ok(0) => { self.tell(say!("No points lie on each other"), None); return; } Ok(_) => Ok(Some(vec![])), Err(e) => Err(e) },
            "weld" => c.weld(&points, false).map(|()| Some(vec![])),
            "delete" => (|| { if !f.is_empty() { c.delete_faces(&f)?; } else if !e.is_empty() { c.delete_edges(&e)?; } else { c.delete_points(&p)?; } Ok(Some(vec![])) })(),
            "crease" => { let k = if sharpness(s) > 0.5 { 0.0 } else { 1.0 }; c.sharpen(&edges_meant(s), k).map(|()| None) }
            "flatten" => c.flatten(&points, None).map(|()| None),
            _ => return,
        };
        match r { Err(t) => self.form_sorry(&t), Ok(sel) => { self.form_commit(c, true); if let Some(s) = self.shaping_mut() { s.last = None; if let Some(l) = sel { s.sel = l; } } self.form_paint(); } }
    }
    /// Does a tool again with another number, from what was there before it.
    fn form_again(&mut self, l: Last, points: Vec<u32>, v: f64, done: bool) {
        let mut c = (*l.was).clone();
        match again(l.id, &mut c, &l.on, &points, v) {
            Err(t) => self.form_sorry(&t),
            Ok(sel) => {
                let sel = own_side(&l.was, &l.on, &c, sel);
                self.form_commit(c, done);
                if let Some(s) = self.shaping_mut() { s.sel = sel; s.hot = None; s.last = Some(Last { v, ..l }); }
                self.form_paint();
            }
        }
    }
    pub fn form_paint(&mut self) { let t = self.t; if let Some(w) = self.work_mut() { w.paint_clay(t, true); } self.dirty = true; }

    // ---- symmetry ----
    /// The side to begin with: the one where both halves are alike already, first left and right.
    fn form_best_side(&self) -> usize { let Some(s) = self.shaping() else { return 0 }; let at = self.form_centre(); (0..3).find(|i| alike(&s.cage, at, SIDES[*i].0)).unwrap_or(0) }
    /// Through the origin where the form lies around it, else through its own middle.
    fn form_centre(&self) -> Vec3 {
        let Some(s) = self.shaping() else { return Vec3::ZERO };
        let b = kern_math::Aabb3::from_points(s.cage.points.iter().copied());
        if b.is_empty() { return Vec3::ZERO; }
        let (c, z) = (b.center(), b.size());
        let near = |c: f64, z: f64| if c.abs() < 0.12 * z { 0.0 } else { c };
        Vec3::new(near(c.x, z.x), near(c.y, z.y), near(c.z, z.z))
    }
    pub fn form_mirror(&mut self, side: Option<usize>) {
        let at = self.form_centre();
        let Some(s) = self.shaping_mut() else { return };
        let mut c = s.cage.clone();
        c.mirror = None;
        s.begin = None;
        s.last = None;
        let had = c.faces.clone();
        if let Some(k) = side && let Err(t) = c.symmetric(at, SIDES[k].0) { self.form_sorry(&t); return; }
        let other = c.faces != had;
        self.form_commit(c, true);
        if other { if let Some(s) = self.shaping_mut() { s.sel.clear(); } self.tell(say!("One side is now the mirror image of the other"), Self::undo_act()); }
        self.form_paint();
    }

    // ---- more pieces ----
    pub fn form_add_menu(&mut self, k: u64) {
        let mut l: Vec<_> = [(Start::Box, "block", say!("Box")), (Start::Ball, "ball", say!("Sphere")), (Start::Tube, "cylinder", say!("Cylinder")), (Start::Ring, "ring", say!("Torus")), (Start::Flat, "sheet", say!("Flat piece"))].into_iter().map(|(w, i, n)| entry(Some(i), n, act(move |a| a.form_begin(w)))).collect();
        let drawn: Vec<(u32, String)> = self.work().map_or(vec![], |w| w.free_sketches(true).into_iter().filter_map(|id| Some((id, w.part.step(id)?.name.clone()))).collect());
        if !drawn.is_empty() { l.push(divider()); }
        l.extend(drawn.into_iter().map(|(id, n)| entry(Some("sketch"), say!("Outline of {n}"), act(move |a| a.form_begin(Start::Sketch(id))))));
        self.open_menu(To::Key(k), Side::Below, l);
    }
    /// Puts a start there: in place of one that was not touched yet, or beside what there is.
    pub fn form_begin(&mut self, what: Start) {
        let Some(s) = self.shaping() else { return };
        let b = match &s.begin {
            Some(b) => Begin { what, stand: b.stand, ..Begin::new(what, b.at, b.rest.clone()) },
            None if s.cage.faces.is_empty() => Begin::new(what, Vec3::ZERO, None),
            None => { let z = kern_math::Aabb3::from_points(s.cage.points.iter().copied()); let mut b = Begin::new(what, Vec3::ZERO, Some(Arc::new(s.cage.clone()))); if !matches!(what, Start::Sketch(_)) { b.at = Vec3::new((z.max.x + b.size[0] * 0.8).round(), z.center().y.round(), z.center().z.round()); } b }
        };
        self.form_start_as(b, true);
    }
    pub fn form_start_as(&mut self, b: Begin, done: bool) {
        let Some(w) = self.work() else { return };
        let Some(s) = &w.form else { return };
        match b.cage(w, &s.frame) {
            Err(t) => self.form_sorry(&t),
            Ok(c) => {
                let from = b.rest.as_ref().map_or(0, |r| r.faces.len());
                let new = (from..c.faces.len()).map(|f| What::Face(f as u32)).collect();
                self.form_commit(c, done);
                if let Some(s) = self.shaping_mut() { s.last = None; s.sel = if b.rest.is_some() { new } else { vec![] }; s.begin = Some(b); }
                self.form_paint();
                if done { let (now, ms) = (self.clock, self.flight()); if let Some(w) = self.work_mut() { let c = w.flight_end(); let to = w.best(c.yaw, c.pitch, c.fov); w.fly(to, now, ms); } }
            }
        }
    }

    // ---- numbers ----
    pub fn form_info(&self, k: &str) -> Option<Info> {
        let s = self.shaping()?;
        let i = |name: &'static str, kind, value: f64, min, max| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: Said::known(name) });
        let mid = || s.middle();
        match k {
            "form x" => i("X", Kind::Length, mid()?.x, -1e5, 1e5), "form y" => i("Y", Kind::Length, mid()?.y, -1e5, 1e5), "form z" => i("Z", Kind::Length, mid()?.z, -1e5, 1e5),
            "form dx" => i(word!("Width"), Kind::Length, s.size().x, 0.0, 1e5), "form dy" => i(word!("Depth"), Kind::Length, s.size().y, 0.0, 1e5), "form dz" => i(word!("Height"), Kind::Length, s.size().z, 0.0, 1e5),
            "form sharp" => i(word!("Sharpness"), Kind::Percent, sharpness(s) * 100.0, 0.0, 100.0),
            "form reach" => i(word!("Takes along"), Kind::Length, s.reach, 0.0, 1e4),
            "form last" => { let l = s.last.as_ref()?; let (n, kind, a, b) = number_of(l.id)?; i(n, kind, l.v, a, b) }
            "form a" | "form b" | "form c" => { let b = s.begin.as_ref()?; let j = (k.as_bytes()[5] - b'a') as usize; i(SIZES[kind_no(b.what)][j], Kind::Length, b.size[j], if matches!(b.what, Start::Sketch(_)) { -1e4 } else { 0.01 }, 1e4) }
            "form n" | "form m" | "form k" => { let b = s.begin.as_ref()?; let j = match k { "form n" => 0, "form m" => 1, _ => 2 }; let least = match (b.what, j) { (Start::Tube, 0) => 4.0, (Start::Ring, _) | (Start::Sketch(_), _) => 4.0, _ => 1.0 }; i(COUNTS[kind_no(b.what)][j], Kind::Count, b.n[j] as f64, least, 40.0) }
            _ => None,
        }
    }
    pub fn form_number(&mut self, k: &str, v: f64) {
        let Some(s) = self.shaping_mut() else { return };
        match k {
            "form reach" => { s.reach = v; self.dirty = true; }
            "form sharp" => { let mut c = s.cage.clone(); if c.sharpen(&edges_meant(s), v / 100.0).is_ok() { s.last = None; self.form_commit(c, false); self.form_paint(); } }
            "form last" => { if let Some(l) = s.last.clone() { let p = if l.id == "smooth" { s.points() } else { vec![] }; self.form_again(l, p, v, false); } }
            "form a" | "form b" | "form c" => if let Some(mut b) = s.begin.clone() { b.size[(k.as_bytes()[5] - b'a') as usize] = v; if b.what == Start::Ball && !self.mods.alt { b.size = [v; 3]; } self.form_start_as(b, false); },
            "form n" | "form m" | "form k" => if let Some(mut b) = s.begin.clone() { b.n[match k { "form n" => 0, "form m" => 1, _ => 2 }] = v.round().max(1.0) as usize; self.form_start_as(b, false); },
            _ => self.form_place(k, v),
        }
    }
    /// A digit for the number that is meant: that of the tool used last, how sharp the edges are, or nothing.
    pub fn form_type(&mut self, k: &str) -> bool {
        let Some(s) = self.shaping() else { return false };
        let n = if s.last.is_some() { "form last" } else if s.begin.is_some() { "form a" } else if !s.edges().is_empty() { "form sharp" } else { return false };
        let n = N::Own(n);
        let p = crate::num::place("form", &n);
        self.type_into(n, p, Some(k.into()));
        true
    }
}
pub fn kind_no(w: Start) -> usize { match w { Start::Box => 0, Start::Ball => 1, Start::Tube => 2, Start::Ring => 3, Start::Flat => 4, Start::Sketch(_) => 5 } }
/// What the sizes of each start are called, and its numbers of faces.
pub const SIZES: [[&str; 3]; 6] = [[word!("Width"), word!("Depth"), word!("Height")], [word!("Diameter"), "", ""], [word!("Diameter"), word!("Height"), ""], [word!("Diameter"), word!("Thickness"), ""], [word!("Width"), word!("Depth"), ""], [word!("Height"), "", ""]];
pub const COUNTS: [[&str; 3]; 6] = [[word!("Faces across"), word!("Faces deep"), word!("Faces high")], [word!("Faces per side"), "", ""], [word!("Faces around"), word!("Faces along"), ""], [word!("Faces around"), word!("Faces in the tube"), ""], [word!("Faces across"), word!("Faces deep"), ""], [word!("Points around"), "", ""]];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn every_tool_has_all_it_needs() {
        let icons = app_ui::scene::Icons::parse(include_str!("../../assets/icons.txt")).unwrap();
        let (mut ids, mut keys) = (HashSet::new(), HashSet::new());
        for t in FORM {
            assert!(ids.insert(t.id) && (t.key.is_empty() || keys.insert(t.key)), "{} is there twice", t.id);
            assert!(icons.has(t.icon), "no icon {}", t.icon);
            assert!(GROUPS.contains(&t.group) && !t.also.is_empty() && !t.say.is_empty(), "{} is not told", t.id);
        }
        // tools of one group stand together, in the order of the groups
        let row: Vec<usize> = FORM.iter().map(|t| GROUPS.iter().position(|g| *g == t.group).unwrap()).collect();
        assert!(row.is_sorted() && GROUPS.iter().all(|g| FORM.iter().any(|t| t.group == *g)));
    }
}
