//! Robots as the simulators know them: URDF of ROS, SDF of Gazebo, MJCF of MuJoCo.
//!
//! All three say nearly the same, each in its own way: links that are heavy, what they look like and where they touch, and joints between
//! them. [`Robot`] is what they have in common. [`read`] makes one of a file, [`urdf::write`], [`sdf::write`] and [`mjcf::write`] make files
//! of it, and `asm` turns it into an assembly and back. Whatever a file says that has no place in here is told in [`Robot::notes`].
//!
//! In here everything is in metres, radians and kilograms, as in the files. The rest of the program has millimetres, degrees and grams.
#![deny(unsafe_code)]
#![allow(clippy::neg_cmp_op_on_partial_ord)] // !(a > b) is on purpose: it also catches what is no number

pub mod asm;
pub mod fit;
pub mod heavy;
pub mod mjcf;
pub mod pack;
pub mod recipe;
pub mod sdf;
pub mod skin;
pub mod urdf;
mod xml;

use ecad_say::{Said, say};
use app_joint::Place;
use kern_math::Vec3;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use heavy::Heavy;

/// Metres to millimetres.
pub const MM: f64 = 1000.0;

/// Which simulator a file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form { Urdf, Sdf, Mjcf }
impl Form {
    pub const ALL: [Self; 3] = [Self::Urdf, Self::Sdf, Self::Mjcf];
    pub fn end(self) -> &'static str { match self { Self::Urdf => "urdf", Self::Sdf => "sdf", Self::Mjcf => "xml" } }
    pub fn name(self) -> &'static str { match self { Self::Urdf => "URDF", Self::Sdf => "SDF", Self::Mjcf => "MJCF" } }
    /// What a text is, by its outermost word. An ending says little: files of MuJoCo end as all XML does.
    pub fn of(text: &str) -> Option<Self> {
        let mut t = text.trim_start_matches('\u{feff}');
        // what comes before it: the line about XML, comments, and the kind of document
        loop {
            t = t.trim_start();
            let end = if t.starts_with("<!--") { "-->" } else if t.starts_with("<?") || t.starts_with("<!") { ">" } else { break };
            t = &t[t.find(end)? + end.len()..];
        }
        let word: String = t.strip_prefix('<')?.chars().take_while(|c| c.is_alphanumeric()).collect();
        Some(match word.as_str() { "robot" => Self::Urdf, "sdf" | "gazebo" => Self::Sdf, "mujoco" => Self::Mjcf, _ => return None })
    }
}

