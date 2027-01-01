//! Finds the outlines of what is dark in a picture.
use crate::fit::{circle, corners, fit};
use crate::shape::Shape;
use crate::{Drawing, Layer, Line, MOST};
use app_sketch::Point2;
use kern_math::Vec2;

/// A picture in greys: 0 is black, 255 white, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Grey { pub w: usize, pub h: usize, pub v: Vec<u8> }

/// What counts as the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dark {
    /// All that is darker than this, from 0 to 255. None finds the best border by itself.
    pub below: Option<u8>,
    /// The bright parts are meant instead.
    pub bright: bool,
    /// How closely the lines follow the picture, in its points. 1 is usual, more makes them calmer.
    pub calm: f64,
    /// Spots with fewer points than this are dirt.
    pub least: f64,
}
impl Default for Dark { fn default() -> Self { Self { below: None, bright: false, calm: 1.0, least: 12.0 } } }

impl Grey {
    /// The same in even light. A lamp or a window on one side makes the paper there brighter than the paper on the other side, and no one border
    /// between dark and bright fits both. How bright the paper is, is a smooth hill over the picture; where that explains it, it is taken out.
    pub fn even(self) -> Self {
        let (w, h) = (self.w, self.h);
        if w < 16 || h < 16 || self.v.len() != w * h { return self; }
        let place = |i: usize| (2.0 * (i % w) as f64 / (w - 1) as f64 - 1.0, 2.0 * (i / w) as f64 / (h - 1) as f64 - 1.0);
        let hill = |x: f64, y: f64| [1.0, x, y, x * x, x * y, y * y];
        // some 40,000 points are enough
        let step = ((w * h) as f64 / 40_000.0).sqrt().ceil().max(1.0) as usize;
        let some: Vec<(f64, f64, f64)> = (0..h).step_by(step).flat_map(|y| (0..w).step_by(step).map(move |x| y * w + x)).map(|i| { let (x, y) = place(i); (x, y, f64::from(self.v[i])) }).collect();
        let first = f64::from(self.border());
        let mut f = [first, 0.0, 0.0, 0.0, 0.0, 0.0];
        let at = |f: &[f64; 6], x: f64, y: f64| hill(x, y).iter().zip(f).map(|(a, b)| a * b).sum::<f64>();
        // what is nearly as bright as the paper beside it is paper too, and with that the hill is found anew
        let mut paper: Vec<&(f64, f64, f64)> = some.iter().filter(|q| q.2 >= first).collect();
        for _ in 0..12 {
            if paper.len() < some.len() / 20 { return self; }
            let Some(g) = hill_of(&paper) else { return self };
            let same = f.iter().zip(&g).all(|(a, b)| (a - b).abs() < 0.05);
            f = g;
            if same { break; }
            paper = some.iter().filter(|q| q.2 > 0.75 * at(&f, q.0, q.1)).collect();
        }
        let all: Vec<f64> = some.iter().map(|q| at(&f, q.0, q.1)).collect();
        let (low, high) = all.iter().fold((f64::INFINITY, 0.0f64), |s, v| (s.0.min(*v), s.1.max(*v)));
        // hardly a hill, or no light any more
        if low < 0.25 * high || low > 0.93 * high || high < 20.0 { return self; }
        // the hill has to explain most of how the paper differs
        let mean = paper.iter().map(|q| q.2).sum::<f64>() / paper.len() as f64;
        let (was, is) = paper.iter().fold((0.0, 0.0), |s, q| (s.0 + (q.2 - mean).powi(2), s.1 + (q.2 - at(&f, q.0, q.1)).powi(2)));
        if is > 0.4 * was { return self; }
        let v = self.v.iter().enumerate().map(|(i, v)| { let (x, y) = place(i); (f64::from(*v) * 235.0 / at(&f, x, y)).round().clamp(0.0, 255.0) as u8 }).collect();
        Self { w, h, v }
    }

