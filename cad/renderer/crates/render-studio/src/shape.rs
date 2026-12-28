/* SPDX-License-Identifier: Apache-2.0 */

//! Triangles of a body.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};
use crate::place::{Bounds, Place};

/// The triangles of a body, checked once. A copy of this value is free and shares them, so give the same shape to all
/// bodies that look the same: they are then in memory once.
#[derive(Clone)]
pub struct Shape(Arc<Triangles>);

pub(crate) struct Triangles {
    /// Different for every shape ever made.
    pub id: u64,
    pub points: Vec<[f32; 3]>,
    /// Of length 1. Empty: every triangle is flat.
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[i32; 3]>,
    pub faces: Vec<u32>,
    pub bounds: Bounds,
}

/// Coordinates beyond this lose their detail in 32 bits, and their squares are too large for them.
const FAR: f32 = 1e12;

impl Shape {
    /// Corners as a CAD program has them for its screen: place, direction out of the material, and the number of the face as bits
    /// (`f32::from_bits(face)`). The face of a triangle is that of its first corner. A corner on an edge is there once for
    /// each face, so that the edge stays sharp.
    ///
    /// The order of the three corners does not matter: the directions say where outside is.
    pub fn new(corners: &[[f32; 7]], triangles: &[[u32; 3]]) -> Result<Shape> {
        let points = corners.iter().map(|c| [c[0], c[1], c[2]]).collect();
        let normals = corners.iter().map(|c| [c[3], c[4], c[5]]).collect();
        check_corners(triangles, corners.len())?;
        let faces = triangles.iter().map(|t| corners[t[0] as usize][6].to_bits()).collect();
        Self::build(points, normals, triangles, faces)
    }

    /// The same from separate lists. Without `normals` every triangle is flat, and outside is where its corners go round
    /// counterclockwise. Without `faces` everything is face 0.
    pub fn from_parts(
        points: &[[f32; 3]],
        normals: &[[f32; 3]],
        triangles: &[[u32; 3]],
        faces: &[u32],
    ) -> Result<Shape> {
        if !normals.is_empty() && normals.len() != points.len() {
            return Err(Error::Number(format!("the shape has {} normals for {} points", normals.len(), points.len())));
        }
        if !faces.is_empty() && faces.len() != triangles.len() {
            let what = format!("the shape has {} numbers of faces for {} triangles", faces.len(), triangles.len());
            return Err(Error::Number(what));
        }
        check_corners(triangles, points.len())?;
        let faces = if faces.is_empty() { vec![0; triangles.len()] } else { faces.to_vec() };
        Self::build(points.to_vec(), normals.to_vec(), triangles, faces)
    }

    fn build(
        points: Vec<[f32; 3]>,
        mut normals: Vec<[f32; 3]>,
        triangles: &[[u32; 3]],
        faces: Vec<u32>,
    ) -> Result<Shape> {
        if triangles.is_empty() {
            return Err(Error::Empty);
        }
        if let Some(i) = points.iter().position(|p| p.iter().any(|v| !(v.abs() <= FAR))) {
            return Err(Error::Number(format!("point {i} of the shape is {:?}", points[i])));
        }
        if let Some(i) = normals.iter().position(|n| n.iter().any(|v| !v.is_finite())) {
            return Err(Error::Number(format!("normal {i} of the shape is {:?}", normals[i])));
        }

        let point = |v: u32| points[v as usize].map(f64::from);
        let outside = |t: &[u32; 3]| {
            let [a, b, c] = t.map(point);
            crate::place::cross(crate::place::sub(b, a), crate::place::sub(c, a))
        };

        /* Where the kernel gave no direction (the tip of a cone, for example), the triangles around have to do. */
        let mut missing = vec![false; normals.len()];
        for (normal, missing) in normals.iter_mut().zip(&mut missing) {
            match crate::place::unit(normal.map(f64::from)) {
                Some(n) => *normal = n.map(|v| v as f32),
                None => *missing = true,
            }
        }

        let mut ordered = Vec::with_capacity(triangles.len());
        let mut found = vec![[0.0f64; 3]; if missing.contains(&true) { normals.len() } else { 0 }];
        for t in triangles {
            let mut n = outside(t);
            let mut t = t.map(|v| v as i32);
            if !normals.is_empty() {
                let given = t.iter().fold([0.0; 3], |sum, v| {
                    crate::place::add(sum, if missing[*v as usize] { [0.0; 3] } else { normals[*v as usize].map(f64::from) })
                });
                if crate::place::dot(n, given) < 0.0 {
                    t.swap(1, 2);
                    n = n.map(|v| -v);
                }
                for v in t.iter().filter(|v| missing[**v as usize]) {
                    found[*v as usize] = crate::place::add(found[*v as usize], n);
                }
            }
            ordered.push(t);
        }
        for (i, _) in missing.iter().enumerate().filter(|(_, missing)| **missing) {
            normals[i] = crate::place::unit(found[i]).unwrap_or([0.0, 0.0, 1.0]).map(|v| v as f32);
        }

        /* Points that no triangle has do not count. */
        let mut bounds = Bounds::NOTHING;
        for v in ordered.as_flattened() {
            bounds.grow(points[*v as usize].map(f64::from));
        }

        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Ok(Shape(Arc::new(Triangles { id, points, normals, triangles: ordered, faces, bounds })))
    }

