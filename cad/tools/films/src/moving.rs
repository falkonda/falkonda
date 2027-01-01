//! A moving WebP out of pictures.
//!
//! Each picture only sends the blocks of 16 x 16 that differ from what stands there already. "Already" is the picture they
//! were last sent from, so mistakes can't add up, which they do with ffmpeg's `libwebp_anim` (ghosts and smears in dark areas).
use rayon::prelude::*;

const B: u32 = 16;
/// So much may a colour differ before it is sent again.
const LIMIT: i32 = 4;

/// `step` is how many milliseconds each picture stays.
pub fn webp(shots: &[image::RgbImage], step: u32, quality: f32) -> Vec<u8> {
    let times = vec![step; shots.len()];
    let (w, h) = shots[0].dimensions();

    // what each picture sends: the area around its changed blocks, everything else in it see-through
    let mut shown = shots[0].clone();
    let mut sends: Vec<(u32, u32, image::RgbaImage, u32)> = vec![];
    for (n, shot) in shots.iter().enumerate() {
        let (wide, high) = (w.div_ceil(B), h.div_ceil(B));
        let cells = |bx: u32, by: u32| (by * B..(by * B + B).min(h)).flat_map(move |y| (bx * B..(bx * B + B).min(w)).map(move |x| (x, y)));
        let mut new = vec![false; (wide * high) as usize];
        for (i, new) in new.iter_mut().enumerate() {
            *new = n == 0 || cells(i as u32 % wide, i as u32 / wide).any(|(x, y)| shot.get_pixel(x, y).0.iter().zip(shown.get_pixel(x, y).0).any(|(p, q)| (*p as i32 - q as i32).abs() > LIMIT));
        }
        let all = |new: &[bool]| (0..wide * high).filter(|i| new[*i as usize]).map(|i| (i % wide, i / wide)).collect::<Vec<_>>();
        let sent = all(&new);
        if sent.is_empty() {
            sends.last_mut().unwrap().3 += times[n];
            continue;
        }
        let (bx0, by0) = (sent.iter().map(|b| b.0).min().unwrap(), sent.iter().map(|b| b.1).min().unwrap());
        let (bx1, by1) = (sent.iter().map(|b| b.0).max().unwrap() + 1, sent.iter().map(|b| b.1).max().unwrap() + 1);
        // with few holes in it, the whole area costs less than its holes
        if sent.len() as u32 * 2 > (bx1 - bx0) * (by1 - by0) {
            (by0..by1).for_each(|y| (bx0..bx1).for_each(|x| new[(y * wide + x) as usize] = true));
        }
        let mut whole = image::RgbaImage::new(w, h);
        // The blocks beside a sent one carry their colours too, see-through: WebP smooths across the edges of blocks.
        for (bx, by) in all(&new) {
            for (nx, ny) in (by.saturating_sub(1)..(by + 2).min(high)).flat_map(|y| (bx.saturating_sub(1)..(bx + 2).min(wide)).map(move |x| (x, y))) {
                if !new[(ny * wide + nx) as usize] {
                    cells(nx, ny).for_each(|(x, y)| {
                        let p = shot.get_pixel(x, y);
                        whole.put_pixel(x, y, image::Rgba([p[0], p[1], p[2], 0]));
                    });
                }
            }
        }
        for (x, y) in all(&new).into_iter().flat_map(|(x, y)| cells(x, y)) {
            let p = *shot.get_pixel(x, y);
            shown.put_pixel(x, y, p);
            whole.put_pixel(x, y, image::Rgba([p[0], p[1], p[2], 255]));
        }
        let (x0, y0, x1, y1) = (bx0 * B, by0 * B, (bx1 * B).min(w), (by1 * B).min(h));
        let part = image::imageops::crop_imm(&whole, x0, y0, x1 - x0, y1 - y0).to_image();
        sends.push((x0, y0, part, times[n]));
    }

    let coded: Vec<Vec<u8>> = sends.par_iter().map(|(x, y, p, t)| {
        let mut c = webp::WebPConfig::new().unwrap();
        (c.quality, c.method, c.alpha_quality, c.exact) = (quality, 6, 100, 1);
        let e = webp::Encoder::from_rgba(p, p.width(), p.height()).encode_advanced(&c).unwrap();
        let mut d = vec![];
        for v in [x / 2, y / 2, p.width() - 1, p.height() - 1, *t] {
            d.extend(&v.to_le_bytes()[..3]);
        }
        d.push(0); // blend over what stands there, and leave it there
        d.extend(inner(&e));
        d
    }).collect();

    let mut body = b"WEBP".to_vec();
    let mut head = vec![0x12, 0, 0, 0]; // moves, has see-through areas
    head.extend(&(w - 1).to_le_bytes()[..3]);
    head.extend(&(h - 1).to_le_bytes()[..3]);
    chunk(&mut body, b"VP8X", &head);
    chunk(&mut body, b"ANIM", &[0, 0, 0, 0, 0, 0]);
    coded.iter().for_each(|d| chunk(&mut body, b"ANMF", d));
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// The chunks with the picture itself, without the file around them.
fn inner(file: &[u8]) -> Vec<u8> {
    let (mut at, mut out) = (12, vec![]);
    while at + 8 <= file.len() {
        let long = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = (at + 8 + long + long % 2).min(file.len());
        if matches!(&file[at..at + 4], b"ALPH" | b"VP8 " | b"VP8L") {
            out.extend(&file[at..end]);
        }
        at = end;
    }
    out
}

fn chunk(to: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    to.extend(name);
    to.extend((data.len() as u32).to_le_bytes());
    to.extend(data);
    if data.len() % 2 == 1 {
        to.push(0);
    }
}
