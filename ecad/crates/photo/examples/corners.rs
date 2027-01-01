//! Where the board is in photos: `corners [OUT.png] PICTURE...`
use ecad_photo::pic::Pic;
fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let (out, files) = if all[0].ends_with(".png") { (Some(&all[0]), &all[1..]) } else { (None, &all[..]) };
    for path in files {
        let p = Pic::read(&std::fs::read(path).expect("a file")).expect("a picture");
        let Some(f) = ecad_photo::find::find(&p) else {
            println!("{path}: nothing");
            continue;
        };
        println!("{path} {}x{}: {:.1?} {:.2}", p.w, p.h, f.corners, f.sure);
        if let Some(out) = out {
            let mut small = p.smaller(f.by);
            for (px, is) in small.px.iter_mut().zip(&f.shape.v) {
                if !is {
                    *px = px.map(|v| v * 0.5);
                    px[0] += 0.5;
                }
            }
            for i in 0..4 {
                let (a, b) = (f.corners[i], f.corners[(i + 1) % 4]);
                for k in 0..2000 {
                    let t = f64::from(k) / 2000.0;
                    let (x, y) = ((a.0 + (b.0 - a.0) * t) / f.by as f64, (a.1 + (b.1 - a.1) * t) / f.by as f64);
                    if x >= 0.0 && y >= 0.0 && (x as usize) < small.w && (y as usize) < small.h {
                        small.px[y as usize * small.w + x as usize] = [1.0, 1.0, 0.0];
                    }
                }
            }
            std::fs::write(out, small.png()).expect("a file");
        }
    }
}
