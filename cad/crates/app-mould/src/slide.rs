//! The steel that comes from the side: which columns it is made of, and how deep they reach.
use crate::outline::{Outline, around, cut};
use crate::pull::{Trap, Way};
use crate::see::{Span, Skin, View};
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::Body;
use kern_occt::show::Sits;
use kern_script::kernel::{Ctx, KResult};
use std::sync::Arc;

/// A column from `foot` outwards along the way of its slide.
#[derive(Clone, Debug)]
pub struct Column { pub out: Outline, pub foot: f64, /** It also takes along what is in the hollow under it, which is closed all around by the part and gets out through the outline. */ pub deep: bool }
/// A slide, in the frame of its view: `z` is the way it is pulled out.
#[derive(Clone)]
pub struct Slide { pub f: Frame, pub columns: Vec<Column>, view: Arc<View> }
impl std::fmt::Debug for Slide { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("Slide").field("way", &self.way()).field("columns", &self.columns).finish() } }

impl Slide {
    pub fn way(&self) -> Vec3 { self.f.z() }
    pub fn holds(&self, p: Vec3) -> bool { let q = self.f.to_local(p); self.columns.iter().any(|c| c.out.holds(Vec2::new(q.x, q.y)) && (q.z > c.foot || c.deep && self.view.free(p))) }
}

/// Above the foot every place of the column has to be free to leave.
fn leaves(v: &View, o: &Outline, foot: f64, slack: f64) -> bool {
    let (lo, hi) = o.bounds();
    let held = |s: &[Span]| { let mut up = s.iter().filter(|s| s[1] > foot + 1e-6); up.next().is_some_and(|s| s[0] > foot + 1e-6) || up.next().is_some() };
    let bad = |p: Vec2| held(&v.stands(p));
    let cell = |p: Vec2| ((((p.x - v.lo.x) / v.px).floor().max(0.0)) as usize, (((p.y - v.lo.y) / v.px).floor().max(0.0)) as usize);
    let ((i0, j0), (i1, j1)) = (cell(lo), cell(hi));
    for j in j0..=j1.min(v.n[1] - 1) { for i in i0..=i1.min(v.n[0] - 1) {
        let c = j * v.n[0] + i;
        if !held(v.on(c)) { continue; }
        let p = v.mid(c);
        if o.holds(p) && [(slack, 0.0), (-slack, 0.0), (0.0, slack), (0.0, -slack)].iter().all(|d| { let q = Vec2::new(p.x + d.0, p.y + d.1); !o.holds(q) || bad(q) }) { return false; }
    } }
    true
}

/// Whether a thin rest would stay around a column that the halves can't let go of either.
fn slit(main: &View, v: &View, others: &[Way], o: &Outline, foot: f64, high: f64, slack: f64) -> bool {
    let pts: Vec<Vec2> = match o {
        Outline::Circle { c, r } => (0..64).map(|i| { let a = i as f64 * std::f64::consts::TAU / 64.0; *c + Vec2::new(a.cos(), a.sin()) * *r }).collect(),
        Outline::Rect { lo, hi } => vec![*lo, Vec2::new(hi.x, lo.y), *hi, Vec2::new(lo.x, hi.y)],
        Outline::Loop { pts, .. } => pts.clone(),
    };
    let (mut all, mut bad) = (0, 0);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let Some(d) = (b - a).normalized() else { continue };
        let n = ((a.dist(b) / v.px).ceil() as usize).clamp(1, 60);
        for k in 0..n { for q in 0..5 {
            let p = a.lerp(b, (k as f64 + 0.5) / n as f64) + Vec2::new(d.y, -d.x) * slack;
            let w = v.f.to_world(Vec3::new(p.x, p.y, foot + slack + (high - foot) * q as f64 / 5.0));
            let m = main.local(w);
            all += 1;
            let on = main.stands(Vec2::new(m.x, m.y));
            if !on.iter().any(|s| s[0] - 1e-4 < m.z && s[1] + 1e-4 > m.z) && on.first().is_some_and(|s| s[0] < m.z) && on.last().is_some_and(|s| s[1] > m.z) && !others.iter().any(|o| o.view.free(w)) { bad += 1; }
        } }
    }
    bad * 50 > all
}

