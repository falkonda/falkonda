//! Sections: how much is cut, against formulas; what is hatched; steps, halves, and bodies that stay whole.
use app_paper::*;
use crate::common::*;
use kern_math::{Transform, Vec2};
use std::f64::consts::PI;

const FAR: f64 = f64::INFINITY;
fn all(near: f64) -> [Slice; 1] { [Slice { from: -FAR, to: FAR, near }] }
fn cut(b: &Body, l: &Look, near: f64) -> f64 { let s = Solids::new(std::slice::from_ref(b)); s.section(l, v2(1.0, 0.0), &all(near), How::default()).cuts.iter().map(|p| p.area()).sum() }

#[test]
fn areas_follow_the_formulas() {
    // exact where the shapes are exact: no triangle shows in these numbers
    let e = 1e-6;
    near(cut(&ball(10.0), &Look::FRONT, 0.0), 100.0 * PI, e, "ball through its middle");
    near(cut(&ball(10.0), &Look::FRONT, 6.0), 64.0 * PI, e, "ball");
    near(cut(&cone(10.0, 24.0), &Look::FRONT, 0.0), 240.0, e, "cone along its axis");
    near(cut(&cone(10.0, 24.0), &Look::ABOVE, 12.0), 25.0 * PI, e, "cone across");
    near(cut(&tube(10.0, 0.4, 30.0), &Look::FRONT, 0.0), 2.0 * 0.4 * 30.0, e, "tube along");
    near(cut(&tube(10.0, 0.4, 30.0), &Look::ABOVE, 11.0), PI * (100.0 - 9.6 * 9.6), e, "tube across");
    near(cut(&ring(20.0, 5.0), &Look::FRONT, 0.0), 2.0 * PI * 25.0, e, "ring along");
    near(cut(&ring(20.0, 5.0), &Look::ABOVE, 3.0), PI * (24.0 * 24.0 - 16.0 * 16.0), e, "ring across");
    // the blind hole of 8 with its tip: 80 × 20 without 8 × 12 and the triangle below it
    let tip = 4.0 / 59f64.to_radians().tan();
    // and the edge of the seat of 12 around (55, 25), which is cut 5 beside its middle
    near(cut(&drilled(), &Look::FRONT, -30.0), 1600.0 - 96.0 - 4.0 * tip - 7.0 * 2.0 * 11f64.sqrt(), e, "block through the blind hole");
    near(cut(&drilled(), &Look::FRONT, -25.0), 1600.0 - 6.0 * 13.0 - 12.0 * 7.0 - 0.0, e, "block through the seat");
    // a shaft along its axis: twice the area under its outline
    let half = (9.0 + 10.0) / 2.0 * 1.0 + 10.0 * 29.0 + 15.0 * 25.0 + 12.0 * 3.0 + 15.0 * 12.0 + 8.0 * 30.0 + (4.0 - PI);
    near(cut(&shaft(), &Look::FRONT, 0.0), 2.0 * half, e, "shaft");
}

#[test]
fn many_sections_make_up_the_whole_body() {
    // the areas of sections side by side add up to the volume, for any solid and any direction
    let mut rnd = Rnd(11);
    for (name, b) in zoo() {
        let s = Solids::new(std::slice::from_ref(&b));
        let want = volume(&fine(name).unwrap_or_else(|| b.clone()));
        for l in [Look::FRONT, Look::ABOVE, rnd.look()] {
            let c = s.bounds();
            let (mid, half) = (c.center().dot(l.to), 0.5 * (c.size().x * l.to.x.abs() + c.size().y * l.to.y.abs() + c.size().z * l.to.z.abs()));
            let n = 160;
            let got: f64 = (0..n).map(|i| { let near = mid - half + 2.0 * half * (i as f64 + 0.5) / n as f64; s.section(&l, v2(1.0, 0.0), &all(near), How { hidden: false, crumb: 0.0 }).cuts.iter().map(|p| p.area()).sum::<f64>() * 2.0 * half / n as f64 }).sum();
            assert!((got - want).abs() < 0.012 * want, "{name} {l:?}: {got} {want}");
        }
    }
}

