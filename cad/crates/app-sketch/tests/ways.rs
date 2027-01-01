//! The ways a sketch can still move: that there are as many as freedoms, that each holds all constraints, and that they read well.

mod common;
use app_sketch::inside::Equations;
use common::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::time::Duration;

/// How much a motion breaks the constraints.
fn slack(s: &Sketch, w: &Way) -> f64 {
    let mut e = Equations::new(s);
    let r0 = 2 * s.points().len();
    let v = |u: usize| if u < r0 { let g = w.go[u / 2]; if u.is_multiple_of(2) { g.x } else { g.y } } else if u >= r0 + 6 { w.swell[u - r0 - 6] } else { 0.0 };
    (0..e.count()).map(|i| {
        let g = e.look(i).1;
        let l = g.iter().map(|g| g.1 * g.1).sum::<f64>().sqrt();
        g.iter().map(|&(u, g)| g * v(u)).sum::<f64>().abs() / if l == 0.0 { 1.0 } else { l }
    }).fold(0.0, f64::max)
}
fn radii(s: &Sketch) -> Vec<Option<f64>> { s.entities().iter().map(|e| if let Entity::Circle { r, .. } = e.what { Some(r) } else { None }).collect() }

/// Checks everything that can be checked about the ways of a sketch, and counts their kinds.
fn check(s: &Sketch, what: &str, count: &mut BTreeMap<&'static str, usize>) -> Vec<Way> {
    let before = s.clone();
    let st = s.state();
    let ways = s.ways();
    assert_eq!(*s, before, "{what}: ways changed the sketch");
    assert_eq!(ways.len(), st.free, "{what}: number of ways");
    let used = s.used();
    let mut said: Vec<Vec<f64>> = vec![];
    for w in &ways {
        let what = format!("{what}, {}", w.say.english());
        assert!(slack(s, w) < 2e-6, "{what}: breaks a constraint by {}", slack(s, w));
        // it is no mixture of the others
        let mut u: Vec<f64> = w.go.iter().flat_map(|g| [g.x, g.y]).chain(w.swell.iter().copied()).collect();
        let len = |u: &[f64]| u.iter().map(|v| v * v).sum::<f64>().sqrt();
        let all = len(&u);
        for _ in 0..2 { for q in &said { let d: f64 = q.iter().zip(&u).map(|(a, b)| a * b).sum(); for (u, q) in u.iter_mut().zip(q) { *u -= d * q; } } }
        let l = len(&u);
        assert!(l > 1e-4 * all, "{what}: says what others say already");
        said.push(u.iter().map(|v| v / l).collect());
        assert!(w.say.english().starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit()) && !w.say.clone().then(w.also.clone(), "").contains("  "), "{what}: odd words");
        assert!(w.ents.iter().all(|e| st.loose.contains(e)) && w.pts.iter().all(|p| st.loose_points.contains(p) || !used.contains(p)), "{what}: moves what is not loose");

        // a wiggle: it begins where the sketch is, holds everywhere, and neither jumps nor has a kink
        let mut f = Follow::new(s, w);
        let (zero, went) = f.to(0.0);
        assert!(went == 0.0 && moved(s, zero) < 1e-9 && radii(zero).iter().zip(radii(s)).all(|(a, b)| a.zip(b).is_none_or(|(a, b)| (a - b).abs() < 1e-9)), "{what}: does not begin where the sketch is");
        let (n, h) = (24, 2.0 * w.amp / 24.0);
        let mut at: Vec<(Sketch, f64)> = (0..=n).map(|i| { let (q, s) = f.to(w.amp * (f64::from(i) / f64::from(n) * 2.0 - 1.0)); (q.clone(), s) }).collect();
        let off = at.iter().map(|q| q.0.off()).fold(0.0, f64::max);
        assert!(off < 1e-6, "{what}: constraints are off by {off}");
        if !w.pts.is_empty() { let way = at.windows(2).map(|w| moved(&w[0].0, &w[1].0)).fold(0.0, f64::max); assert!(way < 1.35 * h, "{what}: jumps {} steps at once", way / h); }
        for t in at.windows(3) {
            let bend = (0..s.points().len()).map(|i| { let p = |k: usize| t[k].0.points()[i]; (p(0) - p(1) * 2.0 + p(2)).norm() }).fold(0.0, f64::max);
            assert!(bend < 0.3 * h, "{what}: has a kink {}", bend / h);
        }
        let (last, went) = at.pop().unwrap();
        near(went, w.amp, 1e-9, &(what.clone() + ": stops early"));
        // it starts off as told
        let e = 1e-4 * w.amp;
        let (a, b) = (f.to(e).0.clone(), f.to(-e).0.clone());
        let slip = a.points().iter().zip(b.points()).zip(&w.go).map(|((a, b), g)| (*a - *b) / (2.0 * e) - *g).map(|d| d.x.abs().max(d.y.abs())).fold(0.0, f64::max);
        let slip = radii(&a).iter().zip(radii(&b)).zip(&w.swell).filter_map(|((a, b), g)| Some(((a.as_ref()? - b?) / (2.0 * e) - g).abs())).fold(slip, f64::max);
        assert!(slip < 1e-3, "{what}: does not start off as told, {slip}");

        if let Motion::Turn { about } = w.kind {
            // half a turn either way ends at the same place, unless an arc opens or closes on the way
            let goes = |p: PointId| w.pts.contains(&p) || pt(s, p).dist(about) < 1e-9;
            if s.entities().iter().all(|e| !matches!(e.what, Entity::Arc { .. }) || e.what.points().all(goes) || !e.what.points().any(|p| w.pts.contains(&p))) {
                let r = w.pts.iter().map(|&p| pt(s, p).dist(about)).fold(0.0, f64::max);
                let (q, up) = { let (q, u) = f.to(1e9); (q.clone(), u) };
                let (back, down) = f.to(-1e9);
                assert!((up - PI * r).abs() < 1e-6 * r && (down + up).abs() < 1e-6 * r && moved(&q, back) < 1e-6 * r, "{what}: half a turn ends elsewhere, {}", up / r);
                assert!(w.pts.iter().all(|&p| pt(&q, p).dist(about * 2.0 - pt(s, p)) < 1e-6 * r), "{what}: half a turn is not half a turn");
            }
            for &p in &w.pts { for &r in &w.pts { near(pt(&last, p).dist(pt(&last, r)), pt(s, p).dist(pt(s, r)), 1e-6, &(what.clone() + ": bends while turning")); } }
        }
        for to in [-1e4, -3.0 * w.amp, 5.0 * w.amp, 1e4] {
            let (q, went) = f.to(to);
            assert!(q.points().iter().all(|p| p.is_finite()) && went.abs() <= f64::abs(to) && q.off() < 1e-6 * (went.abs() / 100.0).max(1.0), "{what}: far out at {to} ({went}) off by {}", q.off());
        }
        assert!(f.to(f64::NAN).0.points().iter().all(|p| p.is_finite()));
        let path = if w.bends { "free" } else if matches!(w.kind, Motion::Turn { .. }) { "turned" } else { "line" };
        let kind = match w.kind { Motion::Slide { .. } => "slide", Motion::Turn { .. } => "turn", Motion::Grow { .. } => "grow", Motion::Size => "size", Motion::Other => "other" };
        for k in ["all", path, kind] { *count.entry(k).or_default() += 1; }
    }
    ways
}