/// Rounds of the part that run along this direction: middle and radius.
pub fn rounds(s: &Skin, f: &Frame) -> Vec<(Vec2, f64)> {
    let mut l: Vec<(Vec2, f64)> = vec![];
    for q in &s.faces { if let Sits::Cylinder { o, axis, r } = q.sits && axis.dot(f.z()).abs() > 1.0 - 1e-7 { let p = f.to_local(o); let p = Vec2::new(p.x, p.y); if !l.iter().any(|k| k.0.dist(p) < 1e-5 && (k.1 - r).abs() < 1e-5) { l.push((p, r)); } } }
    l
}

/// Exact outlines of the openings that hold some of these cells, at a depth.
fn openings(cx: &Ctx, part: &Body, v: &View, cells: &[usize], h: f64) -> KResult<Vec<Outline>> { Ok(cut(cx, part, &v.f, h)?.into_iter().filter(|o| cells.iter().any(|c| o.holds(v.mid(*c)))).collect()) }

fn deep(cx: &Ctx, part: &Body, v: &View, cells: &[usize], low: f64, high: f64, slack: f64) -> KResult<Option<Vec<Column>>> {
    for k in [0.02, 0.08, 0.2, 0.4, 0.7] {
        let h = high - k * (high - low);
        let pins: Vec<Column> = openings(cx, part, v, cells, h)?.into_iter().filter(|p| leaves(v, p, h, slack)).map(|p| Column { out: p, foot: h, deep: true }).collect();
        if !pins.is_empty() { return Ok(Some(pins)); }
    }
    Ok(None)
}
/// Whether the hollow goes on into one that only another slide gets out of.
fn meets(mine: &[Vec3], v: &View, others: &[Way]) -> bool {
    let at = |p: Vec3| [p.x, p.y, p.z].map(|x| (x / (2.0 * v.px)).floor() as i64);
    let all: std::collections::HashSet<[i64; 3]> = mine.iter().map(|p| at(*p)).collect();
    others.iter().filter(|o| o.view.f.z().dot(v.f.z()) < 0.999).flat_map(|o| &o.traps).any(|t| {
        let [x, y, z] = at(v.local(t.p));
        (-1..=1).any(|i| (-1..=1).any(|j| (-1..=1).any(|k| all.contains(&[x + i, y + j, z + k])))) && !v.free(t.p)
    })
}

