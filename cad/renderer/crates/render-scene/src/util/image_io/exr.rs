/* SPDX-License-Identifier: Apache-2.0 */

//! OpenEXR: the first part of a file, in rows or tiles, with the packings none, RLE, ZIP, PIZ, PXR24 and B44. Channels are
//! put in the order that OpenImageIO gives them: red, green, blue, alpha, then the others.

use render_math::half::Half;

use super::{Format, ImageSpec, Pixels, Reader, Result, broken, exr_piz, inflate_zlib, unsupported};
use crate::util::task::parallel_map;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PixelType {
    Uint,
    Half,
    Float,
}

impl PixelType {
    fn size(self) -> usize {
        if self == PixelType::Half { 2 } else { 4 }
    }
}

struct Channel {
    name: String,
    pixel_type: PixelType,
    p_linear: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Compression {
    None,
    Rle,
    Zips,
    Zip,
    Piz,
    Pxr24,
    B44,
}

struct Header {
    /// In the order of the file.
    channels: Vec<Channel>,
    /// Places in `channels` in the order of the picture.
    order: Vec<usize>,
    compression: Compression,
    width: usize,
    height: usize,
    min_y: i64,
    /// Size of tiles, and whether there are smaller pictures of the same.
    tiles: Option<(usize, usize)>,
    /// Chunks begin with the number of the part.
    multipart: bool,
    offsets: Vec<u64>,
}

fn special_index(suffix: &str) -> usize {
    match suffix.to_ascii_lowercase().as_str() {
        "r" | "red" | "real" | "y" => 0,
        "g" | "green" | "imag" => 1,
        "b" | "blue" => 2,
        "a" | "alpha" => 3,
        "ar" | "ra" => 4,
        "ag" | "ga" => 5,
        "ab" | "ba" => 6,
        "z" | "depth" => 7,
        "zback" => 8,
        _ => 1000,
    }
}

fn split_name(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or(("", name))
}

fn text<'a>(reader: &mut Reader<'a>) -> Option<&'a str> {
    let rest = reader.data.get(reader.at..)?;
    let length = rest.iter().take(256).position(|b| *b == 0)?;
    reader.at += length + 1;
    std::str::from_utf8(&rest[..length]).ok()
}

fn read_header(file: &[u8]) -> Result<Header> {
    let Some(header) = read_header_parts(file) else { return broken("the header ends too early") };
    header
}