#[test]
fn ways_by_hand() {
    let mut count = BTreeMap::new();
    let mut says = |mut s: Sketch, what: &str, list: &[&str]| {
        assert!(s.solve().ok);
        let ways = check(&s, what, &mut count);
        assert_eq!(ways.iter().map(|w| w.say.english()).collect::<Vec<_>>(), list, "{what}");
    };
    let mk = |f: &dyn Fn(&mut Sketch)| { let mut s = Sketch::new(); f(&mut s); s };
    let sized = |s: &mut Sketch, l: &[EntityId]| for &e in l { s.tie(K::Len(e)).unwrap(); };
    says(sample(), "sample", &[]);
    says(sample_loose(), "sample_loose", &["The slot can slide up and down", "The right hole can change size", "The right side can slide sideways"]);
    says(mk(&|s| { s.line([10.0, 10.0], [60.0, 30.0]).unwrap(); }), "free line", &["The left end can slide sideways", "The left end can slide up and down", "The right end can slide sideways", "The right end can slide up and down"]);
    says(mk(&|s| { let l = s.line([10.0, 10.0], [60.0, 30.0]).unwrap(); sized(s, &[l]); }), "sized line", &["The line can slide sideways", "The line can slide up and down", "The line can turn about its left end"]);
    says(mk(&|s| { let l = s.line(PointId::ORIGIN, [60.0, 30.0]).unwrap(); sized(s, &[l]); }), "line at the origin", &["The line can turn about the origin"]);
    says(mk(&|s| { s.circle([20.0, 20.0], 8.0).unwrap(); }), "circle", &["The circle can slide sideways", "The circle can slide up and down", "The circle can change size"]);
    for (a, b) in [([40.0, 20.0], [20.0, 40.0]), ([38.0, 25.0], [9.0, 37.0])] {
        says(mk(&|s| { s.arc([20.0, 20.0], a, b).unwrap(); }), "arc", &["The arc can slide sideways", "The arc can slide up and down", "The right end can slide along the arc", "The left end can slide along the arc", "The arc can change size"]);
    }
    let rounded = mk(&|s| {
        let r = s.rect([10.0, 10.0], [70.0, 40.0]).unwrap();
        s.fillet(&r.pts, 5.0).unwrap();
        let rad: Vec<ConId> = s.constraints().iter().filter(|c| matches!(c.kind, K::Rad(_))).map(|c| c.id).collect();
        s.remove(&[], &rad);
    });
    says(rounded, "rounded rectangle", &["The rectangle can slide sideways", "The rectangle can slide up and down", "The fillets can change size", "The right side can slide sideways", "The bottom side can slide up and down"]);
    for (b, end) in [([50.0, 10.0], "left end"), ([50.0, 30.0], "bottom left end")] {
        let turn = format!("The slot can turn about its {end}");
        says(mk(&|s| { s.slot([10.0, 10.0], b, 6.0).unwrap(); }), "slot", &["The slot can slide sideways", "The slot can slide up and down", &turn, "The slot can get wider", "The slot can get longer"]);
    }
    says(mk(&|s| { s.polygon([30.0, 30.0], [50.0, 30.0], 6, false).unwrap(); }), "hexagon", &["The hexagon can slide sideways", "The hexagon can slide up and down", "The hexagon can turn about its middle", "The hexagon can change size"]);
    let bars = mk(&|s| {
        let [g, a, b] = [(100.0, 0.0), (10.0, 35.0), (90.0, 60.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
        s.tie(K::Fix(g)).unwrap();
        let l = [(PointId::ORIGIN, a), (a, b), (b, g)].map(|(a, b)| s.line(a, b).unwrap());
        sized(s, &l);
    });
    says(bars, "four bars", &["The right line can turn about its bottom end"]);
    let crank = mk(&|s| {
        let [a, b] = [(20.0, 25.0), (90.0, 0.0)].map(|(x, y)| s.add_point(at(x, y)).unwrap());
        let l = [(PointId::ORIGIN, a), (a, b)].map(|(a, b)| s.line(a, b).unwrap());
        sized(s, &l);
        s.tie(K::On(b, X)).unwrap();
    });
    says(crank, "crank and slider", &["The left line can turn about its bottom end"]);
    let on_line = mk(&|s| {
        let l = s.line(PointId::ORIGIN, [80.0, 40.0]).unwrap();
        s.tie(K::Fix(ends(s, l)[1])).unwrap();
        let c = s.circle([30.0, 40.0], 10.0).unwrap();
        s.tie(K::Tangent(l, c)).unwrap();
    });
    says(on_line, "circle on a line", &["The circle can slide along the line", "The circle can change size"]);
    println!("{count:?}");
    let list: Vec<(&str, usize)> = count.into_iter().collect();
    assert_eq!(list, [("all", 47), ("free", 2), ("grow", 4), ("line", 36), ("other", 2), ("size", 5), ("slide", 27), ("turn", 9), ("turned", 9)]);
}

#[test]
fn ways_at_random() {
    let (mut r, mut count, mut most) = (Rnd(1720385454), BTreeMap::new(), 0);
    for t in 0..60 {
        let mut s = if t % 2 == 1 { let n = 3 + r.below(6); random_sketch(&mut r, n, 0.5) } else { let n = 2 + r.below(3); clutter(&mut r, n) };
        if !s.solve().ok { continue; }
        let free = s.state().free;
        most = most.max(free);
        if free > 40 { continue; }
        let ways = check(&s, &format!("random {t}"), &mut count);
        // the same in small bites
        let mut job = WaysJob::new(&s);
        let mut at = 0.0;
        while job.result().is_none() {
            let now = job.step(Duration::ZERO);
            assert!(now > at - 1e-9 && now <= 1.0 && (now == 1.0) == job.result().is_some(), "goes from {at} to {now}");
            at = now;
        }
        assert_eq!(job.result(), Some(&ways[..]));
    }
    println!("{count:?}, up to {most} freedoms");
    let list: Vec<(&str, usize)> = count.into_iter().collect();
    assert_eq!(list, [("all", 636), ("free", 41), ("grow", 16), ("line", 486), ("other", 26), ("size", 52), ("slide", 433), ("turn", 109), ("turned", 109)]);
    assert_eq!((most, r.0), (19, 1108348784));
}
