//! How two parts drive each other, read off their true shapes: gears by their teeth, belts by their wheels, a rack by its pitch and a cam by
//! the way its outline pushes the follower.
//!
//! Which numbers of which joints move the two parts comes from `app-joint` ([`Assembly::pairs`](app_joint::Assembly::pairs)). Here the
//! parts are cut across the axis and looked at. Nothing is asked: every number is found, said with its reason, and can be changed after.
pub mod cam;
pub mod find;
pub mod teeth;
pub mod view;

pub use find::{Offer, Sort, Wheels, offers};
pub use teeth::Teeth;
pub use view::{Body, View};