fn read_header_parts(file: &[u8]) -> Option<Result<Header>> {
    let mut reader = Reader::new(file);
    reader.i32_le()?;
    let version = reader.i32_le()?;
    if version & 255 != 2 {
        return Some(unsupported(format!("EXR of version {} is", version & 255)));
    }
    if version & 0x800 != 0 {
        return Some(unsupported("EXR with several depths per pixel is"));
    }
    let multipart = version & 0x1000 != 0;
    let mut tiled = version & 0x200 != 0;

    let mut channels = Vec::new();
    let mut compression = None;
    let mut window = None;
    let mut tiles = None;
    let mut chunk_count = None;
    /* Attributes until an empty name; every turn reads at least 10 bytes. */
    loop {
        let name = text(&mut reader)?;
        if name.is_empty() {
            break;
        }
        let kind = text(&mut reader)?;
        let size = usize::try_from(reader.i32_le()?).ok()?;
        let mut value = Reader::new(reader.bytes(size)?);
        match (name, kind) {
            ("channels", "chlist") => loop {
                let name = text(&mut value)?;
                if name.is_empty() {
                    break;
                }
                let pixel_type = match value.i32_le()? {
                    0 => PixelType::Uint,
                    1 => PixelType::Half,
                    2 => PixelType::Float,
                    _ => return Some(broken("a channel has an unknown type")),
                };
                let p_linear = value.array::<4>()?[0] != 0;
                if (value.i32_le()?, value.i32_le()?) != (1, 1) {
                    return Some(unsupported("EXR with channels of less size (luminance and chroma) is"));
                }
                channels.push(Channel { name: name.into(), pixel_type, p_linear });
            },
            ("compression", _) => {
                compression = Some(match value.u8()? {
                    0 => Compression::None,
                    1 => Compression::Rle,
                    2 => Compression::Zips,
                    3 => Compression::Zip,
                    4 => Compression::Piz,
                    5 => Compression::Pxr24,
                    6 | 7 => Compression::B44,
                    8 | 9 => return Some(unsupported("EXR with DWA packing is")),
                    _ => return Some(unsupported("EXR with this packing is")),
                });
            }
            ("dataWindow", _) => {
                let v: [Option<i32>; 4] = std::array::from_fn(|_| value.i32_le());
                window = Some([v[0]? as i64, v[1]? as i64, v[2]? as i64, v[3]? as i64]);
            }
            ("tiles", _) => {
                let (w, h) = (value.i32_le()?, value.i32_le()?);
                if w <= 0 || h <= 0 {
                    return Some(broken("the size of the tiles is wrong"));
                }
                tiles = Some((w as usize, h as usize, value.u8()?));
            }
            ("type", _) => match value.data {
                b"scanlineimage" => tiled = false,
                b"tiledimage" => tiled = true,
                _ => return Some(unsupported("EXR with several depths per pixel is")),
            },
            ("chunkCount", _) => chunk_count = usize::try_from(value.i32_le()?).ok(),
            _ => {}
        }
    }
    /* The other parts of the file stand between the first header and the tables; an empty header ends them. */
    if multipart {
        loop {
            if text(&mut reader.clone())?.is_empty() {
                reader.at += 1;
                break;
            }
            while !text(&mut reader)?.is_empty() {
                text(&mut reader)?;
                let size = usize::try_from(reader.i32_le()?).ok()?;
                reader.bytes(size)?;
            }
        }
    }

    let (Some(compression), Some([x0, y0, x1, y1])) = (compression, window) else {
        return Some(broken("the header lacks the size or the packing"));
    };
    if channels.is_empty() || x1 < x0 || y1 < y0 {
        return Some(broken("it has no pixels"));
    }
    if channels.len() > 1024 {
        return Some(unsupported("EXR with so many channels is"));
    }
    let (width, height) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
    if width > 1 << 24 || height > 1 << 24 {
        return Some(unsupported(format!("a picture of {width} x {height} pixels is")));
    }
    let tiles = match (tiled, tiles) {
        (false, _) => None,
        (true, Some(tiles)) => Some(tiles),
        (true, None) => return Some(broken("the size of the tiles is missing")),
    };
    /* The offsets of the full picture come first, those of smaller ones follow and are not needed. */
    let chunks = match tiles {
        None => height.div_ceil(rows_in_block(compression)),
        Some((w, h, _)) => width.div_ceil(w) * height.div_ceil(h),
    };
    if chunk_count.is_some_and(|count| count < chunks) {
        return Some(broken("it has too few parts"));
    }
    let table = reader.bytes(chunks.checked_mul(8)?)?;
    let offsets = table.chunks_exact(8).map(|b| Reader::new(b).u64_le().unwrap_or(0)).collect();

    let mut order: Vec<usize> = (0..channels.len()).collect();
    order.sort_by_key(|i| {
        let (layer, suffix) = split_name(&channels[*i].name);
        (layer.to_string(), special_index(suffix), *i)
    });
    Some(Ok(Header {
        channels,
        order,
        compression,
        width,
        height,
        min_y: y0,
        tiles: tiles.map(|(w, h, _)| (w, h)),
        multipart,
        offsets,
    }))
}

fn rows_in_block(compression: Compression) -> usize {
    match compression {
        Compression::None | Compression::Rle | Compression::Zips => 1,
        Compression::Zip | Compression::Pxr24 => 16,
        Compression::Piz | Compression::B44 => 32,
    }
}

