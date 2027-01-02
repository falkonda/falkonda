//! Views that look straight at something slanted, that show only a piece, that lay several planes of a cut out flat, and long parts
//! that are shortened. Each has to follow what ISO 128-3 asks for, and every size in them has to be that of the part.
use app_paper::*;
use crate::common::*;
use crate::files::{covers, dxf, page, pdf_of};
use kern_math::{Vec2, Vec3};
use std::f64::consts::TAU;

fn of(b: &Body) -> Solids { Solids::new(std::slice::from_ref(b)) }
/// The slanted face of a wedge, and where it looks.
fn slant(b: &Body, turn: f64) -> (Ref, Vec3) { let n = v3(turn.cos(), 0.0, turn.sin()); (plane(b, n, v3(60.0, 0.0, 20.0).dot(n)), n) }
fn sheet() -> (Sheet, ViewId) { let mut p = Sheet::new(Paper::A2, false); let v = p.add(What::From(Look::FRONT), v2(180.0, 280.0)); (p, v) }
fn shown(d: &Drawing, id: ViewId) -> Shown { d.views.iter().find(|v| v.view == id).unwrap().clone() }
/// Where a place of the part is on the paper in a view.
fn on(d: &Drawing, id: ViewId, p: Vec3) -> Vec2 { let s = shown(d, id); s.paper(s.look.at(p)) }
fn lines(d: &Drawing, id: ViewId, layer: Layer) -> Vec<Trace> { d.items.iter().filter(|i| i.layer == layer && matches!(i.of, Tag::Line { view, .. } | Tag::View(view) if view == id)).filter_map(|i| if let Draw::Line { trace, .. } = &i.draw { Some(trace.clone()) } else { None }).collect() }
fn all_words(d: &Drawing) -> Vec<String> { d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect() }
fn dist_to(l: &[Trace], p: Vec2) -> f64 { l.iter().map(|t| t.nearest(p).1).fold(f64::INFINITY, f64::min) }

/// The numbers of a drawing, each with whether it is round.
fn values(s: &Sheet, d: &Drawing) -> Vec<(f64, String)> { d.sizes.iter().map(|m| (m.value, s.get(m.size).unwrap().what.name().to_string())).collect() }

/// What one draws and what lies in the files is the same: every visible line, and every word.
fn files_agree(name: &str, d: &Drawing) {
    let f = dxf(&d.dxf());
    let p = pdf_of(&d.pdf());
    let (_, runs, words, _) = page(&p);
    let h = d.h;
    let pdf: Vec<Trace> = runs.iter().map(|r| Trace::Run(r.1.clone())).collect();
    let own: Vec<Trace> = d.items.iter().filter(|i| i.layer == Layer::Visible).flat_map(|i| i.strokes(0.001)).map(Trace::Run).collect();
    let cad: Vec<Trace> = f.all.iter().filter(|t| t.layer == "VISIBLE").flat_map(|t| t.traces()).map(|t| Trace::Run(t.points(0.0005).into_iter().map(|p| v2(p.x, h - p.y)).collect())).collect();
    assert!(!own.is_empty(), "{name}");
    assert_eq!(covers(&own, &pdf, 0.01), None, "{name}: a line is missing in the PDF");
    assert_eq!(covers(&own, &cad, 0.01), None, "{name}: a line is missing in the DXF");
    assert_eq!(covers(&cad, &own, 0.01), None, "{name}: the DXF has a line too many");
    let mut a: Vec<String> = all_words(d).into_iter().filter(|w| !w.trim().is_empty()).collect();
    let mut b: Vec<String> = words.into_iter().map(|w| w.1).filter(|w| !w.trim().is_empty()).collect();
    (a.sort(), b.sort());
    assert_eq!(a, b, "{name}: words of the PDF");
}