    /// The border between dark and bright that divides them best, after Otsu.
    pub fn border(&self) -> u8 {
        let mut n = [0f64; 256];
        for v in &self.v { n[*v as usize] += 1.0; }
        let (all, sum) = (self.v.len() as f64, n.iter().enumerate().map(|(i, n)| i as f64 * n).sum::<f64>());
        let (mut below, mut part, mut best) = (0.0, 0.0, (0.0, 0usize, 0usize));
        for (i, k) in n.iter().enumerate() {
            below += k;
            part += i as f64 * k;
            if below == 0.0 || below == all { continue; }
            let d = part / below - (sum - part) / (all - below);
            let f = below * (all - below) * d * d;
            // where many are equally good the middle of them counts
            if f > best.0 * (1.0 + 1e-9) { best = (f, i, i); } else if f >= best.0 * (1.0 - 1e-9) { best.2 = i; }
        }
        let cut = (best.1 + best.2) as f64 / 2.0 + 0.5;
        // an edge runs where it is half as bright as what is usual on both sides of it, if that divides them as well
        let usual = |from: usize, to: usize| { let half = n[from..to].iter().sum::<f64>() / 2.0; let mut k = 0.0; (from..to).find(|i| { k += n[*i]; k >= half }).unwrap_or(from) as f64 };
        let at = (cut.round() as usize).clamp(1, 255);
        let mid = ((usual(0, at) + usual(at, 256)) / 2.0 + 0.5).round().clamp(1.0, 255.0);
        let moved: f64 = n[at.min(mid as usize)..at.max(mid as usize)].iter().sum();
        if moved < 0.02 * all { mid as u8 } else { at as u8 }
    }
}

/// The hill of the second degree that comes nearest to these heights.
fn hill_of(l: &[&(f64, f64, f64)]) -> Option<[f64; 6]> {
    let mut m = [[0.0f64; 7]; 6];
    for (x, y, v) in l { let h = [1.0, *x, *y, x * x, x * y, y * y]; for i in 0..6 { for j in 0..6 { m[i][j] += h[i] * h[j]; } m[i][6] += h[i] * v; } }
    for i in 0..6 {
        let k = (i..6).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, k);
        if m[i][i].abs() < 1e-6 * l.len() as f64 { return None; }
        let row = m[i];
        for (j, r) in m.iter_mut().enumerate() { if j != i { let t = r[i] / row[i]; for (a, b) in r.iter_mut().zip(row) { *a -= t * b; } } }
    }
    Some(std::array::from_fn(|i| m[i][6] / m[i][i]))
}

/// The outlines of a picture. One unit is one point of it, and its lower left corner is the origin.
pub fn outlines(g: &Grey, how: &Dark) -> Result<Drawing, String> {
    if g.w < 2 || g.h < 2 || g.v.len() != g.w * g.h { return Err("There is nothing in this picture".into()); }
    let border = f64::from(how.below.unwrap_or_else(|| g.border())) - 0.5;
    // positive inside; a frame of outside around it, so that every outline closes
    let (w, h) = (g.w + 2, g.h + 2);
    let mut f = vec![-1.0f64; w * h];
    for y in 0..g.h { for x in 0..g.w { let v = border - f64::from(g.v[y * g.w + x]); f[(y + 1) * w + x + 1] = if how.bright { -v } else { v }; } }
    // what touches the edge of the picture ends there, half a point outside the middle of its last point
    for y in 0..h { for x in 0..w { if x == 0 || y == 0 || x == w - 1 || y == h - 1 { let i = f[y.clamp(1, h - 2) * w + x.clamp(1, w - 2)]; f[y * w + x] = -i.abs(); } } }
    let rows = rings(&f, w, h);
    if rows.is_empty() { return Err("There is nothing dark on something bright in it. Move the border between them".into()); }
    let mut d = Drawing { layers: vec![Layer { name: "Outlines".into(), count: 0, shown: true }], ..Default::default() };
    let mut dirt = 0;
    for r in rows {
        let area: f64 = (0..r.len()).map(|i| r[i].cross(r[(i + 1) % r.len()])).sum::<f64>().abs() / 2.0;
        if area < how.least { dirt += 1; continue; }
        // the points of a border zigzag by a part of a point, more where the picture is hard black and white
        let p: Vec<Point2> = calmed(&r).iter().map(|p| Point2::new(p.x - 0.5, g.h as f64 + 0.5 - p.y)).collect();
        // a picture with soft edges says exactly where they are, one in hard black and white only to about half a point
        let calm = how.calm.max(0.1);
        let [near, far] = [0.2, 0.55].map(|t| { let q = unworn(&p, t * calm); let mut l = fit(&q, true, t * calm); sharp(&mut l, &q, calm); l });
        let l = if weight(&near) <= 1.34 * weight(&far) + 0.5 { near } else { far };
        for shape in l { d.lines.push(Line { shape, layer: 0, help: false, width: None }); }
        if d.lines.len() > MOST { return Err("There is too much in it. Try a simpler picture, or calmer lines".into()); }
    }
    if d.lines.is_empty() { return Err("There are only small spots in it".into()); }
    if dirt > 0 { d.notes.push(if dirt == 1 { "One small spot was left out.".into() } else { format!("{dirt} small spots were left out.") }); }
    d.layers[0].count = d.lines.len();
    Ok(d)
}

