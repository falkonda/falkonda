//! How fast pictures come while somebody turns a part, and how long the good one takes after that:
//! `drag <mesh> <folder> <width> <height> [card]`. The mesh as in `looks`. The last picture of the turning is written.
use app_doc::pic::Pic;
use app_picture::*;
use kern_math::{Point3, Transform, Vec3};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mesh = std::fs::read(&a[1]).unwrap();
    let [w, h] = [3, 4].map(|i: usize| a[i].parse::<u32>().unwrap());
    if a.get(5).is_some_and(|c| c == "card") {
        use_card(true);
        let begin = Instant::now();
        while !matches!(card_state(), CardState::Ready(_)) && begin.elapsed() < Duration::from_secs(180) { std::thread::sleep(Duration::from_millis(50)); }
        println!("card: {:?}", card_state());
    }
    let words: Vec<u32> = mesh.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let n = words[0] as usize;
    let v: Vec<[f32; 7]> = words[1..1 + n * 7].chunks_exact(7).map(|c| std::array::from_fn(|i| f32::from_bits(c[i]))).collect();
    let tri: Vec<[u32; 3]> = words[1 + n * 7..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let shape = shape(&v, &tri).unwrap();
    let b = shape.bounds();
    let c = Point3::new((b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0);
    let pic = Pic::default();
    let far = b.radius() * 0.66 / (opening(pic.lens) / 2.0).tan();
    let t = Thing { id: 1, shape, place: Transform::IDENTITY, name: None, stuff: Stuff::Coat(app_doc::pic::Skin::Blasted.into()), own: false, skins: Arc::default(), faces: Arc::new(vec![]), bare: Arc::new(vec![]), rough: Arc::default(), hide: false };
    let mut set = Set::default();
    let view = View::new(ViewOptions { samples: 64, ..ViewOptions::default() }, || ()).unwrap();
    let mut took = vec![];
    let mut last = None;
    for i in 0..40 {
        let (yaw, pitch) = ((-58.0 + 3.0 * f64::from(i)).to_radians(), 33f64.to_radians());
        let z = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
        let begin = Instant::now();
        let no = view.show(set.update(std::slice::from_ref(&t), &pic, Stand { at: c + z * far, target: c, up: Vec3::Z }).unwrap(), w, h).unwrap();
        let p = loop {
            if let Some(p) = view.picture().filter(|p| p.scene() == no) { break p; }
            std::thread::sleep(Duration::from_millis(1));
        };
        took.push((begin.elapsed().as_secs_f64() * 1e3, p.width()));
        last = Some((no, begin, p));
    }
    println!("the first, then all others (ms, width): {:.0?}", took[0]);
    println!("{:.0?}", &took[1..]);
    let mean = took[1..].iter().map(|t| t.0).sum::<f64>() / 39.0;
    println!("{mean:.0} ms on average, {:.1} pictures a second", 1e3 / mean);
    let (no, begin, p) = last.unwrap();
    let mut seen = p.width();
    let write = |p: &Picture, name: &str| {
        let file = std::io::BufWriter::new(std::fs::File::create(std::path::Path::new(&a[2]).join(name)).unwrap());
        let mut e = png::Encoder::new(file, p.width() as u32, p.height() as u32);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&finished(p, &pic)).unwrap();
    };
    write(&p, "drag-turning.png");
    while view.progress().activity != Activity::Finished && begin.elapsed() < Duration::from_secs(60) {
        if let Some(p) = view.picture().filter(|p| p.scene() == no && p.width() > seen) {
            seen = p.width();
            println!("after {:.2} s it is {seen} wide, {} samples, clean: {}", begin.elapsed().as_secs_f64(), p.samples(), p.cleaned() > 0.0);
            write(&p, &format!("drag-{seen}.png"));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
