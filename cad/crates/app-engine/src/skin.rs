//! The faces of a body that are laid flat, as triangles.
use app_flat::{Edge, Input};
use kern_math::Aabb3;
use kern_occt::Body;
use kern_occt::show::{Fine, show};

/// Edges are numbered as those of the body, faces too. Empty if the body has none of them.
pub fn skin(b: &Body, faces: &[usize]) -> Result<Input, String> {
    // curves decide how long everything gets, so they are followed closely; the triangles between them are made even afterwards
    let long = show(b, Fine { chord: 1.0, turn: 0.5, small: 0.0 }).map(|s| { let b = Aabb3::from_points(s.at.iter().copied()); (b.max - b.min).norm() }).map_err(|e| e.to_string())?;
    let s = show(b, Fine { chord: long * 2e-4, turn: 0.12, small: 0.0 }).map_err(|e| e.to_string())?;
    let mut on = vec![false; s.faces.len()];
    for f in faces { if let Some(x) = on.get_mut(*f) { *x = true; } }
    let mut to = vec![u32::MAX; s.at.len()];
    let mut i = Input::default();
    for t in &s.tri {
        let f = s.face[t[0] as usize];
        if !on[f as usize] { continue; }
        let v = t.map(|k| { let k = k as usize; if to[k] == u32::MAX { to[k] = i.at.len() as u32; i.at.push(s.at[k]); i.out.push(s.out[k]); } to[k] });
        i.tri.push((v, f));
    }
    i.edges = s.edges.iter().enumerate().filter(|(_, e)| e.faces.iter().any(|f| on[*f]) && e.pts.len() > 1).map(|(no, e)| Edge { no: no as u32, at: e.pts.clone(), sharp: e.sharp }).collect();
    Ok(i)
}