/// ISO 128-3: a view from a direction of its own stands along that direction, shows the face in its true shape, and where it is taken from
/// is told by an arrow with a capital letter that is repeated above the view.
#[test]
fn straight_onto_a_slanted_face() {
    for turn in [0.2, 0.6, 1.1, 1.4] {
        let b = wedge(turn);
        let all = of(&b);
        let (mut p, v) = sheet();
        let (r, n) = slant(&b, turn);
        let (ids, room) = p.straight_on(&all, v, &r).unwrap();
        assert!(room && ids.len() == 1, "{turn}");
        let id = ids[0];
        let d = p.draw(&all);
        let s = shown(&d, id);
        assert!(s.look.to.dist(n) < 1e-9, "{turn}: looks along {:?}", s.look.to);
        // both holes are true circles of their own size, at their own distance
        let round: Vec<(Vec2, f64)> = lines(&d, id, Layer::Visible).into_iter().filter_map(|t| match t { Trace::Arc { c, r, sweep, .. } if sweep.abs() > TAU - 1e-6 => Some((c, r)), _ => None }).collect();
        let k = s.scale();
        for r in [5.0, 2.5] { assert!(round.iter().any(|c| (c.1 - r * k).abs() < 1e-6), "{turn}: no circle of {r}: {round:?}"); }
        let at = |r: f64| round.iter().find(|c| (c.1 - r * k).abs() < 1e-6).unwrap().0;
        near(at(5.0).dist(at(2.5)), v2(10.0, 12.0).norm() * k, 1e-6, "between the holes");
        // in line: between both views one only goes along the direction of the look
        let way = Look::FRONT.at(n).normalized().unwrap();
        let way = v2(way.x, -way.y).perp();
        let first = (on(&d, id, b.at[0]) - on(&d, v, b.at[0])).dot(way);
        if !p.view(id).unwrap().loose { for q in &b.at { near((on(&d, id, *q) - on(&d, v, *q)).dot(way), first, 1e-6, "in line"); } }
        // an arrow, its letter, and the same letter above the view
        let name = p.view(id).unwrap().name.clone();
        assert!(name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase()), "{name}");
        assert_eq!(all_words(&d).iter().filter(|w| **w == name).count(), 2 + d.items.iter().filter(|i| i.of == Tag::Frame && matches!(&i.draw, Draw::Text(t) if t.text == name)).count(), "{turn}: {:?}", all_words(&d));
        // asked for twice it says so, and nothing is added
        let n = p.views.len();
        assert!(p.straight_on(&all, v, &r).is_err() && p.views.len() == n);
    }
}

/// It may stand anywhere, and may be turned straight; then it says which way it was turned and by how much.
#[test]
fn a_slanted_view_turned_straight() {
    let b = wedge(0.6);
    let all = of(&b);
    let (mut p, v) = sheet();
    let (r, n) = slant(&b, 0.6);
    let id = p.straight_on(&all, v, &r).unwrap().0[0];
    let before = p.draw(&all);
    p.set_level(&all, id, true);
    let d = p.draw(&all);
    let s = shown(&d, id);
    assert!(s.look.to.dist(n) < 1e-9);
    assert!(s.look.right.y.abs() < 1e-9 || s.look.up.y.abs() < 1e-9, "stands straight");
    // what the sheet says without the part is the same
    let told = p.look(id).unwrap();
    assert!(told.to.dist(n) < 1e-9 && told.right.dist(s.look.right) < 1e-9 && told.up.dist(s.look.up) < 1e-9);
    let (a, z) = (shown(&before, id).look, s.look);
    let turn = a.right.dot(z.right).clamp(-1.0, 1.0).acos().to_degrees();
    let said = all_words(&d).into_iter().find(|w| w.contains('↶') || w.contains('↷')).expect("says that it is turned");
    assert!(said.contains(&format!(" {turn:.1}°")), "{said}: {turn}");
    p.set_level(&all, id, false);
    assert!(shown(&p.draw(&all), id).look.right.dist(a.right) < 1e-9);
}

