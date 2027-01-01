//! What a film for the guide needs beside the window: a camera that goes nearer, a pointer, and a ring where it clicks.
//! The window is drawn larger than the film, so what is near stays sharp.
use app_ui::geom::Pt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye { pub x: f64, pub y: f64, pub near: f64 }
impl Eye {
    /// Never past the edge of the window.
    fn inside(self, w: f64, h: f64) -> Self {
        let near = self.near.max(1.0);
        let (a, b) = (w / near / 2.0, h / near / 2.0);
        Self { x: self.x.clamp(a, w - a), y: self.y.clamp(b, h - b), near }
    }
}
pub struct Lens {
    /// The film.
    pub out: (usize, usize),
    from: Eye, to: Eye, since: f64, takes: f64,
    pub clicks: Vec<(Pt, f64)>,
    pub held: bool,
}
const ARROW: [(f64, f64); 7] = [(0.0, 0.0), (0.0, 17.0), (4.0, 13.4), (6.7, 19.6), (9.5, 18.4), (6.9, 12.4), (12.2, 12.0)];

impl Lens {
    /// `w` and `h` are the window in its own units.
    pub fn new(out: (usize, usize), w: f64, h: f64) -> Self { let e = Eye { x: w / 2.0, y: h / 2.0, near: 1.0 }; Self { out, from: e, to: e, since: 0.0, takes: 1.0, clicks: vec![], held: false } }
    pub fn at(&self, now: f64) -> Eye {
        let k = ((now - self.since) / self.takes).clamp(0.0, 1.0);
        let k = k * k * k * (k * (k * 6.0 - 15.0) + 10.0);
        let mix = |a: f64, b: f64| a + (b - a) * k;
        // the width that is seen changes evenly, so the place looked at does not swing away on the way
        let wide = mix(1.0 / self.from.near, 1.0 / self.to.near);
        Eye { x: mix(self.from.x, self.to.x), y: mix(self.from.y, self.to.y), near: 1.0 / wide }
    }
    pub fn look(&mut self, to: Eye, now: f64, takes: f64) { self.from = self.at(now); (self.to, self.since, self.takes) = (to, now, takes.max(1.0)); }