fn spec(header: &Header) -> Result<ImageSpec> {
    let types: Vec<PixelType> = header.channels.iter().map(|c| c.pixel_type).collect();
    if types.iter().all(|t| *t == PixelType::Uint) {
        return unsupported("EXR with whole numbers instead of colours is");
    }
    let format = if types.iter().all(|t| *t == PixelType::Half) { Format::HALF } else { Format::FLOAT };
    let is_alpha = |i: &usize| special_index(split_name(&header.channels[*i].name).1) == 3;
    Ok(ImageSpec {
        width: header.width,
        height: header.height,
        nchannels: header.channels.len(),
        format,
        alpha_channel: header.order.iter().position(is_alpha),
        unassociated_alpha: false,
        colorspace: "",
        format_name: "openexr",
        tiled: header.tiles.is_some(),
    })
}

pub fn read_spec(file: &[u8]) -> Result<ImageSpec> {
    spec(&read_header(file)?)
}

/// Unpacked chunk: where it is in the picture, and its bytes, row by row, in each row channel by channel.
struct Block {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    data: Vec<u8>,
}

fn read_block(file: &[u8], header: &Header, index: usize) -> Result<Block> {
    let mut reader = Reader::new(file);
    reader.at = usize::try_from(header.offsets[index]).unwrap_or(usize::MAX);
    let mut place = || -> Option<(usize, usize, usize, usize, &[u8])> {
        if header.multipart && reader.i32_le()? != 0 {
            return None;
        }
        let (x, y, width, height) = match header.tiles {
            None => {
                let rows = rows_in_block(header.compression);
                let y = usize::try_from(reader.i32_le()? as i64 - header.min_y).ok()?;
                if y >= header.height || y % rows != 0 {
                    return None;
                }
                (0, y, header.width, rows.min(header.height - y))
            }
            Some((w, h)) => {
                let x = usize::try_from(reader.i32_le()?).ok()?.checked_mul(w)?;
                let y = usize::try_from(reader.i32_le()?).ok()?.checked_mul(h)?;
                if (reader.i32_le()?, reader.i32_le()?) != (0, 0) || x >= header.width || y >= header.height {
                    return None;
                }
                (x, y, w.min(header.width - x), h.min(header.height - y))
            }
        };
        let size = usize::try_from(reader.i32_le()?).ok()?;
        Some((x, y, width, height, reader.bytes(size)?))
    };
    let Some((x, y, width, height, packed)) = place() else { return broken("a part of the picture is missing") };
    let size = header.channels.iter().map(|c| c.pixel_type.size() * width * height).sum::<usize>();
    let data = if packed.len() == size {
        /* What does not become smaller is not packed. */
        packed.to_vec()
    } else {
        match header.compression {
            Compression::None => return broken("a part of the picture has a wrong size"),
            Compression::Rle => undo_prediction(unpack_rle(packed, size)?),
            Compression::Zips | Compression::Zip => undo_prediction(inflate_zlib(packed, size)?),
            Compression::Piz => {
                let sizes: Vec<_> = header.channels.iter().map(|c| (width, height, c.pixel_type.size() / 2)).collect();
                let values = exr_piz::unpack(packed, &sizes)?;
                let bytes: Vec<u8> = values.into_iter().flat_map(u16::to_le_bytes).collect();
                by_rows(&header.channels, width, height, &bytes)
            }
            Compression::Pxr24 => unpack_pxr24(&header.channels, width, height, packed, size)?,
            Compression::B44 => unpack_b44(&header.channels, width, height, packed, size)?,
        }
    };
    Ok(Block { x, y, width, height, data })
}

/// From whole channels one behind the other to rows with all their channels.
fn by_rows(channels: &[Channel], width: usize, height: usize, planes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(planes.len());
    for y in 0..height {
        let mut start = 0;
        for channel in channels {
            let row = channel.pixel_type.size() * width;
            out.extend_from_slice(&planes[start + y * row..][..row]);
            start += row * height;
        }
    }
    out
}

