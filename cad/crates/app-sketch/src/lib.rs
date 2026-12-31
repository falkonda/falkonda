//! 2D sketches: lines, circles and arcs held together by constraints and sizes, solved while you drag.
//!
//! A [`Sketch`] is plain data. It holds points, the things drawn between them, and what holds these; a point that two things share is
//! one point. The crate knows nothing of screens, files or solids. All lengths are in mm, angles in degrees, y points up, and arcs
//! run counter-clockwise from their first end to their second.
//!
//! ```
//! use app_sketch::*;
//!
//! // a box with one corner at the origin, 40 mm wide
//! let mut s = Sketch::new();
//! let shape = s.rect(PointId::ORIGIN, [30.0, 20.0])?;
//! let (bottom, corner) = (shape.ents[0], shape.pts[2]);
//! s.add(ConKind::Len(bottom).value(40.0))?;
//!
//! // only its height is still loose
//! assert_eq!(s.state().free, 1);
//! assert_eq!(s.ways()[0].say, "The top side can slide up and down");
//!
//! // pulled at the corner it grows, and stays as wide as it is
//! let mut drag = Drag::point(corner);
//! assert!(drag.step(&mut s, Point2::new(70.0, 33.0)).ok);
//! assert!(s.point(corner).unwrap().dist(Point2::new(40.0, 33.0)) < 1e-3);
//!
//! // what cannot be is refused in words, and changes nothing
//! let no = s.add(ConKind::Len(shape.ents[2]).value(50.0)).unwrap_err();
//! assert_eq!(no.why, "This is already 40, because of length 40, level lines and upright lines. Change one of them instead.");
//!
//! // the closed area, ready to be made solid
//! assert!((s.regions().list[0].area - 40.0 * 33.0).abs() < 0.1);
//! # Ok::<(), Refusal>(())
//! ```
//!
//! # What there is
//! - Drawing: [`Sketch::line`], [`circle`](Sketch::circle), [`arc`](Sketch::arc), [`rect`](Sketch::rect), [`slot`](Sketch::slot),
//!   [`polygon`](Sketch::polygon), with [`snap`](Sketch::snap) for the next place and [`guess`](Sketch::guess) for what was meant.
//! - Changing: [`Sketch::fillet`], [`bevel`](Sketch::bevel), [`corner`](Sketch::corner), [`extend`](Sketch::extend), [`split`](Sketch::split), [`trim`](Sketch::trim), [`offset`](Sketch::offset), [`mirror`](Sketch::mirror), [`shift`](Sketch::shift), [`remove`](Sketch::remove).
//! - Holding: [`Sketch::add`] for a constraint, [`set`](Sketch::set) for a new number, [`measure`](Sketch::measure).
//! - Moving: [`Drag`] for the pointer, one object from pressing the button to letting go.
//! - Looking: [`Sketch::state`] tells what is loose and what clashes, [`ways`](Sketch::ways) how it can still move, and [`Follow`] shows
//!   that. [`regions`](Sketch::regions) finds the closed areas.
//! - Keeping: [`Sketch::to_text`] and [`from_text`](Sketch::from_text).
//!
//! Everything that can say no gives a [`Refusal`]: a sentence for the user, and who is in the way. [`WaysJob`] and [`GuessJob`] do the
//! two long ones in bites. All types can go to another thread.
//!
//! # How solving works
//! Every coordinate and every radius is an unknown, every constraint one or two equations in mm. The plain ones (level, together, a
//! diameter …) are taken out first by writing one unknown as another. The rest falls into parts that do not touch, and each part is moved
//! the least possible way onto its constraints. A drag is a strong but soft pull along what the constraints leave free, so the held spot may
//! stay a thousandth of a mm beside the pointer.
//!
//! Some constraints have two answers (left or right of a line, inside or outside a circle). Which one is meant is kept in
//! [`Constraint::side`], so a shape never turns into its mirror image.

#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(a > b)` is on purpose: it also says no to what is not a number

mod beside;
mod bites;
mod change;
mod clash;
mod corner;
mod cross;
mod curve;
mod drag;
mod edit;
mod equations;
mod follow;
mod geom;
#[doc(hidden)]
pub mod inside;
mod guess;
mod linear;
mod model;
mod names;
mod reduce;
mod regions;
pub mod rib;
mod shapes;
mod shift;
mod snap;
mod solve;
mod state;
mod tell;
mod text;
mod ways;
mod wall;
mod wide;
mod words;

pub use beside::Beside;
pub use change::Trimmed;
pub use corner::{Bevel, Other, Reached};
pub use drag::Drag;
pub use edit::Added;
pub use follow::Follow;
pub use curve::Recipe;
pub use geom::{Exact, Free, Piece, area, inside as within, meets};
pub use guess::{Guess, GuessJob};
pub use kern_math::Point2;
pub use regions::{Gap, Outline, Region, Regions, Side};
pub use model::{Ask, Axis, ConId, ConKind, Constraint, Drawn, Entity, EntityId, FAR, Place, PointId, Sketch, Span, Spline};
pub use names::Names;
pub use shapes::Made;
pub use shift::{Shift, Shifted};
pub use snap::{Draw, Hold, Pen, Placed, Ref, Snap};
pub use solve::Solved;
pub use state::State;
pub use wall::{Flank, wall};
pub use ways::{Motion, Way, WaysJob};
pub use words::Refusal;
