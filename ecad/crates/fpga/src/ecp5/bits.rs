//! The bitstream of an ECP5, as the chip itself reads it.

use crate::part::Found;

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
    pub(super) fn of(id: u32) -> Option<Die> {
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
    /// The number that the chip has to have.
    pub id: u32,
    /// As [`Scan::speed`].
    pub speed: u8,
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
#[derive(Clone)]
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

/// What the bits are written into.
#[derive(Default)]
struct Store {
    frames: Vec<u64>,
    wide: usize,
    memories: std::collections::HashMap<u16, Vec<u16>>,
    /// The next line of a memory goes there.
    memory: u16,
    place: usize,
}

/// What a command has still to come.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Rest {
    #[default]
    Nothing,
    /// Frames, of so many bytes each, and dummy bytes behind each.
    Frames { left: usize, size: usize, skipped: usize, is_packed: bool, is_checked: bool, each: bool },
    /// Lines of memories.
    Lines { left: usize, is_checked: bool },
}

/// Goes through a bitstream while it comes in.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// Where it goes on, once [`BEGIN`] was there, and the checksum until there.
    at: Option<usize>,
    sum: u16,
    rest: Rest,
    id: Option<u32>,
    known: [u8; 16],
    has_frames: bool,
    /// The lowest six bits say the clock with which it reads on, and the two above over how many lines: 1, 2 or 4.
    pub speed: u8,
}

/// What a step has found.
enum Step {
    On,
    Done,
    Goes(u32),
    Bad(&'static str),
}

/// So many bytes may stand before [`BEGIN`].
const BEFORE: usize = 1 << 16;

impl Scan {
    /// `bytes` are all from the first one on.
    pub fn go_on(&mut self, bytes: &[u8]) -> Found {
        match self.steps(bytes, &mut None) {
            None if self.at.is_none() && bytes.len() > BEFORE => Found::Nothing,
            None => Found::More,
            _ => Found::Enough,
        }
    }

    /// None if there is not enough of it yet.
    fn steps(&mut self, bytes: &[u8], store: &mut Option<Store>) -> Option<Step> {
        if self.at.is_none() {
            self.at = Some(begin(bytes)? + 4);
        }
        loop {
            let mut from = In { bytes, at: self.at?, sum: self.sum };
            let step = match self.rest {
                Rest::Nothing => self.command(&mut from, store)?,
                _ => self.go_through(&mut from, store)?,
            };
            (self.at, self.sum) = (Some(from.at), from.sum);
            if !matches!(step, Step::On) {
                return Some(step);
            }
        }
    }

    /// Changes nothing in itself before all of the command is there.
    fn command(&mut self, from: &mut In, store: &mut Option<Store>) -> Option<Step> {
        if from.bytes.get(from.at) == Some(&DUMMY) {
            // These are not in the checksum.
            from.at += 1;
            return Some(Step::On);
        }
        let command = from.byte()?;
        let own = from.take(3)?;
        let (is_checked, count) = (own[0] & 0x80 != 0, usize::from(own[1]) << 8 | usize::from(own[2]));
        let mut fits = true;
        match command {
            0x3B => from.sum = 0,
            0xE2 => {
                let id = from.word()?;
                if Die::of(id).is_none() {
                    return Some(Step::Bad("it is for no ECP5 that is known"));
                }
                self.id = Some(id);
            }
            0x02 => {
                let own = from.take(8)?;
                fits = !is_checked || from.check()?;
                for k in 0..8 {
                    (self.known[k], self.known[15 - k]) = (1 << k, own[k]);
                }
            }
            0xB8 | 0x82 => {
                let Some((all, bits, before)) = self.id.and_then(Die::of).map(Die::size) else {
                    return Some(Step::Bad("it doesn't say which chip it is for"));
                };
                if count != all {
                    return Some(Step::Bad("it has not all frames of the chip"));
                }
                let is_packed = command == 0xB8;
                let size = (bits + before).div_ceil(8);
                let size = if is_packed { size.next_multiple_of(8) } else { size };
                if let Some(store) = store {
                    store.wide = bits.div_ceil(64);
                    store.frames = vec![0; store.wide * all];
                }
                self.has_frames = true;
                let (each, skipped) = (is_checked && own[0] & 0x40 == 0, usize::from(own[0] & 15));
                self.rest = Rest::Frames { left: all, size, skipped, is_packed, is_checked, each };
            }
            0xF6 => {
                let to = from.word()?;
                if let Some(store) = store {
                    (store.memory, store.place) = ((to >> 11 & 0x3FF) as u16, to as usize & 0x7FF);
                }
            }
            0xB2 if count > 0 => self.rest = Rest::Lines { left: count, is_checked },
            0x5E | 0x7A => {
                fits = !is_checked || from.check()?;
                if fits {
                    return Some(if self.has_frames { Step::Done } else { Step::Bad("it has no design in it") });
                }
            }
            0xC2 | 0xC3 => {
                from.take(4)?;
                fits = !is_checked || from.check()?;
                from.sum = 0;
            }
            0x22 => self.speed = self.speed & 0xC0 | from.word()? as u8 & 0x3F,
            0x23 | 0xA2 => {
                from.take(4)?;
            }
            0x79 => self.speed = self.speed & 0x3F | (own[0] >> 3 & 3).saturating_sub(1) << 6,
            0xB2 | 0x46 | 0xCE => {}
            0x7E => return Some(Step::Goes(from.word()? & 0xFF_FFFF)),
            _ => return Some(Step::Bad("there is a command in it that no ECP5 knows")),
        }
        Some(if fits { Step::On } else { Step::Bad(WRONG) })
    }

