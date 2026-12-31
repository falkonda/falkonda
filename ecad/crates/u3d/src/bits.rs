//! The numbers inside a block of a U3D file (ECMA-363, clause 10). They go through an arithmetic coder: plain bytes
//! come out as they are, a number below a known limit takes only as many bits as that limit needs, and
//! small numbers that repeat take less than one.

const HALF: u32 = 0x8000;
const QUARTER: u32 = 0x4000;
/// Numbers with a limit from here on are written as plain ones.
pub const LARGEST_RANGE: u32 = 0x3FFF;
/// So often a count is taken before all are halved.
const MOST: u32 = 0x1FFF;

/// How often each symbol came so far. The first one stands for "something new".
#[derive(Clone, Debug)]
pub struct Seen {
    counts: Vec<u32>,
    total: u32,
}

impl Default for Seen {
    fn default() -> Seen {
        Seen { counts: vec![1], total: 1 }
    }
}

impl Seen {
    fn count(&self, symbol: u32) -> u32 {
        self.counts.get(symbol as usize).copied().unwrap_or(0)
    }

    fn below(&self, symbol: u32) -> u32 {
        self.counts.iter().take(symbol as usize).sum()
    }

    fn add(&mut self, symbol: u32) {
        if symbol >= 0xFFFF {
            return;
        }
        if self.counts.len() <= symbol as usize {
            self.counts.resize(symbol as usize + 1, 0);
        }
        if self.total >= MOST {
            self.counts.iter_mut().for_each(|c| *c >>= 1);
            self.counts[0] += 1;
            self.total = self.counts.iter().sum();
        }
        self.counts[symbol as usize] += 1;
        self.total += 1;
    }
}

pub struct Bits {
    out: Vec<u8>,
    /// Bits in the last byte that are in use, 0 for all.
    used: u32,
    low: u32,
    high: u32,
    waiting: u32,
    is_packed: bool,
}

impl Default for Bits {
    fn default() -> Bits {
        Bits { out: Vec::new(), used: 0, low: 0, high: 0xFFFF, waiting: 0, is_packed: false }
    }
}

impl Bits {
    fn bit(&mut self, bit: u32) {
        if self.used == 0 {
            self.out.push(0);
        }
        if let Some(last) = self.out.last_mut() {
            *last |= ((bit & 1) as u8) << self.used;
        }
        self.used = (self.used + 1) & 7;
    }

    /// Narrows the range to a part of it, and writes the bits that are certain by then.
    fn narrow(&mut self, below: u32, count: u32, total: u32) {
        let range = self.high + 1 - self.low;
        self.high = (self.low + range * (below + count) / total).wrapping_sub(1);
        self.low += range * below / total;
        while self.high & HALF == self.low & HALF {
            let bit = self.low >> 15;
            self.bit(bit);
            for _ in 0..std::mem::take(&mut self.waiting) {
                self.bit(!bit);
            }
            self.high = (self.high & !HALF) << 1 | 1;
            self.low = (self.low & !HALF) << 1;
        }
        while self.high & QUARTER == 0 && self.low & QUARTER != 0 {
            self.high = (self.high & !HALF) << 1 | HALF | 1;
            self.low = (self.low << 1) & !HALF;
            self.waiting += 1;
        }
    }

    pub fn u8(&mut self, v: u8) {
        self.narrow(u32::from(v.reverse_bits()), 1, 256);
    }

    pub fn u16(&mut self, v: u16) {
        v.to_le_bytes().into_iter().for_each(|b| self.u8(b));
    }

    pub fn u32(&mut self, v: u32) {
        v.to_le_bytes().into_iter().for_each(|b| self.u8(b));
    }

    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }

    pub fn floats(&mut self, all: impl IntoIterator<Item = f32>) {
        all.into_iter().for_each(|v| self.f32(v));
    }

    /// Its length in bytes, then the text.
    pub fn text(&mut self, text: &str) {
        let mut end = text.len().min(usize::from(u16::MAX));
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.u16(end as u16);
        text[..end].bytes().for_each(|b| self.u8(b));
    }

    /// A number below `limit`.
    pub fn below(&mut self, v: u32, limit: u32) {
        self.is_packed = true;
        if limit >= LARGEST_RANGE {
            return self.u32(v);
        }
        self.narrow(v, 1, limit);
    }

    /// A small number of a kind that came before.
    pub fn seen(&mut self, v: u32, seen: &mut Seen) {
        self.is_packed = true;
        let symbol = v + 1;
        let is_new = seen.count(symbol) == 0;
        let own = if is_new { 0 } else { symbol };
        self.narrow(seen.below(own), seen.count(own), seen.total);
        seen.add(own);
        if is_new {
            self.u32(v);
            seen.add(symbol);
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        if self.is_packed {
            self.u32(0);
        }
        self.out
    }
}
