//! A sheet from one open line to another one, in many small bends, as a press makes the way from a square to a circle. Between places of both
//! lines that run the same way the sheet is flat, so every piece of it is, and it can be laid flat without any stretch.
use super::*;
use crate::metal::Metal;
use app_doc::metal::Morph;
use kern_math::Vec2;

/// What an open line does: it goes on straight, or it turns to one side, in a corner with a radius of 0.
#[derive(Clone, Copy, Debug)]
enum Goes { On(f64), Turn(f64, f64) }
/// A line as its beginning, its first way, and what it does.
fn told(plan: &Plan) -> Do<(Point2, Vec2, Vec<Goes>)> {
    let all: Vec<Piece> = plan.lines.iter().map(|l| l.1.clone()).collect();
    if all.is_empty() { return no(say!("One of its sketches is empty. Draw an open line in each")); }
    if all.iter().any(Piece::is_free) { return no(say!("It goes along straight lines and arcs, not along a free curve")); }
    let row = chain(&all, |p| p.x + 1e-3 * p.y).ok_or_else(|| Fault::new(say!("The lines of one of its sketches do not form one way")))?;
    if row[0].start().dist(row[row.len() - 1].end()) < 1e-6 || matches!(row[0], Piece::Arc { full: true, .. }) { return no(say!("One of its lines is closed. A sheet needs a gap there, where it is joined later")); }
    let way = |p: &Piece, last: bool| match *p { Piece::Line { a, b } => (b - a).normalized().unwrap_or(Vec2::ZERO), Piece::Arc { c, r, left, .. } => { let v = (if last { p.end() } else { p.start() }) - c; if left { v.perp() / r } else { -v.perp() / r } } _ => Vec2::ZERO };
    let mut out = vec![];
    for (i, p) in row.iter().enumerate() {
        if i > 0 { let (a, b) = (way(&row[i - 1], true), way(p, false)); let w = a.cross(b).atan2(a.dot(b)); if w.abs() > 1e-6 { out.push(Goes::Turn(w, 0.0)); } }
        match p { Piece::Line { a, b } => { out.push(Goes::On(a.dist(*b))); } Piece::Arc { r, .. } => { out.push(Goes::Turn(p.sweep(), *r)); } _ => {} }
    }
    Ok((row[0].start(), way(&row[0], false), out))
}