/// A shape, around its own origin. Round ones stand along z.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Its whole length along each axis.
    Box([f64; 3]),
    Cylinder { r: f64, l: f64 },
    /// `l` is without the two round ends.
    Capsule { r: f64, l: f64 },
    Ball { r: f64 },
    /// Half of its length along each axis.
    Ellipsoid([f64; 3]),
    /// A file with triangles, and how much larger it is here than its numbers say.
    Mesh { file: PathBuf, scale: [f64; 3] },
}
/// Something of a link that has a shape: what is seen, or what touches.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    /// Where it is in the link.
    pub at: Place,
    pub shape: Shape,
    /// Red, green, blue and how solid it looks, each from 0 to 1.
    pub color: Option<[f64; 4]>,
    /// How well it grips, for what touches.
    pub grip: Option<f64>,
}
impl Piece { pub fn new(name: impl Into<String>, at: Place, shape: Shape) -> Self { Self { name: name.into(), at, shape, color: None, grip: None } } }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub name: String,
    pub heavy: Option<Heavy>,
    pub looks: Vec<Piece>,
    pub hits: Vec<Piece>,
    /// It is not in the file: it only stands between two joints that one link has in there.
    pub between: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fixed, Turn, Slide, Ball,
    /// Slides in the plane that is square to the axis, and turns in it.
    Plane,
    /// So many metres for each full turn, by the right hand.
    Screw { pitch: f64 },
    /// Nothing holds it.
    Free,
}
/// A joint holds a child link to its parent.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    pub kind: Kind,
    pub parent: usize,
    pub child: usize,
    /// Where the child is in its parent while the joint is at 0.
    pub at: Place,
    /// The axis, and a point on it, as seen from the child.
    pub axis: Vec3,
    pub on: Vec3,
    /// How far it goes, in radians or metres.
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    /// How strong and how fast it can be: Nm and radians a second, or N and metres a second.
    pub force: Option<f64>,
    pub speed: Option<f64>,
    /// What brakes it: with its speed, and always.
    pub damping: f64,
    pub rubs: f64,
    /// What a motor adds to it in kg m², or in kg.
    pub armature: f64,
    /// A spring pulls it to `rest`.
    pub spring: f64,
    pub rest: f64,
    /// It goes along with another one: which, how many times as far, and how much more.
    pub follows: Option<(usize, f64, f64)>,
}
impl Joint {
    pub fn new(name: impl Into<String>, kind: Kind, parent: usize, child: usize, at: Place) -> Self {
        Self { name: name.into(), kind, parent, child, at, axis: Vec3::Z, on: Vec3::ZERO, lo: None, hi: None, force: None, speed: None, damping: 0.0, rubs: 0.0, armature: 0.0, spring: 0.0, rest: 0.0, follows: None }
    }
    /// How many numbers say where it stands.
    pub fn free(&self) -> usize { match self.kind { Kind::Fixed | Kind::Free => 0, Kind::Turn | Kind::Slide | Kind::Screw { .. } => 1, Kind::Ball | Kind::Plane => 3 } }
    /// How the child is moved in itself when the joint stands at `q`: before `at`, as seen from the child at 0. A ball takes a turn about x, y
    /// and z of the child, one after the other.
    pub fn moved(&self, q: &[f64]) -> Place {
        let v = |i: usize| q.get(i).copied().unwrap_or(0.0);
        let turned = |a: Vec3, r: f64| Place::turned(self.on, a, r.to_degrees()).unwrap_or(Place::HOME);
        let axis = self.axis.normalized().unwrap_or(Vec3::Z);
        let shifted = |by: Vec3| Place { at: by, ..Place::HOME };
        match self.kind {
            Kind::Fixed | Kind::Free => Place::HOME,
            Kind::Turn => turned(axis, v(0)),
            Kind::Slide => shifted(axis * v(0)),
            Kind::Screw { pitch } => turned(axis, v(0)).then(&shifted(axis * (pitch * v(0) / std::f64::consts::TAU))),
            Kind::Ball => turned(Vec3::Z, v(2)).then(&turned(Vec3::Y, v(1))).then(&turned(Vec3::X, v(0))),
            Kind::Plane => { let (x, y) = beside(axis); turned(axis, v(2)).then(&shifted(x * v(0) + y * v(1))) }
        }
    }
}
/// Two directions square to this one and to each other.
pub fn beside(axis: Vec3) -> (Vec3, Vec3) { let x = axis.any_perp().unwrap_or(Vec3::X); (x, axis.cross(x)) }

