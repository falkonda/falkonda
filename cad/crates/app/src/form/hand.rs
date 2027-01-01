//! What the pointer does on a form: pointing, picking, and pulling at the handles or at what is picked.
use super::{Session, What, tools};
use crate::app::App;
use crate::work::Work;
use app_stage::Eye;
use app_ui::el::{Drag, Mods};
use app_ui::geom::{Pt, pt};
use kern_form::Cage;
use kern_form::cage::{Way, edge};
use kern_math::Vec3;
use std::collections::BTreeSet;

/// What can be pulled at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip { /** Freely, across the view. */ Free, /** Along one of the three ways. */ Along(usize), /** Around one of them. */ Turn(usize), /** Longer or shorter along one of them. */ Size(usize) }

#[derive(Default)]
pub enum Hand {
    #[default]
    Free,
    /// Pressed, but not moved yet.
    Press { grip: Grip },
    Pull(Box<Pull>),
    /// A frame that picks everything in it.
    Window { a: Pt, b: Pt, old: Vec<What> },
}
/// What is moved, and everything as it was when the hand took it.
pub struct Pull {
    grip: Grip, was: Cage, points: Vec<u32>,
    /// The middle of what is moved on the surface, that of its points, and the three ways, all in the plane of the form.
    at: Vec3, pivot: Vec3, axes: [Vec3; 3],
    from: Pt,
    /// The points have to go farther than the surface: how much of a way arrives there, along the normal of the mirror and else.
    share: [f64; 2],
    /// New faces were pulled out for this.
    out: bool,
    /// What the hand has come to: a way, degrees, or a factor.
    pub v: f64, by: Vec3, moved: bool,
}

/// How long the handles are, in pixels.
const TIP: f64 = 84.0;
const BOX: f64 = 58.0;
const BOW: f64 = 40.0;
const NEAR: f32 = 9.0;

/// The handles as they stand on the screen right now.
pub struct Handles { pub at: Vec3, pub mid: Pt, /** Start, box and tip of each way. */ pub ways: [Option<[Pt; 3]>; 3], pub bows: [Vec<Pt>; 3] }
pub fn handles(w: &Work, s: &Session) -> Option<Handles> {
    if s.cage.faces.is_empty() { return None; }
    let (at, axes) = match &s.hand { Hand::Pull(p) => (p.at + if matches!(p.grip, Grip::Turn(_) | Grip::Size(_)) { Vec3::ZERO } else { p.by }, p.axes), _ => (s.middle()?, s.axes()) };
    let at3 = s.frame.to_world(at);
    let mm = w.eye().pixel(at3);
    if !(mm > 0.0) { return None; }
    let mid = w.seen_at(at3);
    let see = |v: Vec3| w.seen_at(s.frame.to_world(at + v * mm));
    let ways = axes.map(|d| { let tip = see(d * TIP); ((tip - mid).len() > 20.0).then(|| [see(d * 14.0), see(d * BOX), tip]) });
    // a single point has nothing to turn
    let big = s.points().len() > 1;
    let bows = [0, 1, 2].map(|i| {
        let (x, y) = (axes[(i + 1) % 3], axes[(i + 2) % 3]);
        let p: Vec<Pt> = if big { (0..=12).map(|k| { let a = (12.0 + 66.0 * k as f64 / 12.0).to_radians(); see((x * a.cos() + y * a.sin()) * BOW) }).collect() } else { vec![] };
        // seen from its edge it is only a line
        let wide = p.iter().map(|q| { let d = p[12] - p[0]; ((*q - p[0]).dot(d.side()) / d.len().max(1.0)).abs() }).fold(0.0, f32::max);
        if wide > 1.5 { p } else { vec![] }
    });
    Some(Handles { at: at3, mid, ways, bows })
}
fn off(p: Pt, a: Pt, b: Pt) -> f32 { let d = b - a; let t = ((p - a).dot(d) / d.dot(d).max(1e-6)).clamp(0.0, 1.0); (p - (a + d * t)).len() }
fn grip_at(h: &Handles, p: Pt, big: bool) -> Option<Grip> {
    let mut l: Vec<(f32, Grip)> = vec![((p - h.mid).len() - 1.0, Grip::Free)];
    for i in 0..3 {
        if let Some([a, b, c]) = h.ways[i] { l.push((off(p, a, c), Grip::Along(i))); if big { l.push(((p - b).len() - 5.0, Grip::Size(i))); } }
        for k in h.bows[i].windows(2) { l.push((off(p, k[0], k[1]) + 0.5, Grip::Turn(i))); }
    }
    l.into_iter().filter(|x| x.0 < NEAR).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}
