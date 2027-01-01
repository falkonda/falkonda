//! What every way to a chip can do, whatever lies between: say who is there, read, write, let it run.

use crate::load::Load;
use crate::trouble::{Done, Trouble};

/// Bytes and the address of the first one.
pub type Piece = (u32, Vec<u8>);

/// Who answers at the other end.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Found {
    /// As its data sheet calls it, or as near as it tells.
    pub name: String,
    /// Bytes of its flash, if it says so.
    pub flash: Option<u32>,
    /// A number that no other chip has.
    pub number: Option<String>,
}

/// What is done just now.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Step {
    Connect,
    Unlock,
    Read,
    Erase,
    Write,
    Check,
    Start,
    /// Its files in Python go over the serial port.
    Files,
}

impl Step {
    /// For somebody who waits.
    pub fn says(self) -> &'static str {
        match self {
            Step::Connect => "Connecting",
            Step::Unlock => "Unlocking",
            Step::Read => "Reading what is on it",
            Step::Erase => "Erasing",
            Step::Write => "Writing",
            Step::Check => "Checking",
            Step::Start => "Starting",
            Step::Files => "Putting the Python files on it",
        }
    }
}

/// Tells how far it is, as a part of the step. Gives false if somebody wants it to stop.
pub type Tell<'a> = &'a mut dyn FnMut(Step, f32) -> bool;

/// Says how far it is, and stops if somebody wants that.
pub(crate) fn tell(to: &mut dyn FnMut(Step, f32) -> bool, step: Step, done: usize, all: usize) -> Done<()> {
    if to(step, done as f32 / all.max(1) as f32) { Ok(()) } else { Err(Trouble::Stopped { is_half: false }) }
}

/// A chip at the other end of a probe, a serial port or a USB cable.
pub trait Link {
    fn found(&self) -> &Found;

    /// Everything that is in its flash, without what is empty at the end.
    fn read(&mut self, tell: Tell) -> Done<Vec<Piece>>;

    /// Erases what it needs, writes, and reads it back. What was not in the program and not in the way stays.
    fn write(&mut self, load: &Load, tell: Tell) -> Done<()>;

    /// Lets the program run from its begin.
    fn start(&mut self) -> Done<()>;

    /// Opens a chip that is locked. Everything on it is gone after that.
    fn unlock(&mut self, _: Tell) -> Done<()> {
        Ok(())
    }

    /// A look into the memory while the program runs, if this way can do that.
    fn look(&mut self) -> Option<&mut dyn Look> {
        None
    }
}

/// Reads the memory of a chip whose program runs on.
pub trait Look {
    /// So many bytes from an address on.
    fn peek(&mut self, at: u32, count: u32) -> Done<Vec<u8>>;
}

/// Takes what is empty away at the end.
pub(crate) fn trimmed(mut bytes: Vec<u8>) -> Vec<u8> {
    let used = bytes.iter().rposition(|b| *b != 0xFF).map_or(0, |k| k + 1);
    bytes.truncate(used.next_multiple_of(4).min(bytes.len()));
    bytes
}

/// Where two differ first, if they do.
pub(crate) fn compare(at: u32, wanted: &[u8], found: &[u8]) -> Done<()> {
    match wanted.iter().zip(found).position(|(a, b)| a != b) {
        Some(k) => Err(Trouble::Differs { at: at + k as u32, wanted: wanted[k], found: found[k] }),
        None => Ok(()),
    }
}
