//! Texts in sketches: where their letters stand, and what is made out of them.
use app_doc::steps::*;
use app_doc::{At, Key, Part, Project, What};
use app_engine::lettering::{Want, is_letter, set, text_of};
use app_engine::letters::{self, Letter};
use app_engine::shape::{Shape, extent};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{ConKind, EntityId, Piece, Place, Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::collections::BTreeSet;
use std::f64::consts::PI;

mod common;

fn q(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = build(&e, p);
    for d in &b.steps { assert_eq!(d.is, Is::Fine, "{:?}", p.step(d.id).unwrap().does); assert!(d.remarks.is_empty(), "{:?}", d.remarks); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    common::said(&e, p, &b);
    b
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() <= off, "{a} instead of {b}"); }
fn loop_area(r: &[(u32, Piece)]) -> f64 { app_sketch::area(r.iter().map(|p| &p.1)).abs() }
fn area(s: &Shape) -> f64 { loop_area(&s.outer) - s.holes.iter().map(|h| loop_area(h)).sum::<f64>() }
fn ink(l: &[Letter]) -> f64 { l.iter().flat_map(|l| &l.shapes).map(area).sum() }
/// The same words as they are set by themselves.
fn plain(words: &str, tall: f64) -> Vec<Letter> { letters::set(words, tall, &Stroke::Normal, &Stand::Left, Point2::ZERO, 0.0).unwrap() }

fn dot(s: &mut Paper, x: f64, y: f64) -> u32 { let p = s.add_point(q(x, y)).unwrap(); s.dot(p).unwrap().number() }
fn text(on: u32, words: &str, tall: f64) -> Lettering { Lettering { id: 1, on, words: words.into(), tall: tall.into(), ..Default::default() } }
fn want(t: &Lettering) -> Want { let p = Part::new("t"); Want::new(&p, &p.values(), t).unwrap() }
fn part(s: Paper, texts: Vec<Lettering>, h: f64) -> (Part, u32) {
    let mut p = Part::new("t");
    let of = p.add(Does::Sketch(Sketch { draw: Drawing(s), texts, ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: h.into(), ..Default::default() }));
    (p, of)
}
/// Where the foot of each letter stands: the middle of its lower edge, for letters that all stand on their line.
fn feet(s: &Paper, t: &Lettering) -> Vec<(Point2, f64)> {
    // seen in the frame of the letter: the direction its uprights have comes from its first straight line
    set(s, &want(t)).unwrap().iter().map(|l| {
        let up = l.shapes.iter().flat_map(|s| &s.outer).filter_map(|(_, p)| if let Piece::Line { a, b } = p { Some(*b - *a) } else { None }).max_by(|a, b| a.norm().total_cmp(&b.norm())).unwrap();
        (l.mid, up.y.atan2(up.x))
    }).collect()
}

#[test]
fn from_a_point_it_is_the_same_text() {
    let mut s = Paper::new();
    let on = dot(&mut s, 4.0, 7.0);
    let l = set(&s, &want(&text(on, "Hx 8%\ngäi", 10.0))).unwrap();
    near(ink(&l), ink(&plain("Hx 8%\ngäi", 10.0)), 1e-9);
    // it begins at the point and stands on it, the next line below
    let (lo, hi) = extent(&l[0].shapes);
    near(lo.x, 4.0, 1e-9); near(lo.y, 7.0, 1e-9); near(hi.y, 17.0, 1e-9);
    let (lo, _) = extent(&l.iter().find(|l| l.sign == "ä").unwrap().shapes);
    near(lo.y, 7.0 - 17.5, 0.3);
    // turned by a quarter it goes up
    let t = Lettering { turn: 90.0.into(), ..text(on, "HH", 10.0) };
    let (lo, hi) = extent(&set(&s, &want(&t)).unwrap().iter().flat_map(|l| l.shapes.clone()).collect::<Vec<_>>());
    near(hi.x, 4.0, 1e-9); near(lo.x, -6.0, 1e-9); near(lo.y, 7.0, 1e-9);
    // every line has a number that no other has, and that says to which text it belongs
    let mut seen = BTreeSet::new();
    for (n, _) in l.iter().flat_map(|l| &l.shapes).flat_map(Shape::all) { assert!(seen.insert(*n) && is_letter(*n) && text_of(*n) == Some(1)); }
    assert!(!is_letter(7) && !is_letter(EntityId::X.number()) && text_of(3).is_none());
}

#[test]
fn letters_are_pulled_up_and_are_holes_in_a_plate() {
    let mut s = Paper::new();
    let on = dot(&mut s, 5.0, 5.0);
    let (p, _) = part(s.clone(), vec![text(on, "Rust 80", 8.0)], 2.0);
    let b = fine(&p);
    assert_eq!(b.bodies.len(), 6);
    near(volume(&b), ink(&plain("Rust 80", 8.0)) * 2.0, 1e-5);
    // the islands of the 8 and the 0 stay on their own, as a stencil shows
    s.rect([0.0, 0.0], [60.0, 20.0]).unwrap();
    let (p, of) = part(s, vec![text(on, "Rust 80", 8.0)], 2.0);
    let b = fine(&p);
    assert_eq!(b.bodies.len(), 5, "R and 0 have one, 8 has two");
    near(volume(&b), (1200.0 - ink(&plain("Rust 80", 8.0))) * 2.0, 1e-5);
    // a file keeps it, and is of the version that knows it
    let mut f = Project::new("t");
    f.add(What::Part(p.clone()));
    let t = f.write();
    assert!(t.starts_with("(cad-project 27 "), "{}", &t[..30]);
    assert_eq!(Project::read(&t).unwrap().items[0].part().unwrap().step(of), p.step(of));
}

#[test]
fn round_a_circle() {
    let mut s = Paper::new();
    let c = s.circle([10.0, 5.0], 30.0).unwrap();
    s.set_help(c, true);
    for (back, sign) in [(true, 1.0), (false, -1.0)] {
        let t = Lettering { stand: Stand::Middle, back, lift: 2.0.into(), ..text(c.number(), "HIIH", 6.0) };
        let l = set(&s, &want(&t)).unwrap();
        for l in &l { near(l.mid.dist(q(10.0, 5.0)), 30.0 + sign * 5.0, 1e-9); }
        // it stands upright: over the top outside, or at the bottom inside, and reads from the left
        near(l[0].mid.x + l[3].mid.x, 20.0, 1e-6);
        assert!(l[0].mid.x < l[3].mid.x && (l[0].mid.y - 5.0) * sign > 0.0);
        near(l[0].mid.y, l[3].mid.y, 1e-6);
        // moved along by a quarter, as exactly as the file keeps numbers: 4 places, which the letters see from further out
        let r = set(&s, &want(&Lettering { shift: (30.0 * PI / 2.0).into(), ..t })).unwrap();
        for (a, b) in l.iter().zip(&r) { let (a, b) = (a.mid - q(10.0, 5.0), b.mid - q(10.0, 5.0)); near(b.x, a.y * sign, 6e-5); near(b.y, -a.x * sign, 6e-5); }
    }
    // it grows with its circle, and says so where it does not fit
    let d = s.add(ConKind::Dia(c).value(60.0)).unwrap().id();
    let t = text(c.number(), "GEAR 12", 6.0);
    let (mut p, of) = part(s, vec![t], 1.0);
    let v = volume(&fine(&p));
    near(v, ink(&plain("GEAR 12", 6.0)), 1e-5);
    p.set_text(&At::Step(of, Key("size", d.number())), "90").unwrap();
    near(volume(&fine(&p)), v, 1e-5);
    p.set_text(&At::Step(of, Key("size", d.number())), "8").unwrap();
    let b = build(&Engine::default(), &p);
    let Is::Fails(f) = &b.steps[0].is else { panic!("{:?}", b.steps[0].is) };
    assert!(f.why.starts_with("The text is longer than its line. Up to "), "{:?}", f.why);
    let most: f64 = f.why.english().split(' ').nth(9).unwrap().parse().unwrap();
    p.set_text(&At::Step(of, Key("tall", 1)), &most.to_string()).unwrap();
    assert_eq!(build(&Engine::default(), &p).steps[0].is, Is::Fine, "it fits as it was told");
}

#[test]
fn along_curves_letters_stand_evenly() {
    let mut s = Paper::new();
    let l: Vec<Place> = [[0.0, 0.0], [30.0, 18.0], [60.0, -10.0], [100.0, 5.0]].iter().map(|p| (*p).into()).collect();
    let way = s.spline(&l, false).unwrap().ents[0];
    s.set_help(way, true);
    let ell = s.ellipse([0.0, 100.0], [40.0, 100.0], 15.0).unwrap().ents[0];
    s.set_help(ell, true);
    let arc = s.arc_through([0.0, 200.0], [50.0, 200.0], [25.0, 215.0]).unwrap().ents[0];
    for e in [way, ell, arc] {
        let piece = s.piece(e).unwrap();
        for back in [false, true] {
            let t = Lettering { back, gap: 0.7.into(), ..text(e.number(), "IIIIIIII", 4.0) };
            let l = feet(&s, &t);
            let flat = plain("IIIIIIII", 4.0);
            let step = flat[1].mid.x - flat[0].mid.x + 0.7;
            let round = piece.start().dist(piece.end()) < 1e-9;
            let len = piece.length();
            let at: Vec<f64> = l.iter().map(|(m, _)| {
                // half its height over the line, square to it
                near(piece.distance(*m), 2.0, 1e-6);
                let t = piece.nearest(*m);
                let (mut lo, mut hi) = (0.0, len);
                for _ in 0..60 { let c = (lo + hi) / 2.0; if piece.after(c) < t { lo = c; } else { hi = c; } }
                (lo + hi) / 2.0
            }).collect();
            for w in at.windows(2) { let d = (w[1] - w[0]) * if back { -1.0 } else { 1.0 }; near(if round { d.rem_euclid(len) } else { d }, step, 1e-5); }
            for ((m, up), s) in l.iter().zip(&at) { let (p, d) = piece.at(piece.after(*s)); let n = *m - p; near(n.dot(d), 0.0, 1e-5); near(((up - n.y.atan2(n.x)) / PI).round() * PI, up - n.y.atan2(n.x), 1e-5); }
        }
    }
    // past the end of an open line it goes on straight
    let t = Lettering { stand: Stand::Left, shift: 200.0.into(), ..text(arc.number(), "II", 4.0) };
    let l = feet(&s, &t);
    near(l[0].1, l[1].1, 1e-9);
}

#[test]
fn seen_in_a_mirror() {
    let mut s = Paper::new();
    let on = dot(&mut s, 0.0, 0.0);
    let t = Lettering { mirrored: true, ..text(on, "RP 5", 9.0) };
    let (a, b) = (set(&s, &want(&t)).unwrap(), set(&s, &want(&text(on, "RP 5", 9.0))).unwrap());
    near(ink(&a), ink(&b), 1e-9);
    let all = |l: &[Letter]| extent(&l.iter().flat_map(|l| l.shapes.clone()).collect::<Vec<_>>());
    let (x, y) = (all(&a), all(&b));
    near(x.0.x, y.0.x, 1e-9); near(x.1.x, y.1.x, 1e-9);
    // each place of the one is that of the other, seen from the other end
    for (l, r) in a.iter().zip(&b) { near(l.mid.x, x.1.x + x.0.x - r.mid.x, 1e-9); near(l.mid.y, r.mid.y, 1e-9); }
    assert!(a.len() == 3 && a[0].mid.x > a[2].mid.x);
    for p in a.iter().flat_map(|l| &l.shapes).flat_map(Shape::all) { if let Piece::Arc { a, b, c, r, .. } = &p.1 { near(a.dist(*c), *r, 1e-9); near(b.dist(*c), *r, 1e-9); } }
    let (p, _) = part(s, vec![t], 1.0);
    near(volume(&fine(&p)), ink(&b), 1e-5);
}

#[test]
fn it_goes_with_the_part() {
    let mut s = Paper::new();
    let line = s.line([0.0, 0.0], [80.0, 0.0]).unwrap();
    s.set_help(line, true);
    let (mut p, of) = part(s, vec![Lettering { stand: Stand::Middle, tall: "high".into(), ..text(line.number(), "{part} {high}", 1.0) }], 1.0);
    let n = p.add_param();
    p.rename_param(&n, "high").unwrap();
    p.set_text(&At::Param("high".into()), "7").unwrap();
    near(volume(&fine(&p)), ink(&plain("t 7", 7.0)), 1e-5);
    assert_eq!(p.users_of("high"), vec![of]);
    p.rename_param("high", "tall").unwrap();
    p.set_text(&At::Param("tall".into()), "9").unwrap();
    near(volume(&fine(&p)), ink(&plain("t 9", 9.0)), 1e-5);
    // what cannot be is told, not drawn
    let tell = |p: &Part| match &build(&Engine::default(), p).steps[0].is { Is::Fails(f) => f.why.english().to_string(), o => format!("{o:?}") };
    if let Does::Sketch(k) = &mut p.step_mut(of).unwrap().does { k.texts[0].words = "a☃".into(); }
    assert_eq!(tell(&p), "The sign ☃ is not in this font");
    if let Does::Sketch(k) = &mut p.step_mut(of).unwrap().does { k.texts[0].words = "{wide}".into(); }
    assert!(tell(&p).starts_with("A text does not work: "), "{}", tell(&p));
    if let Does::Sketch(k) = &mut p.step_mut(of).unwrap().does { (k.texts[0].words, k.texts[0].on) = ("a".into(), 99); }
    assert_eq!(tell(&p), "What the text stands on is gone");
}

/// A letter that crosses a line is cut by it like everything else.
#[test]
fn across_a_line() {
    let mut s = Paper::new();
    let on = dot(&mut s, 5.0, -5.0);
    s.rect([0.0, 0.0], [20.0, 20.0]).unwrap();
    let (p, of) = part(s, vec![text(on, "I", 10.0)], 1.0);
    let wide = letters::stroke(&Stroke::Normal, 10.0);
    let b = build(&Engine::default(), &p);
    let mut l: Vec<f64> = b.flats[&of].plan.regions.list.iter().map(|r| r.area).collect();
    l.sort_by(f64::total_cmp);
    assert_eq!(l.len(), 3);
    for (a, b) in l.iter().zip([wide * 5.0, wide * 5.0, 400.0 - wide * 5.0]) { near(*a, b, 1e-9); }

}

/// Taken as a whole, a text stays what a step is made of, whatever it says later.
#[test]
fn a_whole_text_is_one_choice() {
    use app_engine::lettering::whole;
    let mut s = Paper::new();
    s.rect(q(-40.0, -20.0), q(40.0, 20.0)).unwrap();
    let on = dot(&mut s, -20.0, -4.0);
    let (mut p, of) = part(s, vec![text(on, "B8", 10.0)], 2.0);
    let ink = |w: &str| 2.0 * ink(&plain(w, 10.0));
    // the plate has the letters as holes, which is the usual choice
    let all = volume(&fine(&p));
    near(all, 2.0 * 80.0 * 40.0 - ink("B8"), 1e-3);
    let e = p.steps[1].id;
    let set = |p: &mut Part, l: Vec<Region>| if let Does::Extrude(e) = &mut p.step_mut(e).unwrap().does { e.shapes = l; };
    set(&mut p, vec![Region { lines: vec![whole(1)], at: [0.0; 2] }]);
    near(volume(&fine(&p)), ink("B8"), 1e-3);
    let say = |p: &mut Part, w: &str| if let Does::Sketch(k) = &mut p.step_mut(of).unwrap().does { k.texts[0].words = w.into(); };
    say(&mut p, "A4 mm");
    near(volume(&fine(&p)), ink("A4 mm"), 1e-3);
    // without the text there is nothing left to make it from
    if let Does::Sketch(k) = &mut p.step_mut(of).unwrap().does { k.texts.clear(); }
    let b = build(&Engine::default(), &p);
    assert!(!matches!(b.steps[1].is, Is::Fine), "the plate is not what was meant");
}

/// The sides of a wall along letters are known by the line and the side, so no number may be too large for that.
#[test]
fn walls_along_letters_keep_their_names() {
    use app_sketch::Flank;
    let t = Lettering { id: 1023, stroke: Stroke::Bold, ..text(2, "Ag@%&8\u{00c4}#\u{00df}", 30.0) };
    let mut s = Paper::new();
    dot(&mut s, 0.0, 0.0);
    let t = Lettering { on: s.entities()[0].id.number(), ..t };
    let l = set(&s, &want(&t)).unwrap();
    let mut seen = BTreeSet::new();
    for (n, _) in l.iter().flat_map(|l| &l.shapes).flat_map(Shape::all) {
        assert!(seen.insert(*n) && *n < Flank::MOST && text_of(*n) == Some(1023) && *n != app_engine::lettering::whole(1023));
        assert_eq!(Flank::read(Flank::Left.of(*n)).unwrap().0, *n);
        assert!(Flank::read(*n).is_none());
    }
    assert!(!is_letter(Flank::Left.of(5)) && !is_letter(Flank::End.of(FIRST_LETTER)));
    let most = [Stroke::Thin, Stroke::Normal, Stroke::Bold].iter().flat_map(|k| ('!'..='\u{17f}').filter_map(|c| letters::set(&c.to_string(), 10.0, k, &Stand::Left, Point2::ZERO, 0.0).ok())).flatten().flat_map(|l| l.shapes).flat_map(|q| q.all().map(|p| p.0).collect::<Vec<_>>()).max().unwrap();
    assert!(most < 255, "{most} lines in one letter");
    // letters by themselves can be drawn as a wall along their outlines
    let mut p = Part::new("t");
    let of = p.add(Does::Sketch(Sketch { draw: Drawing(s), texts: vec![Lettering { words: "HO".into(), stroke: Stroke::Bold, ..t }], ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: 2.0.into(), thin: Some(0.5.into()), ..Default::default() }));
    assert!(volume(&fine(&p)) > 10.0);
}
const FIRST_LETTER: u32 = 1 << 27;
