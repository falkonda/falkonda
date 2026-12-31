//! "Watch it being built". The engine keeps the shapes as they were after every step, so a film of the part needs nothing
//! but pictures of them. They are made beside the window, one after the other, and the film waits where one is not ready.
use crate::app::App;
use crate::theme::T;
use crate::work::Work;
use app_doc::steps::Does;
use app_engine::{Fine, Is, Seen, Solid, fine_for};
use app_stage::{Cut, Item, Mesh};
use kern_math::Vec3;
use std::sync::Arc;

/// How a step comes into being.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// The lines of a drawing run in.
    Draw,
    /// Something grows out of a plane, or sinks into it: a point of the plane and its direction.
    Pull(Vec3, Vec3),
    /// One shape fades into the other.
    Fade,
}
/// What moves while a step is shown, once its pictures are there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// The new shape shows up to a plane that runs along `n` from `a` to `b`, over the old one.
    Grow { n: Vec3, a: f64, b: f64 },
    /// The old shape shows up to such a plane, in the new one.
    Sink { n: Vec3, a: f64, b: f64 },
    In, Out, Still,
}

struct Take { step: u32, weight: f64, how: How, lines: Vec<Vec<Vec3>>, solids: Vec<Solid>, seen: Option<Vec<Arc<Seen>>> }

pub struct Film {
    no: u64,
    takes: Vec<Take>,
    /// How far it has come, and how long it is, counted in weights; all of it takes `ms`.
    x: f64, long: f64, ms: f64,
    on: Option<usize>, moves: Move,
    /// What the stage goes back to.
    yaw: f64, cut: Option<Cut>,
    t: T, calm: bool,
}

/// Starts fast and comes to rest.
fn ease(x: f64) -> f64 { 1.0 - (1.0 - x).powi(3) }
/// Starts and ends at rest.
fn swing(x: f64) -> f64 { if x < 0.5 { 4.0 * x.powi(3) } else { 1.0 - (2.0 - 2.0 * x).powi(3) / 2.0 } }

/// What a closed mesh holds. Only good for asking which of two shapes is larger.
fn volume(m: &Mesh) -> f64 {
    let p = |i: u32| { let v = &m.v[i as usize]; Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64) };
    m.tri.iter().map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>() / 6.0
}
/// How far the faces made by a step reach along a direction.
fn reach(l: &[(&Solid, &Seen)], step: u32, n: Vec3) -> Option<(f64, f64)> {
    let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
    for (s, seen) in l {
        for v in &seen.mesh.v {
            if s.faces.get(v[6].to_bits() as usize).is_none_or(|f| f.step != step) { continue; }
            let d = n.dot(Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64));
            (a, b) = (a.min(d), b.max(d));
        }
    }
    (b - a > 1e-6).then_some((a, b))
}

impl Film {
    /// None if there is nothing to see: no step made a shape.
    fn new(w: &Work, no: u64, ms: f64, t: T, calm: bool) -> Option<Self> {
        let b = w.built.as_ref()?;
        let mut takes: Vec<Take> = vec![];
        let mut was: Vec<Solid> = vec![];
        for (s, d) in w.part.steps.iter().take(w.part.now).zip(&b.steps) {
            if s.off || s.id != d.id || !matches!(d.is, Is::Fine) { continue; }
            if let Does::Sketch(_) = &s.does {
                let Some(f) = b.flats.get(&s.id) else { continue };
                let lines = f.plan.lines.iter().map(|(_, p)| p.trace(0.0, 1.0).into_iter().map(|q| f.frame.to_world(Vec3::new(q.x, q.y, 0.0))).collect()).collect();
                takes.push(Take { step: s.id, weight: 0.55, how: How::Draw, lines, solids: was.clone(), seen: None });
                continue;
            }
            if let Some(l) = b.trails.get(&s.id) { takes.push(Take { step: s.id, weight: 0.55, how: How::Draw, lines: l.iter().map(|l| crate::curve::drawn(&s.does, &l.1)).collect(), solids: was.clone(), seen: None }); continue; }
            // planes and the like leave every shape as it is
            if d.bodies.len() == was.len() && d.bodies.iter().zip(&was).all(|(a, b)| a.key == b.key) { continue; }
            let frame = match &s.does {
                Does::Extrude(app_doc::steps::Extrude { of, .. }) | Does::Project(app_doc::steps::Project { of, .. }) => b.flats.get(of).map(|f| f.frame), Does::Simple(e) => w.frame(&e.on), Does::Hole(h) => w.frame(&h.on),
                Does::Letters(l) => w.sheet_of(&l.on).and_then(|s| if let app_engine::sheet::Sheet::Flat(f) = s { Some(f) } else { None }), _ => None,
            };
            let weight = if was.is_empty() { 1.5 } else if matches!(s.does, Does::Round(_) | Does::Chamfer(_) | Does::Letters(_)) { 0.6 } else { 1.0 };
            was = d.bodies.clone();
            takes.push(Take { step: s.id, weight, how: frame.map_or(How::Fade, |f| How::Pull(f.origin(), f.z())), lines: vec![], solids: was.clone(), seen: None });
        }
        if was.is_empty() { return None; }
        // the last picture is there already: it is what stands on the stage
        if let Some(l) = takes.last_mut() && l.solids.len() == w.shown.len() && l.solids.iter().zip(&w.shown).all(|(a, b)| a.key == b.solid.key) { l.seen = Some(w.shown.iter().map(|s| s.seen.clone()).collect()); }
        let long = takes.iter().map(|t| t.weight).sum();
        Some(Self { no, takes, x: 0.0, long, ms, on: None, moves: Move::Still, yaw: w.scene.cam.yaw, cut: w.scene.cut, t, calm })
    }

