/* SPDX-License-Identifier: Apache-2.0 */

//! PNG (ISO/IEC 15948). As OpenImageIO reads it: palettes become colours, 1, 2 and 4 bits become 8, a transparent colour
//! becomes an alpha channel, 16 bits stay 16 bits, nothing else is changed.

use super::{Format, ImageSpec, Pixels, Reader, Result, broken, inflate::inflate_zlib, unsupported};

#[derive(Clone, Copy)]
struct Header {
    width: usize,
    height: usize,
    depth: usize,
    color_type: u8,
    interlaced: bool,
}

impl Header {
    fn samples(&self) -> usize {
        match self.color_type {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        }
    }

    fn row_bytes(&self, width: usize) -> usize {
        (width * self.samples() * self.depth).div_ceil(8)
    }
}

struct Chunks<'a> {
    header: Header,
    palette: &'a [u8],
    transparent: Option<&'a [u8]>,
    data: Vec<u8>,
}

fn read_chunks(file: &[u8], with_data: bool) -> Result<Chunks<'_>> {
    let mut reader = Reader::new(file);
    reader.bytes(8);
    let mut header = None;
    let (mut palette, mut transparent, mut data): (&[u8], _, _) = (&[], None, Vec::new());
    /* Every turn reads at least 12 bytes. */
    while let (Some(length), Some(name)) = (reader.u32_be(), reader.array::<4>()) {
        let body = reader.bytes(length as usize);
        let Some(body) = body else {
            /* A cut off picture: what is there is not enough, `inflate` finds out. */
            break;
        };
        let check = reader.u32_be();
        if name[0] & 32 == 0 && with_data && check.is_some_and(|check| check != crc(&name, body)) {
            return broken("a check sum is wrong");
        }
        match (&name, header) {
            (b"IHDR", None) => header = Some(read_header(body)?),
            (_, None) => return broken("the header is missing"),
            (b"PLTE", _) => palette = body,
            (b"tRNS", _) => transparent = Some(body),
            (b"IDAT", _) => {
                if !with_data {
                    break;
                }
                data.extend_from_slice(body);
            }
            (b"IEND", _) => break,
            _ => {
                if name[0] & 32 == 0 && !matches!(&name, b"IHDR") {
                    return unsupported(format!("PNG with the part {} is", String::from_utf8_lossy(&name)));
                }
            }
        }
    }
    let Some(header) = header else { return broken("the header is missing") };
    if header.color_type == 3 && palette.is_empty() {
        return broken("the palette is missing");
    }
    /* Shorter ones are wrong and then ignored, as libpng does. */
    let transparent = transparent.filter(|t| match header.color_type {
        0 => t.len() == 2,
        2 => t.len() == 6,
        3 => !t.is_empty() && t.len() <= palette.len() / 3,
        _ => false,
    });
    Ok(Chunks { header, palette, transparent, data })
}

fn read_header(body: &[u8]) -> Result<Header> {
    let mut body = Reader::new(body);
    let (Some(width), Some(height), Some([depth, color_type, compression, filter, interlace])) =
        (body.u32_be(), body.u32_be(), body.array::<5>())
    else {
        return broken("the header is too short");
    };
    let depths: &[u8] = match color_type {
        0 => &[1, 2, 4, 8, 16],
        3 => &[1, 2, 4, 8],
        2 | 4 | 6 => &[8, 16],
        _ => &[],
    };
    if !depths.contains(&depth) || compression != 0 || filter != 0 || interlace > 1 {
        return broken("the header is wrong");
    }
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return broken("the size is wrong");
    }
    Ok(Header {
        width: width as usize,
        height: height as usize,
        depth: depth as usize,
        color_type,
        interlaced: interlace == 1,
    })
}

fn crc(name: &[u8; 4], body: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !name.iter().chain(body).fold(!0, |c, byte| TABLE[((c ^ *byte as u32) & 255) as usize] ^ c >> 8)
}

fn spec(chunks: &Chunks) -> ImageSpec {
    let header = &chunks.header;
    let mut nchannels = if header.color_type == 3 { 3 } else { header.samples() };
    nchannels += chunks.transparent.is_some() as usize;
    let alpha = nchannels == 2 || nchannels == 4;
    ImageSpec {
        width: header.width,
        height: header.height,
        nchannels,
        format: if header.depth == 16 { Format::USHORT } else { Format::UINT8 },
        alpha_channel: alpha.then(|| nchannels - 1),
        unassociated_alpha: true,
        colorspace: "srgb_rec709_scene",
        format_name: "png",
        tiled: false,
    }
}

pub fn read_spec(file: &[u8]) -> Result<ImageSpec> {
    Ok(spec(&read_chunks(file, false)?))
}