/// What turns a joint.
#[derive(Clone, Debug, PartialEq)]
pub struct Motor {
    pub name: String,
    pub joint: usize,
    pub does: Drives,
    /// How far it turns for one of the joint.
    pub gear: f64,
    /// What it may be told, and how strong it is.
    pub told: Option<[f64; 2]>,
    pub force: Option<[f64; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drives {
    /// It pushes as hard as it is told.
    Force,
    /// It goes where it is told: by how much for each radian it is off, and how much its speed brakes it.
    Place { kp: f64, kv: f64 },
    /// It goes as fast as it is told.
    Speed { kv: f64 },
}

/// What holds two links together beside the joints that make the tree, as in a parallel gripper.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub name: String,
    pub a: usize,
    pub b: usize,
    /// The place of it, as seen from both.
    pub at: [Place; 2],
    /// Turned the same way too, or only in one point.
    pub firm: bool,
    /// The joint that it is, where the file knows that. Both sides turn about z of `at` then.
    pub turns: bool,
}

/// Where all joints stand, with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Stance { pub name: String, pub at: Vec<(usize, Vec<f64>)> }

/// A joint that stands where several others want it: each by its ratio, and `plus` on top.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie { pub to: usize, pub of: Vec<(usize, f64)>, pub plus: f64 }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Robot {
    pub name: String,
    pub links: Vec<Link>,
    pub joints: Vec<Joint>,
    pub motors: Vec<Motor>,
    pub loops: Vec<Loop>,
    pub stances: Vec<Stance>,
    /// Where the links without a parent stand in the world. What is not in here stands at its origin.
    pub stands: HashMap<usize, Place>,
    /// Links without a parent that nothing holds: they fall and walk.
    pub loose: Vec<usize>,
    /// Files that lie on no disk: their names, and what is in them.
    pub made: Vec<(PathBuf, Vec<u8>)>,
    /// Joints that several others move together, as in a differential.
    pub ties: Vec<Tie>,
    /// Links that go through each other.
    pub apart: Vec<(usize, usize)>,
    /// What of the file is not here, in sentences.
    pub notes: Vec<Said>,
}

