//! Gears as exact solids: an involute is an involute, a root is what the cutter leaves, and leaning teeth wind like a thread.
use ecad_say::{Said, say};
use super::circuit::round;
use super::{Made, Run, at};
use crate::fault::{Do, Fault, Mend, no};
use crate::knows::Knows;
use crate::shape::Shape;
use crate::store::Mix;
use app_cog::line::{Bit, spline};
use app_doc::Step;
use app_doc::gears::{Form, Gear};
use app_sketch::{Exact, Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::BoolOp;
use std::f64::consts::TAU;

const TOOTH: u32 = 1;
const BORE: u32 = 2;
const MORE: u32 = 3;
/// A tooth has less than this many faces, and a wheel's hole counts from here.
const HOLE: u32 = 1_000_000;
/// How far two cuts of something that winds may be turned against each other, in radians. A smooth skin between them is off by less than
/// a thousandth of a millimetre on a wheel one metre wide.
const TURN: f64 = 0.2;

fn piece(b: &Bit) -> Piece {
    let p = |q: &[f64; 2]| Point2::new(q[0], q[1]);
    match b {
        Bit::Line(a, b) => Piece::Line { a: p(a), b: p(b) },
        Bit::Round { r, from, to } => { let [a, b] = b.ends(); Piece::Arc { a: p(&a), b: p(&b), c: Point2::ZERO, r: *r, left: to > from, full: false } }
        Bit::Curve(l) => { let (knots, poles) = spline(l); Exact::Spline { degree: 3, knots, weights: vec![], poles: poles.iter().map(p).collect() }.piece() }
    }
}
fn outline(l: &[Bit], from: u32, left: bool) -> Vec<(u32, Piece)> { round(l.iter().enumerate().map(|(i, b)| (from + i as u32, piece(b))).collect(), left) }
fn circle(r: f64, n: u32, left: bool) -> Vec<(u32, Piece)> { round(vec![(n, Piece::circle(Point2::ZERO, r))], left) }

impl Run<'_> {
    /// A skin through cuts at different heights, each one turned.
    fn wound(&mut self, s: &Step, copy: u32, f: &Frame, rows: Vec<(f64, f64, Shape)>) -> Do<Made> {
        let n = self.eng.own(s.id, copy);
        let rows: Vec<(Frame, Shape)> = rows.into_iter().filter_map(|(h, a, q)| { let (s, c) = a.sin_cos(); Some((Frame::new(f.origin() + f.z() * h, f.z(), f.x() * c + f.y() * s)?, q)) }).collect();
        if rows.len() < 2 { return no(say!("The place is not a number")); }
        let (lines, _) = Self::caps(std::slice::from_ref(&rows[0].1));
        self.know(n, Knows::Way { from: rows[0].0, lines, to: rows.last().map(|r| r.0) });
        let key = rows.iter().fold(Mix::new("gear").int(n), |m, (fr, q)| q.mix(m.frame(fr))).done();
        self.one(key, n, |cx| Occt.loft(cx, &rows.iter().map(|(fr, q)| q.profile(*fr)).collect::<Vec<_>>(), false))
    }
    /// The same outline all the way from `lo` to `hi`, turned by `twist` for each mm.
    fn twisted(&mut self, s: &Step, f: &Frame, q: Shape, (lo, hi): (f64, f64), twist: f64) -> Do<Made> {
        if twist == 0.0 { return self.bar(s, TOOTH, *f, &q, lo, hi); }
        let n = ((twist * (hi - lo)).abs() / TURN).ceil().clamp(4.0, 4000.0) as usize;
        self.wound(s, TOOTH, f, (0..=n).map(|i| { let h = lo + (hi - lo) * i as f64 / n as f64; (h, h * twist, q.clone()) }).collect())
    }

    pub(super) fn gear(&mut self, s: &Step, g: &Gear) -> Do<()> {
        let z = g.sizes(&mut |n| self.v.num(n)).map_err(Fault::new)?;
        let on = self.frame(&g.on)?;
        let o = on.to_world(Vec3::new(self.num(&g.x)?, self.num(&g.y)?, 0.0));
        let Some(f) = Frame::new(o, if g.flip { -on.z() } else { on.z() }, on.x()) else { return no(say!("The place is not a number")) };
        self.did.frame = Some(on);
        let wrong = |k: &'static str, why: Said, v: f64| -> crate::fault::Stop { Fault::new(why).fix(say!("Use {}", app_doc::sums::number(v)), Mend::Set(at(s.id, k), v)).into() };
        if !(z.wide > 0.0 && z.wide <= 2000.0) { return Err(wrong("wide", say!("The width has to be between 0 and 2000 mm"), 10.0)); }
        if g.form.toothed() {
            if !(0.1..=50.0).contains(&z.m) { return Err(wrong("m", say!("The module has to be between 0.1 and 50 mm"), 1.0)); }
            if z.lean.abs() > 45.0 { return Err(wrong("lean", say!("The teeth can lean by 45° at most"), 15.0)); }
            if z.shift.abs() > 1.5 { return Err(wrong("shift", say!("A shift of more than 1.5 modules leaves no teeth"), 0.0)); }
            if !(0.0..1000.0).contains(&z.z) || z.z < if g.form == Form::Worm { 1.0 } else { 5.0 } { return Err(wrong("z", if g.form == Form::Worm { say!("A worm has 1 to 6 threads") } else { say!("It needs 5 to 1000 teeth") }, if g.form == Form::Worm { 1.0 } else { 20.0 })); }
            if g.form == Form::Worm && z.z > 6.0 { return Err(wrong("z", say!("A worm has 1 to 6 threads"), 1.0)); }
        }
        // what stands around the hole has to hold
        let bore = |root: f64| if z.bore < 0.0 || z.bore > root - 1.0 * z.m { Err(wrong("bore", say!("The hole reaches into the teeth"), ((root - 3.0 * z.m).max(0.0) * 2.0).floor() / 2.0)) } else { Ok(z.bore) };
        let made = match g.form {
            Form::Wheel => {
                let w = g.wheel(&z);
                let l = w.outline().map_err(|e| wrong("z", e, 20.0))?;
                let d = bore(w.df())?;
                let mut q = Shape { outer: outline(&l, 1, true), holes: vec![] };
                let t = w.twist(1.0);
                if t == 0.0 && d > 0.0 { q.holes.push(circle(d / 2.0, HOLE, false)); }
                let body = self.twisted(s, &f, q, (0.0, z.wide), t)?;
                if t != 0.0 && d > 0.0 { self.drilled(s, &f, body, d, (0.0, z.wide))? } else { body }
            }
            Form::Ring => {
                let w = g.wheel(&z);
                let l = w.outline().map_err(|e| wrong("z", e, 60.0))?;
                let far = w.df().abs() / 2.0 + z.rim;
                if z.rim < 0.1 * z.m { return Err(wrong("rim", say!("Nothing holds the teeth together outside"), 3.0 * z.m)); }
                let t = w.twist(1.0);
                if t == 0.0 { self.bar(s, TOOTH, f, &Shape { outer: circle(far, HOLE, true), holes: vec![outline(&l, 1, false)] }, 0.0, z.wide)? }
                else {
                    let tool = self.twisted(s, &f, Shape { outer: outline(&l, 1, true), holes: vec![] }, (-1.0, z.wide + 1.0), t)?;
                    let body = self.bar(s, BORE, f, &Shape { outer: circle(far, HOLE, true), holes: vec![] }, 0.0, z.wide)?;
                    self.both(s, body, tool, BoolOp::Difference)?
                }
            }
            Form::Worm => {
                let w = g.worm(&z);
                let l = w.outline().map_err(|e| wrong("q", e, 10.0))?;
                let d = bore(w.root())?;
                let body = self.twisted(s, &f, Shape { outer: outline(&l, 1, true), holes: vec![] }, (-z.wide / 2.0, z.wide / 2.0), TAU / w.rise())?;
                if d > 0.0 { self.drilled(s, &f, body, d, (-z.wide / 2.0, z.wide / 2.0))? } else { body }
            }
            Form::Hollow => {
                let w = g.worm(&z);
                let d = bore(w.root2())?;
                let (out, b) = (w.outer() / 2.0, z.wide / 2.0);
                // the teeth go a little past both sides and past the rim, and a turned blank gives them their edges
                let (past, n) = (0.02 * z.wide, 6);
                let rows = (0..=n).map(|i| { let y = (b + past) * (2.0 * f64::from(i) / f64::from(n) - 1.0); Ok((y, 0.0, Shape { outer: outline(&w.wheel_cut(y, w.past(y))?, 1, true), holes: vec![] })) }).collect::<Result<Vec<_>, Said>>().map_err(|e| wrong("wide", e, (0.6 * w.tip()).round()))?;
                let body = self.wound(s, TOOTH, &f, rows)?;
                let (a, rk) = (w.apart(), w.apart() - w.tip2() / 2.0);
                let edge = (rk * rk - (a - out).powi(2)).max(0.0).sqrt();
                // the throat runs around the worm until it meets the rim
                let (h, r) = if edge < b { (edge, out) } else { (b, a - (rk * rk - b * b).max(0.0).sqrt()) };
                let bow = -((h / rk).min(1.0).asin() / 2.0).tan();
                let mut row = vec![(1, d / 2.0, -b, 0.0), (2, r, -b, 0.0)];
                if edge < b { row.push((3, r, -h, bow)); } else { row[1].3 = bow; }
                row.push((4, r, h, 0.0));
                if edge < b { row.push((5, r, b, 0.0)); }
                row.push((6, d / 2.0, b, 0.0));
                let blank = self.turned(s, BORE, &f, &row)?;
                self.both(s, blank, body, BoolOp::Intersection)?
            }
            Form::Plate => {
                if g.pegs.is_empty() { return no(say!("There is no pin on it")); }
                let (mut lo, mut hi) = (Point2::new(f64::INFINITY, f64::INFINITY), Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
                let rim = z.rim.max(0.5);
                for p in &g.pegs { let (r, far) = (p.d / 2.0 + rim, if p.along { p.l } else { 0.0 }); lo = lo.min(Point2::new(p.at[0] - if p.along { 0.0 } else { r }, p.at[1] - r)); hi = hi.max(Point2::new(p.at[0] + if p.along { far } else { r }, p.at[1] + r)); }
                let size = hi - lo;
                let r = g.pegs.iter().filter(|p| !p.along).map(|p| p.d / 2.0 + rim).fold(f64::INFINITY, f64::min).min(0.5 * size.x.min(size.y) - 1e-3).min(20.0);
                // pins around a middle sit on a round plate, others on a long one
                let arm = g.pegs.len() > 2 && !g.pegs.iter().any(|p| p.along);
                let (shape, mid) = if arm { let far = g.pegs.iter().map(|p| p.at[0].hypot(p.at[1]) + p.d / 2.0 + rim).fold(0.0, f64::max); (Shape { outer: circle(far, 1, true), holes: if z.bore > 0.0 { vec![circle(z.bore / 2.0, HOLE, false)] } else { vec![] } }, Point2::ZERO) } else { (Shape::rect(Point2::ZERO, size.x, size.y, r), lo.lerp(hi, 0.5)) };
                let base = f.with_origin(f.to_world(Vec3::new(mid.x, mid.y, 0.0)));
                let mut body = self.bar(s, 0, base, &shape, -z.wide, 0.0)?;
                for (i, p) in g.pegs.iter().enumerate() {
                    let k = MORE + 1 + 2 * i as u32;
                    let at = f.to_world(Vec3::new(p.at[0], p.at[1], p.at[2]));
                    if p.along {
                        // a block that reaches up around the pin, and the pin lies in front of it
                        let (w, top) = (p.d / 2.0 + rim, p.at[2]);
                        let foot = f.with_origin(f.to_world(Vec3::new(p.at[0] + rim / 2.0, p.at[1], 0.0)));
                        let block = self.bar(s, k, foot, &Shape::rect(Point2::ZERO, rim, 2.0 * w, 0.0), -z.wide / 2.0, top + w)?;
                        body = self.both(s, body, block, BoolOp::Union)?;
                        let Some(lie) = Frame::new(at, f.x(), f.y()) else { return no(say!("The place is not a number")) };
                        let pin = self.bar(s, k + 1, lie, &Shape::circle(Point2::ZERO, p.d), rim / 2.0, p.l)?;
                        body = self.both(s, body, pin, BoolOp::Union)?;
                    } else {
                        let pin = self.bar(s, k, f.with_origin(at), &Shape::circle(Point2::ZERO, p.d), -z.wide / 2.0 - p.at[2].max(0.0), p.l)?;
                        body = self.both(s, body, pin, BoolOp::Union)?;
                    }
                }
                body
            }
        };
        self.settle(s.id, vec![], vec![made])
    }
    fn drilled(&mut self, s: &Step, f: &Frame, body: Made, d: f64, (lo, hi): (f64, f64)) -> Do<Made> {
        let tool = self.bar(s, BORE, *f, &Shape::circle(Point2::ZERO, d), lo - 1.0, hi + 1.0)?;
        self.both(s, body, tool, BoolOp::Difference)
    }
    fn both(&mut self, s: &Step, body: Made, tool: Made, op: BoolOp) -> Do<Made> {
        let n = self.eng.own(s.id, MORE);
        self.one(Mix::new("gears").int(op as u32).key(body.key).key(tool.key).int(n).done(), n, |cx| {
            let mut l = Occt.boolean(cx, op, &[&body.body], &[&tool.body])?;
            if l.len() == 1 { Ok(l.remove(0)) } else { Err(kern_script::kernel::KernelError::failed("the gear fell apart")) }
        })
    }
}