/// How much there is to say about these.
fn weight(l: &[Shape]) -> f64 { l.iter().map(|s| match s { Shape::Spline { poles, .. } => poles.len() as f64 * 0.7, Shape::Ellipse { .. } => 1.5, _ => 1.0 }).sum() }

/// The outline with sharp corners. In a picture they are worn off by about a point: where two sides are led on from a little before the corner they
/// meet where it was meant to be.
fn unworn(p: &[Point2], tol: f64) -> Vec<Point2> {
    let n = p.len();
    let cuts = corners(p, true, tol.max(0.55));
    if cuts.is_empty() { return p.to_vec(); }
    let mut out = vec![];
    for (k, &c) in cuts.iter().enumerate() {
        let next = if k + 1 < cuts.len() { cuts[k + 1] } else { cuts[0] + n };
        let q = |i: usize| p[i % n];
        // the points of a side, from a way before a corner to a little before it
        let lead = |from: usize, step: isize, room: usize| -> Option<(Point2, Vec2)> {
            let (mut l, mut i) = (vec![], from as isize);
            for _ in 0..room { i += step; let x = p[i.rem_euclid(n as isize) as usize]; let d = x.dist(p[from]); if d > 2.0 { l.push(x); } if d > 9.0 { break; } }
            if l.len() < 3 { return None; }
            let o = l.iter().fold(Vec2::ZERO, |s, q| s + *q) * (1.0 / l.len() as f64);
            let (xx, xy, yy) = l.iter().fold((0.0, 0.0, 0.0), |s, q| { let w = *q - o; (s.0 + w.x * w.x, s.1 + w.x * w.y, s.2 + w.y * w.y) });
            let t = (2.0 * xy).atan2(xx - yy) / 2.0;
            Some((o, Vec2::new(t.cos(), t.sin())))
        };
        let back = if k > 0 { c - cuts[k - 1] } else { c + n - cuts[cuts.len() - 1] };
        let to = match (lead(c, -1, back / 2), lead(c, 1, (next - c) / 2)) {
            (Some((o, d)), Some((x, e))) if d.cross(e).abs() > 0.25 => Some(o + d * ((x - o).cross(e) / d.cross(e))).filter(|t| t.dist(p[c]) < 3.0),
            _ => None,
        };
        out.push(to.unwrap_or(p[c]));
        let gone = |i: usize| q(i).dist(p[c]) <= 1.7 || q(i).dist(p[next % n]) <= 1.7;
        out.extend((c + 1..next).filter(|i| !gone(*i)).map(q));
    }
    out
}

/// The mean of each point with its neighbours, but corners stay: a point moves by a third of a point at most.
fn calmed(r: &[Point2]) -> Vec<Point2> {
    let n = r.len();
    if n < 8 { return r.to_vec(); }
    (0..n).map(|i| { let m = (r[(i + n - 1) % n] + r[i] * 2.0 + r[(i + 1) % n]) * 0.25; let d = m - r[i]; let l = d.norm(); if l > 0.34 { r[i] + d * (0.34 / l) } else { m } }).collect()
}

