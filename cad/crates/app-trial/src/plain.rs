//! The question as nothing but forces and holds at places, for sums that lay their own grid over the part.
use crate::{Ask, Job, Lack};
use app_doc::trial::Grip;
use app_solve::cells::{P, Skin};
use app_solve::strength::{Load, patches, small_forces};

/// A small piece of a face that is held: which directions it cannot move in, as a matrix, for each mm².
#[derive(Clone, Copy, Debug)]
pub struct Grips { pub at: P, pub area: f64, pub stops: [[f64; 3]; 3] }
/// One load case. Bodies are counted as in the question.
#[derive(Clone, Debug)]
pub struct Plain { pub forces: Vec<(usize, P, P)>, pub weighs: bool, pub grips: Vec<(usize, Grips)>, /** The faces that something holds, and those that something pushes. */ pub held: Vec<(usize, Vec<u32>)>, pub pushed: Vec<(usize, Vec<u32>)> }

impl Ask {
    /// `step` is about how far the places may be apart, mm.
    pub fn plain(&self, step: f64) -> Result<Plain, Lack> {
        if let Some(l) = self.lacks() { return Err(l); }
        let job = Job::new(self, crate::Size::Rough)?;
        let k = self.times();
        let (mut forces, mut weighs) = (vec![], false);
        for l in crate::strength::loads(&job) {
            if let Load::Weight { .. } = l { weighs = true; continue; }
            forces.extend(small_forces(&job.solids, &l, step).into_iter().map(|(b, p, f)| (job.which[b], p, f.map(|v| v * k))));
        }
        let mut grips = vec![];
        for h in &self.trial.holds {
            let round = self.seat(&h.faces).and_then(|s| s.round);
            for f in self.on(&h.faces) { for s in patches(&self.bodies[f.body].skin(), &f.faces, step) {
                let n = s.normal;
                let stops = std::array::from_fn(|a| std::array::from_fn(|b| { let one = f64::from(u8::from(a == b)); match (h.grip, round) { (Grip::Fixed, _) => one, (Grip::Turns, Some(r)) => { let w = app_solve::cells::cross(r.axis, n); one - w[a] * w[b] } _ => n[a] * n[b] } }));
                grips.push((f.body, Grips { at: s.place, area: s.area, stops }));
            } }
        }
        let faces = |l: Vec<app_solve::strength::Faces>| l.into_iter().map(|f| (f.body, f.faces)).collect();
        Ok(Plain { forces, weighs, grips, held: faces(self.trial.holds.iter().flat_map(|h| self.on(&h.faces)).collect()), pushed: faces(self.trial.case().into_iter().flat_map(|c| &c.loads).flat_map(|l| self.on(&l.faces)).collect()) })
    }
    pub fn skins(&self) -> Vec<Skin> { self.bodies.iter().map(crate::Body::skin).collect() }
}
