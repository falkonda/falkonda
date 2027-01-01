//! Free curves: splines, ellipses and conics. What is seen while one is drawn is made the same way as the curve itself.
use ecad_say::{Said, say};
use super::*;
use app_doc::app_sketch::Made;

/// A conic at this fullness between two sides of a corner is a quarter of an ellipse, or of a circle if both sides are equal and square.
const QUARTER: f64 = std::f64::consts::SQRT_2 - 1.0;
pub const FULL: Said = say!("Fullness");
pub const FULL_FROM: f64 = 0.01;
pub const FULL_TO: f64 = 0.99;

/// The curve that a shape would be, on a sheet of its own.
fn trial(f: impl FnOnce(&mut Sketch) -> Result<Made, Refusal>) -> Option<Piece> { let mut t = Sketch::new(); let m = f(&mut t).ok()?; t.piece(*m.ents.first()?) }
/// Where the straight way out of an end runs, if just one line or curve ends there.
fn way_out(c: &Ctx<'_>, e: &Post) -> Option<Vec2> { leave(c.sk, e.prev?, e.n?) }
fn to_line(p: Point2, o: Point2, d: Vec2) -> f64 { d.cross(p - o).abs() }

impl Drawer {
    /// A curve that takes point after point until it is told to end. What was clicked is kept then.
    pub fn grows(&self) -> bool { self.what == What::Spline && self.begun() }

    fn part_done(&self) -> bool { self.what == What::Ellipse && self.pts.len() > 2 }
    /// Half as wide as the ellipse is, once that is known.
    fn half(&self) -> f64 { if let [c, _, b, ..] = &self.pts[..] { c.p.dist(b.p) } else { self.cur.as_ref().map_or(0.0, |q| q.r) } }
    /// Where a place is on the ellipse, as an angle.
    fn round_at(&self, p: Point2) -> f64 {
        let [c, a, ..] = &self.pts[..] else { return 0.0 };
        let (u, l) = (ahead(c.p, a.p), c.p.dist(a.p).max(1e-12));
        let d = p - c.p;
        (d.dot(u.perp()) / self.half().max(1e-12)).atan2(d.dot(u) / l)
    }
    fn oval_at(&self, w: f64) -> Point2 {
        let [c, a, ..] = &self.pts[..] else { return Point2::ZERO };
        c.p + (a.p - c.p) * w.cos() + ahead(c.p, a.p).perp() * (self.half() * w.sin())
    }

    // ---- looking ----
    pub(super) fn look_spline(&mut self, c: &Ctx<'_>, p: Pt, alt: bool) -> Cur {
        if let Some(a) = self.pts.first().filter(|_| self.pts.len() > 2) && (c.f.px(a.p) - p).len() < 9.0 { return Cur { again: true, ..Cur::from(Snap { say: say!("Closes the curve"), ..Snap::from(a.p) }) }; }
        c.aim(p, alt, Aim::Point).into()
    }
    pub(super) fn look_ellipse(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, m: Point2) -> Cur {
        let at = c.f.mm(p);
        match self.pts.len() {
            1 => {
                let Some(l) = self.lock(0) else { return c.aim(p, alt, Aim::Line(m, None)).into() };
                let p = c.led(p, m, pt(40.0, 0.0));
                let (at, s) = (c.f.mm(p), c.aim(p, alt, Aim::Line(m, None)));
                let cons: Vec<Hold> = s.cons.iter().copied().filter(dir_rule).collect();
                let d = ahead(m, if cons.is_empty() { at } else { s.p });
                Snap { say: if cons.is_empty() { Said::default() } else { s.say.clone() }, cons, ..Snap::from(m + d * l) }.into()
            }
            2 => {
                let l = Piece::Line { a: m, b: self.pts[1].p }.left_of(at).abs();
                let r = self.lock(0).unwrap_or(if alt { l } else { c.round(l) });
                let n = ahead(m, self.pts[1].p).perp();
                Cur { r, ..Cur::from(bare(m + n * if n.dot(at - m) < 0.0 { -r } else { r })) }
            }
            n => {
                let q = self.round_at(at);
                // which way round it goes is what the hand does
                if n > 3 { let d = q - self.turned.0; self.turned = (q, (self.turned.1 + d - 2.0 * PI * (d / (2.0 * PI)).round()).clamp(-2.0 * PI, 2.0 * PI)); }
                // at its tips it stops by itself
                let tip = self.oval_at((q / FRAC_PI_2).round() * FRAC_PI_2);
                let on_tip = !alt && (c.f.px(tip) - p).len() < 8.0;
                let q = if on_tip { tip } else { self.oval_at(q) };
                // a point that lies on it is taken
                let s = c.aim(p, alt, Aim::Point);
                if s.join.is_some() && s.p.dist(self.oval_at(self.round_at(s.p))) < 1e-3 * c.f.u.max(1e-3) { s.into() } else { Snap { say: if on_tip { say!("On its axis") } else { Said::default() }, ..bare(q) }.into() }
            }
        }
    }
    pub(super) fn look_conic(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, a: &Post) -> Cur {
        let (at, u) = (c.f.mm(p), c.f.u);
        let Some(b) = self.pts.get(1).cloned() else {
            let Some(l) = self.lock(0) else { return c.aim(p, alt, Aim::Arc(a.p)).into() };
            let s = c.aim(c.led(p, a.p, pt(40.0, 0.0)), alt, Aim::Arc(a.p));
            return Snap::from(a.p + ahead(a.p, s.p) * l).into();
        };
        let Some(tip) = self.pts.get(2).map(|t| t.p) else {
            let flat = |q: Point2| (Piece::Line { a: a.p, b: b.p }).left_of(q).abs() < 3.0 * u;
            let (x, y) = (way_out(c, a), way_out(c, &b));
            if !alt {
                // where it leaves both ends smoothly, or one of them
                if let (Some(d), Some(e)) = (x, y) && d.cross(e).abs() > 1e-6 {
                    let k = d.cross(e);
                    let (s, t) = ((b.p - a.p).cross(e) / k, (b.p - a.p).cross(d) / k);
                    let q = a.p + d * s;
                    if s > 0.0 && t > 0.0 && q.dist(at) < 14.0 * u && !flat(q) { return Snap { say: say!("Smooth at both ends"), ..bare(q) }.into(); }
                }
                for (o, d) in [(a.p, x), (b.p, y)] {
                    let Some(d) = d else { continue };
                    let q = o + d * (at - o).dot(d);
                    if (at - o).dot(d) > 0.0 && q.dist(at) < 8.0 * u && !flat(q) { return Snap { say: say!("Tangent"), ..bare(q) }.into(); }
                }
            }
            let s = c.aim(p, alt, Aim::Point);
            return if flat(s.p) { Snap { say: say!("Pull it to a side"), ..bare(s.p) }.into() } else { s.into() };
        };
        let m = mid(a.p, b.p);
        let way = tip - m;
        let mut r = ((at - m).dot(way) / way.norm2()).clamp(0.05, 0.95);
        if let Some(v) = self.lock(0) { r = v.clamp(FULL_FROM, FULL_TO); } else if !alt {
            let near = |v: f64| (r - v).abs() * way.norm() < 7.0 * u;
            r = if near(0.5) { 0.5 } else if near(QUARTER) { QUARTER } else { (r * 100.0).round() / 100.0 };
        }
        let say = if (r - 0.5).abs() < 1e-9 { say!("Parabola") } else if (r - QUARTER).abs() < 1e-4 { say!("A quarter of an ellipse") } else if r < 0.5 { say!("Part of an ellipse") } else { say!("Hyperbola") };
        Cur { r, ..Cur::from(Snap { say, ..bare(m + way * r) }) }
    }

    // ---- taking a place ----
    /// One more place for a free curve. The first one is taken already.
    pub(super) fn take_free(&mut self, c: &Ctx<'_>, cur: &Cur) -> Taken {
        let (u, h, n) = (c.f.u, c.h, self.pts.len());
        let first = self.pts[0].p;
        let next = |d: &mut Self, cur: &Cur| { let lock = d.locked(0); let post = Post { lock, ..d.post(c, cur) }; d.pts.push(post); d.stage(h); Taken::On };
        let made = match (self.what, n) {
            (What::Spline, _) => {
                if cur.again { return self.finish(c, true); }
                if self.pts[n - 1].p.dist(cur.s.p) < 2.5 * u { return if self.first { Taken::On } else { self.finish(c, false) }; }
                if cur.s.join.is_some() && self.pts.iter().any(|p| p.n == cur.s.join) { return Taken::No(say!("The curve runs through this point already.")); }
                return next(self, cur);
            }
            (What::Ellipse | What::Conic, 1) => { if cur.s.p.dist(first) < 3.0 * u { return self.too_near(h); } return next(self, cur); }
            (What::Ellipse, 2) => {
                if cur.r < 1.5 * u && self.lock(0).is_none() || cur.r <= 0.0 { return Taken::On; }
                if c.h.part { return next(self, cur); }
                self.take_ellipse(c, None)
            }
            (What::Ellipse, 3) => { self.turned = (self.round_at(cur.s.p), 0.0); return next(self, cur); }
            (What::Ellipse, _) => { if self.pts[3].p.dist(cur.s.p) < 2.0 * u { return Taken::On; } self.take_ellipse(c, Some(cur)) }
            (_, 2) => { if (Piece::Line { a: first, b: self.pts[1].p }).left_of(cur.s.p).abs() < 3.0 * u { return Taken::On; } return next(self, cur); }
            _ => self.take_conic(c, cur.r),
        };
        match made { Ok((sk, fresh, say)) => { self.clear(h); Taken::Made { sk, fresh, say } } Err(r) => Taken::No(r.why) }
    }
    /// Ends a spline: it goes through what was clicked. With a single point there is nothing to keep.
    pub fn finish(&mut self, c: &Ctx<'_>, closed: bool) -> Taken {
        if self.pts.len() < 2 { self.clear(c.h); self.again(c); return Taken::On; }
        let made = (|| -> Result<_, Refusal> {
            let (mut sk, mut ids, mut at) = (c.sk.clone(), vec![], vec![]);
            for p in &self.pts { let r = sk.place(&p.s, None, c.help)?; ids.extend(r.cons); at.push(Place::Point(r.p)); }
            let m = if c.h.pulled { sk.spline_pulled(&at, 3, closed)? } else { sk.spline(&at, closed)? };
            let Some(id) = m.ents.first().copied() else { return Err(Refusal::default()) };
            // what nearly runs on smoothly is meant to
            if !closed && let (Some(a), Some(b), Some(g)) = (self.pts.first(), self.pts.last(), sk.piece(id)) {
                for (e, d) in [(a, g.at(0.0).1), (b, -g.at(1.0).1)] { if let (Some(w), Some(o)) = (way_out(c, e), e.prev) && w.dot(d) > 0.98 && let Ok(x) = sk.add(ConKind::Tangent(o, id)) { ids.push(x.id()); } }
            }
            make_help(&mut sk, &[id], c.help);
            Ok((sk, ids))
        })();
        match made { Ok((sk, fresh)) => { self.clear(c.h); Taken::Made { sk, fresh, say: None } } Err(r) => Taken::No(r.why) }
    }
    fn take_ellipse(&mut self, c: &Ctx<'_>, to: Option<&Cur>) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let Some([o, a]) = self.pts.get(..2).map(|l| [l[0].clone(), l[1].clone()]) else { return Err(Refusal::default()) };
        let (p, mut ids) = self.centre(c, &mut sk, &o, &mut say)?;
        let (half, width) = (self.half(), if self.part_done() { self.pts[2].lock.clone() } else { self.locked(0) });
        let end: Place = a.s.join.map_or(a.p.into(), Into::into);
        let m = match to {
            None => sk.ellipse(p, end, half)?,
            Some(q) => { let l = [self.pts[3].p, q.s.p]; let [s, t] = if self.turned.1 < 0.0 { [l[1], l[0]] } else { l }; sk.ellipse_arc(p, end, half, s, t)? }
        };
        make_help(&mut sk, &m.ents[..1], c.help);
        if let [_, x, y, ..] = m.ents[..] {
            ids.extend(sk.hold(&a.s.cons, m.pts[1], Some(x)));
            tie(&mut sk, &a.lock, ConKind::Len(x), say!("Half length"), &mut say);
            tie(&mut sk, &width, ConKind::Len(y), say!("Half width"), &mut say);
        }
        // its ends hold on to points that lie there
        if let (Some(q), Some(g)) = (to, m.ents.first().and_then(|e| sk.entity(*e)).and_then(|e| e.ends())) {
            for j in [self.pts[3].s.join, q.s.join].into_iter().flatten() {
                let Some(at) = sk.point(j) else { continue };
                if let Some(e) = g.into_iter().find(|e| *e != j && sk.point(*e).is_some_and(|x| x.dist(at) < 1e-2)) && let Ok(x) = sk.add(ConKind::Together(e, j)) { ids.push(x.id()); }
            }
        }
        Ok((sk, ids, say))
    }
    fn take_conic(&mut self, c: &Ctx<'_>, full: f64) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say, mut ids, mut at) = (c.sk.clone(), None, vec![], vec![]);
        for p in &self.pts { let r = sk.place(&p.s, None, c.help)?; ids.extend(r.cons); at.push(r.p); }
        let [a, b, tip] = at[..] else { return Err(Refusal::default()) };
        let m = sk.conic(a, tip, b, full)?;
        make_help(&mut sk, &m.ents, c.help);
        let Some(id) = m.ents.first().copied() else { return Err(Refusal::default()) };
        let t = self.pts[2].p;
        for e in &self.pts[..2] { if let (Some(w), Some(o)) = (way_out(c, e), e.prev) && to_line(t, e.p, w) < 1e-6 * (1.0 + t.dist(e.p)) && let Ok(x) = sk.add(ConKind::Tangent(o, id)) { ids.push(x.id()); } }
        tie(&mut sk, &self.pts[1].lock, ConKind::Dist { p: a, q: b, along: None }, say!("Distance"), &mut say);
        Ok((sk, ids, say))
    }

    // ---- how it looks ----
    /// The curve as it would be with the pointer where it is, and the points that pull it.
    fn would(&self, h: &Habits) -> (Option<Piece>, Vec<Point2>) {
        let Some(q) = &self.cur else { return (None, vec![]) };
        let mut l: Vec<Point2> = self.pts.iter().map(|p| p.p).collect();
        match (self.what, l.len()) {
            (What::Spline, _) => {
                if !q.again && l.last().is_none_or(|e| e.dist(q.s.p) > 1e-9) { l.push(q.s.p); }
                let at: Vec<Place> = l.iter().map(|p| (*p).into()).collect();
                let g = trial(|t| if h.pulled { t.spline_pulled(&at, 3, q.again) } else { t.spline(&at, q.again) });
                if !h.pulled { l.clear(); } else if q.again { l.push(l[0]); }
                (g, l)
            }
            (What::Ellipse, 2 | 3) => (trial(|t| t.ellipse(l[0], l[1], self.half())), vec![]),
            (What::Ellipse, 4) => { let e = if self.turned.1 < 0.0 { [q.s.p, l[3]] } else { [l[3], q.s.p] }; (trial(|t| t.ellipse_arc(l[0], l[1], self.half(), e[0], e[1])), vec![]) }
            (What::Conic, 2) => (trial(|t| t.conic(l[0], q.s.p, l[1], 0.5)), vec![l[0], q.s.p, l[1]]),
            (What::Conic, 3) => (trial(|t| t.conic(l[0], l[2], l[1], q.r)), vec![l[0], l[2], l[1]]),
            _ => (None, vec![]),
        }
    }
    pub(super) fn paint_free(&self, c: &Ctx<'_>, t: T, out: &mut Inks) {
        let (f, Some(q)) = (c.f, &self.cur) else { return };
        let dash = |l: &[Point2], out: &mut Inks| out.dash(vec![l.iter().map(|p| f.px(*p)).collect()], 1.3, [7.0, 5.0], t.blue);
        let (g, frame) = self.would(c.h);
        if frame.len() > 1 { dash(&frame, out); }
        if let Some(g) = &g {
            if self.what == What::Ellipse && self.pts.len() == 3 || c.help { out.dash(f.run(g), 1.3, [7.0, 5.0], t.blue); } else { out.line(f.run(g), 2.0, t.blue); }
        }
        match self.what {
            What::Ellipse => {
                let (m, a) = (self.pts[0].p, self.pts.get(1).map_or(q.s.p, |a| a.p));
                dash(&[m, a], out);
                if self.pts.len() > 1 { dash(&[m, if self.pts.len() == 2 { q.s.p } else { self.pts[2].p }], out); }
                out.plus(f.px(m), 5.0, 1.3, t.blue);
                for p in self.pts.iter().skip(3) { out.eye(f.px(p.p), 3.0, t.halo, 2.0, t.teal); }
            }
            _ => for p in &self.pts { out.eye(f.px(p.p), 3.0, t.halo, 2.0, t.teal); },
        }
        for g in &q.s.guides { out.dash(vec![vec![f.px(g[0]), f.px(g[1])]], 1.0, [2.0, 4.0], t.teal); }
        let on = q.again || q.s.join.is_some() || !q.s.cons.is_empty();
        out.eye(f.px(q.s.p), if on { 5.0 } else { 3.0 }, t.halo, if on { 2.0 } else { 1.6 }, if on { t.teal } else { t.blue });
    }

    // ---- numbers and words ----
    /// Where the number of this stage stands: along what it measures.
    pub(super) fn span_free(&self) -> Option<[Point2; 2]> {
        let q = self.cur.as_ref()?;
        match (self.what, &self.pts[..]) {
            (What::Ellipse | What::Conic, [a]) | (What::Ellipse, [a, _]) => Some([a.p, q.s.p]),
            (What::Conic, [a, b, _]) => Some([mid(a.p, b.p), q.s.p]),
            _ => None,
        }
    }
    pub(super) fn how_free(&self, h: &Habits) -> Said {
        match (self.what, self.pts.len()) {
            (What::Spline, 0) => say!("**Click** where the curve begins"),
            (What::Spline, 1) => if h.pulled { say!("**Click** a point that pulls the curve") } else { say!("**Click** the next point of the curve") },
            (What::Spline, _) => say!("**Click** on, **double-click** or **Enter** ends it, a click on the first point closes it"),
            (What::Ellipse, 0) => say!("**Click** the centre, or **type** how far it is from the edges"),
            (What::Ellipse, 1) => say!("**Click** where it is longest, or **type** half its length"),
            (What::Ellipse, 2) => say!("**Click** how wide it is, or **type** half the width"),
            (What::Ellipse, 3) => say!("**Click** on the ellipse where the part begins"),
            (What::Ellipse, _) => say!("**Click** where the part ends. It goes the way you move"),
            (_, 0) => say!("**Click** where the conic begins"), (_, 1) => say!("**Click** where it ends"),
            (_, 2) => say!("**Click** the corner it leans to"),
            _ => say!("**Click** how far it goes into the corner, or **type** a fullness from 0.01 to 0.99"),
        }
    }
    pub(super) fn hints_free(&self) -> &'static [(Said, Said)] {
        match self.what {
            What::Spline => const { &[(say!("Enter"), say!("Ends the curve")), (Said::same("Del"), say!("Takes the last point back")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
            What::Ellipse => const { &[(Said::same("0–9"), say!("Type any number you see")), (Said::same("Tab"), say!("To the next number")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
            _ => const { &[(Said::same("0–9"), say!("Type the distance or the fullness")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
        }
    }
}
