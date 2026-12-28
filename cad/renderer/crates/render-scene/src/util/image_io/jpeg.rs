/* SPDX-License-Identifier: Apache-2.0 AND IJG
 *
 * The inverse cosine transform, the upsampling and the colour conversion follow jidctint.c, jdsample.c and jdcolor.c of
 * libjpeg-turbo:
 * Copyright (C) 1991-1998, Thomas G. Lane.
 * Copyright (C) 2009-2011, 2014-2016, 2019-2020, 2022-2024, D. R. Commander.
 *
 * Changed: ported to Rust. */

//! JPEG (ITU T.81), baseline and progressive, 8 bits. The standard leaves the last bit of the colours open, so this follows
//! libjpeg-turbo with its usual settings step by step: what other programs show is what comes out here.

use super::{Format, ImageSpec, Pixels, Reader, Result, broken, unsupported};
use crate::util::task::parallel_for_rows;

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35,
    42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62,
    63,
];

#[derive(Clone, Default)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    quantization: usize,
    /// Size in blocks that the picture covers, and with the padding of whole MCUs.
    width_in_blocks: usize,
    height_in_blocks: usize,
    stride: usize,
    rows: usize,
    /// Size in samples.
    downsampled_width: usize,
    downsampled_height: usize,
    /// Quantization table at the time of the first scan of the component.
    table: Option<[u16; 64]>,
    coefficients: Vec<i16>,
}

struct Frame {
    width: usize,
    height: usize,
    progressive: bool,
    components: Vec<Component>,
    max_h: usize,
    max_v: usize,
    mcus_x: usize,
    mcus_y: usize,
}

#[derive(Default)]
struct Markers {
    jfif: bool,
    adobe: Option<u8>,
}

/// Which colours the components are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorSpace {
    Gray,
    Rgb,
    YCbCr,
    Cmyk,
    Ycck,
}

/// Up to the frame header.
fn read_frame_header(body: &[u8], progressive: bool) -> Result<Frame> {
    let mut body = Reader::new(body);
    let (Some(precision), Some(height), Some(width), Some(count)) = (body.u8(), body.u16_be(), body.u16_be(), body.u8())
    else {
        return broken("the frame header is too short");
    };
    if precision != 8 {
        return unsupported(format!("JPEG with {precision} bits is"));
    }
    if height == 0 {
        return unsupported("JPEG that tells its height at the end is");
    }
    if width == 0 {
        return broken("it has no pixels");
    }
    if !matches!(count, 1 | 3 | 4) {
        return unsupported(format!("JPEG with {count} channels is"));
    }
    let mut components = Vec::new();
    for _ in 0..count {
        let Some([id, hv, quantization]) = body.array() else { return broken("the frame header is too short") };
        let (h, v) = ((hv >> 4) as usize, (hv & 15) as usize);
        if !(1..=4).contains(&h) || !(1..=4).contains(&v) || quantization > 3 {
            return broken("the frame header is wrong");
        }
        components.push(Component { id, h, v, quantization: quantization as usize, ..Default::default() });
    }
    let max_h = components.iter().map(|c| c.h).max().unwrap_or(1);
    let max_v = components.iter().map(|c| c.v).max().unwrap_or(1);
    let (width, height) = (width as usize, height as usize);
    let (mcus_x, mcus_y) = (width.div_ceil(8 * max_h), height.div_ceil(8 * max_v));
    for c in &mut components {
        c.width_in_blocks = (width * c.h).div_ceil(8 * max_h);
        c.height_in_blocks = (height * c.v).div_ceil(8 * max_v);
        c.stride = mcus_x * c.h;
        c.rows = mcus_y * c.v;
        c.downsampled_width = (width * c.h).div_ceil(max_h);
        c.downsampled_height = (height * c.v).div_ceil(max_v);
        if max_h % c.h != 0 || max_v % c.v != 0 {
            return unsupported("JPEG with channels whose sizes do not divide each other is");
        }
    }
    Ok(Frame { width, height, progressive, components, max_h, max_v, mcus_x, mcus_y })
}