    pub fn triangle_count(&self) -> usize {
        self.0.triangles.len()
    }

    pub fn bounds(&self) -> Bounds {
        self.0.bounds
    }

    pub(crate) fn data(&self) -> &Triangles {
        &self.0
    }

    /// The smallest box around the shape at a place, not around the turned box: a floor has to touch the body.
    pub(crate) fn bounds_at(&self, place: &Place) -> Bounds {
        let mut bounds = Bounds::NOTHING;
        if place.keeps_boxes() {
            self.0.bounds.corners().into_iter().for_each(|p| bounds.grow(place.point(p)));
        } else {
            self.each_point(place, &mut |p| bounds.grow(p));
        }
        bounds
    }

    /// All points that triangles have, some of them more than once.
    pub(crate) fn each_point(&self, place: &Place, see: &mut dyn FnMut([f64; 3])) {
        for v in self.0.triangles.as_flattened() {
            see(place.point(self.0.points[*v as usize].map(f64::from)));
        }
    }
}

/// Two shapes are the same if one is a copy of the other.
impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shape({} triangles)", self.triangle_count())
    }
}

fn check_corners(triangles: &[[u32; 3]], count: usize) -> Result<()> {
    if count > i32::MAX as usize || triangles.len() > i32::MAX as usize / 3 {
        return Err(Error::Number("the shape has too many triangles".into()));
    }
    match triangles.as_flattened().iter().find(|v| **v as usize >= count) {
        Some(v) => Err(Error::Number(format!("a triangle has corner {v}, but the shape has {count} corners"))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(p: [f32; 3], n: [f32; 3], face: u32) -> [f32; 7] {
        [p[0], p[1], p[2], n[0], n[1], n[2], f32::from_bits(face)]
    }

    #[test]
    fn corners_become_triangles_that_look_outside() {
        let up = [0.0, 0.0, 2.0];
        let corners = [
            corner([0.0, 0.0, 1.0], up, 7),
            corner([1.0, 0.0, 1.0], up, 7),
            corner([0.0, 1.0, 1.0], [0.0; 3], 9),
        ];
        let shape = Shape::new(&corners, &[[0, 2, 1]]).unwrap();
        let data = shape.data();
        assert_eq!(data.triangles, [[0, 1, 2]], "turned round to fit the normals");
        assert_eq!(data.normals, [[0.0, 0.0, 1.0]; 3], "of length 1, and found where there was none");
        assert_eq!(data.faces, [7]);
        assert_eq!(shape.clone(), shape);
        assert_ne!(Shape::new(&corners, &[[0, 2, 1]]).unwrap(), shape);
    }

    #[test]
    fn bad_shapes_are_refused() {
        let p = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let ok = |points: &[[f32; 3]], normals: &[[f32; 3]], triangles: &[[u32; 3]], faces: &[u32]| {
            Shape::from_parts(points, normals, triangles, faces).map(|_| ())
        };
        assert_eq!(ok(&p, &[], &[], &[]), Err(Error::Empty));
        assert_eq!(ok(&[], &[], &[], &[]), Err(Error::Empty));
        assert!(ok(&p, &[], &[[0, 1, 3]], &[]).is_err());
        assert!(ok(&p, &[[0.0; 3]], &[[0, 1, 2]], &[]).is_err());
        assert!(ok(&p, &[], &[[0, 1, 2]], &[1, 2]).is_err());
        assert!(ok(&[p[0], p[1], [f32::NAN, 0.0, 0.0]], &[], &[[0, 1, 2]], &[]).is_err());
        assert!(ok(&[p[0], p[1], [f32::INFINITY, 0.0, 0.0]], &[], &[[0, 1, 2]], &[]).is_err());
        assert!(ok(&p, &[[f32::NAN; 3]; 3], &[[0, 1, 2]], &[]).is_err());
        assert!(ok(&p, &[[0.0; 3]; 3], &[[0, 0, 0]], &[]).is_ok(), "without any area: nothing to see, but no mistake");
    }

    #[test]
    fn the_box_touches_a_turned_shape() {
        let p = [[1.0f32, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [50.0, 50.0, 50.0]];
        let shape = Shape::from_parts(&p, &[], &[[0, 1, 2]], &[]).unwrap();
        assert_eq!(shape.bounds().max, [1.0, 0.0, 1.0], "a point without a triangle does not count");
        let turned = shape.bounds_at(&Place::turned([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_4));
        assert!((turned.min[2] + 0.5f64.sqrt()).abs() < 1e-12);
        assert!((turned.max[2] - 0.5f64.sqrt()).abs() < 1e-12);
    }
}
