/* SPDX-License-Identifier: Apache-2.0 */

//! PNG files, with a deflate of its own.

/// 8 or 16 bits for each number, high byte first; `channels` 3 or 4. The numbers are sRGB.
pub(crate) fn write(width: usize, height: usize, channels: usize, bits: u8, data: &[u8]) -> Vec<u8> {
    let pixel = channels * bits as usize / 8;
    let row = width * pixel;
    debug_assert_eq!(data.len(), row * height);

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([bits, if channels == 4 { 6 } else { 2 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    /* The numbers are sRGB, for viewing (not as measured). */
    chunk(&mut out, b"sRGB", &[0]);

    /* Each row is written as the difference to its neighbours, in the way that gives the smallest numbers. */
    let mut filtered = Vec::with_capacity((row + 1) * height);
    let nothing = vec![0u8; row];
    let mut tries: [Vec<u8>; 5] = std::array::from_fn(|_| vec![0u8; row]);
    for y in 0..height {
        let line = &data[y * row..][..row];
        let above = if y > 0 { &data[(y - 1) * row..][..row] } else { &nothing[..] };
        for (kind, to) in tries.iter_mut().enumerate() {
            for i in 0..row {
                let left = if i >= pixel { line[i - pixel] } else { 0 };
                let corner = if i >= pixel { above[i - pixel] } else { 0 };
                let guess = match kind {
                    0 => 0,
                    1 => left,
                    2 => above[i],
                    3 => ((left as u16 + above[i] as u16) / 2) as u8,
                    _ => paeth(left, above[i], corner),
                };
                to[i] = line[i].wrapping_sub(guess);
            }
        }
        let size = |row: &Vec<u8>| row.iter().map(|v| (*v as i8).unsigned_abs() as u64).sum::<u64>();
        let best = (0..5).min_by_key(|kind| size(&tries[*kind])).unwrap_or(0);
        filtered.push(best as u8);
        filtered.extend_from_slice(&tries[best]);
    }
    chunk(&mut out, b"IDAT", &zlib(&filtered));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let [pa, pb, pc] = [a, b, c].map(|v| (p - v as i32).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(name);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

const CRC: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, v| CRC[((c ^ *v as u32) & 255) as usize] ^ (c >> 8))
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in data.chunks(5552) {
        for v in part {
            a += *v as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

/// Bits, the lowest first.
struct Bits {
    out: Vec<u8>,
    rest: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, bits: u32) {
        self.rest |= (value as u64) << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.out.push(self.rest as u8);
            self.rest >>= 8;
            self.count -= 8;
        }
    }

    /// Codes begin with their highest bit.
    fn code(&mut self, (code, bits): (u16, u8)) {
        self.put((code.reverse_bits() >> (16 - bits.max(1) as u32)) as u32, bits as u32);
    }
}

/// Something that was there before: how long, and how far back.
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const WINDOW: usize = 32768;

pub(crate) fn zlib(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits { out: vec![0x78, 0x9c], rest: 0, count: 0 };
    deflate(data, &mut bits);
    if bits.count > 0 {
        bits.put(0, 8 - bits.count);
    }
    bits.out.extend(adler32(data).to_be_bytes());
    bits.out
}

/// Length or distance as its code, the number of extra bits, and these.
fn length_code(length: usize) -> (usize, u32, u32) {
    if length == MAX_MATCH {
        return (285, 0, 0);
    }
    split(length - MIN_MATCH, 2, 257)
}
fn distance_code(distance: usize) -> (usize, u32, u32) {
    split(distance - 1, 1, 0)
}
/// Codes in groups of `2^group`, whose members get one extra bit more from group to group.
fn split(value: usize, group: u32, first: usize) -> (usize, u32, u32) {
    if value < 2 << group {
        return (first + value, 0, 0);
    }
    let extra = value.ilog2() - group;
    let code = first + ((extra as usize) << group) + (value >> extra);
    (code, extra, (value & ((1 << extra) - 1)) as u32)
}

fn deflate(data: &[u8], bits: &mut Bits) {
    /* A place of the data for each beginning of three bytes, and for each place the one before with the same beginning. */
    let mut head = vec![usize::MAX; 1 << 15];
    let mut before = vec![usize::MAX; WINDOW];
    let key = |i: usize| {
        let v = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], 0]);
        (v.wrapping_mul(0x9e3779b1) >> 17) as usize
    };
    /* Literals as (0, byte), others as (length, distance). */
    let mut tokens: Vec<(u16, u16)> = Vec::with_capacity(BLOCK);
    let mut i = 0;
    let longest = |i: usize, head: &[usize], before: &[usize]| {
        let mut best = (0, 0);
        if i + MIN_MATCH > data.len() {
            return best;
        }
        let most = MAX_MATCH.min(data.len() - i);
        let mut other = head[key(i)];
        for _ in 0..48 {
            if other == usize::MAX || i - other > WINDOW {
                break;
            }
            if best.0 == 0 || data[other + best.0] == data[i + best.0] {
                let same = data[i..i + most].iter().zip(&data[other..]).take_while(|(a, b)| a == b).count();
                if same > best.0 {
                    best = (same, i - other);
                    if same == most {
                        break;
                    }
                }
            }
            let next = before[other % WINDOW];
            if next == usize::MAX || next >= other {
                break;
            }
            other = next;
        }
        if best.0 < MIN_MATCH || best.0 == MIN_MATCH && best.1 > 4096 { (0, 0) } else { best }
    };
    let remember = |i: usize, head: &mut [usize], before: &mut [usize]| {
        if i + MIN_MATCH <= data.len() {
            let key = key(i);
            before[i % WINDOW] = head[key];
            head[key] = i;
        }
    };
    while i < data.len() {
        let mut found = longest(i, &head, &before);
        remember(i, &mut head, &mut before);
        /* The next place may have a longer one. */
        if found.0 > 0 && found.0 < 32 {
            let next = longest(i + 1, &head, &before);
            if next.0 > found.0 {
                found.0 = 0;
            }
        }
        if found.0 == 0 {
            tokens.push((0, data[i] as u16));
            i += 1;
        } else {
            tokens.push((found.0 as u16, (found.1 - 1) as u16));
            (i + 1..i + found.0).for_each(|i| remember(i, &mut head, &mut before));
            i += found.0;
        }
        if tokens.len() == BLOCK {
            block(&tokens, i == data.len(), bits);
            tokens.clear();
            if i == data.len() {
                return;
            }
        }
    }
    block(&tokens, true, bits);
}

const BLOCK: usize = 1 << 16;

/// One block with codes of its own.
fn block(tokens: &[(u16, u16)], last: bool, bits: &mut Bits) {
    let (mut literals, mut distances) = ([0u32; 286], [0u32; 30]);
    literals[256] = 1;
    for (length, value) in tokens {
        if *length == 0 {
            literals[*value as usize] += 1;
        } else {
            literals[length_code(*length as usize).0] += 1;
            distances[distance_code(*value as usize + 1).0] += 1;
        }
    }
    /* Some readers want two distances at least. */
    distances[0] = distances[0].max(1);
    distances[1] = distances[1].max(1);
    let (literal_bits, distance_bits) = (code_lengths(&literals, 15), code_lengths(&distances, 15));
    let count = |lengths: &[u8], least: usize| lengths.iter().rposition(|n| *n > 0).map_or(0, |i| i + 1).max(least);
    let (literal_count, distance_count) = (count(&literal_bits, 257), count(&distance_bits, 1));

    /* The lengths of the codes, with 16, 17 and 18 for repeated ones. */
    let all: Vec<u8> = literal_bits[..literal_count].iter().chain(&distance_bits[..distance_count]).copied().collect();
    let mut packed: Vec<(usize, u32, u32)> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let run = all[i..].iter().take_while(|n| **n == all[i]).count();
        if all[i] == 0 && run >= 3 {
            let run = run.min(138);
            packed.push(if run < 11 { (17, 3, run as u32 - 3) } else { (18, 7, run as u32 - 11) });
            i += run;
        } else if i > 0 && all[i] == all[i - 1] && run >= 3 {
            let run = run.min(6);
            packed.push((16, 2, run as u32 - 3));
            i += run;
        } else {
            packed.push((all[i] as usize, 0, 0));
            i += 1;
        }
    }
    let mut lengths = [0u32; 19];
    packed.iter().for_each(|(symbol, ..)| lengths[*symbol] += 1);
    let length_bits = code_lengths(&lengths, 7);
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let ordered = ORDER.map(|i| length_bits[i]);
    let length_count = count(&ordered, 4);

    bits.put(last as u32, 1);
    bits.put(2, 2);
    bits.put(literal_count as u32 - 257, 5);
    bits.put(distance_count as u32 - 1, 5);
    bits.put(length_count as u32 - 4, 4);
    ordered[..length_count].iter().for_each(|n| bits.put(*n as u32, 3));
    let length_codes = codes(&length_bits);
    for (symbol, extra, value) in packed {
        bits.code(length_codes[symbol]);
        bits.put(value, extra);
    }

    let (literal_codes, distance_codes) = (codes(&literal_bits), codes(&distance_bits));
    for (length, value) in tokens {
        if *length == 0 {
            bits.code(literal_codes[*value as usize]);
        } else {
            for ((code, extra, rest), codes) in [
                (length_code(*length as usize), &literal_codes),
                (distance_code(*value as usize + 1), &distance_codes),
            ] {
                bits.code(codes[code]);
                bits.put(rest, extra);
            }
        }
    }
    bits.code(literal_codes[256]);
}