#[test]
fn what_is_in_front_is_gone() {
    let b = drilled();
    let s = Solids::new(std::slice::from_ref(&b));
    // through the plain hole of 10 at (15, 15): the outline and the two sides of the hole; nothing of the others is in front
    let f = s.section(&Look::FRONT, v2(1.0, 0.0), &all(-15.0), How { hidden: false, crumb: 0.0 });
    let len = |k: Kind| f.lines.iter().filter(|i| i.kind == k).map(|i| i.trace.len()).sum::<f64>();
    near(len(Kind::Visible), 200.0 + 40.0, 1e-6, "lines");
    // behind the cut everything stays hidden as before
    let f = s.section(&Look::FRONT, v2(1.0, 0.0), &all(-15.0), How::default());
    assert!(f.lines.iter().any(|i| i.kind == Kind::Hidden));
    // a cut beside the part changes nothing, one behind it leaves nothing
    let plain = s.view(&Look::FRONT, How::default());
    assert_eq!(s.section(&Look::FRONT, v2(1.0, 0.0), &all(5.0), How::default()).lines, plain.lines);
    let none = s.section(&Look::FRONT, v2(1.0, 0.0), &all(-51.0), How::default());
    assert!(none.lines.is_empty() && none.cuts.is_empty());
}

#[test]
fn steps_and_halves() {
    let b = drilled();
    let s = Solids::new(std::slice::from_ref(&b));
    // left through the hole at y = 15, right through the seat at y = 25
    let f = s.section(&Look::FRONT, v2(1.0, 0.0), &[Slice { from: -FAR, to: 27.0, near: -15.0 }, Slice { from: 27.0, to: FAR, near: -25.0 }], How { hidden: false, crumb: 0.0 });
    let area: f64 = f.cuts.iter().map(|p| p.area()).sum();
    near(area, 1600.0 - 10.0 * 20.0 - 6.0 * 13.0 - 12.0 * 7.0, 1e-6, "steps");
    // no line where the step is
    assert!(!f.lines.iter().any(|i| matches!(i.trace, Trace::Line { a, b } if (a.x - 27.0).abs() < 1e-6 && (b.x - 27.0).abs() < 1e-6)), "{:?}", f.lines);
    // half: only the right side is open
    let f = s.section(&Look::FRONT, v2(1.0, 0.0), &[Slice { from: 40.0, to: FAR, near: -25.0 }], How { hidden: false, crumb: 0.0 });
    near(f.cuts.iter().map(|p| p.area()).sum(), 800.0 - 6.0 * 13.0 - 12.0 * 7.0, 1e-6, "half");
    assert!(f.lines.iter().all(|i| { let r = i.trace.bounds(); r.max.x > 40.0 || !i.of.iter().any(|o| matches!(o, Of::Cut { .. })) }));
}

/// A pin in a hole of a block, exactly as wide as the hole.
fn pinned(whole: bool) -> Vec<Body> {
    let mut m = pull(&rounded(0.0, 0.0, 40.0, 30.0, 0.0), 20.0, &[hole(20.0, 15.0, 5.0, 20.0)], step());
    (m.id, m.part, m.name) = (7, 7, "Block".into());
    let mut p = placed(rod(5.0, 30.0), 8, Transform::translation(v3(20.0, 15.0, -5.0)));
    (p.name, p.whole) = ("Pin".into(), Some(whole));
    vec![m, p]
}

#[test]
fn some_bodies_stay_whole() {
    for whole in [false, true] {
        let s = Solids::new(&pinned(whole));
        assert!(s.faults().is_empty());
        let f = s.section(&Look::FRONT, v2(1.0, 0.0), &all(-15.0), How { hidden: false, crumb: 0.0 });
        let area = |b: u32| f.cuts.iter().filter(|c| c.body == b).map(|c| c.area()).sum::<f64>();
        near(area(0), 600.0, 1e-6, "block");
        near(area(1), if whole { 0.0 } else { 300.0 }, 1e-6, "pin");
        // where the pin touches the hole there is one line, not two
        let left: Vec<&Ink> = f.lines.iter().filter(|i| matches!(i.trace, Trace::Line { a, b } if (a.x - 15.0).abs() < 1e-6 && (b.x - 15.0).abs() < 1e-6)).collect();
        assert_eq!(left.len(), 1, "{left:?}");
        near(left[0].trace.len(), 30.0, 1e-6, "side of the pin");
    }
}

/// A sheet with a view from above and a section of it.
fn sheet(b: &[Body], through: &[Ref], half: Option<Half>) -> (Solids, Sheet, ViewId) {
    let s = Solids::new(b);
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::ABOVE), v2(150.0, 200.0));
    let c = p.add(What::Section { of: v, from: v2(0.0, -1.0), cut: Cutting { through: through.iter().map(|r| Pass { at: *r, until: None }).collect(), half, way: vec![] } }, v2(150.0, 80.0));
    (s, p, c)
}
fn hatch(d: &Drawing, v: ViewId) -> Vec<(Vec2, Vec2)> { d.items.iter().filter(|i| i.layer == Layer::Hatch && i.of == Tag::View(v)).filter_map(|i| if let Draw::Line { trace: Trace::Line { a, b }, .. } = i.draw { Some((a, b)) } else { None }).collect() }