/// One that leans in two directions needs a view from the side first, in which it is seen as a line.
#[test]
fn what_leans_twice_gets_two_views() {
    let mut rnd = Rnd(77);
    let mut two = 0;
    for _ in 0..12 {
        let t = kern_math::Transform::rotation(Vec3::ZERO, rnd.dir(), rnd.between(0.2, 1.2)).unwrap();
        let b = placed(wedge(0.6), 1, t);
        let all = of(&b);
        let n = t.vector(v3(0.6f64.cos(), 0.0, 0.6f64.sin()));
        let (mut p, v) = sheet();
        let r = slant(&b, 0.6).0;
        let (ids, _) = p.straight_on(&all, v, &r).unwrap();
        let d = p.draw(&all);
        assert!(shown(&d, *ids.last().unwrap()).look.to.dist(n) < 1e-6);
        if ids.len() == 2 { two += 1; assert!(shown(&d, ids[0]).look.to.dot(n).abs() < 1e-6, "the face is a line in the first one"); }
        assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    }
    assert!(two >= 10, "{two}");
}

/// Nothing but the face: what lies behind it stays away, and its sizes are still there.
#[test]
fn only_the_face() {
    let b = wedge(0.6);
    let all = of(&b);
    let (mut p, v) = sheet();
    let (r, _) = slant(&b, 0.6);
    let id = p.straight_on(&all, v, &r).unwrap().0[0];
    let full = lines(&p.draw(&all), id, Layer::Visible).len();
    p.view_mut(id).unwrap().only = true;
    let d = p.draw(&all);
    let l = lines(&d, id, Layer::Visible);
    assert!(l.len() <= full && l.len() >= 6, "{} of {full}", l.len());
    assert!(lines(&d, id, Layer::Hidden).is_empty());
    let k = shown(&d, id).scale();
    let (w, h) = (shown(&d, id).on.w(), shown(&d, id).on.h());
    let diag = (36.0f64.powi(2) + 40.0f64.powi(2)).sqrt() * k;
    assert!(w <= diag + 1e-6 && h <= diag + 1e-6, "{w} {h}");
    for l in p.missing(&all) { p.cure(&l); }
    assert!(p.missing(&all).is_empty(), "{:?}", p.missing(&all).iter().map(|l| l.why.english().to_string()).collect::<Vec<_>>());
}

/// ISO 128-3: a view that shows only a piece ends at a thin line, drawn by hand or straight with zigzags. Nothing of it lies outside.
#[test]
fn cut_off_by_a_line() {
    let b = plate();
    let all = of(&b);
    for wavy in [true, false] {
        let mut p = Sheet::new(Paper::A3, false);
        let v = p.add(What::From(Look::ABOVE), v2(150.0, 150.0));
        let whole = p.draw(&all);
        let m = on(&whole, v, v3(30.0, 30.0, 0.0));
        let ring: Vec<Vec2> = if wavy { (0..90).map(|i| { let t = i as f64 / 90.0 * TAU; m + v2(t.cos(), t.sin()) * (28.0 + 1.0 * (5.0 * t).sin()) }).collect() } else { [(-60.0, -60.0), (33.0, -60.0), (33.0, 60.0), (-60.0, 60.0)].map(|(x, y)| m + v2(x, y)).to_vec() };
        p.crop(&all, v, &ring, wavy).unwrap();
        let d = p.draw(&all);
        let l = lines(&d, v, Layer::Visible);
        let inside = |q: Vec2| { let mut n = 0; for i in 0..ring.len() { let (a, b) = (ring[i], ring[(i + 1) % ring.len()]); if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) { n += 1; } } n % 2 == 1 };
        let edge = |q: Vec2| (0..ring.len()).map(|i| Trace::line(ring[i], ring[(i + 1) % ring.len()]).nearest(q).1).fold(f64::INFINITY, f64::min);
        for t in &l { for i in 0..=20 { let q = t.at(i as f64 / 20.0); assert!(inside(q) || edge(q) < 1.0, "{wavy}: {q:?} is outside"); } }
        // everything inside is still there
        for t in lines(&whole, v, Layer::Visible) { for i in 0..=40 { let q = t.at(i as f64 / 40.0); if inside(q) && edge(q) > 1.0 { assert!(dist_to(&l, q) < 1e-6, "{wavy}: {q:?} is gone"); } } }
        // the line itself is thin
        let thin = lines(&d, v, Layer::Thin);
        assert!(!thin.is_empty() && thin.iter().all(|t| (0..=20).all(|i| edge(t.at(i as f64 / 20.0)) < 3.5)), "{wavy}");
        // a size from inside to what is gone is refused, one inside is not
        let (a, far) = (round_at(&b, 8.0, v3(30.0, 30.0, 0.0)), plane(&b, Vec3::X, 120.0));
        assert!(p.can(&all, v, &Measure::Diameter { of: a }));
        assert!(!p.can(&all, v, &Measure::Distance { a, b: far, along: Along::Across }));
        files_agree("cut off", &d);
        // back to all of it
        p.view_mut(v).unwrap().crop = None;
        assert_eq!(lines(&p.draw(&all), v, Layer::Visible).len(), lines(&whole, v, Layer::Visible).len());
        assert!(p.crop(&all, v, &[v2(1.0, 1.0), v2(5.0, 1.0), v2(5.0, 5.0)], wavy).is_err(), "nothing inside");
        assert!(p.crop(&all, v, &[m, m + v2(20.0, 20.0), m + v2(20.0, 0.0), m + v2(0.0, 20.0)], wavy).is_err(), "crosses itself");
        assert!(p.view(v).unwrap().crop.is_none());
    }
}

