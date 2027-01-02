//! A curve from the end of one line to the end of another, that goes over into both.
use ecad_say::say;
use super::curve::{Way, round, seen};
use super::*;
use app_doc::steps::{Bridge, Joint, Tip};
use kern_occt::show;
use kern_script::kernel::{Nurbs, Path, Seg3, wound};
use std::f64::consts::TAU;

/// The end of a curve: where it is, how it would go on, and how it bends there. The bend points to the middle of the circle that fits,
/// and is one over its radius long.
#[derive(Clone, Copy, Debug)]
struct Stop3 { p: Vec3, out: Vec3, bend: Vec3 }

impl Stop3 {
    /// From the place and the first two derivatives, `on` if it goes on that way and does not come from there.
    fn new(p: Vec3, d: Vec3, dd: Vec3, on: bool) -> Option<Self> {
        let t = d.normalized()?;
        Some(Self { p, out: if on { t } else { -t }, bend: (dd - t * dd.dot(t)) / d.norm2() })
    }
}

/// The place at the beginning of a spline with its first two derivatives.
fn begins(c: &Nurbs<Vec3>) -> [Vec3; 3] {
    let (n, k) = (c.degree, &c.knots);
    let w = |i: usize| c.weights.get(i).copied().unwrap_or(1.0);
    // with weights a spline is one in four dimensions, seen from its zero
    let q = |i: usize| (c.poles[i] * w(i), w(i));
    let step = |i: usize| { let (a, b, f) = (q(i), q(i + 1), n as f64 / (k[i + n + 1] - k[i + 1])); ((b.0 - a.0) * f, (b.1 - a.1) * f) };
    let ((p, w0), (d, wd)) = (q(0), step(0));
    let (dd, wdd) = if n > 1 { let (b, f) = (step(1), (n - 1) as f64 / (k[n + 1] - k[2])); ((b.0 - d) * f, (b.1 - wd) * f) } else { (Vec3::ZERO, 0.0) };
    let p = p / w0;
    let d = (d - p * wd) / w0;
    [p, d, (dd - d * (2.0 * wd) - p * wdd) / w0]
}

/// An end of a piece.
fn tip(s: &Seg3, last: bool) -> Option<Stop3> {
    match s {
        Seg3::Line { a, b } => Stop3::new(if last { *b } else { *a }, *b - *a, Vec3::ZERO, last),
        Seg3::Arc { a, mid, b } => { let (c, x, y, w) = round(*a, *mid, *b); let (s, k) = if last { w.sin_cos() } else { (0.0, 1.0) }; let r = x * k + y * s; Stop3::new(c + r, y * k - x * s, -r, last) }
        Seg3::Nurbs(c) => { let c = if last { c.reversed() } else { c.clone() }; let [p, d, dd] = begins(&c); Stop3::new(p, d, dd, false) }
        Seg3::Helix { frame, r, pitch, turns, grow } => { let [p, d, dd, _] = wound(*r, *pitch, *grow, if last { TAU * turns } else { 0.0 }); Stop3::new(frame.to_world(p), frame.dir_to_world(d), frame.dir_to_world(dd), last) }
        Seg3::Spline(_) | Seg3::Through(_) => None,
    }
}

/// The curve from `a` to `b`. A pull of one looks best: it makes a circle where one fits, and a straight line where that does.
fn over(a: Stop3, b: Stop3, how: [&Joint; 2], pull: [f64; 2]) -> Nurbs<Vec3> {
    let far = a.p.dist(b.p);
    let straight = (b.p - a.p) / far;
    let u = if *how[0] == Joint::Touch { straight } else { a.out };
    let v = if *how[1] == Joint::Touch { straight } else { -b.out };
    // An arc that turns by this much is so much longer than it is wide. Where nothing is said about the bend a cubic curve does it,
    // and that comes closest to an arc with a little more.
    // Where it has to come back the turn is more than half a circle, which only the way from end to end tells.
    let turn = (u.angle(straight) + v.angle(straight)).min(TAU * 0.75);
    let bent = how.contains(&&Joint::Bend);
    let long = if !bent { far / (turn / 4.0).cos().powi(2) } else if turn > 1e-4 { far * (turn / 2.0) / (turn / 2.0).sin() } else { far };
    let (g, h) = (long * pull[0], long * pull[1]);
    // a cubic curve with these directions, written as one of the fifth degree
    let (p, q) = (a.p + u * (g / 3.0), b.p - v * (h / 3.0));
    let mut poles = vec![a.p, a.p * 0.4 + p * 0.6, a.p * 0.1 + p * 0.6 + q * 0.3, b.p * 0.1 + q * 0.6 + p * 0.3, b.p * 0.4 + q * 0.6, b.p];
    // with the same bend the next pole is given: it begins with an even speed, like an arc does
    if *how[0] == Joint::Bend { poles[2] = a.p + u * (0.4 * g) + a.bend * (g * g / 20.0); }
    if *how[1] == Joint::Bend { poles[3] = b.p - v * (0.4 * h) + b.bend * (h * h / 20.0); }
    Nurbs { degree: 5, knots: [[0.0; 6], [1.0; 6]].concat(), poles, weights: vec![] }
}

