//! What a simulator of robots wants to know of an assembly and joints alone do not say: how heavy each link really is, which simple shapes
//! touch in place of the fine ones, how strong and how fast a joint is and which motors turn it. It comes with a robot out of a file, or
//! somebody says it. Written and read by `app-robot`.
//!
//! Lengths are in mm and weights in g, as everywhere. What moves is as simulators count it: Nm, N, radians, metres and seconds.
use crate::{choice, record};
use std::collections::BTreeMap;
use std::sync::Arc;

record! {
    /// How heavy it is, instead of what its material says.
    pub struct Heft {
        pub grams: f64 = 0.0,
        /// Its middle, seen from the component.
        pub middle: [f64; 3] = [0.0; 3],
        /// What a turn about the middle has to move, in g·mm²: about x, y and z, and the products xy, yz and zx with a minus.
        pub about: [f64; 6] = [0.0; 6],
    }
}
choice! {
    /// A shape that touches. Round ones stand along z, all around their middle.
    pub enum Form {
        Box([f64; 3]) = "box",
        /// Radius and length.
        Cylinder([f64; 2]) = "cylinder",
        /// Radius, and the length without its round ends.
        Capsule([f64; 2]) = "capsule",
        Ball(f64) = "ball",
        /// Half of its length along each axis.
        Egg([f64; 3]) = "ellipsoid",
        /// Triangles, by their number in [`Robot::nets`].
        Net(u32) = "mesh",
    }
}
record! {
    pub struct Touch {
        pub name: String = String::new(),
        pub form: Form = Form::Ball(1.0),
        /// Where it is in the component.
        pub at: [f64; 3] = [0.0; 3],
        pub turn: [f64; 4] = [1.0, 0.0, 0.0, 0.0],
        pub grip: Option<f64> = None,
    }
}
record! {
    /// What is known of a component.
    pub struct Limb {
        pub heft: Option<Heft> = None,
        /// None for shapes that are found by themselves.
        pub touch: Option<Vec<Touch>> = None,
        /// It is a link of its own there, even if it does not move against its neighbour.
        pub own: bool = false,
        /// It only stands between two joints that one link has, and is no link.
        pub between: bool = false,
    }
}
choice! {
    pub enum Drives {
        /// It pushes as hard as it is told.
        Force = "force",
        /// It goes where it is told: how hard for each radian or metre it is off, and how much its speed brakes it.
        Place([f64; 2]) = "place",
        /// It goes as fast as it is told.
        Speed(f64) = "speed",
    }
}
record! {
    pub struct Motor {
        pub name: String = String::new(),
        pub does: Drives = Drives::Force,
        /// How far it turns for one of the joint.
        pub gear: f64 = 1.0,
        /// What it may be told, and how strong it is.
        pub told: Option<[f64; 2]> = None,
        pub force: Option<[f64; 2]> = None,
    }
}
record! {
    /// What is known of a joint.
    pub struct Muscle {
        /// How strong and how fast it may be.
        pub force: Option<f64> = None,
        pub speed: Option<f64> = None,
        /// What brakes it: with its speed, and always.
        pub damping: f64 = 0.0,
        pub rubs: f64 = 0.0,
        /// What the turning part of a motor adds to it, in kg m², or in kg.
        pub armature: f64 = 0.0,
        /// A spring pulls it to `rest`.
        pub spring: f64 = 0.0,
        pub rest: f64 = 0.0,
        pub motors: Vec<Motor> = vec![],
    }
}
/// All of it, by the numbers of the components and joints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Robot {
    pub limbs: BTreeMap<u32, Limb>,
    pub muscles: BTreeMap<u32, Muscle>,
    /// Triangles that only touch and are never seen, as `kern_mesh::pack` writes them.
    pub nets: BTreeMap<u32, Arc<String>>,
}
impl Robot {
    pub fn none(&self) -> bool { self.limbs.is_empty() && self.muscles.is_empty() }
    pub fn limb(&self, comp: u32) -> Limb { self.limbs.get(&comp).cloned().unwrap_or_default() }
    pub fn muscle(&self, joint: u32) -> Muscle { self.muscles.get(&joint).cloned().unwrap_or_default() }
    /// Whoever says nothing is forgotten.
    pub fn set_limb(&mut self, comp: u32, l: Limb) { if l == Limb::default() { self.limbs.remove(&comp); } else { self.limbs.insert(comp, l); } }
    pub fn set_muscle(&mut self, joint: u32, m: Muscle) { if m == Muscle::default() { self.muscles.remove(&joint); } else { self.muscles.insert(joint, m); } }
    pub fn heft(&self, comp: u32) -> Option<&Heft> { self.limbs.get(&comp)?.heft.as_ref() }
    /// Triangles that nothing touches with any more.
    pub(crate) fn sweep(&mut self) {
        let used: Vec<u32> = self.limbs.values().flat_map(|l| l.touch.iter().flatten()).filter_map(|t| if let Form::Net(n) = t.form { Some(n) } else { None }).collect();
        self.nets.retain(|n, _| used.contains(n));
    }
}
