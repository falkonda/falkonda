/* SPDX-License-Identifier: Apache-2.0 */

//! OpenEXR files: 32-bit numbers for each colour, packed without loss (ZIP, 16 rows at a time).

use crate::png::zlib;

const ROWS: usize = 16;

/// Red, green, blue and alpha, rows from the top, colours multiplied with alpha as is usual in this format.
pub(crate) fn write(width: usize, height: usize, pixels: &[[f32; 4]], alpha: bool) -> Vec<u8> {
    debug_assert_eq!(pixels.len(), width * height);
    /* Channels stand in the order of their names. */
    let channels: &[(&str, usize)] =
        if alpha { &[("A", 3), ("B", 2), ("G", 1), ("R", 0)] } else { &[("B", 2), ("G", 1), ("R", 0)] };

    let mut out = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
    let mut attribute = |name: &str, kind: &str, value: &[u8]| {
        for text in [name, kind] {
            out.extend(text.as_bytes());
            out.push(0);
        }
        out.extend((value.len() as u32).to_le_bytes());
        out.extend(value);
    };
    let mut list = Vec::new();
    for (name, _) in channels {
        list.extend(name.as_bytes());
        list.push(0);
        /* FLOAT, not perceptually linear, every pixel in both directions. */
        for value in [2u32, 0, 1, 1] {
            list.extend(value.to_le_bytes());
        }
    }
    list.push(0);
    let numbers = |values: &[f32]| values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let window: Vec<u8> = [0, 0, width as u32 - 1, height as u32 - 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    attribute("channels", "chlist", &list);
    /* Colours of linear sRGB: red, green, blue, white. */
    attribute("chromaticities", "chromaticities", &numbers(&[0.64, 0.33, 0.30, 0.60, 0.15, 0.06, 0.3127, 0.3290]));
    attribute("compression", "compression", &[3]);
    attribute("dataWindow", "box2i", &window);
    attribute("displayWindow", "box2i", &window);
    attribute("lineOrder", "lineOrder", &[0]);
    attribute("pixelAspectRatio", "float", &numbers(&[1.0]));
    attribute("screenWindowCenter", "v2f", &numbers(&[0.0, 0.0]));
    attribute("screenWindowWidth", "float", &numbers(&[1.0]));
    out.push(0);

    let table = out.len();
    let blocks = height.div_ceil(ROWS);
    out.resize(table + blocks * 8, 0);
    let mut raw = Vec::new();
    for block in 0..blocks {
        let rows = block * ROWS..((block + 1) * ROWS).min(height);
        raw.clear();
        for y in rows.clone() {
            for (_, k) in channels {
                raw.extend(pixels[y * width..][..width].iter().flat_map(|pixel| pixel[*k].to_le_bytes()));
            }
        }
        /* All first bytes of two, then all second ones, and each as the difference to the one before. */
        let mut apart: Vec<u8> = raw.iter().step_by(2).chain(raw.iter().skip(1).step_by(2)).copied().collect();
        for i in (1..apart.len()).rev() {
            apart[i] = apart[i].wrapping_sub(apart[i - 1]).wrapping_add(128);
        }
        let packed = zlib(&apart);
        let data = if packed.len() < raw.len() { &packed } else { &raw };
        let start = out.len() as u64;
        out[table + block * 8..][..8].copy_from_slice(&start.to_le_bytes());
        out.extend((rows.start as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_scene::util::image_io::{Pixels, read_pixels};

    #[test]
    fn read_again_it_is_the_same() {
        for (width, height) in [(1, 1), (33, 16), (20, 35)] {
            let value = |i: usize| f32::from_bits((i as u32).wrapping_mul(2654435761) & 0x7eff_ffff);
            let noise: Vec<[f32; 4]> = (0..width * height).map(|i| std::array::from_fn(|k| value(i * 4 + k))).collect();
            let smooth: Vec<[f32; 4]> = (0..width * height).map(|i| [i as f32, 0.5, 1e-3 * i as f32, 1.0]).collect();
            for pixels in [noise, smooth] {
                for alpha in [false, true] {
                    let (spec, read) = read_pixels(&write(width, height, &pixels, alpha)).unwrap();
                    let channels = 3 + alpha as usize;
                    assert_eq!((spec.width, spec.height, spec.nchannels), (width, height, channels));
                    let wanted: Vec<f32> = pixels.iter().flat_map(|p| p[..channels].to_vec()).collect();
                    let Pixels::Float(read) = read else { panic!("other numbers") };
                    assert!(read.iter().map(|v| v.to_bits()).eq(wanted.iter().map(|v| v.to_bits())), "{width}x{height}");
                }
            }
        }
    }
}
