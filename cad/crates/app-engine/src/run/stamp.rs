//! What a punch presses into a sheet. Every form is one wall as thick as the sheet, led along its border: pulled along its straight sides and
//! turned round its ends. So it is hollow from behind, as it comes from the press.
use super::metal::{Go, Prism, ribbon};
use super::*;
use crate::metal::{Metal, area, points};
use app_doc::metal::{Press, Stamp};
use kern_math::Vec2;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// A part of a form: a section in the plane across its length, pulled from one place to another, or turned about an upright line.
enum Part3 { Pull(Shape, f64, f64), Turn(Shape, Point2, f64) }
/// A form in its own place: x along it, z up to where it rises, the sheet from -t to 0.
struct Form3 { outline: Shape, parts: Vec<Part3>, /** How wide the hole in it is. */ bore: Option<f64> }

/// A wall that goes up by `h` while it goes on by `run`, with two equal bends: their angle and the straight piece between them.
fn rise(run: f64, h: f64, c: f64) -> Option<(f64, f64)> {
    let l2 = run * run + h * h - 2.0 * h * c;
    if l2 < 0.0 || h <= 0.0 { return None; }
    let w = run.atan2(c - h) - (c / run.hypot(c - h)).clamp(-1.0, 1.0).acos();
    (w > 1e-3 && w < FRAC_PI_2 + 1e-9).then(|| (w, l2.sqrt()))
}
/// A steep wall for a field: its angle, its straight piece, and how far it goes on.
fn steep(h: f64, c: f64) -> (f64, f64, f64) {
    let w = 65f64.to_radians();
    let l = (h - c * (1.0 - w.cos())) / w.sin();
    let (w, l) = if l >= 0.0 { (w, l) } else { ((1.0 - h / c).acos(), 0.0) };
    (w, l, c * w.sin() + l * w.cos())
}
/// The section of a collar around a hole, its wall `w` thick. The axis is at 0.
fn collar(bore: f64, w: f64, r: f64, h: f64, t: f64) -> Shape {
    let p = Point2::new;
    let (c, low) = (-(bore + w + r), r - t + w);
    closed(vec![arc(p(c, -t), p(-bore, low), p(c, low), true), Piece::Line { a: p(-bore, low), b: p(-bore, h) }, Piece::Line { a: p(-bore, h), b: p(-bore - w, h) }, Piece::Line { a: p(-bore - w, h), b: p(-bore - w, r) }, arc(p(-bore - w, r), p(c, 0.0), p(c, r), false), Piece::Line { a: p(c, 0.0), b: p(c, -t) }])
}
/// The radius of the hole that is cut first, so that what comes out of it is all of the form. Less than nothing if it never is enough.
fn left(big: f64, side: &Shape, t: f64) -> f64 {
    let q = points(&side.outer.iter().map(|p| crate::metal::Bit::One(p.1.clone())).collect::<Vec<_>>(), 1e-4);
    let v = (0..q.len()).map(|i| { let (a, b) = (q[i], q[(i + 1) % q.len()]); a.cross(b) * (a.x + b.x) / 6.0 }).sum::<f64>().abs() * TAU;
    let a = big * big - v / (PI * t);
    a.abs().sqrt() * a.signum()
}
fn arc(a: Point2, b: Point2, c: Point2, left: bool) -> Piece { Piece::Arc { a, b, c, r: a.dist(c), left, full: false } }
fn closed(l: Vec<Piece>) -> Shape { Shape { outer: l.into_iter().filter(|p| p.start().dist(p.end()) > 1e-9).zip(1..).map(|(p, n)| (n, p)).collect(), holes: vec![] } }

