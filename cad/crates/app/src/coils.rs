//! Threads that are only drawn: a fine line along the crest, on the wall of the bore or around the shaft.
use crate::work::Work;
use app_doc::steps::Does;
use app_engine::Is;
use app_engine::thread::Winding;
use app_stage::{EdgeLine, Item, Mesh};
use std::sync::Arc;

/// The line of one thread. It is made once and stays while the thread is the same.
pub struct Coil { of: Winding, mesh: Arc<Mesh> }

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
        for w in self.drawn_threads() {
            let i = old.iter().position(|c| c.of == w);
            let c = i.map_or_else(|| Coil { of: w, mesh: Arc::new(Mesh::new(vec![], vec![], 0, vec![EdgeLine { pts: w.line(w.face * if w.hollow { 0.998 } else { 1.002 }, 30), sharp: true, faces: [0, 0] }])) }, |i| old.swap_remove(i));
            let mut i = Item::new(c.mesh.clone());
            (i.ghost, i.shadow, i.visible) = (true, false, !self.part.look(w.body).hide);
            i.edge_alpha = if self.sketch.is_some() { 0.25 } else { 0.55 };
            self.scene.items.push(i);
            self.coils.push(c);
        }
    }
}
