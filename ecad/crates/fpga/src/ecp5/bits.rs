//! The bitstream of an ECP5, as the chip itself reads it.

/// One of the chips, by what is in its bitstream.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Die {
    /// Also in those with 12.
    D25 = 25,
    D45 = 45,
    D85 = 85,
}

impl Die {
    fn of(id: u32) -> Option<Die> {
        // The highest digit tells those without and with gigabit pins apart.
        Some(match id & 0x0FFF_FFFF {
            0x0111_1043 => Die::D25,
            0x0111_2043 => Die::D45,
            0x0111_3043 => Die::D85,
            _ => return None,
        })
    }

    /// Frames, their bits, and how many more stand before them.
    fn size(self) -> (usize, usize, usize) {
        match self {
            Die::D25 => (7562, 592, 0),
            Die::D45 => (9470, 846, 2),
            Die::D85 => (13294, 1136, 0),
        }
    }
}

/// A whole bitstream.
#[derive(Clone, Debug)]
pub struct Bits {
    pub die: Die,
    /// Frame by frame, each in whole words.
    frames: Vec<u64>,
    wide: usize,
    /// The contents of memories by their number, 2048 times nine bits.
    memories: std::collections::HashMap<u16, Vec<u16>>,
    /// Its length, with all that stands before it.
    pub length: usize,
}

impl Bits {
    pub fn at(&self, frame: u32, bit: u32) -> bool {
        let word = self.frames.get(frame as usize * self.wide + bit as usize / 64);
        word.is_some_and(|w| w >> (bit % 64) & 1 != 0)
    }

    pub fn memory(&self, number: u16) -> Option<&[u16]> {
        self.memories.get(&number).map(Vec::as_slice)
    }
}

/// What came of reading.
#[derive(Debug)]
pub enum Read {
    Done(Box<Bits>),
    /// It goes on behind these bytes.
    More,
    /// Another one from this place of the flash on is to be read instead.
    Goes(u32),
    /// Bytes that are not a bitstream, or damaged, and why.
    Bad(&'static str),
}

/// The word that begins it.
pub const BEGIN: [u8; 4] = [0xFF, 0xFF, 0xBD, 0xB3];
const DUMMY: u8 = 0xFF;

/// Where the bitstream begins behind its comments.
pub fn begin(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == BEGIN)
}

/// Bytes one after the other, with a checksum (CRC-16, 0x8005) over them.
struct In<'a> {
    bytes: &'a [u8],
    at: usize,
    sum: u16,
}

