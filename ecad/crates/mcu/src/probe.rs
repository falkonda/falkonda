//! What a debugger asks of a processor: to stand still before an instruction, to go on by one, to say when a place in
//! its memory has changed. Nothing of it changes what the program does or when.
//!
//! It is a part of the processor, so it goes back to an earlier moment together with it.

use std::sync::Arc;

/// Why a processor stands still. The address is that of the next instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Halt {
    /// It got to a place where it should stop.
    Place,
    /// It did the one step that it should.
    Step,
    /// What is at this address has changed.
    Changed(u32),
    /// The program itself asks for a debugger, with an instruction for that.
    Program,
}

/// Where a step is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Step {
    #[default]
    No,
    /// The instruction at this place, with this stack, isn't done yet. An interrupt may come before it.
    Wants(u32, u32),
    /// It is done, and the next one is where it ends.
    Ends,
    /// An interrupt came right behind it. The step ends when the program is back here, with this stack.
    Back(u32, u32),
}

/// What a debugger has asked for.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    /// Somebody may ask for something. Without that nothing is looked at.
    pub is_on: bool,
    /// Runs on over all of it, to see what comes behind.
    is_passing: bool,
    /// Addresses of instructions, in ascending order.
    stops: Arc<[u32]>,
    /// The same, asked for by somebody else, so that two don't undo each other's.
    own: Arc<[u32]>,
    /// Addresses and how many bytes from there, and what was in them.
    watched: Arc<[(u32, u32)]>,
    seen: Vec<u8>,
    /// Which of its processors steps, and the addresses that belong to the same step.
    step: Step,
    which: usize,
    range: (u32, u32),
    /// Where it stood last, so that it goes on from there.
    stood: Option<(usize, u64, u32)>,
    /// Why it stands, and which of its processors.
    pub why: Option<(usize, Halt)>,
    /// The instruction that each of its processors ran last, and which of them was the last one.
    ran: [u32; 2],
    last: usize,
}

/// Where a processor is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct At {
    pub which: usize,
    pub now: u64,
    pub pc: u32,
    pub stack: u32,
}

impl Probe {
    /// Stops before the instructions at these addresses, and no others.
    pub fn stop_at(&mut self, mut places: Vec<u32>) {
        places.sort_unstable();
        places.dedup();
        self.stops = places.into();
    }

    pub fn stops(&self) -> &[u32] {
        &self.stops
    }

    /// Stops before these instructions as well. For the window or the command, beside a debugger.
    pub fn stop_also_at(&mut self, mut places: Vec<u32>) {
        places.sort_unstable();
        places.dedup();
        self.own = places.into();
    }

    /// What [`Probe::stop_also_at`] was told.
    pub fn own(&self) -> &[u32] {
        &self.own
    }

    /// Takes over what another one was asked to stop at.
    pub fn stop_like(&mut self, old: &Probe) {
        (self.is_on, self.stops, self.own) = (old.is_on, old.stops.clone(), old.own.clone());
    }

    /// A debugger is gone. What the window asked for stays.
    pub fn release(&mut self) {
        self.stops = Arc::default();
        self.is_on = !self.own.is_empty();
        self.run();
    }

    /// Stops when one of these pieces of memory has changed. `seen` is what is in all of them now.
    pub(crate) fn watch(&mut self, places: Vec<(u32, u32)>, seen: Vec<u8>) {
        (self.watched, self.seen) = (places.into(), seen);
    }

    pub fn watched(&self) -> &[(u32, u32)] {
        &self.watched
    }

    /// Runs over everything that would stop it, or no longer.
    pub fn pass(&mut self, is_passing: bool) {
        self.is_passing = is_passing;
    }

    /// The instruction that a processor ran last.
    pub fn ran(&self, which: usize) -> u32 {
        self.ran[which & 1]
    }

    /// Which of its processors ran last.
    pub fn last(&self) -> usize {
        self.last
    }

    pub(crate) fn has_run(&mut self, which: usize, pc: u32) {
        self.last = which & 1;
        self.ran[self.last] = pc;
    }

    /// Goes on, and stands again after one instruction, or once it leaves these addresses.
    pub(crate) fn step(&mut self, at: At, range: (u32, u32)) {
        (self.step, self.which, self.range) = (Step::Wants(at.pc, at.stack), at.which, range);
    }

    /// Goes on, up to the next place to stop at.
    pub fn run(&mut self) {
        self.step = Step::No;
    }

    /// Whether each instruction has to be looked at by itself.
    pub(crate) fn is_close(&self) -> bool {
        self.is_on && !self.is_passing && (self.step != Step::No || !self.watched.is_empty())
    }

    /// Whether it would stop at an address. The one where it is now isn't meant.
    pub(crate) fn is_stop(&self, pc: u32) -> bool {
        self.stops.binary_search(&pc).is_ok() || self.own.binary_search(&pc).is_ok()
    }