fn unpack_rle(data: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    let mut reader = Reader::new(data);
    while let Some(count) = reader.u8() {
        let count = count as i8 as i32;
        if count < 0 {
            let Some(bytes) = reader.bytes(-count as usize) else { return broken("RLE data end too early") };
            out.extend_from_slice(bytes);
        } else {
            let Some(byte) = reader.u8() else { return broken("RLE data end too early") };
            out.extend(std::iter::repeat_n(byte, count as usize + 1));
        }
        if out.len() > size {
            return broken("RLE data are too long");
        }
    }
    if out.len() != size {
        return broken("RLE data end too early");
    }
    Ok(out)
}

/// Bytes are differences, and first come all low bytes, then all high ones.
fn undo_prediction(mut data: Vec<u8>) -> Vec<u8> {
    for i in 1..data.len() {
        data[i] = data[i - 1].wrapping_add(data[i]).wrapping_sub(128);
    }
    let (first, second) = data.split_at(data.len().div_ceil(2));
    let mut out = vec![0; data.len()];
    for (out, byte) in out.iter_mut().step_by(2).zip(first) {
        *out = *byte;
    }
    for (out, byte) in out.iter_mut().skip(1).step_by(2).zip(second) {
        *out = *byte;
    }
    out
}

/// Floats have lost their last 8 bits.
fn unpack_pxr24(channels: &[Channel], width: usize, height: usize, packed: &[u8], size: usize) -> Result<Vec<u8>> {
    let planes = |t: PixelType| if t == PixelType::Float { 3 } else { t.size() };
    let packed_size = channels.iter().map(|c| planes(c.pixel_type) * width * height).sum();
    let data = inflate_zlib(packed, packed_size)?;
    let mut out = Vec::with_capacity(size);
    let mut rows = &data[..];
    for _ in 0..height {
        for channel in channels {
            let count = planes(channel.pixel_type);
            let (row, rest) = rows.split_at(count * width);
            rows = rest;
            let mut pixel = 0u32;
            for x in 0..width {
                /* Highest byte first. */
                let shift = if channel.pixel_type == PixelType::Float { 8 } else { 0 };
                let difference = (0..count).fold(0u32, |d, i| d << 8 | row[i * width + x] as u32) << shift;
                pixel = pixel.wrapping_add(difference);
                match channel.pixel_type {
                    PixelType::Half => out.extend_from_slice(&(pixel as u16).to_le_bytes()),
                    _ => out.extend_from_slice(&pixel.to_le_bytes()),
                }
            }
        }
    }
    Ok(out)
}

/// Halves in blocks of 4 x 4 pixels with differences of 6 bits; other channels are not packed.
fn unpack_b44(channels: &[Channel], width: usize, height: usize, packed: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut reader = Reader::new(packed);
    let mut planes = Vec::with_capacity(size);
    for channel in channels {
        if channel.pixel_type != PixelType::Half {
            let Some(bytes) = reader.bytes(channel.pixel_type.size() * width * height) else {
                return broken("B44 data end too early");
            };
            planes.extend_from_slice(bytes);
            continue;
        }
        if channel.p_linear {
            return unsupported("EXR with B44 packing of logarithms is");
        }
        let mut plane = vec![0u16; width * height];
        for y in (0..height).step_by(4) {
            for x in (0..width).step_by(4) {
                let Some(head) = reader.array::<3>() else { return broken("B44 data end too early") };
                let block = if head[2] >= 13 << 2 {
                    [b44_value((head[0] as u16) << 8 | head[1] as u16); 16]
                } else {
                    let Some(rest) = reader.array::<11>() else { return broken("B44 data end too early") };
                    unpack14(head, rest)
                };
                for (i, value) in block.into_iter().enumerate() {
                    let (x, y) = (x + i % 4, y + i / 4);
                    if x < width && y < height {
                        plane[y * width + x] = value;
                    }
                }
            }
        }
        planes.extend(plane.into_iter().flat_map(u16::to_le_bytes));
    }
    Ok(by_rows(channels, width, height, &planes))
}