fn frame_kind(marker: u8) -> Result<Option<bool>> {
    match marker {
        0xc0 | 0xc1 => Ok(Some(false)),
        0xc2 => Ok(Some(true)),
        0xc3 | 0xc5..=0xc7 | 0xcb | 0xcd..=0xcf => unsupported("lossless and hierarchical JPEG are"),
        0xc9 | 0xca => unsupported("JPEG with arithmetic coding is"),
        _ => Ok(None),
    }
}

/// The next marker and its body. `None` at the end.
fn next_marker<'a>(reader: &mut Reader<'a>) -> Option<(u8, &'a [u8])> {
    /* Every turn reads at least a byte. */
    loop {
        while reader.u8()? != 0xff {}
        let mut marker = 0xff;
        while marker == 0xff {
            marker = reader.u8()?;
        }
        match marker {
            0 | 0x01 | 0xd0..=0xd8 => continue,
            0xd9 => return Some((marker, &[])),
            _ => {
                let length = reader.u16_be()? as usize;
                return Some((marker, reader.bytes(length.checked_sub(2)?)?));
            }
        }
    }
}

pub fn read_spec(file: &[u8]) -> Result<ImageSpec> {
    let mut reader = Reader::new(file);
    while let Some((marker, body)) = next_marker(&mut reader) {
        if let Some(progressive) = frame_kind(marker)? {
            return Ok(spec(&read_frame_header(body, progressive)?));
        }
        if matches!(marker, 0xd9 | 0xda) {
            break;
        }
    }
    broken("the frame header is missing")
}

fn spec(frame: &Frame) -> ImageSpec {
    ImageSpec {
        width: frame.width,
        height: frame.height,
        /* Four are ink colours, which become red, green and blue. */
        nchannels: frame.components.len().min(3),
        format: Format::UINT8,
        alpha_channel: None,
        unassociated_alpha: false,
        colorspace: "srgb_rec709_scene",
        format_name: "jpeg",
        tiled: false,
    }
}

#[derive(Clone)]
struct Huffman {
    /// Value << 8 | length for each beginning of 9 bits, 0 for longer codes.
    fast: [u16; 512],
    /// Largest code of each length, moved to 16 bits, plus one.
    max_code: [u32; 18],
    delta: [i32; 17],
    values: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8; 16], values: &[u8]) -> Result<Self> {
        let mut table =
            Huffman { fast: [0; 512], max_code: [0; 18], delta: [0; 17], values: values.to_vec() };
        let (mut code, mut k) = (0u32, 0usize);
        for length in 1..=16 {
            table.delta[length] = k as i32 - code as i32;
            for _ in 0..counts[length - 1] {
                if length <= 9 {
                    let first = (code << (9 - length)) as usize;
                    let Some(entries) = table.fast.get_mut(first..first + (1 << (9 - length))) else {
                        return broken("a code table is wrong");
                    };
                    entries.fill((values[k] as u16) << 8 | length as u16);
                }
                code += 1;
                k += 1;
            }
            if code > 1 << length {
                return broken("a code table is wrong");
            }
            table.max_code[length] = code << (16 - length);
            code <<= 1;
        }
        table.max_code[17] = u32::MAX;
        Ok(table)
    }
}

/// The bits of a scan up to the next marker; behind that come zeros, as in libjpeg.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
    /// Bits that were made up behind the end.
    missing: u32,
}

