/* SPDX-License-Identifier: BSD-3-Clause
 * Copyright (c) Contributors to the OpenEXR Project.
 *
 * Changed: ported to Rust. */

//! PIZ, the packing of OpenEXR for grainy pictures (ImfPizCompressor.cpp, ImfHuf.cpp, ImfWav.cpp): a wavelet transform of
//! whole numbers, then a Huffman code.

use super::{Reader, Result, broken};

/// Unpacks numbers of 16 bits. `channels`: width, height and 16 bit numbers per pixel of each channel, one behind the other.
pub fn unpack(data: &[u8], channels: &[(usize, usize, usize)]) -> Result<Vec<u16>> {
    let total = channels.iter().map(|(nx, ny, size)| nx * ny * size).sum();
    let mut reader = Reader::new(data);
    let (Some(min), Some(max)) = (reader.u16_le(), reader.u16_le()) else { return broken("PIZ data end too early") };
    let (min, max) = (min as usize, max as usize);
    let mut bitmap = [0u8; 8192];
    if max >= bitmap.len() {
        return broken("PIZ data have a wrong table");
    }
    if min <= max {
        let Some(bytes) = reader.bytes(max - min + 1) else { return broken("PIZ data end too early") };
        bitmap[min..=max].copy_from_slice(bytes);
    }
    let mut lut = vec![0u16; 1 << 16];
    let mut count = 0;
    for i in 0..1usize << 16 {
        if i == 0 || bitmap[i >> 3] & (1 << (i & 7)) != 0 {
            lut[count] = i as u16;
            count += 1;
        }
    }
    let length = reader.i32_le().and_then(|n| usize::try_from(n).ok());
    let Some(packed) = length.and_then(|n| reader.bytes(n)) else { return broken("PIZ data end too early") };
    let mut out = huf_uncompress(packed, total)?;
    let mut start = 0;
    for &(nx, ny, size) in channels {
        for j in 0..size {
            wav2_decode(&mut out[start + j..], nx, size, ny, nx * size, (count - 1) as u16);
        }
        start += nx * ny * size;
    }
    for value in &mut out {
        *value = lut[*value as usize];
    }
    Ok(out)
}

const ENC_SIZE: usize = (1 << 16) + 1;
const FAST_BITS: usize = 12;

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
}

impl Bits<'_> {
    /// Highest bit first; zeros behind the end.
    fn peek(&mut self, n: u32) -> u64 {
        while self.count <= 56 {
            let byte = self.data.get(self.at).copied().unwrap_or(0);
            self.at += 1;
            self.buffer |= (byte as u64) << (56 - self.count);
            self.count += 8;
        }
        self.buffer >> (64 - n)
    }

    fn take(&mut self, n: u32) -> u64 {
        let value = self.peek(n);
        self.buffer <<= n;
        self.count -= n;
        value
    }

    /// Bits used so far.
    fn used(&self) -> usize {
        self.at * 8 - self.count as usize
    }
}

