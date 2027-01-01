//! Bodies that are only triangles, such as an STL file that was brought in. Those of Fusion come from cadmpeg. A SolidWorks file has them in blocks of their own,
//! `MeshData/Config-0-Mesh-74`: the number of corners, each with 44 bytes, a few more numbers, and the number of triangles, each
//! with 120 bytes and three numbers of corners. Everything is in metres.
//!
//! The app only knows solids. So triangles that lie in one plane become one flat face, with straight edges and holes, and all of them together
//! are a solid that can be cut, joined and measured like any other. How that is done stands in the crate `app-mesh`.
use crate::solid::Solid;
use crate::unread::blocks;
use app_mesh::{Made, Mesh, made};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::ids::{BodyId, TessellationId};
use cadmpeg_ir::math::Point3;
use cadmpeg_ir::tessellation::{Meshed, Tessellation, TessellationMesh};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::{Kernel, kernel::Ctx};
use rayon::prelude::*;

const NAME: &str = "MeshData/";
/// Before every corner and before the direction of every triangle stands the same, but for the fourth number. The last one is
/// how many numbers follow.
const CORNER: [i32; 5] = [2, -2, -2, 1, 3];
const TRIANGLE: [i32; 5] = [2, -2, -2, 2, 3];
const CORNER_LEN: usize = 44;
const TRIANGLE_LEN: usize = 120;

/// All meshes in a file.
pub fn all(bytes: &[u8]) -> Vec<Mesh> { blocks(bytes).filter(|b| b.name().starts_with(NAME)).filter_map(|b| read(&b.open()?)).collect() }

fn read(b: &[u8]) -> Option<Mesh> {
    let int = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let real = |at: usize| Some(f64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?)).filter(|v| v.is_finite());
    let starts = |at: usize, what: &[i32; 5]| (0..5).all(|i| int(at + 4 * i) == Some(what[i]));
    let find = |from: usize, what: &[i32; 5]| (from..from + 1024).find(|at| starts(*at, what));
    let first = find(4, &CORNER)?;
    let n = usize::try_from(int(first - 4)?).ok()?;
    let mut m = Mesh::default();
    for i in 0..n {
        let at = first + CORNER_LEN * i;
        if !starts(at, &CORNER) { return None; }
        m.corners.push(Vec3::new(real(at + 20)?, real(at + 28)?, real(at + 36)?) * 1000.0);
    }
    let first = find(first + CORNER_LEN * n, &TRIANGLE)?;
    for i in 0..usize::try_from(int(first - 8)?).ok()? {
        let at = first + TRIANGLE_LEN * i;
        if !starts(at, &TRIANGLE) { return None; }
        let of = |k: usize| u32::try_from(int(at + 44 + 24 * k)?).ok().filter(|c| (*c as usize) < n);
        m.triangles.push([of(0)?, of(1)?, of(2)?]);
    }
    Some(m)
}

const ID: &str = "exchange:mesh:body#";
/// A mesh as one of the records of a file, for [`bodies`] to find it there.
pub fn kept(number: usize, m: &Mesh) -> Option<Tessellation> {
    let corners = m.corners.iter().map(|c| Point3 { x: c.x, y: c.y, z: c.z }).collect();
    Tessellation::new(TessellationId::mint(format!("{ID}{number}")).ok()?, TessellationMesh::List { vertices: corners, triangles: m.triangles.clone() }, vec![]).ok()
}
/// Whether it is a body by itself: one of these, or a mesh of Fusion as it is now. All others only show what a solid looks like.
fn own(t: &Tessellation) -> bool { t.state.is_none() && (t.id.as_str().starts_with(ID) || matches!(t.of, Meshed::Definition { .. })) }
/// Whether a file has such a mesh.
pub fn any(ir: &CadIr) -> bool { ir.model.tessellations.iter().any(own) }
/// The solids of one mesh, how many small gaps were closed in it, how far it was made coarser, and how many of its faces are round. A mesh with
/// large gaps is only a skin.
pub type Body = Result<(Vec<Solid>, usize, Option<f64>, usize), Made>;
/// What the meshes of a file are here.
pub fn bodies(ir: &CadIr) -> Vec<Body> {
    let all: Vec<_> = ir.model.tessellations.iter().filter(|t| own(t)).collect();
    all.into_par_iter().enumerate().filter_map(|(n, t)| {
        let d = made(&Mesh { corners: t.mesh().vertices().iter().map(|p| { let p = p.get(); Vec3::new(p.x, p.y, p.z) }).collect(), triangles: t.mesh().triangles() })?;
        let (name, hidden) = match &t.of { Meshed::Definition { name, visible, .. } => (name.as_ref().map(|n| n.as_str().to_string()), *visible == Some(false)), _ => (None, false) };
        let l = if d.closed { Occt.read(&Ctx::new(0, Default::default()), d.text.as_bytes()).ok() } else { None };
        let Some(l) = l.filter(|l| !l.is_empty() && l.iter().all(|b| !b.sheet)) else { return (!hidden).then_some(Err(d)) };
        Some(Ok((l.into_iter().enumerate().filter_map(|(i, body)| Some(Solid { id: BodyId::mint(format!("exchange:mesh:solid#{n}-{i}")).ok()?, name: name.clone(), hidden, body, lay: None, piece: None })).collect(), d.gaps, d.off, d.round)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as twelve triangles, with its corners outwards or inwards.
    fn cube(low: f64, high: f64, inwards: bool, m: &mut Mesh) {
        let first = m.corners.len() as u32;
        for i in 0..8 { let c = |b: u32| if i >> b & 1 == 1 { high } else { low }; m.corners.push(Vec3::new(c(0), c(1), c(2))); }
        for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { for t in [[a, b, c], [a, c, d]] { let t = t.map(|c| c + first); m.triangles.push(if inwards { [t[0], t[2], t[1]] } else { t }); } }
    }
    #[test]
    fn it_is_read_as_it_is_kept() {
        let mut m = Mesh::default();
        cube(0.0, 10.0, false, &mut m);
        let ints = |b: &mut Vec<u8>, l: &[i32]| for i in l { b.extend(i.to_le_bytes()); };
        let mut b = vec![0; 180];
        ints(&mut b, &[m.corners.len() as i32]);
        for c in &m.corners { ints(&mut b, &CORNER); for v in [c.x, c.y, c.z] { b.extend((v / 1000.0).to_le_bytes()); } }
        ints(&mut b, &[0, 0, 0, -1, 0, -1, 0, 0, 0, 0, m.triangles.len() as i32, 0]);
        for t in &m.triangles { ints(&mut b, &TRIANGLE); b.extend([0; 24]); for c in t { ints(&mut b, &[*c as i32, 2, -2, -2, 0, 0]); } ints(&mut b, &[0]); }
        let got = read(&b).unwrap();
        assert_eq!(got.triangles, m.triangles);
        assert!(got.corners.iter().zip(&m.corners).all(|(a, b)| a.dist(*b) < 1e-9));
        for cut in [0, 100, 200, 600, b.len() - 30] { assert!(read(&b[..cut]).is_none(), "{cut}"); }
        // A number of a corner that is not there.
        b.truncate(b.len() - 28);
        ints(&mut b, &[8, 2, -2, -2, 0, 0, 0]);
        assert!(read(&b).is_none());
    }
}