impl Bits<'_> {
    #[inline]
    fn refill(&mut self) {
        while self.count <= 56 {
            let byte = match self.data.get(self.at) {
                Some(0xff) if self.data.get(self.at + 1) == Some(&0) => {
                    self.at += 2;
                    0xff
                }
                Some(0xff) | None => {
                    self.missing += 8;
                    0
                }
                Some(byte) => {
                    self.at += 1;
                    *byte
                }
            };
            self.buffer |= (byte as u64) << (56 - self.count);
            self.count += 8;
        }
    }

    #[inline]
    fn take(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if self.count < n {
            self.refill();
        }
        let value = (self.buffer >> (64 - n)) as i32;
        self.buffer <<= n;
        self.count -= n;
        value
    }

    #[inline]
    fn code(&mut self, table: &Huffman) -> Result<u8> {
        if self.count < 16 {
            self.refill();
        }
        let entry = table.fast[(self.buffer >> 55) as usize];
        if entry != 0 {
            let length = (entry & 255) as u32;
            self.buffer <<= length;
            self.count -= length;
            return Ok((entry >> 8) as u8);
        }
        let next = (self.buffer >> 48) as u32;
        let mut length = 10;
        while next >= table.max_code[length] {
            length += 1;
        }
        if length > 16 {
            return broken("an unknown code");
        }
        let code = (next >> (16 - length)) as i32;
        self.buffer <<= length;
        self.count -= length as u32;
        match table.values.get((code + table.delta[length]) as usize) {
            Some(value) => Ok(*value),
            None => broken("an unknown code"),
        }
    }

    /// `HUFF_EXTEND`
    #[inline]
    fn signed(&mut self, n: u32) -> i32 {
        let value = self.take(n);
        if n > 0 && value < 1 << (n - 1) { value - (1 << n) + 1 } else { value }
    }

    /// The whole scan was made up: the file is cut off.
    fn is_past_end(&self) -> bool {
        self.missing > 64
    }
}

struct Scan {
    /// Component, DC table, AC table.
    components: Vec<(usize, usize, usize)>,
    first: usize,
    last: usize,
    high: u32,
    low: u32,
}

struct Tables {
    quantization: [Option<[u16; 64]>; 4],
    dc: [Option<Huffman>; 4],
    ac: [Option<Huffman>; 4],
    restart_interval: usize,
}

fn read_tables(marker: u8, body: &[u8], tables: &mut Tables) -> Result<()> {
    let mut body = Reader::new(body);
    match marker {
        0xdb => {
            while let Some(head) = body.u8() {
                let mut table = [0u16; 64];
                for i in ZIGZAG {
                    let value = if head >> 4 == 0 { body.u8().map(u16::from) } else { body.u16_be() };
                    let Some(value) = value else { return broken("a quantization table is too short") };
                    table[i as usize] = value;
                }
                let Some(place) = tables.quantization.get_mut((head & 15) as usize) else {
                    return broken("a quantization table has a wrong number");
                };
                *place = Some(table);
            }
        }
        0xc4 => {
            while let Some(head) = body.u8() {
                let Some(counts) = body.array::<16>() else { return broken("a code table is too short") };
                let total = counts.iter().map(|n| *n as usize).sum();
                let Some(values) = body.bytes(total) else { return broken("a code table is too short") };
                let kind = if head >> 4 == 0 { &mut tables.dc } else { &mut tables.ac };
                let Some(place) = kind.get_mut((head & 15) as usize).filter(|_| total <= 256) else {
                    return broken("a code table is wrong");
                };
                *place = Some(Huffman::new(&counts, values)?);
            }
        }
        0xdd => tables.restart_interval = body.u16_be().unwrap_or(0) as usize,
        _ => {}
    }
    Ok(())
}

fn read_scan_header(body: &[u8], frame: &Frame) -> Result<Scan> {
    let mut body = Reader::new(body);
    let count = body.u8().unwrap_or(0) as usize;
    if !(1..=frame.components.len()).contains(&count) {
        return broken("a scan header is wrong");
    }
    let mut components: Vec<(usize, usize, usize)> = Vec::new();
    for _ in 0..count {
        let Some([id, tables]) = body.array() else { return broken("a scan header is too short") };
        let index = frame.components.iter().position(|c| c.id == id);
        let Some(index) = index.filter(|i| components.iter().all(|c| c.0 != *i)) else {
            return broken("a scan has an unknown channel");
        };
        if tables >> 4 > 3 || tables & 15 > 3 {
            return broken("a scan header is wrong");
        }
        components.push((index, (tables >> 4) as usize, (tables & 15) as usize));
    }
    let Some([first, last, bits]) = body.array() else { return broken("a scan header is too short") };
    let scan = if frame.progressive {
        Scan {
            components,
            first: first as usize,
            last: last as usize,
            high: (bits >> 4) as u32,
            low: (bits & 15) as u32,
        }
    } else {
        Scan { components, first: 0, last: 63, high: 0, low: 0 }
    };
    if frame.progressive {
        let ac = scan.first > 0;
        if scan.last > 63
            || scan.first > scan.last
            || ac && scan.components.len() > 1
            || !ac && scan.last != 0
            || scan.low > 13
            || scan.high > 13
        {
            return broken("a scan header is wrong");
        }
    }
    Ok(scan)
}

