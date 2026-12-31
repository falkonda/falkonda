//! What ties an assembly to the circuit board in it, so that both run together: which motor of the board turns which joint, and which
//! button, knob or sensor of it feels one. Nothing here runs by itself, see `app-run` for that.
use crate::assembly::Assembly;
use crate::{choice, record};
use app_joint::{JointId, Val, Vec3};
use std::collections::BTreeMap;

/// A joint by its number, and which of its own numbers.
pub type At = (u32, u32);

choice! {
    /// Which way things fall.
    pub enum Down { Below = "below", Above = "above", Left = "left", Right = "right", Front = "front", Back = "back", /** Nothing weighs anything. */ Nowhere = "nowhere" }
}
impl Down {
    pub const ALL: [Self; 7] = [Self::Below, Self::Above, Self::Front, Self::Back, Self::Left, Self::Right, Self::Nowhere];
    pub fn way(&self) -> Vec3 { match self { Self::Below => -Vec3::Z, Self::Above => Vec3::Z, Self::Left => -Vec3::X, Self::Right => Vec3::X, Self::Front => -Vec3::Y, Self::Back => Vec3::Y, Self::Nowhere => Vec3::ZERO } }
}
record! {
    /// A motor of the board turns a joint.
    pub struct Lead {
        /// What it is called on the board, such as `M1`.
        pub motor: String = String::new(),
        pub joint: At = (0, 0),
        /// How far the joint goes for one turn of the motor, in degrees or mm. Below zero if it goes the other way.
        pub per: f64 = 360.0,
        /// What gears and bearings brake, felt at the joint, in Nm or N.
        pub rubs: f64 = 0.0,
        /// For a servo: where the joint is when it stands at 0°. None for motors that simply turn: those begin where the joint is.
        pub zero: Option<f64> = None,
        /// For a servo: how strong it is, in Nm. None for what is usual for its name.
        pub most: Option<f64> = None,
    }
}
record! {
    /// A joint presses a button, turns a knob, or is what a sensor feels.
    pub struct Feels {
        /// What it is called on the board, such as `SW2` or `U3.angle`.
        pub to: String = String::new(),
        pub joint: At = (0, 0),
        /// Between these places of the joint it is pressed, or what it gives goes from the first number to the second.
        pub from: f64 = 0.0,
        pub till: f64 = 0.0,
        /// None for what is only pressed or not.
        pub gives: Option<[f64; 2]> = None,
    }
}
record! {
    pub struct Runs {
        pub leads: Vec<Lead> = vec![],
        pub feels: Vec<Feels> = vec![],
        /// The file that a processor runs, by the name of the processor. Without one it is the newest that lies near the board.
        pub programs: BTreeMap<String, String> = BTreeMap::new(),
        pub down: Down = Down::Below,
        /// Parts push each other where they touch. Without it only joints hold anything.
        pub touch: bool = true,
        /// Components that fall and get pushed around if nothing holds them. Whatever else has no joint stays where it is.
        pub loose: Vec<u32> = vec![],
        /// How well parts grip each other: the coefficient of friction.
        pub grip: f64 = GRIP,
        /// How much of its speed something has after it fell on something else, from 0 to 1.
        pub bounce: f64 = 0.0,
        /// Loose components end on a floor under the lowest point, and do not fall for ever.
        pub floor: bool = true,
    }
}
/// Metal or plastic on each other, dry.
pub const GRIP: f64 = 0.3;
impl Runs {
    pub fn none(&self) -> bool { *self == Self::default() }
    /// It says something about parts that touch, which older programs don't know.
    pub fn touches(&self) -> bool { let d = Self::default(); !self.touch || !self.loose.is_empty() || self.grip != d.grip || self.bounce != d.bounce || !self.floor }
    /// The joints that something of the board turns or feels.
    pub fn joints(&self) -> impl Iterator<Item = At> { self.leads.iter().map(|l| l.joint).chain(self.feels.iter().map(|f| f.joint)) }
}
impl Lead { pub fn val(&self) -> Val { JointId::new(self.joint.0).val(self.joint.1 as u8) } }
impl Feels { pub fn val(&self) -> Val { JointId::new(self.joint.0).val(self.joint.1 as u8) } }
pub fn at(v: Val) -> At { (v.joint.number(), u32::from(v.k)) }

impl Assembly {
    /// Whether there is still such a joint with such a number.
    pub fn has(&self, a: At) -> bool { self.mech.joint(JointId::new(a.0)).is_some_and(|j| (a.1 as usize) < j.values().len()) }
}
