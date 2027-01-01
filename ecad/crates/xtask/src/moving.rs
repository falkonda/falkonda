//! A moving WebP out of pictures.
//!
//! Each picture only sends the blocks of 16 x 16 that differ from what stands there already. "Already" is the picture they
//! were last sent from, so mistakes can't add up, which they do with ffmpeg's `libwebp_anim`: ghosts and smears in dark areas.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use image::{RgbImage, Rgba, RgbaImage};
use rayon::prelude::*;

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

const B: u32 = 16;
/// How far a colour may be off before its block is sent again.
const LIMIT: u8 = 4;

/// What one picture sends: the area around its changed blocks, with everything else in it see-through.
struct Part {
    at: [u32; 2],
    picture: RgbaImage,
    /// In milliseconds.
    stays: u32,
}

/// The pictures of a folder in the order of their names, each for `stays` milliseconds and the last one for `last`.
pub fn make(folder: &Path, stays: u32, last: u32, quality: f32) -> Outcome<Vec<u8>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?.map(|f| f.map(|f| f.path())).collect::<Result<_, _>>()?;
    files.sort();
    let shots = files.par_iter().map(|f| Ok(image::open(f)?.to_rgb8())).collect::<Outcome<Vec<RgbImage>>>()?;
    let (w, h) = shots.first().ok_or("a film without pictures")?.dimensions();
    let coded = parts(&shots, stays, last).par_iter().map(|p| coded(p, quality)).collect::<Outcome<Vec<Vec<u8>>>>()?;

    let mut head = vec![0x12, 0, 0, 0]; // moves, has see-through areas
    head.extend(three(w - 1));
    head.extend(three(h - 1));
    let mut body = b"WEBP".to_vec();
    chunk(&mut body, b"VP8X", &head);
    chunk(&mut body, b"ANIM", &[0; 6]); // again and again
    coded.iter().for_each(|d| chunk(&mut body, b"ANMF", d));
    let mut out = Vec::new();
    chunk(&mut out, b"RIFF", &body);
    Ok(out)
}

fn parts(shots: &[RgbImage], stays: u32, last: u32) -> Vec<Part> {
    let (w, h) = shots[0].dimensions();
    let (wide, high) = (w.div_ceil(B), h.div_ceil(B));
    let cells = |bx: u32, by: u32| (by * B..(by * B + B).min(h)).flat_map(move |y| (bx * B..(bx * B + B).min(w)).map(move |x| (x, y)));
    let at = |bx: u32, by: u32| (by * wide + bx) as usize;
    let mut shown = shots[0].clone();
    let mut parts: Vec<Part> = Vec::new();
    for (n, shot) in shots.iter().enumerate() {
        let time = if n + 1 == shots.len() { last } else { stays };
        let differs = |(x, y)| shot.get_pixel(x, y).0.iter().zip(shown.get_pixel(x, y).0).any(|(p, q)| p.abs_diff(q) > LIMIT);
        let mut new: Vec<bool> = (0..wide * high).map(|i| n == 0 || cells(i % wide, i / wide).any(differs)).collect();
        let all = |new: &[bool]| (0..wide * high).filter(|i| new[*i as usize]).map(|i| (i % wide, i / wide)).collect::<Vec<_>>();
        let sent = all(&new);
        let (xs, ys) = (|| sent.iter().map(|b| b.0), || sent.iter().map(|b| b.1));
        let (Some(bx0), Some(bx1), Some(by0), Some(by1)) = (xs().min(), xs().max(), ys().min(), ys().max()) else {
            if let Some(before) = parts.last_mut() {
                before.stays += time;
            }
            continue;
        };
        // With few holes in it, the whole area costs less than its holes.
        if sent.len() as u32 * 2 > (bx1 + 1 - bx0) * (by1 + 1 - by0) {
            (by0..=by1).for_each(|y| (bx0..=bx1).for_each(|x| new[at(x, y)] = true));
        }
        let mut whole = RgbaImage::new(w, h);
        for (bx, by) in all(&new) {
            // The blocks beside it carry their colours too, see-through: WebP smooths across the edges of blocks.
            let around = (by.saturating_sub(1)..(by + 2).min(high)).flat_map(|y| (bx.saturating_sub(1)..(bx + 2).min(wide)).map(move |x| (x, y)));
            for (x, y) in around.filter(|(x, y)| !new[at(*x, *y)]).flat_map(|(x, y)| cells(x, y)) {
                let [r, g, b] = shot.get_pixel(x, y).0;
                whole.put_pixel(x, y, Rgba([r, g, b, 0]));
            }
            for (x, y) in cells(bx, by) {
                let [r, g, b] = shot.get_pixel(x, y).0;
                shown.put_pixel(x, y, *shot.get_pixel(x, y));
                whole.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let (x0, y0, x1, y1) = (bx0 * B, by0 * B, ((bx1 + 1) * B).min(w), ((by1 + 1) * B).min(h));
        let picture = image::imageops::crop_imm(&whole, x0, y0, x1 - x0, y1 - y0).to_image();
        parts.push(Part { at: [x0, y0], picture, stays: time });
    }
    parts
}

fn coded(part: &Part, quality: f32) -> Outcome<Vec<u8>> {
    let (w, h) = part.picture.dimensions();
    let mut how = webp::WebPConfig::new().map_err(|()| "no WebP")?;
    (how.quality, how.method, how.alpha_quality, how.exact) = (quality, 6, 100, 1);
    let file = webp::Encoder::from_rgba(&part.picture, w, h).encode_advanced(&how).map_err(|e| format!("{e:?}"))?;
    let mut out: Vec<u8> = [part.at[0] / 2, part.at[1] / 2, w - 1, h - 1, part.stays].into_iter().flat_map(three).collect();
    out.push(0); // over what stands there, and it stays
    // The chunks with the picture itself, without the file around them.
    let mut at = 12;
    while let Some(long) = file.get(at + 4..at + 8) {
        let long = u32::from_le_bytes([long[0], long[1], long[2], long[3]]) as usize;
        let end = (at + 8 + long.next_multiple_of(2)).min(file.len());
        if matches!(&file[at..at + 4], b"ALPH" | b"VP8 " | b"VP8L") {
            out.extend(&file[at..end]);
        }
        at = end;
    }
    Ok(out)
}

fn three(number: u32) -> [u8; 3] {
    let [a, b, c, _] = number.to_le_bytes();
    [a, b, c]
}

fn chunk(to: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    to.extend(name);
    to.extend((data.len() as u32).to_le_bytes());
    to.extend(data);
    if data.len() % 2 == 1 {
        to.push(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changes_is_sent() {
        let first = RgbImage::from_pixel(64, 48, image::Rgb([20, 20, 20]));
        let mut second = first.clone();
        second.put_pixel(40, 20, image::Rgb([200, 20, 20]));
        let parts = parts(&[first.clone(), first, second], 80, 900);
        let sent: Vec<_> = parts.iter().map(|p| (p.at, p.picture.dimensions(), p.stays)).collect();
        assert_eq!(sent, [([0, 0], (64, 48), 160), ([32, 16], (16, 16), 900)]);
    }
}
