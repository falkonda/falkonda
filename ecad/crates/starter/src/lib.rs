//! From a finished schematic to a program that builds: the pins of the processor with their names from the nets, what
//! each of them does, the chips on the buses with their addresses, and a loop that tries every part once. In Rust,
//! Arduino and MicroPython, and as an overlay for Zephyr.

mod address;
mod brain;
mod circuit;
mod plan;

pub use brain::{Brain, Esp, Family, Pin};
pub use plan::{Bus, Device, Job, Plan, Pull, Trouble, Use, brains, plan};
