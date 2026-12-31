//! The finished text, run on a block that isn't there. Finds what would break a tool, the part or the machine, and compares what is left with the part.
use crate::block::{Block, GONE};
use crate::cutter::Cutter;
use crate::form::{Part, inside};
use crate::gcode::{File, out};
use crate::plan::{Hold, Plan};
use crate::read::{Wrong, read};
use crate::tools::{Kind, Tool};
use crate::way::{Go, Move, trace};
use app_print::Watch;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    /** Into the finished part. */ Gouge, /** As a rapid through material. */ Rapid, /** The holder touches the block or the part. */ Holder,
    /** Deeper than its edges are long. */ Flute, /** Into the jaws. */ Jaws, /** More at once than a full slot of the depth that was planned. */ Heavy, /** More than the spindle can do. */ Power,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found { pub fault: Fault, pub side: usize, pub file: usize, pub line: usize, pub tool: usize, /** On the machine, from the corner of the part. */ pub at: [f64; 3], /** mm, or how many times too much. */ pub much: f64, pub times: usize }
/// Material that should not be there any more, or that is missing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot { pub side: usize, pub at: [f64; 3], pub high: f64, pub mm3: f64, /** In a corner that is rounder than the drawing. */ pub corner: bool }
/// What was run.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub found: Vec<Found>, pub left: Vec<Spot>, pub lack: Vec<Spot>,
    /// The part without faults and spots: how much of its surface was compared, and how far 99 % of it are off at most, mm.
    pub off: f64, pub seen: usize,
    /// kW at most, for each tool.
    pub power: Vec<f64>,
    /// From where to where the tool goes on each side, from the zero point.
    pub span: Vec<[[f64; 3]; 2]>,
    /// What is left after each side.
    pub after: Vec<Block>, pub wrong: Option<(usize, Wrong)>,
    /// Every way of the tool with its place in the text.
    pub ways: Vec<Vec<Way>>, pub fastest: f64,
    /// Where the spindle or the tool is too weak for this feed: side, way, and how many times.
    pub heavy: Vec<(usize, usize, f64)>,
    /// Where it came down fast onto something: the side, the way, and how thick that is.
    pub rush: Vec<(usize, usize, f64)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way { pub from: [f64; 3], pub m: Move, pub tool: usize, pub file: usize, pub line: usize }

/// How far a cut may go into the part without being a fault, mm.
pub const TOL: f64 = 0.02;
fn slim(c: &Cutter, by: f64) -> Cutter { Cutter { r: (c.r - by).max(0.01), round: if c.round > 0.0 { (c.round - by).max(0.01) } else { 0.0 }, cone: c.cone.map(|(t, k)| ((t - by).max(0.0), k)) } }
/// How far into the part a tool is at a place, mm.
fn into(p: &Part, c: &Cutter, q: [f64; 3]) -> f64 {
    let hit = |by: f64| p.drop(&slim(c, by), q[0], q[1]).0 > q[2] + by;
    if !hit(TOL) { return 0.0; }
    let mut last = TOL;
    for b in [0.03, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0] { if !hit(b) || b >= c.r { return last.max(b * 0.75); } last = b; }
    last
}

struct Coarse { n: usize, nx: usize, z: Vec<f32> }
impl Coarse {
    const K: usize = 24;
    fn new(b: &Block) -> Self { let (nx, ny) = (b.nx.div_ceil(Self::K), b.ny.div_ceil(Self::K)); let mut z = vec![GONE; nx * ny]; for j in 0..b.ny { for i in 0..b.nx { let q = &mut z[j / Self::K * nx + i / Self::K]; *q = q.max(b.top[j * b.nx + i]); } } Self { n: ny, nx, z } }
    fn highest(&self, b: &Block, a: [f64; 3], q: [f64; 3], r: f64) -> f64 {
        let k = b.c * Self::K as f64;
        let f = |v: f64, o: f64, n: usize| ((v - o) / k).floor().clamp(0.0, n as f64 - 1.0) as usize;
        let mut z = GONE;
        for j in f(a[1].min(q[1]) - r, b.y0, self.n)..=f(a[1].max(q[1]) + r, b.y0, self.n) { for i in f(a[0].min(q[0]) - r, b.x0, self.nx)..=f(a[0].max(q[0]) + r, b.x0, self.nx) { z = z.max(self.z[j * self.nx + i]); } }
        f64::from(z)
    }
}