/// Reads one scan into the coefficients. Gives how many bytes it took.
fn read_scan(data: &[u8], frame: &mut Frame, scan: &Scan, tables: &Tables) -> Result<usize> {
    let progressive = frame.progressive;
    for &(c, dc, ac) in &scan.components {
        let needs_dc = scan.first == 0 && scan.high == 0;
        let needs_ac = if progressive { scan.first > 0 } else { true };
        if needs_dc && tables.dc[dc].is_none() || needs_ac && tables.ac[ac].is_none() {
            return broken("a code table is missing");
        }
        let component = &mut frame.components[c];
        if component.table.is_none() {
            component.table = tables.quantization[component.quantization];
        }
        if component.table.is_none() {
            return broken("a quantization table is missing");
        }
        if component.coefficients.is_empty() {
            component.coefficients = vec![0; component.stride * component.rows * 64];
        }
    }

    /* A scan of one component has only the blocks that the picture covers, one by one. */
    let single = scan.components.len() == 1;
    let (units_x, units_y) = if single {
        let c = &frame.components[scan.components[0].0];
        (c.width_in_blocks, c.height_in_blocks)
    } else {
        (frame.mcus_x, frame.mcus_y)
    };

    let mut bits = Bits { data, at: 0, buffer: 0, count: 0, missing: 0 };
    let mut last_dc = [0i32; 4];
    let mut eob_run = 0u32;
    let mut left = if tables.restart_interval == 0 { usize::MAX } else { tables.restart_interval };
    let mut next_restart = 0u8;
    for unit in 0..units_x * units_y {
        if left == 0 {
            left = tables.restart_interval;
            (bits.buffer, bits.count, bits.missing) = (0, 0, 0);
            (last_dc, eob_run) = ([0; 4], 0);
            /* To the marker, over bytes that belong to nothing. */
            while bits.at + 1 < data.len() && !(data[bits.at] == 0xff && !matches!(data[bits.at + 1], 0 | 0xff)) {
                bits.at += 1;
            }
            if data.get(bits.at + 1) != Some(&(0xd0 + next_restart)) {
                return broken("a restart marker is missing");
            }
            bits.at += 2;
            next_restart = (next_restart + 1) & 7;
        }
        left -= 1;
        if bits.is_past_end() {
            return broken("it ends too early");
        }
        for (i, &(c, dc, ac)) in scan.components.iter().enumerate() {
            let component = &mut frame.components[c];
            let (h, v) = if single { (1, 1) } else { (component.h, component.v) };
            for j in 0..h * v {
                let (x, y) = ((unit % units_x) * h + j % h, (unit / units_x) * v + j / h);
                let start = (y * component.stride + x) * 64;
                let block: &mut [i16; 64] =
                    (&mut component.coefficients[start..start + 64]).try_into().expect("64 numbers");
                let (dc, ac) = (tables.dc[dc].as_ref(), tables.ac[ac].as_ref());
                if !progressive {
                    let (Some(dc), Some(ac)) = (dc, ac) else { return broken("a code table is missing") };
                    baseline_block(&mut bits, block, &mut last_dc[i], dc, ac)?;
                } else if scan.first == 0 {
                    if scan.high == 0 {
                        let Some(dc) = dc else { return broken("a code table is missing") };
                        let size = bits.code(dc)? as u32;
                        if size > 16 {
                            return broken("a number is too large");
                        }
                        last_dc[i] = last_dc[i].wrapping_add(bits.signed(size));
                        block[0] = (last_dc[i] << scan.low) as i16;
                    } else if bits.take(1) != 0 {
                        block[0] |= 1 << scan.low;
                    }
                } else {
                    let Some(ac) = ac else { return broken("a code table is missing") };
                    if scan.high == 0 {
                        first_ac(&mut bits, block, scan, ac, &mut eob_run)?;
                    } else {
                        refine_ac(&mut bits, block, scan, ac, &mut eob_run)?;
                    }
                }
            }
        }
    }
    Ok(bits.at)
}