    /// One picture of the film from one of the window. `scale` is pixels for each unit of the window.
    pub fn take(&self, px: &[u8], w: usize, h: usize, scale: f64, now: f64, pointer: Pt) -> Vec<u8> {
        let (ow, oh) = self.out;
        let eye = self.at(now).inside(w as f64 / scale, h as f64 / scale);
        // pixels of the window for one of the film
        let step = w as f64 / ow as f64 / eye.near;
        let (x0, y0) = (eye.x * scale - step * ow as f64 / 2.0, eye.y * scale - step * oh as f64 / 2.0);
        // Where each column and row of the film is read, up to two places each, and how much the second pixel counts. All whole numbers, as this
        // is done for every pixel of every picture.
        let far_in = |o: f64, n: usize, most: usize| -> Vec<[(usize, u32); 2]> { (0..n).map(|i| { let at = o + (i as f64 + 0.5) * step; let d = if step > 1.0 { step / 4.0 } else { 0.0 }; [at - d, at + d].map(|x| { let x = (x - 0.5).clamp(0.0, most as f64 - 1.001); (x as usize, (x.fract() * 256.0) as u32) }) }).collect() };
        let (cols, lines) = (far_in(x0, ow, w), far_in(y0, oh, h));
        let twice = step > 1.0;
        let get = |i: usize, j: usize| -> [f64; 3] {
            let mut sum = [0u32; 3];
            let of = if twice { 2 } else { 1 };
            for &(y, v) in &lines[j][..of] {
                for &(x, u) in &cols[i][..of] {
                    let a = (y * w + x) * 4;
                    let (p, q) = (&px[a..a + 8], &px[a + w * 4..a + w * 4 + 8]);
                    for c in 0..3 { sum[c] += (u32::from(p[c]) * (256 - u) + u32::from(p[c + 4]) * u) * (256 - v) + (u32::from(q[c]) * (256 - u) + u32::from(q[c + 4]) * u) * v; }
                }
            }
            let k = 1.0 / 65536.0 / (of * of) as f64;
            sum.map(|s| f64::from(s) * k)
        };
        // the pointer, in pixels of the film
        let on = |p: Pt| ((f64::from(p.x) * scale - x0) / step, (f64::from(p.y) * scale - y0) / step);
        let (tx, ty) = on(pointer);
        let big = ow as f64 / 1440.0 * 1.9 * eye.near.powf(0.35) * if self.held || self.clicks.iter().any(|c| now - c.1 < 130.0) { 0.86 } else { 1.0 };
        let rings: Vec<(f64, f64, f64, f64)> = self.clicks.iter().filter_map(|c| { let k = (now - c.1) / 480.0; if !(0.0..1.0).contains(&k) { return None; } let p = on(c.0); Some((p.0, p.1, (8.0 + 30.0 * (1.0 - (1.0 - k) * (1.0 - k))) * ow as f64 / 1440.0, 1.0 - k)) }).collect();
        let mut out = vec![255u8; ow * oh * 4];
        let rows = oh.div_ceil(4);
        std::thread::scope(|s| for (n, part) in out.chunks_mut(rows * ow * 4).enumerate() {
            let (get, rings) = (&get, &rings);
            s.spawn(move || for (k, q) in part.chunks_exact_mut(4).enumerate() {
                let (i, j) = (k % ow, n * rows + k / ow);
                let mut c = get(i, j);
                let (fx, fy) = (i as f64 + 0.5, j as f64 + 0.5);
                let mut lay = |rgb: [f64; 3], a: f64| for m in 0..3 { c[m] += (rgb[m] - c[m]) * a; };
                for &(rx, ry, r, a) in rings {
                    let far = (fx - rx).hypot(fy - ry);
                    let edge = (2.6 - (far - r).abs()).clamp(0.0, 1.0);
                    let disc = (r - far).clamp(0.0, 1.0) * 0.22;
                    lay([242.0, 74.0, 29.0], (edge + disc).min(1.0) * a);
                }
                let (ax, ay) = ((fx - tx) / big, (fy - ty) / big);
                if ax > -4.0 && ay > -4.0 && ax < 18.0 && ay < 26.0 {
                    let (mut dark, mut light, mut shade) = (0.0, 0.0, 0.0);
                    for m in 0..16 {
                        let (u, v) = (ax + (f64::from(m % 4) - 1.5) / 4.0 / big, ay + (f64::from(m / 4) - 1.5) / 4.0 / big);
                        let f = far(u, v);
                        if f < 0.0 { dark += 1.0 / 16.0; }
                        if f < 1.25 { light += 1.0 / 16.0; }
                        shade += (1.0 - (far(u - 0.8, v - 1.6) - 1.0) / 3.0).clamp(0.0, 1.0) / 16.0;
                    }
                    lay([0.0; 3], shade * 0.35);
                    lay([255.0; 3], light);
                    lay([18.0; 3], dark);
                }
                for m in 0..3 { q[m] = c[m].round().clamp(0.0, 255.0) as u8; }
            });
        });
        out
    }
}
/// How far a point is from the arrow; less than nothing inside.
fn far(x: f64, y: f64) -> f64 {
    let (mut d, mut inside) = (f64::MAX, false);
    for i in 0..ARROW.len() {
        let ((ax, ay), (bx, by)) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
        let (ex, ey) = (bx - ax, by - ay);
        let k = (((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        d = d.min((x - ax - ex * k).hypot(y - ay - ey * k));
        if (ay > y) != (by > y) && x < (by - y) / (by - ay) * (ax - bx) + bx { inside = !inside; }
    }
    if inside { -d } else { d }
}