fn huf_uncompress(data: &[u8], total: usize) -> Result<Vec<u16>> {
    if total == 0 {
        return Ok(Vec::new());
    }
    let mut reader = Reader::new(data);
    let head: [Option<i32>; 5] = std::array::from_fn(|_| reader.i32_le());
    let [Some(im), Some(i_max), Some(_), Some(n_bits), Some(_)] = head else { return broken("PIZ data end too early") };
    if im < 0 || im as usize >= ENC_SIZE || i_max < 0 || i_max as usize >= ENC_SIZE || n_bits < 0 {
        return broken("PIZ data have a wrong table");
    }
    let (im, i_max) = (im as usize, i_max as usize);

    /* hufUnpackEncTable */
    let mut lengths = vec![0u8; ENC_SIZE];
    let mut bits = Bits { data: &data[reader.at..], at: 0, buffer: 0, count: 0 };
    let mut i = im;
    while i <= i_max {
        let length = bits.take(6) as usize;
        let zeros = match length {
            63 => bits.take(8) as usize + 6,
            59.. => length - 59 + 2,
            _ => {
                lengths[i] = length as u8;
                1
            }
        };
        if i + zeros > i_max + 1 {
            return broken("PIZ data have a wrong table");
        }
        i += zeros;
    }
    let start = reader.at + bits.used().div_ceil(8);

    /* hufCanonicalCodeTable: longer codes come first. */
    let mut count = [0u64; 59];
    for length in &lengths {
        count[*length as usize] += 1;
    }
    let mut first = [0u64; 59];
    let mut code = 0u64;
    for length in (1..59).rev() {
        first[length] = code;
        code = (code + count[length]) >> 1;
    }
    let mut offset = [0usize; 60];
    for length in 1..59 {
        offset[length + 1] = offset[length] + count[length] as usize;
    }
    let mut symbols = vec![0u32; offset[59]];
    let mut next = offset;
    /* Symbol << 8 | length by the first bits. */
    let mut fast = vec![0u32; 1 << FAST_BITS];
    for (symbol, length) in lengths.iter().enumerate().filter(|(_, length)| **length > 0) {
        let length = *length as usize;
        let code = first[length] + (next[length] - offset[length]) as u64;
        if code >> length != 0 {
            return broken("PIZ data have a wrong table");
        }
        symbols[next[length]] = symbol as u32;
        next[length] += 1;
        if length <= FAST_BITS {
            let begin = (code as usize) << (FAST_BITS - length);
            fast[begin..begin + (1 << (FAST_BITS - length))].fill((symbol as u32) << 8 | length as u32);
        }
    }

    /* hufDecode */
    let Some(data) = data.get(start..).filter(|data| n_bits as usize <= 8 * data.len()) else {
        return broken("PIZ data end too early");
    };
    let mut bits = Bits { data, at: 0, buffer: 0, count: 0 };
    let mut out: Vec<u16> = Vec::with_capacity(total);
    /* Every turn takes at least one bit. */
    while out.len() < total && bits.used() < n_bits as usize {
        let entry = fast[bits.peek(FAST_BITS as u32) as usize];
        let symbol = if entry != 0 {
            bits.take(entry & 255);
            entry >> 8
        } else {
            let found = (FAST_BITS + 1..59).find_map(|length| {
                /* No more than 57 bits are there at once; a code of 58 bits needs more values than a picture has. */
                if length > 57 {
                    return None;
                }
                let code = bits.peek(length as u32);
                let i = code.checked_sub(first[length])?;
                (i < count[length]).then(|| (length, symbols[offset[length] + i as usize]))
            });
            let Some((length, symbol)) = found else { return broken("PIZ data have an unknown code") };
            bits.take(length as u32);
            symbol
        };
        if symbol as usize == i_max {
            let repeat = bits.take(8) as usize;
            let Some(last) = out.last().copied().filter(|_| out.len() + repeat <= total) else {
                return broken("PIZ data are too long");
            };
            out.extend(std::iter::repeat_n(last, repeat));
        } else {
            out.push(symbol as u16);
        }
    }
    if out.len() != total || bits.used() > n_bits as usize {
        return broken("PIZ data end too early");
    }
    Ok(out)
}

fn wdec14(l: u16, h: u16) -> (u16, u16) {
    let hi = h as i16 as i32;
    let ai = l as i16 as i32 + (hi & 1) + (hi >> 1);
    (ai as u16, (ai as i16 as i32 - hi) as u16)
}

fn wdec16(l: u16, h: u16) -> (u16, u16) {
    let (m, d) = (l as i32, h as i32);
    let bb = (m - (d >> 1)) & 0xffff;
    let aa = (d + bb - (1 << 15)) & 0xffff;
    (aa as u16, bb as u16)
}

/// `nx`, `ny`: size; `ox`, `oy`: distance of neighbours; `mx`: largest value.
fn wav2_decode(data: &mut [u16], nx: usize, ox: usize, ny: usize, oy: usize, mx: u16) {
    if mx < 1 << 14 {
        wav2_decode_with(data, nx, ox, ny, oy, wdec14);
    } else {
        wav2_decode_with(data, nx, ox, ny, oy, wdec16);
    }
}

fn wav2_decode_with(
    data: &mut [u16],
    nx: usize,
    ox: usize,
    ny: usize,
    oy: usize,
    dec: impl Fn(u16, u16) -> (u16, u16),
) {
    let n = nx.min(ny);
    let mut p = 1;
    while p <= n {
        p <<= 1;
    }
    p >>= 1;
    let mut p2 = p;
    p >>= 1;
    while p >= 1 {
        let (oy1, ox1) = (oy * p, ox * p);
        let mut y = 0;
        while y + p2 <= ny {
            let mut x = 0;
            while x + p2 <= nx {
                let px = y * oy + x * ox;
                let (p01, p10, p11) = (px + ox1, px + oy1, px + oy1 + ox1);
                let (i00, i10) = dec(data[px], data[p10]);
                let (i01, i11) = dec(data[p01], data[p11]);
                (data[px], data[p01]) = dec(i00, i01);
                (data[p10], data[p11]) = dec(i10, i11);
                x += p2;
            }
            if nx & p != 0 {
                let px = y * oy + x * ox;
                (data[px], data[px + oy1]) = dec(data[px], data[px + oy1]);
            }
            y += p2;
        }
        if ny & p != 0 {
            let mut x = 0;
            while x + p2 <= nx {
                let px = y * oy + x * ox;
                (data[px], data[px + ox1]) = dec(data[px], data[px + ox1]);
                x += p2;
            }
        }
        p2 = p;
        p >>= 1;
    }
}
