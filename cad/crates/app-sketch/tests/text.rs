//! Writing a sketch down and reading it back.

mod common;
use common::*;

/// One of everything a sketch can hold.
fn everything() -> Sketch {
    use ConKind as K;
    let mut s = Sketch::new();
    let l = s.line([10.0, 10.0], [60.0, 10.5]).unwrap();
    let Some([a, b]) = s.entity(l).unwrap().ends() else { panic!() };
    let m = s.line(b, [60.25, 1.0 / 3.0]).unwrap();
    let c = s.circle([30.0, 40.0], 12.0).unwrap();
    let d = s.circle([31.0, 42.0], 1e-3).unwrap();
    let e = s.arc([100.0, 60.0], [120.0, 60.0], [100.0, 80.0]).unwrap();
    let dot = s.dot([-7.0, 0.1 + 0.2]).unwrap();
    let Some(Entity::Dot { p }) = s.entity(dot) else { panic!() };
    s.add_point(at(1e-300, -5e-324)).unwrap();
    s.add_point(at(-0.0, 999999.999)).unwrap();
    s.set_help(m, true);
    s.set_fixed(b, true);
    s.set_fixed(a, true);
    for k in [
        K::Level(Span::Line(l)), K::Level(Span::Points(a, p)), K::Upright(Span::Line(m)), K::Upright(Span::Points(p, b)), K::Together(a, p), K::Fix(p), K::On(p, EntityId::X), K::Middle(p, l),
        K::Parallel(l, m), K::Square(EntityId::Y, m), K::Inline(l, m), K::Tangent(c, d), K::Equal(l, m), K::Concentric(c, e), K::Alike(a, b, m), K::Len(l), K::Dist { p: a, q: b, along: None },
        K::Dist { p: a, q: b, along: Some(Axis::X) }, K::Dist { p: a, q: b, along: Some(Axis::Y) }, K::Gap(p, l), K::Apart(c, d), K::Dia(c), K::Rad(e), K::Angle(l, m),
    ] { s.tie(k).unwrap_or_else(|e| panic!("{k:?}: {e:?}")); }
    let size = s.tie(Ask::from(K::Len(l)).sum(49.5, "reach/2 + \"3\"\n \\ x²").name("width  of it").quiet()).unwrap();
    s.tie(Ask::from(K::Dia(c)).value(24.0).leader(size)).unwrap();
    s.tie(Ask::from(K::Gap(p, m)).value(-3.0)).unwrap();
    s.tie(Ask::from(K::Angle(l, m)).value(30.0).side(-2)).unwrap();
    let gone = s.tie(K::Rad(d)).unwrap();
    assert!(s.let_follow(gone));
    let last = s.tie(K::Level(Span::Line(l))).unwrap();
    s.remove(&[], &[last]);
    s
}

/// The same to the last bit, which `==` alone does not tell.
fn same(a: &Sketch, b: &Sketch) {
    assert_eq!(a, b);
    assert_eq!(a.to_text(), b.to_text());
    for (p, q) in a.points().iter().zip(b.points()) { assert_eq!((p.x.to_bits(), p.y.to_bits()), (q.x.to_bits(), q.y.to_bits())); }
    for (c, d) in a.constraints().iter().zip(b.constraints()) { assert_eq!(c.value.to_bits(), d.value.to_bits()); }
}

#[test]
fn there_and_back() {
    let s = everything();
    let t = s.to_text();
    same(&s, &Sketch::from_text(&t).unwrap());
    same(&Sketch::new(), &Sketch::from_text(&Sketch::new().to_text()).unwrap());
    // the next number is the same too
    let (mut a, mut b) = (s.clone(), Sketch::from_text(&t).unwrap());
    assert_eq!(a.line([0.0, 0.0], [1.0, 1.0]), b.line([0.0, 0.0], [1.0, 1.0]));
    // line ends of another system, and room at the end
    same(&s, &Sketch::from_text(&(t.replace('\n', "\r\n") + "\r\n\r\n")).unwrap());
}