impl Robot {
    pub fn link(&self, name: &str) -> Option<usize> { self.links.iter().position(|l| l.name == name) }
    pub fn joint(&self, name: &str) -> Option<usize> { self.joints.iter().position(|j| j.name == name) }
    /// The joint that holds a link.
    pub fn holds(&self, link: usize) -> Option<usize> { self.joints.iter().position(|j| j.child == link) }
    /// The links that hang on nothing.
    pub fn roots(&self) -> Vec<usize> { let mut held = vec![false; self.links.len()]; for j in &self.joints { held[j.child] = true; } (0..held.len()).filter(|i| !held[*i]).collect() }
    /// All links, each one after its parent. What only hangs on itself is left out.
    pub fn order(&self) -> Vec<usize> {
        let mut below: Vec<Vec<usize>> = vec![vec![]; self.links.len()];
        for j in &self.joints { below[j.parent].push(j.child); }
        let mut out = self.roots();
        let mut i = 0;
        while i < out.len() { out.extend(&below[out[i]]); i += 1; }
        out
    }
    pub fn mass(&self) -> f64 { self.links.iter().filter_map(|l| l.heavy).map(|h| h.mass).sum() }
    /// All numbers of the joints at 0, for [`Robot::places`].
    pub fn zero(&self) -> Vec<Vec<f64>> { self.joints.iter().map(|j| vec![0.0; j.free()]).collect() }
    /// Sets the ones that go along with others.
    pub fn along(&self, q: &mut [Vec<f64>]) {
        // one may follow another that follows
        for _ in 0..self.joints.len().min(8) { for (i, j) in self.joints.iter().enumerate() { if let Some((of, by, plus)) = j.follows && let Some(v) = q[of].first().copied() { if let Some(o) = q[i].first_mut() { *o = v * by + plus; } } } for t in &self.ties { let v = t.plus + t.of.iter().map(|(j, by)| by * q[*j].first().copied().unwrap_or(0.0)).sum::<f64>(); if let Some(o) = q[t.to].first_mut() { *o = v; } } }
    }
    /// Whether others say where this joint stands.
    pub fn follows(&self, joint: usize) -> bool { self.joints[joint].follows.is_some() || self.ties.iter().any(|t| t.to == joint) }
    /// What a kind of file says that knows no joint which several others move.
    pub(crate) fn untied(&self, say: &mut Vec<Said>) { for t in &self.ties { say.push(say!("{} is moved by {} together. Only MuJoCo knows that, so it moves by itself here.", self.joints[t.to].name, t.of.iter().map(|o| self.joints[o.0].name.as_str()).collect::<Vec<_>>().join(" and "))); } }
    /// Where every link is in the world.
    pub fn places(&self, q: &[Vec<f64>]) -> Vec<Place> {
        let mut at = vec![Place::HOME; self.links.len()];
        let held: HashMap<usize, usize> = self.joints.iter().enumerate().map(|(i, j)| (j.child, i)).collect();
        for l in self.order() {
            at[l] = match held.get(&l) {
                Some(&i) => { let j = &self.joints[i]; j.moved(&q[i]).then(&j.at).then(&at[j.parent]) }
                None => self.stands.get(&l).copied().unwrap_or(Place::HOME),
            };
        }
        at
    }
    /// What makes it no robot, in one sentence.
    pub fn check(&self) -> Result<(), Said> {
        if self.links.is_empty() { return Err(say!("there is no link in it")); }
        let mut held = vec![false; self.links.len()];
        for j in &self.joints {
            if j.parent == j.child { return Err(say!("the joint {} holds {} to itself", j.name, self.links[j.child].name)); }
            if std::mem::replace(&mut held[j.child], true) { return Err(say!("{} hangs on two joints at once", self.links[j.child].name)); }
            let ok = j.at.at.is_finite() && j.at.turn.iter().all(|v| v.is_finite()) && j.axis.is_finite() && j.on.is_finite();
            if !ok { return Err(say!("the place of the joint {} is no number", j.name)); }
        }
        if self.order().len() != self.links.len() { return Err(say!("some of its links only hang on each other")); }
        Ok(())
    }
    /// What is in a file of it.
    pub fn bytes(&self, file: &Path) -> Result<Vec<u8>, Said> { match self.made.iter().find(|m| m.0 == file) { Some(m) => Ok(m.1.clone()), None => std::fs::read(file).map_err(|e| Said::known(e.to_string())) } }
    /// How strong a joint is: what is said of it, or else what its motors can do.
    pub fn strength(&self, joint: usize) -> Option<f64> {
        let most = |r: Option<[f64; 2]>| r.map(|r| r[0].abs().max(r[1].abs()));
        self.joints[joint].force.or_else(|| self.motors.iter().filter(|m| m.joint == joint).filter_map(|m| Some(most(m.force).or_else(|| if m.does == Drives::Force { most(m.told) } else { None })? * m.gear.abs())).reduce(|a, b| a + b)).filter(|f| *f > 0.0)
    }
    /// Links that turn as nothing real can are put right, as MuJoCo and Gazebo refuse them.
    pub(crate) fn mend(&mut self, say: &mut Vec<Said>) {
        let mut names = vec![];
        for l in &mut self.links { if let Some(h) = l.heavy.and_then(|h| h.mended()) { l.heavy = Some(h); names.push(l.name.clone()); } }
        if let Some(n) = names.first() { say.push(if names.len() == 1 { say!("The inertia of {n} is one that nothing real can have, so it was put right.") } else { say!("The inertia of {} links, such as {n}, is one that nothing real can have, so it was put right.", names.len()) }); }
    }
    /// A name that no other link has.
    pub(crate) fn free_link(&self, base: &str) -> String { free(base, |n| self.link(n).is_some()) }
    pub(crate) fn free_joint(&self, base: &str) -> String { free(base, |n| self.joint(n).is_some()) }
    pub(crate) fn note(&mut self, s: impl Into<Said>) { let s = s.into(); if !self.notes.contains(&s) { self.notes.push(s); } }
}
pub(crate) fn free(base: &str, taken: impl Fn(&str) -> bool) -> String { if !taken(base) { return base.into(); } (2..).map(|i| format!("{base}_{i}")).find(|n| !taken(n)).unwrap_or_default() }