/// Where the ray through a pixel comes closest to a line.
fn along(eye: &Eye, p: (f64, f64), at: Vec3, d: Vec3) -> f64 {
    let r = eye.ray(p.0, p.1);
    let (u, v) = (r.d, d);
    let w = r.o - at;
    let (a, b, c) = (u.dot(u), u.dot(v), v.dot(v));
    let k = a * c - b * b;
    if k.abs() < 1e-12 { 0.0 } else { (a * v.dot(w) - b * u.dot(w)) / k }
}
fn on_plane(eye: &Eye, p: (f64, f64), at: Vec3, n: Vec3) -> Option<Vec3> { let r = eye.ray(p.0, p.1); let k = r.d.dot(n); (k.abs() > 1e-9).then(|| r.o + r.d * ((at - r.o).dot(n) / k)) }
/// Steps that the hand can still aim at.
fn round_to(v: f64, mm: f64) -> f64 { let s = [0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0].into_iter().find(|s| *s >= mm * 1.5).unwrap_or(10.0); (v / s).round() * s }

impl Session {
    pub fn holding(&self) -> bool { !matches!(self.hand, Hand::Free) }
    pub fn pulling(&self) -> Option<(&Pull, Grip)> { if let Hand::Pull(p) = &self.hand { Some((p, p.grip)) } else { None } }
    /// What lies under the pointer: a point first, then an edge, then a face.
    pub fn hit(&self, w: &Work, p: Pt) -> Option<What> {
        let k = w.clay_at()?;
        let (eye, (x, y)) = (w.eye(), w.local(p));
        let mut dots: Vec<(f32, u32)> = (0..self.cage.points.len() as u32).map(|i| ((w.seen_at(self.frame.to_world(self.spot(i))) - p).len(), i)).filter(|d| d.0 < NEAR).collect();
        dots.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(d) = dots.into_iter().find(|d| w.scene.clear(&eye, self.frame.to_world(self.spot(d.1)))) { return Some(What::Point(d.1)); }
        if let Some(e) = w.scene.edge(&eye, x, y, 7.0, false).filter(|e| e.item == k) { return self.seen.edges.get(e.edge).map(|e| What::Edge(e.0)); }
        w.scene.face(&eye, x, y).filter(|f| f.item == k).map(|f| What::Face(f.face))
    }
    /// How much of a way that the points go arrives in the middle of what is picked.
    fn share(&self, corners: &[u32], points: &[u32]) -> [f64; 2] {
        let long = self.whole().norm().max(1.0) * 1e-3;
        let n = self.cage.mirror.map(|m| m.normal);
        let one = |d: Vec3| { let mut c = self.cage.clone(); if c.shift(points, self.reach, &|p| p + d * long).is_err() { return 1.0; } (self.mid_of(corners, &c.points) - self.mid_of(corners, &self.cage.points)).dot(d) / long };
        match n { None => [one(Vec3::Z); 2], Some(n) => [one(n), n.any_perp().map_or(1.0, one)] }
    }
    /// The way the points have to go for the surface to go this one.
    fn needs(&self, by: Vec3, share: [f64; 2]) -> Vec3 {
        let k = |s: f64| if s.abs() < 0.03 { 0.0 } else { 1.0 / s };
        match self.cage.mirror { None => by * k(share[0]), Some(m) => { let a = m.normal * by.dot(m.normal); a * k(share[0]) + (by - a) * k(share[1]) } }
    }
}

