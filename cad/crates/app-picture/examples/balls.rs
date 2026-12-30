//! Draws the balls that stand for the surfaces: `balls <file.png>`, or `balls <file.png> 19 20` to draw only these anew in a sheet that is there. Twelve in a row: those with a colour of their own, then each other one in its colours,
//! in the order of `app_picture::skin::BALLS`.
use app_doc::pic::{Ground, Pic};
use app_picture::*;
use kern_math::{Point3, Transform, Vec3};
use std::sync::Arc;

fn main() {
    let (n, m) = (96u32, 48u32);
    let mut v = vec![];
    for j in 0..=m { for i in 0..=n {
        let (a, b) = (f64::from(i) / f64::from(n) * std::f64::consts::TAU, f64::from(j) / f64::from(m) * std::f64::consts::PI);
        let d = [b.sin() * a.cos(), b.sin() * a.sin(), b.cos()].map(|x| x as f32);
        v.push([d[0] * 12.0, d[1] * 12.0, d[2] * 12.0, d[0], d[1], d[2], f32::from_bits(0)]);
    } }
    let at = |i: u32, j: u32| j * (n + 1) + i;
    let tri: Vec<[u32; 3]> = (0..m).flat_map(|j| (0..n).flat_map(move |i| [[at(i, j), at(i, j + 1), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i + 1, j)]])).filter(|t| { let p = t.map(|k| v[k as usize]); (0..3).all(|a| (0..3).any(|x| (p[a][x] - p[(a + 1) % 3][x]).abs() > 1e-6)) }).collect();
    let ball = shape(&v, &tri).unwrap();
    let side = 80usize;
    let rows = skin::BALLS.len().div_ceil(12);
    let (w, h) = (side * 12, side * rows);
    let mut out = vec![0u8; w * h * 4];
    let only: Vec<usize> = std::env::args().skip(2).map(|a| a.parse().unwrap()).collect();
    if !only.is_empty() { png::Decoder::new(std::io::BufReader::new(std::fs::File::open(std::env::args().nth(1).unwrap()).unwrap())).read_info().unwrap().next_frame(&mut out).unwrap(); }
    let z = Vec3::new(0.62, -0.62, 0.48).normalized().unwrap();
    for (k, c) in skin::BALLS.iter().enumerate().filter(|b| only.is_empty() || only.contains(&b.0)) {
        let t = Thing { id: 1, shape: ball.clone(), place: Transform::IDENTITY, name: None, stuff: Stuff::Coat(*c), own: false, skins: Arc::default(), faces: Arc::new(vec![]), bare: Arc::new(vec![]), rough: Arc::default(), hide: false };
        let pic = Pic { ground: Ground::None, lens: 100.0, ..Pic::default() };
        let mut set = Set::default();
        let far = 13.0 / (opening(100.0) / 2.0).tan();
        let s = set.update(&[t], &pic, Stand { at: Point3::ZERO + z * far, target: Point3::ZERO, up: Vec3::Z }).unwrap().clone();
        let mut s = s;
        let mut around = s.surroundings().clone();
        around.floor = studio_render::Floor::None;
        // clear plastic shows its colour only in front of something bright
        if c.skin == app_doc::pic::Skin::Clear { around.backdrop = studio_render::Backdrop::Color([1.6; 3]); }
        if matches!(c.skin, app_doc::pic::Skin::Glass | app_doc::pic::Skin::Frosted) { around.backdrop = studio_render::Backdrop::Color([0.35; 3]); }
        s.set_surroundings(around).unwrap();
        let p = render_with(&s, &Settings { width: side as u32, height: side as u32, samples: 256, noise: 0.0, look: studio::look(&pic), ..Settings::default() }, || {}).unwrap().wait().unwrap();
        let (x, y) = (k % 12 * side, k / 12 * side);
        let edge = side as f64 / 2.0 * (12.0f64 / far).asin().tan() / (opening(100.0) / 2.0).tan();
        for r in 0..side { for q in 0..side {
            let from = ((q as f64 + 0.5 - side as f64 / 2.0).powi(2) + (r as f64 + 0.5 - side as f64 / 2.0).powi(2)).sqrt();
            let (i, o) = ((r * side + q) * 4, ((y + r) * w + x + q) * 4);
            out[o..o + 3].copy_from_slice(&p.srgb()[i..i + 3]);
            out[o + 3] = ((edge + 0.5 - from).clamp(0.0, 1.0) * 255.0) as u8;
        } }
    }
    let mut e = png::Encoder::new(std::fs::File::create(std::env::args().nth(1).unwrap()).unwrap(), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&out).unwrap();
}