fn baseline_block(bits: &mut Bits, block: &mut [i16; 64], last_dc: &mut i32, dc: &Huffman, ac: &Huffman) -> Result<()> {
    let size = bits.code(dc)? as u32;
    if size > 16 {
        return broken("a number is too large");
    }
    *last_dc = last_dc.wrapping_add(bits.signed(size));
    block[0] = *last_dc as i16;
    let mut k = 1;
    while k < 64 {
        let code = bits.code(ac)?;
        let (run, size) = ((code >> 4) as usize, (code & 15) as u32);
        if size == 0 {
            if run != 15 {
                break;
            }
            k += 16;
            continue;
        }
        k += run;
        let value = bits.signed(size);
        let Some(i) = ZIGZAG.get(k) else { return broken("a block has too many numbers") };
        block[*i as usize] = value as i16;
        k += 1;
    }
    Ok(())
}

fn first_ac(bits: &mut Bits, block: &mut [i16; 64], scan: &Scan, ac: &Huffman, eob_run: &mut u32) -> Result<()> {
    if *eob_run > 0 {
        *eob_run -= 1;
        return Ok(());
    }
    let mut k = scan.first;
    while k <= scan.last {
        let code = bits.code(ac)?;
        let (run, size) = ((code >> 4) as u32, (code & 15) as u32);
        if size == 0 {
            if run != 15 {
                *eob_run = (1 << run) - 1 + bits.take(run) as u32;
                break;
            }
            k += 16;
            continue;
        }
        k += run as usize;
        let value = bits.signed(size);
        let Some(i) = ZIGZAG.get(k) else { return broken("a block has too many numbers") };
        block[*i as usize] = (value << scan.low) as i16;
        k += 1;
    }
    Ok(())
}

fn refine_ac(bits: &mut Bits, block: &mut [i16; 64], scan: &Scan, ac: &Huffman, eob_run: &mut u32) -> Result<()> {
    let one = 1i16 << scan.low;
    let refine = |bits: &mut Bits, value: &mut i16| {
        if bits.take(1) != 0 && *value & one == 0 {
            *value = value.wrapping_add(if *value >= 0 { one } else { -one });
        }
    };
    let mut k = scan.first;
    if *eob_run == 0 {
        while k <= scan.last {
            let code = bits.code(ac)?;
            let (mut run, size) = ((code >> 4) as u32, code & 15);
            let mut value = 0;
            if size != 0 {
                value = if bits.take(1) != 0 { one } else { -one };
            } else if run != 15 {
                *eob_run = (1 << run) + bits.take(run) as u32;
                break;
            }
            while k <= scan.last {
                let place = &mut block[ZIGZAG[k] as usize];
                if *place != 0 {
                    refine(bits, place);
                } else {
                    if run == 0 {
                        if value != 0 {
                            *place = value;
                        }
                        break;
                    }
                    run -= 1;
                }
                k += 1;
            }
            k += 1;
        }
    }
    if *eob_run > 0 {
        while k <= scan.last {
            let place = &mut block[ZIGZAG[k] as usize];
            if *place != 0 {
                refine(bits, place);
            }
            k += 1;
        }
        *eob_run -= 1;
    }
    Ok(())
}