/// How many bits each symbol gets (Huffman), `most` at most. 0 for symbols that do not occur.
fn code_lengths(counts: &[u32], most: u8) -> Vec<u8> {
    let mut counts = counts.to_vec();
    loop {
        let mut lengths = vec![0u8; counts.len()];
        /* (how often, symbols below) */
        let mut heap: std::collections::BinaryHeap<std::cmp::Reverse<(u64, usize)>> = Default::default();
        let mut parent: Vec<usize> = Vec::new();
        let mut leaves = Vec::new();
        for (symbol, count) in counts.iter().enumerate().filter(|(_, count)| **count > 0) {
            heap.push(std::cmp::Reverse((*count as u64, parent.len())));
            parent.push(usize::MAX);
            leaves.push(symbol);
        }
        if leaves.len() < 2 {
            leaves.iter().for_each(|symbol| lengths[*symbol] = 1);
            return lengths;
        }
        while heap.len() > 1 {
            let (a, b) = (heap.pop().unwrap().0, heap.pop().unwrap().0);
            let node = parent.len();
            parent.push(usize::MAX);
            parent[a.1] = node;
            parent[b.1] = node;
            heap.push(std::cmp::Reverse((a.0 + b.0, node)));
        }
        let mut depth = vec![0u32; parent.len()];
        for node in (0..parent.len() - 1).rev() {
            depth[node] = depth[parent[node]] + 1;
        }
        if depth.iter().all(|depth| *depth <= most as u32) {
            leaves.iter().enumerate().for_each(|(node, symbol)| lengths[*symbol] = depth[node] as u8);
            return lengths;
        }
        /* Too deep: less difference between rare and frequent symbols. */
        counts.iter_mut().filter(|count| **count > 0).for_each(|count| *count = (*count).div_ceil(2) + 1);
    }
}

