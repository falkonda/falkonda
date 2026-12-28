/* SPDX-License-Identifier: Apache-2.0 */

//! Radiance HDR (RGBE), three floats a pixel.

use super::{Format, ImageSpec, Pixels, Reader, Result, broken, unsupported};

struct Header {
    width: usize,
    height: usize,
    /// Rows come from the bottom, columns from the right.
    flip_y: bool,
    flip_x: bool,
    /// Columns come one after the other instead of rows.
    transposed: bool,
    /// Where the pixels begin.
    data: usize,
}

fn read_header(file: &[u8]) -> Result<Header> {
    let mut at = 0;
    let mut line = || -> Option<&str> {
        let end = at + file.get(at..)?.iter().take(4096).position(|b| *b == b'\n')?;
        let text = std::str::from_utf8(&file[at..end]).unwrap_or("");
        at = end + 1;
        Some(text.trim_end_matches('\r'))
    };
    /* Every turn reads a line; 1000 lines are more than any program writes. */
    let mut head = false;
    for _ in 0..1000 {
        let Some(text) = line() else { return broken("the header is cut off") };
        if let Some(format) = text.strip_prefix("FORMAT=") {
            match format.trim() {
                "32-bit_rle_rgbe" => {}
                format => return unsupported(format!("HDR of the format {format} is")),
            }
        }
        if text.is_empty() {
            head = true;
            break;
        }
    }
    if !head {
        return broken("the header does not end");
    }
    let Some(size) = line() else { return broken("the size is missing") };
    let parts: Vec<&str> = size.split_ascii_whitespace().collect();
    let [axis1, n1, axis2, n2] = parts[..] else { return broken("the size is wrong") };
    let (Ok(n1), Ok(n2)) = (n1.parse::<u32>(), n2.parse::<u32>()) else { return broken("the size is wrong") };
    let (n1, n2) = (n1 as usize, n2 as usize);
    /* `-Y` is from the top, `+X` from the left. */
    let (width, height, flip_y, flip_x, transposed) = match (axis1, axis2) {
        ("-Y" | "+Y", "+X" | "-X") => (n2, n1, axis1 == "+Y", axis2 == "-X", false),
        ("+X" | "-X", "-Y" | "+Y") => (n1, n2, axis2 == "+Y", axis1 == "-X", true),
        _ => return broken("the size is wrong"),
    };
    Ok(Header { width, height, flip_y, flip_x, transposed, data: at })
}

pub fn read_spec(file: &[u8]) -> Result<ImageSpec> {
    let header = read_header(file)?;
    Ok(ImageSpec {
        width: header.width,
        height: header.height,
        nchannels: 3,
        format: Format::FLOAT,
        alpha_channel: None,
        unassociated_alpha: false,
        colorspace: "lin_rec709_scene",
        format_name: "hdr",
        tiled: false,
    })
}

pub fn read_pixels(file: &[u8]) -> Result<Pixels> {
    let header = read_header(file)?;
    super::check_size(&read_spec(file)?)?;
    let (width, height) = (header.width, header.height);
    let (line_length, lines) = if header.transposed { (height, width) } else { (width, height) };
    let mut reader = Reader::new(&file[header.data..]);
    let mut pixels = vec![0.0f32; width * height * 3];
    let mut line = vec![[0u8; 4]; line_length];
    for i in 0..lines {
        if read_line(&mut reader, &mut line).is_none() {
            return broken("it ends too early");
        }
        for (j, rgbe) in line.iter().enumerate() {
            let (x, y) = if header.transposed { (i, j) } else { (j, i) };
            let x = if header.flip_x { width - 1 - x } else { x };
            let y = if header.flip_y { height - 1 - y } else { y };
            pixels[3 * (y * width + x)..][..3].copy_from_slice(&to_float(*rgbe));
        }
    }
    Ok(Pixels::Float(pixels))
}

fn to_float([r, g, b, e]: [u8; 4]) -> [f32; 3] {
    if e == 0 {
        return [0.0; 3];
    }
    /* A power of two; as f64 so that the smallest ones are not rounded twice. */
    let f = 2.0f64.powi(e as i32 - (128 + 8));
    [r, g, b].map(|c| (c as f64 * f) as f32)
}

/// One row, plain or packed channel by channel. `None` when the data end or are wrong.
fn read_line(reader: &mut Reader, line: &mut [[u8; 4]]) -> Option<()> {
    let width = line.len();
    let start = reader.clone();
    let head = reader.array::<4>()?;
    if !(8..=0x7fff).contains(&width) || head[0] != 2 || head[1] != 2 || head[2] & 0x80 != 0 {
        *reader = start;
        return read_old_line(reader, line);
    }
    if (head[2] as usize) << 8 | head[3] as usize != width {
        return None;
    }
    for channel in 0..4 {
        let mut x = 0;
        while x < width {
            let count = reader.u8()? as usize;
            if count > 128 {
                let count = count - 128;
                let value = reader.u8()?;
                line.get_mut(x..x + count)?.iter_mut().for_each(|pixel| pixel[channel] = value);
                x += count;
            } else {
                if count == 0 {
                    return None;
                }
                for (pixel, value) in line.get_mut(x..x + count)?.iter_mut().zip(reader.bytes(count)?) {
                    pixel[channel] = *value;
                }
                x += count;
            }
        }
    }
    Some(())
}

/// Pixels one after the other. (1, 1, 1, n) repeats the last one n times, the next such one n * 256 times.
fn read_old_line(reader: &mut Reader, line: &mut [[u8; 4]]) -> Option<()> {
    let mut x = 0;
    let mut shift = 0;
    while x < line.len() {
        let pixel = reader.array::<4>()?;
        if pixel[..3] == [1, 1, 1] && x > 0 {
            let count = (pixel[3] as usize).checked_shl(shift)?;
            let last = line[x - 1];
            line.get_mut(x..x.checked_add(count)?)?.fill(last);
            x += count;
            shift += 8;
            if shift > 24 {
                return None;
            }
        } else {
            line[x] = pixel;
            x += 1;
            shift = 0;
        }
    }
    Some(())
}
