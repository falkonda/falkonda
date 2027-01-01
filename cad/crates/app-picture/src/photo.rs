//! A photo as light: read, made into all directions around the part, made small, and packed for the project.
use ecad_say::{Said, say};
use app_doc::pic::Photo;
use render_scene::util::image::ImageNumber;
use render_scene::util::image_io::{Pixels, read_pixels};
use std::path::{Path, PathBuf};

/// Light needs no more: also a polished part shows it small.
const WIDE: usize = 512;
const HIGH: usize = WIDE / 2;
/// How bright a photo is made on average, so that it lights a part like the box does.
const BRIGHT: f32 = 0.8;

fn linear(v: f32) -> f32 { if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }
/// What is white in a usual photo was brighter than the photo can say: a lamp or a window. So it gets some of that back.
fn bright(p: [f32; 3]) -> [f32; 3] {
    let s = ((p[0].max(p[1]).max(p[2]) - 0.85) / 0.15).max(0.0);
    p.map(|v| linear(v) * (1.0 + 7.0 * s * s))
}

/// How a phone was held: 1 to 8, as the photo says it itself.
pub(crate) fn held(jpeg: &[u8]) -> u8 {
    let find = || -> Option<u8> {
        let mut at = 2;
        loop {
            let [0xff, kind, a, b] = *jpeg.get(at..at + 4)? else { return None };
            if matches!(kind, 0xda | 0xd9) { return None; }
            let part = jpeg.get(at + 4..at + 2 + usize::from(u16::from_be_bytes([a, b])))?;
            at += 2 + usize::from(u16::from_be_bytes([a, b]));
            let Some(t) = part.strip_prefix(b"Exif\0\0").filter(|_| kind == 0xe1) else { continue };
            let small = t.starts_with(b"II");
            let two = |i: usize| t.get(i..i + 2).map(|b| { let b = [b[0], b[1]]; usize::from(if small { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }) });
            let four = |i: usize| t.get(i..i + 4).map(|b| { let b = [b[0], b[1], b[2], b[3]]; (if small { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) as usize });
            let first = four(4)?;
            return (0..two(first)?).map(|i| first + 2 + 12 * i).find(|e| two(*e) == Some(0x0112)).and_then(|e| two(e + 8)).map(|v| v as u8);
        }
    };
    if jpeg.starts_with(&[0xff, 0xd8]) { find().filter(|v| (1..=8).contains(v)).unwrap_or(1) } else { 1 }
}

/// Where a point of it lies in the file.
pub(crate) fn turned(held: u8, x: usize, y: usize, w: usize, h: usize) -> (usize, usize) { match held { 2 => (w - 1 - x, y), 3 => (w - 1 - x, h - 1 - y), 4 => (x, h - 1 - y), 5 => (y, x), 6 => (y, h - 1 - x), 7 => (w - 1 - y, h - 1 - x), 8 => (w - 1 - y, x), _ => (x, y) } }

/// The photo in the file. Any photo will do; one of all directions, twice as wide as high, is the best.
pub fn read(file: &Path) -> Result<Photo, Said> {
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > 1 << 29 { return Err(say!("it is larger than 512 MB")); }
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    let mut p = made(&data)?;
    p.name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Ok(p)
}

fn made(data: &[u8]) -> Result<Photo, Said> {
    let (spec, px) = read_pixels(data).map_err(|e| e.to_string())?;
    let (w, h, n) = (spec.width, spec.height, spec.nchannels);
    if w == 0 || h == 0 || n == 0 { return Err(say!("it is empty")); }
    let color = |i: usize, get: &dyn Fn(usize) -> f32| { let r = get(i * n); if n < 3 { [r; 3] } else { [r, get(i * n + 1), get(i * n + 2)] } };
    let at = |x: usize, y: usize| -> [f32; 3] {
        let i = y * w + x;
        let c = match &px {
            Pixels::Byte(v) => bright(color(i, &|k| f32::from(v[k]) / 255.0)),
            Pixels::Ushort(v) => bright(color(i, &|k| f32::from(v[k]) / 65535.0)),
            Pixels::Half(v) => color(i, &|k| v[k].to_float()),
            Pixels::Float(v) => color(i, &|k| v[k]),
        };
        c.map(|v| if v.is_finite() { v.clamp(0.0, 1e6) } else { 0.0 })
    };
    let held = held(data);
    let (tw, th) = if held > 4 { (h, w) } else { (w, h) };
    // as it was held
    let turned = |x: usize, y: usize| { let (u, v) = turned(held, x, y, w, h); at(u, v) };
    // a usual photo is half of the room, and the other half is its mirror picture: so there is no seam
    let all = (tw as f64 / th as f64 - 2.0).abs() < 0.05;
    let half = if all { WIDE } else { WIDE / 2 };
    let mut small = vec![[0f32; 3]; WIDE * HIGH];
    for y in 0..HIGH {
        let (y0, y1) = (y * th / HIGH, ((y + 1) * th).div_ceil(HIGH));
        for x in 0..half {
            let (x0, x1) = (x * tw / half, ((x + 1) * tw).div_ceil(half));
            let mut sum = [0f64; 3];
            for v in y0..y1 { for u in x0..x1 { let c = turned(u, v); for k in 0..3 { sum[k] += f64::from(c[k]); } } }
            let c = sum.map(|s| (s / ((y1 - y0) * (x1 - x0)) as f64) as f32);
            small[y * WIDE + x] = c;
            if !all { small[y * WIDE + WIDE - 1 - x] = c; }
        }
    }
    // near the top and the bottom a row is a small ring
    let (mut sum, mut of) = (0f64, 0f64);
    for (y, row) in small.chunks_exact(WIDE).enumerate() {
        let part = ((y as f64 + 0.5) / HIGH as f64 * std::f64::consts::PI).sin();
        for c in row { sum += part * f64::from(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]); of += part; }
    }
    let mean = (sum / of) as f32;
    if mean <= 1e-7 { return Err(say!("it is all black")); }
    let bytes: Vec<u8> = small.iter().flat_map(|c| rgbe(c.map(|v| v * BRIGHT / mean))).collect();
    // the numbers of one kind next to each other pack better
    let sorted: Vec<u8> = (0..4).flat_map(|k| bytes.iter().skip(k).step_by(4).copied()).collect();
    Ok(Photo { name: String::new(), light: to_text(&miniz_oxide::deflate::compress_to_vec(&sorted, 9)) })
}

