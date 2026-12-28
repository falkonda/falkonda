/* SPDX-FileCopyrightText: 1999, 2002 Aladdin Enterprises. All rights reserved.
 *
 * SPDX-License-Identifier: Zlib
 *
 * By `L. Peter Deutsch <ghost@aladdin.com>`.
 *
 * Changed: ported to Rust. */

//! Port of `util/md5.cpp`.

use std::io::Read;

pub struct Md5Hash {
    /// message length in bits, LSW first.
    count: [u32; 2],
    /// digest buffer
    abcd: [u32; 4],
    /// accumulate block
    buf: [u8; 64],
}

impl Default for Md5Hash {
    fn default() -> Self {
        Self::new()
    }
}

/// `T[i] = floor(2^32 * abs(sin(i)))`
#[rustfmt::skip]
const T: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

impl Md5Hash {
    pub fn new() -> Self {
        Md5Hash { count: [0; 2], abcd: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], buf: [0; 64] }
    }

    fn process(&mut self, data: &[u8; 64]) {
        let mut x = [0u32; 16];
        for (x, b) in x.iter_mut().zip(data.chunks_exact(4)) {
            *x = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }

        let [mut a, mut b, mut c, mut d] = self.abcd;
        for (i, t) in T.iter().enumerate() {
            /* The four rounds: a = b + ((a + F(b,c,d) + X[k] + T[i]) <<< s). */
            let (f, k, s) = match i / 16 {
                0 => ((b & c) | (!b & d), i, [7, 12, 17, 22]),
                1 => ((b & d) | (c & !d), 5 * i + 1, [5, 9, 14, 20]),
                2 => (b ^ c ^ d, 3 * i + 5, [4, 11, 16, 23]),
                _ => (c ^ (b | !d), 7 * i, [6, 10, 15, 21]),
            };
            let sum = a.wrapping_add(f).wrapping_add(x[k % 16]).wrapping_add(*t);
            let new = sum.rotate_left(s[i % 4]).wrapping_add(b);
            (a, b, c, d) = (d, new, b, c);
        }

        for (sum, v) in self.abcd.iter_mut().zip([a, b, c, d]) {
            *sum = sum.wrapping_add(v);
        }
    }

    pub fn append(&mut self, data: &[u8]) {
        let mut p = data;
        let offset = (self.count[0] >> 3) as usize & 63;

        if data.is_empty() {
            return;
        }

        /* Update the message length. */
        let bits = (self.count[0] as u64 | (self.count[1] as u64) << 32).wrapping_add((data.len() as u64) << 3);
        self.count = [bits as u32, (bits >> 32) as u32];

        /* Process an initial partial block. */
        if offset != 0 {
            let copy = data.len().min(64 - offset);

            self.buf[offset..offset + copy].copy_from_slice(&p[..copy]);
            if offset + copy < 64 {
                return;
            }
            p = &p[copy..];
            let buf = self.buf;
            self.process(&buf);
        }

        /* Process full blocks. */
        while let Some((block, rest)) = p.split_first_chunk::<64>() {
            self.process(block);
            p = rest;
        }

        /* Process a final partial block. */
        self.buf[..p.len()].copy_from_slice(p);
    }

    pub fn append_file(&mut self, filepath: &std::path::Path) -> std::io::Result<()> {
        let mut f = std::fs::File::open(filepath)?;
        let mut buffer = [0u8; 1024];
        loop {
            match f.read(&mut buffer)? {
                0 => return Ok(()),
                n => self.append(&buffer[..n]),
            }
        }
    }

    fn finish(&mut self) -> [u8; 16] {
        let mut pad = [0u8; 64];
        pad[0] = 0x80;

        /* Save the length before padding. */
        let mut data = [0u8; 8];
        for (i, v) in data.iter_mut().enumerate() {
            *v = (self.count[i >> 2] >> ((i & 3) << 3)) as u8;
        }

        /* Pad to 56 bytes mod 64. */
        let n = (55u32.wrapping_sub(self.count[0] >> 3) & 63) + 1;
        self.append(&pad[..n as usize]);
        /* Append the length. */
        self.append(&data);

        let mut digest = [0u8; 16];
        for (i, v) in digest.iter_mut().enumerate() {
            *v = (self.abcd[i >> 2] >> ((i & 3) << 3)) as u8;
        }
        digest
    }

    /// The hash as 32 hexadecimal digits in capitals. Ends the calculation.
    pub fn get_hex(&mut self) -> String {
        self.finish().iter().map(|b| format!("{b:02X}")).collect()
    }
}

pub fn util_md5_string(str: &[u8]) -> String {
    let mut md5 = Md5Hash::new();
    md5.append(str);
    md5.get_hex()
}
