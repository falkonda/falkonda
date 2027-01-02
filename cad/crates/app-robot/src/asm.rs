//! A robot as an assembly of the program, and an assembly as a robot. Each link is a component whose origin is the one of the link, each joint
//! a joint. What only simulators ask for goes along in `app_doc::robot`, so nothing of a file is lost on its way through the program.
use crate::{Heavy, MM};
use app_doc::robot::Heft;
use app_joint::Place;
use kern_math::Vec3;

mod into;
mod out;
pub use into::{Come, into};
pub use out::{How, Skin, Touches, out};

/// In metres, or back in millimetres.
fn small(p: &Place) -> Place { Place { at: p.at / MM, ..*p } }
fn v3([x, y, z]: [f64; 3]) -> Vec3 { Vec3::new(x, y, z) }
fn large(p: &Place) -> Place { Place { at: p.at * MM, ..*p } }
/// Kilograms and metres as grams and millimetres. The order of the products is another one there.
pub fn heft(h: &Heavy) -> Heft { let [xx, yy, zz, xy, xz, yz] = h.about.map(|a| a * 1e9); let m = h.middle * MM; Heft { grams: h.mass * 1e3, middle: [m.x, m.y, m.z], about: [xx, yy, zz, xy, yz, xz] } }
pub fn heavy(h: &Heft) -> Heavy { let [xx, yy, zz, xy, yz, xz] = h.about.map(|a| a / 1e9); Heavy { mass: h.grams / 1e3, middle: v3(h.middle) / MM, about: [xx, yy, zz, xy, xz, yz] } }

#[cfg(test)]
mod tests;
