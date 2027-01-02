//! Shafts and springs as solids. A shaft is turned in one go and then has its grooves cut; a spring is one wire led along one smooth line, hooks
//! and legs included.
use super::circuit::round;
use super::norm::{MORE, balls, corner};
use super::{Made, Run, at, mm};
use app_doc::norms::Make;
use crate::fault::{Do, Fault, Mend, no};
use crate::knows::Knows;
use crate::shape::Shape;
use crate::store::Mix;
use app_doc::Step;
use ecad_say::{Said, say, word};
use app_doc::machine::{Bar, Coil, Ends, Winds, Wound};
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Path, Seg3};
use std::f64::consts::{PI, TAU};

const QUARTER: f64 = 0.414_213_562_373_095_03;
/// A piece has ten numbers for its lines, a groove for a ring as many from here on.
const GROOVE: u32 = 10_000;
const SLOT: u32 = 100;
const CUT: u32 = 2;
/// Turns that lie on each other are drawn this much of the wire apart: solids that only touch along a line are no solids.
pub const APART: f64 = 0.015;

/// Half of the section of a shaft: the number of a line, how far from the axis, how far along it, and how the line bows.
fn outline(b: &Bar, bore: f64) -> Vec<(u32, f64, f64, f64)> {
    let n = b.stages.len();
    let mut row: Vec<(u32, f64, f64, f64)> = vec![];
    let mut z = 0.0;
    let mut grooves: Vec<(usize, &app_doc::machine::Groove)> = b.grooves.iter().enumerate().collect();
    grooves.sort_by(|a, b| a.1.at.total_cmp(&b.1.at));
    let bevel = |d: f64, long: f64| b.bevel.max(0.0).min((d - bore) / 4.0).min(long / 2.0);
    for (i, s) in b.stages.iter().enumerate() {
        let k = 10 * i as u32;
        let (r, end) = (s.d / 2.0, z + s.long);
        // what is rounded at the step before and after belongs to the thinner piece
        let before = i.checked_sub(1).map(|j| &b.stages[j]);
        let after = b.stages.get(i + 1);
        let low = before.filter(|p| p.d > s.d).map_or(0.0, |p| p.round.max(0.0).min((p.d - s.d) / 2.0).min(s.long / 2.0));
        let high = after.filter(|p| p.d > s.d).map_or(0.0, |p| s.round.max(0.0).min((p.d - s.d) / 2.0).min(s.long / 2.0));
        if i == 0 { let c = bevel(s.d, s.long); if c > 0.0 { row.push((k + 4, r - c, z, 0.0)); row.push((k + 1, r, z + c, 0.0)); } else { row.push((k + 1, r, z, 0.0)); } }
        else if low > 0.0 { row.push((k + 3, r + low, z, -QUARTER)); row.push((k + 1, r, z + low, 0.0)); }
        else { row.push((k + 1, r, z, 0.0)); }
        for (j, g) in grooves.iter().filter(|g| g.1.at + g.1.wide / 2.0 >= z && g.1.at + g.1.wide / 2.0 < end) {
            let m = GROOVE + 10 * *j as u32;
            // at an end its bevel stays
            let c = bevel(s.d, s.long);
            let (first, last) = (if i == 0 { c } else { low }, if i + 1 == n { c } else { high });
            let (a, e, f) = (g.at.max(z + first), (g.at + g.wide).min(end - last), r - g.deep);
            if e > a { row.extend([(m + 1, r, a, 0.0), (m + 2, f, a, 0.0), (m + 3, f, e, 0.0), (k + 5, r, e, 0.0)]); }
        }
        if i + 1 == n { let c = bevel(s.d, s.long); if c > 0.0 { row.push((k + 6, r, end - c, 0.0)); row.push((k + 2, r - c, end, 0.0)); } else { row.push((k + 2, r, end, 0.0)); } }
        else if high > 0.0 { row.push((k + 3, r, end - high, -QUARTER)); row.push((k + 2, r + high, end, 0.0)); }
        else if (after.map_or(s.d, |a| a.d) - s.d).abs() > 1e-9 { row.push((k + 2, r, end, 0.0)); }
        z = end;
    }
    let l = row[0].2;
    row.push((7, bore / 2.0, z, 0.0));
    row.push((8, bore / 2.0, l, 0.0));
    // a groove that begins or ends at a step or at the end of the shaft leaves no thin edge there: what goes out and straight back is left out
    let mut i = 0;
    while i < row.len() && row.len() > 4 {
        let n = row.len();
        let (p, q, s) = (row[(i + n - 1) % n], row[i], row[(i + 1) % n]);
        let straight = p.3 == 0.0 && q.3 == 0.0 && (p.2 - q.2).abs() < 1e-9 && (q.2 - s.2).abs() < 1e-9;
        if straight && (q.1 - p.1) * (s.1 - q.1) < 1e-12 { row.remove(i); i = i.saturating_sub(1); } else { i += 1; }
    }
    row
}