/// Runs all files, one after another. `None` if it was stopped.
pub fn simulate(p: &Plan, files: &[File], tools: &[Tool], watch: &Watch) -> Option<Report> {
    let mut o = Report { power: vec![0.0; tools.len()], ..Default::default() };
    let m = &p.job.machine;
    let mut block: Option<Block> = None;
    for (si, s) in p.sides.iter().enumerate() {
        let mut b = match block.take() { None => Block::new(s.lo, s.hi, 0.05, 450_000), Some(b) => b.over(s.part.size[1], s.part.size[2]) };
        let mut span = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        let mut ways: Vec<Way> = vec![];
        for (fi, f) in files.iter().enumerate().filter(|f| f.1.side == si) {
            let did = match read(&f.text, p.control(), f.tools.first().map_or(1, |t| t + 1)) { Ok(d) => d, Err(e) => { if o.wrong.is_none() { o.wrong = Some((fi, e)); } continue; } };
            let mut at = [0.0, 0.0, s.hi[2] + 50.0];
            let mut first = true;
            for d in did {
                let mut mv = d.m;
                for k in 0..3 { mv.to[k] += s.zero[k]; span[0][k] = span[0][k].min(d.m.to[k]); span[1][k] = span[1][k].max(d.m.to[k]); }
                if let Go::Arc { mid, .. } = &mut mv.go { mid[0] += s.zero[0]; mid[1] += s.zero[1]; }
                if first { at = [mv.to[0], mv.to[1], s.hi[2] + 50.0]; first = false; }
                o.fastest = o.fastest.max(mv.feed);
                ways.push(Way { from: at, m: mv, tool: d.tool.saturating_sub(1), file: fi, line: d.line });
                at = mv.to;
            }
        }
        if watch.stopped() { return None; }
        // into the part: exact, for every way by itself
        let hits: Vec<(usize, f64, [f64; 3])> = ways.par_iter().enumerate().filter(|(_, w)| w.m.go != Go::Rapid || w.m.to[2] < s.part.size[2]).filter_map(|(i, w)| {
            if watch.stopped() { return None; }
            let c = tools.get(w.tool)?.cutter();
            let mut a = w.from;
            let mut worst = (0.0, a);
            for q in trace(w.from, &w.m, 0.004) {
                let d = (0..3).map(|k| (q[k] - a[k]).powi(2)).sum::<f64>().sqrt();
                let n = (d / (0.08 * c.r).sqrt().clamp(0.1, 0.8)).ceil().clamp(1.0, 4000.0) as usize;
                for k in 1..=n { let t = k as f64 / n as f64; let e = [0, 1, 2].map(|k| a[k] + (q[k] - a[k]) * t); if e[2] >= s.part.size[2] - TOL { continue; } let v = into(&s.part, &c, e); if v > worst.0 { worst = (v, e); } }
                a = q;
            }
            (worst.0 > 0.0).then_some((i, worst.0, worst.1))
        }).collect();
        let mut add = |fault, i: usize, at: [f64; 3], much: f64| { let w: &Way = &ways[i]; match o.found.iter_mut().find(|f| f.fault == fault && f.side == si && f.tool == w.tool) { Some(f) => { f.times += 1; if much > f.much { (f.much, f.at, f.line, f.file) = (much, at, w.line, w.file); } } None => o.found.push(Found { fault, side: si, file: w.file, line: w.line, tool: w.tool, at, much, times: 1 }) } };
        for (i, much, at) in hits { add(Fault::Gouge, i, at, much); }
        // one after another through the block, each strip of it by itself
        let hr = m.holder[0] / 2.0;
        let share = std::sync::atomic::AtomicUsize::new(0);
        let strips = b.strips(rayon::current_num_threads() * 3);
        let all = strips.len() * ways.len().max(1) * p.sides.len();
        struct Met1 { gone: Vec<(u32, f32)>, bad: Vec<(Fault, usize, [f64; 3], f64)> }
        let done: Vec<(Block, Met1)> = strips.into_par_iter().map(|mut b| {
            let mut n = Met1 { gone: vec![], bad: vec![] };
            let mut coarse = Coarse::new(&b);
            let mut had = usize::MAX;
            let (y0, y1) = (b.y0, b.y0 + b.ny as f64 * b.c);
            for (i, w) in ways.iter().enumerate() {
                if i % 1024 == 0 { if watch.stopped() { return (b, n); } let k = share.fetch_add(1024, std::sync::atomic::Ordering::Relaxed); watch.at((si as f64 / p.sides.len() as f64 + k as f64 / all as f64).min(1.0)); }
                let Some(t) = tools.get(w.tool) else { continue };
                let c = t.cutter();
                let reach = out(s, t);
                // an arc is never further away than its middle and radius
                let far = match w.m.go { Go::Arc { mid, .. } => { let r = (w.from[0] - mid[0]).hypot(w.from[1] - mid[1]); (mid[1] - r, mid[1] + r) } _ => (w.from[1].min(w.m.to[1]), w.from[1].max(w.m.to[1])) };
                if far.1 + hr.max(c.r) < y0 || far.0 - hr.max(c.r) > y1 { continue; }
                if w.tool != had { had = w.tool; coarse = Coarse::new(&b); }
                let mut a = w.from;
                let mut gone = 0.0;
                for q in trace(w.from, &w.m, 0.01) {
                    let low = a[2].min(q[2]);
                    // many machines go one axis after another: whatever lies between counts
                    if w.m.go == Go::Rapid && (q[0] - a[0]).hypot(q[1] - a[1]) > 1e-9 && s.hi[2] > low + 1e-6 { let h = Coarse::new(&b).highest(&b, a, q, c.r); if h > low + 0.01 { n.bad.push((Fault::Rapid, i, q, h - low)); } }
                    if low + reach < s.hi[2] && coarse.highest(&b, a, q, hr) > low + reach { let h = b.highest_along([a[0], a[1]], [q[0], q[1]], hr); if h > low + reach { n.bad.push((Fault::Holder, i, q, h - low - reach)); } }
                    let met = b.cut(&c, a, q);
                    if w.m.go == Go::Rapid && met.deep > 0.01 { n.bad.push((Fault::Rapid, i, q, met.deep)); }
                    if met.deep > t.flute + 0.05 { n.bad.push((Fault::Flute, i, q, met.deep - t.flute)); }
                    gone += met.gone;
                    a = q;
                }
                if gone > 0.0 { n.gone.push((i as u32, gone as f32)); }
            }
            (b, n)
        }).collect();
        if watch.stopped() { return None; }
        let mut gone = vec![0.0f64; ways.len()];
        let mut parts = vec![];
        for (b, n) in done { for (i, g) in n.gone { gone[i as usize] += f64::from(g); } for (f, i, at, much) in n.bad { if f == Fault::Rapid { o.rush.push((si, i, much)); } add(f, i, at, much); } parts.push(b); }
        b = Block::joined(parts)?;
        let mut recent: std::collections::VecDeque<(f64, f64, f64)> = Default::default();
        let (mut sum, mut way, mut with) = (0.0, 0.0, usize::MAX);
        for (i, w) in ways.iter().enumerate() {
            let Some(t) = tools.get(w.tool) else { continue };
            let c = t.cutter();
            let low = w.from[2].min(w.m.to[2]);
            for j in &s.jaws {
                if low >= j.1[2] { continue; }
                let r = if low + out(s, t) < j.1[2] { hr } else { c.r };
                for q in trace(w.from, &w.m, 0.1) { let (x, y) = ([w.from[0].min(q[0]) - r, w.from[0].max(q[0]) + r], [w.from[1].min(q[1]) - r, w.from[1].max(q[1]) + r]); if x[0] < j.1[0] && x[1] > j.0[0] && y[0] < j.1[1] && y[1] > j.0[1] { add(Fault::Jaws, i, q, j.1[2] - low); break; } }
            }
            let long = { let mut a = w.from; let mut l = 0.0; for q in trace(w.from, &w.m, 0.05) { l += (0..3).map(|k| (q[k] - a[k]).powi(2)).sum::<f64>().sqrt(); a = q; } l };
            // over at least a width of the tool, as a short way sideways says nothing by itself
            if w.m.go == Go::Rapid || w.tool != with { recent.clear(); (sum, way) = (0.0, 0.0); with = w.tool; if w.m.go == Go::Rapid { continue; } }
            recent.push_back((gone[i], long, (w.from[2] - w.m.to[2]).max(0.0)));
            sum += gone[i];
            way += long;
            while recent.len() > 1 && recent.front().is_some_and(|f| way - f.1 >= t.d) { if let Some(f) = recent.pop_front() { sum -= f.0; way -= f.1; } }
            // straight down is something else
            if t.kind != Kind::Drill && (w.m.to[2] - w.from[2]).abs() < long * 0.7 {
                let part = sum.max(0.0) / way.max(t.d);
                // the way down to the next depth takes a disc of it, slowly
                let sunk = |deep: f64| std::f64::consts::PI * t.d * t.d / 4.0 * recent.iter().map(|f| f.2).sum::<f64>().min(deep) / way.max(t.d);
                let kw = part * w.m.feed * p.job.stuff.force / 60e6 / 0.8;
                if let Some(v) = o.power.get_mut(w.tool) { *v = v.max(kw); }
                if t.kind == Kind::Flat && let Some(r) = p.sides.iter().flat_map(|s| &s.ops).find(|o| o.tool == *t).map(|o| o.run) { /* half as fast it bears twice as much */ let k = (part - sunk(r.deep)) / (r.deep * t.d) * (w.m.feed / r.feed).min(1.0); if k > 1.35 { add(Fault::Heavy, i, w.m.to, k); o.heavy.push((si, i, k / 1.2)); } }
                if kw > m.power * 1.1 { add(Fault::Power, i, w.m.to, kw / m.power); o.heavy.push((si, i, kw / m.power)); }
            }
        }
        compare(p, si, &b, &mut o);
        o.span.push(span);
        o.ways.push(ways);
        o.after.push(b.clone());
        block = Some(b);
    }
    o.found.sort_by_key(|f| f.fault as usize);
    Some(o)
}

