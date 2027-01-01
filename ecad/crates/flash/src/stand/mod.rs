//! Stand-ins for what nobody here has on the table: a probe, a port, and a board behind them. They are made from the
//! published protocols, and behind them runs the same chip as on the simulated board. Whoever tries the app without a
//! board gets them too.

pub mod board;
#[cfg(unix)]
mod esp;
mod loader;
mod plug;
pub mod probe;
mod tap;
mod wire;

pub use board::{Board, Faults};
#[cfg(unix)]
pub use esp::StandInEsp;
pub use loader::{End, StandInPort};
pub use plug::{StandInJtag, StandInPlug};
pub use probe::{Shared, StandInProbe, lock};
