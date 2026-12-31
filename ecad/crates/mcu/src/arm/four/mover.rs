//! Moves bytes between memory and the parts without the processor (DMA): two movers with eight streams, and each
//! stream listens to one of several parts.

use crate::arm::around::Move;
use crate::arm::model::Kind;

const ENDS: u32 = 1 << 5;
const HALF: u32 = 1 << 4;

/// Who asks for a move. The parts have the numbers of the data sheet, less one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// A timer begins again, gets to a compare, or has a sign from another one.
    Update(u8),
    Compare(u8, u8),
    Trigger(u8),
    Send(u8),
    Hear(u8),
    Out(u8),
    In(u8),
    WireOut(u8),
    WireIn(u8),
    Sample(u8),
}

/// Who asks a stream that is set to a channel, by the tables of RM0090, RM0383, RM0390 and RM0430.
pub fn asks(kind: Kind, mover: usize, stream: usize, channel: u32) -> &'static [Ask] {
    use Ask::{Compare, Hear, In, Out, Sample, Send, Trigger, Update, WireIn, WireOut};
    let is = |kinds: &[Kind]| kinds.contains(&kind);
    let small = is(&[Kind::F401, Kind::F411, Kind::F412, Kind::F413]);
    let new = is(&[Kind::F410, Kind::F411, Kind::F412, Kind::F413]);
    match (mover, stream, channel) {
        (0, 0 | 2, 0) => &[In(2)],
        (0, 1, 0) if new => &[WireOut(0)],
        (0, 3, 0) => &[In(1)],
        (0, 4, 0) => &[Out(1)],
        (0, 5 | 7, 0) => &[Out(2)],
        (0, 0 | 5, 1) => &[WireIn(0)],
        (0, 1, 1) if small || kind == Kind::F446 => &[WireIn(2)],
        (0, 2 | 4, 1) => &[Update(6)],
        (0, 6 | 7, 1) => &[WireOut(0)],
        (0, 0, 2) => &[Compare(3, 0)],
        (0, 3, 2) => &[Compare(3, 1)],
        (0, 6, 2) => &[Update(3)],
        (0, 7, 2) => &[Compare(3, 2)],
        (0, 1, 3) => &[Update(1), Compare(1, 2)],
        (0, 2, 3) => &[WireIn(2)],
        (0, 4, 3) => &[WireOut(2)],
        (0, 5, 3) => &[Compare(1, 0)],
        (0, 6, 3) => &[Compare(1, 1), Compare(1, 3)],
        (0, 7, 3) => &[Update(1), Compare(1, 3)],
        (0, 0, 4) => &[Hear(4)],
        (0, 1, 4) => &[Hear(2)],
        (0, 2, 4) => &[Hear(3)],
        (0, 3, 4) => &[Send(2)],
        (0, 4, 4) => &[Send(3)],
        (0, 5, 4) => &[Hear(1)],
        (0, 6, 4) => &[Send(1)],
        (0, 7, 4) => &[Send(4)],
        (0, 0, 5) => &[Send(7)],
        (0, 1, 5) => &[Send(6)],
        (0, 2, 5) => &[Compare(2, 3), Update(2)],
        (0, 3, 5) => &[Hear(6)],
        (0, 4, 5) => &[Compare(2, 0), Trigger(2)],
        (0, 5, 5) => &[Compare(2, 1)],
        (0, 6, 5) => &[Hear(7)],
        (0, 7, 5) => &[Compare(2, 2)],
        (0, 0, 6) => &[Compare(4, 2), Update(4)],
        (0, 1 | 3, 6) => &[Compare(4, 3), Trigger(4)],
        (0, 2, 6) => &[Compare(4, 0)],
        (0, 4, 6) => &[Compare(4, 1)],
        (0, 5, 6) if small => &[WireOut(2)],
        (0, 6, 6) => &[Update(4)],
        (0, 7, 6) if new => &[Hear(1)],
        (0, 1, 7) => &[Update(5)],
        (0, 2 | 3, 7) => &[WireIn(1)],
        (0, 4, 7) => &[Send(2)],
        (0, 7, 7) => &[WireOut(1)],
        (0, 7, 8) if kind == Kind::F413 => &[Send(4)],
        (1, 0 | 4, 0) => &[Sample(0)],
        (1, 2, 0) => &[Compare(7, 0), Compare(7, 1), Compare(7, 2)],
        (1, 6, 0) => &[Compare(0, 0), Compare(0, 1), Compare(0, 2)],
        (1, 7, 0) if kind == Kind::F413 => &[Hear(8)],
        (1, 0, 1) if kind == Kind::F413 => &[Send(8)],
        (1, 2 | 3, 1) => &[Sample(1)],
        (1, 5, 1) => &[Out(5)],
        (1, 6, 1) => &[In(5)],
        (1, 0 | 1, 2) => &[Sample(2)],
        (1, 2, 2) if new => &[Out(0)],
        (1, 3, 2) => &[In(4)],
        (1, 4, 2) => &[Out(4)],
        (1, 0 | 2, 3) => &[In(0)],
        (1, 3 | 5, 3) => &[Out(0)],
        (1, 0, 4) => &[In(3)],
        (1, 1, 4) => &[Out(3)],
        (1, 4, 4) if new => &[In(3)],
        (1, 2 | 5, 4) => &[Hear(0)],
        (1, 7, 4) => &[Send(0)],
        (1, 0, 5) if kind == Kind::F413 => &[Hear(9)],
        (1, 1 | 2, 5) => &[Hear(5)],
        (1, 3, 5) => &[In(3)],
        (1, 4, 5) => &[Out(3)],
        (1, 5, 5) if new => &[Out(4)],
        (1, 6 | 7, 5) => &[Send(5)],
        (1, 0, 6) => &[Trigger(0)],
        (1, 1 | 3, 6) => &[Compare(0, 0)],
        (1, 2, 6) => &[Compare(0, 1)],
        (1, 4, 6) => &[Compare(0, 3), Trigger(0)],
        (1, 5, 6) => &[Update(0)],
        (1, 6, 6) => &[Compare(0, 2)],
        (1, 7, 6) if kind == Kind::F413 => &[Send(9)],
        (1, 1, 7) => &[Update(7)],
        (1, 2, 7) => &[Compare(7, 0)],
        (1, 3, 7) => &[Compare(7, 1)],
        (1, 4, 7) => &[Compare(7, 2)],
        (1, 5, 7) => &[In(4)],
        (1, 6, 7) => &[Out(4)],
        (1, 7, 7) => &[Compare(7, 3), Trigger(7)],
        (1, 3, 9) if kind == Kind::F413 => &[Hear(9)],
        (1, 5, 9) if kind == Kind::F413 => &[Send(9)],
        _ => &[],
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stream {
    control: u32,
    count: u32,
    part: u32,
    memory: [u32; 2],
    buffer: u32,
    /// How many it moves in a round.
    whole: u32,
    flags: u32,
}

impl Default for Stream {
    fn default() -> Stream {
        Stream { control: 0, count: 0, part: 0, memory: [0; 2], buffer: 0x21, whole: 0, flags: 0 }
    }
}

impl Stream {
    pub fn is_on(&self) -> bool {
        self.control & 1 != 0
    }

    /// It copies from memory to memory, and waits for nobody.
    pub fn is_copy(&self) -> bool {
        self.control >> 6 & 3 == 2
    }

    pub fn channel(&self) -> u32 {
        self.control >> 25 & 15
    }

    pub fn urgency(&self) -> u32 {
        self.control >> 16 & 3
    }

    /// Takes one thing to move, and says whether it was the last one of a round.
    fn take(&mut self) -> (Move, bool) {
        let done = self.whole.wrapping_sub(self.count);
        let part = self.control >> 11 & 3;
        // What is longer or shorter in memory is put together or cut without gaps, so only the length on the side
        // of the part counts, and that of the memory if it stays at one place.
        let at_memory = self.control >> 13 & 3;
        let step = if self.control & 1 << 15 != 0 { 2 } else { part };
        let at_part = self.part.wrapping_add(if self.control & 1 << 9 != 0 { done << step } else { 0 });
        let moves = self.control & 1 << 10 != 0;
        let which = (self.control >> 19 & 1) as usize;
        let at = self.memory[which].wrapping_add(if moves { done << part } else { 0 });
        self.count = self.count.wrapping_sub(1);
        if self.count == self.whole / 2 && self.whole > 1 {
            self.flags |= HALF;
        }
        let is_last = self.count == 0;
        if is_last {
            self.flags |= ENDS;
            if self.control & 1 << 18 != 0 {
                self.control ^= 1 << 19;
            }
            if self.control & (1 << 8 | 1 << 18) != 0 {
                self.count = self.whole;
            } else {
                self.control &= !1;
            }
        }
        let memory = if moves { part } else { at_memory.min(part) };
        let moved = match self.control >> 6 & 3 {
            1 => Move { from: at, to: at_part, sizes: (memory, part) },
            _ => Move { from: at_part, to: at, sizes: (part, memory) },
        };
        (moved, is_last)
    }

    fn asks(&self) -> bool {
        // The bits for interrupts are one below their flags, apart from that for mistakes in the buffer.
        self.flags >> 1 & self.control & 0x1E != 0 || self.flags & 1 != 0 && self.buffer & 1 << 7 != 0
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Mover {
    pub streams: [Stream; 8],
}

/// Where the flags of a stream are in their register.
const PLACES: [u32; 4] = [0, 6, 16, 22];

impl Mover {
    pub fn take(&mut self, k: usize) -> (Move, bool) {
        self.streams[k].take()
    }

    pub fn is_idle(&self) -> bool {
        self.streams.iter().all(|s| !s.is_on())
    }

    pub fn read(&self, at: u32) -> u32 {
        if at < 0x10 {
            let from = (at / 4) as usize * 4;
            if at > 4 {
                return 0;
            }
            return (0..4).fold(0, |all, k| all | self.streams[from + k].flags << PLACES[k]);
        }
        let Some(s) = self.streams.get((at as usize - 0x10) / 0x18) else { return 0 };
        match (at - 0x10) % 0x18 {
            0x00 => s.control,
            0x04 => s.count,
            0x08 => s.part,
            0x0C => s.memory[0],
            0x10 => s.memory[1],
            _ => s.buffer,
        }
    }

    pub fn write(&mut self, at: u32, value: u32) {
        if at < 0x10 {
            if at >= 8 {
                let from = (at as usize - 8) / 4 * 4;
                for (k, place) in PLACES.into_iter().enumerate() {
                    self.streams[from + k].flags &= !(value >> place & 0x3F);
                }
            }
            return;
        }
        let Some(s) = self.streams.get_mut((at as usize - 0x10) / 0x18) else { return };
        let is_on = s.is_on();
        match (at - 0x10) % 0x18 {
            0x00 => {
                if is_on {
                    // Only these can change while it is on.
                    s.control = s.control & !0x1F | value & 0x1F;
                    if !s.is_on() {
                        s.flags |= ENDS;
                    }
                    return;
                }
                s.control = value & 0x1FFF_FFFF;
                if s.is_on() {
                    s.whole = s.count;
                    if s.count == 0 {
                        s.control &= !1;
                    }
                }
            }
            0x04 if !is_on => s.count = value & 0xFFFF,
            0x08 if !is_on => s.part = value,
            // With two places one of them can change while the other is in use.
            0x0C if !is_on || s.control & 3 << 18 == 3 << 18 => s.memory[0] = value,
            0x10 if !is_on || s.control & 3 << 18 == 1 << 18 => s.memory[1] = value,
            0x14 => s.buffer = value & 0x87 | s.buffer & 0x38,
            _ => {}
        }
    }

    /// The streams that ask for the processor.
    pub fn asks(&self) -> u32 {
        self.streams.iter().enumerate().fold(0, |all, (k, s)| all | u32::from(s.asks()) << k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(mover: &mut Mover, control: u32, count: u32) {
        mover.write(0x14, count);
        mover.write(0x18, 0x4000_4404);
        mover.write(0x1C, 0x2000_0000);
        mover.write(0x20, 0x2000_0100);
        mover.write(0x10, control);
    }

    #[test]
    fn a_round_ends_with_its_flags() {
        let mut m = Mover::default();
        // Bytes from the part to memory, telling the half and the end.
        stream(&mut m, 1 << 10 | 1 << 4 | 1 << 3 | 1, 4);
        let all: Vec<_> = (0..4).map(|_| m.take(0)).collect();
        assert_eq!(all.iter().map(|t| t.0.to).collect::<Vec<_>>(), [0x2000_0000, 0x2000_0001, 0x2000_0002, 0x2000_0003]);
        assert!(all.iter().all(|t| t.0.from == 0x4000_4404) && all[3].1);
        assert_eq!((m.read(0), m.asks(), m.is_idle()), (0x30, 1, true));
        m.write(8, 0x3D);
        assert_eq!((m.read(0), m.asks()), (0, 0));
    }

    #[test]
    fn two_places_take_turns() {
        let mut m = Mover::default();
        stream(&mut m, 1 << 18 | 1 << 13 | 1 << 11 | 1 << 10 | 1 << 6 | 1, 2);
        let from: Vec<_> = (0..5).map(|_| m.take(0).0.from).collect();
        assert_eq!(from, [0x2000_0000, 0x2000_0002, 0x2000_0100, 0x2000_0102, 0x2000_0000]);
        // Words out of bytes, with the memory at one place.
        let mut m = Mover::default();
        stream(&mut m, 1 << 6 | 2 << 11 | 1, 3);
        assert_eq!(m.take(0).0.sizes, (0, 2));
    }

    /// Those that `stm32f4xx-hal` knows for the chips of all kinds.
    #[test]
    fn those_that_ask_are_where_they_should_be() {
        assert_eq!(asks(Kind::F411, 1, 2, 4), [Ask::Hear(0)]);
        assert_eq!(asks(Kind::F446, 0, 6, 1), [Ask::WireOut(0)]);
        assert_eq!(asks(Kind::F411, 1, 0, 0), [Ask::Sample(0)]);
        assert_eq!(asks(Kind::F401, 0, 1, 0), []);
    }
}