/// Three numbers that share how large they are.
fn rgbe(c: [f32; 3]) -> [u8; 4] {
    let most = c[0].max(c[1]).max(c[2]);
    if most < 1e-30 { return [0; 4]; }
    let mut e = most.log2().floor() as i32 + 1;
    if (most * 2f32.powi(8 - e)).round() > 255.0 { e += 1; }
    let [r, g, b] = c.map(|v| (v * 2f32.powi(8 - e)).round().clamp(0.0, 255.0) as u8);
    [r, g, b, (e + 128).clamp(0, 255) as u8]
}

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub(crate) fn to_text(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let v = c.iter().enumerate().fold(0u32, |v, (i, b)| v | u32::from(*b) << (16 - 8 * i));
        for i in 0..=c.len() { s.push(char::from(SIGNS[(v >> (18 - 6 * i) & 63) as usize])); }
    }
    s
}
pub(crate) fn from_text(s: &str) -> Option<Vec<u8>> {
    static BACK: [u8; 256] = { let mut b = [255; 256]; let mut i = 0; while i < 64 { b[SIGNS[i] as usize] = i as u8; i += 1; } b };
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 2);
    for c in s.as_bytes().chunks(4) {
        let mut v = 0u32;
        for (i, b) in c.iter().enumerate() { let k = BACK[usize::from(*b)]; if k == 255 { return None; } v |= u32::from(k) << (18 - 6 * i); }
        out.extend((1..c.len()).map(|i| (v >> (24 - 8 * i)) as u8));
    }
    Some(out)
}

