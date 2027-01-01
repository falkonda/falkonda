//! The simulated block at any moment, to be looked at: where the tool is, what is left, and its skin. What is finished is left out of the
//! skin, as the part itself shows there, sharper than any grid.
use crate::block::{Block, GONE};
use crate::cutter::P3;
use crate::gcode::File;
use crate::plan::Plan;
use crate::sim::{Report, Way};
use crate::tools::Tool;
use crate::way::{Go, times, trace};
use app_print::Watch;
use rayon::prelude::*;
use std::sync::Arc;

/// One step on the machine: which, and from when to when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene { pub side: usize, /** Its number among the steps of that side. */ pub op: usize, pub tool: usize, pub ways: (usize, usize), pub from: f64, pub to: f64 }
pub struct Film {
    pub ways: Vec<Way>, /** When each is over, in seconds from the start. */ pub ends: Vec<f64>, pub scenes: Vec<Scene>, pub tools: Vec<Tool>,
    snaps: Vec<(usize, Arc<Block>)>, goals: Vec<Arc<Vec<f32>>>, tol: f32,
    /// The height that was the top of the block before anything was cut, for each side.
    raw: Vec<f32>, lows: Vec<f32>,
}
/// Where it is at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now { pub side: usize, pub scene: usize, /** So many are done, and this part of the next one. */ pub way: usize, pub part: f64, pub at: P3, pub tool: usize }

/// The block as it was last looked at. The next look goes on from there if it can.
#[derive(Clone)]
pub struct Roll { way: usize, scene: usize, pub block: Block }

/// Corners for a renderer: place, direction, and whether it was cut (1) or is as it came (0).
#[derive(Default)]
pub struct Skin { pub v: Vec<([f32; 3], [f32; 3], u32)>, pub tri: Vec<[u32; 3]> }

