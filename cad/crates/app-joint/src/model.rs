//! What an assembly is made of: components, the connectors on them, joints, and links between the numbers of joints.

use ecad_say::{Said, say, word};
use crate::law::Law;
use crate::lead::Went;
use crate::pose::{Place, Rt};
use crate::words::{Refusal, say};
use kern_math::{Frame, Point3, Vec3};
use std::fmt;
use std::str::FromStr;

/// A component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CompId(pub(crate) u32);

/// A joint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JointId(pub(crate) u32);

/// A link between two numbers of joints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId(pub(crate) u32);

impl CompId {
    /// The ground itself, wherever a connector takes a component. It is always there and never moves.
    pub const GROUND: Self = Self(0);
}

macro_rules! id {
    ($T:ident, $letter:literal) => {
        impl $T {
            pub const fn new(number: u32) -> Self { Self(number) }
            pub const fn number(self) -> u32 { self.0 }
        }
        /// The same short form as in the text of an assembly.
        impl FromStr for $T {
            type Err = ();
            fn from_str(s: &str) -> Result<Self, ()> {
                let digits = s.strip_prefix($letter).ok_or(())?;
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return Err(()); }
                digits.parse().map(Self).map_err(|_| ())
            }
        }
        impl fmt::Display for $T { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}{}", $letter, self.0) } }
    };
}
id!(CompId, 'c');
id!(JointId, 'j');
id!(LinkId, 'l');

/// Places further out than this are refused, in mm.
pub const FAR: f64 = 1e6;

/// A part of the assembly, or something that holds other parts, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub id: CompId,
    pub name: String,
    /// The component that holds this one. `None` at the top.
    pub holder: Option<CompId>,
    /// Where it sits in its holder, or in the world at the top.
    pub place: Place,
    /// It never moves in its holder. At the top that means: it stands on the ground.
    pub ground: bool,
    /// What it holds may move in it, by the joints in there. Otherwise all of it moves as one piece.
    pub flexible: bool,
    /// It only holds others and has no shape of its own, so nobody cares where it is itself.
    pub hollow: bool,
}

/// What a connector was taken from. Only [`Assembly::guess`](crate::Assembly::guess) asks for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Taken {
    #[default]
    Unknown,
    /// A round hole of this diameter. The z axis runs along it.
    Hole { d: f64 },
    /// A round pin, shaft or rim of this diameter. The z axis runs along it.
    Shaft { d: f64 },
    /// A flat face, the z axis pointing out of the part.
    Flat,
    /// A straight edge, the z axis along it.
    Edge,
    /// A corner or a point that was set by hand.
    Point,
    /// The outside of a ball, the middle being the origin.
    Ball { d: f64 },
    /// A hollow for a ball.
    Socket { d: f64 },
    /// A long hole, the z axis through it and the x axis along it.
    Slot { width: f64, length: f64 },
    /// A thread, `pitch` in mm for each turn. The outer one is on a screw, the inner one in a nut.
    Thread { d: f64, pitch: f64, inner: bool },
    /// Several holes on a circle.
    Bolts { circle: f64, n: u32 },
}

/// A frame on a component: where a joint takes hold of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connector {
    pub on: CompId,
    /// The origin, seen from the component. So are both axes.
    pub at: Point3,
    /// The axis of the joint. Its length does not matter.
    pub z: Vec3,
    /// Where angles begin. What of it runs along z is left out.
    pub x: Vec3,
    pub from: Taken,
}

impl Connector {
    pub fn new(on: CompId, at: Point3, z: Vec3, x: Vec3) -> Self { Self { on, at, z, x, from: Taken::Unknown } }
    /// With any x axis that is square to z.
    pub fn along(on: CompId, at: Point3, z: Vec3) -> Self { Self::new(on, at, z, z.any_perp().unwrap_or(Vec3::X)) }
    pub fn from_frame(on: CompId, f: &Frame) -> Self { Self::new(on, f.origin(), f.z(), f.x()) }
    /// Tells what it was taken from.
    pub fn from(mut self, from: Taken) -> Self { self.from = from; self }

    /// Its axes, each of length one. `None` if they give no direction.
    pub fn frame(&self) -> Option<Frame> { Frame::new(self.at, self.z, self.x) }
    pub(crate) fn rt(&self) -> Rt { self.frame().map_or(Rt { t: self.at, ..Rt::HOME }, |f| Rt::from_frame(&f)) }
    pub(crate) fn check(&self) -> Result<(), Refusal> {
        if !self.at.is_finite() || !self.z.is_finite() || !self.x.is_finite() { return Err(say(NO_NUMBER)); }
        if is_far(self.at) { return Err(say(TOO_FAR)); }
        if self.frame().is_none() { return Err(say(say!("This connector has no direction: its two axes run the same way."))); }
        Ok(())
    }
}

