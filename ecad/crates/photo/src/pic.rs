//! Pictures, and what one does with all their points.

use image::{DynamicImage, ImageDecoder, ImageReader};
use rayon::prelude::*;
use std::io::Cursor;

/// Colours from 0 to 1, as a screen gets them.
#[derive(Clone, Default)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}

/// One number for each point.
#[derive(Clone, Default)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

#[derive(Clone, Default)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub v: Vec<bool>,
}

/// More points than this say nothing more about a board.
const MOST: u64 = 120_000_000;

impl Pic {
    pub fn new(w: usize, h: usize) -> Pic {
        Pic { w, h, px: vec![[0.0; 3]; w * h] }
    }

    /// Reads PNG, JPEG, WebP, BMP or GIF, turned as the camera was held.
    pub fn read(data: &[u8]) -> Result<Pic, String> {
        let words = |e: &dyn std::fmt::Display| format!("the picture can't be read: {e}");
        let mut decoder = ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|e| words(&e))?.into_decoder().map_err(|e| words(&e))?;
        let (w, h) = decoder.dimensions();
        if u64::from(w) * u64::from(h) > MOST {
            return Err(format!("the picture is too large: {w} x {h} points, at most 120 million can be read"));
        }
        if w < 200 || h < 200 {
            return Err(format!("the picture is too small: {w} x {h} points say nothing about tracks"));
        }
        let turn = decoder.orientation().map_err(|e| words(&e))?;
        let mut all = DynamicImage::from_decoder(decoder).map_err(|e| words(&e))?;
        all.apply_orientation(turn);
        let all = all.into_rgb8();
        let (w, h) = (all.width() as usize, all.height() as usize);
        let px = all.as_raw().par_chunks_exact(3).map(|c| [0, 1, 2].map(|i| f32::from(c[i]) / 255.0)).collect();
        Ok(Pic { w, h, px })
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.px.par_iter().flat_map_iter(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
    }

    pub fn png(&self) -> Vec<u8> {
        self.written(image::ImageFormat::Png)
    }

    pub fn written(&self, format: image::ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let all = image::RgbImage::from_raw(self.w as u32, self.h as u32, self.bytes()).expect("the size fits");
        // Writing into memory only fails for sizes that a format can't hold.
        let _ = all.write_to(&mut out, format);
        out.into_inner()
    }

    pub fn jpeg(&self, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(
            &self.bytes(),
            self.w as u32,
            self.h as u32,
            image::ExtendedColorType::Rgb8,
        );
        out
    }

    /// Between points, or nothing outside.
    pub fn at(&self, x: f64, y: f64) -> Option<[f32; 3]> {
        let (x, y) = (x - 0.5, y - 0.5);
        if x < 0.0 || y < 0.0 || x >= (self.w - 1) as f64 || y >= (self.h - 1) as f64 {
            return None;
        }
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let p = |i: usize, j: usize| self.px[j * self.w + i];
        let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
        Some([0, 1, 2].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy))
    }

    /// Smaller by a whole number, each point the middle of those that it stands for.
    pub fn smaller(&self, by: usize) -> Pic {
        if by <= 1 {
            return self.clone();
        }
        let (w, h) = (self.w / by, self.h / by);
        let mut out = Pic::new(w, h);
        out.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, p) in row.iter_mut().enumerate() {
                let mut sum = [0.0f32; 3];
                for j in y * by..(y + 1) * by {
                    for c in &self.px[j * self.w + x * by..j * self.w + (x + 1) * by] {
                        (0..3).for_each(|k| sum[k] += c[k]);
                    }
                }
                *p = sum.map(|v| v / (by * by) as f32);
            }
        });
        out
    }

    pub fn channel(&self, f: impl Fn([f32; 3]) -> f32 + Sync) -> Gray {
        Gray { w: self.w, h: self.h, v: self.px.par_iter().map(|p| f(*p)).collect() }
    }

    pub fn light(&self) -> Gray {
        self.channel(|[r, g, b]| 0.299 * r + 0.587 * g + 0.114 * b)
    }

    pub fn blurred(&self, sigma: f64) -> Pic {
        let all = [0, 1, 2].map(|k| self.channel(|p| p[k]).blurred(sigma));
        Pic { w: self.w, h: self.h, px: (0..self.px.len()).into_par_iter().map(|i| [all[0].v[i], all[1].v[i], all[2].v[i]]).collect() }
    }

    /// As one sees it from the other side.
    pub fn mirrored(mut self) -> Pic {
        let w = self.w;
        self.px.par_chunks_mut(w).for_each(|r| r.reverse());
        self
    }
}