pub fn read_pixels(file: &[u8]) -> Result<Pixels> {
    let chunks = read_chunks(file, true)?;
    let spec = spec(&chunks);
    super::check_size(&spec)?;
    let header = chunks.header;
    let (width, height) = (header.width, header.height);

    /* First x, first y, step in x, step in y of each pass. */
    let passes: &[[usize; 4]] = if header.interlaced {
        &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]]
    } else {
        &[[0, 0, 1, 1]]
    };
    let pass_size = |[x, y, dx, dy]: [usize; 4]| {
        (width.saturating_sub(x).div_ceil(dx), height.saturating_sub(y).div_ceil(dy))
    };
    let size = passes
        .iter()
        .map(|pass| match pass_size(*pass) {
            (0, _) => 0,
            (w, h) => h * (header.row_bytes(w) + 1),
        })
        .sum();
    let mut data = inflate_zlib(&chunks.data, size)?;

    let count = width * height * spec.nchannels;
    let mut bytes = vec![0u8; if header.depth == 16 { 0 } else { count }];
    let mut shorts = vec![0u16; if header.depth == 16 { count } else { 0 }];
    let mut rows = &mut data[..];
    for &pass in passes {
        let (w, h) = pass_size(pass);
        if w == 0 {
            continue;
        }
        let row_bytes = header.row_bytes(w);
        let (pass_rows, rest) = rows.split_at_mut(h * (row_bytes + 1));
        rows = rest;
        unfilter(pass_rows, row_bytes, (header.samples() * header.depth / 8).max(1))?;
        let [x0, y0, dx, dy] = pass;
        for (j, row) in pass_rows.chunks_exact(row_bytes + 1).enumerate() {
            let start = ((y0 + j * dy) * width + x0) * spec.nchannels;
            if header.depth == 16 {
                expand16(&chunks, &row[1..], &mut shorts[start..], w, dx, spec.nchannels);
            } else {
                expand8(&chunks, &row[1..], &mut bytes[start..], w, dx, spec.nchannels)?;
            }
        }
    }
    Ok(if header.depth == 16 { Pixels::Ushort(shorts) } else { Pixels::Byte(bytes) })
}

fn unfilter(rows: &mut [u8], row_bytes: usize, bpp: usize) -> Result<()> {
    let zero = vec![0; row_bytes];
    for y in 0..rows.len() / (row_bytes + 1) {
        let (before, rest) = rows.split_at_mut(y * (row_bytes + 1));
        let above = if y == 0 { &zero[..] } else { &before[before.len() - row_bytes..] };
        let (filter, row) = rest[..row_bytes + 1].split_first_mut().expect("has a filter byte");
        match *filter {
            0 => {}
            1 => {
                for i in bpp..row_bytes {
                    row[i] = row[i].wrapping_add(row[i - bpp]);
                }
            }
            2 => {
                for (byte, above) in row.iter_mut().zip(above) {
                    *byte = byte.wrapping_add(*above);
                }
            }
            3 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { row[i - bpp] as u32 } else { 0 };
                    row[i] = row[i].wrapping_add(((left + above[i] as u32) / 2) as u8);
                }
            }
            4 => {
                for i in 0..row_bytes {
                    let (a, c) = if i >= bpp { (row[i - bpp] as i32, above[i - bpp] as i32) } else { (0, 0) };
                    let b = above[i] as i32;
                    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    let best = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    row[i] = row[i].wrapping_add(best as u8);
                }
            }
            _ => return broken("an unknown row filter"),
        }
    }
    Ok(())
}

fn expand16(chunks: &Chunks, row: &[u8], out: &mut [u16], w: usize, dx: usize, nchannels: usize) {
    let samples = chunks.header.samples();
    let value = |bytes: &[u8], i: usize| u16::from_be_bytes([bytes[2 * i], bytes[2 * i + 1]]);
    for x in 0..w {
        let pixel = &row[x * samples * 2..][..samples * 2];
        let out = &mut out[x * dx * nchannels..][..nchannels];
        for (i, out) in out[..samples].iter_mut().enumerate() {
            *out = value(pixel, i);
        }
        if let Some(transparent) = chunks.transparent {
            out[samples] = if pixel == transparent { 0 } else { 0xffff };
        }
    }
}

fn expand8(chunks: &Chunks, row: &[u8], out: &mut [u8], w: usize, dx: usize, nchannels: usize) -> Result<()> {
    let header = &chunks.header;
    if header.depth == 8 && header.color_type != 3 {
        let samples = header.samples();
        for x in 0..w {
            let pixel = &row[x * samples..][..samples];
            let out = &mut out[x * dx * nchannels..][..nchannels];
            out[..samples].copy_from_slice(pixel);
            if let Some(transparent) = chunks.transparent {
                let same = pixel.iter().zip(transparent.chunks_exact(2)).all(|(p, t)| *p == t[1]);
                out[samples] = if same { 0 } else { 255 };
            }
        }
        return Ok(());
    }
    let depth = header.depth;
    let mask = ((1u32 << depth) - 1) as u8;
    for x in 0..w {
        let bit = x * depth;
        let value = row[bit / 8] >> (8 - depth - bit % 8) & mask;
        let out = &mut out[x * dx * nchannels..][..nchannels];
        if header.color_type == 3 {
            let i = value as usize;
            /* libpng: a colour that the palette does not have is black. */
            let color = chunks.palette.get(3 * i..3 * i + 3).unwrap_or(&[0, 0, 0]);
            out[..3].copy_from_slice(color);
            if let Some(transparent) = chunks.transparent {
                out[3] = transparent.get(i).copied().unwrap_or(255);
            }
        } else {
            /* 255 / mask is a whole number for 1, 2 and 4 bits. */
            out[0] = value * (255 / mask);
            if let Some(transparent) = chunks.transparent {
                out[1] = if value == transparent[1] & mask { 0 } else { 255 };
            }
        }
    }
    Ok(())
}
