//! What is seen in a photo: `look PHOTO WIDTH_MM OUT.png [x0 y0 x1 y1 x2 y2 x3 y3]`.
use ecad_photo::{find, flat, pic::Pic, plane::{Plane, aspect}, see};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let p = Pic::read(&std::fs::read(&a[0]).expect("a file")).expect("a picture");
    let c = if a.len() > 10 {
        let n: Vec<f64> = a[3..11].iter().map(|v| v.parse().expect("a number")).collect();
        [(n[0], n[1]), (n[2], n[3]), (n[4], n[5]), (n[6], n[7])]
    } else {
        find::find(&p).expect("a board").corners
    };
    let wide: f64 = a[1].parse().expect("millimetres");
    let ratio = aspect(c, (p.w as f64 / 2.0, p.h as f64 / 2.0));
    let per_mm = (flat::sides(&c).0 / wide).clamp(12.0, 40.0);
    let (w, h) = ((wide * per_mm) as usize, (wide / ratio * per_mm) as usize);
    let plane = Plane::corners([(0.0, 0.0), (w as f64, 0.0), (w as f64, h as f64), (0.0, h as f64)], c).expect("a plane");
    let flat = flat::through(&p, &plane, w, h);
    let t = std::time::Instant::now();
    let s = see::see(&flat, &flat::all(w, h), per_mm);
    println!("{w} x {h}, {per_mm:.1} per mm, {:.1} x {:.1} mm, contrast {:.1}, dark {}, {:?}", wide, wide / ratio, s.contrast, s.is_dark, t.elapsed());
    std::fs::write(&a[2], see::picture(&s).png()).expect("a file");
    std::fs::write(a[2].replace(".png", "-flat.jpg"), flat.jpeg(85)).expect("a file");
}