/// The sizes of three boxes that together are nearly a bell curve.
fn boxes(sigma: f64) -> [usize; 3] {
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut low = ideal.floor() as usize;
    if low.is_multiple_of(2) {
        low = low.saturating_sub(1);
    }
    let l = low as f64;
    let m = ((12.0 * sigma * sigma - 3.0 * l * l - 12.0 * l - 9.0) / (-4.0 * l - 4.0)).round();
    [0, 1, 2].map(|i| if f64::from(i) < m { low } else { low + 2 })
}

fn smear(v: &mut [f32], w: usize, size: usize) {
    let r = size / 2;
    v.par_chunks_mut(w).for_each_init(Vec::new, |old: &mut Vec<f32>, row| {
        old.clear();
        old.extend_from_slice(row);
        let last = w - 1;
        let get = |i: isize| f64::from(old[i.clamp(0, last as isize) as usize]);
        let mut sum: f64 = (-(r as isize)..=r as isize).map(get).sum();
        for (x, p) in row.iter_mut().enumerate() {
            *p = (sum / size as f64) as f32;
            sum += get((x + r + 1) as isize) - get(x as isize - r as isize);
        }
    });
}

fn turned<T: Copy + Send + Sync>(v: &[T], w: usize, h: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h);
    out.resize(w * h, v[0]);
    // In tiles, as reading straight down a large picture is slow.
    const TILE: usize = 32;
    out.par_chunks_mut(h * TILE).enumerate().for_each(|(n, out)| {
        let from = n * TILE;
        let wide = TILE.min(w - from);
        for top in (0..h).step_by(TILE) {
            for y in top..(top + TILE).min(h) {
                for x in 0..wide {
                    out[x * h + y] = v[y * w + from + x];
                }
            }
        }
    });
    out
}

impl Gray {
    pub fn new(w: usize, h: usize, value: f32) -> Gray {
        Gray { w, h, v: vec![value; w * h] }
    }

    pub fn blurred(&self, sigma: f64) -> Gray {
        if sigma < 0.3 {
            return self.clone();
        }
        if sigma > 12.0 && self.w > 64 && self.h > 64 {
            // So soft that a smaller picture holds all of it.
            let by = (sigma / 5.0) as usize;
            return self.smaller(by).blurred(sigma / by as f64).larger(by, self.w, self.h);
        }
        let mut v = self.v.clone();
        let sizes = boxes(sigma);
        sizes.iter().for_each(|s| smear(&mut v, self.w, *s));
        let mut v = turned(&v, self.w, self.h);
        sizes.iter().for_each(|s| smear(&mut v, self.h, *s));
        Gray { w: self.w, h: self.h, v: turned(&v, self.h, self.w) }
    }

    /// The middle of each square of points.
    fn smaller(&self, by: usize) -> Gray {
        let (w, h) = (self.w.div_ceil(by), self.h.div_ceil(by));
        let mut v = vec![0.0f32; w * h];
        v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, p) in row.iter_mut().enumerate() {
                let (mut sum, mut n) = (0.0, 0.0f32);
                for y in y * by..((y + 1) * by).min(self.h) {
                    for v in &self.v[y * self.w + x * by..y * self.w + ((x + 1) * by).min(self.w)] {
                        sum += v;
                        n += 1.0;
                    }
                }
                *p = sum / n;
            }
        });
        Gray { w, h, v }
    }

    /// Back to the size it had, straight between the points.
    fn larger(&self, by: usize, w: usize, h: usize) -> Gray {
        let place = |x: usize, most: usize| {
            let p = ((x as f32 + 0.5) / by as f32 - 0.5).clamp(0.0, most as f32 - 1.0);
            let i = (p as usize).min(most.saturating_sub(2));
            (i, p - i as f32)
        };
        let columns: Vec<(usize, f32)> = (0..w).map(|x| place(x, self.w)).collect();
        let mut v = vec![0.0f32; w * h];
        v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let (j, t) = place(y, self.h);
            let (a, b) = (&self.v[j * self.w..], &self.v[(j + 1).min(self.h - 1) * self.w..]);
            for (p, (i, s)) in row.iter_mut().zip(&columns) {
                let k = (i + 1).min(self.w - 1);
                let (up, down) = (a[*i] * (1.0 - s) + a[k] * s, b[*i] * (1.0 - s) + b[k] * s);
                *p = up * (1.0 - t) + down * t;
            }
        });
        Gray { w, h, v }
    }

    /// Blurred with only the points that count, and how many of them were near.
    pub fn blurred_where(&self, weight: &Gray, sigma: f64) -> (Gray, Gray) {
        let v = self.v.par_iter().zip(&weight.v).map(|(a, b)| a * b).collect();
        let sum = Gray { w: self.w, h: self.h, v }.blurred(sigma);
        let near = weight.blurred(sigma);
        let v = sum.v.par_iter().zip(&near.v).map(|(s, n)| if *n > 1e-4 { s / n } else { 0.0 }).collect();
        (Gray { w: self.w, h: self.h, v }, near)
    }

    /// The largest value within a square around each point.
    pub fn most(&self, r: usize) -> Gray {
        let (w, h) = (self.w, self.h);
        let mut flat = vec![0.0f32; w * h];
        flat.par_chunks_mut(w).zip(self.v.par_chunks(w)).for_each(|(out, row)| {
            for (x, o) in out.iter_mut().enumerate() {
                *o = row[x.saturating_sub(r)..(x + r + 1).min(w)].iter().copied().fold(f32::MIN, f32::max);
            }
        });
        let mut v = vec![f32::MIN; w * h];
        v.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
            for k in y.saturating_sub(r)..(y + r + 1).min(h) {
                out.iter_mut().zip(&flat[k * w..(k + 1) * w]).for_each(|(o, f)| *o = o.max(*f));
            }
        });
        Gray { w, h, v }
    }

    pub fn over(&self, limit: f32) -> Mask {
        Mask { w: self.w, h: self.h, v: self.v.par_iter().map(|v| *v > limit).collect() }
    }

    pub fn at(&self, x: isize, y: isize) -> f32 {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.v[y * self.w + x]
    }

    /// The value that this share of all points is below of.
    pub fn share(&self, share: f64) -> f32 {
        let step = (self.v.len() / 200_000).max(1);
        let mut some: Vec<f32> = self.v.iter().step_by(step).copied().filter(|v| v.is_finite()).collect();
        if some.is_empty() {
            return 0.0;
        }
        let i = ((some.len() - 1) as f64 * share.clamp(0.0, 1.0)) as usize;
        *some.select_nth_unstable_by(i, f32::total_cmp).1
    }
}


