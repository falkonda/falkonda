//! A flat face as a shape to be cut out of a sheet.

use ecad_say::{Said, say};
use crate::dxf::Outline;
use crate::known::Solid;
use crate::solid::{Bend, Sits};
use crate::solids::Solids;
use crate::space::Look;
use crate::trace::{Trace, area};
use kern_math::Vec3;

impl Solids {
    /// The lines around a flat face and around its holes in real size, for a laser or a water jet. The face is seen from outside.
    /// Without a face the largest flat one of the body is taken.
    pub fn outline(&self, body: usize, face: Option<usize>) -> Result<Outline, Said> {
        let s = self.all.get(body).ok_or(say!("This body is gone."))?;
        let flat = |i: usize| match s.faces[i].sits { Sits::Plane { n, .. } if !s.faces[i].tris.is_empty() => Some(n), _ => None };
        let no = match face { Some(i) => i, None => (0..s.faces.len()).filter(|i| flat(*i).is_some()).max_by(|a, b| s.faces[*a].area.total_cmp(&s.faces[*b].area)).ok_or(say!("This body has no flat face."))? };
        let n = s.faces.get(no).and(flat(no.min(s.faces.len().saturating_sub(1)))).ok_or(say!("Only a flat face can be cut out."))?;
        let loops = rings(s, no, &look(n))?;
        // the one around all others lies outside
        let (Some(most), all) = (loops.iter().map(|l| area(l).abs()).max_by(f64::total_cmp), loops.len()) else { return Err(say!("This face has no border.")) };
        let mut out = Outline::default();
        for l in loops { if out.outside.is_empty() && area(&l).abs() == most { out.outside.push(l); } else { out.holes.push(l); } }
        debug_assert_eq!(out.outside.len() + out.holes.len(), all);
        Ok(out)
    }
}

/// Along the axes of space where the face lies so.
fn look(n: Vec3) -> Look { Look::SIX.into_iter().find(|l| l.to.dist(n) < 1e-9).or_else(|| Look::new(n, Vec3::Z)).unwrap_or(Look::ABOVE) }

/// The edges of a face, joined end to end.
pub(crate) fn rings(s: &Solid, face: usize, l: &Look) -> Result<Vec<Vec<Trace>>, Said> {
    let size = s.bounds.size().norm().max(1e-9);
    let tol = 1e-6 * size;
    let mut left: Vec<Trace> = s.faces[face].edges.iter().map(|e| &s.edges[*e as usize]).filter(|e| e.bend != Bend::Seam).filter_map(|e| e.space.seen(l, 0.0, 1.0, 1e-9 * size)).collect();
    let mut out = vec![];
    while let Some(first) = left.pop() {
        if first.is_closed() { out.push(vec![first]); continue; }
        let [start, mut end] = first.ends();
        let mut ring = vec![first];
        while end.dist(start) > tol {
            let near = |t: &Trace| { let [a, b] = t.ends(); a.dist(end).min(b.dist(end)) };
            let Some(i) = (0..left.len()).filter(|i| !left[*i].is_closed()).min_by(|a, b| near(&left[*a]).total_cmp(&near(&left[*b]))).filter(|i| near(&left[*i]) <= tol) else { return Err(say!("The border of this face is not closed.")) };
            let t = left.swap_remove(i);
            let t = if t.ends()[0].dist(end) <= t.ends()[1].dist(end) { t } else { t.reversed() };
            end = t.ends()[1];
            ring.push(t);
        }
        // straight pieces in one line become one
        let mut i = 0;
        while ring.len() > 2 && i < ring.len() {
            let j = (i + 1) % ring.len();
            if let (Trace::Line { a, b }, Trace::Line { a: _, b: d }) = (&ring[i], &ring[j]) && (*b - *a).normalized().zip((*d - *b).normalized()).is_some_and(|(x, y)| x.dist(y) < 1e-7) { ring[i] = Trace::line(*a, *d); ring.remove(j); if j < i { i -= 1; } continue; }
            i += 1;
        }
        out.push(ring);
    }
    Ok(out)
}