/// How the two sides of a joint can move against each other. Axes are those of the first connector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Not at all.
    Rigid,
    /// Turns about the z axis, like a hinge.
    Turning,
    /// Slides along the z axis.
    Sliding,
    /// Slides along the z axis and turns about it, like a rod in a hole.
    Cylinder,
    /// Flat on flat: slides along x and y and turns about z.
    Flat,
    /// Turns every way about the origin.
    Ball,
    /// Turns about the z axis and moves along it by this many mm in each full turn; below zero for a left-hand thread.
    Screw { pitch: f64 },
    /// A pin in a slot: slides along the x axis and turns about z.
    Slot,
}

/// What a number of a joint counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit { Mm, Degrees }

impl Kind {
    /// The numbers of such a joint, in their order: what each one counts, and what it is called.
    pub fn values(&self) -> &'static [(Unit, &'static str)] {
        use Unit::{Degrees, Mm};
        match self {
            Self::Rigid => &[],
            Self::Turning | Self::Screw { .. } => &[(Degrees, word!("angle"))],
            Self::Sliding => &[(Mm, word!("shift"))],
            Self::Cylinder | Self::Slot => &[(Mm, word!("shift")), (Degrees, word!("angle"))],
            Self::Flat => &[(Mm, "x"), (Mm, "y"), (Degrees, word!("angle"))],
            Self::Ball => &[(Degrees, word!("tilt about x")), (Degrees, word!("tilt about y")), (Degrees, word!("twist"))],
        }
    }
    /// In how many ways it moves.
    pub fn free(&self) -> usize { self.values().len() }

    /// Asks for a joint of this kind.
    pub fn between(self, a: Connector, b: Connector) -> Ask {
        Ask { kind: self, a, b, name: String::new(), flip: None, offset: 0.0, start: None, values: [Value::default(); 3] }
    }
}

/// One number of a joint: an angle in degrees or a shift in mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Value {
    /// Where it stands, with all full turns. Written by the solver.
    pub now: f64,
    /// It never goes below this, and never above the other.
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    /// Where it goes when it is sent home.
    pub rest: Option<f64>,
    /// It is held at this number. `None` leaves it free.
    pub drive: Option<f64>,
}

impl Value {
    pub(crate) fn check(&self) -> Result<(), Refusal> {
        // where it stands is worked out and not asked for, so it only has to be a number
        let all = [self.lo, self.hi, self.rest, self.drive];
        if !self.now.is_finite() || all.iter().flatten().any(|v| !v.is_finite()) { return Err(say(NO_NUMBER)); }
        if all.iter().flatten().any(|v| v.abs() > 1e3 * FAR) { return Err(say(TOO_FAR)); }
        if let (Some(lo), Some(hi)) = (self.lo, self.hi) && lo > hi { return Err(say(say!("The lower limit is above the upper one."))); }
        Ok(())
    }
    /// The nearest number within the limits.
    pub fn within(&self, v: f64) -> f64 { v.min(self.hi.unwrap_or(f64::INFINITY)).max(self.lo.unwrap_or(f64::NEG_INFINITY)) }
}

/// Holds two connectors together.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub id: JointId,
    /// What the user calls it. It may be empty.
    pub name: String,
    pub kind: Kind,
    /// The first connector stands, the second moves: numbers count how the second one goes, seen from the first.
    pub a: Connector,
    pub b: Connector,
    /// The two z axes point against each other, not the same way.
    pub flip: bool,
    /// How far the second origin is from the first one along z when all numbers are 0, in mm.
    pub offset: f64,
    /// How far the second x axis is turned from the first one when the angle is 0, in degrees.
    pub start: f64,
    /// As many of these count as the kind has numbers, see [`Joint::values`].
    pub(crate) values: [Value; 3],
    /// How far its numbers went when something moved last.
    pub(crate) went: Went,
    /// Switched off it holds nothing.
    pub on: bool,
}

impl Joint {
    /// Its numbers, in the order of [`Kind::values`].
    pub fn values(&self) -> &[Value] { &self.values[..self.kind.free()] }
    /// Where its first number stands. 0 for a rigid one.
    pub fn now(&self) -> f64 { self.values().first().map_or(0.0, |v| v.now) }
    /// Both sides.
    pub fn sides(&self) -> [&Connector; 2] { [&self.a, &self.b] }

