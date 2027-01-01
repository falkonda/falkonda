//! Processors that run their real program, cycle by cycle, beside a circuit.

mod arm;
mod avr;
pub mod ccmp;
mod central;
mod neighbour;
mod talk;
mod chip;
mod esp;
mod host;
mod otg;
mod load;
mod looks;
mod meter;
mod pico;
mod probe;
mod worn;

pub use arm::{Arm, ArmKept, Fault, Nrf, Stm32};
pub use avr::{Avr, Message, Model, Pin, Place, Reference, Source, Stop, Tones};
pub use central::{Address, Ask, Shown, Told};
pub use neighbour::Did;
pub use chip::{Chip, Core, Facts, Kept, Leg};
pub use esp::xtensa::run_bare as run_bare_xtensa;
pub use esp::{Esp, model::Model as EspModel, Frame, EspKept, EspKind};
pub use pico::{Pico, PicoKept};
pub use load::{Firmware, Trouble, open, read};
pub use looks::{Family, Register};
pub use probe::{Halt, Probe};
pub use meter::{Phase, Spent};
pub use worn::Worn;