/// `jpeg_idct_islow`: accurate integer transform of 8 x 8 numbers, with the pixels moved to 0..255.
fn idct(coefficients: &[i16], table: &[u16; 64], out: &mut [u8], stride: usize) {
    const CONST_BITS: i32 = 13;
    const PASS1_BITS: i32 = 2;
    const FIX_0_298631336: i32 = 2446;
    const FIX_0_390180644: i32 = 3196;
    const FIX_0_541196100: i32 = 4433;
    const FIX_0_765366865: i32 = 6270;
    const FIX_0_899976223: i32 = 7373;
    const FIX_1_175875602: i32 = 9633;
    const FIX_1_501321110: i32 = 12299;
    const FIX_1_847759065: i32 = 15137;
    const FIX_1_961570560: i32 = 16069;
    const FIX_2_053119869: i32 = 16819;
    const FIX_2_562915447: i32 = 20995;
    const FIX_3_072711026: i32 = 25172;

    #[inline(always)]
    fn pass(v: [i32; 8], shift: i32) -> [i32; 8] {
        /* Even part. Broken files can have huge numbers, which wrap around. */
        let z1 = v[2].wrapping_add(v[6]).wrapping_mul(FIX_0_541196100);
        let tmp2 = z1.wrapping_add(v[6].wrapping_mul(-FIX_1_847759065));
        let tmp3 = z1.wrapping_add(v[2].wrapping_mul(FIX_0_765366865));
        let tmp0 = v[0].wrapping_add(v[4]) << CONST_BITS;
        let tmp1 = v[0].wrapping_sub(v[4]) << CONST_BITS;
        let tmp10 = tmp0.wrapping_add(tmp3);
        let tmp13 = tmp0.wrapping_sub(tmp3);
        let tmp11 = tmp1.wrapping_add(tmp2);
        let tmp12 = tmp1.wrapping_sub(tmp2);

        /* Odd part. */
        let (t0, t1, t2, t3) = (v[7], v[5], v[3], v[1]);
        let z1 = t0.wrapping_add(t3);
        let z2 = t1.wrapping_add(t2);
        let z3 = t0.wrapping_add(t2);
        let z4 = t1.wrapping_add(t3);
        let z5 = z3.wrapping_add(z4).wrapping_mul(FIX_1_175875602);
        let t0 = t0.wrapping_mul(FIX_0_298631336);
        let t1 = t1.wrapping_mul(FIX_2_053119869);
        let t2 = t2.wrapping_mul(FIX_3_072711026);
        let t3 = t3.wrapping_mul(FIX_1_501321110);
        let z1 = z1.wrapping_mul(-FIX_0_899976223);
        let z2 = z2.wrapping_mul(-FIX_2_562915447);
        let z3 = z3.wrapping_mul(-FIX_1_961570560).wrapping_add(z5);
        let z4 = z4.wrapping_mul(-FIX_0_390180644).wrapping_add(z5);
        let t0 = t0.wrapping_add(z1).wrapping_add(z3);
        let t1 = t1.wrapping_add(z2).wrapping_add(z4);
        let t2 = t2.wrapping_add(z2).wrapping_add(z3);
        let t3 = t3.wrapping_add(z1).wrapping_add(z4);

        let descale = |x: i32| x.wrapping_add(1 << (shift - 1)) >> shift;
        [
            descale(tmp10.wrapping_add(t3)),
            descale(tmp11.wrapping_add(t2)),
            descale(tmp12.wrapping_add(t1)),
            descale(tmp13.wrapping_add(t0)),
            descale(tmp13.wrapping_sub(t0)),
            descale(tmp12.wrapping_sub(t1)),
            descale(tmp11.wrapping_sub(t2)),
            descale(tmp10.wrapping_sub(t3)),
        ]
    }

    let mut work = [0i32; 64];
    for x in 0..8 {
        let v = std::array::from_fn(|y| coefficients[y * 8 + x] as i32 * table[y * 8 + x] as i32);
        if v[1..] == [0; 7] {
            for y in 0..8 {
                work[y * 8 + x] = v[0] << PASS1_BITS;
            }
            continue;
        }
        for (y, value) in pass(v, CONST_BITS - PASS1_BITS).into_iter().enumerate() {
            work[y * 8 + x] = value;
        }
    }
    for y in 0..8 {
        let v = std::array::from_fn(|x| work[y * 8 + x]);
        let row = pass(v, CONST_BITS + PASS1_BITS + 3);
        for (out, value) in out[y * stride..][..8].iter_mut().zip(row) {
            *out = value.saturating_add(128).clamp(0, 255) as u8;
        }
    }
}