/// The line in the middle of the wire, place after place, and where it goes at both ends. The spring stands on z = 0.
pub fn middle(c: &Coil, w: &Wound) -> Result<(Vec<Vec3>, [Vec3; 2]), Said> {
    let (d, r) = (w.d, w.middle / 2.0);
    let tight = d * (1.0 + APART);
    const FINE: f64 = 28.0;
    let side = if c.left { -1.0 } else { 1.0 };
    let on = |turn: f64, r: f64, z: f64| { let (s, k) = (turn * TAU).sin_cos(); Vec3::new(r * k, side * r * s, z) };
    let way = |turn: f64, r: f64, climb: f64| { let (s, k) = (turn * TAU).sin_cos(); Vec3::new(-TAU * r * s, side * TAU * r * k, climb).normalized().unwrap_or(Vec3::Z) };
    match c.winds {
        Winds::Push => {
            let dead = if c.ends == Ends::Open { 0.0 } else { 1.0 };
            let all = w.turns + 2.0 * dead;
            let long = w.free - w.moved;
            // from the middle of the wire at one end to that at the other
            let (from, climb) = match c.ends { Ends::Ground => (0.0, long), _ => (d / 2.0, long - d) };
            // flat in the last turns, then ever steeper over half a turn
            let share = |t: f64| { let x = ((t.min(all - t) - 0.75 * dead) / 0.5).clamp(0.0, 1.0); if dead == 0.0 { 1.0 } else { x * x * (3.0 - 2.0 * x) } };
            let n = (all * FINE).ceil() as usize;
            let h = all / n as f64;
            let sum = |i: usize| { let t = h * (i as f64 + 0.5); share(t) * h };
            let steep: f64 = (0..n).map(sum).sum();
            let pitch = tight + (climb - all * tight) / steep.max(1e-9);
            if pitch < tight - 1e-9 { return Err(say!("{} is shorter than its turns are when they lie on each other, {}", mm(long), mm(all * tight + if c.ends == Ends::Ground { 0.0 } else { d }))); }
            let mut z = from;
            let mut l = vec![on(0.0, r, z)];
            for i in 0..n { z += tight * h + (pitch - tight) * sum(i); l.push(on(h * (i + 1) as f64, r, z)); }
            let c = |t: f64| tight + (pitch - tight) * share(t);
            Ok((l, [way(0.0, r, c(0.0)), way(all, r, c(all))]))
        }
        Winds::Pull => {
            let pitch = tight + w.moved.max(0.0) / w.turns;
            let n = (w.turns * FINE).ceil() as usize;
            let h = w.turns / n as f64;
            let bend = (c.hook.clamp(0.05, 0.5) * w.middle).max(0.6 * d);
            // the body first, upright above z = 0, both hooks after it
            let hook = |turn: f64, z: f64, up: f64| {
                let (p, t) = (on(turn, r, z), way(turn, r, 0.0) * up);
                let k = Vec3::Z * up;
                let mut l = vec![];
                // out of the turn and up
                for i in 1..=8 { let (s, q) = (PI / 2.0 * f64::from(i) / 8.0).sin_cos(); l.push(p + t * (bend * s) + k * (bend * (1.0 - q))); }
                let q = p + t * bend + k * bend;
                let out = Vec3::new(q.x, q.y, 0.0);
                let (wide, x) = (out.norm(), out.normalized().unwrap_or(Vec3::X));
                // the loop's middle: its inside stands as far from the body as the spring is wide inside
                let centre = (w.middle - d / 2.0 + d / 2.0 - wide).max(bend - 0.25 * d);
                let rest = centre - bend;
                if rest > 0.2 * d { let n = (rest / d).ceil().max(1.0) as u32; for i in 1..=n { l.push(q + k * (rest * f64::from(i) / f64::from(n))); } }
                let o = Vec3::new(0.0, 0.0, z) + k * centre.max(bend);
                let turn = 245f64.to_radians();
                let n = 22;
                for i in 1..=n { let (s, q) = (turn * f64::from(i) / f64::from(n)).sin_cos(); l.push(o + x * (wide * q) + k * (wide * s)); }
                let (s, q) = turn.sin_cos();
                (l, x * -s + k * q)
            };
            let high = w.turns * pitch;
            let (mut low, a) = hook(0.0, 0.0, -1.0);
            let (up, z) = hook(w.turns, high, 1.0);
            low.reverse();
            low.extend((0..=n).map(|i| on(h * i as f64, r, h * i as f64 * pitch)));
            low.extend(up);
            let least = low.iter().map(|p| p.z).fold(f64::INFINITY, f64::min) - d / 2.0;
            for p in &mut low { p.z -= least; }
            Ok((low, [-a, z]))
        }
        Winds::Twist => {
            // turned further it has more turns, and gets narrower
            let turns = w.turns + w.moved / 360.0;
            if turns < 0.25 { return Err(say!("It is turned back further than it has turns")); }
            let r = r * w.turns / turns;
            let n = (turns * FINE).ceil().max(8.0) as usize;
            let h = turns / n as f64;
            let z = |t: f64| d / 2.0 + t * tight;
            let (a, b) = (way(0.0, r, tight), way(turns, r, tight));
            let (p, q) = (on(0.0, r, z(0.0)), on(turns, r, z(turns)));
            let leg = |o: Vec3, t: Vec3, l: f64| { let t = Vec3::new(t.x, t.y, 0.0).normalized().unwrap_or(t); let n = (l / (r.max(d))).ceil().clamp(2.0, 12.0) as u32; (1..=n).map(move |i| o + t * (l * f64::from(i) / f64::from(n))).collect::<Vec<_>>() };
            let flat = |t: Vec3| Vec3::new(t.x, t.y, 0.0).normalized().unwrap_or(t);
            let mut l = leg(p, -a, c.legs[0].max(d));
            l.reverse();
            l.extend((0..=n).map(|i| on(h * i as f64, r, z(h * i as f64))));
            l.extend(leg(q, b, c.legs[1].max(d)));
            Ok((l, [flat(a), flat(b)]))
        }
    }
}