impl Run<'_> {
    pub(super) fn morph(&mut self, s: &Step, q: &Morph) -> Do<()> {
        if q.from == 0 || q.to == 0 { return no(say!("It needs two sketches, each with an open line")); }
        if q.from == q.to { return no(say!("It needs two different sketches")); }
        let (one, two) = (self.flat(q.from)?, self.flat(q.to)?);
        let m: Metal = self.rule(s.id, &q.rule, Name { step: s.id, piece: 0 })?;
        let t = m.t;
        let n = self.count(s.id, "n", &q.n, 1, 4)?;
        self.did.frame = Some(one.frame);
        let z = one.frame.z();
        let high = (two.frame.origin() - one.frame.origin()).dot(z);
        if z.cross(two.frame.z()).norm() > 1e-6 { return no(say!("Both sketches have to lie parallel to each other")); }
        if high.abs() < 2.0 * t { return no(say!("Both sketches lie in the same place. Put one of them on a plane farther away")); }
        // the second line as it looks in the place of the first one
        let (p0, d0, a) = told(&one.plan)?;
        let (q0, e0, b) = told(&two.plan)?;
        let over = |p: Point2| { let v = one.frame.to_local(two.frame.to_world(Vec3::new(p.x, p.y, 0.0))); Vec2::new(v.x, v.y) };
        let mirrored = two.frame.z().dot(z) < 0.0;
        let (mut q0, mut e0, mut b) = (over(q0), over(q0 + e0) - over(q0), b.into_iter().map(|g| if let Goes::Turn(w, r) = g && mirrored { Goes::Turn(-w, r) } else { g }).collect::<Vec<_>>());
        let run = |p: Point2, d: Vec2, l: &[Goes]| -> (Point2, Vec2) { let (mut p, mut d) = (p, d); for g in l { match g { Goes::On(l) => p = p + d * *l, Goes::Turn(w, r) => { let c = p + d.perp() * (r * w.signum()); let e = turned(d, *w); p = c - e.perp() * (r * w.signum()); d = e; } } } (p, d) };
        if d0.dot(e0) < 0.0 {
            // it was drawn from its other end
            let (p, d) = run(q0, e0, &b);
            (q0, e0) = (p, -d);
            b = b.into_iter().rev().map(|g| if let Goes::Turn(w, r) = g { Goes::Turn(-w, r) } else { g }).collect();
        }
        if d0.cross(e0).abs() > 1e-4 || d0.dot(e0) < 0.0 { return no(say!("Both lines have to begin in the same direction")); }

        // ---- the places that belong together ----
        // an arc becomes the sides of a polygon around it, the first and the last of them along its ends. So both lines always run the same way
        let (mut x0, mut y0, mut d) = (0.0, 0.0, d0);
        let mut sides: Vec<(Vec2, f64, f64)> = vec![];
        let (mut a, mut b): (std::collections::VecDeque<Goes>, std::collections::VecDeque<Goes>) = (a.into(), b.into());
        let step = PI / 2.0 / n as f64;
        loop {
            match (a.front().copied(), b.front().copied()) {
                (Some(Goes::On(x)), Some(Goes::On(y))) => { x0 += x; y0 += y; a.pop_front(); b.pop_front(); }
                (Some(Goes::On(x)), _) => { x0 += x; a.pop_front(); }
                (_, Some(Goes::On(y))) => { y0 += y; b.pop_front(); }
                (Some(Goes::Turn(v, x)), Some(Goes::Turn(w, y))) => {
                    if v * w < 0.0 { return no(say!("Both lines have to turn to the same side one after the other")); }
                    let go = v.abs().min(w.abs()) * v.signum();
                    let k = if x + y < 1e-9 { 1.0 } else { (go.abs() / step - 1e-6).ceil().max(1.0) };
                    let part = go / k;
                    for _ in 0..k as usize {
                        let k = (0.5 * part.abs()).tan();
                        sides.push((d, x0 + k * x, y0 + k * y));
                        (x0, y0, d) = (k * x, k * y, turned(d, part));
                    }
                    let left = |v: f64, r: f64| (v.abs() - go.abs() > 1e-5).then(|| Goes::Turn(v - go, r));
                    a.pop_front(); b.pop_front();
                    if let Some(g) = left(v, x) { a.push_front(g); }
                    if let Some(g) = left(w, y) { b.push_front(g); }
                }
                (None, None) => break,
                _ => return no(say!("Both lines have to turn by the same angle in all")),
            }
        }
        sides.push((d, x0, y0));
        sides.retain(|s| s.1 + s.2 > 1e-7);
        let mut rows = vec![(p0, q0)];
        for (d, x, y) in sides { let (p, r) = rows[rows.len() - 1]; rows.push((p + d * x, r + d * y)); }
        // ---- every flat piece, and the same a sheet further ----
        let up = |p: Point2, h: f64| one.frame.to_world(Vec3::new(p.x, p.y, h));
        let pts: Vec<(Vec3, Vec3)> = rows.iter().map(|(p, r)| (up(*p, 0.0), up(*r, high))).collect();
        let mut flats: Vec<(Vec3, Vec3)> = vec![];
        for w in pts.windows(2) {
            let along = { let (x, y) = (w[1].0 - w[0].0, w[1].1 - w[0].1); if x.norm() > y.norm() { x } else { y } };
            let n = along.cross((w[0].1 + w[1].1 - w[0].0 - w[1].0) * 0.5).normalized().ok_or_else(|| Fault::new(say!("Two places of its lines lie in one")))?;
            flats.push((w[0].0, if q.flip { -n } else { n } * high.signum()));
        }
        // what goes on flat is one piece
        let mut i = 1;
        let mut pts = pts;
        while i < flats.len() { if flats[i].1.dist(flats[i - 1].1) < 1e-7 { flats.remove(i); pts.remove(i); } else { i += 1; } }
        let k = flats.len();
        let (za, zb) = (one.frame.origin().dot(z), one.frame.origin().dot(z) + high);
        let off: Vec<(Vec3, Vec3)> = (0..=k).map(|i| {
            let (x, y) = pts[i];
            // the line in which two pieces meet on the other side
            let shift = if i == 0 { flats[0].1 * t } else if i == k { flats[k - 1].1 * t } else { let b = flats[i - 1].1 + flats[i].1; b * (2.0 * t / b.norm2()) };
            let way = y - x;
            let to = |h: f64| { let o = x + shift; o + way * ((h - o.dot(z)) / way.dot(z)) };
            (to(za), to(zb))
        }).collect();
        for i in 0..k {
            let long = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| { let w = { let (x, y) = (pts[i + 1].0 - pts[i].0, pts[i + 1].1 - pts[i].1); if x.norm() > y.norm() { x } else { y } }; (b - a).dot(w) > -1e-9 && (d - c).dot(w) > -1e-9 };
            if !long(off[i].0, off[i + 1].0, off[i].1, off[i + 1].1) { return Err(Fault::new(say!("A corner is too tight for a sheet of {} on this side of it. Give it a radius of at least {}", mm(t), mm(t))).fix(say!("Put the metal on the other side"), Mend::Flip(s.id)).into()); }
        }
        // ---- a closed skin around it ----
        let faces: Vec<Vec<Vec3>> = {
            let mut l: Vec<Vec<Vec3>> = vec![];
            for i in 0..k { l.push(vec![pts[i].0, pts[i + 1].0, pts[i + 1].1, pts[i].1]); l.push(vec![off[i].0, off[i].1, off[i + 1].1, off[i + 1].0]); }
            l.push(vec![pts[0].0, pts[0].1, off[0].1, off[0].0]);
            l.push(vec![pts[k].0, off[k].0, off[k].1, pts[k].1]);
            l.push(pts.iter().map(|p| p.0).chain(off.iter().rev().map(|p| p.0)).collect());
            l.push(pts.iter().map(|p| p.1).chain(off.iter().rev().map(|p| p.1)).collect());
            l
        };
        let f = self.eng.own(s.id, 0);
        let key = faces.iter().flatten().fold(Mix::new("morph"), |m, v| m.vec(*v)).int(f).done();
        let made = self.op(key, f, |cx| {
            let mut all = vec![];
            for l in &faces {
                let mut p: Vec<Vec3> = vec![];
                for v in l { if p.last().is_none_or(|q| q.dist(*v) > 1e-7) { p.push(*v); } }
                while p.len() > 1 && p[0].dist(p[p.len() - 1]) < 1e-7 { p.pop(); }
                if p.len() < 3 { continue; }
                let n = (0..p.len()).fold(Vec3::ZERO, |a, i| a + p[i].cross(p[(i + 1) % p.len()]));
                let Some(frame) = n.normalized().and_then(|n| Frame::new(p[0], n, (p[1] - p[0]).normalized()?)) else { continue };
                let q: Vec<Point2> = p.iter().map(|v| { let v = frame.to_local(*v); Point2::new(v.x, v.y) }).collect();
                let outer = (0..q.len()).map(|i| Seg2::Line { a: q[i], b: q[(i + 1) % q.len()] }).collect();
                all.push(Occt.flat(cx, &Profile { frame, outer, holes: vec![] })?);
            }
            Occt.sew(cx, &all.iter().collect::<Vec<_>>(), 1e-5)
        })?;
        if made.len() != 1 || made[0].body.sheet { return no(say!("The sheet does not close. Make the lines simpler")); }
        self.know_pieces(f, &made)?;
        self.blend(s, made, &Blend::New)?;
        for b in self.bodies.iter().filter(|b| b.id.step == s.id) { self.metals.insert(b.id, m.clone()); }
        Ok(())
    }
}
fn turned(d: Vec2, w: f64) -> Vec2 { let (s, c) = w.sin_cos(); Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c) }