    /// The step that comes into being right now.
    pub fn step(&self) -> Option<u32> { self.takes.get(self.on.unwrap_or(0)).map(|t| t.step) }
    /// The lines of the drawing that is being made, as far as they are.
    pub fn lines(&self) -> Vec<Vec<Vec3>> {
        let Some((take, k)) = self.on.map(|i| (&self.takes[i], self.part_of(i))) else { return vec![] };
        if take.how != How::Draw { return vec![]; }
        let k = if self.calm { 1.0 } else { ease(k) };
        take.lines.iter().map(|l| {
            let far = (l.len() - 1) as f64 * k;
            let n = far as usize;
            let mut o = l[..=n.min(l.len() - 1)].to_vec();
            if n + 1 < l.len() { o.push(l[n].lerp(l[n + 1], far - n as f64)); }
            o
        }).collect()
    }
    fn begins(&self, i: usize) -> f64 { self.takes[..i].iter().map(|t| t.weight).sum() }
    fn part_of(&self, i: usize) -> f64 { ((self.x - self.begins(i)) / self.takes[i].weight).clamp(0.0, 1.0) }

    /// Puts the shapes of a take on the stage, and finds out what moves in it.
    fn enter(&mut self, i: usize, w: &mut Work) {
        self.on = Some(i);
        let t = &self.takes[i];
        let none = (vec![], vec![]);
        let of = |t: &Take| (t.solids.clone(), t.seen.clone().unwrap_or_default());
        let (was, now) = (if i == 0 { none } else { of(&self.takes[i - 1]) }, of(t));
        let item = |s: &Solid, seen: &Arc<Seen>, tint: bool| {
            let mut e = Item::new(seen.mesh.clone());
            crate::work::put_on(&mut e, &w.part, s);
            e.visible = !w.part.look(s.id).hide;
            e.ghost = true;
            if tint {
                let c = self.t.blue.0;
                let own = |f: u32| s.faces.get(f as usize).is_some_and(|f| f.step == t.step);
                e.faces.set((0..seen.mesh.faces).filter(|f| own(*f as u32)).map(|f| (f, [c[0], c[1], c[2], 0.30])), true);
                e.edges.set(seen.mesh.edges.iter().enumerate().filter(|(_, l)| l.sharp && l.faces.iter().any(|f| own(*f))).map(|(j, _)| (j, [c[0], c[1], c[2], 0.7])), true);
            }
            e
        };
        w.scene.items.clear();
        w.scene.cut = None;
        self.moves = Move::Still;
        let all = |l: &(Vec<Solid>, Vec<Arc<Seen>>), tint: bool| l.0.iter().zip(&l.1).map(|(s, q)| item(s, q, tint)).collect::<Vec<_>>();
        let (old, mut new) = (all(&was, false), all(&now, t.how != How::Draw));
        if t.how != How::Draw && !self.calm {
            let size = |l: &(Vec<Solid>, Vec<Arc<Seen>>)| l.1.iter().map(|s| volume(&s.mesh)).sum::<f64>();
            let adds = size(&now) > size(&was);
            let pairs: Vec<(&Solid, &Seen)> = now.0.iter().zip(now.1.iter().map(|s| &**s)).collect();
            let run = if let How::Pull(o, n) = t.how {
                // from the end that is nearer to the plane it was drawn on
                reach(&pairs, t.step, n).map(|(a, b)| { let d = n.dot(o); if (d - a).abs() <= (b - d).abs() { (n, a, b) } else { (-n, -b, -a) } })
            } else { None };
            self.moves = match run {
                Some((n, a, b)) if adds => Move::Grow { n, a, b }, Some((n, a, b)) => Move::Sink { n, a, b },
                None => if adds { Move::In } else { Move::Out },
            };
        }
        // the shape that moves lies over the one that stays
        let grows = matches!(self.moves, Move::Grow { .. });
        for e in &mut new { e.cut = grows; }
        w.scene.items = if self.moves == Move::Still { new } else {
            let mut l = old;
            for e in &mut l { e.cut = !grows; e.shadow = grows; }
            l.extend(new);
            l
        };
        // where a shape is cut off for the moment, it looks like the shape itself
        let c = self.t.blue.0;
        let s = w.scene.items.first().map_or([0.8; 3], |i| i.surface.color);
        let cap = [0, 1, 2].map(|k| s[k] * 0.93 * 0.76 + c[k] * 0.24);
        (w.scene.look.cap, w.scene.look.cap_line) = (cap, cap);
        self.show(i, w);
    }
    /// One picture of a take.
    fn show(&self, i: usize, w: &mut Work) {
        let k = ease(self.part_of(i));
        let old = if i == 0 { 0 } else { self.takes[i - 1].solids.len() };
        match self.moves {
            Move::Grow { n, a, b } => w.scene.cut = Some(Cut { n, d: a + (b - a) * k + 1e-4 }),
            Move::Sink { n, a, b } => w.scene.cut = Some(Cut { n: -n, d: -(a + (b - a) * k) }),
            Move::In => for e in w.scene.items.iter_mut().skip(old) { (e.alpha, e.alpha_goal) = (k as f32, k as f32); },
            Move::Out => for e in w.scene.items.iter_mut().take(old) { (e.alpha, e.alpha_goal) = (1.0 - k as f32, 1.0 - k as f32); },
            Move::Still => {}
        }
        if !self.calm { w.scene.cam.yaw = self.yaw - 0.42 * (1.0 - swing(self.x / self.long)); }
        w.moved = true;
    }
    /// Goes on for `ms`. None when it is over, otherwise whether anything moved: while it waits for a picture, nothing does.
    fn go(&mut self, w: &mut Work, ms: f64) -> Option<bool> {
        let mut x = self.x + if self.on.is_some() { ms / self.ms * self.long } else { 0.0 };
        if x >= self.long { return None; }
        let mut i = (0..self.takes.len()).rev().find(|i| self.begins(*i) <= x).unwrap_or(0);
        // it never runs ahead of its pictures
        let ready = self.takes.iter().take_while(|t| t.seen.is_some()).count();
        if i >= ready {
            if ready == 0 { return Some(false); }
            i = ready - 1;
            x = x.min(self.begins(ready) - 1e-9);
        }
        if self.on == Some(i) && x == self.x && ms > 0.0 { return Some(false); }
        self.x = x;
        if self.on != Some(i) { self.enter(i, w); } else { self.show(i, w); }
        Some(true)
    }
}