#[test]
fn odd_numbers_survive() {
    let mut r = Rnd(12345);
    for _ in 0..3000 {
        let mut s = Sketch::new();
        for _ in 0..8 {
            // any bits that are a number within reach
            let mut one = || loop { let v = f64::from_bits(((r.next() * 2f64.powi(32)) as u64) << 32 | (r.next() * 2f64.powi(32)) as u64); if v.abs() <= FAR { return v; } };
            s.add_point(at(one(), one())).unwrap();
        }
        same(&s, &Sketch::from_text(&s.to_text()).unwrap());
    }
}

#[test]
fn it_reads_well() {
    let mut s = Sketch::new();
    let l = s.line([0.0, 5.0], [40.25, 5.0]).unwrap();
    let c = s.circle([20.0, 30.0], 12.5).unwrap();
    let Some([a, _]) = s.entity(l).unwrap().ends() else { panic!() };
    let o = s.entity(c).unwrap().centre().unwrap();
    s.set_help(c, true);
    s.set_fixed(o, true);
    s.tie(ConKind::Level(Span::Line(l))).unwrap();
    s.tie(Ask::from(ConKind::Len(l)).sum(40.25, "reach/2 + 3").name("width")).unwrap();
    s.tie(Ask::from(ConKind::Gap(o, l)).side(1)).unwrap();
    let d = s.tie(ConKind::Dist { p: a, q: o, along: None }).unwrap();
    s.let_follow(d);
    let text = "sketch 1 last 6\np1 0 5\np2 40.25 5\np3 20 30 fixed\ne1 line p1 p2\ne2 circle p3 12.5 help\nk3 level e1\nk4 len e1 = 40.25 sum \"reach/2 + 3\" name \"width\"\nk5 gap p3 e1 = 25 side 1\nk6 dist p1 p3 = 32.01562118716424 follows\nend\n";
    assert_eq!(s.to_text(), text);
}

#[test]
fn damage_is_told_in_a_sentence() {
    let good = "sketch 1 last 9\np1 0 5\np2 40 5\ne1 line p1 p2\ne4 circle p2 5\nk5 level e1\nk6 len e1 = 40\nend\n";
    assert!(Sketch::from_text(good).is_ok());
    for (from, to, why) in [
        (good, "", "This sketch is empty: not even its first line is there."),
        ("sketch 1", "sketch 5", "This sketch was saved by a newer version, which writes things this one does not know."),
        ("sketch 1", "drawing 1", "This is not the text of a sketch."),
        ("last 9", "last 4294967295", "Line 1 of this sketch is damaged: the number 4294967295 was never given."),
        ("last 9", "last -1", "Line 1 of this sketch is damaged: “-1” is not a whole number."),
        ("end\n", "", "The end of this sketch is missing."),
        ("end\n", "end\nk7 dia e4 = 3", "Line 9 of this sketch is damaged: nothing may follow after the end."),
        ("p2 40 5", "p2 4O 5", "Line 3 of this sketch is damaged: “4O” is not a number."),
        ("p2 40 5", "p2 inf 5", "Line 3 of this sketch is damaged: “inf” is not a number."),
        ("p2 40 5", "p2 1e300 5", "Line 3 of this sketch is damaged: “1e300” is far too large."),
        ("p2 40 5", "p2 40", "Line 3 of this sketch is damaged: it stops too early."),
        ("p2 40 5", "p3 40 5", "Line 3 of this sketch is damaged: p2 should come here, not p3."),
        ("p2 40 5", "p2 40 5 6", "Line 3 of this sketch is damaged: “6” means nothing here."),
        ("line p1 p2", "line p1 p1", "Line 4 of this sketch is damaged: both ends of this line are the same point."),
        ("line p1 p2", "line p1 p7", "Line 4 of this sketch is damaged: there is no p7."),
        ("circle p2 5", "circle p2 0", "Line 5 of this sketch is damaged: a radius has to be more than zero."),
        ("circle p2 5", "blob p2 5", "Line 5 of this sketch is damaged: “blob” means nothing here."),
        ("e4 circle", "e1 circle", "Line 5 of this sketch is damaged: the number 1 comes after 1."),
        ("e4 circle", "e40 circle", "Line 5 of this sketch is damaged: the number 40 was never given, the last one is 9."),
        ("level e1", "level e2", "Line 6 of this sketch is damaged: there is no e2."),
        ("level e1", "level e4", "Line 6 of this sketch is damaged: level cannot be asked of these."),
        ("k5 level", "k4 level", "Line 6 of this sketch is damaged: the number 4 is used twice."),
        ("= 40", "= -40", "Line 7 of this sketch is damaged: a size is never below zero."),
        ("= 40", "", "Line 7 of this sketch is damaged: it stops too early."),
        ("= 40", "= 40 sum \"a", "Line 7 of this sketch is damaged: a text in quotes is missing or has no end."),
        ("= 40", "= 40 side 7", "Line 7 of this sketch is damaged: “7” is no side of it."),
        ("= 40", "= 40 as k5", "This sketch is damaged: k6 takes its number from k5, which gives none."),
        ("= 40", "= 40 as k6", "This sketch is damaged: k6 takes its number from k6, which gives none."),
    ] {
        let t = good.replace(from, to);
        assert_ne!(t, good);
        assert_eq!(Sketch::from_text(&t).expect_err(&t).why, why, "{t}");
    }
}

