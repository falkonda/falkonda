//! A picture to draw over: read as it was held, made small enough for the project, and written into it.
use ecad_say::{Said, say};
use crate::photo::{from_text, held, to_text, turned};
use render_scene::util::image::ImageNumber;
use render_scene::util::image_io::{Pixels, read_pixels, read_spec};

/// What a file may weigh to stay as it is.
const LIGHT: usize = 1 << 21;
/// Longest side in points of one that is made smaller. A scan of a sheet A4 has 220 points in an inch then.
const MOST: usize = 2600;
/// The colours of paper, behind what is clear, when a file is made anew.
const PAPER: u8 = 255;

/// The points of a picture, row by row from the top: red, green, blue, how solid.
#[derive(Clone, PartialEq, Debug)]
pub struct Points { pub w: usize, pub h: usize, pub px: Vec<u8> }

impl Points {
    /// How bright it is, with what is clear as paper.
    pub fn greys(&self) -> Vec<u8> {
        self.px.chunks_exact(4).map(|p| { let a = u32::from(p[3]); let g = (299 * u32::from(p[0]) + 587 * u32::from(p[1]) + 114 * u32::from(p[2]) + 500) / 1000; ((g * a + 255 * (255 - a) + 127) / 255) as u8 }).collect()
    }
    /// Half as large.
    pub fn half(&self) -> Self { self.to((self.w / 2).max(1), (self.h / 2).max(1)) }
    /// Smaller, every new point the middle of what it covers.
    pub fn to(&self, w: usize, h: usize) -> Self {
        let mut px = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h).div_ceil(h));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w).div_ceil(w));
                let (mut sum, mut of) = ([0u32; 3], 0u32);
                for v in y0..y1 { for p in self.px[(v * self.w + x0) * 4..(v * self.w + x1) * 4].chunks_exact(4) { let a = u32::from(p[3]); for k in 0..3 { sum[k] += u32::from(p[k]) * a; } of += a; } }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                px.extend(sum.map(|s| ((s + of / 2) / of.max(1)) as u8));
                px.push(((of + n / 2) / n) as u8);
            }
        }
        Self { w, h, px }
    }
}

/// The points of a PNG or JPEG file, turned as it was held.
pub fn points(data: &[u8]) -> Result<Points, Said> {
    if !data.starts_with(b"\x89PNG") && !data.starts_with(&[0xff, 0xd8]) { return Err(match read_spec(data) { Err(e) => e.to_string().into(), Ok(_) => say!("use PNG or JPEG") }); }
    let (spec, all) = read_pixels(data).map_err(|e| e.to_string())?;
    let (w, h, n) = (spec.width, spec.height, spec.nchannels);
    if w == 0 || h == 0 || n == 0 { return Err(say!("it is empty")); }
    let bytes: Vec<u8> = match all {
        Pixels::Byte(v) => v, Pixels::Ushort(v) => v.into_iter().map(|v| (v >> 8) as u8).collect(),
        Pixels::Half(v) => v.into_iter().map(|v| (v.to_float().clamp(0.0, 1.0) * 255.0).round() as u8).collect(), Pixels::Float(v) => v.into_iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect(),
    };
    let held = held(data);
    let (tw, th) = if held > 4 { (h, w) } else { (w, h) };
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..th { for x in 0..tw {
        let (u, v) = turned(held, x, y, w, h);
        let p = &bytes[(v * w + u) * n..(v * w + u) * n + n];
        px.extend(match *p { [g] => [g, g, g, 255], [g, a] => [g, g, g, a], [r, g, b] => [r, g, b, 255], [r, g, b, a, ..] => [r, g, b, a], [] => [0; 4] });
    } }
    Ok(Points { w: tw, h: th, px })
}

/// Makes a file ready for the project: what is written into it, and its points. A heavy one is made smaller.
pub fn pack(data: &[u8]) -> Result<(String, Points), Said> {
    let p = points(data)?;
    if data.len() <= LIGHT && p.w.max(p.h) <= 4 * MOST { return Ok((to_text(data), p)); }
    let k = (MOST as f64 / p.w.max(p.h) as f64).min(1.0);
    let p = if k < 1.0 { p.to(((p.w as f64 * k).round() as usize).max(1), ((p.h as f64 * k).round() as usize).max(1)) } else { p };
    let file = jpeg(&p);
    let p = points(&file)?;
    Ok((to_text(&file), p))
}
/// The points of a picture in the project.
pub fn unpack(data: &str) -> Result<Points, Said> { points(&from_text(data).ok_or(say!("it is damaged"))?) }