/// Columns for everything that one slide has to free. None where no shape was found that gets out.
pub fn columns(cx: &Ctx, part: &Body, main: &View, s: &Skin, w: &Way, others: &[Way], room: f64) -> KResult<Option<Slide>> {
    let v = &w.view;
    let slack = 2.0 * s.chord + 1e-3;
    let levels = s.levels(v.f.z());
    let round = rounds(s, &v.f);
    // what stands together, seen along the way out
    let local: Vec<Vec3> = w.traps.iter().map(|t: &Trap| v.local(t.p)).collect();
    let mut on = vec![false; v.len()];
    for p in &local { if let Some(c) = v.cell(Vec2::new(p.x, p.y)) { on[c] = true; } }
    let (wide, n) = v.groups(&v.grown(&on, 1.5));
    let mut columns = vec![];
    for g in 0..n {
        let of = |p: &&Vec3| v.cell(Vec2::new(p.x, p.y)).is_some_and(|c| wide[c] == g as u32);
        // closed again, so that it is no larger than it was
        let cells: Vec<usize> = (0..v.len()).filter(|c| wide[*c] == g as u32 && (on[*c] || v.beside(*c).filter(|d| on[*d]).count() > 1)).collect();
        let mine: Vec<Vec3> = local.iter().filter(of).copied().collect();
        let low = mine.iter().map(|p| p.z).fold(f64::INFINITY, f64::min) - 0.5 * v.px;
        let high = mine.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        // it ends somewhere between the last place that was seen and the next one: deepest first
        let last = low + 0.5 * v.px;
        let mut ends: Vec<f64> = levels.iter().copied().filter(|l| *l > last - 2.2 * v.px && *l < last + 1e-4).collect();
        ends.push(low);
        let rooms = [room, room / 2.0, room / 4.0, 1.5 * v.px];
        let missed = |pins: &[Column], to: f64| mine.iter().filter(|p| p.z < to && !pins.iter().any(|c| c.out.holds(Vec2::new(p.x, p.y)))).count() * 50 < mine.len();
        let mut found = None;
        // an end inside of the material is best, else level with the face behind the opening
        'all: for r in rooms { for o in around(v, &cells, r, &round) { for end in &ends { for foot in [end - 1.0, end - 0.3, end - 0.05, *end] { if leaves(v, &o, foot, slack) && !slit(main, v, others, &o, foot, high, slack) { found = Some(vec![Column { out: o, foot, deep: false }]); break 'all; } } } } }
        // else exactly as wide as the opening, all the way out
        if found.is_none() {
            'deep: for k in [0.02, 0.1, 0.3] {
                let pins: Vec<Column> = openings(cx, part, v, &cells, low + k * (high - low))?.into_iter().filter_map(|pin| ends.iter().flat_map(|e| [e - 0.3, e - 0.05, *e]).find(|f| leaves(v, &pin, *f, slack)).map(|foot| Column { out: pin, foot, deep: false })).collect();
                if !pins.is_empty() && missed(&pins, f64::INFINITY) { found = Some(pins); break 'deep; }
            }
        }
        // a hollow with a bottom that is not flat: cut off at its mouth, it is a piece of its own that leaves with the slide
        let shared = meets(&mine, v, others);
        if found.is_none() && !shared { found = deep(cx, part, v, &cells, low, high, slack)?.filter(|p| missed(p, f64::INFINITY)); }
        // the face behind it is not level: a wide head, and a pin with the exact shape of the opening through to the other side
        if found.is_none() {
            let step = ((high - low) / 24.0).max(v.px / 2.0);
            'heads: for r in rooms.into_iter().chain([0.0]) { for o in around(v, &cells, r, &round) {
                let mut foot = low;
                while foot < high && !leaves(v, &o, foot, slack) { foot += step; }
                if foot >= high { continue; }
                for more in [0.25, 0.05, 0.5] {
                    let foot = foot + more * (high - foot);
                    let mut pins = vec![];
                    for pin in openings(cx, part, v, &cells, foot)? {
                        let (a, b) = pin.bounds();
                        let (c, d) = o.bounds();
                        if a.x < c.x - 1e-6 || a.y < c.y - 1e-6 || b.x > d.x + 1e-6 || b.y > d.y + 1e-6 { continue; }
                        let down = (0..12).map(|k| low - v.px * (0.5 + 0.75 * k as f64)).take_while(|f| leaves(v, &pin, *f, slack)).enumerate().filter(|(k, _)| *k < 4).last();
                        if let Some((_, f)) = down { pins.push(Column { out: pin, foot: f, deep: false }); }
                    }
                    if !pins.is_empty() && missed(&pins, foot) { pins.push(Column { out: o, foot, deep: false }); found = Some(pins); break 'heads; }
                }
            } }
        }
        if found.is_none() && shared { found = deep(cx, part, v, &cells, low, high, slack)?.filter(|p| missed(p, f64::INFINITY)); }
        let Some(l) = found else { return Ok(None) };
        columns.extend(l);
    }
    // several that come from one side are one piece: outside of the part they stand on a common plate
    if n > 1 {
        let (lo, hi) = columns.iter().map(|c| c.out.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or_default();
        let g = Vec2::new(room, room);
        columns.push(Column { out: Outline::Rect { lo: lo - g, hi: hi + g }, foot: s.reach(v.f.z()).1 + 1.0, deep: false });
    }
    Ok(Some(Slide { f: v.f, columns, view: w.view.clone() }))
}