impl<'a> In<'a> {
    fn add(&mut self, byte: u8) {
        for k in (0..8).rev() {
            let is_out = (self.sum >> 15 ^ u16::from(byte >> k & 1)) != 0;
            self.sum = self.sum << 1 ^ if is_out { 0x8005 } else { 0 };
        }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let own = self.bytes.get(self.at..self.at + count)?;
        self.at += count;
        for b in own {
            self.add(*b);
        }
        Some(own)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn word(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Whether the two bytes of the checksum fit. It begins anew behind them.
    fn check(&mut self) -> Option<bool> {
        self.take(2)?;
        Some(std::mem::take(&mut self.sum) == 0)
    }

    /// Bytes that were packed: `0` is a byte of zeros, `100` and `101` with three more bits are one of sixteen that
    /// are known, `11` stands before a whole one.
    fn packed(&mut self, out: &mut [u8], known: &[u8; 16]) -> Option<()> {
        let (mut held, mut count) = (0u32, 0u32);
        for byte in out {
            let bits = |own: &mut Self, held: &mut u32, count: &mut u32, n: u32| {
                while *count < n {
                    *held = *held << 8 | u32::from(own.byte()?);
                    *count += 8;
                }
                *count -= n;
                Some(*held >> *count & ((1 << n) - 1))
            };
            *byte = if bits(self, &mut held, &mut count, 1)? == 0 {
                0
            } else if bits(self, &mut held, &mut count, 1)? == 0 {
                known[bits(self, &mut held, &mut count, 4)? as usize]
            } else {
                bits(self, &mut held, &mut count, 8)? as u8
            };
        }
        Some(())
    }
}

const WRONG: &str = "its checksum is wrong";

/// Reads a bitstream from its first byte on.
pub fn read(bytes: &[u8]) -> Read {
    let Some(begin) = begin(bytes) else { return Read::More };
    go_on(In { bytes, at: begin + 4, sum: 0 }).unwrap_or(Read::More)
}

/// None if there is not enough of it yet.
fn go_on(mut from: In) -> Option<Read> {
    let mut die = None;
    let mut known = [0u8; 16];
    let (mut frames, mut wide, mut memories) = (Vec::new(), 0, std::collections::HashMap::<u16, Vec<u16>>::new());
    let (mut memory, mut place) = (0u16, 0usize);
    loop {
        if from.bytes.get(from.at) == Some(&DUMMY) {
            // These are not in the checksum.
            from.at += 1;
            continue;
        }
        let command = from.byte()?;
        let own = from.take(3)?;
        let (is_checked, count) = (own[0] & 0x80 != 0, usize::from(own[1]) << 8 | usize::from(own[2]));
        match command {
            0x3B => from.sum = 0,
            0xE2 => match Die::of(from.word()?) {
                Some(own) => die = Some(own),
                None => return Some(Read::Bad("it is for no ECP5 that is known")),
            },
            0x02 => {
                for k in 0..8 {
                    known[k] = 1 << k;
                }
                for k in (8..16).rev() {
                    known[k] = from.byte()?;
                }
                if is_checked && !from.check()? {
                    return Some(Read::Bad(WRONG));
                }
            }
            0xB8 | 0x82 => {
                let Some((all, bits, before)) = die.map(Die::size) else {
                    return Some(Read::Bad("it doesn't say which chip it is for"));
                };
                if count != all {
                    return Some(Read::Bad("it has not all frames of the chip"));
                }
                let is_packed = command == 0xB8;
                let size = (bits + before).div_ceil(8);
                let size = if is_packed { size.next_multiple_of(8) } else { size };
                let (each, skipped) = (is_checked && own[0] & 0x40 == 0, usize::from(own[0] & 15));
                wide = bits.div_ceil(64);
                frames = vec![0u64; wide * all];
                let mut line = vec![0; size];
                // The last frame comes first.
                for k in (0..all).rev() {
                    if is_packed {
                        from.packed(&mut line, &known)?;
                    } else {
                        line.copy_from_slice(from.take(size)?);
                    }
                    for (bit, byte) in line.iter().rev().enumerate() {
                        if let Some(word) = frames[k * wide..(k + 1) * wide].get_mut(bit / 8) {
                            *word |= u64::from(*byte) << (bit % 8 * 8);
                        }
                    }
                    if (each || is_checked && k == 0) && !from.check()? {
                        return Some(Read::Bad(WRONG));
                    }
                    from.take(skipped)?;
                }
            }
            0xF6 => {
                let to = from.word()?;
                (memory, place) = ((to >> 11 & 0x3FF) as u16, to as usize & 0x7FF);
            }
            0xB2 => {
                for _ in 0..count {
                    let line = from.take(9)?;
                    if place >= 2048 {
                        (memory, place) = (memory + 1, 0);
                    }
                    let own = memories.entry(memory).or_insert_with(|| vec![0; 2048]);
                    for k in 0..8 {
                        let two = u16::from(line[k]) << 8 | u16::from(line[k + 1]);
                        own[(place + k) % 2048] = two >> (7 - k) & 0x1FF;
                    }
                    place += 8;
                }
                if is_checked && !from.check()? {
                    return Some(Read::Bad(WRONG));
                }
            }
            0x5E | 0x7A => {
                if is_checked && !from.check()? {
                    return Some(Read::Bad(WRONG));
                }
                let Some(die) = die.filter(|_| !frames.is_empty()) else { return Some(Read::Bad("it has no design in it")) };
                return Some(Read::Done(Box::new(Bits { die, frames, wide, memories, length: from.at })));
            }
            0xC2 | 0xC3 => {
                from.take(4)?;
                if is_checked && !from.check()? {
                    return Some(Read::Bad(WRONG));
                }
                from.sum = 0;
            }
            0x22 | 0x23 | 0xA2 => {
                from.take(4)?;
            }
            0x46 | 0xCE | 0x79 => {}
            0x7E => return Some(Read::Goes(from.word()? & 0xFF_FFFF)),
            _ => return Some(Read::Bad("there is a command in it that no ECP5 knows")),
        }
    }
}