// ---- a JPEG file (ITU T.81), baseline, with the tables that the standard gives as an example ----

const ZIGZAG: [usize; 64] = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];
/// How coarse each wave is kept, row by row: brightness, then colour. At a quality of 88 of 100.
const COARSE: [[u16; 64]; 2] = [
    [16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99],
    [17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99],
];
const QUALITY: u16 = 88;
/// How many codes have each length, and what they stand for: first numbers, then the others. One set serves brightness and colour.
const FIRST: ([u8; 16], [u8; 12]) = ([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
const REST: ([u8; 16], [u8; 162]) = ([0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d], [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16,
    0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
    0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa]);

/// The code of every sign and its length.
fn codes(n: &[u8; 16], signs: &[u8]) -> [(u32, u32); 256] {
    let mut out = [(0, 0); 256];
    let (mut code, mut i) = (0u32, 0);
    for (l, n) in n.iter().enumerate() { for _ in 0..*n { out[usize::from(signs[i])] = (code, l as u32 + 1); code += 1; i += 1; } code <<= 1; }
    out
}
struct Bits { out: Vec<u8>, now: u32, n: u32 }
impl Bits {
    fn put(&mut self, (v, n): (u32, u32)) {
        self.now = self.now << n | v; self.n += n;
        while self.n >= 8 { let b = (self.now >> (self.n - 8)) as u8; self.out.push(b); if b == 0xff { self.out.push(0); } self.n -= 8; self.now &= (1 << self.n) - 1; }
    }
    /// A number after the sign that says how many bits it has.
    fn number(&mut self, table: &[(u32, u32); 256], zeros: u32, v: i32) {
        let n = 32 - v.unsigned_abs().leading_zeros();
        self.put(table[(zeros << 4 | n) as usize]);
        if n > 0 { self.put((((if v < 0 { v - 1 } else { v }) as u32) & ((1 << n) - 1), n)); }
    }
}

pub fn jpeg(p: &Points) -> Vec<u8> {
    let coarse = COARSE.map(|q| q.map(|v| ((v * (200 - 2 * QUALITY) + 50) / 100).clamp(1, 255)));
    let mut b = Bits { out: vec![0xff, 0xd8], now: 0, n: 0 };
    let part = |out: &mut Vec<u8>, kind: u8, body: &[u8]| { out.extend([0xff, kind]); out.extend((body.len() as u16 + 2).to_be_bytes()); out.extend(body); };
    for (i, q) in coarse.iter().enumerate() { let mut v = vec![i as u8]; v.extend(ZIGZAG.iter().map(|k| q[*k] as u8)); part(&mut b.out, 0xdb, &v); }
    let ([a, c], [d, e]) = ((p.h as u16).to_be_bytes(), (p.w as u16).to_be_bytes());
    part(&mut b.out, 0xc0, &[8, a, c, d, e, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    part(&mut b.out, 0xc4, &[&[0x00][..], &FIRST.0, &FIRST.1].concat());
    part(&mut b.out, 0xc4, &[&[0x10][..], &REST.0, &REST.1].concat());
    part(&mut b.out, 0xda, &[3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
    let (first, rest) = (codes(&FIRST.0, &FIRST.1), codes(&REST.0, &REST.1));
    // waves[u][x]: how much of wave u is at x
    let waves: [[f32; 8]; 8] = std::array::from_fn(|u| std::array::from_fn(|x| ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() * if u == 0 { 0.125f32.sqrt() } else { 0.5 }));
    let mut last = [0i32; 3];
    for by in (0..p.h).step_by(8) { for bx in (0..p.w).step_by(8) {
        let mut block = [[0f32; 64]; 3];
        for y in 0..8 { for x in 0..8 {
            let i = ((by + y).min(p.h - 1) * p.w + (bx + x).min(p.w - 1)) * 4;
            let a = f32::from(p.px[i + 3]) / 255.0;
            let [r, g, l] = [0, 1, 2].map(|k| f32::from(p.px[i + k]) * a + f32::from(PAPER) * (1.0 - a));
            let q = y * 8 + x;
            block[0][q] = 0.299 * r + 0.587 * g + 0.114 * l - 128.0;
            block[1][q] = -0.168_736 * r - 0.331_264 * g + 0.5 * l;
            block[2][q] = 0.5 * r - 0.418_688 * g - 0.081_312 * l;
        } }
        for (c, s) in block.iter().enumerate() {
            let mut rows = [[0f32; 8]; 8];
            for y in 0..8 { for u in 0..8 { rows[y][u] = (0..8).map(|x| s[y * 8 + x] * waves[u][x]).sum(); } }
            let q = &coarse[c.min(1)];
            let v: [i32; 64] = std::array::from_fn(|i| { let k = ZIGZAG[i]; let (v, u) = (k / 8, k % 8); ((0..8).map(|y| rows[y][u] * waves[v][y]).sum::<f32>() / f32::from(q[k])).round() as i32 });
            b.number(&first, 0, v[0] - last[c]);
            last[c] = v[0];
            let mut zeros = 0;
            for v in &v[1..] {
                if *v == 0 { zeros += 1; continue; }
                while zeros > 15 { b.put(rest[0xf0]); zeros -= 16; }
                b.number(&rest, zeros, *v);
                zeros = 0;
            }
            if zeros > 0 { b.put(rest[0]); }
        }
    } }
    b.put((0x7f, 7));
    b.out.extend([0xff, 0xd9]);
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(w: usize, h: usize) -> Points {
        let px = (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); let d = (x as f64 - w as f64 * 0.4).hypot(y as f64 - h as f64 * 0.5); if d < h as f64 * 0.3 { [30, 60, 160, 255] } else { [(255 * x / w) as u8, (255 * y / h) as u8, 200, 255] } }).collect();
        Points { w, h, px }
    }
    fn far(a: &Points, b: &Points) -> f64 { assert_eq!((a.w, a.h), (b.w, b.h)); a.px.iter().zip(&b.px).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.px.len() as f64 }

    #[test]
    fn what_is_written_reads_back_as_the_same_picture() {
        // also where the last block is cut
        for (w, h) in [(64, 48), (333, 217), (5, 3), (1, 1)] {
            let p = scene(w, h);
            let d = far(&points(&jpeg(&p)).unwrap(), &p);
            assert!(d < if w < 9 { 8.0 } else { 4.0 }, "{w} by {h}: {d}");
        }
        assert!(far(&points(&jpeg(&scene(640, 480))).unwrap(), &scene(640, 480)) < 1.0);
    }

    #[test]
    fn a_small_file_stays_as_it_is_and_a_heavy_one_gets_lighter() {
        let small = jpeg(&scene(300, 200));
        let (t, p) = pack(&small).unwrap();
        assert_eq!((from_text(&t).unwrap(), (p.w, p.h)), (small, (300, 200)));
        assert_eq!(unpack(&t).unwrap(), p);
        // noise cannot be packed well, so this one is heavy
        let mut n = 7u32;
        let px: Vec<u8> = (0..3000 * 2000).flat_map(|_| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); [(n >> 24) as u8, (n >> 16) as u8, 90, 255] }).collect();
        let heavy = jpeg(&Points { w: 3000, h: 2000, px });
        assert!(heavy.len() > LIGHT);
        let (t, p) = pack(&heavy).unwrap();
        assert_eq!((p.w, p.h), (MOST, 1733));
        assert!(t.len() < heavy.len(), "{} of {}", t.len(), heavy.len());
        assert_eq!(unpack(&t).unwrap(), p);
    }

    #[test]
    fn a_photo_stands_as_it_was_held() {
        let p = scene(40, 24);
        let j = jpeg(&p);
        // the note of a phone that was turned to the right
        let note = b"\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let t = points(&[&j[..2], &note[..], &j[2..]].concat()).unwrap();
        assert_eq!((t.w, t.h), (24, 40));
        let was = points(&j).unwrap();
        // its lower left corner is up at the left now
        assert_eq!(t.px[..4], was.px[23 * 40 * 4..23 * 40 * 4 + 4]);
    }

    #[test]
    fn other_files_say_what_to_use() {
        assert!(points(b"GIF89a.......").unwrap_err().contains("GIF"));
        assert!(points(b"\x89PNG\r\n\x1a\n").is_err());
        assert!(unpack("???").is_err());
    }
}
