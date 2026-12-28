//! Shapes to masks: how much of every pixel an outline covers. Letters are filled outlines, icons are strokes.

/// Cover of each pixel, 0 to 255, row by row from the top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mask { pub w: usize, pub h: usize, pub px: Vec<u8> }

/// Adds up signed areas along the edges, so one pass over the rows gives the exact cover.
pub struct Filler { w: usize, h: usize, sum: Vec<f32>, start: [f32; 2], last: [f32; 2] }

impl Filler {
    pub fn new(w: usize, h: usize) -> Self { Self { w, h, sum: vec![0.0; (w + 3) * h], start: [0.0; 2], last: [0.0; 2] } }

    pub fn move_to(&mut self, x: f32, y: f32) { self.close(); self.start = [x, y]; self.last = [x, y]; }
    pub fn line_to(&mut self, x: f32, y: f32) { self.edge(self.last, [x, y]); self.last = [x, y]; }
    pub fn close(&mut self) { if self.last != self.start { self.edge(self.last, self.start); self.last = self.start; } }
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let [ax, ay] = self.last;
        let bend = ((ax - 2.0 * cx + x).powi(2) + (ay - 2.0 * cy + y).powi(2)).sqrt();
        let n = (bend * 2.5).sqrt().ceil().clamp(1.0, 32.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            self.line_to(u * u * ax + 2.0 * u * t * cx + t * t * x, u * u * ay + 2.0 * u * t * cy + t * t * y);
        }
    }
    pub fn cubic_to(&mut self, bx: f32, by: f32, cx: f32, cy: f32, x: f32, y: f32) {
        let [ax, ay] = self.last;
        let bend = (ax - 2.0 * bx + cx).hypot(ay - 2.0 * by + cy).max((bx - 2.0 * cx + x).hypot(by - 2.0 * cy + y));
        let n = (bend * 6.0).sqrt().ceil().clamp(1.0, 48.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.line_to(a * ax + b * bx + c * cx + d * x, a * ay + b * by + c * cy + d * y);
        }
    }

    fn edge(&mut self, a: [f32; 2], b: [f32; 2]) {
        if a[1] == b[1] || !(a[0] + a[1] + b[0] + b[1]).is_finite() { return; }
        let (dir, a, b) = if a[1] < b[1] { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        let wide = self.w as f32;
        let mut x = a[0] - a[1].min(0.0) * slope;
        for y in (a[1].max(0.0) as usize)..self.h.min(b[1].ceil().max(0.0) as usize) {
            let dy = ((y + 1) as f32).min(b[1]) - (y as f32).max(a[1]);
            let next = x + slope * dy;
            // outside the mask an edge still counts for everything to its right
            let (p, q) = (x.min(next).clamp(0.0, wide), x.max(next).clamp(0.0, wide));
            let row = &mut self.sum[y * (self.w + 3)..(y + 1) * (self.w + 3)];
            let (d, i, n) = (dy * dir, p as usize, q.ceil() as usize);
            if n <= i + 1 {
                let part = 0.5 * (p + q) - i as f32;
                row[i] += d * (1.0 - part);
                row[i + 1] += d * part;
            } else {
                // the trapezoid under the edge, column by column
                let s = 1.0 / (q - p);
                let mut before = 0.0;
                for (k, cell) in row[i..=n].iter_mut().enumerate() {
                    let r = (i + k + 1) as f32;
                    let area = |v: f32| if v <= p { 0.0 } else if v >= q { v - 0.5 * (p + q) } else { 0.5 * s * (v - p) * (v - p) };
                    let full = area(r) - area(r - 1.0);
                    *cell += d * (full - before);
                    before = full;
                }
            }
            x = next;
        }
    }

    pub fn mask(mut self) -> Mask {
        self.close();
        let mut px = Vec::with_capacity(self.w * self.h);
        for row in self.sum.chunks_exact(self.w + 3) {
            let mut sum = 0.0;
            px.extend(row[..self.w].iter().map(|v| { sum += v; (sum.abs().min(1.0) * 255.0 + 0.5) as u8 }));
        }
        Mask { w: self.w, h: self.h, px }
    }
}

/// A stroke with round ends and corners: every pixel measures how far it is from the line.
pub fn stroke(w: usize, h: usize, lines: &[Vec<[f32; 2]>], width: f32) -> Mask {
    let r = width / 2.0;
    let mut near = vec![f32::MAX; w * h];
    let mut seg = |a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let (x0, x1) = ((a[0].min(b[0]) - r - 1.0).floor().max(0.0) as usize, ((a[0].max(b[0]) + r + 1.0).ceil().max(0.0) as usize).min(w));
        let (y0, y1) = ((a[1].min(b[1]) - r - 1.0).floor().max(0.0) as usize, ((a[1].max(b[1]) + r + 1.0).ceil().max(0.0) as usize).min(h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let t = if l2 > 0.0 { ((px * dx + py * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let d = (px - dx * t).hypot(py - dy * t);
                let n = &mut near[y * w + x];
                *n = n.min(d);
            }
        }
    };
    for l in lines { if l.len() == 1 { seg(l[0], l[0]); } for p in l.windows(2) { seg(p[0], p[1]); } }
    // strokes thinner than a pixel stay as light as they are
    let most = width.min(1.0);
    Mask { w, h, px: near.iter().map(|d| ((r + 0.5 - d).clamp(0.0, most) * 255.0 + 0.5) as u8).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(m: &Mask) -> f32 { m.px.iter().map(|v| *v as f32 / 255.0).sum() }

    #[test]
    fn a_box_covers_its_area() {
        let mut f = Filler::new(12, 12);
        f.move_to(1.5, 2.25);
        for p in [[8.75, 2.25], [8.75, 9.5], [1.5, 9.5]] { f.line_to(p[0], p[1]); }
        let m = f.mask();
        assert!((sum(&m) - 7.25 * 7.25).abs() < 0.2, "{}", sum(&m));
        assert_eq!(m.px[5 * 12 + 5], 255);
        assert_eq!(m.px[0], 0);
    }

    #[test]
    fn a_disc_covers_its_area_wherever_it_lies() {
        for (cx, cy) in [(10.0, 10.0), (9.3, 10.7), (10.49, 9.51)] {
            let mut f = Filler::new(20, 20);
            for i in 0..=90 { let a = i as f32 / 90.0 * std::f32::consts::TAU; let p = [cx + 7.0 * a.cos(), cy + 7.0 * a.sin()]; if i == 0 { f.move_to(p[0], p[1]) } else { f.line_to(p[0], p[1]) } }
            assert!((sum(&f.mask()) - 153.8).abs() < 0.8);
        }
    }

    #[test]
    fn what_lies_outside_does_no_harm() {
        let mut f = Filler::new(6, 6);
        f.move_to(-20.0, -20.0);
        for p in [[30.0, -20.0], [30.0, 30.0], [-20.0, 30.0]] { f.line_to(p[0], p[1]); }
        assert!(f.mask().px.iter().all(|v| *v == 255));
        let mut f = Filler::new(6, 6);
        f.move_to(f32::NAN, 0.0);
        f.line_to(3.0, 3.0);
        f.mask();
    }

    #[test]
    fn strokes_have_round_ends_and_their_width() {
        let m = stroke(24, 24, &[vec![[6.0, 12.0], [18.0, 12.0]]], 2.0);
        assert!((sum(&m) - (24.0 + std::f32::consts::PI)).abs() < 0.8, "{}", sum(&m));
        assert_eq!(m.px[12 * 24 + 12], 255);
    }
}
