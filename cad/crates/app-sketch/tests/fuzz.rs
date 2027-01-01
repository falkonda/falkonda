//! Throws everything at a sketch in random order, sense and nonsense. Nothing may panic, a refusal changes nothing, what is accepted
//! holds and can be solved again, who is named is in the way all alone, and every state can be written down and read back. `FUZZ=20` in the environment makes
//! it twenty times as long, and `SEED=5` takes other numbers.

mod common;
use common::*;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Duration;

macro_rules! rounds { ($($name:ident $seed:literal)*) => { $(#[test] fn $name() { fuzz($seed, 120); })* } }
rounds! { first 1  second 22  third 333  fourth 4444  fifth 55555  sixth 666666  seventh 7777777  eighth 88888888 }

/// Numbers that somebody or something might hand over.
const ODD: [f64; 14] = [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e-300, 1e300, -1e300, 1e6, 1000001.0, 1e-9, -1e-9, f64::MAX, f64::MIN_POSITIVE];

struct Hand { r: Rnd, s: Sketch }

impl Hand {
    fn num(&mut self) -> f64 {
        if self.r.next() < 0.06 { return self.r.pick(&ODD).unwrap(); }
        let v = self.r.between(0.5, 60.0);
        if self.r.next() < 0.1 { -v } else if self.r.next() < 0.3 { v.round() } else { v }
    }
    fn at(&mut self) -> Point2 {
        let t = self.r.next();
        if t < 0.04 { return at(self.num(), self.num()); }
        if t < 0.2 { let l = self.s.points().to_vec(); return self.r.pick(&l).unwrap(); }
        let p = self.r.place(60.0);
        if t < 0.4 { at(p.x.round(), p.y.round()) } else { p }
    }
    fn point(&mut self) -> PointId {
        if self.r.next() < 0.03 { return PointId::new(9999); }
        let l = if self.r.next() < 0.9 { self.s.used() } else { (0..self.s.points().len() as u32).map(PointId::new).collect() };
        self.r.pick(&l).unwrap()
    }
    fn ent(&mut self) -> EntityId {
        let t = self.r.next();
        let l: Vec<EntityId> = self.s.entities().iter().map(|e| e.id).collect();
        if t < 0.03 || l.is_empty() { EntityId::new(9999) } else if t < 0.08 { X } else if t < 0.13 { Y } else { self.r.pick(&l).unwrap() }
    }
    /// Mostly a line, or mostly a circle or an arc.
    fn one_of(&mut self, round: bool) -> EntityId {
        if self.r.next() < 0.1 { return self.ent(); }
        let l: Vec<EntityId> = self.s.entities().iter().filter(|e| if round { e.what.is_round() } else { e.what.is_line() }).map(|e| e.id).collect();
        self.r.pick(&l).unwrap_or(X)
    }
    fn ents(&mut self) -> Vec<EntityId> { let n = self.r.below(5); (0..n).map(|_| self.ent()).collect() }
    fn con(&mut self) -> ConId {
        let sizes = self.r.next() < 0.8;
        let l: Vec<ConId> = self.s.constraints().iter().filter(|c| c.kind.is_size() || !sizes).map(|c| c.id).collect();
        if self.r.next() < 0.03 { ConId::new(9999) } else { self.r.pick(&l).unwrap_or(ConId::new(9999)) }
    }
    fn place(&mut self) -> Place { if self.r.next() < 0.4 { Place::Point(self.point()) } else { Place::At(self.at()) } }
    fn ask(&mut self) -> Ask {
        let (p, q, round) = (self.point(), self.point(), self.r.next() < 0.5);
        let (a, b, c, d) = (self.one_of(false), self.one_of(false), self.one_of(true), self.one_of(true));
        let ((e, f), any) = (if round { (c, d) } else { (a, b) }, if round { c } else { a });
        let span = if self.r.next() < 0.7 { Span::Line(a) } else { Span::Points(p, q) };
        let k = match self.r.below(22) {
            0 => K::Level(span), 1 => K::Upright(span), 2 => K::Together(p, q), 3 => K::Fix(p), 4 => K::On(p, any), 5 => K::Middle(p, any), 6 => K::Parallel(a, b), 7 => K::Square(a, b), 8 => K::Inline(a, b),
            9 | 10 => K::Tangent(any, d), 11 => K::Equal(e, f), 12 => K::Concentric(c, d), 13 => K::Alike(p, q, a), 14 | 15 => K::Len(a), 16 => K::Dist { p, q, along: self.r.pick(&[None, Some(Axis::X), Some(Axis::Y)]).unwrap() },
            17 => K::Gap(p, a), 18 => K::Apart(e, f), 19 => K::Dia(c), 20 => K::Rad(c), _ => K::Angle(a, b),
        };
        let mut c = Ask::from(k);
        if self.r.next() < 0.6 {
            // often near to what it is already, so that much is taken
            let now = self.s.measure(&k).filter(|_| self.r.next() < 0.7);
            let v = if let Some(v) = now { v * self.r.between(0.7, 1.4) } else { self.num() };
            c = c.value(v);
        }
        if self.r.next() < 0.1 { c = c.at(self.at()); }
        if self.r.next() < 0.1 { c = c.side(self.r.pick(&[-128, -2, -1, 0, 1, 2, 3]).unwrap()); }
        if self.r.next() < 0.1 { c = c.name("a name, with\n\"quotes\" = and ✓"); }
        if self.r.next() < 0.1 { c = c.sum(self.num(), "reach/2 + 3"); }
        if self.r.next() < 0.05 { c = c.leader(self.con()); }
        if self.r.next() < 0.05 { c = c.quiet(); }
        c
    }
}

/// What came of one thing that was tried.
enum Came {
    /// It holds, all of it.
    Holds,
    /// It is taken as it is, without a look at the constraints.
    Taken,
    Refused(Refusal),
}
fn came<T>(r: Result<T, Refusal>, yes: Came) -> Came { match r { Ok(_) => yes, Err(e) => Came::Refused(e) } }

fn change(h: &mut Hand) -> (&'static str, Came) {
    use Came::{Holds, Refused, Taken};
    let what = h.r.below(30);
    match what {
        0..=2 => { let (a, b) = (h.place(), h.place()); ("line", came(h.s.line(a, b), Taken)) }
        3 => { let (c, r) = (h.place(), h.num()); ("circle", came(h.s.circle(c, r), Taken)) }
        4 => { let (c, a, b) = (h.place(), h.place(), h.place()); ("arc", came(h.s.arc(c, a, b), Taken)) }
        5 => { let p = h.place(); ("dot", came(h.s.dot(p), Taken)) }
        6 => { let (a, b) = (h.place(), h.place()); ("rect", came(if h.r.next() < 0.7 { h.s.rect(a, b) } else { h.s.rect_around(a, b) }, Taken)) }
        7 => { let (a, b, r) = (h.place(), h.place(), h.num() / 4.0); ("slot", came(h.s.slot(a, b, r), Taken)) }
        8 => { let (a, b, n) = (h.place(), h.place(), h.r.below(9) as u32); ("polygon", came(h.s.polygon(a, b, n, n % 2 > 0), Taken)) }
        9 => { let (a, b, m) = (h.place(), h.place(), h.place()); ("arc through", came(h.s.arc_through(a, b, m), Taken)) }
        10..=15 => {
            let (k, before) = (h.ask(), h.s.clone());
            let r = h.s.add(k.clone());
            // one that takes its number from another says it itself where that one is left out
            let mut lone = k.clone();
            if let Some(l) = k.leader.and_then(|l| before.constraint(l)).filter(|l| l.kind.is_size() && l.leader.is_none() && !l.driven) { (lone.leader, lone.value) = (None, Some(l.value)); }
            match &r {
                Ok(Added::Holds { .. }) => {}
                Ok(Added::Follows { by, .. }) => { let r = only(&before, by).add(lone); assert!(matches!(r, Ok(Added::Follows { .. })), "{by:?} do not decide {k:?}: {r:?}\n{}", before.to_text()); }
                Err(e) => assert!(only(&before, &e.clash).add(lone).is_err(), "{:?} are not in the way of {k:?}: {e:?}\n{}", e.clash, before.to_text()),
            }
            ("add", if let Ok(Added::Follows { .. }) = r { Taken } else { came(r, Holds) })
        }
        16 => { let k = h.ask(); ("tie", came(h.s.tie(k), Taken)) }
        17 | 18 => {
            let k = h.con();
            let v = match h.s.constraint(k) { Some(c) if h.r.next() < 0.6 => c.value * h.r.between(0.6, 1.6), _ => h.num() };
            let r = h.s.set(k, v);
            if let Err(e) = &r {
                let its = h.s.constraint(k).and_then(|c| c.leader).unwrap_or(k);
                let l: Vec<ConId> = e.clash.iter().copied().chain([its]).collect();
                assert!(only(&h.s, &l).set(its, v).is_err(), "{:?} are not in the way of {its} = {v}: {e:?}\n{}", e.clash, h.s.to_text());
            }
            ("set", if h.s.constraint(k).is_some_and(|c| c.driven) { came(r, Taken) } else { came(r, Holds) })
        }
        19 => { let n = h.r.below(4); let l: Vec<(ConId, f64)> = (0..n).map(|_| (h.con(), h.num())).collect(); ("set all", came(h.s.set_all(&l), Holds)) }
        20 => { let n = 1 + h.r.below(3); let l: Vec<PointId> = (0..n).map(|_| h.point()).collect(); let r = h.num() / 5.0; ("fillet", came(h.s.fillet(&l, r), Holds)) }
        21 | 22 => {
            let (e, p) = (h.ent(), h.at());
            let dry = h.s.trim_preview(e, p);
            let r = h.s.trim(e, p);
            if let (Ok(a), Ok(b)) = (&dry, &r) { assert!(a.iter().zip(&b.piece).all(|(p, q)| p == q)); }
            assert!(dry.is_ok() || r.is_err());
            ("trim", match r { Ok(t) if t.ents.is_empty() => Taken, r => came(r, Holds) })
        }
        23 => { let (l, d) = (h.ents(), h.num() / 4.0); let to = (h.r.next() < 0.3).then(|| h.at()); ("offset", came(h.s.offset(&l, d, to), Holds)) }
        24 => { let (l, e) = (h.ents(), h.ent()); ("mirror", came(h.s.mirror(&l, e), Holds)) }
        25 => {
            let (e, k) = if h.r.next() < 0.5 { (vec![h.ent()], vec![]) } else { (vec![], vec![h.con(), h.con()]) };
            let had = h.s.constraints().len();
            let gone = h.s.remove(&e, &k);
            assert_eq!(h.s.constraints().len() + gone.len(), had);
            ("remove", Taken)
        }
        26 => { let (p, to) = (h.point(), h.at()); ("move", came(h.s.move_point(p, to), Taken)) }
        27 => {
            let (e, k, p, on, v) = (h.ent(), h.con(), h.point(), h.r.next() < 0.5, h.num());
            match h.r.below(7) {
                0 => { h.s.set_help(e, on); } 1 => { h.s.set_fixed(p, on); } 2 => { h.s.let_follow(k); }
                3 => { h.s.set_name(k, on.then(|| "b".into())); } 4 => { h.s.set_text(k, on.then(|| "2 * b".into())); }
                5 => return ("radius", came(h.s.set_radius(e, v), Taken)),
                _ => return ("value", came(h.s.set_value(k, v), Taken)),
            }
            ("flags", Taken)
        }
        28 => { let r = h.s.solve(); assert!(r.ok || r.moved == 0.0); ("solve", if r.ok { Holds } else { Refused(Refusal::default()) }) }
        _ => {
            let (tol, draw, from, chain) = (h.num() / 6.0, h.r.pick(&[Draw::Line, Draw::Rect, Draw::Circle]).unwrap(), h.point(), h.ent());
            let (p, some) = (h.at(), h.r.next() < 0.7);
            let s = h.s.snap(p, tol, &Pen { draw, from: h.s.point(from).filter(|_| some), chain: (h.r.next() < 0.3).then_some(chain), ..Pen::default() });
            let s = s.unwrap_or(p.into());
            ("place", came(h.s.place(&s, some.then_some(from), false), Taken))
        }
    }
}

/// Asks everything that can be asked.
fn look(h: &mut Hand) {
    let s = h.s.clone();
    let st = s.state();
    assert!(st.loose.iter().all(|&e| s.entity(e).is_some()) && st.extra.iter().all(|&k| s.constraint(k).is_some()));
    if let Some(e) = &st.clash {
        assert!(e.clash.iter().all(|&k| s.constraint(k).is_some()) && !e.why.is_empty());
        assert!(only(&s, &e.clash).state().clash.is_some(), "{:?} do not clash: {e:?}\n{}", e.clash, s.to_text());
    }
    let (r, whole) = (s.regions(), s.off() < 1e-9); // an arc whose ends are not on its circle yet encloses nothing sensible
    let all: Vec<usize> = (0..r.list.len()).filter(|_| h.r.next() < 0.6).collect();
    let sum: f64 = all.iter().map(|&i| r.list[i].area).sum();
    let one: f64 = r.merge(&all).iter().map(|r| r.area).sum();
    // an area is as exact as places are, and those within 2e-7 of the size are one. The sliver between two arcs that nearly lie on each
    // other is no area of its own
    let fine = (1e-6 * reach(&s).powi(2) * 1e4).max(1e-5 * one);
    assert!(!whole || (sum - one).abs() <= fine, "merged {one}, one by one {sum}\n{}", s.to_text());
    for (i, l) in r.list.iter().enumerate() {
        assert!(l.area > 0.0 && l.area.is_finite());
        if whole && l.area > 1e-6 * s.points().iter().fold(1.0, |m: f64, p| m.max(p.norm2())) { assert_eq!(r.at(l.point_inside()), Some(i), "{}", s.to_text()); }
    }
    let p = h.at();
    r.at(p);
    for e in s.entities() { assert!(!s.label(e.id).is_empty()); s.piece(e.id); }
    for &p in &s.used() { assert!(!s.label_point(p).is_empty()); }
    for c in s.constraints() { assert!(!s.describe(&c.kind, Some(c.value)).is_empty()); s.measure(&c.kind); }
    let near = (h.r.next() < 0.5).then(|| h.num());
    let l = h.ents();
    for g in s.guess(&l, near) { assert!(!g.say.is_empty()); }
    let mut j = GuessJob::new(&s, &[], near);
    let mut last = 0.0;
    while j.result().is_none() { let at = j.step(Duration::ZERO); assert!(at >= last && at <= 1.0); last = at; }
    let ways = s.ways();
    if st.clash.is_none() { assert_eq!(ways.is_empty(), st.free == 0, "{}", s.to_text()); }
    for w in ways.iter().take(3) {
        assert!(!w.say.is_empty() && w.amp > 0.0 && w.at.is_finite());
        let mut f = Follow::new(&s, w);
        for to in [w.amp, -w.amp, 1e9, f64::NAN, 0.0] {
            let (t, went) = f.to(to);
            assert!(went.is_finite() && t.points().iter().all(|p| p.is_finite()));
            assert!(st.clash.is_some() || wide(t) || t.off() < 1e-6 * reach(t), "{} went {went} of {to}: off by {}\n{}", w.say.english(), t.off(), s.to_text());
        }
    }
}
/// How large it is, in hundreds of mm. What is wider than 10 m counts ten times as much: there the last digits run out.
fn reach(s: &Sketch) -> f64 {
    let r = s.points().iter().fold(1.0, |m: f64, p| m.max(p.norm() / 100.0));
    if r > 100.0 { 10.0 * r } else { r }
}
/// Wider than 10 m. There it may say that it finds no way, as long as nothing changes: a slot with a radius of 250 m whose centres are
/// 9 mm apart cannot be told from a circle. Neither can the one of 4 m with half a millimetre that a drag makes out of it.
fn wide(s: &Sketch) -> bool { reach(s) > 1000.0 }

fn drag(h: &mut Hand) {
    let (first, mut path) = (h.s.to_text(), String::new());
    let mut d = if h.r.next() < 0.5 {
        let p = h.point();
        write!(path, "drag {p} 0 0").unwrap();
        Drag::point(p)
    } else {
        let (e, p) = (h.ent(), h.at());
        write!(path, "drag {e} {} {}", p.x, p.y).unwrap();
        Drag::entity(e, p)
    };
    // the last digits run out by how large it was as well: one frame may pull something from 250 m to nearby
    let (whole, large) = (h.s.off() < 1e-9, reach(&h.s));
    let mut to = h.at();
    for _ in 0..12 {
        write!(path, " {} {}", to.x, to.y).unwrap();
        let before = h.s.clone();
        let r = d.step(&mut h.s, to);
        if !r.ok && r.moved == 0.0 { assert!(h.s.points() == before.points() && h.s.entities() == before.entities(), "{r:?} but it changed, {path}\n{first}"); }
        assert!(!whole || r.ok || r.moved == 0.0 && (large > 1000.0 || wide(&before)), "{r:?}, {path}\n{first}");
        if r.ok { assert!(h.s.off() < 1e-6 * reach(&h.s).max(large), "{r:?} but off by {}, {path}\n{first}", h.s.off()); }
        to = if h.r.next() < 0.05 { h.at() } else { to + h.r.place(6.0) };
    }
}

fn fuzz(seed: u64, sketches: usize) {
    let more = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u32>().ok());
    let (seed, sketches) = (seed + 1000 * u64::from(more("SEED").unwrap_or(0)), sketches * more("FUZZ").unwrap_or(1) as usize);
    let mut h = Hand { r: Rnd(seed), s: Sketch::new() };
    let mut count = BTreeMap::<&str, [usize; 2]>::new();
    for _ in 0..sketches {
        h.s = Sketch::new();
        for _ in 0..30 {
            if h.s.entities().len() > 16 { let e = h.s.entities()[h.r.below(12)].id; h.s.remove(&[e], &[]); continue; }
            let before = h.s.clone();
            let (what, came) = change(&mut h);
            let n = count.entry(what).or_default();
            n[0] += 1;
            match came {
                Came::Refused(e) => {
                    n[1] += 1;
                    assert_eq!(h.s, before, "{what} was refused and changed something: {e:?}");
                    assert!(e.clash.iter().all(|&k| h.s.constraint(k).is_some()), "{what}: {e:?} names what is not there");
                }
                Came::Holds => {
                    let (off, again) = (h.s.off(), h.s.clone().solve());
                    assert!(off < 1e-6 * reach(&h.s) && (again.ok || again.moved == 0.0 && (again.off < 1e-9 || wide(&h.s))), "{what}: off by {off}, and once more {again:?}\nbefore\n{}after\n{}", before.to_text(), h.s.to_text());
                }
                Came::Taken => {}
            }
            assert!(h.s.points().iter().all(|p| p.is_finite()), "{what} made a place that is none");
            assert!(h.s.constraints().iter().all(|c| c.value >= 0.0 && c.value.is_finite() && c.kind.entities().all(|e| h.s.entity(e).is_some()) && c.kind.points().all(|p| h.s.point(p).is_some())), "{what}\n{}", h.s.to_text());
            let text = h.s.to_text();
            let read = Sketch::from_text(&text);
            assert!(read.as_ref() == Ok(&h.s), "{what}: {}\nbefore\n{}after\n{text}", read.map_or_else(|e| String::from(e.why), |_| "it reads back as another one".into()), before.to_text());
            if h.r.next() < 0.1 { look(&mut h); }
            if h.r.next() < 0.15 { drag(&mut h); }
        }
    }
    println!("{}", count.iter().map(|(k, n)| format!("{k} {} ({} refused)", n[0], n[1])).collect::<Vec<_>>().join(", "));
}