/// The points of a mask that hang together.
#[derive(Clone, Default)]
pub struct Spot {
    pub size: usize,
    /// The first and last column and row.
    pub x: (usize, usize),
    pub y: (usize, usize),
    pub middle: (f64, f64),
}

impl Spot {
    pub fn wide(&self) -> usize {
        self.x.1 + 1 - self.x.0
    }

    pub fn high(&self) -> usize {
        self.y.1 + 1 - self.y.0
    }
}

/// Number of the spot that each point belongs to, from 1 on, and the spots.
pub struct Spots {
    pub w: usize,
    pub of: Vec<u32>,
    pub all: Vec<Spot>,
}

impl Mask {
    pub fn new(w: usize, h: usize) -> Mask {
        Mask { w, h, v: vec![false; w * h] }
    }

    pub fn is(&self, x: isize, y: isize) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h && self.v[y as usize * self.w + x as usize]
    }

    pub fn count(&self) -> usize {
        self.v.par_iter().filter(|v| **v).count()
    }

    pub fn not(&self) -> Mask {
        Mask { w: self.w, h: self.h, v: self.v.par_iter().map(|v| !v).collect() }
    }

    pub fn with(&self, other: &Mask, f: impl Fn(bool, bool) -> bool + Sync) -> Mask {
        Mask { w: self.w, h: self.h, v: self.v.par_iter().zip(&other.v).map(|(a, b)| f(*a, *b)).collect() }
    }

    pub fn gray(&self) -> Gray {
        Gray { w: self.w, h: self.h, v: self.v.par_iter().map(|v| f32::from(u8::from(*v))).collect() }
    }

    /// How far each point is from the nearest one that is not in the mask, in points.
    pub fn depth(&self) -> Gray {
        let far = (self.w + self.h) as f32;
        let (w, h) = (self.w, self.h);
        // Straight down each column first, then along each row (Felzenszwalb and Huttenlocher).
        let columns: Vec<f32> = (0..w)
            .into_par_iter()
            .flat_map_iter(|x| {
                let mut d = vec![0.0f32; h];
                let mut run = far;
                for (y, d) in d.iter_mut().enumerate() {
                    run = if self.v[y * w + x] { run + 1.0 } else { 0.0 };
                    *d = run;
                }
                run = far;
                for y in (0..h).rev() {
                    run = if self.v[y * w + x] { run + 1.0 } else { 0.0 };
                    d[y] = d[y].min(run);
                }
                d
            })
            .collect();
        let rows = turned(&columns, h, w);
        let mut out = vec![0.0f32; w * h];
        out.par_chunks_mut(w).zip(rows.par_chunks(w)).for_each(|(out, row)| {
            let f = |x: usize| f64::from(row[x]) * f64::from(row[x]);
            let mut at = vec![0usize; w];
            let mut from = vec![0.0f64; w + 1];
            let mut k = 0;
            from[0] = f64::NEG_INFINITY;
            from[1] = f64::INFINITY;
            let meet = |a: usize, b: usize| ((f(b) + (b * b) as f64) - (f(a) + (a * a) as f64)) / (2.0 * (b as f64 - a as f64));
            for q in 1..w {
                let mut s = meet(at[k], q);
                while s <= from[k] {
                    k -= 1;
                    s = meet(at[k], q);
                }
                k += 1;
                at[k] = q;
                from[k] = s;
                from[k + 1] = f64::INFINITY;
            }
            k = 0;
            for (q, o) in out.iter_mut().enumerate() {
                while from[k + 1] < q as f64 {
                    k += 1;
                }
                let d = q as f64 - at[k] as f64;
                *o = (d * d + f(at[k])).sqrt() as f32;
            }
        });
        Gray { w, h, v: out }
    }

    pub fn grown(&self, by: f64) -> Mask {
        if by <= 0.0 {
            return self.clone();
        }
        let d = self.not().depth();
        Mask { w: self.w, h: self.h, v: d.v.par_iter().map(|d| f64::from(*d) <= by).collect() }
    }

    pub fn shrunk(&self, by: f64) -> Mask {
        if by <= 0.0 {
            return self.clone();
        }
        let d = self.depth();
        Mask { w: self.w, h: self.h, v: d.v.par_iter().map(|d| f64::from(*d) > by).collect() }
    }

    /// Without what is thinner than twice this.
    pub fn opened(&self, by: f64) -> Mask {
        self.shrunk(by).grown(by)
    }

    pub fn closed(&self, by: f64) -> Mask {
        self.grown(by).shrunk(by)
    }

    pub fn spots(&self, with_corners: bool) -> Spots {
        let (w, h) = (self.w, self.h);
        let mut of = vec![0u32; w * h];
        let mut all = Vec::new();
        let mut stack = Vec::new();
        for start in 0..w * h {
            if !self.v[start] || of[start] != 0 {
                continue;
            }
            let n = all.len() as u32 + 1;
            let mut s = Spot { size: 0, x: (w, 0), y: (h, 0), middle: (0.0, 0.0) };
            of[start] = n;
            stack.push(start);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % w, i / w);
                s.size += 1;
                s.x = (s.x.0.min(x), s.x.1.max(x));
                s.y = (s.y.0.min(y), s.y.1.max(y));
                s.middle.0 += x as f64 + 0.5;
                s.middle.1 += y as f64 + 0.5;
                for (dx, dy) in AROUND.iter().take(if with_corners { 8 } else { 4 }) {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if self.is(nx, ny) {
                        let j = ny as usize * w + nx as usize;
                        if of[j] == 0 {
                            of[j] = n;
                            stack.push(j);
                        }
                    }
                }
            }
            s.middle = (s.middle.0 / s.size as f64, s.middle.1 / s.size as f64);
            all.push(s);
        }
        Spots { w, of, all }
    }

    /// Without spots that are smaller, and without holes that are.
    pub fn cleaned(&self, least: usize) -> Mask {
        let drop = |m: &Mask, corners: bool| {
            let s = m.spots(corners);
            Mask { w: m.w, h: m.h, v: s.of.par_iter().map(|n| *n != 0 && s.all[*n as usize - 1].size >= least).collect() }
        };
        drop(&drop(self, true).not(), false).not()
    }
}

