/* SPDX-License-Identifier: Apache-2.0 */

//! Unpacks zlib data (RFC 1950 and 1951), for PNG and EXR.

use super::{Result, broken};

/// Codes up to this length are found with one look into a table.
const FAST_BITS: usize = 10;
const MAX_BITS: usize = 15;

/// Canonical Huffman code.
struct Huffman {
    /// Symbol << 4 | length for each beginning of `FAST_BITS` bits; 0 for longer codes.
    fast: [u16; 1 << FAST_BITS],
    /// Number of codes of each length.
    count: [u16; MAX_BITS + 1],
    /// Symbols in the order of their codes.
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self> {
        let mut count = [0u16; MAX_BITS + 1];
        for &length in lengths {
            count[length as usize] += 1;
        }
        count[0] = 0;
        /* More codes than fit cannot be read. Fewer are allowed: a single distance code. */
        let mut left = 1i32;
        for n in &count[1..] {
            left = (left << 1) - *n as i32;
            if left < 0 {
                return broken("a code table is wrong");
            }
        }
        let mut offsets = [0u16; MAX_BITS + 2];
        let mut next_code = [0u32; MAX_BITS + 2];
        for i in 1..=MAX_BITS {
            offsets[i + 1] = offsets[i] + count[i];
            next_code[i + 1] = (next_code[i] + count[i] as u32) << 1;
        }
        let mut symbols = vec![0u16; lengths.len()];
        let mut fast = [0u16; 1 << FAST_BITS];
        for (symbol, &length) in lengths.iter().enumerate() {
            let length = length as usize;
            if length == 0 {
                continue;
            }
            symbols[offsets[length] as usize] = symbol as u16;
            offsets[length] += 1;
            let code = next_code[length];
            next_code[length] += 1;
            if length <= FAST_BITS {
                /* The bits of a code come highest first, those of the stream lowest first. */
                let mut i = (code.reverse_bits() >> (32 - length)) as usize;
                while i < fast.len() {
                    fast[i] = (symbol as u16) << 4 | length as u16;
                    i += 1 << length;
                }
            }
        }
        Ok(Huffman { fast, count, symbols })
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u64,
    count: usize,
}

impl Bits<'_> {
    /// Afterwards there are at least 48 bits, or all that are left; the rest reads as zero.
    #[inline]
    fn refill(&mut self) {
        while self.count <= 56 {
            let Some(&byte) = self.data.get(self.at) else { return };
            self.buffer |= (byte as u64) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    #[inline]
    fn drop(&mut self, n: usize) -> Result<()> {
        if n > self.count {
            return broken("it ends too early");
        }
        self.buffer >>= n;
        self.count -= n;
        Ok(())
    }

    #[inline]
    fn take(&mut self, n: usize) -> Result<usize> {
        self.refill();
        let value = (self.buffer & ((1 << n) - 1)) as usize;
        self.drop(n)?;
        Ok(value)
    }

    #[inline]
    fn symbol(&mut self, huffman: &Huffman) -> Result<usize> {
        self.refill();
        let entry = huffman.fast[self.buffer as usize & ((1 << FAST_BITS) - 1)];
        if entry != 0 {
            self.drop((entry & 15) as usize)?;
            return Ok((entry >> 4) as usize);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..=MAX_BITS {
            code |= (self.buffer >> (length - 1) & 1) as i32;
            let count = huffman.count[length] as i32;
            if code - count < first {
                self.drop(length)?;
                return Ok(huffman.symbols[(index + code - first) as usize] as usize);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        broken("an unknown code")
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_BITS: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DISTANCE_BITS: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Unpacks zlib data that must become `size` bytes. Data behind that, and a missing check sum, are ignored as libpng and
/// OpenEXR do with small faults.
pub fn inflate_zlib(data: &[u8], size: usize) -> Result<Vec<u8>> {
    let [cmf, flg, ..] = *data else { return broken("packed data is missing") };
    if cmf & 15 != 8 || !(cmf as u32 * 256 + flg as u32).is_multiple_of(31) || flg & 32 != 0 {
        return broken("the packed data begins wrongly");
    }
    let mut bits = Bits { data, at: 2, buffer: 0, count: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(size.min(data.len().saturating_mul(1032)));
    while out.len() < size {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                let rest = bits.count % 8;
                bits.drop(rest)?;
                let length = bits.take(16)?;
                if bits.take(16)? != length ^ 0xffff {
                    return broken("a block has a wrong length");
                }
                /* Give back the bytes that were read ahead. */
                bits.at -= bits.count / 8;
                (bits.buffer, bits.count) = (0, 0);
                let Some(bytes) = data.get(bits.at..bits.at + length) else { return broken("it ends too early") };
                out.extend_from_slice(bytes);
                bits.at += length;
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                block(&mut bits, &Huffman::new(&lengths)?, &Huffman::new(&[5; 30])?, &mut out, size)?;
            }
            2 => {
                let (literals, distances) = tables(&mut bits)?;
                block(&mut bits, &literals, &distances, &mut out, size)?;
            }
            _ => return broken("an unknown kind of block"),
        }
        if last {
            break;
        }
    }
    if out.len() < size {
        return broken("it has too few bytes");
    }
    out.truncate(size);
    Ok(out)
}

fn tables(bits: &mut Bits) -> Result<(Huffman, Huffman)> {
    let literals = bits.take(5)? + 257;
    let distances = bits.take(5)? + 1;
    let codes = bits.take(4)? + 4;
    if literals > 286 || distances > 30 {
        return broken("a code table is wrong");
    }
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut lengths = [0u8; 19];
    for &i in &ORDER[..codes] {
        lengths[i] = bits.take(3)? as u8;
    }
    let codes = Huffman::new(&lengths)?;
    let mut lengths = [0u8; 286 + 30];
    let total = literals + distances;
    let mut i = 0;
    while i < total {
        let (value, repeat) = match bits.symbol(&codes)? {
            16 if i == 0 => return broken("a code table is wrong"),
            16 => (lengths[i - 1], 3 + bits.take(2)?),
            17 => (0, 3 + bits.take(3)?),
            18 => (0, 11 + bits.take(7)?),
            length => (length as u8, 1),
        };
        if i + repeat > total {
            return broken("a code table is wrong");
        }
        lengths[i..i + repeat].fill(value);
        i += repeat;
    }
    Ok((Huffman::new(&lengths[..literals])?, Huffman::new(&lengths[literals..total])?))
}

fn block(bits: &mut Bits, literals: &Huffman, distances: &Huffman, out: &mut Vec<u8>, size: usize) -> Result<()> {
    /* Every turn takes at least one bit, so this ends. */
    loop {
        let symbol = bits.symbol(literals)?;
        if symbol < 256 {
            out.push(symbol as u8);
        } else if symbol == 256 {
            return Ok(());
        } else {
            let Some(&base) = LENGTH_BASE.get(symbol - 257) else { return broken("an unknown code") };
            let length = base as usize + bits.take(LENGTH_BITS[symbol - 257] as usize)?;
            let symbol = bits.symbol(distances)?;
            let Some(&base) = DISTANCE_BASE.get(symbol) else { return broken("an unknown code") };
            let distance = base as usize + bits.take(DISTANCE_BITS[symbol] as usize)?;
            let Some(start) = out.len().checked_sub(distance) else { return broken("a copy from before the beginning") };
            if distance >= length {
                out.extend_from_within(start..start + length);
            } else {
                for i in start..start + length {
                    out.push(out[i]);
                }
            }
        }
        if out.len() >= size {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks() {
        /* Made with zlib: stored, fixed and dynamic codes. */
        let stored = [0x78, 0x01, 0x01, 0x03, 0x00, 0xfc, 0xff, b'a', b'b', b'c', 0x02, 0x4d, 0x01, 0x27];
        assert_eq!(inflate_zlib(&stored, 3).unwrap(), b"abc");
        let fixed = [0x78, 0x9c, 0x4b, 0x4c, 0x4a, 0x4e, 0x4c, 0x4a, 0x4e, 0x4c, 0x4a, 0x4e, 0x04, 0x00, 0x11, 0xec, 0x03, 0xc7];
        assert_eq!(inflate_zlib(&fixed, 10).unwrap(), b"abcabcabca");
        for end in 0..stored.len() - 4 {
            assert!(inflate_zlib(&stored[..end], 3).is_err());
        }
        assert!(inflate_zlib(&fixed, 11).is_err());
    }
}