impl Film {
    /// `cells` = how fine the block is.
    pub fn new(p: &Plan, files: &[File], tools: &[Tool], r: &Report, cells: usize, watch: &Watch) -> Option<Self> {
        let m = &p.job.machine;
        let mut f = Self { ways: vec![], ends: vec![], scenes: vec![], tools: tools.to_vec(), snaps: vec![], goals: vec![], tol: 0.06 + p.job.ridge as f32 * 1.5, raw: vec![], lows: vec![] };
        let mut t = 0.0;
        let mut b: Option<Block> = None;
        for (si, s) in p.sides.iter().enumerate() {
            let mut now = match b.take() { None => Block::new(s.lo, s.hi, 0.1, cells), Some(b) => b.over(s.part.size[1], s.part.size[2]) };
            f.raw.push(s.hi[2] as f32);
            f.lows.push(s.lo[2] as f32);
            f.goals.push(Arc::new(goal(p, si, &now)));
            let ways = r.ways.get(si).map_or(&[][..], |w| w);
            let first = f.ways.len();
            // where each step begins in the text
            let mark = |w: &Way| files.get(w.file).and_then(|q| (!q.steps.is_empty()).then(|| q.steps.iter().rposition(|k| k.0 <= w.line).unwrap_or(0))).map(|k| (w.file, k));
            let mut i = 0;
            while i < ways.len() {
                let k = mark(&ways[i]);
                let j = ways[i..].iter().position(|w| mark(w) != k).map_or(ways.len(), |n| i + n);
                let op = k.and_then(|(f, k)| s.ops.iter().position(|o| o.id == files[f].steps[k].1));
                let l: Vec<_> = ways[i..j].iter().map(|w| w.m).collect();
                let from = f.scenes.last().map(|q: &Scene| q.tool);
                if from.is_some_and(|q| q != ways[i].tool) { t += m.change; }
                let begin = t;
                for d in times(ways[i].from, &l, m.rapid, m.accel) { t += d; f.ends.push(t); }
                // what comes after the last step is only the way home
                if let Some(op) = op { f.scenes.push(Scene { side: si, op, tool: ways[i].tool, ways: (first + i, first + j), from: begin, to: t }); } else if let Some(q) = f.scenes.last_mut().filter(|q| q.side == si) { (q.ways.1, q.to) = (first + j, t); } else { f.scenes.push(Scene { side: si, op: 0, tool: ways[i].tool, ways: (first + i, first + j), from: begin, to: t }); }
                i = j;
            }
            f.ways.extend_from_slice(ways);
            // as it stands here and there, so that no moment is far from one
            let every = (ways.len() / 48).max(200);
            for (i, w) in ways.iter().enumerate() {
                if i % every == 0 { if watch.stopped() { return None; } f.snaps.push((first + i, Arc::new(now.clone()))); }
                if let Some(t) = tools.get(w.tool) { cut(&mut now, t, w, 1.0); }
            }
            if ways.is_empty() { f.snaps.push((first, Arc::new(now.clone()))); }
            b = Some(now);
        }
        Some(f)
    }
    pub fn secs(&self) -> f64 { self.ends.last().copied().unwrap_or(0.0) }
    /// Which side a way belongs to.
    fn side_of(&self, scene: usize) -> usize { self.scenes.get(scene).map_or(0, |s| s.side) }
    pub fn at(&self, t: f64) -> Option<Now> {
        let last = self.ways.len().checked_sub(1)?;
        let way = self.ends.partition_point(|e| *e <= t).min(last);
        let scene = self.scenes.iter().rposition(|s| s.ways.0 <= way).unwrap_or(0);
        let begin = self.begins(way);
        let part = if t >= self.ends[last] { 1.0 } else { ((t - begin) / (self.ends[way] - begin).max(1e-9)).clamp(0.0, 1.0) };
        let w = &self.ways[way];
        Some(Now { side: self.side_of(scene), scene, way, part, at: *along(w, part).last().unwrap_or(&w.m.to), tool: w.tool })
    }
    /// When a way begins. After a change of the tool that is later than the end of the one before.
    pub fn begins(&self, way: usize) -> f64 { match self.scenes.iter().find(|s| s.ways.0 == way) { Some(s) => s.from, None => way.checked_sub(1).map_or(0.0, |i| self.ends[i]) } }
    /// When the line of a file is done, and the line that is being run at a way.
    pub fn when(&self, file: usize, line: usize) -> Option<f64> { let i = self.ways.iter().position(|w| w.file == file && w.line >= line)?; Some(if self.ways[i].line == line { self.ends[i] } else { self.begins(i) }) }
    /// The block at a moment.
    pub fn roll(&self, r: &mut Option<Roll>, n: &Now) {
        let k = self.snaps.partition_point(|s| s.0 <= n.way).max(1) - 1;
        let Some(snap) = self.snaps.get(k) else { return };
        if r.as_ref().is_none_or(|r| r.way > n.way || r.way < snap.0 || self.side_of(r.scene) != n.side) { *r = Some(Roll { way: snap.0, scene: n.scene, block: (*snap.1).clone() }); }
        let Some(r) = r else { return };
        for i in r.way..n.way { let w = &self.ways[i]; cut(&mut r.block, &self.tools[w.tool], w, 1.0); }
        (r.way, r.scene) = (n.way, n.scene);
        let w = &self.ways[n.way];
        if n.part > 0.0 { cut(&mut r.block, &self.tools[w.tool], w, n.part); }
    }
    /// What is still too much, as a skin with upright steps where it is steep.
    pub fn skin(&self, r: &Roll) -> Skin { let i = self.side_of(r.scene); skin(&r.block, &self.goals[i], self.tol, self.raw[i], self.lows[i]) }
    /// The ways of one step as lines, those through the air apart.
    pub fn lines(&self, scene: usize, most: usize) -> [Vec<Vec<P3>>; 2] {
        let mut o = [vec![], vec![]];
        let Some(s) = self.scenes.get(scene) else { return o };
        let mut n = 0;
        let mut last = None;
        for w in &self.ways[s.ways.0..s.ways.1] {
            let k = usize::from(w.m.go == Go::Rapid || w.m.go == Go::Line && w.from[2] > self.raw[s.side].into() && w.m.to[2] > self.raw[s.side].into());
            if n > most { break; }
            // from far above the machine nobody needs to see it come
            let from = [w.from[0], w.from[1], w.from[2].min(f64::from(self.raw[s.side]) + 5.0)];
            if last != Some(k) { o[k].push(vec![from]); }
            if let Some(l) = o[k].last_mut() { let p = trace(w.from, &w.m, 0.02); n += p.len(); l.extend(p); }
            last = Some(k);
        }
        o
    }
}

