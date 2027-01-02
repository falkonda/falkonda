//! Pulls the pieces apart and looks whether anything touches on the way, and whether nothing is lost or there twice.
use crate::pull::frame;
use crate::see::{Skin, View};
use rayon::prelude::*;
use kern_math::{Frame, Vec2, Vec3};

/// Where something stands in the way of a piece that moves, and how wide that is, mm.
#[derive(Clone, Copy, Debug)]
pub struct Hit { pub at: Vec3, pub wide: f64 }

/// Moves `a` along `d`, as far as it goes, past `b`, which stays. Looks at all places that are `px` apart, and there at the whole way at once.
pub fn moves(a: &Skin, d: Vec3, b: &[&Skin], px: f64) -> Option<Hit> {
    let f = frame(a, d);
    let f = Frame::new(f.origin(), f.z(), f.x()).unwrap_or(f);
    let va = View::new(a, f, px, 1);
    let mut worst: Option<Hit> = None;
    for b in b {
        let slack = 2.0 * (a.chord + b.chord) + 1e-3;
        let vb = View::new(b, f, px, 1);
        // whatever of b begins beyond a place of a gets hit, even if b stood a little to one side: what only looks like it on a steep wall is gone then
        let over = |low: f64, p: Vec2| vb.stands(p).iter().find(|s| s[1] > low + slack).map(|s| s[0].max(low));
        const ROUND: [(f64, f64); 8] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)];
        let deep = |low: f64, p: Vec2, r: f64| ROUND.iter().all(|d| over(low, Vec2::new(p.x + d.0 * r, p.y + d.1 * r)).is_some());
        // the grid, and close beside every wall: what is thinner than the grid is wide hides there
        let mut all: Vec<Vec2> = (0..va.len()).filter(|c| !va.on(*c).is_empty()).map(|c| va.mid(c)).collect();
        let grid = all.len();
        for s in [a, *b] { for t in &s.tri {
            let q = t.map(|i| f.to_local(s.at[i as usize]));
            let n = (q[1] - q[0]).cross(q[2] - q[0]);
            let n2 = Vec2::new(n.x, n.y);
            let (l, up) = (n2.norm(), n.z.abs());
            if l < 1e-9 || up > 0.2 * l { continue; }
            let (m, e) = ((q[0] + q[1] + q[2]) / 3.0, n2 * (1.5 * slack / l));
            for p in [Vec2::new(m.x + e.x, m.y + e.y), Vec2::new(m.x - e.x, m.y - e.y)] { if !va.stands(p).is_empty() { all.push(p); } }
        } }
        // many lie above each other
        let key = |p: &Vec2| ((p.x / slack).round() as i64, (p.y / slack).round() as i64);
        let mut near: Vec<Vec2> = all.split_off(grid);
        near.sort_by_key(key);
        near.dedup_by_key(|p| key(p));
        all.extend(near);
        let hit = all.par_iter().filter_map(|p| {
            let low = va.stands(*p).first()?[0];
            let z = over(low, *p)?;
            // how deep it is in there
            let mut r = slack;
            while r < 64.0 * px && deep(low, *p, r) { r *= 1.5; }
            (r > slack).then(|| Hit { at: f.to_world(Vec3::new(p.x, p.y, z)), wide: r })
        }).max_by(|a, b| a.wide.total_cmp(&b.wide));
        if let Some(h) = hit && worst.is_none_or(|w| h.wide > w.wide) { worst = Some(h); }
    }
    worst
}