/// The samples of a component, `stride * 8` in a row.
fn samples(component: &Component) -> Vec<u8> {
    let stride = component.stride * 8;
    let mut samples = vec![128u8; stride * component.rows * 8];
    let Some(table) = &component.table else { return samples };
    if component.coefficients.is_empty() {
        return samples;
    }
    parallel_for_rows(&mut samples, stride * 8, 4, |row, out| {
        for x in 0..component.stride {
            let start = (row * component.stride + x) * 64;
            idct(&component.coefficients[start..start + 64], table, &mut out[x * 8..], stride);
        }
    });
    samples
}

/// One row of the picture out of a component, as wide as the picture (`jdsample.c`).
fn upsample(frame: &Frame, component: &Component, samples: &[u8], y: usize, out: &mut Vec<u8>) {
    let stride = component.stride * 8;
    let width = component.downsampled_width;
    let row = |y: usize| &samples[y.min(component.downsampled_height - 1) * stride..][..width];
    let (h, v) = (frame.max_h / component.h, frame.max_v / component.v);
    let this = row(y / v);
    /* The row that is nearer to this one than any other but its own. */
    let near = if y.is_multiple_of(2) { row((y / 2).saturating_sub(1)) } else { row(y / 2 + 1) };
    out.clear();
    match (h, v) {
        (1, 1) => out.extend_from_slice(this),
        (2, 1) if width > 2 => {
            let last = width - 1;
            let at = |x: usize| this[x] as u32;
            out.push(this[0]);
            out.push(((at(0) * 3 + at(1) + 2) >> 2) as u8);
            for x in 1..last {
                out.push(((at(x) * 3 + at(x - 1) + 1) >> 2) as u8);
                out.push(((at(x) * 3 + at(x + 1) + 2) >> 2) as u8);
            }
            out.push(((at(last) * 3 + at(last - 1) + 1) >> 2) as u8);
            out.push(this[last]);
        }
        (1, 2) => {
            let bias = if y.is_multiple_of(2) { 1 } else { 2 };
            out.extend(this.iter().zip(near).map(|(a, b)| ((*a as u32 * 3 + *b as u32 + bias) >> 2) as u8));
        }
        (2, 2) if width > 2 => {
            let last = width - 1;
            let at = |x: usize| this[x] as u32 * 3 + near[x] as u32;
            out.push(((at(0) * 4 + 8) >> 4) as u8);
            out.push(((at(0) * 3 + at(1) + 7) >> 4) as u8);
            for x in 1..last {
                out.push(((at(x) * 3 + at(x - 1) + 8) >> 4) as u8);
                out.push(((at(x) * 3 + at(x + 1) + 7) >> 4) as u8);
            }
            out.push(((at(last) * 3 + at(last - 1) + 8) >> 4) as u8);
            out.push(((at(last) * 4 + 7) >> 4) as u8);
        }
        _ => {
            for sample in this {
                out.extend(std::iter::repeat_n(*sample, h));
            }
        }
    }
    out.truncate(frame.width);
}

fn color_space(frame: &Frame, markers: &Markers) -> ColorSpace {
    let ids: Vec<u8> = frame.components.iter().map(|c| c.id).collect();
    match (ids.len(), markers.adobe) {
        (1, _) => ColorSpace::Gray,
        (3, _) if markers.jfif => ColorSpace::YCbCr,
        (3, Some(0)) => ColorSpace::Rgb,
        (3, Some(_)) => ColorSpace::YCbCr,
        (3, None) if ids == *b"RGB" => ColorSpace::Rgb,
        (3, None) => ColorSpace::YCbCr,
        (_, Some(2)) => ColorSpace::Ycck,
        _ => ColorSpace::Cmyk,
    }
}