impl Work {
    /// Lets the film go on. True if something moved.
    pub fn film_step(&mut self, ms: f64) -> bool {
        let Some(mut f) = self.film.take() else { return false };
        let (t, went) = (f.t, f.go(self, ms));
        self.film = Some(f);
        if went.is_none() { self.film_off(t); }
        went != Some(false)
    }
    /// Ends the film and puts the part back. True if there was one.
    pub fn film_off(&mut self, t: T) -> bool {
        let Some(f) = self.film.take() else { return false };
        self.scene.cut = f.cut;
        if !f.calm { self.scene.cam.yaw = f.yaw; }
        self.scene.items.clear();
        self.dress(t);
        self.paint(t, true);
        true
    }
    /// Whether there is anything to watch: a part that is built and stands still.
    pub fn can_play(&self) -> bool { self.have == self.no && !self.quick && !self.shown.is_empty() && !self.pale && self.tool.is_none() && self.sketch.is_none() }
}

impl App {
    /// Shows how the part came to be, step by step.
    pub fn play(&mut self, ms: f64) {
        // the press that ended a film does not begin the next one
        if self.film_end.is_some_and(|q| self.clock - q < 600.0) { return; }
        let (t, calm, no) = (self.t, self.calm(), self.clock.to_bits());
        let Some(w) = self.work_mut().filter(|w| w.can_play()) else { return };
        w.sel.clear();
        (w.hot, w.hot_step, w.hot_plane) = (None, None, None);
        w.scene.cam = w.flight_end();
        w.flight = None;
        w.paint(t, true);
        // nothing moves in the calm one, so there has to be time to look at each step
        let steps = w.part.now as f64;
        w.film = Film::new(w, no, if calm { (steps * 600.0).max(ms) } else { ms }, t, calm);
        self.film_pictures();
        self.dirty = true;
    }
    /// Ends a film that is running. True if there was one.
    pub fn film_off(&mut self) -> bool {
        let t = self.t;
        let was = self.work_mut().is_some_and(|w| w.film_off(t));
        if was { self.film_end = Some(self.clock); self.dirty = true; }
        was
    }
    /// Has the next picture made that is still missing.
    fn film_pictures(&mut self) {
        let Some((id, w)) = self.work().map(|w| (w.id, w)) else { return };
        let Some(f) = &w.film else { return };
        let Some(i) = f.takes.iter().position(|t| t.seen.is_none()) else { return };
        let (no, solids) = (f.no, f.takes[i].solids.clone());
        let full = fine_for(w.bounds().size().norm());
        // they pass in a moment, so they need not be fine
        let fine = Fine { chord: full.chord * 3.0, turn: 0.25, small: full.small * 3.0 };
        self.worker.later(move |e| {
            let seen = solids.iter().map(|s| e.seen(s, fine)).collect::<Result<Vec<_>, _>>();
            move |a: &mut App| {
                let Some(f) = a.works.iter_mut().find(|w| w.id == id).and_then(|w| w.film.as_mut()).filter(|f| f.no == no) else { return };
                let Ok(l) = seen else { a.film_off(); return };
                f.takes[i].seen = Some(l);
                if a.here == Some(id) { a.film_pictures(); }
            }
        });
    }
}
