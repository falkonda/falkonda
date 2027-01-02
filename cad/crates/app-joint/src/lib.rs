//! Components held together by joints, solved exactly and dragged in real time.
//!
//! An [`Assembly`] is plain data: [`Component`]s, each with a [`Place`], [`Joint`]s between two [`Connector`]s on them, and [`Link`]s that
//! tie the numbers of joints together like gears. Everything else is a question to it or a change of it:
//!
//! - [`Assembly::add`] puts a joint in and brings the parts together, [`Assembly::guess`] proposes which kind is meant.
//! - [`Assembly::solve`] brings everything to where all joints hold, [`Assembly::state`] says what is loose and what contradicts, and
//!   [`Assembly::ways`] tells every way in which things can still move, each with a small motion to show.
//! - A [`Drag`] lives from pressing the mouse button to letting it go.
//! - [`Assembly::drive`] sets a number, [`Assembly::range`] says how far it can go, [`Assembly::motion`] works out a motion over time.
//! - [`Assembly::reach`] finds the joints for a place of the hand, [`Assembly::reachable`] all the places it can get to.
//! - [`Assembly::to_text`] and [`Assembly::from_text`] save and load.
//!
//! Lengths are in mm and angles in degrees. Whatever cannot be done is refused with a [`Refusal`] that says why in one sentence and names
//! the joints, and the assembly is then as it was before.
//!
//! ```
//! use app_joint::*;
//!
//! // a door in its frame, and the frame stands on the ground
//! let mut a = Assembly::new();
//! let (frame, door) = (a.part("Frame"), a.part("Door"));
//! a.set_ground(frame, true)?;
//!
//! // a hinge: each side says where it is and along which axis
//! let up = Vec3::Z;
//! let hinge = Kind::Turning.between(Connector::along(frame, Vec3::new(10.0, 0.0, 0.0), up), Connector::along(door, Vec3::ZERO, up));
//! let hinge = a.add(hinge.name("Hinge").limits(0.0, 110.0))?.id;
//! assert_eq!(a.ways()[0].say, "The door can turn 110° further.");
//!
//! // pulled at its handle until it stands at a right angle
//! let mut drag = Drag::new(door, Vec3::new(90.0, 0.0, 40.0));
//! let step = drag.step(&mut a, Vec3::new(10.0, 80.0, 40.0));
//! assert!(step.ok && step.off < 1e-6);
//! assert!((a.joint(hinge).unwrap().now() - 90.0).abs() < 1e-6);
//!
//! // set to a number, and to one that is too large
//! a.drive(hinge, 30.0)?;
//! assert_eq!(a.drive(hinge, 130.0).unwrap_err().why, "130° is above its upper limit of 110°.");
//! assert!((a.joint(hinge).unwrap().now() - 30.0).abs() < 1e-9);
//! # Ok::<(), Refusal>(())
//! ```
#![deny(unsafe_code)]
#![allow(clippy::neg_cmp_op_on_partial_ord)] // !(a > b) is on purpose: it also catches what is no number

mod assembly;
mod clash;
mod close;
mod dense;
mod drag;
mod drive;
mod fit;
mod law;
mod lead;
mod look;
mod gear;
mod many;
mod mech;
mod model;
mod net;
mod numbers;
mod pose;
mod pull;
mod reach;
mod ride;
mod solve;
mod sparse;
mod state;
mod table;
mod text;
mod thread;
mod ways;
mod words;

pub use assembly::{Assembly, Tree};
pub use drag::{Drag, Dragged, Target};
pub use drive::{Leg, Range, Shot, Track};
pub use gear::{Moves, Pair};
pub use fit::{Added, Fit, Guess};
pub use model::{Ask, CompId, Component, Connector, Couple, FAR, How, Joint, JointId, Kind, Link, LinkId, Taken, Unit, Val, Value, ratio};
pub use law::Law;
pub use pose::Place;
pub use reach::{Aim, Reached, Space};
pub use ride::{Ride, Swing};
pub use solve::Solved;
pub use state::State;
pub use ways::{Follow, Way};
pub use words::{Miss, Refusal};

pub use kern_math::{Frame, Point3, Vec3};

/// What the README shows has to work too.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