/// ISO 128-3: planes that meet at an angle are turned into one. Along the cut every distance is the one that one walks in the plan.
#[test]
fn several_planes_laid_flat() {
    for holes in [vec![90.0, 210.0, 330.0], vec![20.0, 92.0, 164.0, 236.0, 308.0], vec![10.0, 170.0, 200.0]] {
        let b = flange(&holes);
        let all = of(&b);
        for (i, j) in [(0, 1), (1, 2)] {
            let mut p = Sheet::new(Paper::A2, false);
            let v = p.add(What::From(Look::ABOVE), v2(250.0, 220.0));
            let at = |a: f64| round_at(&b, 4.5, v3(38.0 * a.to_radians().cos(), 38.0 * a.to_radians().sin(), 0.0));
            let (id, room) = p.cut_along(&all, v, &[at(holes[i]), round_at(&b, 15.0, Vec3::ZERO), at(holes[j])]).unwrap();
            assert!(room);
            let d = p.draw(&all);
            let s = shown(&d, id);
            // the whole flange, as long as it is round
            let long = s.on.w().max(s.on.h());
            near(long, 100.0 * s.scale(), 1e-3, "as long as the way through it");
            near(s.on.w().min(s.on.h()), 12.0 * s.scale(), 1e-3, "as thick");
            // walls of both holes and of the bore: seen where they are from the middle
            let up = s.on.h() > s.on.w();
            let mid = s.on.mid();
            let mut off: Vec<f64> = lines(&d, id, Layer::Visible).iter().filter_map(|t| match t { Trace::Line { a, b } if (if up { a.y - b.y } else { a.x - b.x }).abs() < 1e-6 => Some(((if up { a.y - mid.y } else { a.x - mid.x }) / s.scale() * 1000.0).round() / 1000.0), _ => None }).collect();
            off.sort_by(f64::total_cmp);
            off.dedup();
            for w in [50.0, 42.5, 33.5, 15.0] { for w in [w, -w] { assert!(off.iter().any(|o| (o - w).abs() < 1e-3), "{holes:?} {i} {j}: no wall at {w}: {off:?}"); } }
            // one letter pair, at both ends of the line and above
            assert!(all_words(&d).iter().any(|w| w.starts_with("A-A")), "{:?}", all_words(&d));
            files_agree("unfolded", &d);
        }
    }
}