impl App {
    // ---- picking ----
    pub fn form_pick(&mut self, w: Option<What>, add: bool) {
        let Some(s) = self.shaping_mut() else { return };
        match w { None => if !add { s.sel.clear(); }, Some(w) if add => if let Some(i) = s.sel.iter().position(|x| *x == w) { s.sel.remove(i); } else { s.sel.push(w); }, Some(w) => s.sel = vec![w] }
        (s.last, s.grip) = (None, None);
        // a new piece keeps its numbers until something else is picked
        if w.is_some() { s.begin = None; }
        self.stop_typing();
        self.form_paint();
    }
    pub fn form_pick_all(&mut self) { if let Some(s) = self.shaping_mut() { s.sel = (0..s.cage.faces.len() as u32).map(What::Face).collect(); s.last = None; } self.form_paint(); }
    /// Everything of the same kind that touches what is picked.
    pub fn form_pick_more(&mut self) {
        if let Some(s) = self.shaping_mut() {
            let on: BTreeSet<u32> = s.points().into_iter().collect();
            let mut new: BTreeSet<What> = s.sel.iter().copied().collect();
            if !s.faces().is_empty() { new.extend(s.cage.faces.iter().enumerate().filter(|f| f.1.iter().any(|p| on.contains(p))).map(|f| What::Face(f.0 as u32))); }
            let e = s.cage.edges();
            if !s.edges().is_empty() { new.extend(e.iter().filter(|e| on.contains(&e.0) || on.contains(&e.1)).map(|e| What::Edge(*e))); }
            if !s.dots().is_empty() { for e in &e { if on.contains(&e.0) || on.contains(&e.1) { new.extend([What::Point(e.0), What::Point(e.1)]); } } }
            s.sel = new.into_iter().collect();
        }
        self.form_paint();
    }
    pub fn form_hover(&mut self, p: Pt) -> bool {
        let Some(w) = self.work() else { return false };
        let Some(s) = &w.form else { return false };
        if w.flight.is_some() || s.holding() { return true; }
        let grip = handles(w, s).and_then(|h| grip_at(&h, p, s.points().len() > 1));
        let hot = if grip.is_some() { None } else { s.hit(w, p) };
        let other = hot != s.hot || grip != s.grip;
        if let Some(s) = self.shaping_mut() { (s.hot, s.grip, s.mouse) = (hot, grip, Some(p)); }
        if other { self.form_paint(); }
        other
    }
    pub fn form_leave_stage(&mut self) { if let Some(s) = self.shaping_mut() && !s.holding() { (s.hot, s.grip, s.mouse) = (None, None, None); self.form_paint(); } }

