//! Parts of pictures side by side, larger: `crop OUT.png X Y W H TIMES PICTURE...`
use ecad_photo::pic::Pic;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<usize> = a[1..6].iter().map(|v| v.parse().expect("a number")).collect();
    let all: Vec<Pic> = a[6..].iter().map(|p| Pic::read(&std::fs::read(p).expect("a file")).expect("a picture")).collect();
    let (w, h, t) = (n[2] * n[4], n[3] * n[4], n[4]);
    let mut out = Pic::new((w + 8) * all.len(), h);
    for (k, p) in all.iter().enumerate() {
        for y in 0..h {
            for x in 0..w {
                let (px, py) = (n[0] + x / t, n[1] + y / t);
                if px < p.w && py < p.h {
                    out.px[y * out.w + k * (w + 8) + x] = p.px[py * p.w + px];
                }
            }
        }
    }
    std::fs::write(&a[0], out.png()).expect("a file");
}