/// A long part is shortened: the paper is shorter, every size is that of the part, and two thin lines with a zigzag show the gap.
#[test]
fn a_long_part_shortened() {
    let b = axle();
    let all = of(&b);
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::FRONT), v2(200.0, 150.0));
    p.scale = 1.0;
    p.shorten(&all, v).unwrap();
    let d = p.draw(&all);
    let s = shown(&d, v);
    assert!(s.on.h() < 250.0, "{:?}", s.on);
    near(s.on.w(), 20.0, 1e-6, "as wide as before");
    let long = Measure::Distance { a: plane(&b, Vec3::Z, 900.0), b: plane(&b, -Vec3::Z, 0.0), along: Along::Up };
    let id = p.measure(v, long);
    let d = p.draw(&all);
    near(d.sizes.iter().find(|m| m.size == id).unwrap().value, 900.0, 1e-9, "all of it");
    assert!(words(&d, id).contains(&"900".to_string()), "{:?}", words(&d, id));
    assert_eq!(lines(&d, v, Layer::Thin).len() % 2, 0);
    assert!(lines(&d, v, Layer::Thin).len() >= 2);
    files_agree("shortened", &d);
    p.whole(&all, v);
    near(shown(&p.draw(&all), v).on.h(), 900.0, 1e-6, "all of it again");
    // a short one has nothing that could be left out
    let all = of(&block(25.0, 20.0, 15.0));
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::ABOVE), v2(200.0, 150.0));
    assert!(p.shorten(&all, v).is_err());
}

/// 21 drawings made by themselves, of parts whose sizes are known: everything is told, every number is right, nothing touches, and the
/// files show the same.
#[test]
fn sizes_agree_with_the_part() {
    let mut rnd = Rnd(4711);
    let tenth = |x: f64| (x * 10.0).round() / 10.0;
    for n in 0..21 {
        // what may stand in the drawing, what has to, and the part
        let (name, b, may, must): (String, Body, Vec<f64>, Vec<f64>) = match n % 3 {
            0 => {
                let (turn, len, w) = (rnd.between(0.15, 1.35), tenth(rnd.between(30.0, 50.0)), tenth(rnd.between(30.0, 60.0)));
                let (r, q) = (tenth(rnd.between(2.0, 5.0)), tenth(rnd.between(1.5, 3.0)));
                let (a, c) = (v2(tenth(rnd.between(15.0, 21.0)), tenth(rnd.between(16.0, 20.0))), v2(tenth(rnd.between(6.0, 8.0)), tenth(rnd.between(6.0, 8.0))));
                let (h, x) = (20.0 + len * turn.cos(), 60.0 - len * turn.sin());
                let on = |v: f64, l: f64| [v, l - v];
                let may = [on(a.x, len), on(c.x, len), on(a.y, w), on(c.y, w), [60.0, w], [h, h - 20.0], [20.0, x], [60.0 - x, len], [a.x - c.x, a.y - c.y], [2.0 * r, 2.0 * q], [turn.to_degrees(), 90.0 - turn.to_degrees()], [180.0 - turn.to_degrees(), 90.0 + turn.to_degrees()]].concat();
                (format!("wedge {turn:.3}"), wedge_of(turn, len, w, [(a, r, 12.0), (c, q, 6.0)]), may, vec![2.0 * r, 2.0 * q, 60.0, w, h])
            }
            1 => {
                let first = tenth(rnd.between(0.0, 360.0));
                let gaps = [tenth(rnd.between(60.0, 150.0)), tenth(rnd.between(60.0, 150.0))];
                let at = [first, first + gaps[0], first + gaps[0] + gaps[1]];
                let mut may = vec![100.0, 12.0, 30.0, 9.0, 15.0, 5.0, 7.0, 76.0];
                let p: Vec<Vec2> = at.iter().map(|a: &f64| v2(38.0 * a.to_radians().cos(), 38.0 * a.to_radians().sin())).chain([v2(0.0, 0.0)]).collect();
                for a in &p { for b in &p { may.extend([(a.x - b.x).abs(), (a.y - b.y).abs(), a.dist(*b)]); } }
                (format!("flange {at:?}"), flange(&at), may, vec![100.0, 12.0, 30.0, 9.0])
            }
            _ => {
                let (r, big) = (tenth(rnd.between(4.0, 8.0)), tenth(rnd.between(9.0, 14.0)));
                let (end, long) = (tenth(rnd.between(30.0, 60.0)), tenth(rnd.between(700.0, 1500.0)));
                (format!("axle {r} {big} {end} {long}"), axle_of(r, big, end, long), vec![2.0 * r, 2.0 * big, end, long, long - end, long - 2.0 * end], vec![2.0 * r, 2.0 * big, long])
            }
        };
        let all = of(&b);
        let p = Sheet::propose(&all, &Wish::default());
        let d = p.draw(&all);
        let v = values(&p, &d);
        for (x, what) in &v { assert!(may.iter().any(|m| (m - x).abs() < 1e-3), "{name}: {what} of {x} is not of this part"); }
        for m in must { assert!(v.iter().any(|(x, _)| (m - x).abs() < 1e-3), "{name}: {m} is not told: {v:?}"); }
        assert!(p.missing(&all).is_empty(), "{name}: {:?}", p.missing(&all).iter().map(|l| l.why.english().to_string()).collect::<Vec<_>>());
        assert!(d.troubles.is_empty(), "{name}: {:?}", d.troubles);
        assert_eq!(d.sizes.iter().filter(|s| s.tight).count(), 0, "{name}: sizes touch something");
        // the view that makes it special is there
        match n % 3 { 0 => assert!(p.views.iter().any(|v| matches!(v.what, What::Beside { onto: Some(_), .. })), "{name}"), 1 => assert!(p.views.iter().any(|v| matches!(v.what, What::Section { .. })), "{name}"), _ => assert!(p.views.iter().any(|v| !v.breaks.is_empty()), "{name}") }
        files_agree(&name, &d);
        // in a file and back
        let t = p.to_text();
        let q = Sheet::from_text(&t).unwrap_or_else(|e| panic!("{name}: {}", e.english()));
        assert_eq!(p, q, "{name}");
        assert_eq!(q.draw(&all), d, "{name}");
    }
}