/// The closed lines on which a field on a grid is zero. What is more lies to the left of them as they run on the screen.
fn rings(f: &[f64], w: usize, h: usize) -> Vec<Vec<Point2>> {
    let v = |x: usize, y: usize| f[y * w + x];
    // where the line crosses the side to the right of a corner (0), or the one below it (1)
    let at = |x: usize, y: usize, down: bool| { let (a, b) = (v(x, y), if down { v(x, y + 1) } else { v(x + 1, y) }); let t = (a / (a - b)).clamp(0.02, 0.98); if down { Vec2::new(x as f64, y as f64 + t) } else { Vec2::new(x as f64 + t, y as f64) } };
    let side = |x: usize, y: usize, down: bool| 2 * (y * w + x) + usize::from(down);
    // for each side that is crossed, the one where the line goes on
    const NONE: u32 = u32::MAX;
    let mut next = vec![NONE; 2 * w * h];
    for y in 0..h - 1 { for x in 0..w - 1 {
        let c = [v(x, y), v(x + 1, y), v(x + 1, y + 1), v(x, y + 1)];
        let m = c.iter().enumerate().fold(0, |m, (i, c)| if *c > 0.0 { m | 1 << i } else { m });
        if m == 0 || m == 15 { continue; }
        let s = [side(x, y, false), side(x + 1, y, true), side(x, y + 1, false), side(x, y, true)];
        let mut go = |a: usize, b: usize| next[s[a]] = s[b] as u32;
        // a line leaves the cell through the side where, going round, the shape ends, and came in where it begins
        match m {
            5 | 10 => {
                let full = c.iter().sum::<f64>() > 0.0;
                match (m == 5, full) { (true, true) => { go(1, 0); go(3, 2); } (true, false) => { go(3, 0); go(1, 2); } (false, true) => { go(0, 3); go(2, 1); } (false, false) => { go(0, 1); go(2, 3); } }
            }
            _ => { let inside = |i: usize| m >> (i % 4) & 1 == 1; let (Some(a), Some(b)) = ((0..4).find(|i| !inside(*i) && inside(i + 1)), (0..4).find(|i| inside(*i) && !inside(i + 1))) else { continue }; go(a, b); }
        }
    } }
    let mut out = vec![];
    for s in 0..next.len() {
        if next[s] == NONE { continue; }
        let (mut r, mut i) = (vec![], s);
        while next[i] != NONE { let k = i / 2; r.push(at(k % w, k / w, i % 2 == 1)); i = std::mem::replace(&mut next[i], NONE) as usize; }
        if r.len() > 2 { out.push(r); }
    }
    out
}

