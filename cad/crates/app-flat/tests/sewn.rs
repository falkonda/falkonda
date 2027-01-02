//! Seams that are proposed, and what is cut and sewn.
use app_flat::*;
use kern_math::{Vec2, Vec3};
use std::f64::consts::PI;

const LEATHER: Stuff = Stuff { law: Law::EVEN, give: 0.05, lean: 0.5, off: 0.0, thread: Thread::Long, turn: 0.0 };
const CLOTH: Stuff = Stuff { law: Law { even: false, along: 1.0, across: 1.0, slant: 0.05 }, give: 0.03, lean: 0.35, off: 0.0, thread: Thread::Way(Vec3::Z), turn: 0.0 };
fn no() -> bool { false }
fn put(s: &mut Input, face: u32, nu: usize, nv: usize, f: impl Fn(f64, f64) -> (Vec3, Vec3)) -> [Vec<Vec3>; 4] {
    let at = |i: usize, j: usize| f(i as f64 / nu as f64, j as f64 / nv as f64);
    let b = s.at.len();
    for j in 0..=nv { for i in 0..=nu { let (p, n) = at(i, j); s.at.push(p); s.out.push(n); } }
    let k = |i: usize, j: usize| (b + j * (nu + 1) + i) as u32;
    for j in 0..nv { for i in 0..nu { s.tri.push(([k(i, j), k(i + 1, j), k(i + 1, j + 1)], face)); s.tri.push(([k(i, j), k(i + 1, j + 1), k(i, j + 1)], face)); } }
    [(0..=nv).map(|j| at(0, j).0).collect(), (0..=nv).map(|j| at(nu, j).0).collect(), (0..=nu).map(|i| at(i, 0).0).collect(), (0..=nu).map(|i| at(i, nv).0).collect()]
}
fn ball(r: f64, n: usize) -> Input {
    let mut s = Input::default();
    let e = put(&mut s, 0, 2 * n, n, |u, v| { let (a, b) = (2.0 * PI * u, PI * (v - 0.5)); let d = Vec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin()); (d * r, d) });
    s.edges.push(Edge { no: 0, at: e[0].clone(), sharp: false });
    s
}
fn cube(a: f64) -> Input {
    let mut s = Input::default();
    let mut edges: Vec<Vec<Vec3>> = vec![];
    for (f, n) in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z].into_iter().enumerate() {
        let x = n.any_perp().unwrap();
        let y = n.cross(x);
        for e in put(&mut s, f as u32, 1, 1, |u, v| ((n * 0.5 + x * (u - 0.5) + y * (v - 0.5)) * a, n)) { if !edges.iter().any(|d| (d[0].dist(e[0]) < 1e-6 && d[1].dist(e[1]) < 1e-6) || (d[0].dist(e[1]) < 1e-6 && d[1].dist(e[0]) < 1e-6)) { edges.push(e); } }
    }
    for (no, at) in edges.into_iter().enumerate() { s.edges.push(Edge { no: no as u32, at, sharp: true }); }
    s
}
/// The pieces after the seams that were proposed.
fn open(i: &Input, h: f64, how: &Stuff) -> (Skin, Vec<Laid>, Proposal) {
    let mut s = Skin::new(i);
    s.even(h);
    let t = std::time::Instant::now();
    let p = propose(&s, &Wish { h, how, folds: true, fixed: &[], most: 24, stop: &no });
    let d = t.elapsed();
    let mut on: Vec<bool> = s.lines.iter().map(|l| matches!(l.is, Is::Edge(n) if p.edges.contains(&n))).collect();
    for (k, c) in p.cuts.iter().enumerate() { let o = on.clone(); if let Some(no) = s.slice(c, Is::Cut(k as u32), &|l| o.get(l as usize).copied().unwrap_or(false)) { on.resize(no as usize + 1, true); } }
    for (k, c) in p.cuts.iter().enumerate() { if c.shut { on[i.edges.len() + k] = false; } }
    s.even(h);
    let l = lay(&s, &on, how, &no);
    println!("{} places, proposed in {d:?}: {} edges, {} cuts, {} pieces, load {:.2}", s.at.len(), p.edges.len(), p.cuts.len(), l.len(), propose::load(&l, how));
    (s, l, p)
}
const SEWING: Sewing = Sewing { allow: 10.0, hem: 20.0, marks: 60.0 };