    /// True if the form wants the press for itself: at a handle, at what is picked, and with Shift for a frame.
    pub fn form_down(&mut self, d: &Drag) -> bool {
        self.form_hover(d.at);
        let Some(s) = self.shaping_mut() else { return false };
        if d.double { return false; }
        if let Some(grip) = s.grip.or_else(|| s.hot.filter(|h| s.is(h) && !d.mods.shift && !d.mods.ctrl).map(|_| Grip::Free)) { s.hand = Hand::Press { grip }; return true; }
        if d.mods.shift && s.hot.is_none() { s.hand = Hand::Window { a: d.at, b: d.at, old: s.sel.clone() }; return true; }
        false
    }
    pub fn form_drag(&mut self, d: &Drag) {
        if !d.moved { return; }
        let Some(w) = self.work() else { return };
        let Some(s) = &w.form else { return };
        match &s.hand {
            Hand::Press { grip } => { let g = *grip; self.form_take(g, d); self.form_pull(d); }
            Hand::Pull(_) => self.form_pull(d),
            Hand::Window { a, old, .. } => {
                let (a, b) = (*a, d.at);
                let (lo, hi) = (pt(a.x.min(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.max(b.y)));
                let inside = |p: Vec3| { let q = w.seen_at(s.frame.to_world(p)); q.x >= lo.x && q.x <= hi.x && q.y >= lo.y && q.y <= hi.y };
                let on: Vec<bool> = (0..s.cage.points.len() as u32).map(|i| inside(s.spot(i))).collect();
                // faces that are all inside; where there is none, edges or points of the kind that is picked already
                let mut l = old.clone();
                let has = |w: &What| old.iter().any(|o| std::mem::discriminant(o) == std::mem::discriminant(w));
                let mut put = |w: What| if !l.contains(&w) { l.push(w); };
                if has(&What::Point(0)) { (0..on.len() as u32).filter(|i| on[*i as usize]).for_each(|i| put(What::Point(i))); }
                else if has(&What::Edge((0, 0))) { s.edge_list().filter(|(e, ..)| on[e.0 as usize] && on[e.1 as usize]).for_each(|(e, ..)| put(What::Edge(*e))); }
                else { s.cage.faces.iter().enumerate().filter(|(_, f)| f.iter().all(|p| on[*p as usize])).for_each(|(i, _)| put(What::Face(i as u32))); }
                if let Some(s) = self.shaping_mut() { s.sel = l; if let Hand::Window { b: to, .. } = &mut s.hand { *to = b; } }
                self.form_paint();
            }
            Hand::Free => {}
        }
    }
    /// The hand closes: from here on everything is counted from how it was.
    fn form_take(&mut self, grip: Grip, d: &Drag) {
        let Some(s) = self.shaping_mut() else { return };
        s.begin = None;
        s.last = None;
        let was = s.cage.clone();
        let (at, axes) = (s.middle().unwrap_or(Vec3::ZERO), s.axes());
        let mut out = false;
        if d.mods.alt {
            // new faces come first, with next to no height, and are then moved like any others
            let mut c = s.cage.clone();
            let look = s.look().unwrap_or(Vec3::Z) * (s.whole().norm() * 1e-3).max(1e-3);
            let (f, e) = (s.faces(), s.edges());
            let new = if !f.is_empty() { c.pull(&f, Way::By(look)).map(|l| l.into_iter().map(|f| What::Face(f as u32)).collect::<Vec<_>>()) } else if !e.is_empty() && e.iter().all(|e| s.rim(e)) { c.pull_edges(&e, Way::By(look)).map(|l| l.into_iter().map(|e| What::Edge(edge(e.0, e.1))).collect()) } else { Ok(vec![]) };
            if let Ok(new) = new && !new.is_empty() { let new = tools::own_side(&was, &s.sel, &c, new); s.cage = c; s.learn(); s.sel = new; out = true; }
        }
        let (points, corners) = (s.points(), s.corners(&s.sel));
        let (pivot, share) = (s.cage.middle(&points), s.share(&corners, &points));
        // with new faces the way is counted from the old ones, but the points are moved from where they are
        let was = if out { was } else { s.cage.clone() };
        let base = s.cage.clone();
        s.hand = Hand::Pull(Box::new(Pull { grip, was, points, at, pivot, axes, from: d.from, share, out, v: 0.0, by: Vec3::ZERO, moved: false }));
        s.base = Some(base);
        s.hot = None;
    }
    fn form_pull(&mut self, d: &Drag) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let eye = w.eye();
        let (a, b) = match &w.form { Some(Session { hand: Hand::Pull(p), .. }) => (w.local(p.from), w.local(d.at)), _ => return };
        let Some(s) = &mut w.form else { return };
        let Hand::Pull(p) = &s.hand else { return };
        let at = s.frame.to_world(p.at);
        let mm = eye.pixel(at);
        let fine = |v: f64| if d.mods.ctrl { v } else { round_to(v, mm) };
        let (axes, points, pivot) = (p.axes, p.points.clone(), p.pivot);
        let Some(mut c) = s.base.clone() else { return };
        let mut v;
        let mut by = Vec3::ZERO;
        let r = match p.grip {
            Grip::Along(i) => { let z = s.frame.dir_to_world(axes[i]); v = fine(along(&eye, b, at, z) - along(&eye, a, at, z)); by = axes[i] * v; let go = s.needs(by, p.share); c.shift(&points, s.reach, &|q| q + go) }
            Grip::Free => {
                let (Some(x), Some(y)) = (on_plane(&eye, a, at, eye.z), on_plane(&eye, b, at, eye.z)) else { return };
                by = s.frame.dir_to_local(y - x);
                if !d.mods.ctrl { by = Vec3::new(fine(by.x), fine(by.y), fine(by.z)); }
                v = by.norm();
                let go = s.needs(by, p.share);
                c.shift(&points, s.reach, &|q| q + go)
            }
            Grip::Turn(i) => {
                let z = s.frame.dir_to_world(axes[i]);
                v = if z.dot(eye.z).abs() > 0.2 && let (Some(x), Some(y)) = (on_plane(&eye, a, at, z), on_plane(&eye, b, at, z)) { let (x, y) = (x - at, y - at); x.cross(y).dot(z).atan2(x.dot(y)).to_degrees() }
                    else { let up = eye.z.cross(z); let up = pt(up.dot(eye.x) as f32, -up.dot(eye.y) as f32).unit(); (d.at - p.from).dot(up) as f64 * 0.6 };
                v = if d.mods.ctrl { v.round() } else { (v / 5.0).round() * 5.0 };
                match kern_math::Transform::rotation(pivot, axes[i], v.to_radians()) { Some(m) => c.shift(&points, s.reach, &|q| m.point(q)), None => return }
            }
            Grip::Size(i) => {
                let z = s.frame.dir_to_world(axes[i]);
                let from = along(&eye, a, at, z);
                let k = along(&eye, b, at, z) / if from.abs() < mm { mm * BOX } else { from };
                v = if d.mods.ctrl { k } else { (k * 20.0).round() / 20.0 }.clamp(-20.0, 20.0);
                // with Shift all ways alike
                let all = d.mods.shift;
                c.shift(&points, s.reach, &|q| { let r = q - pivot; if all { pivot + r * v } else { q + axes[i] * (r.dot(axes[i]) * (v - 1.0)) } })
            }
        };
        if r.is_err() { return; }
        if let Hand::Pull(p) = &mut s.hand { (p.v, p.by, p.moved) = (v, by, true); }
        s.follow(c);
        w.put_clay(t, false);
        self.dirty = true;
    }
    pub fn form_up(&mut self, d: &Drag) {
        self.dirty = true;
        let Some(s) = self.shaping_mut() else { return };
        s.base = None;
        match std::mem::take(&mut s.hand) {
            Hand::Pull(p) => {
                let c = s.cage.clone();
                if !p.moved || c == p.was { s.cage = p.was; s.learn(); let t = self.t; if let Some(w) = self.work_mut() { w.put_clay(t, true); } return; }
                // the document is told once, when the hand opens; the picture may be cut finer now
                self.form_commit(c, true);
            }
            Hand::Press { .. } | Hand::Free => self.form_click(d.at, d.mods),
            Hand::Window { a, b, .. } => { if (b - a).len() < 3.0 { self.form_click(d.at, d.mods); } }
        }
        self.form_hover(d.at);
    }
    /// The press was taken away: nothing of it counts.
    pub fn form_stop(&mut self) {
        let t = self.t;
        let Some(s) = self.shaping_mut() else { return };
        s.base = None;
        match std::mem::take(&mut s.hand) {
            Hand::Pull(p) => { s.cage = p.was; s.learn(); if p.out { s.sel.clear(); } if let Some(w) = self.work_mut() { w.put_clay(t, true); } }
            Hand::Window { old, .. } => { s.sel = old; self.form_paint(); }
            _ => {}
        }
        self.dirty = true;
    }
    /// Before the form is left: what the hand still holds is kept as it is.
    pub fn form_put_down(&mut self) {
        let Some(s) = self.shaping_mut() else { return };
        s.base = None;
        if let Hand::Pull(p) = std::mem::take(&mut s.hand) && p.moved { let c = s.cage.clone(); self.form_commit(c, true); }
    }
    pub fn form_click(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(s) = &w.form else { return };
        let what = s.hit(w, p);
        self.form_pick(what, m.shift || m.ctrl);
    }
    /// An edge with all that go on from it, or everything that hangs together with a face.
    pub fn form_double(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(s) = &w.form else { return };
        let more: Vec<What> = match s.hit(w, p) {
            Some(What::Edge(e)) => s.cage.run(e).unwrap_or_default().into_iter().map(|e| What::Edge(edge(e.0, e.1))).collect(),
            Some(What::Face(f)) => { let all: Vec<usize> = (0..s.cage.faces.len()).collect(); s.cage.parts(&all).unwrap_or_default().into_iter().find(|q| q.contains(&(f as usize))).unwrap_or_default().into_iter().map(|f| What::Face(f as u32)).collect() }
            _ => return,
        };
        if let Some(s) = self.shaping_mut() { if !(m.shift || m.ctrl) { s.sel.clear(); } for w in more { if !s.sel.contains(&w) { s.sel.push(w); } } }
        self.form_paint();
    }
    /// A number of the place or the size of what is picked.
    pub fn form_place(&mut self, k: &str, v: f64) {
        let Some(s) = self.shaping_mut() else { return };
        let Some(mid) = s.middle() else { return };
        let (points, corners) = (s.points(), s.corners(&s.sel));
        let axis = |c: u8| match c { b'x' => (Vec3::X, 0), b'y' => (Vec3::Y, 1), _ => (Vec3::Z, 2) };
        let mut c = s.cage.clone();
        let b = k.as_bytes();
        let ok = if b.get(5) == Some(&b'd') {
            let (d, i) = axis(b[6]);
            let now = [s.size().x, s.size().y, s.size().z][i];
            if now < 1e-6 || v < 1e-6 { return; }
            let f = v / now;
            let pivot = c.middle(&points);
            c.shift(&points, 0.0, &|q| q + d * ((q - pivot).dot(d) * (f - 1.0)))
        } else {
            let (d, _) = axis(b[5]);
            let go = s.needs(d * (v - mid.dot(d)), s.share(&corners, &points));
            c.shift(&points, s.reach, &|q| q + go)
        };
        if ok.is_ok() { s.last = None; self.form_commit(c, false); }
    }
    pub fn form_ring(&mut self, p: Pt) {
        let Some(w) = self.work() else { return };
        let Some(s) = &w.form else { return };
        if let Some(h) = s.hit(w, p) && !s.is(&h) { self.form_pick(Some(h), false); }
    }
    pub fn form_can(&self, id: &str) -> bool { self.shaping().is_some_and(|s| tools::waits(id, s).is_none()) }
}
