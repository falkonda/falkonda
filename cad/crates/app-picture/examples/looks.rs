//! Pictures of one mesh in every light, on every ground and with every surface: `looks <mesh> <folder> <samples> [what [photo]]`.
//! The mesh is a file of numbers: how many corners, the corners (7 floats), the triangles (3 numbers).
use app_doc::pic::{Coat, Ground, Light, Pic, Skin, Tint};
use app_doc::Body as Name;
use app_picture::*;
use kern_math::{Point3, Transform, Vec3};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mesh, dir, samples) = (std::fs::read(&a[1]).unwrap(), std::path::Path::new(&a[2]), a[3].parse().unwrap());
    let want = a.get(4).cloned().unwrap_or_default();
    let words: Vec<u32> = mesh.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let n = words[0] as usize;
    let v: Vec<[f32; 7]> = words[1..1 + n * 7].chunks_exact(7).map(|c| std::array::from_fn(|i| f32::from_bits(c[i]))).collect();
    let tri: Vec<[u32; 3]> = words[1 + n * 7..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    // round and hollow: all corners look at their middle
    let faces = v.iter().map(|c| c[6].to_bits()).max().unwrap() + 1;
    let bare = (0..faces).filter(|f| {
        let l: Vec<_> = v.iter().filter(|c| c[6].to_bits() == *f).collect();
        let m: [f32; 2] = [0, 1].map(|i| l.iter().map(|c| c[i]).sum::<f32>() / l.len() as f32);
        l.iter().all(|c| c[5].abs() < 0.95 && l.len() > 60 && (m[0] - c[0]) * c[3] + (m[1] - c[1]) * c[4] > 0.0)
    }).collect();
    let shape = shape(&v, &tri).unwrap();
    let b = shape.bounds();
    let t = Thing { id: 1, shape, place: Transform::IDENTITY, name: Some(Name { step: 1, piece: 0 }), stuff: Stuff::Coat(Skin::Blasted.into()), own: false, skins: Arc::default(), faces: Arc::new(vec![]), bare: Arc::new(bare), rough: Arc::default(), hide: false };
    let coat = |skin, tint| Some(Coat { skin, tint });
    let mut all: Vec<(String, Pic)> = vec![
        ("catalogue".into(), Pic { coat: coat(Skin::Blue, Tint::Orange), ..Pic::default() }),
        ("window".into(), Pic { coat: coat(Skin::Raw, Tint::Orange), light: Light::Window, ground: Ground::Grey, ..Pic::default() }),
        ("evening".into(), Pic { coat: coat(Skin::Black, Tint::Orange), light: Light::Evening, ground: Ground::Dark, ..Pic::default() }),
        ("close".into(), Pic { coat: coat(Skin::Blasted, Tint::Orange), lens: 100.0, deep: 25.0, ..Pic::default() }),
        ("proto".into(), Pic { coat: coat(Skin::Matte, Tint::Orange), ..Pic::default() }),
        ("own".into(), Pic { light: Light::Own, ..Pic::default() }),
    ];
    for l in [Light::Box, Light::Window, Light::Evening, Light::Own] { for g in [Ground::White, Ground::Grey, Ground::Dark, Ground::None] { all.push((format!("ground-{l:?}-{g:?}"), Pic { light: l, ground: g, ..Pic::default() })); } }
    for s in Skin::ALL { all.push((format!("skin-{s:?}"), Pic { coat: coat(s, Tint::Orange), ..Pic::default() })); }
    if let Some(f) = a.get(5) {
        let photo = Some(Arc::new(photo::read(std::path::Path::new(f)).unwrap()));
        for g in [Ground::White, Ground::Grey, Ground::Dark, Ground::None] { all.push((format!("photo-{g:?}"), Pic { light: Light::Photo, ground: g, photo: photo.clone(), ..Pic::default() })); }
        all.push(("photo-polished".into(), Pic { light: Light::Photo, coat: coat(Skin::Polished, Tint::Orange), photo, ..Pic::default() }));
    }
    let mut set = Set::default();
    for (name, pic) in all.iter().filter(|p| p.0.contains(&want)) {
        let c = Point3::new((b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0);
        let (yaw, pitch) = (-58f64.to_radians(), 33f64.to_radians());
        let z = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
        let far = b.radius() * 0.66 / (opening(pic.lens) / 2.0).tan();
        let s = set.update(std::slice::from_ref(&t), pic, Stand { at: c + z * far, target: c, up: Vec3::Z }).unwrap();
        let now = std::time::Instant::now();
        let p = render_with(s, &Settings { width: 640, height: 360, samples, noise: 0.0, look: studio::look(pic), ..Settings::default() }, || {}).unwrap().wait().unwrap();
        // as it is in a file: with white paper below, if there is some
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}.png"))).unwrap()), 640, 360);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&finished(&p, pic)).unwrap();
        println!("{name}: {:.1} s", now.elapsed().as_secs_f64());
    }
}