#[test]
fn hatching_covers_what_is_cut() {
    let b = drilled();
    let (s, mut p, c) = sheet(std::slice::from_ref(&b), &[Ref::place(v3(0.0, 25.0, 0.0))], None);
    p.scale = 2.0;
    let d = p.draw(&s);
    let l = hatch(&d, c);
    // rows of 2.5 mm at 45 degrees; each stands for a strip as wide as they are apart
    for (a, b) in &l { let e = *b - *a; assert!((e.x.abs() - e.y.abs()).abs() < 1e-6 * e.norm()); }
    let area: f64 = l.iter().map(|(a, b)| a.dist(*b) * 2.5).sum::<f64>() / 4.0;
    near(area, 1600.0 - 6.0 * 13.0 - 12.0 * 7.0, 40.0, "hatched");
    // none of it in the hole, which is 6 wide at x = 55 and 12 wide above
    let v = d.views.iter().find(|x| x.view == c).unwrap();
    for (a, b) in &l { for t in [0.01, 0.3, 0.5, 0.7, 0.99] { let q = v.view(a.lerp(*b, t)); assert!(!(q.x > 52.01 && q.x < 57.99) && !(q.y > 13.01 && q.x > 49.01 && q.x < 60.99), "{q:?}"); assert!(q.x > -0.01 && q.x < 80.01 && q.y > -0.01 && q.y < 20.01); } }
}

#[test]
fn bodies_are_told_apart() {
    let (s, p, c) = sheet(&pinned(false), &[Ref::place(v3(0.0, 15.0, 0.0))], None);
    let d = p.draw(&s);
    let turns: std::collections::BTreeSet<i64> = hatch(&d, c).iter().map(|(a, b)| { let e = *b - *a; (e.y.atan2(e.x).to_degrees().rem_euclid(180.0)).round() as i64 }).collect();
    assert_eq!(turns.into_iter().collect::<Vec<_>>(), [45, 135]);
}

#[test]
fn the_cutting_line_says_where() {
    let b = drilled();
    let hole = |i: usize| { let f = b.faces.iter().enumerate().filter(|(_, f)| matches!(f.sits, Sits::Cylinder { .. })).nth(i).unwrap(); let Sits::Cylinder { o, .. } = f.1.sits else { panic!() }; (Ref::face(1, f.1.id, v3(o.x, o.y, 10.0)), o) };
    let ((a, p), (c, q)) = (hole(0), hole(2));
    assert!((p.y - q.y).abs() > 1.0);
    let (s, sheet, id) = sheet(std::slice::from_ref(&b), &[a, c], None);
    let d = sheet.draw(&s);
    let v = d.views[0].clone();
    // it runs through the middle of both holes, with a step half way between their rims at 20 and 49
    let line: Vec<Trace> = d.items.iter().filter(|i| i.of == Tag::From(id) && i.layer == Layer::Centre).filter_map(|i| if let Draw::Line { trace, .. } = &i.draw { Some(trace.clone()) } else { None }).collect();
    let on = |x: f64, y: f64| line.iter().any(|t| t.nearest(v.paper(v2(x, y))).1 < 1e-6);
    assert!(on(p.x, p.y) && on(q.x, q.y) && on(34.5, 0.5 * (p.y + q.y)) && !on(q.x, p.y));
    // two letters and the name above the section
    let words: Vec<&str> = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.as_str()) } else { None }).collect();
    assert_eq!((words.iter().filter(|w| **w == "A").count() >= 2, words.contains(&"A-A")), (true, true));
    // arrows point where one looks: upwards, for one stands below
    for i in d.items.iter().filter(|i| i.of == Tag::From(id)) { if let Draw::Fill { edge, .. } = &i.draw { assert!(edge[0].y < edge[1].y && edge[0].y < edge[2].y); } }
}

#[test]
fn a_half_section_shows_both() {
    let b = tube(10.0, 3.0, 30.0);
    let (s, mut p, c) = sheet(std::slice::from_ref(&b), &[Ref::place(v3(0.0, 0.0, 0.0))], Some(Half::High));
    p.scale = 2.0;
    let d = p.draw(&s);
    let v = d.views.iter().find(|x| x.view == c).unwrap();
    // hatched on one side of the axis only, and there exactly the wall
    let l = hatch(&d, c);
    assert!(!l.is_empty());
    let side = v.view(l[0].0).x.signum();
    for (a, b) in l { for q in [a, b] { let x = v.view(q).x * side; assert!(x > 7.0 - 1e-6 && x < 10.0 + 1e-6, "{x}"); } }
    assert!(!d.items.iter().any(|i| i.layer == Layer::Visible && matches!(&i.draw, Draw::Line { trace: Trace::Line { a, b }, .. } if v.view(*a).x.abs() < 1e-6 && v.view(*b).x.abs() < 1e-6)));
}