impl Run<'_> {
    /// The smallest and usual sizes are told where a form cannot be made.
    fn form(&self, id: u32, q: &Stamp, t: f64) -> Do<Form3> {
        let r = match &q.r { Some(r) => self.size(id, "r", r, 0.5 * t)?, None => 0.5 * t };
        let c = 2.0 * r + t;
        let p = Point2::new;
        let half = |v: f64| (v * 2.0).ceil() / 2.0;
        let set = |why: Said, k: &'static str, v: f64| -> Stop { Fault::new(why).fix(say!("Use {}", mm(v)), Mend::Set(at(id, k), v)).into() };
        let wall = |y: f64, moves: &[(f64, f64)]| { let m: Vec<(u32, Go)> = moves.iter().enumerate().map(|(i, (w, l))| (i as u32 + 1, if *w == 0.0 { Go::Line(*l) } else { Go::Arc(*w, *l) })).filter(|g| !matches!(g.1, Go::Line(l) if l < 1e-9)).collect(); ribbon(p(y, 0.0), Vec2::new(1.0, 0.0), &m, t, false).0 };
        if matches!(q.press, Press::Dimple | Press::Collar) {
            let d = self.size(id, "d", &q.d, 4.3)?;
            if q.press == Press::Collar {
                let h = self.size(id, "h", &q.h, 2.0 * t)?;
                if h < r + 0.1 * t { return Err(set(say!("A collar of {} ends within its own bend", mm(h)), "h", half(r + 0.5 * t))); }
                // the metal comes out of the hole, and there is only so much of it: the wall gets thinner, down to half of the sheet
                let (big, side) = (0..=10).map(|i| { let w = t * (1.0 - 0.05 * i as f64); (0.5 * d + w + r, collar(0.5 * d, w, r, h, t)) }).find(|(big, side)| left(*big, side, t) >= 0.25 * d).unwrap_or_else(|| (0.5 * d + 0.5 * t + r, collar(0.5 * d, 0.5 * t, r, h, t)));
                return Ok(Form3 { outline: Shape::circle(Point2::ZERO, 2.0 * big), parts: vec![Part3::Turn(side, Point2::ZERO, TAU)], bore: Some(d) });
            }
            let w = self.size(id, "w", &q.w, 2.0 * d)?;
            let lean = (r + t) * (0.5 * FRAC_PI_4).tan();
            let l = (w - d) * std::f64::consts::FRAC_1_SQRT_2 - lean;
            if l < 0.05 * t { return Err(set(say!("The cone is too short to be pressed: {} at its wide end and {} at its hole", mm(w), mm(d)), "w", half(d + 1.5 * lean + 0.5 * t))); }
            let big = 0.5 * w + lean;
            return Ok(Form3 { outline: Shape::circle(Point2::ZERO, 2.0 * big), parts: vec![Part3::Turn(wall(-big, &[(FRAC_PI_4, r), (0.0, l)]), Point2::ZERO, TAU)], bore: Some(d) });
        }
        let (l, w, h) = (self.size(id, "l", &q.l, 40.0)?, self.size(id, "w", &q.w, 10.0)?, self.size(id, "h", &q.h, 2.5 * t)?);
        if matches!(q.press, Press::Louver | Press::Bridge) && h < t + 0.1 * t { return Err(set(say!("A height of {} leaves no opening in a sheet of {}", mm(h), mm(t)), "h", half(2.5 * t))); }
        match q.press {
            Press::Louver => {
                let (a, s) = rise(w, h, c).ok_or_else(|| set(say!("A louver of {} cannot rise by {} with a radius of {}", mm(w), mm(h), mm(r)), "w", half(2.0 * h.max(c))))?;
                if l < 2.0 * w + 0.1 * t { return Err(set(say!("Both ends are as long as it is wide, so it needs more than {}", mm(2.0 * w)), "l", half(2.0 * w + w))); }
                let (x, y) = (0.5 * l, 0.5 * w);
                let outline = closed(vec![Piece::Line { a: p(x, y), b: p(-x, y) }, arc(p(-x, y), p(w - x, -y), p(w - x, y), true), Piece::Line { a: p(w - x, -y), b: p(x - w, -y) }, arc(p(x - w, -y), p(x, y), p(x - w, y), true)]);
                let one = wall(-y, &[(a, r), (0.0, s), (-a, r + t)]);
                Ok(Form3 { outline, parts: vec![Part3::Pull(one.clone(), w - x, x - w), Part3::Turn(one.clone(), p(x - w, y), FRAC_PI_2), Part3::Turn(one, p(w - x, y), -FRAC_PI_2)], bore: None })
            }
            Press::Bridge => {
                let (a, s, run) = steep(h, c);
                let top = l - 2.0 * run;
                if top < 0.5 * t { return Err(set(say!("It needs {} for both of its slopes alone", mm((2.0 * run * 10.0).ceil() / 10.0)), "l", half(2.0 * run + 2.0 * t))); }
                // seen from the side: pulled along its width, so the section lies the other way round
                let side = ribbon(p(-0.5 * l, 0.0), Vec2::new(1.0, 0.0), &[(1, Go::Arc(a, r)), (2, Go::Line(s)), (3, Go::Arc(-a, r + t)), (4, Go::Line(top)), (5, Go::Arc(-a, r + t)), (6, Go::Line(s)), (7, Go::Arc(a, r))].into_iter().filter(|g| !matches!(g.1, Go::Line(l) if l < 1e-9)).collect::<Vec<_>>(), t, false).0;
                Ok(Form3 { outline: Shape::rect(Point2::ZERO, l, w, 0.0), parts: vec![Part3::Pull(side, f64::NAN, w)], bore: None })
            }
            _ => {
                let (long, wide) = (l.max(w), l.min(w));
                let moves = if q.press == Press::Bead {
                    let (a, s) = rise(0.5 * wide, h, c).ok_or_else(|| set(say!("A bead of {} cannot rise by {} with a radius of {}", mm(wide), mm(h), mm(r)), if w <= l { "w" } else { "l" }, half(4.0 * h.max(c))))?;
                    vec![(a, r), (0.0, s), (-a, r + t)]
                } else {
                    let (a, s, run) = steep(h, c);
                    let top = 0.5 * wide - run;
                    if top < 0.25 * t { return Err(set(say!("Its sides alone need {}", mm((2.0 * run * 10.0).ceil() / 10.0)), if w <= l { "w" } else { "l" }, half(2.0 * run + 2.0 * t))); }
                    vec![(a, r), (0.0, s), (-a, r + t), (0.0, top)]
                };
                let side = wall(-0.5 * wide, &moves);
                let x = 0.5 * (long - wide);
                let mut parts = vec![];
                if x < 1e-6 { parts.push(Part3::Turn(side, Point2::ZERO, TAU)); } else {
                    let mut both = moves.clone();
                    both.extend(moves.iter().rev());
                    // what is flat in the middle is one piece
                    if let Some(i) = (1..both.len()).find(|i| both[*i].0 == 0.0 && both[i - 1].0 == 0.0) { both[i - 1].1 += both[i].1; both.remove(i); }
                    parts.extend([Part3::Pull(wall(-0.5 * wide, &both), -x, x), Part3::Turn(side.clone(), p(x, 0.0), PI), Part3::Turn(side, p(-x, 0.0), -PI)]);
                }
                let outline = if x < 1e-6 { Shape::circle(Point2::ZERO, wide) } else { Shape::slot(Point2::ZERO, 2.0 * x, wide) };
                Ok(Form3 { outline, parts, bore: None })
            }
        }
    }
    fn part3(&self, f: u32, q: &Part3) -> Do<Made> {
        let side = |x: f64, y: f64| Frame::new(Vec3::new(x, y, 0.0), Vec3::X, Vec3::Y).unwrap_or(Frame::WORLD);
        match q {
            Part3::Pull(s, a, b) if a.is_nan() => { let frame = Frame::new(Vec3::ZERO, -Vec3::Y, Vec3::X).unwrap_or(Frame::WORLD); self.prism(f, &Prism { frame, shape: s.clone(), lo: -0.5 * b, hi: 0.5 * b, how: Blend::Join }) }
            Part3::Pull(s, a, b) => self.prism(f, &Prism { frame: side(0.0, 0.0), shape: s.clone(), lo: *a, hi: *b, how: Blend::Join }),
            Part3::Turn(s, m, w) => {
                let frame = side(m.x, 0.0);
                let (o, axis) = (Vec3::new(m.x, m.y, 0.0), if *w < 0.0 { -Vec3::Z } else { Vec3::Z });
                self.one(s.mix(Mix::new("spin").frame(&frame).vec(o).vec(axis).num(w.abs()).int(f)).done(), f, |cx| Occt.revolve(cx, &s.profile(frame), o, axis, w.abs()))
            }
        }
    }

    pub(super) fn stamp(&mut self, s: &Step, q: &Stamp) -> Do<()> {
        let drawn = if q.of == 0 { None } else { Some(self.flat(q.of)?) };
        let frame = match &drawn { Some(f) => f.frame, None => self.frame(&q.on)? };
        self.did.frame = Some(frame);
        if self.bodies.is_empty() { return no(say!("There is no sheet yet to press it into")); }
        let mut mid: Vec<(Point2, u32)> = vec![];
        if let Some(f) = &drawn {
            let l = if q.dots.is_empty() { points::usual(&f.plan) } else { q.dots.iter().filter_map(|n| Some(points::Dot { no: *n, p: points::at(&f.plan, *n)? })).collect() };
            if l.is_empty() { return no(say!("Its sketch has no points. Draw points or circles where the forms should be")); }
            for d in l { if !mid.iter().any(|m| m.0.dist(d.p) < 1e-6) { mid.push((d.p, d.no.0 << 2 | d.no.1)); } }
        } else {
            if q.spots.is_empty() { return no(say!("Click on the sheet where it should be")); }
            for (i, p) in q.spots.iter().enumerate() { mid.push((Point2::new(self.num(&p.x)?, self.num(&p.y)?), number(i))); }
        }
        self.did.spots = mid.iter().map(|m| m.0).collect();
        let world = |p: Point2| frame.to_world(Vec3::new(p.x, p.y, 0.0));
        // the sheet under the first one
        let (at0, z) = (world(mid[0].0), frame.z());
        let (mut hit, mut skin) = (None, false);
        for (b, body) in self.bodies.iter().enumerate() {
            for (f, l) in lies(&body.body)?.iter().enumerate() {
                let Sits::Plane { o, n } = l.sits else { continue };
                if n.cross(z).norm() > 1e-6 || (at0 - o).dot(n).abs() > 1e-5 { continue; }
                let on = self.border(b, f, at0, frame.x(), frame.x().cross(n))?.has(0.0, 1e-7);
                if body.body.sheet { skin |= on; continue; }
                let known = self.metals.get(&body.id).map(|m| m.t);
                let Some(t) = Self::thick(lies(&body.body)?, f).filter(|t| known.is_none_or(|k| (k - t).abs() < 1e-5)) else { continue };
                if on { hit = Some((b, n, t)); }
            }
        }
        let Some((b, n, t)) = hit else { return no(if skin { crate::metal::SKIN } else { say!("It does not lie on a sheet. Put it on a flat face of the sheet") }) };
        let m: Metal = self.metal_of(b, Some(t))?;
        let form = self.form(s.id, q, t)?;
        // a dimple goes into the sheet, everything else comes out of it
        let up = if q.flip != (q.press == Press::Dimple) { -z } else { z };
        let lift = if up.dot(n) > 0.0 { 0.0 } else { t };
        let turn = self.num(&q.turn)?.to_radians();
        let x = frame.x() * turn.cos() + frame.y() * turn.sin();
        // one in its own place, then the others like it
        let own = self.eng.own(s.id, u32::MAX >> 1);
        let parts = form.parts.par_iter().map(|p| self.part3(own, p)).collect::<Do<Vec<_>>>()?;
        let one = if let [one] = &parts[..] { one.clone() } else {
            let key = parts.iter().fold(Mix::new("form"), |m, p| m.key(p.key)).int(own).done();
            self.one(key, own, |cx| Ok(Occt.boolean(cx, BoolOp::Union, &[&parts[0].body], &parts[1..].iter().map(|p| &p.body).collect::<Vec<_>>())?.swap_remove(0)))?
        };
        self.know_pieces(own, std::slice::from_ref(&one))?;
        let as_it_is = self.knows[&own].clone();
        let margin = 0.1 * t;
        let hole = Prism { frame: Frame::WORLD, shape: form.outline.clone(), lo: -t - margin, hi: margin, how: Blend::Cut };
        let mut tools: Vec<(Made, Made)> = vec![];
        for (p, no) in &mid {
            let place = Frame::new(world(*p) + up * lift, up, x).ok_or_else(|| Fault::new(say!("It has no direction")))?;
            let (cut, add) = (self.eng.own(s.id, 2 * no), self.eng.own(s.id, 2 * no + 1));
            let go = Transform::from_frame(&place);
            self.know(add, Knows::Copy { of: as_it_is.clone(), back: go.inverse() });
            let hole = Prism { frame: place, ..hole.clone() };
            let (lines, caps) = Self::caps(std::slice::from_ref(&hole.shape));
            self.know(cut, Knows::Pull { frame: place, lines, caps, lo: hole.lo, hi: hole.hi });
            tools.push((self.prism(cut, &hole)?, self.moved(&one, &go, &[(own, add)])?));
        }
        let (gone, new): (Vec<Made>, Vec<Made>) = tools.into_iter().unzip();
        let is = Made { body: self.bodies[b].body.clone(), key: self.bodies[b].key };
        let step = |run: &Self, is: &Made, l: &[Made], op: BoolOp| -> Do<Vec<Made>> { let key = l.iter().fold(Mix::new("stamp").text(if op == BoolOp::Union { "join" } else { "cut" }).key(is.key), |m, t| m.key(t.key)).int(own).done(); run.op(key, own, |cx| Occt.boolean(cx, op, &[&is.body], &l.iter().map(|t| &t.body).collect::<Vec<_>>())) };
        let cut = step(self, &is, &gone, BoolOp::Difference)?;
        let [left] = &cut[..] else { return no(if cut.is_empty() { say!("Nothing would be left of the sheet") } else { say!("It would cut the sheet in pieces") }) };
        let flat = area(&points(&form.outline.outer.iter().map(|p| crate::metal::Bit::One(p.1.clone())).collect::<Vec<_>>(), 1e-4)) * t * mid.len() as f64;
        let size = |b: &Body| -> Do<f64> { Ok(b.mass()?.volume) };
        if (size(&is.body)? - size(&left.body)? - flat).abs() > 2e-3 * flat { return no(if mid.len() > 1 { say!("One of them runs into another one, into an opening or a bend, or over the border of the sheet") } else { say!("It runs into an opening or a bend, or over the border of the sheet. Make it smaller or put it elsewhere") }); }
        let out = step(self, left, &new, BoolOp::Union)?;
        if out.len() != 1 { return no(say!("It does not hold together with the sheet")); }
        let want = size(&left.body)? + size(&one.body)? * mid.len() as f64;
        if want - size(&out[0].body)? > 1e-4 * want { return no(say!("It runs into something that stands on the sheet")); }
        if let Some(d) = form.bore {
            // as much metal as there is: what stands up has to come out of the hole
            let pilot = flat / (t * mid.len() as f64) - size(&one.body)? / t;
            if pilot < 0.25 * PI * (0.49 * d) * (0.49 * d) && q.press == Press::Collar { self.remark(Fault::new(say!("There is not enough metal in the hole for so high a collar. It would tear, so make it lower or wider"))); }
        }
        let id = self.bodies[b].id;
        self.did.met.extend([(Blend::Cut, vec![id]), (Blend::Join, vec![id])]);
        for (l, how) in [(gone, Blend::Cut), (new, Blend::Join)] { self.tools.entry(s.id).or_default().extend(l.into_iter().map(|t| Tool { body: t.body, key: t.key, how: how.clone() })); }
        self.metals.entry(id).or_insert(m);
        self.settle(s.id, vec![(b, out)], vec![])
    }
}