/// The part changes, and the drawing follows: the view still looks straight at the face, which leans another way now.
#[test]
fn they_follow_the_part() {
    let all = of(&wedge(0.6));
    let mut p = Sheet::propose(&all, &Wish::default());
    for turn in [0.7, 0.9, 1.2, 0.5] {
        let b = wedge(turn);
        let all = of(&b);
        let t = p.follow(&all);
        assert!(t.is_empty(), "{turn}: {t:?}");
        let d = p.draw(&all);
        assert!(d.troubles.is_empty(), "{turn}: {:?}", d.troubles);
        let id = p.views.iter().find(|v| matches!(v.what, What::Beside { onto: Some(_), .. })).unwrap().id;
        assert!(shown(&d, id).look.to.dist(slant(&b, turn).1) < 1e-6, "{turn}");
        for (x, _) in values(&p, &d) { assert!(x.is_finite() && x > 0.0); }
    }
    // the face is gone altogether: it says so and stays drawable
    let all = of(&block(60.0, 40.0, 30.0));
    let t = p.follow(&all);
    assert!(!t.is_empty());
    p.draw(&all).pdf();
}

/// Old drawings are written as before, so that an older version still reads them.
#[test]
fn old_sheets_stay_old() {
    let all = of(&drilled());
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::FRONT), v2(150.0, 150.0));
    let first = p.to_text();
    p.crop(&all, v, &[v2(100.0, 100.0), v2(150.0, 100.0), v2(150.0, 200.0), v2(100.0, 200.0)], false).unwrap();
    let t = p.to_text();
    assert_ne!(first.lines().next(), t.lines().next());
    assert_eq!(Sheet::from_text(&t).unwrap(), p);
    p.view_mut(v).unwrap().crop = None;
    assert_eq!(p.to_text(), first);
}

