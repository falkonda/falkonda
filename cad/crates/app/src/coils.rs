//! What is only drawn on the part: a thread as a fine line along the crest, on the wall of the bore or around the shaft, and the
//! lines of a sketch that was projected onto it.
use crate::work::Work;
use app_doc::steps::Does;
use app_engine::Is;
use app_engine::Trail;
use app_engine::thread::Winding;
use app_stage::{EdgeLine, Item, Mesh};
use std::sync::Arc;

#[derive(PartialEq)]
enum Of { Thread(Winding), Trail(u32, Arc<Vec<Trail>>) }
/// The line of one thread, or the projected lines of one step. It is made once and stays while that is the same.
pub struct Coil { of: Of, pub mesh: Arc<Mesh> }
impl Coil {
    /// Whether it is a thread of this body.
    pub fn is_on(&self, b: app_doc::Body) -> bool { matches!(&self.of, Of::Thread(w) if w.body == b) }
    /// The step whose projected lines these are.
    pub fn trail(&self) -> Option<u32> { if let Of::Trail(id, _) = self.of { Some(id) } else { None } }
}

/// The threads of a part that nothing was cut for, each only once.
pub fn threads_of(part: &app_doc::Part, b: &app_engine::Built) -> Vec<Winding> {
    let mut out: Vec<Winding> = vec![];
    for d in b.steps.iter().filter(|d| d.is == Is::Fine) {
        let real = matches!(part.step(d.id).map(|s| &s.does), Some(Does::Thread(q)) if q.real);
        for w in &d.did.threads {
            // a later step about the same bore says how it really is
            out.retain(|o| (o.o - w.o).cross(w.d).norm() > 1e-6 || o.d.cross(w.d).norm() > 1e-6 || (o.face - w.face).abs() > 1e-6 || ((o.o - w.o).dot(w.d)).abs() > o.len + w.len);
            if !real { out.push(*w); }
        }
    }
    out
}

impl Work {
    /// The threads that nothing was cut for, each only once.
    pub fn drawn_threads(&self) -> Vec<Winding> {
        self.built.as_ref().filter(|_| !self.pale).map_or(vec![], |b| threads_of(&self.part, b))
    }
    /// Puts their lines behind everything else on the stage.
    pub fn wind(&mut self) {
        let mut old = std::mem::take(&mut self.coils);
        let trails = self.built.iter().filter(|_| !self.pale).flat_map(|b| b.trails.iter().map(|(id, l)| (Of::Trail(*id, l.clone()), !matches!(self.part.step(*id).map(|s| &s.does), Some(Does::Curve(_) | Does::Meet(_) | Does::Bridge(_))) || self.shows_curve(*id)))).collect::<Vec<_>>();
        let threads = self.drawn_threads().into_iter().map(|w| { let on = !self.part.look(w.body).hide; (Of::Thread(w), on) }).collect::<Vec<_>>();
        for (of, on) in threads.into_iter().chain(trails) {
            let i = old.iter().position(|c| c.of == of);
            let line = |pts: Vec<_>| EdgeLine { pts, sharp: true, faces: [0, 0] };
            let c = i.map_or_else(|| {
                let l = match &of { Of::Thread(w) => vec![line(w.line(w.face * if w.hollow { 0.998 } else { 1.002 }, 30))], Of::Trail(id, l) => { let does = self.part.step(*id).map(|s| &s.does); l.iter().map(|l| line(does.map_or_else(|| l.1.clone(), |d| crate::curve::drawn(d, &l.1)))).collect() } };
                Coil { of, mesh: Arc::new(Mesh::new(vec![], vec![], 0, l)) }
            }, |i| old.swap_remove(i));
            let mut i = Item::new(c.mesh.clone());
            (i.ghost, i.shadow, i.visible) = (true, false, on);
            let trail = c.trail().is_some();
            if trail { i.width = 2.0; }
            i.edge_alpha = match (self.sketch.is_some(), trail) { (true, _) => 0.25, (_, false) => 0.55, _ => 1.0 };
            self.scene.items.push(i);
            self.coils.push(c);
        }
    }
}