    /// From the first connector to the second one when all numbers are 0, but without the offset: that comes before them.
    pub(crate) fn seat(&self) -> Rt {
        let r = Rt::turn_z(exact_sin_cos(self.start));
        // half a turn about x: y and z point the other way
        if self.flip { Rt { y: -r.y, z: -r.z, ..r } } else { r }
    }
    pub(crate) fn check(&self) -> Result<(), Refusal> {
        self.a.check()?;
        self.b.check()?;
        if !self.offset.is_finite() || !self.start.is_finite() { return Err(say(NO_NUMBER)); }
        if self.offset.abs() > FAR || self.start.abs() > 1e3 * FAR { return Err(say(TOO_FAR)); }
        if let Kind::Screw { pitch } = self.kind { if !pitch.is_finite() { return Err(say(NO_NUMBER)); } if pitch.abs() > FAR { return Err(say(TOO_FAR)); } }
        for v in self.values() { v.check()?; }
        Ok(())
    }
}

/// Sine and cosine of an angle in degrees, exact at every quarter turn.
pub(crate) fn exact_sin_cos(degrees: f64) -> (f64, f64) {
    let q = (degrees / 90.0).round();
    let (s, c) = ((degrees - 90.0 * q) / crate::pose::DEG).sin_cos();
    match q.rem_euclid(4.0) as u8 { 0 => (s, c), 1 => (c, -s), 2 => (-s, -c), _ => (-c, s) }
}

/// One number of one joint. A [`JointId`] alone stands for its first number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Val {
    pub joint: JointId,
    /// Which one, see [`Kind::values`].
    pub k: u8,
}
impl From<JointId> for Val { fn from(joint: JointId) -> Self { Self { joint, k: 0 } } }
impl JointId {
    /// Number `k` of this joint.
    pub fn val(self, k: u8) -> Val { Val { joint: self, k } }
}

/// What a link stands for. The numbers in it are what somebody sees and types, [`Link::ratio`] is what counts, with its sign.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum How {
    /// Nothing but a ratio.
    #[default]
    Plain,
    /// Two gears, by their teeth or by their diameters. `inside`: the second one is a ring around the first, or the other way round.
    Gears { a: f64, b: f64, teeth: bool, inside: bool },
    /// Two pulleys on a belt or two sprockets on a chain, by their teeth or by their diameters.
    Belt { a: f64, b: f64, teeth: bool, crossed: bool },
    /// A pinion and its rack, or a spindle and its nut: so many mm for each full turn.
    Rack { turn: f64 },
    /// A cam and its follower. The ratio does not count here.
    Cam(Law),
}
impl How {
    /// The ratio without its sign, where it follows from these numbers.
    pub fn rate(&self) -> Option<f64> { match *self { Self::Gears { a, b, .. } | Self::Belt { a, b, .. } => Some(a / b), Self::Rack { turn } => Some(turn / 360.0), Self::Plain | Self::Cam(_) => None } }
}

/// Ties one number of a joint to another one, like gears, a belt or a rack: `to = ratio · from + offset`, in degrees and mm.
/// [`ratio`](crate::ratio) works out the ratio. For a cam it is `to = law(from) + offset`.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub id: LinkId,
    pub name: String,
    pub from: Val,
    pub to: Val,
    pub ratio: f64,
    pub offset: f64,
    pub on: bool,
    pub how: How,
    /// More numbers that add to it, each by its own ratio: the arm that carries the planets of a gearbox.
    pub with: Vec<(Val, f64)>,
}
impl Link {
    /// Every number that takes part.
    pub fn vals(&self) -> impl Iterator<Item = Val> + '_ { [self.from, self.to].into_iter().chain(self.with.iter().map(|w| w.0)) }
    /// One number is only a multiple of the other.
    pub(crate) fn is_plain(&self) -> bool { self.with.is_empty() && !matches!(self.how, How::Cam(_)) }
    /// It holds more than versions of the program up to 0.7 can read.
    pub fn is_new(&self) -> bool { !self.is_plain() || self.how != How::Plain }
    /// Where the driven number has to stand, by where the others do.
    pub fn wants(&self, at: impl Fn(Val) -> f64) -> f64 { self.with.iter().map(|(v, r)| r * at(*v)).sum::<f64>() + self.offset + match &self.how { How::Cam(l) => l.look(at(self.from)).0, _ => self.ratio * at(self.from) } }
}