#[test]
fn a_cube_comes_out_in_one_piece() {
    let (s, l, p) = open(&cube(50.0), 12.0, &LEATHER);
    assert_eq!((l.len(), p.edges.len(), p.cuts.len()), (1, 7, 0));
    assert!((l[0].area - 15000.0).abs() < 1e-6);
    let w = sew(&s, &l, &Sewing { allow: 0.0, hem: 0.0, marks: 0.0 });
    assert_eq!(w.seams.len(), 7);
    assert!((w.cloths[0].cut.area() - 15000.0).abs() < 1e-3, "{}", w.cloths[0].cut.area());
    assert!(w.seams.iter().all(|s| (s.long[0] - 50.0).abs() < 1e-3 && (s.long[1] - 50.0).abs() < 1e-3), "{:?}", w.seams);
}
#[test]
fn a_ball_is_cut_as_finely_as_the_stuff_asks() {
    let mut was = 0;
    for give in [0.2, 0.08, 0.04] {
        let how = Stuff { give, ..LEATHER };
        let (s, l, _) = open(&ball(50.0, 20), 9.0, &how);
        assert!(l.len() >= was && propose::load(&l, &how) < 1.15, "{}", l.len());
        was = l.len();
        let w = sew(&s, &l, &SEWING);
        println!("{} seams, uneven by {:.4} mm", w.seams.len(), w.uneven());
        assert!(w.uneven() < 0.05, "{:?}", w.seams.iter().map(|s| s.long).collect::<Vec<_>>());
        for s in &w.seams { assert!(s.long[0] > 0.0 && s.long[1] > 0.0); }
        let marks: usize = w.cloths.iter().map(|c| c.marks.len()).sum();
        assert!(marks > 0 && marks % 2 == 0);
    }
}
#[test]
fn cloth_gives_way_slanted() {
    let (s, l, _) = open(&ball(50.0, 20), 9.0, &CLOTH);
    for p in &l { let m = p.strain.iter().fold((0.0f64, 0.0f64), |a, s| (a.0.max(s.along.abs()).max(s.across.abs()), a.1.max(s.slant))); println!("thread {:.2} %, slant {:.1}°", 100.0 * m.0, m.1.to_degrees()); }
    let w = sew(&s, &l, &SEWING);
    assert!(w.uneven() < 0.05, "{}", w.uneven());
}
#[test]
fn an_allowance_is_as_wide_as_it_should_be() {
    // a tube, open at both ends: 10 along its seam, 20 at its ends
    let mut i = Input::default();
    let e = put(&mut i, 0, 60, 1, |u, v| { let a = 2.0 * PI * u; let d = Vec3::new(a.cos(), a.sin(), 0.0); (d * 30.0 + Vec3::Z * (v * 100.0), d) });
    for (no, at) in e.into_iter().skip(1).enumerate() { i.edges.push(Edge { no: no as u32, at, sharp: false }); }
    let (s, l, p) = open(&i, 15.0, &LEATHER);
    assert_eq!((l.len(), p.edges.len()), (1, 1));
    let w = sew(&s, &l, &SEWING);
    let b = w.cloths[0].cut.bounds().size();
    let (x, y) = (b.x.max(b.y), b.x.min(b.y));
    assert!((x - (60.0 * PI + 20.0)).abs() < 0.01 && (y - 140.0).abs() < 0.01, "{x} {y}");
    assert_eq!(w.cloths[0].cut.0.len(), 4, "{:?}", w.cloths[0].cut);
    assert_eq!(w.seams.len(), 1);
    let _ = Vec2::ZERO;
}
#[test]
fn files_are_in_true_size() {
    let (s, l, _) = open(&ball(150.0, 20), 27.0, &Stuff { give: 0.08, ..LEATHER });
    let w = sew(&s, &l, &SEWING);
    let dir = std::env::temp_dir().join("flat-files");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ball.dxf"), file::dxf(&w)).unwrap();
    std::fs::write(dir.join("ball.svg"), file::svg(&w)).unwrap();
    for p in Paper::ALL {
        let (at, pages) = file::pages(&w, p);
        println!("{}: {} pages", p.name(), pages.len());
        std::fs::write(dir.join(format!("{}.pdf", p.name())), file::print(&w, p, "Ball").unwrap()).unwrap();
        // the cut line of every piece, put together from the pages, is as long as it should be
        let long: f64 = w.cloths.iter().map(|c| c.cut.long()).sum();
        let drawn: f64 = file::sheets(&w, p, "Ball").unwrap().iter().flat_map(|d| &d.items).filter_map(|i| match &i.draw { app_paper::Draw::Line { trace, pen, .. } if *pen == 0.5 => Some(match trace { app_paper::Trace::Line { a, b } => a.dist(*b), app_paper::Trace::Run(l) => l.windows(2).map(|w| w[0].dist(w[1])).sum(), _ => panic!() }), _ => None }).sum();
        assert!((long - drawn).abs() < 0.5 && at.len() == w.cloths.len(), "{}: {long} {drawn}", p.name());
    }
}
#[test]
fn cuts_stay_in_their_plane() {
    let i = ball(150.0, 20);
    let mut s = Skin::new(&i);
    s.even(27.0);
    let p = propose(&s, &Wish { h: 27.0, how: &Stuff { give: 0.08, ..LEATHER }, folds: true, fixed: &[], most: 24, stop: &no });
    let mut on: Vec<bool> = s.lines.iter().map(|_| false).collect();
    for (k, c) in p.cuts.iter().enumerate() {
        let o = on.clone();
        let no = s.slice(c, Is::Cut(k as u32), &|l| o.get(l as usize).copied().unwrap_or(false)).unwrap();
        on.resize(no as usize + 1, true);
        for (e, n) in &s.on { if *n == no { for p in [e.0, e.1].map(|i| s.at[i as usize]) { assert!((p - c.at).dot(c.up).abs() < 0.06 && (p.norm() - 150.0).abs() < 0.01, "{p:?}"); } } }
    }
    let long = |s: &Skin| -> Vec<f64> { (0..on.len()).map(|n| s.on.iter().filter(|(_, l)| **l as usize == n).map(|(e, _)| s.at[e.0 as usize].dist(s.at[e.1 as usize])).sum()).collect() };
    let was = long(&s);
    s.even(27.0);
    for (a, b) in was.iter().zip(long(&s)).skip(1) { assert!((a - b).abs() < 2e-3 * a, "{a} {b}"); }
}
#[test]
fn slices_meet_in_one_place() {
    let (s, l, p) = open(&ball(150.0, 20), 27.0, &Stuff { give: 0.08, ..LEATHER });
    let w = sew(&s, &l, &SEWING);
    assert_eq!((w.cloths.len(), w.seams.len(), p.edges.len()), (6, 6, 0));
    assert!(w.seams.iter().all(|s| (s.skin - 471.24).abs() < 1.0), "{:?}", w.seams.iter().map(|s| s.skin).collect::<Vec<_>>());
}