/// What is left on this side against the part.
fn compare(p: &Plan, si: usize, b: &Block, o: &mut Report) {
    let s = &p.sides[si];
    let last = si + 1 == p.sides.len();
    let n = b.nx;
    // heights of the part on a grid twice as fine, so that a square knows what is in it
    let ends: Vec<f32> = (0..(n + 1) * (b.ny + 1)).into_par_iter().map(|i| s.part.top(b.x0 + (i % (n + 1)) as f64 * b.c, b.y0 + (i / (n + 1)) as f64 * b.c) as f32).collect();
    let mids: Vec<f32> = (0..n * b.ny).into_par_iter().map(|i| { let q = b.mid(i); s.part.top(q[0], q[1]) as f32 }).collect();
    let sheet = p.hold == Hold::Board;
    // the least and the most of all around it
    let range = |i: usize| -> (f32, f32) {
        let (x, y) = ((i % n) as i64, (i / n) as i64);
        let mut r = (f32::INFINITY, f32::NEG_INFINITY);
        let mut put = |v: f32| { r.0 = r.0.min(v); r.1 = r.1.max(v); };
        for dy in -1..=1i64 { for dx in -1..=1i64 { let (a, c) = (x + dx, y + dy); if a >= 0 && c >= 0 && a < n as i64 && c < b.ny as i64 { put(mids[c as usize * n + a as usize]); } } }
        for dy in 0..=1 { for dx in 0..=1 { put(ends[(y as usize + dy) * (n + 1) + x as usize + dx]); } }
        r
    };
    // within about a millimetre of the part
    let close: Vec<bool> = if sheet && last {
        let k = (1.0 / b.c).round() as usize;
        let wide = |l: Vec<bool>, m: usize, n: usize, at: &(dyn Fn(usize, usize) -> usize + Sync)| -> Vec<bool> { let mut o = vec![false; l.len()]; for j in 0..m { let mut last = None; for i in 0..n + k { if i < n && l[at(i, j)] { last = Some(i); } if i >= k && last.is_some_and(|q: usize| i - q <= 2 * k) { o[at(i - k, j)] = true; } } } o };
        let ny = b.ny;
        let l = wide(mids.iter().map(|m| *m > -1e8).collect(), ny, n, &|i, j| j * n + i);
        wide(l, n, ny, &|i, j| i * n + j)
    } else { vec![] };
    let tol = 0.06f32 + p.job.ridge as f32;
    let offs: Vec<f32> = (0..mids.len()).into_par_iter().map(|i| {
        let (lo, hi) = range(i);
        let t = b.top[i];
        let q = b.mid(i);
        if hi < -1e8 {
            // beside the part
            if t <= GONE { return 0.0; }
            if sheet {
                // the plate around it stays, and the bridges to it
                if !last { return 0.0; }
                if !close[i] || s.tabs.iter().any(|a| { let d = [q[0] - a.mid[0], q[1] - a.mid[1]]; (d[0] * a.way[0] + d[1] * a.way[1]).abs() < a.half + a.side + a.top + 0.6 + if f64::from(t) < a.top + 0.05 { a.side } else { 0.0 } && (d[1] * a.way[0] - d[0] * a.way[1]).abs() < a.side + if f64::from(t) < a.top + 0.05 { 2.0 } else { 0.5 } }) { return 0.0; }
                return t;
            }
            return if t > tol { t } else { 0.0 };
        }
        // steep places are compared with everything around
        if t > hi { t - hi } else if t < lo { if lo < -1e8 { 0.0 } else { t.max(-1e3) - lo } } else { 0.0 }
    }).collect();
    // where it isn't steep, the middle of each square says it exactly
    let mut flat: Vec<f32> = (0..mids.len()).into_par_iter().filter(|i| mids[*i] > -1e8 && b.top[*i] > -1.0 && offs[*i].abs() < tol).filter_map(|i| { let (lo, hi) = range(i); (hi - lo < 2.5 * b.c as f32).then(|| (b.top[i] - mids[i]).abs()) }).collect();
    if !flat.is_empty() { let k = (flat.len() - 1) * 99 / 100; let (_, v, _) = flat.select_nth_unstable_by(k, f32::total_cmp); o.off = o.off.max(f64::from(*v)); o.seen += flat.len(); }
    // what hangs together becomes one spot
    let mut seen = vec![false; offs.len()];
    let least = s.ops.iter().filter(|o| o.on && o.tool.kind == Kind::Flat).map(|o| o.tool.d / 2.0).fold(20.0, f64::min);
    for up in [true, false] {
        let mut l: Vec<Spot> = vec![];
        for i in 0..offs.len() {
            let is = |j: usize| if up { offs[j] > tol } else { offs[j] < -tol };
            if seen[i] || !is(i) { continue; }
            let mut stack = vec![i];
            seen[i] = true;
            let (mut sum, mut best, mut count, mut corner, mut between) = (0.0, (0.0f32, i), 0usize, false, false);
            while let Some(j) = stack.pop() {
                count += 1;
                sum += f64::from(offs[j].abs());
                if offs[j].abs() > best.0 { best = (offs[j].abs(), j); }
                if count < 400 && !between { match tight(p, si, b.mid(j)) { Lie::Open => {} Lie::Corner => corner = true, Lie::Between => between = true } }
                let (x, y) = ((j % n) as i64, (j / n) as i64);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] { let (a, c) = (x + dx, y + dy); if a >= 0 && c >= 0 && a < n as i64 && c < b.ny as i64 { let k = c as usize * n + a as usize; if !seen[k] && is(k) { seen[k] = true; stack.push(k); } } }
            }
            let q = b.mid(best.1);
            // single squares at an edge are the grid, not the part
            if count < 3 && up || sum * b.c * b.c < 0.002 { continue; }
            l.push(Spot { side: si, at: [q[0], q[1], f64::from(b.top[best.1].max(-1.0))], high: f64::from(best.0), mm3: sum * b.c * b.c, corner: corner && !between && count as f64 * b.c * b.c < 2.5 * least * least + 0.1 && !inside(&s.missed, q[0], q[1]) });
        }
        l.sort_by(|a, b| b.mm3.total_cmp(&a.mm3));
        l.truncate(200);
        if up { o.left.extend(l); } else { o.lack.extend(l); }
    }
}
enum Lie { Open, /** In an inside corner of the walls, where any round tool leaves something. */ Corner, /** Between two walls that face each other, closer than the tool is wide: a hole or slot that nothing went into. */ Between }
fn tight(p: &Plan, si: usize, q: [f64; 2]) -> Lie {
    let s = &p.sides[si];
    let r = s.ops.iter().filter(|o| o.on && o.tool.kind == Kind::Flat).map(|o| o.tool.d / 2.0).fold(f64::INFINITY, f64::min);
    if !r.is_finite() { return Lie::Open; }
    let mut ways: Vec<[f64; 2]> = vec![];
    for w in &s.part.walls {
        let v = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
        let l = v[0].hypot(v[1]).max(1e-9);
        let t = ((q[0] - w.a[0]) * v[0] + (q[1] - w.a[1]) * v[1]) / (l * l);
        // on the free side of it: the back of a thin wall is no neighbour
        if v[0] * (q[1] - w.a[1]) - v[1] * (q[0] - w.a[0]) > 0.05 * l { continue; }
        // beside the wall itself: outside a corner that stands out it is beside one of them at most
        if (-0.12 * r / l..=1.0 + 0.12 * r / l).contains(&t) && (w.a[0] + v[0] * t - q[0]).hypot(w.a[1] + v[1] * t - q[1]) < r { let u = [v[0] / l, v[1] / l]; if !ways.iter().any(|w| w[0] * u[0] + w[1] * u[1] > 0.95) { ways.push(u); } }
    }
    if ways.iter().enumerate().any(|(i, a)| ways[..i].iter().any(|b| a[0] * b[0] + a[1] * b[1] < -0.97)) { Lie::Between } else if ways.len() > 1 { Lie::Corner } else { Lie::Open }
}
