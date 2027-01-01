//! The bitstream of an iCE40, as the chip itself reads it.

/// One of the chips, by what is in its bitstream. Those with other names have one of these inside.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Die {
    D384,
    D1k,
    D8k,
    D5k,
    U4k,
    Lm4k,
}

/// How wide the columns of a quarter are, from the edge on.
const WIDE: u16 = 54;
const MEMORY: u16 = 42;
const EDGE: u16 = 18;

impl Die {
    /// Tiles between those at the edges, across and up.
    pub fn size(self) -> (usize, usize) {
        match self {
            Die::D384 => (6, 8),
            Die::D1k => (12, 16),
            Die::D8k => (32, 32),
            Die::D5k => (24, 30),
            Die::U4k | Die::Lm4k => (24, 20),
        }
    }

    /// Whether the left and right edges are no pins but multipliers, memories and the like.
    fn has_sides(self) -> bool {
        matches!(self, Die::D5k | Die::U4k)
    }

    /// The column of memories, from the edge on.
    fn memories(self) -> Option<usize> {
        match self {
            Die::D384 => None,
            Die::D1k => Some(3),
            Die::D8k => Some(8),
            _ => Some(6),
        }
    }

    fn column(self, x: usize) -> u16 {
        match x {
            0 if !self.has_sides() => EDGE,
            _ if Some(x) == self.memories() => MEMORY,
            _ => WIDE,
        }
    }

    /// Of a quarter: its columns and its rows. In the iCE40UP5K the lower ones are higher.
    fn of(width: usize, rows: usize) -> Option<Die> {
        Some(match (width, rows) {
            (182, 80) => Die::D384,
            (332, 144) => Die::D1k,
            (872, 272) => Die::D8k,
            (692, 336) => Die::D5k,
            (692, 176) => Die::U4k,
            (656, 176) => Die::Lm4k,
            _ => return None,
        })
    }

    /// The last row of tiles of the lower half.
    fn half(self) -> usize {
        match self {
            Die::D5k => 20,
            _ => self.size().1 / 2,
        }
    }
}

/// The rows and columns of bits in one quarter of the chip.
#[derive(Clone, Default, Debug)]
struct Bank {
    width: usize,
    rows: usize,
    bits: Vec<u8>,
}

impl Bank {
    fn get(&self, x: usize, y: usize) -> bool {
        let at = y * self.width + x;
        x < self.width && self.bits.get(at / 8).is_some_and(|b| b << (at % 8) & 0x80 != 0)
    }

    /// Puts rows in from `from` on. All have to be as wide.
    fn put(&mut self, width: usize, from: usize, bytes: &[u8]) {
        let rows = from + bytes.len() * 8 / width.max(1);
        if width != self.width {
            *self = Bank { width, ..Bank::default() };
        }
        self.rows = self.rows.max(rows);
        self.bits.resize((self.rows * width).div_ceil(8).max(self.bits.len()), 0);
        let at = from * width / 8;
        self.bits[at..at + bytes.len()].copy_from_slice(bytes);
    }
}

/// A whole bitstream.
#[derive(Clone, Debug)]
pub struct Bits {
    pub die: Die,
    fabric: [Bank; 4],
    memory: [Bank; 4],
    /// Which of the three speeds of its clock the chip reads on with: 0 to 2.
    pub speed: u8,
    /// Whether it leaves the flash awake afterwards.
    pub keeps_flash_awake: bool,
    /// Its length, with all that stands before it.
    pub length: usize,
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

/// Looks for the end of a bitstream while its bytes come in, without reading it again from the start.
#[derive(Clone, Copy, Default, Debug)]
pub struct Scan {
    /// Where the next command begins, once [`BEGIN`] was there.
    at: Option<usize>,
    width: usize,
    rows: usize,
    /// As [`Bits::speed`], once that has come.
    pub speed: u8,
}

/// What [`Scan::go_on`] has found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    More,
    /// The chip has heard enough, so that [`read`] tells more.
    Enough,
    /// Nothing that begins like a bitstream.
    Nothing,
}

/// So many bytes may stand before [`BEGIN`].
const BEFORE: usize = 1 << 16;

impl Scan {
    /// `bytes` are all from the first one on.
    pub fn go_on(&mut self, bytes: &[u8]) -> Found {
        let mut at = match self.at.or_else(|| begin(bytes).map(|b| b + 4)) {
            Some(at) => at,
            None if bytes.len() > BEFORE => return Found::Nothing,
            None => return Found::More,
        };
        loop {
            self.at = Some(at);
            let Some(&command) = bytes.get(at) else { return Found::More };
            let Some(own) = bytes.get(at + 1..at + 1 + usize::from(command & 15)) else { return Found::More };
            let value = own.iter().fold(0usize, |v, b| v << 8 | usize::from(*b));
            at += 1 + own.len();
            match (command >> 4, value) {
                (0, 1 | 3) => at += self.width * self.rows / 8 + 2,
                (5, 0..=2) => self.speed = value as u8,
                (0, 5) | (1 | 2 | 4 | 8 | 9, _) => {}
                (6, _) => self.width = value + 1,
                (7, _) => self.rows = value,
                _ => return Found::Enough,
            }
        }
    }
}

/// The word that begins it.
pub const BEGIN: [u8; 4] = [0x7E, 0xAA, 0x99, 0x7E];

