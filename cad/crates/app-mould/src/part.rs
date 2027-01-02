//! Where the halves meet: at one height outside of the part, and at one in each hole that goes through.
use crate::line::{Line, passes, rims, through};
use crate::outline::{Outline, around};
use crate::see::{Skin, View};
use crate::slide::{Slide, rounds};
use kern_math::{Vec2, Vec3};
use rayon::prelude::*;

/// Where the lower half ends: everywhere at a line, and inside of some outlines at heights of their own.
#[derive(Clone, Debug)]
pub struct Parting { pub line: Line, pub own: Vec<(Outline, f64)> }

/// Why halves can't meet somewhere.
#[derive(Clone, Debug)]
pub struct Clash { pub at: Vec3, /** In a hole, not around the part. */ pub hole: bool }

struct Openings<'a> { of: &'a [u32], n: usize }

/// For one height: which openings are closed by it.
fn closes(v: &View, s: &Skin, o: &Openings, slides: &[Slide], h: f64, off: f64) -> Vec<bool> {
    let slid = |p: Vec2| !slides.is_empty() && { let q = v.f.to_world(Vec3::new(p.x, p.y, h)); slides.iter().any(|s| s.holds(q)) };
    let air: Vec<bool> = (0..v.len()).map(|c| !v.on(c).iter().any(|s| s[0] < h && s[1] > h) && (v.on(c).is_empty() || !slid(v.mid(c)))).collect();
    let (g, n) = v.groups(&air);
    let mut bad = vec![0.0f64; n];
    let mut worst: Vec<(f64, Vec2)> = vec![];
    let slack = 2.0 * s.chord + 1e-3;
    for c in 0..v.len() {
        if !air[c] || v.on(c).is_empty() { continue; }
        let m = v.mid(c);
        // right beside a round side a place may lie between its triangles and itself
        if [(slack, 0.0), (-slack, 0.0), (0.0, slack), (0.0, -slack)].iter().all(|d| { let q = Vec2::new(m.x + d.0, m.y + d.1); let t = v.stands(q); !t.is_empty() && !t.iter().any(|s| s[0] < h && s[1] > h) }) { bad[g[c] as usize] += 1.0; }
    }
    for t in 0..s.tri.len() {
        let p = s.corners(t).map(|p| v.local(p));
        let (lo, hi) = (p.iter().map(|p| p.z).fold(f64::INFINITY, f64::min), p.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max));
        if lo >= h || hi <= h { continue; }
        let mut e = vec![];
        for k in 0..3 { let (a, b) = (p[k], p[(k + 1) % 3]); if (a.z > h) != (b.z > h) { e.push(a.lerp(b, (h - a.z) / (b.z - a.z))); } }
        let [a, b] = e[..] else { continue };
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let Some(n) = Vec2::new(n.x, n.y).normalized() else { continue };
        let m = a.lerp(b, 0.5);
        let q = Vec2::new(m.x + n.x * off, m.y + n.y * off);
        let Some(c) = v.cell(q) else { continue };
        if slid(q) { continue; }
        let on = if air[c] { Some(c) } else { v.beside(c).find(|d| air[*d] && (v.mid(*d) - q).dot(n) > 0.0) };
        if let Some(c) = on && !v.stands(q).is_empty() { bad[g[c] as usize] += a.dist(b) / v.px; if g[c] == g[0] { worst.push((a.dist(b), q)); worst.sort_by(|a, b| b.0.total_cmp(&a.0)); worst.truncate(3); } }
    }
    let mut good = vec![true; o.n];
    for c in 0..v.len() { if o.of[c] != u32::MAX && air[c] && bad[g[c] as usize] > 0.3 { good[o.of[c] as usize] = false; } }
    good
}

/// The way from a column: everything above a height can go up, everything below it can go down.
fn parts(v: &View, p: Vec2, h: f64) -> bool { let s = v.stands(p); match s[..] { [] => true, [[a, b]] => a < h + 1e-6 && b > h - 1e-6, _ => false } }