    /// One more frame, or line of a memory.
    fn go_through(&mut self, from: &mut In, store: &mut Option<Store>) -> Option<Step> {
        let fits = match &mut self.rest {
            Rest::Nothing => true,
            Rest::Frames { left, size, skipped, is_packed, is_checked, each } => {
                let mut line = [0u8; 160];
                let line = &mut line[..*size];
                if *is_packed {
                    from.packed(line, &self.known)?;
                } else {
                    line.copy_from_slice(from.take(*size)?);
                }
                let fits = !(*each || *is_checked && *left == 1) || from.check()?;
                from.take(*skipped)?;
                // The last frame comes first.
                *left -= 1;
                if let Some(store) = store {
                    let own = &mut store.frames[*left * store.wide..(*left + 1) * store.wide];
                    for (bit, byte) in line.iter().rev().enumerate() {
                        if let Some(word) = own.get_mut(bit / 8) {
                            *word |= u64::from(*byte) << (bit % 8 * 8);
                        }
                    }
                }
                fits
            }
            Rest::Lines { left, is_checked } => {
                let line = from.take(9)?;
                let fits = !(*is_checked && *left == 1) || from.check()?;
                *left -= 1;
                if let Some(store) = store {
                    if store.place >= 2048 {
                        (store.memory, store.place) = (store.memory + 1, 0);
                    }
                    let own = store.memories.entry(store.memory).or_insert_with(|| vec![0; 2048]);
                    for k in 0..8 {
                        let two = u16::from(line[k]) << 8 | u16::from(line[k + 1]);
                        own[(store.place + k) % 2048] = two >> (7 - k) & 0x1FF;
                    }
                    store.place += 8;
                }
                fits
            }
        };
        if let Rest::Frames { left: 0, .. } | Rest::Lines { left: 0, .. } = self.rest {
            self.rest = Rest::Nothing;
        }
        Some(if fits { Step::On } else { Step::Bad(WRONG) })
    }
}

/// Reads a bitstream from its first byte on.
pub fn read(bytes: &[u8]) -> Read {
    let (mut scan, mut store) = (Scan::default(), Some(Store::default()));
    match scan.steps(bytes, &mut store) {
        None | Some(Step::On) => Read::More,
        Some(Step::Goes(to)) => Read::Goes(to),
        Some(Step::Bad(why)) => Read::Bad(why),
        Some(Step::Done) => match (scan.id.and_then(|id| Some((id, Die::of(id)?))), store) {
            (Some((id, die)), Some(Store { frames, wide, memories, .. })) => {
                Read::Done(Box::new(Bits { die, id, speed: scan.speed, frames, wide, memories, length: scan.at.unwrap_or(0) }))
            }
            _ => Read::More,
        },
    }
}