    /// Whether what is watched has to be compared now.
    pub(crate) fn watches(&self) -> bool {
        !self.watched.is_empty() && !self.is_passing
    }

    /// An interrupt comes before the next instruction.
    pub(crate) fn interrupted(&mut self, at: At) {
        if self.step == Step::Ends && self.which == at.which {
            self.step = Step::Back(at.pc, at.stack);
        }
    }

    /// Whether it stands still before the instruction that comes now. `new` is what is in the memory that is watched, if
    /// that has to be compared, and `asks` whether that instruction asks for a debugger.
    pub(crate) fn stands(&mut self, at: At, new: Option<Vec<u8>>, asks: bool) -> bool {
        let here = (at.which, at.now, at.pc);
        let mut why = None;
        if !self.is_passing {
            if self.which == at.which {
                if let Step::Back(pc, stack) = self.step
                    && (pc, stack) == (at.pc, at.stack)
                {
                    self.step = Step::Ends;
                }
                match self.step {
                    Step::Wants(pc, stack) if (pc, stack) == (at.pc, at.stack) => self.step = Step::Ends,
                    Step::Ends if !(self.range.0..self.range.1).contains(&at.pc) => why = Some(Halt::Step),
                    _ => {}
                }
            }
            if self.stood != Some(here) {
                if asks {
                    why = Some(Halt::Program);
                }
                if self.is_stop(at.pc) {
                    why = Some(Halt::Place);
                }
            }
            if let Some(new) = new.filter(|new| *new != self.seen) {
                let first = new.iter().zip(&self.seen).position(|(a, b)| a != b).unwrap_or(0) as u32;
                let mut left = first;
                let place = self.watched.iter().find(|w| {
                    let is_in = left < w.1;
                    left = left.saturating_sub(if is_in { 0 } else { w.1 });
                    is_in
                });
                why = Some(Halt::Changed(place.map_or(0, |w| w.0)));
                self.seen = new;
            }
        }
        match why {
            Some(why) => {
                (self.stood, self.why, self.step) = (Some(here), Some((at.which, why)), Step::No);
                true
            }
            None => {
                self.has_run(at.which, at.pc);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now: u64, pc: u32, stack: u32) -> At {
        At { which: 0, now, pc, stack }
    }

    #[test]
    fn a_step_goes_over_interrupts() {
        let mut p = Probe { is_on: true, ..Probe::default() };
        p.step(at(5, 0x100, 80), (0, 0));
        // One that waits already comes first.
        p.interrupted(at(5, 0x100, 80));
        assert!(!p.stands(at(6, 0x900, 48), None, false));
        assert!(!p.stands(at(9, 0x100, 80), None, false), "now it is done");
        p.interrupted(at(10, 0x102, 80));
        assert!(!p.stands(at(11, 0x900, 48), None, false));
        // Another task that comes by the same place isn't it.
        assert!(!p.stands(at(12, 0x102, 400), None, false));
        assert!(p.stands(at(15, 0x102, 80), None, false));
        assert_eq!((p.why, p.ran(0)), (Some((0, Halt::Step)), 0x102));
    }

    #[test]
    fn it_stops_at_a_place_once() {
        let mut p = Probe { is_on: true, ..Probe::default() };
        p.stop_at(vec![0x20, 0x10]);
        assert!(p.stands(at(1, 0x10, 0), None, false));
        assert!(!p.stands(at(1, 0x10, 0), None, false), "it goes on from there");
        assert!(p.stands(at(7, 0x10, 0), None, false), "and stops when it comes by again");
        p.pass(true);
        assert!(!p.stands(at(9, 0x20, 0), None, false));
    }

    #[test]
    fn a_step_over_a_line_ends_behind_it() {
        let mut p = Probe { is_on: true, ..Probe::default() };
        p.step(at(0, 0x10, 0), (0x10, 0x16));
        assert!(!p.stands(at(0, 0x10, 0), None, false));
        assert!(!p.stands(at(1, 0x14, 0), None, false));
        assert!(!p.stands(at(2, 0x10, 0), None, false), "a loop in the same line");
        assert!(p.stands(at(3, 0x40, 0), None, false));
    }

    #[test]
    fn it_says_what_has_changed() {
        let mut p = Probe { is_on: true, ..Probe::default() };
        p.watch(vec![(0x2000, 4), (0x3000, 2)], vec![0; 6]);
        assert!(!p.stands(at(0, 0x10, 0), Some(vec![0; 6]), false));
        assert!(p.stands(at(1, 0x12, 0), Some(vec![0, 0, 0, 0, 0, 1]), false));
        assert_eq!(p.why, Some((0, Halt::Changed(0x3000))));
        assert!(!p.stands(at(1, 0x12, 0), Some(vec![0, 0, 0, 0, 0, 1]), false));
    }
}