/// The places along a way up to a part of it.
fn along(w: &Way, part: f64) -> Vec<P3> {
    let p = trace(w.from, &w.m, 0.02);
    if part >= 1.0 { return p; }
    let far = |a: P3, b: P3| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
    let mut a = w.from;
    let mut left = p.iter().map(|q| { let d = far(a, *q); a = *q; d }).sum::<f64>() * part;
    let mut o = vec![];
    a = w.from;
    for q in p { let d = far(a, q); if d >= left { let t = if d > 0.0 { left / d } else { 0.0 }; o.push([0, 1, 2].map(|k| a[k] + (q[k] - a[k]) * t)); return o; } left -= d; o.push(q); a = q; }
    o
}
fn cut(b: &mut Block, t: &Tool, w: &Way, part: f64) {
    if w.m.go == Go::Rapid && w.from[2] > 0.0 && w.m.to[2] >= w.from[2] { return; }
    let c = t.cutter();
    let mut a = w.from;
    for q in along(w, part) { b.cut(&c, a, q); a = q; }
}
/// So high the finished part may be at each square, with everything right beside it.
fn goal(p: &Plan, si: usize, b: &Block) -> Vec<f32> {
    let s = &p.sides[si];
    let n = b.nx;
    let ends: Vec<f32> = (0..(n + 1) * (b.ny + 1)).into_par_iter().map(|i| s.part.top(b.x0 + (i % (n + 1)) as f64 * b.c, b.y0 + (i / (n + 1)) as f64 * b.c) as f32).collect();
    let mids: Vec<f32> = (0..n * b.ny).into_par_iter().map(|i| { let q = b.mid(i); s.part.top(q[0], q[1]) as f32 }).collect();
    (0..mids.len()).into_par_iter().map(|i| {
        let (x, y) = (i % n, i / n);
        [ends[y * (n + 1) + x], ends[y * (n + 1) + x + 1], ends[(y + 1) * (n + 1) + x], ends[(y + 1) * (n + 1) + x + 1]].into_iter().fold(mids[i], f32::max)
    }).collect()
}