/// Where the bitstream begins behind its comments, if it does within the first bytes.
pub fn begin(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == BEGIN)
}

/// Goes on with the checksum (CRC-16-CCITT).
fn check(mut sum: u16, bytes: &[u8]) -> u16 {
    for b in bytes {
        for k in (0..8).rev() {
            let is_out = (sum >> 15 ^ u16::from(b >> k & 1)) != 0;
            sum = sum << 1 ^ if is_out { 0x1021 } else { 0 };
        }
    }
    sum
}

/// Reads a bitstream from its first byte on. Chips go past what stands before [`BEGIN`].
pub fn read(bytes: &[u8]) -> Read {
    let Some(mut at) = begin(bytes).map(|b| b + 4) else { return Read::More };
    let (mut bank, mut width, mut rows, mut from) = (0, 0usize, 0usize, 0usize);
    let (mut fabric, mut memory) = (<[Bank; 4]>::default(), <[Bank; 4]>::default());
    let (mut speed, mut keeps_flash_awake, mut next) = (0, false, 0);
    // The sum begins anew at a command of its own.
    let mut summed = at;
    loop {
        let Some(&command) = bytes.get(at) else { return Read::More };
        let count = usize::from(command & 15);
        let Some(own) = bytes.get(at + 1..at + 1 + count) else { return Read::More };
        let value = own.iter().fold(0usize, |v, b| v << 8 | usize::from(*b));
        at += 1 + count;
        match (command >> 4, value) {
            (0, 1 | 3) => {
                let size = width * rows / 8;
                let Some(data) = bytes.get(at..at + size + 2) else { return Read::More };
                if data[size..] != [0, 0] {
                    return Read::Bad("there is something behind its data that doesn't belong there");
                }
                let into = if value == 1 { &mut fabric } else { &mut memory };
                into[bank].put(width, from, &data[..size]);
                at += size + 2;
            }
            (0, 5) => summed = at,
            (0, 6) => {
                let rows = fabric.iter().map(|b| b.rows).max().unwrap_or(0);
                let Some(die) = Die::of(fabric[0].width, rows) else {
                    return Read::Bad("it is for no iCE40 that is known");
                };
                return Read::Done(Box::new(Bits { die, fabric, memory, speed, keeps_flash_awake, length: at }));
            }
            (0, 8) => return Read::Goes(next),
            (1, 0..=3) => bank = value,
            (2, _) => {
                if check(0xFFFF, &bytes[summed..at]) != 0 {
                    return Read::Bad("its checksum is wrong");
                }
            }
            // Its length stands there once more.
            (4, _) => next = value as u32 & 0xFF_FFFF,
            (5, 0..=2) => speed = value as u8,
            (6, _) if value < 4096 => width = value + 1,
            (7, _) if value < 4096 => rows = value,
            (8, _) if value < 4096 => from = value,
            (9, _) => keeps_flash_awake = value & 1 != 0,
            _ => return Read::Bad("there is a command in it that no iCE40 knows"),
        }
    }
}

/// The columns and rows of pins at the top and bottom are mixed.
const MIXED: [u16; 18] = [23, 25, 26, 27, 16, 17, 18, 19, 20, 14, 32, 33, 34, 35, 36, 37, 4, 5];

impl Bits {
    /// A bit of a tile, by its row times 64 and its column.
    pub fn of_tile(&self, x: usize, y: usize, bit: u16) -> bool {
        let (row, column) = (usize::from(bit / 64), bit % 64);
        let (across, up) = self.die.size();
        let (is_right, is_top) = (x > across / 2, y > self.die.half());
        let (own_x, own_y) = (if is_right { across + 1 - x } else { x }, if is_top { up + 1 - y } else { y });
        let first: u16 = (0..own_x).map(|x| self.die.column(x)).sum();
        let width = self.die.column(own_x);
        let is_side = (own_x == 0) && !self.die.has_sides();
        let (column, row) = if own_y == 0 {
            let column = MIXED[usize::from(column.min(17))];
            // Each fourth pair of rows is the other way round.
            let row = 15 - if row & 2 != 0 { row ^ 1 } else { row };
            (if is_right { width - 1 - column } else { column }, row)
        } else {
            (if is_side || is_right { width - 1 - column } else { column }, if is_top { 15 - row } else { row })
        };
        let bank = usize::from(is_top) | usize::from(is_right) << 1;
        self.fabric[bank].get(usize::from(first + column), own_y * 16 + row)
    }

    /// A bit that belongs to no tile.
    pub fn single(&self, bank: usize, x: usize, y: usize) -> bool {
        self.fabric[bank].get(x, y)
    }

    /// What the memory whose lower tile is here begins with: 256 words of 16 bits.
    pub fn memory(&self, x: usize, y: usize) -> Vec<u64> {
        let (is_right, is_top) = (x > self.die.size().0 / 2, y > self.die.half());
        let row = if is_top { y - self.die.half() } else { y - 1 };
        let bank = &self.memory[usize::from(is_top) | usize::from(is_right) << 1];
        let mut out = vec![0u64; 64];
        for bit in 0..4096 {
            if bank.get(16 * (row / 2) + 15 - bit % 16, bit / 16) {
                out[bit / 64] |= 1 << (bit % 64);
            }
        }
        out
    }
}