/// The same piece the other way round.
fn back(s: &Seg3) -> Seg3 {
    match s {
        Seg3::Line { a, b } => Seg3::Line { a: *b, b: *a },
        Seg3::Arc { a, mid, b } => Seg3::Arc { a: *b, mid: *mid, b: *a },
        Seg3::Nurbs(c) => Seg3::Nurbs(c.reversed()),
        Seg3::Spline(p) => Seg3::Spline(p.iter().rev().copied().collect()),
        Seg3::Through(p) => Seg3::Through(p.iter().rev().copied().collect()),
        Seg3::Helix { frame, r, pitch, turns, grow } => {
            // seen from the other end it winds the same way
            let (s, c) = (TAU * turns).sin_cos();
            let (x, z) = (frame.x() * c + frame.y() * s, -frame.z());
            Seg3::Helix { frame: Frame::new(frame.origin() + frame.z() * (pitch * turns), z, x).unwrap_or(*frame), r: r + grow * turns, pitch: *pitch, turns: *turns, grow: -grow }
        }
    }
}

/// A helix as a spline, because the kernel joins only those to other pieces. Every part of a turn begins and ends with the place, the
/// direction and the bend of the helix, and between them it is nowhere farther off than a millionth of a millimetre.
fn spline(s: &Seg3) -> Seg3 {
    let Seg3::Helix { frame, r, pitch, turns, grow } = s else { return s.clone() };
    let end = TAU * turns;
    // the sixth derivative is the radius, so this is the step that keeps to it
    let most = r.abs().max((r + grow * turns).abs()).max(1e-3);
    let n = (end / (2.0 * (720.0 * 1e-6 / most).powf(1.0 / 6.0))).ceil().max(1.0) as usize;
    let h = end / n as f64;
    let at = |i: usize| { let [p, d, dd, _] = wound(*r, *pitch, *grow, h * i as f64); (frame.to_world(p), frame.dir_to_world(d) * h, frame.dir_to_world(dd) * (h * h)) };
    let (mut poles, mut knots) = (vec![], vec![0.0; 6]);
    for i in 0..=n {
        let (p, d, dd) = at(i);
        let (before, after) = (p - d * 0.4 + dd / 20.0, p + d * 0.4 + dd / 20.0);
        if i == 0 { poles.extend([p, p + d / 5.0, after]); } else if i == n { poles.extend([before, p - d / 5.0, p]); } else { poles.extend([before, p - dd / 20.0, after]); knots.extend([h * i as f64; 3]); }
    }
    knots.extend([end; 6]);
    Seg3::Nurbs(Nurbs { degree: 5, knots, poles, weights: vec![] })
}

/// An edge as a piece of a way. A full circle has no end, and gives none.
fn piece(b: &Body, i: usize) -> Option<Seg3> {
    Some(match show::way(b, i, 1e-6)? {
        show::Way::Straight { a, b } => Seg3::Line { a, b },
        show::Way::Round { sweep, .. } if sweep > TAU - 1e-6 => return None,
        show::Way::Round { c, u, v, sweep } => {
            let at = |x: f64| c + u * x.cos() + v * x.sin();
            let circle = (u.norm() - v.norm()).abs() < 1e-9 * u.norm() && u.dot(v).abs() < 1e-9 * u.norm2();
            if circle { Seg3::Arc { a: at(0.0), mid: at(sweep / 2.0), b: at(sweep) } } else { Seg3::Nurbs(Nurbs::oval(c, u, v, 0.0, sweep)) }
        }
        show::Way::Free { curve, .. } => Seg3::Nurbs(curve),
    })
}