fn skin(b: &Block, goal: &[f32], tol: f32, raw: f32, floor: f32) -> Skin {
    let (n, m) = (b.nx, b.ny);
    let c = b.c as f32;
    let (x0, y0) = (b.x0 as f32, b.y0 as f32);
    // so much higher or lower than its neighbour, and it is a wall
    let lim = (c * 0.8).max(0.05);
    let there = |i: usize| b.top[i] > GONE;
    let shows = |i: usize| there(i) && !(goal[i] > -1e8 && b.top[i] <= goal[i] + tol);
    let rows: Vec<Skin> = (0..m).into_par_iter().map(|j| {
        let mut o = Skin::default();
        let get = |i: i64, j: i64| if i < 0 || j < 0 || i >= n as i64 || j >= m as i64 { None } else { Some(j as usize * n + i as usize) };
        // the height of a corner, as this square sees it
        let corner = |i: usize, di: i64, dj: i64| -> f32 {
            let h = b.top[i];
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            let (mut s, mut k) = (h, 1.0);
            for (a, q) in [(di, 0), (0, dj), (di, dj)] { if let Some(q) = get(x + a, y + q) && shows(q) && (b.top[q] - h).abs() < lim { s += b.top[q]; k += 1.0; } }
            s / k
        };
        let quad = |o: &mut Skin, p: [[f32; 3]; 4], d: [[f32; 3]; 4], f: u32| { let k = o.v.len() as u32; for i in 0..4 { o.v.push((p[i], d[i], f)); } o.tri.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]); };
        let mut i = 0;
        while i < n {
            let a = j * n + i;
            if !shows(a) { i += 1; continue; }
            let h = b.top[a];
            let f = u32::from(h < raw - 0.001);
            let four = |a: usize| [corner(a, -1, -1), corner(a, 1, -1), corner(a, 1, 1), corner(a, -1, 1)];
            let q = four(a);
            let level = q.iter().all(|v| (v - h).abs() < 1e-5);
            let mut e = i + 1;
            // level ones in a row are one
            if level { while e < n && shows(j * n + e) && b.top[j * n + e] == h && four(j * n + e).iter().all(|v| (v - h).abs() < 1e-5) { e += 1; } }
            let (xa, xb, ya, yb) = (x0 + i as f32 * c, x0 + e as f32 * c, y0 + j as f32 * c, y0 + (j + 1) as f32 * c);
            let d = if level { [[0.0, 0.0, 1.0]; 4] } else {
                let (sx, sy) = ((q[1] + q[2] - q[0] - q[3]) / 2.0 / c, (q[3] + q[2] - q[0] - q[1]) / 2.0 / c);
                let l = (1.0 + sx * sx + sy * sy).sqrt();
                [[-sx / l, -sy / l, 1.0 / l]; 4]
            };
            quad(&mut o, [[xa, ya, q[0]], [xb, ya, q[1]], [xb, yb, q[2]], [xa, yb, q[3]]], d, f);
            i = e;
        }
        // upright pieces between this row and its neighbours, at the right and behind, and at the border all around
        for i in 0..=n { for back in [false, true] {
            if back && i == n { continue; }
            let (x, y) = (i as i64, j as i64);
            // the square at the left or behind, and this one
            let (p, q) = if back { (get(x, y), get(x, y + 1)) } else { (get(x - 1, y), get(x, y)) };
            wall(b, &shows, (p, q), back, (x0 + i as f32 * c, y0 + if back { (j + 1) as f32 } else { j as f32 } * c, c), (lim, floor), &mut o, &quad);
            if back && j == 0 { wall(b, &shows, (None, get(x, 0)), true, (x0 + i as f32 * c, y0, c), (lim, floor), &mut o, &quad); }
        } }
        o
    }).collect();
    let mut o = Skin::default();
    for r in rows { let k = o.v.len() as u32; o.v.extend(r.v); o.tri.extend(r.tri.into_iter().map(|t| t.map(|i| i + k))); }
    o
}
#[allow(clippy::too_many_arguments)]
fn wall(b: &Block, shows: &dyn Fn(usize) -> bool, (p, q): (Option<usize>, Option<usize>), back: bool, (x, y, c): (f32, f32, f32), (lim, floor): (f32, f32), o: &mut Skin, quad: &dyn Fn(&mut Skin, [[f32; 3]; 4], [[f32; 3]; 4], u32)) {
    let h = |i: Option<usize>| i.map_or(GONE, |i| b.top[i]);
    let (a, z) = (h(p), h(q));
    // which one is higher, and which way is out
    let (hi, lo, out) = if a > z { (p, q, 1.0) } else { (q, p, -1.0) };
    let Some(hi) = hi.filter(|i| b.top[*i] > GONE) else { return };
    let under = b.low[hi].max(floor);
    let mut top = b.top[hi];
    let base = lo.map_or(under, |i| b.top[i]).max(under);
    if !shows(hi) { if base >= 0.0 { return; } top = top.min(0.0); } else if lo.is_some_and(shows) && top - base < lim { return; }
    if top - base < 1e-4 { return; }
    // round walls shine as if they were round: the way out is where it is lower all around
    let (i, j) = ((hi % b.nx) as i64, (hi / b.nx) as i64);
    let half = (top + base) / 2.0;
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    for v in -3..=3i64 { for u in -3..=3i64 { let (e, f) = (i + u, j + v); let low = e < 0 || f < 0 || e >= b.nx as i64 || f >= b.ny as i64 || b.top[f as usize * b.nx + e as usize] < half; if low { dx += u as f32; dy += v as f32; } } }
    let l = dx.hypot(dy);
    let mut d = if l > 1.0 { [dx / l, dy / l, 0.0] } else { [0.0; 3] };
    let n = if back { [0.0, out, 0.0] } else { [out, 0.0, 0.0] };
    if d[0] * n[0] + d[1] * n[1] < 0.05 { d = n; }
    let (u, v) = if back { ([x, y], [x + c, y]) } else { ([x, y], [x, y + c]) };
    let (u, v) = if (out > 0.0) == back { (v, u) } else { (u, v) };
    quad(o, [[u[0], u[1], base], [v[0], v[1], base], [v[0], v[1], top], [u[0], u[1], top]], [d; 4], 1);
}
