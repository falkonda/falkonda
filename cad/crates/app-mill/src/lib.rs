//! Milling: from a part to the G-code of a machine, and an honest answer to whether it will work.
//!
//! `plan` lays the part into a block, chooses tools and makes their ways. `gcode` writes them for the control. `read` reads that text again
//! without knowing the writer, and `sim` runs it on a simulated block: into the part, through the block, holder, jaws, and what is left at the
//! end. `check` says it in words. Nobody has milled with it yet.
pub mod block;
mod check;
mod film;
mod lay;
pub mod clear;
pub mod cutter;
pub mod form;
mod gcode;
mod plan;
mod read;
mod sim;
mod skin;
mod tools;
mod way;
#[cfg(test)]
mod tests;

pub use app_print::{Grade, Watch, hours};
pub use check::{Check, Fix, NEW, Work, checks, into, make, numbered, sheet};
pub use film::{Film, Now, Roll, Scene, Skin};
pub use lay::{Lay, lays, over, quarter, rank};
pub use form::{AS_DRAWN, Place, Shape, after, at, reach};
pub use gcode::{File, out, plain, tools as used, write, zero_say};
pub use plan::{Hold, Job, Note, OVER, Op, Pick, Plan, Side, Step, Zero, plan};
pub use read::{Did, Wrong, read};
pub use sim::{Fault, Found, Report, Spot, Way, simulate};
pub use tools::{Control, Held, Kind, MACHINES, Machine, Run, STUFFS, Stuff, POINT, TIP, Tool, drawer, least_deep, machine, machines, num, run, stuff};
pub use way::{Go, Move, Tab, trace};
