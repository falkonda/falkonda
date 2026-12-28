//! A film of a mesh turning once: `turn <mesh> <file.mp4> <pictures> <width> <height> <samples> [light]`. The mesh as in `looks`.
use app_doc::Body as Name;
use app_doc::pic::{Coat, Ground, Light, Pic, Skin, Tint};
use app_picture::film::{Order, Turning};
use app_picture::*;
use kern_math::{Point3, Transform, Vec3};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mesh = std::fs::read(&a[1]).unwrap();
    let [pictures, w, h, samples] = [3, 4, 5, 6].map(|i: usize| a[i].parse::<u32>().unwrap());
    let words: Vec<u32> = mesh.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let n = words[0] as usize;
    let v: Vec<[f32; 7]> = words[1..1 + n * 7].chunks_exact(7).map(|c| std::array::from_fn(|i| f32::from_bits(c[i]))).collect();
    let tri: Vec<[u32; 3]> = words[1 + n * 7..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let shape = shape(&v, &tri).unwrap();
    let b = shape.bounds();
    let c = Point3::new((b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0);
    let far = b.radius() * 1.1 / (opening(50.0) / 2.0).tan();
    let light = match a.get(7).map(String::as_str) { Some("window") => (Light::Window, Ground::Grey, Skin::Raw), Some("evening") => (Light::Evening, Ground::Dark, Skin::Black), _ => (Light::Box, Ground::White, Skin::Blue) };
    let pic = Pic { coat: Some(Coat { skin: light.2, tint: Tint::Orange }), light: light.0, ground: light.1, ..Pic::default() };
    let things = vec![Thing { id: 1, shape, place: Transform::IDENTITY, name: Some(Name { step: 1, piece: 0 }), stuff: Stuff::Coat(Skin::Raw.into()), faces: Arc::new(vec![]), bare: Arc::new(vec![]) }];
    let stands = (0..pictures).map(|i| {
        let turn = -std::f64::consts::TAU * f64::from(i) / f64::from(pictures);
        let (yaw, pitch) = (turn - 58f64.to_radians(), 30f64.to_radians());
        (Stand { at: c + Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin()) * far, target: c, up: Vec3::Z }, turn)
    }).collect();
    let now = std::time::Instant::now();
    let t = Turning::start(Order { things, pic, stands, size: (w, h), samples }, || {});
    let file = loop { if let Some(f) = t.file() { break f.unwrap(); } std::thread::sleep(std::time::Duration::from_millis(200)); };
    println!("{} bytes in {:.1} s", file.len(), now.elapsed().as_secs_f64());
    std::fs::write(&a[2], file).unwrap();
}