/// Lines drawn by a shaking hand, cuts through places at random, views of views: it says no or draws it, and nothing of it breaks.
#[test]
fn anything_at_random() {
    let mut rnd = Rnd(9);
    let parts = [wedge(0.6), flange(&[10.0, 100.0, 200.0]), plate(), axle(), bracket(), shaft(), ball(20.0)];
    let mut done = [0; 4];
    for n in 0..60 {
        let b = &parts[n % parts.len()];
        let all = of(b);
        let mut p = Sheet::new(Paper::A2, false);
        let first = p.add(What::From([Look::FRONT, Look::ABOVE, Look::RIGHT][n % 3]), v2(200.0, 200.0));
        for _ in 0..4 {
            let id = p.views[(rnd.next() * p.views.len() as f64) as usize].id;
            let before = p.clone();
            let what = (rnd.next() * 4.0) as usize;
            let ok = match what {
                0 => { let c = v2(rnd.between(100.0, 400.0), rnd.between(100.0, 300.0)); let k = 3 + (rnd.next() * 20.0) as usize; let l: Vec<Vec2> = (0..k).map(|i| { let t = i as f64 / k as f64 * TAU; c + v2(t.cos(), t.sin()) * rnd.between(10.0, 90.0) }).collect(); let w = rnd.next() > 0.5; p.crop(&all, id, &l, w).is_ok() }
                1 => { let box_ = all.bounds(); let k = 2 + (rnd.next() * 3.0) as usize; let l: Vec<Ref> = (0..k).map(|_| Ref::place(box_.min + v3(rnd.next() * box_.size().x, rnd.next() * box_.size().y, rnd.next() * box_.size().z))).collect(); p.cut_along(&all, id, &l).is_ok() }
                2 => { let f = (rnd.next() * b.faces.len() as f64) as usize; let r = Ref { part: Part::Face, body: 1, id: b.faces[f].id, near: b.at[0] }; p.straight_on(&all, id, &r).is_ok() }
                _ => p.shorten(&all, id).is_ok(),
            };
            if ok { done[what] += 1; } else { assert_eq!(p, before, "a refusal changes nothing"); }
        }
        let d = p.draw(&all);
        for t in [d.svg(), d.dxf()] { assert!(!t.contains("NaN") && !t.contains("inf"), "{n}"); }
        assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p);
        assert!(p.view(first).is_some());
        for l in p.missing(&all) { p.cure(&l); }
        p.arrange(&all, Arrange::All);
        p.draw(&all).pdf();
    }
    assert!(done.iter().all(|d| *d > 5), "{done:?}");
}

/// The low end of a slanted block is no chamfer, however narrow it is: its angle is a size, and both of its heights.
#[test]
fn the_end_of_a_slant_is_no_chamfer() {
    for end in [4.0, 15.0, 22.0] {
        let b = pull(&poly(&[(0.0, 0.0), (80.0, 0.0), (80.0, end), (45.0, 45.0), (0.0, 45.0)]), 40.0, &[], step());
        let all = of(&b);
        let s = Sheet::propose(&all, &Wish::default());
        let d = s.draw(&all);
        let mut got = values(&s, &d);
        got.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(!got.iter().any(|g| g.1 == "Chamfer"), "{got:?}");
        for want in [40.0, 45.0, 80.0] { assert!(got.iter().any(|g| (g.0 - want).abs() < 1e-6), "{want} is missing: {got:?}"); }
        assert!(got.iter().any(|g| (g.0 - end).abs() < 1e-6 || (g.0 - (45.0 - end)).abs() < 1e-6 || g.1.contains("ngle")), "nothing says how steep it is: {got:?}");
        assert!(s.missing(&all).is_empty(), "{:?}", s.missing(&all));
    }
}

/// What stays beside a gap is long enough to be seen as what it is, and not as a disc.
#[test]
fn the_ends_beside_a_gap_keep_their_looks() {
    let b = turned(&poly(&[(0.0, 0.0), (14.0, 0.0), (14.0, 340.0), (8.0, 340.0), (8.0, 400.0), (0.0, 400.0)]), step());
    let all = of(&b);
    let s = Sheet::propose(&all, &Wish::default());
    let v = s.views.iter().find(|v| !v.breaks.is_empty()).expect("it is shortened");
    assert_eq!(v.breaks.len(), 1);
    let (lo, hi) = (v.breaks[0].from.min(v.breaks[0].to), v.breaks[0].from.max(v.breaks[0].to));
    assert!(400.0 - (hi - lo) > 60.0 + 0.8 * 28.0 - 1e-6 && hi - lo > 200.0, "{:?}", v.breaks);
}