pub fn parting(v: &View, s: &Skin, slides: &[Slide], room: f64) -> Result<Parting, Clash> {
    let empty: Vec<bool> = (0..v.len()).map(|c| v.on(c).is_empty()).collect();
    let (of, n) = v.groups(&empty);
    let o = Openings { of: &of, n };
    let levels = s.levels(v.f.z());
    let eps = 1e-4;
    // a height counts if it closes an opening from right above it or from right below
    let fits = |off: f64| -> Vec<Vec<bool>> { levels.par_iter().map(|h| { let (a, b) = (closes(v, s, &o, slides, h + eps, off), closes(v, s, &o, slides, h - eps, off)); a.iter().zip(&b).map(|(a, b)| *a || *b).collect() }).collect() };
    let mut fit = fits(2.5e-4);
    let has = |f: &[Vec<bool>], g: usize| f.iter().any(|l| l[g]);
    if (0..n).any(|g| !has(&fit, g)) { let more = fits(2.0 * s.chord); for g in 0..n { if !has(&fit, g) { for (l, m) in fit.iter_mut().zip(&more) { l[g] = m[g]; } } } }
    // the outside is the opening that the first cell lies in
    let out = o.of[0] as usize;
    let mut up = vec![];
    let area: Vec<(f64, f64, u8)> = (0..s.tri.len()).into_par_iter().map(|t| {
        let [a, b, c] = s.corners(t);
        let x = (b - a).cross(c - a);
        let (m, size) = ((a + b + c) / 3.0, x.norm() / 2.0);
        let n = x.normalized().unwrap_or(Vec3::Z);
        let k = n.dot(v.f.z());
        let q = m + n * (2.0 * s.chord + 1e-3);
        let (u, d) = (k > -0.01 && v.free(q), k < 0.01 && v.clear(q));
        (v.local(m).z, size, match (u, d) { (true, true) => 2, (true, false) => 1, (false, true) => 0, _ => 3 })
    }).collect();
    for (i, h) in levels.iter().enumerate() {
        if !fit[i][out] { continue; }
        // what each half holds of the part: the more even, the better it comes off
        let (mut a, mut b) = (0.0, 0.0);
        for (z, size, k) in &area { match k { 1 => a += size, 0 => b += size, 2 => if *z > *h { a += size } else { b += size }, _ => {} } }
        let holes = (0..n).filter(|g| fit[i][*g]).count();
        up.push((i, holes, a.max(b) / (a + b).max(1e-9)));
    }
    let Some((i, _, _)) = up.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(((b.2 * 50.0).round()).total_cmp(&(a.2 * 50.0).round())).then(b.0.cmp(&a.0))) else {
        // not level: along one of the sides or askew, the path with the fewest corners
        let all = rims(v, s, &of, n, slides);
        let slack = 1e-3 + s.chord;
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let mut l: Vec<(usize, Parting)> = vec![];
        let mut last = Clash { at: middle(v, s, &of, out), hole: false };
        for along in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(r, r), Vec2::new(r, -r)] {
            let Some(line) = through(&all[out], &levels, along, &s.levels(v.f.x() * along.x + v.f.y() * along.y), v.px, slack) else { continue };
            match own(v, s, &of, n, &levels, &fit, &|g| g == out || passes(&line, &all[g], slack), &line, room) { Ok(o) => l.push((line.pts.len() + 4 * o.len(), Parting { line, own: o })), Err(c) => last = c }
        }
        return l.into_iter().min_by_key(|l| l.0).map(|l| l.1).ok_or(last);
    };
    let line = Line::level(levels[i]);
    let own = own(v, s, &of, n, &levels, &fit, &|g| fit[i][g], &line, room)?;
    Ok(Parting { line, own })
}

/// A place in the middle of an opening.
fn middle(v: &View, s: &Skin, of: &[u32], g: usize) -> Vec3 {
    let m = v.local((s.bounds.min + s.bounds.max) / 2.0);
    let far = |c: usize| v.mid(c).dist(Vec2::new(m.x, m.y));
    (0..v.len()).filter(|c| of[*c] == g as u32).min_by(|a, b| far(*a).total_cmp(&far(*b))).map_or(Vec3::ZERO, |c| { let p = v.mid(c); v.f.to_world(Vec3::new(p.x, p.y, m.z)) })
}

/// Heights of their own for the holes that the line does not pass through.
fn own(v: &View, s: &Skin, of: &[u32], n: usize, levels: &[f64], fit: &[Vec<bool>], good: &dyn Fn(usize) -> bool, line: &Line, room: f64) -> Result<Vec<(Outline, f64)>, Clash> {
    let round = rounds(s, &v.f);
    let mut own = vec![];
    for g in (0..n).filter(|g| !good(*g)) {
        let cells: Vec<usize> = (0..v.len()).filter(|c| of[*c] == g as u32).collect();
        let mut at: Vec<f64> = levels.iter().enumerate().filter(|(i, _)| fit[*i][g]).map(|l| *l.1).collect();
        // as close to the line around the part as it can be
        let high = cells.first().map_or(0.0, |c| line.at(v.mid(*c)));
        at.sort_by(|a, b| (a - high).abs().total_cmp(&(b - high).abs()));
        let mut found = None;
        'all: for h in &at { for r in [room, room / 2.0, room / 4.0, 1.5 * v.px, v.px] { for q in around(v, &cells, r, &round) {
            let (lo, hi) = q.bounds();
            let fine = (0..v.len()).all(|c| { let m = v.mid(c); m.x < lo.x || m.y < lo.y || m.x > hi.x || m.y > hi.y || !q.holds(m) || parts(v, m, *h) });
            if fine { found = Some((q, *h)); break 'all; }
        } } }
        match found { Some(f) => own.push(f), None => return Err(Clash { at: middle(v, s, of, g), hole: true }) }
    }
    Ok(own)
}