impl Run<'_> {
    /// Bearings with one open side, with rollers, and flat ones: always with what rolls in them, as nothing covers it. They stand on the closed
    /// side of their outer ring.
    pub(super) fn rolls(&mut self, s: &Step, f: &Frame, make: Make, e: f64) -> Do<Vec<Made>> {
        const GAP: f64 = 0.005;
        let mut all = vec![];
        let fill = |how: f64, size: f64, mid: f64| (how * PI / (size / mid).asin()).floor().max(5.0) as u32;
        let round = |f: &Frame, i: u32, n: u32, r: f64, z: f64| { let (s, c) = (TAU * f64::from(i) / f64::from(n)).sin_cos(); (f.to_world(Vec3::new(r * c, r * s, z)), f.x() * c + f.y() * s) };
        match make {
            Make::Angular { d, w, b } => {
                let (ball, _, mid) = balls(d, w);
                let (c, r, o, m, h) = (corner(d, w), d / 2.0, w / 2.0, mid / 2.0, b / 2.0);
                let run = 0.52 * ball;
                // how far from its middle a groove with its floor there reaches the edge
                let side = |floor: f64, edge: f64| { let x = run - (floor - edge).abs(); (run * run - x * x).max(0.0).sqrt().min(0.46 * b) };
                let bow = |a: f64, b: f64| -(((a / run).asin() + (b / run).asin()) / 4.0).tan();
                let (lo, hi) = (m - ball / 2.0 - GAP, m + ball / 2.0 + GAP);
                // where the ball pushes stands a high shoulder, on the other side a low one
                let (high, low) = (0.16 * ball, 0.44 * ball);
                let (a, z) = (side(hi, m + high), side(hi, m + low));
                all.push(self.turned(s, 0, f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, b - c, QUARTER), (4, o - c, b, 0.0), (5, m + low, b, 0.0), (6, m + low, h + z, bow(a, z)), (7, m + high, h - a, 0.0), (8, m + high, 0.0, 0.0)])?);
                let (a, z) = (side(lo, m - low), side(lo, m - high));
                all.push(self.turned(s, MORE, f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, c, QUARTER), (4, r + c, 0.0, 0.0), (5, m - low, 0.0, 0.0), (6, m - low, h - a, bow(a, z)), (7, m - high, h + z, 0.0), (8, m - high, b, 0.0)])?);
                let n = fill(0.82, ball, mid);
                for i in 0..n { let (p, _) = round(f, i, n, m, h); all.push(self.turned(s, MORE + 1 + i, &f.with_origin(p), &vec![(1, 0.0, -ball / 2.0, 1.0), (2, 0.0, ball / 2.0, 0.0)])?); }
            }
            Make::Roller { d, w, b } => {
                let (size, mid) = (0.285 * (w - d), (d + w) / 2.0);
                let (c, r, o, m, h) = (corner(d, w), d / 2.0, w / 2.0, mid / 2.0, b / 2.0);
                let half = 0.33 * b;
                let (lo, hi, rim) = (m - size / 2.0 - GAP, m + size / 2.0 + GAP, m + 0.22 * size);
                all.push(self.turned(s, 0, f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, b - c, QUARTER), (4, o - c, b, 0.0), (5, rim, b, 0.0), (6, rim, h + half + GAP, 0.0), (7, hi, h + half + GAP, 0.0), (8, hi, h - half - GAP, 0.0), (9, rim, h - half - GAP, 0.0), (10, rim, 0.0, 0.0)])?);
                all.push(self.turned(s, MORE, f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, c, QUARTER), (4, r + c, 0.0, 0.0), (5, lo, 0.0, 0.0), (6, lo, b, 0.0)])?);
                let (n, k) = (fill(0.82, size, mid), 0.06 * size);
                for i in 0..n {
                    let (p, _) = round(f, i, n, m, h);
                    all.push(self.turned(s, MORE + 1 + i, &f.with_origin(p), &vec![(1, 0.0, -half, 0.0), (2, size / 2.0 - k, -half, 0.0), (3, size / 2.0, k - half, 0.0), (4, size / 2.0, half - k, 0.0), (5, size / 2.0 - k, half, 0.0), (6, 0.0, half, 0.0)])?);
                }
            }
            Make::Taper { d, w, b } => {
                let (size, m) = (0.25 * (w - d), (d + w) / 4.0);
                let (c, r, o) = (corner(d, w), d / 2.0, w / 2.0);
                // the outer ring leans by what the catalogue's e says, and all lines of the rollers meet in one point on the axis
                let lean = (e / 1.5).atan();
                let mut thin = 0.0;
                for _ in 0..20 { thin = (size / 2.0 * (lean - thin).sin() / m).atan(); }
                let way = lean - thin;
                let zm = 0.5 * b;
                let tip = zm - m / way.tan();
                let (outer, inner) = (|z: f64| (z - tip) * lean.tan() + GAP, |z: f64| (z - tip) * (lean - 2.0 * thin).tan() - GAP);
                let (from, cup) = (0.077 * b, 0.8 * b);
                all.push(self.turned(s, 0, f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, cup - c, QUARTER), (4, o - c, cup, 0.0), (5, outer(cup), cup, 0.0), (6, outer(0.0), 0.0, 0.0)])?);
                let reach = 0.33 * b;
                let (z0, z1) = (zm - reach - GAP, zm + reach + GAP);
                all.push(self.turned(s, MORE, f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, from + c, QUARTER), (4, r + c, from, 0.0), (5, inner(z0) + 0.12 * size, from, 0.0), (6, inner(z0) + 0.12 * size, z0, 0.0), (7, inner(z0), z0, 0.0), (8, inner(z1), z1, 0.0), (9, inner(z1) + 0.3 * size, z1, 0.0), (10, inner(z1) + 0.3 * size, b, 0.0)])?);
                let half = (reach - size / 2.0 * way.sin()) / way.cos() - 0.02 * b;
                let far = m / way.sin();
                let at = |t: f64| (far + t) * thin.tan();
                let (n, k) = (fill(0.84, size, 2.0 * m), 0.05 * size);
                for i in 0..n {
                    let (p, out) = round(f, i, n, m, zm);
                    let Some(q) = Frame::from_z(p, f.z() * way.cos() + out * way.sin()) else { return no(say!("The place is not a number")) };
                    all.push(self.turned(s, MORE + 1 + i, &q, &vec![(1, 0.0, -half, 0.0), (2, at(-half) - k, -half, 0.0), (3, at(k - half), k - half, 0.0), (4, at(half - k), half - k, 0.0), (5, at(half) - k, half, 0.0), (6, 0.0, half, 0.0)])?);
                }
            }
            Make::Thrust { d, w, b } => {
                let (ball, m, h) = ((0.56 * b).min(0.4 * (w - d)), (d + w) / 4.0, b / 2.0);
                let (r, o, more) = (d / 2.0, w / 2.0, (0.02 * d).clamp(0.15, 1.0));
                let c = corner(d, w).min(0.1 * b);
                let run = 0.52 * ball;
                let (edge, deep) = (0.3 * ball, ball / 2.0 + GAP);
                let a = { let x = run - (deep - edge); (run * run - x * x).sqrt() };
                let bow = -((a / run).asin() / 2.0).tan();
                // the washer on the shaft is a little smaller outside, that in the housing a little wider inside
                all.push(self.turned(s, 0, f, &vec![(1, r + c, b, QUARTER), (2, r, b - c, 0.0), (3, r, h + edge, 0.0), (4, m - a, h + edge, bow), (5, m + a, h + edge, 0.0), (6, o - more, h + edge, 0.0), (7, o - more, b - c, QUARTER), (8, o - more - c, b, 0.0)])?);
                all.push(self.turned(s, MORE, f, &vec![(1, o - c, 0.0, QUARTER), (2, o, c, 0.0), (3, o, h - edge, 0.0), (4, m + a, h - edge, bow), (5, m - a, h - edge, 0.0), (6, r + more, h - edge, 0.0), (7, r + more, c, QUARTER), (8, r + more + c, 0.0, 0.0)])?);
                let n = fill(0.85, ball, 2.0 * m);
                for i in 0..n { let (p, _) = round(f, i, n, m, h); all.push(self.turned(s, MORE + 1 + i, &f.with_origin(p), &vec![(1, 0.0, -ball / 2.0, 1.0), (2, 0.0, ball / 2.0, 0.0)])?); }
            }
            _ => {}
        }
        Ok(all)
    }
    fn upright(&mut self, on: &app_doc::steps::On, x: &app_doc::Num, y: &app_doc::Num, flip: bool) -> Do<Frame> {
        let on = self.frame(on)?;
        let o = on.to_world(Vec3::new(self.num(x)?, self.num(y)?, 0.0));
        self.did.frame = Some(on);
        Frame::new(o, if flip { -on.z() } else { on.z() }, on.x()).ok_or_else(|| Fault::new(say!("The place is not a number")).into())
    }
    pub(super) fn bar_turned(&mut self, s: &Step, b: &Bar) -> Do<()> {
        let bore = self.num(&b.bore)?.max(0.0);
        if let Some(why) = b.fault(bore) {
            let f = Fault::new(why);
            return Err(if bore > 0.0 && b.fault(0.0).is_none() { f.fix(say!("Leave the hole away"), Mend::Set(at(s.id, "bore"), 0.0)) } else { f }.into());
        }
        let f = self.upright(&b.on, &b.x, &b.y, b.flip)?;
        let body = self.turned(s, 0, &f, &outline(b, bore))?;
        let mut tools = vec![];
        for (i, k) in b.slots.iter().enumerate() {
            let Some(p) = b.at(k.at) else { continue };
            let (sin, cos) = k.turn.to_radians().sin_cos();
            let out = f.x() * cos + f.y() * sin;
            let Some(g) = Frame::new(f.origin() + f.z() * k.at, out, f.z()) else { return no(say!("The place is not a number")) };
            tools.push(self.bar(s, SLOT + i as u32, g, &Shape::slot(Point2::ZERO, k.long - k.wide, k.wide), p.d / 2.0 - k.deep, b.thick() / 2.0 + 1.0)?);
        }
        let made = if tools.is_empty() { body } else {
            let n = self.eng.own(s.id, CUT);
            let key = tools.iter().fold(Mix::new("slots").key(body.key), |m, t| m.key(t.key)).int(n).done();
            self.one(key, n, |cx| {
                let mut l = Occt.boolean(cx, BoolOp::Difference, &[&body.body], &tools.iter().map(|t| &t.body).collect::<Vec<_>>())?;
                if l.len() == 1 { Ok(l.remove(0)) } else { Err(kern_script::kernel::KernelError::failed(word!("the shaft fell apart"))) }
            })?
        };
        self.settle(s.id, vec![], vec![made])
    }
    pub(super) fn coil_wound(&mut self, s: &Step, c: &Coil) -> Do<()> {
        let w = c.sizes(&mut |n| self.v.num(n)).map_err(Fault::new)?;
        let bad = |why: Said, key: &'static str, v: f64| -> crate::fault::Stop { Fault::new(why).fix(say!("Use {}", mm(v)), Mend::Set(at(s.id, key), v)).into() };
        if !(w.d > 0.01 && w.d < 200.0) { return Err(bad(say!("The wire has no thickness"), "wire", 1.0)); }
        if !(w.middle > 2.0 * w.d && w.middle < 2000.0) { return Err(bad(say!("The spring has to be at least twice as wide as its wire is thick"), "middle", 6.0 * w.d)); }
        if !(w.turns >= 0.5 && w.turns <= 200.0) { return Err(Fault::new(say!("It can have half a turn to 200 turns")).fix(say!("Use 6"), Mend::Set(at(s.id, "turns"), 6.0)).into()); }
        let f = self.upright(&c.on, &c.x, &c.y, c.flip)?;
        let (row, ends) = middle(c, &w).map_err(|why| {
            let all = w.turns + if c.ends == Ends::Open { 0.0 } else { 2.0 };
            let least = all * w.d * (1.0 + 2.0 * APART) + if c.ends == Ends::Ground { 0.0 } else { w.d };
            let q = Fault::new(why);
            if c.winds != Winds::Push { q } else if w.moved > 0.0 && w.free > least { q.fix(say!("Show it as short as it gets"), Mend::Set(at(s.id, "moved"), w.free - least)) } else { q.fix(say!("Use {}", mm((least * 1.2).ceil())), Mend::Set(at(s.id, "free"), (least * 1.2).ceil())) }
        })?;
        let row: Vec<Vec3> = row.into_iter().map(|p| f.to_world(p)).collect();
        let ends = ends.map(|e| f.to_world(e) - f.origin());
        let h: Vec<f64> = row.windows(2).map(|p| p[0].dist(p[1])).collect();
        let speeds = super::formula::clamped(&row, &h, ends);
        let path = Path { segs: vec![Seg3::Nurbs(super::curve::curve(&row, &h, &speeds, 0, row.len() - 1))] };
        let Some(start) = Frame::from_z(row[0], ends[0]) else { return no(say!("The place is not a number")) };
        let shape = Shape { outer: round(vec![(1, Piece::circle(Point2::ZERO, w.d / 2.0))], true), holes: vec![] };
        let n = self.eng.own(s.id, 0);
        let (lines, _) = Self::caps(std::slice::from_ref(&shape));
        self.know(n, Knows::Way { from: start, lines, to: row.last().and_then(|p| Frame::from_z(*p, ends[1])) });
        let key = row.iter().fold(shape.mix(Mix::new("coil").frame(&start).int(n)), |m, p| m.vec(*p)).done();
        let mut made = self.one(key, n, |cx| Occt.sweep(cx, &shape.profile(start), &path))?;
        if c.winds == Winds::Push && c.ends == Ends::Ground {
            let slab = self.bar(s, 1, f, &Shape::circle(Point2::ZERO, 2.0 * (w.middle + 2.0 * w.d)), 0.0, w.free - w.moved)?;
            made = self.cut_by(s, made, slab, BoolOp::Intersection)?;
        }
        self.did.way = Some(path);
        self.settle(s.id, vec![], vec![made])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_spring_is_as_long_as_it_says() {
        let w = Wound { d: 1.0, middle: 10.0, turns: 6.0, free: 30.0, moved: 0.0 };
        for (ends, lo, hi) in [(Ends::Ground, 0.0, 30.0), (Ends::Closed, 0.5, 29.5), (Ends::Open, 0.5, 29.5)] {
            let (l, _) = middle(&Coil { ends, ..Coil::default() }, &w).unwrap();
            assert!((l[0].z - lo).abs() < 1e-9 && (l[l.len() - 1].z - hi).abs() < 1e-6, "{} {}", l[0].z, l[l.len() - 1].z);
            assert!(l.windows(2).all(|p| p[1].z > p[0].z));
        }
        assert!(middle(&Coil::default(), &Wound { free: 7.0, ..w }).is_err());
        // a hook stands as far out as the spring is wide inside: 2 (D - d) + (n + 1) d between the hooks
        let (l, _) = middle(&Coil { winds: Winds::Pull, ..Coil::default() }, &w).unwrap();
        let (lo, hi) = l.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, p| (m.0.min(p.z), m.1.max(p.z)));
        assert!((hi - lo - 1.0 - (2.0 * 9.0 + 7.0)).abs() < 0.8, "{}", hi - lo - 1.0);
    }
}