/// Where an edge begins and ends, in the order in which a `Tip` counts them. Nothing for one that closes in itself.
pub fn ends(b: &Body, edge: usize) -> Option<[Vec3; 2]> {
    let s = piece(b, edge)?;
    let e = [tip(&s, false)?.p, tip(&s, true)?.p];
    (e[0].dist(e[1]) > 1e-6).then_some(e)
}

/// Which way an edge goes at one of its ends.
pub(super) fn course(b: &Body, edge: usize, at: Vec3) -> Option<Vec3> {
    let s = piece(b, edge)?;
    [tip(&s, false)?, tip(&s, true)?].into_iter().find(|t| t.p.dist(at) < 1e-6).map(|t| t.out)
}

/// The lines of a sketch that run into this one one after the other, up to where they part, and this one last.
fn leading(lines: &[(u32, Piece)], to: Piece) -> Vec<Piece> {
    let near = |p: Point2, q: Point2| p.dist(q) < 1e-6;
    let same = |p: &Piece, q: &Piece| near(p.at(0.5).0, q.at(0.5).0) && (near(p.start(), q.start()) && near(p.end(), q.end()) || near(p.start(), q.end()) && near(p.end(), q.start()));
    let mut row = vec![to];
    loop {
        let at = row[row.len() - 1].start();
        // back at the end it leads to
        if row.len() > 1 && near(at, row[0].end()) { row.pop(); break; }
        let next: Vec<Piece> = lines.iter().map(|l| &l.1).filter(|l| !l.is_full() && !row.iter().any(|r| same(r, l))).filter_map(|l| if near(l.end(), at) { Some(l.clone()) } else if near(l.start(), at) { Some(l.flip()) } else { None }).collect();
        let [one] = &next[..] else { break };
        row.push(one.clone());
    }
    row.reverse();
    row
}