/// The shapes round one outline, moved to where the border really runs: lines and arcs go through the middle of their points instead of from the
/// first to the last, and where two meet they are led on to a sharp corner.
fn sharp(l: &mut [Shape], p: &[Point2], calm: f64) {
    if l.len() < 2 { return; }
    let n = l.len();
    let tol = 1.2 * calm.max(1.0);
    // the corners in the order in which they are run through
    let ends: Vec<[Point2; 2]> = l.iter().filter_map(Shape::ends).collect();
    if ends.len() != n { return; }
    let near = |a: Point2, b: Point2| a.dist(b) < 1e-6;
    let mut at: Vec<Point2> = vec![];
    for i in 0..n { let (e, f) = (ends[i], ends[(i + 1) % n]); if n == 2 { at = vec![e[0], e[1]]; break; } at.push(if near(e[0], f[0]) || near(e[0], f[1]) { e[1] } else { e[0] }); }
    // what each really is, from the points along it but not those at its ends, where corners are worn off
    #[derive(Clone, Copy)]
    enum Real { Line { o: Point2, d: Vec2 }, Round { m: Point2 }, Other }
    let real: Vec<Real> = l.iter().zip(&at).enumerate().map(|(i, (s, a))| {
        let b = at[(i + 1) % n];
        match s {
            Shape::Line { .. } => {
                let (d, long) = (b - *a, a.dist(b));
                let q: Vec<Point2> = p.iter().copied().filter(|q| { let w = *q - *a; let t = w.dot(d) / (long * long); t > 0.12 && t < 0.88 && w.dot(d) > 1.5 * long && (b - *q).dot(d) > 1.5 * long && (w.cross(d) / long).abs() < tol }).collect();
                if q.len() < 3 { return Real::Line { o: *a, d }; }
                let o = q.iter().fold(Vec2::ZERO, |s, q| s + *q) * (1.0 / q.len() as f64);
                let (xx, xy, yy) = q.iter().fold((0.0, 0.0, 0.0), |s, q| { let w = *q - o; (s.0 + w.x * w.x, s.1 + w.x * w.y, s.2 + w.y * w.y) });
                let t = (2.0 * xy).atan2(xx - yy) / 2.0;
                let mut e = Vec2::new(t.cos(), t.sin());
                if e.dot(d) < 0.0 { e = e * -1.0; }
                // all but level or upright is exactly that
                if (e.y * long).abs() < 0.5 && e.y.abs() < 0.02 { e = Vec2::new(e.x.signum(), 0.0); } else if (e.x * long).abs() < 0.5 && e.x.abs() < 0.02 { e = Vec2::new(0.0, e.y.signum()); }
                Real::Line { o, d: e }
            }
            Shape::Arc { c, r, .. } => {
                let m = match s.piece() { Some(g) => g.at(0.5).0, None => return Real::Other };
                let (a, half) = (m - *c, { let g = ends[i]; ((g[0] - *c).dot(m - *c) / (r * r)).clamp(-1.0, 1.0).acos() });
                // the mean of how far from the centre the points of its middle part are
                let q: Vec<f64> = p.iter().filter(|q| { let w = **q - *c; (w.norm() - r).abs() < tol && (w.cross(a).atan2(w.dot(a))).abs() < 0.3 * half }).map(|q| q.dist(*c)).collect();
                Real::Round { m: if q.is_empty() { m } else { *c + a * (q.iter().sum::<f64>() / q.len() as f64 / a.norm()) } }
            }
            _ => Real::Other,
        }
    }).collect();
    let mut real = real;
    // an arc that runs smoothly into the lines beside it does so exactly
    let mut foot: Vec<Option<Point2>> = vec![None; n];
    for i in 0..n {
        let Shape::Arc { c, r, .. } = l[i] else { continue };
        let Real::Round { m } = real[i] else { continue };
        let (h, j) = ((i + n - 1) % n, (i + 1) % n);
        let r = (r + m.dist(c)) / 2.0;
        // the line moved to the side where the centre is
        let side = |k: usize| if let Real::Line { o, d } = real[k] { let e = d * (1.0 / d.norm()); let s = e.cross(c - o); ((s.abs() - r).abs() < tol.max(0.03 * r)).then(|| (o, e, s.signum())) } else { None };
        if n < 3 { continue; }
        let drop = |c: Point2, (o, e, _): (Point2, Vec2, f64)| o + e * (c - o).dot(e);
        let (c, r) = match (side(h), side(j)) {
            (Some(x), Some(y)) => {
                let k = x.1.cross(y.1);
                if k.abs() > 0.05 { let (p, q) = (x.0 + x.1.perp() * (r * x.2), y.0 + y.1.perp() * (r * y.2)); let z = p + x.1 * ((q - p).cross(y.1) / k); if z.dist(c) > 3.0 * tol { continue; } (foot[i], foot[j]) = (Some(drop(z, x)), Some(drop(z, y))); (z, r) }
                // half a circle between two lines side by side
                else { let r = (y.0 - x.0).cross(x.1).abs() / 2.0; let z = drop(c, x) + x.1.perp() * (r * x.2); (foot[i], foot[j]) = (Some(drop(z, x)), Some(drop(z, y))); (z, r) }
            }
            (Some(x), None) => { let r = (c - x.0).cross(x.1).abs(); foot[i] = Some(drop(c, x)); (c, r) }
            (None, Some(y)) => { let r = (c - y.0).cross(y.1).abs(); foot[j] = Some(drop(c, y)); (c, r) }
            _ => continue,
        };
        let w = m - c;
        real[i] = Real::Round { m: c + w * (r / w.norm().max(1e-12)) };
    }
    let onto = |o: Point2, d: Vec2, p: Point2| o + d * ((p - o).dot(d) / d.norm2());
    let new: Vec<Point2> = (0..n).map(|i| {
        let was = at[i];
        if let Some(f) = foot[i] && f.dist(was) < 0.3 * p.iter().map(|q| q.dist(was)).fold(0.0, f64::max) { return f; }
        let to = match (real[(i + n - 1) % n], real[i]) {
            (Real::Line { o, d }, Real::Line { o: q, d: e }) => { let k = d.cross(e); if k.abs() < 0.05 * d.norm() * e.norm() { onto(o, d, was) } else { o + d * ((q - o).cross(e) / k) } }
            (Real::Line { o, d }, _) | (_, Real::Line { o, d }) => { let q = onto(o, d, was); if q.dist(was) < tol { q } else { was } },
            _ => was,
        };
        if to.dist(was) < 4.0 * tol { to } else { was }
    }).collect();
    for i in 0..n {
        let (a, b) = (new[i], new[(i + 1) % n]);
        match (&mut l[i], real[i]) {
            (Shape::Line { a: x, b: y }, _) => (*x, *y) = (a, b),
            (s @ Shape::Arc { .. }, Real::Round { m }) => if let Some((c, r)) = circle(a, m, b) { *s = if (m - a).cross(b - m) > 0.0 { Shape::Arc { c, r, a, b } } else { Shape::Arc { c, r, a: b, b: a } }; }
            (Shape::Spline { poles, .. }, _) => { let k = poles.len() - 1; let flip = poles[0].dist(at[i]) > 1e-6; (poles[0], poles[k]) = if flip { (b, a) } else { (a, b) }; }
            _ => {}
        }
    }
}