/// The codes that belong to these lengths, shorter ones first, then in the order of the symbols.
fn codes(lengths: &[u8]) -> Vec<(u16, u8)> {
    let mut codes = vec![(0, 0); lengths.len()];
    let mut code = 0u32;
    for bits in 1..=15 {
        for (symbol, _) in lengths.iter().enumerate().filter(|(_, n)| **n == bits) {
            codes[symbol] = (code as u16, bits);
            code += 1;
        }
        code <<= 1;
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_scene::util::image_io::{Pixels, read_pixels};

    struct Chance(u64);
    impl Chance {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn known_sums() {
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e60398);
    }

    #[test]
    fn codes_of_lengths_and_distances() {
        assert_eq!(length_code(3), (257, 0, 0));
        assert_eq!(length_code(10), (264, 0, 0));
        assert_eq!(length_code(11), (265, 1, 0));
        assert_eq!(length_code(257), (284, 5, 30));
        assert_eq!(length_code(258), (285, 0, 0));
        assert_eq!(distance_code(1), (0, 0, 0));
        assert_eq!(distance_code(5), (4, 1, 0));
        assert_eq!(distance_code(32768), (29, 13, 8191));
    }

    #[test]
    fn unpacked_again_it_is_the_same() {
        let mut chance = Chance(88172645463325252);
        let mut all = vec![Vec::new(), vec![7], vec![0; 300_000], (0..=255).collect(), b"abcabcabcabcabcabcabcd".repeat(50)];
        all.push((0..200_000).map(|_| chance.next() as u8).collect());
        all.push((0..200_000).map(|i| ((i / 700) as u64 + chance.next() % 3) as u8).collect());
        /* Counts that need codes of more than 15 bits. */
        all.push((0..27u32).flat_map(|i| vec![i as u8; 1 << (i.min(17))]).collect());
        for data in all {
            let packed = zlib(&data);
            let again = render_scene::util::image_io::inflate::inflate_zlib(&packed, data.len()).unwrap();
            assert!(again == data, "{} bytes", data.len());
            assert!(packed.len() < data.len() + data.len() / 1000 + 200);
        }
    }

    #[test]
    fn read_again_it_is_the_same() {
        for (width, height, channels, bits) in [(1, 1, 3, 8), (37, 21, 4, 8), (64, 9, 3, 16), (5, 40, 4, 16)] {
            let data: Vec<u8> = (0..width * height * channels * bits as usize / 8).map(|i| (i * i / 7 + i) as u8).collect();
            let (spec, pixels) = read_pixels(&write(width, height, channels, bits, &data)).unwrap();
            assert_eq!((spec.width, spec.height, spec.nchannels), (width, height, channels));
            match pixels {
                Pixels::Byte(read) => assert_eq!(read, data),
                Pixels::Ushort(read) => {
                    let data: Vec<u16> = data.as_chunks().0.iter().map(|v| u16::from_be_bytes(*v)).collect();
                    assert_eq!(read, data);
                }
                _ => panic!("other numbers"),
            }
        }
    }
}
