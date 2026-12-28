//! Draws with the edges of the part. What is taken over follows when the part changes.
use super::flat::Flat;
use super::{Thing, Tone};
use crate::app::App;
use crate::kit::count;
use app_doc::app_sketch::{EntityId, Piece, Point2, PointId};
use app_doc::names::Edge;
use app_doc::steps::Pick;
use app_engine::ties::{on_paper, take};
use app_ui::geom::Pt;

/// An edge of the part as it lies on the paper.
#[derive(Clone, Debug)]
pub struct Seen { pub g: Piece, name: Edge, /** How far above the paper it lies. */ high: f64, /** The body, and its flat faces on both sides that lie like the paper. */ body: usize, faces: [Option<usize>; 2] }
#[derive(Default)]
pub struct Edges { pub all: Vec<Seen>, /** What a click would take. */ pub hot: Vec<usize> }

fn ends(g: &Piece) -> [Point2; 2] { [g.start(), g.end()] }

impl App {
    /// What is picked lets go of its edges: it stays where it is, and can be moved by hand again.
    pub fn untie(&mut self) {
        let Some(s) = self.session_mut() else { return };
        let ids: Vec<EntityId> = s.sel.iter().filter_map(Thing::ent).collect();
        let mut sk = s.base().clone();
        s.ties.retain(|t| !ids.iter().any(|e| e.number() == t.0));
        let points = |e: EntityId| -> Vec<PointId> { sk.entity(e).map_or_else(Vec::new, |w| w.points().collect()) };
        // a corner that another edge still holds stays with that one
        let held: Vec<PointId> = s.ties.iter().flat_map(|t| points(EntityId::new(t.0))).collect();
        let free: Vec<PointId> = ids.iter().flat_map(|e| points(*e)).filter(|p| !held.contains(p)).collect();
        for p in free { sk.set_fixed(p, false); }
        self.commit(sk, true);
        self.tell("It can be moved now, and the part leaves it where it is", App::undo_act());
    }
}

impl Edges {
    /// Everything that lies there before the open sketch.
    pub fn new(a: &App) -> Self {
        let mut all: Vec<Seen> = vec![];
        let (Some(w), Some(s)) = (a.work(), a.session()) else { return Self::default() };
        let Some(d) = w.built.as_ref().and_then(|b| b.step(s.step)) else { return Self::default() };
        for (b, q) in d.bodies.iter().enumerate() {
            let (Ok(edges), Ok(faces)) = (q.body.edges(), q.body.faces()) else { continue };
            let level = |i: usize| matches!(faces.get(i).map(|f| f.kind), Some(kern_script::kernel::FaceKind::Flat { normal }) if normal.cross(s.frame.z()).norm() < 1e-9).then_some(i);
            for (i, e) in edges.iter().enumerate() {
                let Ok(Some((g, high))) = on_paper(q, i, &s.frame) else { continue };
                let Some(Pick::Edge(name)) = app_engine::pick_edge(q, i) else { continue };
                all.push(Seen { g, name, high, body: b, faces: e.faces.map(level) });
            }
        }
        // of edges that lie on top of each other the one nearest to the paper counts
        all.sort_by(|a, b| a.high.abs().total_cmp(&b.high.abs()));
        let same = |a: &Piece, b: &Piece| { let ([p, q], [u, v]) = (ends(a), ends(b)); (p.dist(u) < 1e-6 && q.dist(v) < 1e-6 || p.dist(v) < 1e-6 && q.dist(u) < 1e-6) && a.at(0.5).0.dist(b.at(0.5).0) < 1e-6 };
        let mut own: Vec<Seen> = vec![];
        for e in all { if !own.iter().any(|o| same(&o.g, &e.g)) { own.push(e); } }
        Self { all: own, hot: vec![] }
    }

    /// The whole outline that an edge belongs to: everything that runs on from it around the same flat face.
    fn around(&self, i: usize) -> Vec<usize> {
        let e = &self.all[i];
        if matches!(e.g, Piece::Arc { full: true, .. }) { return vec![i]; }
        let Some(f) = e.faces.into_iter().flatten().next() else { return vec![i] };
        let of: Vec<usize> = (0..self.all.len()).filter(|k| self.all[*k].body == e.body && self.all[*k].faces.contains(&Some(f))).collect();
        let (mut out, mut at) = (vec![i], 0);
        while let Some(now) = out.get(at).copied() {
            for p in ends(&self.all[now].g) { for k in &of { if !out.contains(k) && ends(&self.all[*k].g).iter().any(|q| q.dist(p) < 1e-6) { out.push(*k); } } }
            at += 1;
        }
        out
    }

    pub fn moved(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let at = f.mm(p);
        let near = self.all.iter().enumerate().map(|(i, e)| (i, e.g.distance(at) / f.u)).filter(|q| q.1 < 10.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|q| q.0);
        self.hot = near.map_or_else(Vec::new, |i| if a.habits.whole { self.around(i) } else { vec![i] });
        let Some(w) = a.work() else { return };
        let say = near.and_then(|i| { let n = &self.all[i].name; [n.a.step, n.b.step].into_iter().max_by_key(|s| w.part.index(*s)).and_then(|s| w.part.step(s)) }).map_or(String::new(), |s| format!("Edge of {}", s.name));
        if let Some(s) = a.session_mut() { s.say(say, Tone::Plain); }
    }

    /// Takes over what is under the pointer.
    pub fn up(&mut self, a: &mut App) {
        if self.hot.is_empty() { return; }
        let Some(s) = a.session_mut() else { return };
        let (mut sk, mut ties, help, mut n) = (s.base().clone(), s.ties.clone(), s.help, 0);
        for i in &self.hot {
            let e = &self.all[*i];
            // a helper line can still become a real one
            if let Some(t) = ties.iter().find(|t| t.1 == e.name) && let Some(d) = sk.drawn(EntityId::new(t.0)).copied() { if d.help && !help { sk.set_help(d.id, false); n += 1; } continue; }
            match take(&mut sk, &e.g, help) { Ok(id) => { ties.push((id.number(), e.name)); n += 1; } Err(r) => { a.tell(&r.why, None); return; } }
        }
        if n == 0 { a.tell("This is in the sketch already", None); return; }
        s.ties = ties;
        a.commit(sk, true);
        a.tell(&if n == 1 { "Taken over. It follows the part.".to_string() } else { format!("{} taken over. They follow the part.", count(n, "edge", "edges")) }, App::undo_act());
    }
}