fn b44_value(s: u16) -> u16 {
    if s & 0x8000 != 0 { s & 0x7fff } else { !s }
}

fn unpack14(head: [u8; 3], rest: [u8; 11]) -> [u16; 16] {
    let shift = head[2] >> 2;
    let bias = 0x20u16 << shift;
    /* 15 differences of 6 bits: the last two bits of the head's third byte, then the rest. */
    let bits = rest.iter().fold((head[2] & 3) as u128, |bits, byte| bits << 8 | *byte as u128);
    let difference = |i: usize| ((bits >> (84 - 6 * i)) as u16 & 0x3f) << shift;
    let mut s = [0u16; 16];
    s[0] = (head[0] as u16) << 8 | head[1] as u16;
    /* Down the first column, then each column from its left neighbour. */
    for i in 0..3 {
        s[4 * i + 4] = s[4 * i].wrapping_add(difference(i)).wrapping_sub(bias);
    }
    for column in 1..4 {
        for row in 0..4 {
            let i = 3 + (column - 1) * 4 + row;
            s[row * 4 + column] = s[row * 4 + column - 1].wrapping_add(difference(i)).wrapping_sub(bias);
        }
    }
    s.map(b44_value)
}

pub fn read_pixels(file: &[u8]) -> Result<Pixels> {
    let header = read_header(file)?;
    let spec = spec(&header)?;
    super::check_size(&spec)?;
    let (width, nchannels) = (spec.width, spec.nchannels);
    let count = width * spec.height * nchannels;
    let mut halves = vec![Half(0); if spec.format == Format::HALF { count } else { 0 }];
    let mut floats = vec![0.0f32; if spec.format == Format::HALF { 0 } else { count }];
    /* Where each channel of the file goes. */
    let mut places = vec![0; nchannels];
    for (place, channel) in header.order.iter().enumerate() {
        places[*channel] = place;
    }
    /* A few chunks at a time, so that the unpacked ones do not fill the memory twice. */
    for start in (0..header.offsets.len()).step_by(64) {
        let end = (start + 64).min(header.offsets.len());
        for block in parallel_map(end - start, |i| read_block(file, &header, start + i)) {
            let block = block?;
            let mut data = &block.data[..];
            for y in block.y..block.y + block.height {
                for (channel, place) in header.channels.iter().zip(&places) {
                    let size = channel.pixel_type.size();
                    let (row, rest) = data.split_at(size * block.width);
                    data = rest;
                    for (i, bytes) in row.chunks_exact(size).enumerate() {
                        let at = (y * width + block.x + i) * nchannels + place;
                        if spec.format == Format::HALF {
                            halves[at] = Half(u16::from_le_bytes([bytes[0], bytes[1]]));
                            continue;
                        }
                        floats[at] = match *bytes {
                            [a, b] => exact_half_to_float(u16::from_le_bytes([a, b])),
                            [a, b, c, d] if channel.pixel_type == PixelType::Float => f32::from_le_bytes([a, b, c, d]),
                            /* A whole number is a part of the largest one, as for the other kinds of files. */
                            [a, b, c, d] => u32::from_le_bytes([a, b, c, d]) as f32 / u32::MAX as f32,
                            _ => 0.0,
                        };
                    }
                }
            }
        }
    }
    Ok(if spec.format == Format::HALF { Pixels::Half(halves) } else { Pixels::Float(floats) })
}

/// With infinity and NaN, unlike `util/half.h`.
fn exact_half_to_float(half: u16) -> f32 {
    let sign = ((half & 0x8000) as u32) << 16;
    let (exponent, mantissa) = ((half >> 10 & 31) as u32, (half & 1023) as u32);
    let bits = match exponent {
        0 => (mantissa as f32 * 2.0f32.powi(-24)).to_bits(),
        31 => 0x7f80_0000 | mantissa << 13,
        _ => (exponent + 112) << 23 | mantissa << 13,
    };
    f32::from_bits(sign | bits)
}