/// A link that is asked for, see [`Assembly::couple`](crate::Assembly::couple).
#[derive(Clone, Debug, PartialEq)]
pub struct Couple { pub from: Val, pub to: Val, pub ratio: f64, /** Without it everything stays where it is now. */ pub offset: Option<f64>, pub how: How, pub with: Vec<(Val, f64)>, pub name: String }
impl Couple {
    pub fn new(from: impl Into<Val>, to: impl Into<Val>, ratio: f64) -> Self { Self { from: from.into(), to: to.into(), ratio, offset: None, how: How::Plain, with: vec![], name: String::new() } }
    /// A cam that leads a number by a law.
    pub fn cam(from: impl Into<Val>, to: impl Into<Val>, law: Law) -> Self { Self { offset: Some(0.0), how: How::Cam(law), ..Self::new(from, to, 1.0) } }
    pub fn how(mut self, how: How) -> Self { self.how = how; self }
    pub fn with(mut self, v: impl Into<Val>, ratio: f64) -> Self { self.with.push((v.into(), ratio)); self }
    pub fn offset(mut self, o: f64) -> Self { self.offset = Some(o); self }
    pub fn name(mut self, n: impl Into<String>) -> Self { self.name = n.into(); self }
}

/// A joint that is asked for. What is left out is taken from how the two parts stand to each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub kind: Kind,
    pub a: Connector,
    pub b: Connector,
    pub name: String,
    /// Without it, whichever way the parts have to turn less.
    pub flip: Option<bool>,
    pub offset: f64,
    /// Without it 0, and for a rigid joint the nearest quarter turn.
    pub start: Option<f64>,
    pub values: [Value; 3],
}

impl Ask {
    pub fn name(mut self, name: impl Into<String>) -> Self { self.name = name.into(); self }
    /// The two z axes point against each other, or the same way.
    pub fn flip(mut self, flip: bool) -> Self { self.flip = Some(flip); self }
    pub fn offset(mut self, mm: f64) -> Self { self.offset = mm; self }
    pub fn start(mut self, degrees: f64) -> Self { self.start = Some(degrees); self }
    /// How far its first number may go, down and up.
    pub fn limits(self, lo: f64, hi: f64) -> Self { self.limits_of(0, Some(lo), Some(hi)) }
    /// The same for number `k`, or only one of both.
    pub fn limits_of(mut self, k: usize, lo: Option<f64>, hi: Option<f64>) -> Self { if let Some(v) = self.values.get_mut(k) { (v.lo, v.hi) = (lo, hi); } self }
    /// Holds its first number at `v`.
    pub fn drive(self, v: f64) -> Self { self.drive_of(0, v) }
    pub fn drive_of(mut self, k: usize, v: f64) -> Self { if let Some(o) = self.values.get_mut(k) { o.drive = Some(v); } self }
    /// Where its first number goes when it is sent home.
    pub fn rest(self, v: f64) -> Self { self.rest_of(0, v) }
    pub fn rest_of(mut self, k: usize, v: f64) -> Self { if let Some(o) = self.values.get_mut(k) { o.rest = Some(v); } self }
}

pub(crate) const NO_NUMBER: Said = say!("That is not a number.");
pub(crate) const TOO_FAR: Said = say!("That is too far.");
pub(crate) const COMP_GONE: Said = say!("That component is not there any more.");
pub(crate) const JOINT_GONE: Said = say!("That joint is not there any more.");
pub(crate) const LINK_GONE: Said = say!("That link is not there any more.");
pub(crate) const NO_VALUE: Said = say!("This joint has no such number.");

pub(crate) fn is_far(p: Vec3) -> bool { p.x.abs() > FAR || p.y.abs() > FAR || p.z.abs() > FAR }
/// Whether a point can be used at all.
pub(crate) fn check_point(p: Vec3) -> Result<(), Refusal> { if !p.is_finite() { Err(say(NO_NUMBER)) } else if is_far(p) { Err(say(TOO_FAR)) } else { Ok(()) } }

/// How fast one number of a joint makes another one go, for [`Assembly::link`](crate::Assembly::link).
pub mod ratio {
    use std::f64::consts::PI;
    /// Two gears by their teeth. They turn against each other.
    pub fn gears(from: u32, to: u32) -> f64 { -f64::from(from) / f64::from(to.max(1)) }
    /// A gear inside a ring gear, or two sprockets on a chain: both turn the same way.
    pub fn same_way(from: u32, to: u32) -> f64 { f64::from(from) / f64::from(to.max(1)) }
    /// Two pulleys on a belt by their diameters.
    pub fn belt(from: f64, to: f64) -> f64 { from / to }
    /// A gear of this pitch diameter that drives a rack: mm for each degree.
    pub fn rack(d: f64) -> f64 { PI * d / 360.0 }
}
