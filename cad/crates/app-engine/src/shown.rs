//! A body as the screen takes it.
use app_stage::Mesh;
use app_stage::mesh::{EdgeLine, corner};
use kern_math::Transform;
use kern_occt::Body;
use kern_occt::show::{ShownFace, show};
use kern_script::kernel::KernelError;
use std::sync::Arc;

pub use kern_occt::show::Fine;

pub struct Seen {
    /// Its faces and lines are in the order of those of the body.
    pub mesh: Arc<Mesh>,
    pub faces: Vec<ShownFace>,
}

impl Seen {
    pub fn new(b: &Body, fine: Fine) -> Result<Self, KernelError> {
        if let Some((k, t)) = b.kin() { return Ok(Self::new(k, fine)?.moved(b, t)); }
        let s = show(b, fine)?;
        let v = (0..s.at.len()).map(|i| corner(s.at[i], s.out[i], s.face[i])).collect();
        let lines = s.edges.into_iter().map(|e| EdgeLine { pts: e.pts, sharp: e.sharp, faces: e.faces.map(|f| f as u32) }).collect();
        Ok(Self { mesh: Arc::new(Mesh::new(v, s.tri, s.faces.len(), lines)), faces: s.faces })
    }
    /// The same for `b`, which stands `t` from here.
    pub fn moved(&self, b: &Body, t: &Transform) -> Self { Self { mesh: Arc::new(self.mesh.moved(t)), faces: kern_occt::show::moved(&self.faces, b, t) } }
    pub fn size(&self) -> usize {
        let m = &self.mesh;
        size_of_val(&m.v[..]) + size_of_val(&m.tri[..]) * 2 + m.edges.iter().map(|e| 64 + size_of_val(&e.pts[..])).sum::<usize>() + size_of_val(&self.faces[..])
    }
}

/// With more faces than this something is large.
pub(crate) const MANY: usize = 3000;

/// The same for many bodies at once with so many faces in all. Nobody sees all of the rounds of a whole machine from near, and the
/// graphics card has to draw every one of them. Tiny rounds are the most by far, so their lines are not made shorter than what can
/// be seen.
pub fn fine_for_all(size: f64, faces: usize) -> Fine {
    let f = fine_for(size);
    if faces <= MANY { return f; }
    let chord = (size / 4000.0).clamp(0.002, 0.5);
    Fine { chord, turn: (f.turn * (faces as f64 / MANY as f64).powf(0.4)).min(0.3), small: chord }
}
/// For a first look at something large, which the finer one follows.
pub fn rough(f: Fine) -> Fine { let chord = f.chord * 3.0; Fine { chord, turn: 0.35, small: chord } }

/// Shapes for when this body is small in the picture, kept with its mesh, see `app_stage::mesh::Far`. Equal bodies share them.
pub fn simpler(b: &Body, seen: &Mesh) {
    let b = b.kin().map_or(b, |k| k.0);
    let s = seen.bounds.size();
    let size = s.x.max(s.y).max(s.z);
    for (k, turn, parts) in [(0, 0.35, 250.0), (1, 0.8, 60.0)] {
        let fine = Fine { chord: size / parts, turn, small: size / parts / 2.0 };
        seen.far[k].get_or_init(|| match Seen::new(b, fine) {
            Ok(Seen { mesh, .. }) if mesh.faces == seen.faces && mesh.edges.len() == seen.edges.len() && mesh.tri.len() * 4 < seen.tri.len() * 3 => Mesh::bare(mesh.v.clone(), mesh.tri.clone(), mesh.faces, mesh.edges.clone()),
            // nothing is gained: an empty one says that it was tried
            _ => Mesh::bare(vec![], vec![], 0, vec![]),
        });
    }
}

/// Fine enough for a body of this size: a chord is never seen on a screen that shows all of it.
pub fn fine_for(size: f64) -> Fine { Fine { chord: (size / 4000.0).clamp(0.002, 0.2), turn: 0.1, small: 0.0 } }