/// Reads a robot of any of the three kinds.
pub fn read(path: &Path) -> Result<Robot, Said> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let t = String::from_utf8_lossy(&b).into_owned();
    let mut r = match Form::of(&t) {
        Some(Form::Urdf) => urdf::read(&t, path)?,
        Some(Form::Sdf) => sdf::read(&t, path)?,
        Some(Form::Mjcf) => mjcf::read(path)?,
        None => return Err(say!("it is no robot: it begins neither with robot, nor with sdf, nor with mujoco")),
    };
    if r.name.trim().is_empty() { r.name = path.file_stem().map_or_else(|| ecad_say::word!("Robot").to_string(), |s| s.to_string_lossy().into_owned()); }
    r.check()?;
    Ok(r)
}
/// The same without a folder around it, for a text alone.
pub fn read_text(t: &str) -> Result<Robot, Said> {
    let here = Path::new("");
    let r = match Form::of(t) { Some(Form::Urdf) => urdf::read(t, here)?, Some(Form::Sdf) => sdf::read(t, here)?, Some(Form::Mjcf) => mjcf::read_text(t, here)?, None => return Err(say!("it is no robot")) };
    r.check()?;
    Ok(r)
}

impl Robot {
    /// The same with only joints of one number: a ball becomes three hinges, one after the other, a joint in a plane two sliders and a
    /// hinge, a screw a hinge and a slider that follows it. The links between are almost nothing, but not nothing: no simulator takes that.
    pub fn simple(&self, ball: bool, plane: bool, screw: bool) -> Self {
        let mut r = self.clone();
        for i in 0..self.joints.len() {
            let j = self.joints[i].clone();
            let axis = j.axis.normalized().unwrap_or(Vec3::Z);
            let (x, y) = beside(axis);
            let steps: Vec<(Kind, Vec3, &str)> = match j.kind {
                Kind::Ball if ball => vec![(Kind::Turn, Vec3::X, "_x"), (Kind::Turn, Vec3::Y, "_y"), (Kind::Turn, Vec3::Z, "")],
                Kind::Plane if plane => vec![(Kind::Slide, x, "_x"), (Kind::Slide, y, "_y"), (Kind::Turn, axis, "")],
                Kind::Screw { .. } if screw => vec![(Kind::Turn, axis, ""), (Kind::Slide, axis, "_way")],
                _ => continue,
            };
            let last = steps.len() - 1;
            let (mut parent, mut at) = (j.parent, j.at);
            for (k, (kind, axis, end)) in steps.into_iter().enumerate() {
                let child = if k == last { j.child } else {
                    let name = r.free_link(&format!("{}{}", self.links[j.child].name, ["_a", "_b"][k.min(1)]));
                    r.links.push(Link { name, heavy: Some(NOTHING.moved(&Place { at: j.on, ..Place::HOME })), between: true, ..Link::default() });
                    r.links.len() - 1
                };
                let name = if end.is_empty() { j.name.clone() } else { r.free_joint(&format!("{}{end}", j.name)) };
                let one = Joint { kind, parent, child, at, axis, lo: None, hi: None, follows: None, armature: j.armature, damping: j.damping, rubs: j.rubs, ..Joint::new(name, kind, parent, child, at) };
                let mut one = Joint { on: j.on, ..one };
                // the one that keeps the name keeps its number, too, so motors and others still find it
                if let Kind::Screw { pitch } = j.kind { if k == 0 { (one.lo, one.hi, one.force, one.speed, one.follows) = (j.lo, j.hi, j.force, j.speed, j.follows); } else { (one.damping, one.rubs, one.armature) = (0.0, 0.0, 0.0); one.follows = Some((i, pitch / std::f64::consts::TAU, 0.0)); } }
                if end.is_empty() { r.joints[i] = one; } else { r.joints.push(one); }
                (parent, at) = (child, Place::HOME);
            }
        }
        r
    }
}
/// A tenth of a gram, as large as a fingertip. Its number is odd, so that nobody else has it by chance.
const NOTHING: Heavy = Heavy { mass: 1.0203e-4, middle: Vec3::ZERO, about: [1.0203e-8, 1.0203e-8, 1.0203e-8, 0.0, 0.0, 0.0] };

#[cfg(test)]
mod tests;
