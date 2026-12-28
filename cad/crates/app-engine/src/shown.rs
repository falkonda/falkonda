//! A body as the screen takes it.
use app_stage::Mesh;
use app_stage::mesh::{EdgeLine, corner};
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
        let s = show(b, fine)?;
        let v = (0..s.at.len()).map(|i| corner(s.at[i], s.out[i], s.face[i])).collect();
        let lines = s.edges.into_iter().map(|e| EdgeLine { pts: e.pts, sharp: e.sharp, faces: e.faces.map(|f| f as u32) }).collect();
        Ok(Self { mesh: Arc::new(Mesh::new(v, s.tri, s.faces.len(), lines)), faces: s.faces })
    }
    pub fn size(&self) -> usize {
        let m = &self.mesh;
        size_of_val(&m.v[..]) + size_of_val(&m.tri[..]) * 2 + m.edges.iter().map(|e| 64 + size_of_val(&e.pts[..])).sum::<usize>() + size_of_val(&self.faces[..])
    }
}

/// Fine enough for a body of this size: a chord is never seen on a screen that shows all of it.
pub fn fine_for(size: f64) -> Fine { Fine { chord: (size / 4000.0).clamp(0.002, 0.2), turn: 0.1 } }
