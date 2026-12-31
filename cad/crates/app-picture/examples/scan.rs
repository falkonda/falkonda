//! Writes a picture that looks like a scan of a gasket, a little turned, with dirt and uneven light.
use app_picture::base::{Points, jpeg};
fn main() {
    let to = std::env::args().nth(1).expect("where to");
    let (w, h, k) = (2000usize, 1500usize, 14.0f64); // 14 points in a mm
    let (s, c) = 3f64.to_radians().sin_cos();
    let mut n = 1u32;
    let mut rnd = || { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); f64::from(n >> 16) / 65536.0 - 0.5 };
    // how deep inside: a plate 100 by 60 with round corners of 12, a hole of 36 in it and four of 6
    let deep = |x: f64, y: f64| -> f64 {
        let (qx, qy) = (x.abs() - 38.0, y.abs() - 18.0);
        let plate = 12.0 - (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0));
        plate.min(x.hypot(y) - 18.0).min((x.abs() - 40.0).hypot(y.abs() - 20.0) - 3.0)
    };
    let px = (0..w * h).flat_map(|i| {
        let (u, v) = (((i % w) as f64 - 1000.0) / k, (750.0 - (i / w) as f64) / k);
        let (x, y) = (u * c + v * s, v * c - u * s);
        let ink = (deep(x, y) * k + 0.5).clamp(0.0, 1.0);
        let light = 232.0 - 0.012 * (i % w) as f64 + 10.0 * rnd();
        let dark = 62.0 + 16.0 * rnd();
        [1.0, 0.985, 0.95].map(|t| ((light * t) * (1.0 - ink) + dark * ink) as u8).into_iter().chain([255])
    }).collect();
    std::fs::write(to, jpeg(&Points { w, h, px })).unwrap();
}