/// The four beside a point, then the four at its corners.
pub const AROUND: [(isize, isize); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_is_the_distance() {
        let mut m = Mask::new(21, 15);
        m.v.iter_mut().for_each(|v| *v = true);
        m.v[7 * 21 + 10] = false;
        let d = m.depth();
        for y in 0..15 {
            for x in 0..21 {
                let want = ((x as f32 - 10.0).powi(2) + (y as f32 - 7.0).powi(2)).sqrt();
                assert!((d.v[y * 21 + x] - want).abs() < 1e-3, "{x} {y}");
            }
        }
    }

    #[test]
    fn spots_are_told_apart() {
        let mut m = Mask::new(6, 3);
        for i in [0, 1, 4, 5, 8] {
            m.v[i] = true;
        }
        assert_eq!(m.spots(false).all.len(), 3);
        assert_eq!(m.spots(true).all.len(), 2);
        assert_eq!(m.cleaned(2).count(), 5);
    }

    #[test]
    fn a_blur_keeps_the_sum() {
        let mut g = Gray::new(61, 61, 0.0);
        g.v[30 * 61 + 30] = 1.0;
        let b = g.blurred(3.0);
        assert!((b.v.iter().sum::<f32>() - 1.0).abs() < 1e-3);
        let spread: f32 = (0..61).map(|x| (0..61).map(|y| b.v[y * 61 + x]).sum::<f32>() * (x as f32 - 30.0).powi(2)).sum();
        assert!((spread.sqrt() - 3.0).abs() < 0.3, "{spread}");
    }
}
