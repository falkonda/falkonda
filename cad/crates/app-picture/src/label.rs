//! Logos and labels: a picture file made ready for the project, and where it lies on a body.
use ecad_say::{Said, say};
use crate::Thing;
use crate::photo::{from_text, to_text};
use app_doc::pic::{Art, Ink, Label};
use kern_math::{Aabb3, Transform, Vec3};
use render_scene::util::image::ImageNumber;
use render_scene::util::image_io::{Pixels, read_pixels};
use render_studio::{Label as Laid, LabelPicture};
use std::path::Path;
use std::sync::Arc;

/// Longest side in points. A logo as large as the picture is still sharp with it.
const MOST: usize = 1400;
/// From here on a border counts as paper.
const PAPER: u8 = 200;

/// The picture in a file, without its empty border. White paper around it goes away if nothing in the file is clear already.
pub fn read(file: &Path) -> Result<Art, Said> {
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) { return Err(say!("save it as a PNG first, drawings (SVG) cannot be read yet")); }
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > 1 << 28 { return Err(say!("it is larger than 256 MB")); }
    made(&std::fs::read(file).map_err(|e| e.to_string())?, &file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))
}

fn made(data: &[u8], name: &str) -> Result<Art, Said> {
    let (spec, px) = read_pixels(data).map_err(|e| e.to_string())?;
    let (w, h, n) = (spec.width, spec.height, spec.nchannels);
    if w == 0 || h == 0 || n == 0 { return Err(say!("it is empty")); }
    let byte = |i: usize| match &px {
        Pixels::Byte(v) => v[i], Pixels::Ushort(v) => (v[i] >> 8) as u8,
        Pixels::Half(v) => (v[i].to_float().clamp(0.0, 1.0) * 255.0).round() as u8, Pixels::Float(v) => (v[i].clamp(0.0, 1.0) * 255.0).round() as u8,
    };
    let mut all: Vec<[u8; 4]> = (0..w * h).map(|i| { let g = byte(i * n); match n { 1 => [g, g, g, 255], 2 => [g, g, g, byte(i * n + 1)], 3 => [g, byte(i * n + 1), byte(i * n + 2), 255], _ => [g, byte(i * n + 1), byte(i * n + 2), byte(i * n + 3)] } }).collect();
    if all.iter().all(|p| p[3] == 255) { cut_paper(&mut all, w, h); }
    // only what is there counts for its width
    let there = |x: usize, y: usize| all[y * w + x][3] > 8;
    let rows: Vec<usize> = (0..h).filter(|y| (0..w).any(|x| there(x, *y))).collect();
    let cols: Vec<usize> = (0..w).filter(|x| (0..h).any(|y| there(*x, y))).collect();
    let (Some((x0, x1)), Some((y0, y1))) = (cols.first().zip(cols.last()), rows.first().zip(rows.last())) else { return Err(say!("nothing can be seen in it")) };
    let (x0, y0, cw, ch) = (*x0, *y0, x1 - x0 + 1, y1 - y0 + 1);
    let k = (MOST as f64 / cw.max(ch) as f64).min(1.0);
    let (tw, th) = (((cw as f64 * k).round() as usize).max(1), ((ch as f64 * k).round() as usize).max(1));
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (a, b) = (y0 + y * ch / th, y0 + ((y + 1) * ch).div_ceil(th));
        for x in 0..tw {
            let (c, d) = (x0 + x * cw / tw, x0 + ((x + 1) * cw).div_ceil(tw));
            let (mut sum, mut of, mut count) = ([0u64; 3], 0u64, 0u64);
            for v in a..b { for u in c..d { let p = all[v * w + u]; for i in 0..3 { sum[i] += u64::from(p[i]) * u64::from(p[3]); } of += u64::from(p[3]); count += 1; } }
            out.extend(sum.map(|s| ((s + of / 2) / of.max(1)) as u8));
            out.push(((of + count / 2) / count) as u8);
        }
    }
    // the numbers of one kind next to each other pack better
    let sorted: Vec<u8> = (0..4).flat_map(|k| out.iter().skip(k).step_by(4).copied()).collect();
    Ok(Art { name: name.into(), w: tw as u32, h: th as u32, px: to_text(&miniz_oxide::deflate::compress_to_vec(&sorted, 9)) })
}

/// White that reaches in from the border is paper, if all four corners are white. White inside of the logo stays.
fn cut_paper(px: &mut [[u8; 4]], w: usize, h: usize) {
    let least = |p: [u8; 4]| p[0].min(p[1]).min(p[2]);
    if [0, w - 1, (h - 1) * w, h * w - 1].iter().any(|i| least(px[*i]) < 240) { return; }
    let mut seen = vec![false; px.len()];
    let mut open: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    while let Some(i) = open.pop() {
        let p = px[i];
        if seen[i] || least(p) < PAPER { continue; }
        seen[i] = true;
        // a soft edge is part ink and part paper: the paper is taken out of its colour
        let a = f32::from(255 - least(p)) / f32::from(255 - PAPER);
        let c = |v: u8| if a > 0.0 { (255.0 - f32::from(255 - v) / a).clamp(0.0, 255.0).round() as u8 } else { 255 };
        px[i] = [c(p[0]), c(p[1]), c(p[2]), (a.min(1.0) * 255.0).round() as u8];
        let (x, y) = (i % w, i / w);
        if x > 0 { open.push(i - 1); }
        if x + 1 < w { open.push(i + 1); }
        if y > 0 { open.push(i - w); }
        if y + 1 < h { open.push(i + w); }
    }
}