/// `ycc_rgb_convert`
#[inline(always)]
fn ycc_to_rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    const ONE_HALF: i32 = 1 << 15;
    let (y, cb, cr) = (y as i32, cb as i32 - 128, cr as i32 - 128);
    let r = y + ((91881 * cr + ONE_HALF) >> 16);
    let g = y + ((-22554 * cb - 46802 * cr + ONE_HALF) >> 16);
    let b = y + ((116130 * cb + ONE_HALF) >> 16);
    [r, g, b].map(|c| c.clamp(0, 255) as u8)
}

/// OpenImageIO's `cmyk_to_rgb`; the file has one minus the amount of ink.
fn cmyk_to_rgb(cmyk: [u8; 4]) -> [u8; 3] {
    let [c, m, y, k] = cmyk.map(|v| v as f32 * (1.0 / 255.0));
    [c * k, m * k, y * k].map(|v| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8)
}

pub fn read_pixels(file: &[u8]) -> Result<Pixels> {
    let mut reader = Reader::new(file);
    let mut frame: Option<Frame> = None;
    let mut tables = Tables {
        quantization: [None; 4],
        dc: [const { None }; 4],
        ac: [const { None }; 4],
        restart_interval: 0,
    };
    let mut markers = Markers::default();
    let mut scans = 0;
    while let Some((marker, body)) = next_marker(&mut reader) {
        if let Some(progressive) = frame_kind(marker)? {
            if frame.is_some() {
                return broken("it has two frames");
            }
            let new = read_frame_header(body, progressive)?;
            super::check_size(&spec(&new))?;
            frame = Some(new);
            continue;
        }
        match marker {
            0xe0 => markers.jfif |= body.starts_with(b"JFIF\0"),
            0xee if body.starts_with(b"Adobe") => markers.adobe = body.get(11).copied().or(markers.adobe),
            0xda => {
                let Some(frame) = &mut frame else { return broken("the frame header is missing") };
                let scan = read_scan_header(body, frame)?;
                /* A small file could ask for the work of a large one again and again. */
                scans += 1;
                if scans > 1000 {
                    return broken("it has too many scans");
                }
                reader.at += read_scan(&file[reader.at..], frame, &scan, &tables)?;
            }
            0xd9 => break,
            _ => read_tables(marker, body, &mut tables)?,
        }
    }
    let Some(frame) = frame else { return broken("the frame header is missing") };
    if frame.components.iter().any(|c| c.coefficients.is_empty()) {
        return broken("a channel is missing");
    }

    let color_space = color_space(&frame, &markers);
    let samples: Vec<Vec<u8>> = frame.components.iter().map(samples).collect();
    let nchannels = frame.components.len().min(3);
    let mut pixels = vec![0u8; frame.width * frame.height * nchannels];
    parallel_for_rows(&mut pixels, frame.width * nchannels, 32, |y, out| {
        let mut rows = [const { Vec::new() }; 4];
        for ((component, samples), row) in frame.components.iter().zip(&samples).zip(&mut rows) {
            upsample(&frame, component, samples, y, row);
        }
        let [a, b, c, d] = &rows;
        if color_space == ColorSpace::Gray {
            out.copy_from_slice(a);
            return;
        }
        for (x, out) in out.chunks_exact_mut(3).enumerate() {
            let rgb = match color_space {
                ColorSpace::Gray | ColorSpace::Rgb => [a[x], b[x], c[x]],
                ColorSpace::YCbCr => ycc_to_rgb(a[x], b[x], c[x]),
                ColorSpace::Cmyk => cmyk_to_rgb([a[x], b[x], c[x], d[x]]),
                ColorSpace::Ycck => {
                    let [r, g, b] = ycc_to_rgb(a[x], b[x], c[x]);
                    cmyk_to_rgb([255 - r, 255 - g, 255 - b, d[x]])
                }
            };
            out.copy_from_slice(&rgb);
        }
    });
    Ok(Pixels::Byte(pixels))
}