/// Letters that do the most harm.
const ODD: &[u8] = b" \n\"\\0123456789-.epkXYsideas=\x00\xff";

/// Works with a sketch as a screen would.
fn work(mut s: Sketch) {
    s.state();
    s.guess(&[], None);
    s.snap(at(11.0, 10.0), 2.0, &Pen::default());
    for p in s.used() { s.label_point(p); }
    let ids: Vec<EntityId> = s.entities().iter().map(|e| e.id).collect();
    for e in ids { for to in [at(30.0, 20.0), at(-40.0, 0.0)] { Drag::entity(e, at(12.0, 10.0)).step(&mut s, to); } }
    s.solve();
    for w in s.ways() { Follow::new(&s, &w).to(w.amp); }
}

/// Whatever is done to a text, reading it either fails with a sentence or gives a sketch that can be used.
#[test]
fn any_damage_is_safe() {
    let good = everything().to_text();
    let (mut tried, mut read) = (0, 0);
    let mut check = |t: &str| {
        tried += 1;
        match Sketch::from_text(t) {
            Err(e) => assert!(e.why.ends_with(".") && e.why.english().starts_with(char::is_uppercase), "{e:?}"),
            Ok(s) => { same(&s, &Sketch::from_text(&s.to_text()).unwrap()); s.regions(); read += 1; if read % 50 == 0 { work(s); } }
        }
    };
    for i in (0..good.len()).filter(|&i| good.is_char_boundary(i)) { check(&good[..i]); check(&good[i..]); }
    let lines: Vec<&str> = good.lines().collect();
    for i in 0..lines.len() {
        let mut l = lines.clone();
        l.remove(i);
        check(&l.join("\n"));
        for j in 0..lines.len() { let mut l = lines.clone(); l.swap(i, j); check(&l.join("\n")); }
    }
    let mut r = Rnd(7);
    for _ in 0..20000 {
        let mut b = good.clone().into_bytes();
        for _ in 0..1 + r.below(4) {
            let (i, c) = (r.below(b.len()), r.pick(ODD).unwrap());
            match r.below(3) { 0 => b[i] = c, 1 => b.insert(i, c), _ => { b.remove(i); } }
        }
        check(&String::from_utf8_lossy(&b));
    }
    println!("{tried} damaged texts, {read} of them still a sketch");
}