/// Holes in a slanted face that no view looks straight at: one click adds the view and their sizes, and so does adding everything.
#[test]
fn a_missing_view_is_one_click() {
    let all = of(&wedge(0.6));
    let bare = { let (mut p, _) = sheet(); let of = p.views[0].id; p.put(&all, What::Beside { of, from: v2(0.0, -1.0), onto: None }); p };
    let l = bare.missing(&all);
    let lack = l.iter().find(|l| l.onto.is_some()).expect("it says that a view is missing").clone();
    let mut one = bare.clone();
    let v = one.cure_all(&all, Some(&lack)).unwrap().unwrap_err();
    assert!(one.sizes.iter().filter(|s| s.view == v).count() > 2 && one.missing(&all).iter().all(|l| l.onto.is_none()), "{:?}", one.missing(&all));
    let mut full = bare.clone();
    full.cure_all(&all, None);
    assert!(full.missing(&all).is_empty(), "{:?}", full.missing(&all));
    assert_eq!(full.views.len(), 3);
}

/// A shaft that is shown whole again gets a scale at which it fits, and the old one when it is shortened again.
#[test]
fn shortening_changes_the_scale() {
    for (b, n) in [(turned(&poly(&[(0.0, 0.0), (14.0, 0.0), (14.0, 340.0), (8.0, 340.0), (8.0, 400.0), (0.0, 400.0)]), step()), "one end"), (axle(), "axle")] {
        let all = of(&b);
        let mut s = Sheet::propose(&all, &Wish::default());
        let (was, v) = (s.scale, s.views.iter().find(|v| !v.breaks.is_empty()).unwrap().id);
        let k = s.shorten_or_not(&all, v).unwrap().expect("it does not fit whole");
        let d = s.draw(&all);
        let inner = app_paper::Rect { min: v2(20.0, 10.0), max: v2(s.size().x - 10.0, s.size().y - 10.0) };
        assert!(k < was && s.scale == k && d.views.iter().all(|v| inner.has(v.on.min) && inner.has(v.on.max)), "{n}: {k}");
        assert!(d.sizes.iter().all(|q| !q.tight) && s.missing(&all).is_empty(), "{n}");
        assert_eq!(s.shorten_or_not(&all, v).unwrap(), Some(was), "{n}");
        assert!(s.draw(&all).sizes.iter().all(|q| !q.tight), "{n}");
    }
    // what is short enough stays as it is
    let all = of(&block(200.0, 20.0, 20.0));
    let mut s = Sheet::propose(&all, &Wish::default());
    let (v, was) = (s.views[0].id, s.scale);
    if s.broken_by(v).is_none() && s.shorten_or_not(&all, v).is_ok_and(|k| k.is_none()) { assert_eq!(s.scale, was); }
}

/// What points at the circle of some holes points at a piece of it that is still there when the view is cropped.
#[test]
fn a_cropped_bolt_circle() {
    let holes: Vec<Dig> = [0.0f64, 120.0, 240.0].into_iter().map(|a| hole(28.0 * a.to_radians().cos(), 28.0 * a.to_radians().sin(), 4.0, 10.0)).chain([hole(0.0, 0.0, 8.0, 10.0)]).collect();
    let all = of(&pull(&circle(0.0, 0.0, 40.0), 10.0, &holes, step()));
    let p = Sheet::propose(&all, &Wish::default());
    let (id, v) = p.sizes.iter().find(|q| matches!(q.what, Measure::Circle { .. })).map(|q| (q.id, q.view)).unwrap();
    let whole = p.draw(&all);
    let (on, c) = { let s = shown(&whole, v); (s.on, s.on.mid()) };
    let r = whole.sizes.iter().find(|m| m.size == id).unwrap().value * 0.5 * shown(&whole, v).scale();
    for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let mut p = p.clone();
        let far = on.w();
        let ring = [c, c + v2(x * far, 0.0), c + v2(x * far, y * far), c + v2(0.0, y * far)];
        p.crop(&all, v, &ring, false).unwrap();
        let d = p.draw(&all);
        let tips: Vec<Vec2> = d.items.iter().filter(|i| matches!(i.of, Tag::Size(q) if q == id)).filter_map(|i| if let Draw::Line { trace, .. } = &i.draw { Some(trace.ends()) } else { None }).flatten().filter(|q| (q.dist(c) - r).abs() < 1e-3).collect();
        assert!(!tips.is_empty() && tips.iter().all(|q| (q.x - c.x) * x > -1e-6 && (q.y - c.y) * y > -1e-6), "{x} {y}: {tips:?}");
    }
}