pub(crate) fn picture(a: &Art) -> Result<Arc<LabelPicture>, String> {
    let full = a.w as usize * a.h as usize * 4;
    let bad = || ecad_say::plain!("the picture {} in this project is damaged", a.name);
    if full == 0 || a.w.max(a.h) as usize > MOST { return Err(bad()); }
    let v = from_text(&a.px).and_then(|d| miniz_oxide::inflate::decompress_to_vec_with_limit(&d, full).ok()).filter(|v| v.len() == full).ok_or_else(bad)?;
    let n = full / 4;
    LabelPicture::new(a.w, a.h, (0..n).flat_map(|i| [v[i], v[n + i], v[2 * n + i], v[3 * n + i]]).collect()).map_err(|e| e.to_string())
}

fn v3(p: [f64; 3]) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
/// To the right and up on a label, seen from the front. Without a turn it stands upright, and on a level face it is read from the front of the part.
pub fn axes(front: [f64; 3], turn: f64) -> [Vec3; 3] {
    let n = v3(front).normalized().unwrap_or(Vec3::Z);
    let up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
    let up = (up - n * n.dot(up)).normalized().unwrap_or(Vec3::X);
    let right = up.cross(n);
    let (s, c) = turn.to_radians().sin_cos();
    [right * c + up * s, up * c - right * s, n]
}

/// Where a label lies on a body, in the places of its shape: it is found anew each time, so it stays on a part that changes.
pub(crate) fn lay(l: &Label, t: &Thing, picture: Arc<LabelPicture>) -> Laid {
    let [right, up, n] = axes(l.front, l.turn);
    let dots = t.rough.dots(4000, &Transform::IDENTITY);
    let b = Aabb3::from_points(dots.iter().copied());
    let (mid, far) = if b.is_empty() { (Vec3::ZERO, 1.0) } else { (b.center(), b.size().norm().max(1e-3)) };
    let reach = |d: Vec3| dots.iter().map(|p| (*p - mid).dot(d)).fold(0.0, f64::max);
    let high = f64::from(l.art.h.max(1)) / f64::from(l.art.w.max(1));
    let wide = if l.wide > 0.0 { l.wide } else { (reach(right).min(reach(right * -1.0)) * 1.1).min(reach(up).min(reach(up * -1.0)) * 1.1 / high).max(far * 0.01) };
    let aim = l.at.map_or(mid, v3);
    let from = aim + n * (far * 2.0 - (aim - mid).dot(n));
    let hits = t.rough.hits(from, n * -1.0);
    // the place that was chosen, or what one sees first from this side
    let near = |d: &f64| if l.at.is_some() { (from - n * *d - aim).norm() } else { *d };
    let at = hits.into_iter().min_by(|a, b| near(a).total_cmp(&near(b))).map_or_else(|| l.at.map_or(mid + n * reach(n), v3), |d| from - n * d);
    // on a flat face nothing below it is printed, on a round one the picture goes around
    let level = (0..49).filter(|i| { let (x, y) = (f64::from(i % 7) / 6.0 - 0.5, f64::from(i / 7) / 6.0 - 0.5); let p = at + right * (x * wide) + up * (y * wide * high); t.rough.hits(p + n * far, n * -1.0).iter().any(|d| (d - far).abs() < wide * 0.01) }).count();
    let depth = if level >= 20 { wide * 0.02 } else { wide.max(wide * high) * 0.5 };
    let (roughness, metal) = match l.ink { Ink::Print => (0.45, 0.0), Ink::Gloss => (0.08, 0.0), Ink::Foil => (0.14, 1.0) };
    let v = |p: Vec3| [p.x, p.y, p.z];
    Laid { depth, roughness, metal, ..Laid::new(picture, v(at), v(right * wide), v(up * (wide * high))) }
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
    fn points(a: &Art) -> Vec<u8> { miniz_oxide::inflate::decompress_to_vec(&from_text(&a.px).unwrap()).unwrap() }

    #[test]
    fn paper_goes_away_and_white_inside_stays() {
        // a red ring on white, white inside
        let a = made(&png(40, 30, |x, y| if (10..30).contains(&x) && (5..25).contains(&y) && !((15..25).contains(&x) && (10..20).contains(&y)) { [200, 0, 0] } else { [255; 3] }), "ring.png").unwrap();
        assert_eq!((a.w, a.h, &*a.name), (20, 20, "ring.png"));
        let p = points(&a);
        assert!(p[1200..].iter().all(|v| *v == 255), "the middle is still there");
        assert_eq!((p[0], p[400], p[10 * 20 + 10], p[400 + 10 * 20 + 10]), (200, 0, 255, 255));
        picture(&a).unwrap();
        // a photo to its border stays whole
        let a = made(&png(30, 20, |x, _| [x as u8 * 4, 90, 30]), "x").unwrap();
        assert_eq!((a.w, a.h), (30, 20));
        assert!(made(&png(8, 8, |_, _| [255; 3]), "x").is_err());
        assert!(picture(&Art { px: "abcd".into(), ..a }).is_err());
    }
    #[test]
    fn a_label_is_read_from_the_front() {
        for f in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0], [1.0, 1.0, 0.3]] {
            let [r, u, n] = axes(f, 0.0);
            assert!((r.cross(u) - n).norm() < 1e-9, "{f:?}");
            let [q, _, _] = axes(f, 90.0);
            assert!((q - u).norm() < 1e-9, "it turns against the clock");
        }
        assert!((axes([0.0, -1.0, 0.0], 0.0)[0] - Vec3::X).norm() < 1e-9 && (axes([0.0, 0.0, 1.0], 0.0)[0] - Vec3::X).norm() < 1e-9);
    }
}