/// The photo as a file, for the renderer reads its light from one. Its name says what is in it, so it is written once.
pub fn file(p: &Photo) -> Result<PathBuf, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    p.light.hash(&mut h);
    let to = std::env::temp_dir().join(format!("falkonda-light-{:016x}.hdr", h.finish()));
    let head = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {HIGH} +X {WIDE}\n");
    let full = WIDE * HIGH * 4;
    if std::fs::metadata(&to).is_ok_and(|m| m.len() == (head.len() + full) as u64) { return Ok(to); }
    let damaged = || ecad_say::code("the photo in this project is damaged").to_string();
    let v = from_text(&p.light).and_then(|d| miniz_oxide::inflate::decompress_to_vec_with_limit(&d, full).ok()).filter(|v| v.len() == full).ok_or_else(damaged)?;
    let mut out = head.into_bytes();
    let n = WIDE * HIGH;
    // a row that begins like a packed one would be read as one
    for i in 0..n { let mut q = [v[i], v[n + i], v[2 * n + i], v[3 * n + i]]; if i % WIDE == 0 && q[0] == 2 && q[1] == 2 { q[0] = 3; } out.extend(q); }
    app_doc::file::replace(&to, &out)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: usize, h: usize, at: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| at(x, y)).collect();
        e.write_header().unwrap().write_image_data(&px).unwrap();
        out
    }
    fn seen(p: &Photo) -> Vec<f32> {
        let f = file(p).unwrap();
        let (s, Pixels::Float(v)) = read_pixels(&std::fs::read(&f).unwrap()).unwrap() else { panic!("no numbers") };
        let _ = std::fs::remove_file(f);
        assert_eq!((s.width, s.height), (WIDE, HIGH));
        v
    }

    #[test]
    fn bytes_become_text_and_come_back() {
        for n in 0..9u8 { let d: Vec<u8> = (0..n).map(|i| i.wrapping_mul(97) ^ 0xa5).collect(); assert_eq!(from_text(&to_text(&d)), Some(d)); }
        assert_eq!(from_text("ab(c"), None);
    }
    #[test]
    fn a_photo_of_all_directions_stays_as_it_is() {
        // red on the left, green on the right, and dark below
        let v = seen(&made(&png(200, 100, |x, y| if y >= 50 { [10; 3] } else if x < 100 { [200, 0, 0] } else { [0, 200, 0] })).unwrap());
        let at = |x: usize, y: usize| &v[(y * WIDE + x) * 3..][..3];
        assert!(at(20, 40)[0] > 0.5 && at(20, 40)[1] == 0.0);
        assert!(at(400, 40)[1] > 0.5 && at(400, 40)[0] == 0.0);
        assert!(at(20, 200)[0] < 0.05);
    }
    #[test]
    fn a_usual_photo_has_no_seam() {
        let v = seen(&made(&png(120, 90, |x, _| [(x * 2) as u8, 40, 90])).unwrap());
        for y in [0, 100, 255] { for x in 0..WIDE / 2 { assert_eq!(v[(y * WIDE + x) * 3..][..3], v[(y * WIDE + WIDE - 1 - x) * 3..][..3]); } }
    }
    #[test]
    fn dark_and_bright_photos_light_alike() {
        let mean = |b: u8| { let v = seen(&made(&png(64, 32, |_, _| [b; 3])).unwrap()); v.iter().sum::<f32>() / v.len() as f32 };
        for b in [3, 60, 200, 255] { assert!((mean(b) - BRIGHT).abs() < 0.02, "{b}: {}", mean(b)); }
        // a white window is brighter than white paper
        let v = seen(&made(&png(64, 32, |x, _| if x < 4 { [255; 3] } else { [128; 3] })).unwrap());
        assert!(v[0] / v[3 * 300] > 20.0);
    }
    #[test]
    fn what_is_no_photo_is_said() {
        assert_eq!(made(&png(8, 8, |_, _| [0; 3])).unwrap_err(), "it is all black");
        assert!(made(b"RIFF0000WEBP").unwrap_err().contains("JPEG"));
        assert!(file(&Photo { name: String::new(), light: "ab(c".into() }).unwrap_err().contains("damaged"));
    }
    #[test]
    fn a_photo_says_how_the_phone_was_held() {
        for small in [true, false] {
            let two = |v: u16| if small { v.to_le_bytes() } else { v.to_be_bytes() };
            let four = |v: u32| if small { v.to_le_bytes() } else { v.to_be_bytes() };
            let mut t = b"Exif\0\0".to_vec();
            t.extend(if small { b"II" } else { b"MM" });
            for b in [&two(42)[..], &four(8), &two(2), &two(0x010f), &two(2), &four(1), &four(0), &two(0x0112), &two(3), &four(1), &two(6), &two(0)] { t.extend(b); }
            let mut j = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xe1];
            j.extend((t.len() as u16 + 2).to_be_bytes());
            j.extend(t);
            assert_eq!(held(&j), 6);
            assert_eq!(held(&j[..30]), 1);
        }
    }
}