impl Run<'_> {
    /// Where a curve ends, the way that leads there, and which way is up.
    fn tip(&self, t: &Tip, first: bool) -> Do<(Stop3, Path, Option<Vec3>)> {
        let (path, up) = if let Some(e) = &t.edge {
            let (b, i) = self.any_edge(e)?;
            let round = if first { say!("The first edge goes all the way round, so it has no end") } else { say!("The second edge goes all the way round, so it has no end") };
            let Some(s) = piece(&b.body, i) else { return no(round) };
            (Path { segs: vec![if t.last { s } else { back(&s) }] }, None)
        } else if let Some(w) = self.ways.get(&t.of) {
            (if t.last { w.path.clone() } else { Path { segs: w.path.segs.iter().rev().map(back).collect() } }, Some(w.up))
        } else if t.of != 0 {
            let f = self.flat(t.of)?;
            let Some((_, l)) = f.plan.lines.iter().find(|l| l.0 == t.line) else { return no(if first { say!("The first line is gone") } else { say!("The second line is gone") }) };
            if l.is_full() { return no(if first { say!("The first line goes all the way round, so it has no end") } else { say!("The second line goes all the way round, so it has no end") }); }
            (way(&f.frame, &leading(&f.plan.lines, if t.last { l.clone() } else { l.flip() })), Some(f.frame.z()))
        } else { return no(if first { say!("Pick the first end: a line of a sketch, an edge or a curve, near where it stops") } else { say!("Pick the second end: a line of a sketch, an edge or a curve, near where it stops") }); };
        let dead = || Fault::new(if first { say!("The first curve has no direction at its end") } else { say!("The second curve has no direction at its end") });
        let (begin, last) = (path.segs.first().and_then(|s| tip(s, false)), path.segs.last().and_then(|s| tip(s, true)));
        let (Some(begin), Some(last)) = (begin, last) else { return Err(dead().into()) };
        if begin.p.dist(last.p) < 1e-6 { return no(if first { say!("The first curve is closed, so it has no end") } else { say!("The second curve is closed, so it has no end") }); }
        Ok((last, path, up))
    }

    /// The place a point holds on to.
    pub(super) fn tied(&self, t: &Tip) -> Option<Vec3> { if t.edge.is_none() && let Some(p) = self.dots.get(&t.of) { return Some(*p); } self.tip(t, true).ok().map(|t| t.0.p) }

    pub(super) fn bridge(&mut self, s: &Step, q: &Bridge) -> Do<()> {
        let ((a, mut from, up), (b, to, more)) = (self.tip(&q.a, true)?, self.tip(&q.b, false)?);
        if a.p.dist(b.p) < 1e-6 { return no(if q.a.same(&q.b) { say!("Both are the same end. Pick another one for the second") } else { say!("Both ends are at the same place already") }); }
        let mut pull = [1.0; 2];
        for (k, (t, name)) in [(&q.a, "pull"), (&q.b, "pull2")].into_iter().enumerate() {
            if t.how != Joint::Touch { pull[k] = self.size(s.id, name, &t.pull, 100.0)? / 100.0; }
            if pull[k] > 10.0 { return Err(Fault::new(say!("So much pull makes a loop far out. 1000 % is the most")).fix(say!("Use 100 %"), Mend::Set(at(s.id, name), 100.0)).into()); }
        }
        // a straight one stays a line
        let c = over(a, b, [&q.a.how, &q.b.how], pull);
        let d = (b.p - a.p).normalized().unwrap_or(Vec3::Z);
        let line = c.poles.iter().all(|p| (*p - a.p).cross(d).norm() < 1e-9) && c.poles.windows(2).all(|w| (w[1] - w[0]).dot(d) > 0.0);
        let c = if line { Seg3::Line { a: a.p, b: b.p } } else { Seg3::Nurbs(c) };
        let path = if q.whole {
            // the ends of one and the same curve: it closes
            let begin = |p: &Path| p.segs.first().and_then(|s| tip(s, false)).map(|t| t.p);
            let ring = begin(&from).zip(begin(&to)).is_some_and(|(p, r)| p.dist(b.p) < 1e-6 && r.dist(a.p) < 1e-6);
            from.segs.push(c);
            if !ring { from.segs.extend(to.segs.iter().rev().map(back)); }
            Path { segs: from.segs.iter().map(spline).collect() }
        } else { Path { segs: vec![c] } };
        (self.did.way, self.did.ends) = (Some(path.clone()), vec![(a.p, a.out), (b.p, b.out)]);
        self.trails.insert(s.id, Arc::new(vec![(0, seen(&path))]));
        self.ways.insert(s.id, Arc::new(Way { path, up: up.or(more).unwrap_or(Vec3::Z), out: None }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }

    #[test]
    fn every_kind_of_piece_says_how_it_ends() {
        let r = 7.0;
        let arc = Seg3::Arc { a: v(r, 0.0, 0.0), mid: v(0.0, r, 0.0), b: v(-r, 0.0, 0.0) };
        let e = tip(&arc, true).unwrap();
        assert!(e.p.dist(v(-r, 0.0, 0.0)) < 1e-12 && e.out.dist(v(0.0, -1.0, 0.0)) < 1e-12 && e.bend.dist(v(1.0 / r, 0.0, 0.0)) < 1e-12, "{e:?}");
        // the same half circle as a spline with weights
        let c = Nurbs::oval(Vec3::ZERO, v(r, 0.0, 0.0), v(0.0, r, 0.0), 0.0, std::f64::consts::PI);
        for last in [false, true] {
            let (a, b) = (tip(&arc, last).unwrap(), tip(&Seg3::Nurbs(c.clone()), last).unwrap());
            assert!(a.p.dist(b.p) < 1e-9 && a.out.dist(b.out) < 1e-9 && a.bend.dist(b.bend) < 1e-9, "{a:?} {b:?}");
        }
        // a helix bends less than its circle
        let h = Seg3::Helix { frame: Frame::WORLD, r, pitch: 10.0, turns: 1.25, grow: 0.0 };
        let (e, p) = (tip(&h, true).unwrap(), 10.0 / TAU);
        assert!((e.bend.norm() - r / (r * r + p * p)).abs() < 1e-12 && e.p.dist(v(0.0, r, 12.5)) < 1e-9 && e.out.z > 0.0, "{e:?}");
        let b = tip(&h, false).unwrap();
        assert!(b.out.z < 0.0 && b.out.y < 0.0);
        // a cubic one against its derivatives by small steps
        let c = Nurbs { degree: 3, knots: vec![0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0], poles: vec![Vec3::ZERO, v(1.0, 2.0, 0.0), v(3.0, 1.0, 2.0), v(4.0, 4.0, 4.0), v(9.0, 1.0, 0.0)], weights: vec![1.0, 2.0, 0.7, 1.0, 1.5] };
        let [p, d, dd] = begins(&c);
        let by = |e: f64| { let (x, y, z) = (c.at(0.0), c.at(e), c.at(2.0 * e)); ((y * 4.0 - x * 3.0 - z) / (2.0 * e), (z - y * 2.0 + x) / (e * e)) };
        // the mistake of small steps goes down with them: twice the finer one less the coarser one has it out
        let (f, g) = (by(5e-5), by(1e-4));
        assert!(p.dist(c.at(0.0)) < 1e-12 && d.dist(f.0) < 1e-3 && dd.dist(f.1 * 2.0 - g.1) < 0.1, "{d:?} {dd:?} {f:?} {g:?}");
    }

    #[test]
    fn a_piece_the_other_way_round_is_the_same_piece() {
        let h = Seg3::Helix { frame: Frame::WORLD, r: 7.0, pitch: 10.0, turns: 1.3, grow: 2.0 };
        let c = Seg3::Nurbs(Nurbs::oval(Vec3::ZERO, v(9.0, 0.0, 1.0), v(0.0, 4.0, 0.0), 0.3, 2.0));
        for s in [h, c, Seg3::Arc { a: v(1.0, 0.0, 0.0), mid: v(0.0, 1.0, 0.0), b: v(-1.0, 0.0, 0.0) }] {
            let r = back(&s);
            for last in [false, true] {
                let (a, b) = (tip(&s, last).unwrap(), tip(&r, !last).unwrap());
                assert!(a.p.dist(b.p) < 1e-9 && a.out.dist(b.out) < 1e-9 && a.bend.dist(b.bend) < 1e-9, "{a:?} {b:?}");
            }
            if let (Seg3::Helix { .. }, Seg3::Nurbs(c)) = (&s, spline(&s)) {
                assert_eq!(c.wrong(), None);
                for i in 0..=1000 { let t = TAU * 1.3 * i as f64 / 1000.0; let d = c.at(t).dist(wound(7.0, 10.0, 2.0, t)[0]); assert!(d < 1e-6, "{t}: {d}"); }
            }
            let (p, mut q) = (seen(&Path { segs: vec![s] }), seen(&Path { segs: vec![r] }));
            q.reverse();
            assert!(p.len() == q.len() && p.iter().zip(&q).all(|(a, b)| a.dist(*b) < 1e-9));
        }
    }

    #[test]
    fn a_bridge_goes_over_into_both() {
        let a = Stop3 { p: Vec3::ZERO, out: v(1.0, 0.0, 0.0), bend: v(0.0, 0.05, 0.02) };
        let b = Stop3 { p: v(30.0, 20.0, 10.0), out: v(0.0, -0.6, 0.8), bend: v(-0.03, 0.0, 0.0) };
        for (k, j) in [(1.0, 1.0), (0.3, 2.0), (3.0, 0.5)] {
            let c = over(a, b, [&Joint::Bend, &Joint::Bend], [k, j]);
            assert_eq!(c.wrong(), None);
            let (x, y) = (tip(&Seg3::Nurbs(c.clone()), false).unwrap(), tip(&Seg3::Nurbs(c), true).unwrap());
            assert!(x.out.dist(-a.out) < 1e-12 && y.out.dist(-b.out) < 1e-12, "{x:?} {y:?}");
            assert!(x.bend.dist(a.bend) < 1e-12 && y.bend.dist(b.bend) < 1e-12, "{x:?} {y:?}");
        }
    }

    #[test]
    fn it_makes_a_circle_where_one_fits() {
        // quarters and halves of a circle that is broken off
        for turn in [30f64, 90.0, 180.0] {
            let r = 10.0;
            let on = |w: f64| { let (s, c) = w.to_radians().sin_cos(); (v(r * c, r * s, 0.0), v(-s, c, 0.0)) };
            let ((p, t), (q, u)) = (on(0.0), on(turn));
            let c = over(Stop3 { p, out: t, bend: -p / (r * r) }, Stop3 { p: q, out: -u, bend: -q / (r * r) }, [&Joint::Bend, &Joint::Bend], [1.0, 1.0]);
            let off = c.points(200).iter().map(|p| (p.norm() - r).abs()).fold(0.0, f64::max);
            assert!(off < if turn > 90.0 { 0.25 } else { 0.005 }, "{turn}: {off}");
        }
    }
}
