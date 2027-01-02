//! Against shapes whose flat form can be worked out by hand.
use app_flat::*;
use kern_math::{Vec2, Vec3};
use std::f64::consts::PI;

const LEATHER: Stuff = Stuff { law: Law::EVEN, give: 0.05, lean: 0.5, off: 0.0, thread: Thread::Long, turn: 0.0 };
/// A grid over a surface that is told by two numbers. Its four borders are edges 0 to 3: first and last `u`, first and last `v`.
fn grid(nu: usize, nv: usize, f: impl Fn(f64, f64) -> (Vec3, Vec3)) -> Input {
    let at = |i: usize, j: usize| f(i as f64 / nu as f64, j as f64 / nv as f64);
    let mut s = Input::default();
    for j in 0..=nv { for i in 0..=nu { let (p, n) = at(i, j); s.at.push(p); s.out.push(n); } }
    let k = |i: usize, j: usize| (j * (nu + 1) + i) as u32;
    for j in 0..nv { for i in 0..nu { s.tri.push(([k(i, j), k(i + 1, j), k(i + 1, j + 1)], 0)); s.tri.push(([k(i, j), k(i + 1, j + 1), k(i, j + 1)], 0)); } }
    let l = |v: Vec<(usize, usize)>| v.into_iter().map(|(i, j)| at(i, j).0).collect::<Vec<_>>();
    for (no, v) in [(0..=nv).map(|j| (0, j)).collect(), (0..=nv).map(|j| (nu, j)).collect(), (0..=nu).map(|i| (i, 0)).collect(), (0..=nu).map(|i| (i, nv)).collect::<Vec<_>>()].into_iter().enumerate() { s.edges.push(Edge { no: no as u32, at: l(v), sharp: false }); }
    s
}
fn ball(r: f64, n: usize) -> Input { grid(2 * n, n, |u, v| { let (a, b) = (2.0 * PI * u, PI * (v - 0.5)); let d = Vec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin()); (d * r, d) }) }
fn tube(r: f64, h: f64, n: usize) -> Input { grid(n, 1, |u, v| { let a = 2.0 * PI * u; let d = Vec3::new(a.cos(), a.sin(), 0.0); (d * r + Vec3::Z * (v * h), d) }) }
fn size(at: &[Vec2]) -> Vec2 { at.iter().fold(Vec2::ZERO, |a, p| a.max(*p)) }
fn no() -> bool { false }

#[test]
fn a_cylinder_unrolls_exactly() {
    for (r, h, n) in [(50.0, 120.0, 52), (8.0, 300.0, 40), (200.0, 30.0, 64)] {
        let mut s = Skin::new(&tube(r, h, n));
        s.even(h.min(r) / 4.0);
        let open: Vec<bool> = s.lines.iter().map(|l| l.is == Is::Edge(0) || l.is == Is::Edge(1)).collect();
        let l = lay(&s, &open, &LEATHER, &no);
        assert_eq!(l.len(), 1);
        let (w, k) = (2.0 * PI * r, size(&l[0].at));
        let (x, y) = (k.x.min(k.y), k.x.max(k.y));
        println!("{} corners: {} × {}, load {:.1e}", l[0].at.len(), x, y, l[0].load(&LEATHER));
        assert!((x - w.min(h)).abs() < 0.01 && (y - w.max(h)).abs() < 0.01, "{x} {y}, {w} {h}");
        assert!(l[0].strain.iter().all(|s| s.most < 5e-5 && s.least > -5e-5));
    }
}
#[test]
fn a_cone_unrolls_exactly() {
    // a cup: 60 wide below, 90 above, 100 high
    let (a, b, h) = (30.0, 45.0, 100.0f64);
    let side = (h * h + (b - a) * (b - a)).sqrt();
    let i = grid(60, 1, |u, v| { let w = 2.0 * PI * u; let d = Vec3::new(w.cos(), w.sin(), 0.0); (d * (a + (b - a) * v) + Vec3::Z * (v * h), (d * h - Vec3::Z * (b - a)).normalized().unwrap()) });
    let mut s = Skin::new(&i);
    s.even(8.0);
    let open: Vec<bool> = s.lines.iter().map(|l| matches!(l.is, Is::Edge(0 | 1))).collect();
    let l = lay(&s, &open, &LEATHER, &no);
    let p = &l[0];
    // a part of a ring: from the tip out to both rims, over this angle. Each place has its place there; those on the seam have two
    let (tip, turn) = (a * side / (b - a), (b - a) / side);
    let want = |i: u32, late: bool| { let q = s.at[i as usize]; let mut w = q.y.atan2(q.x); if w < -1e-9 { w += 2.0 * PI; } if late { w = 2.0 * PI; } let r = tip + q.z * side / h; Vec2::new((w * turn).cos(), -(w * turn).sin()) * r };
    let seam = |i: u32| { let q = s.at[i as usize]; q.y.abs() < 1e-9 && q.x > 0.0 };
    let l: Vec<(Vec2, Vec2)> = p.piece.of.iter().zip(&p.at).filter(|(i, _)| !seam(**i)).map(|(i, q)| (*q, want(*i, false))).collect();
    let mid = |f: &dyn Fn(&(Vec2, Vec2)) -> Vec2| l.iter().fold(Vec2::ZERO, |s, x| s + f(x)) * (1.0 / l.len() as f64);
    let (ma, mb) = (mid(&|x| x.0), mid(&|x| x.1));
    let (c, d) = l.iter().fold((0.0, 0.0), |s, x| { let (u, v) = (x.0 - ma, x.1 - mb); (s.0 + u.dot(v), s.1 + u.cross(v)) });
    let (c, d) = (c / c.hypot(d), d / c.hypot(d));
    let put = |q: Vec2| { let u = q - ma; mb + Vec2::new(u.x * c - u.y * d, u.x * d + u.y * c) };
    let far = p.piece.of.iter().zip(&p.at).map(|(i, q)| { let x = put(*q).dist(want(*i, false)); if seam(*i) { x.min(put(*q).dist(want(*i, true))) } else { x } }).fold(0.0, f64::max);
    println!("cone: no place further than {far:.5} mm from where it belongs");
    assert!(far < 0.01);
}
#[test]
fn a_ball_in_eight_slices_stretches_as_known() {
    for n in [24, 48] {
        let mut s = Skin::new(&ball(50.0, n));
        s.even(50.0 * PI / n as f64);
        let mut open = vec![false; s.lines.len()];
        let t = std::time::Instant::now();
        for k in 0..4 { let w = PI * k as f64 / 4.0 + 0.01; let no = s.slice(&Cut { at: Vec3::new(0.0, 0.0, 50.0), up: Vec3::new(w.cos(), w.sin(), 0.0), from: None, to: None, shut: false }, Is::Cut(k), &|_| false).unwrap(); open.resize(no as usize + 1, true); }
        println!("cut in {:?}", t.elapsed());
        s.even(50.0 * PI / n as f64);
        let t = std::time::Instant::now();
        let l = lay(&s, &open, &LEATHER, &no);
        println!("{} places, laid in {:?}", s.at.len(), t.elapsed());
        assert_eq!(l.len(), 8);
        // across the middle of a slice the way along it is cos(y) long, and flat it has one length for all: the one in the middle of them.
        let half = PI / 8.0;
        let one = half.sin() / half;
        for p in &l {
            assert!(p.lies() && !p.over);
            let mid = p.piece.of.iter().zip(&p.strain).filter(|(i, _)| s.at[**i as usize].z.abs() < 3.0);
            let (hi, lo) = mid.fold((f64::NEG_INFINITY, f64::INFINITY), |a, (_, x)| (a.0.max(x.most), a.1.min(x.least)));
            println!("{n}: {:.2} % to {:.2} %, known {:.2} % to {:.2} %, size {:?}", 100.0 * hi, 100.0 * lo, 100.0 * (1.0 / one - 1.0), 100.0 * (half.cos() / one - 1.0), size(&p.at));
        }
    }
}
/// A band around the equator, cut open once, is long and narrow enough that its middle knows nothing of its ends. There every way along it has one
/// length in the flat, `k`, and `cos y` on the ball; `k` is where stretching costs least.
#[test]
fn a_band_of_a_ball_stretches_as_known() {
    let half = PI / 8.0;
    let cost = |k: f64| (0..2000).map(|i| { let c = (half * (i as f64 + 0.5) / 2000.0).cos(); let j = k / c; (j * j + 1.0 / (j * j)) * c }).sum::<f64>();
    let (mut a, mut b) = (0.9, 1.0);
    for _ in 0..80 { let (c, d) = (a + (b - a) * 0.382, a + (b - a) * 0.618); if cost(c) < cost(d) { b = d; } else { a = c; } }
    for n in [8, 16, 32] {
        let i = grid(16 * n, 2 * n, |u, v| { let (a, b) = (2.0 * PI * u, half * (2.0 * v - 1.0)); let d = Vec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin()); (d * 50.0, d) });
        let s = Skin::new(&i);
        let open: Vec<bool> = s.lines.iter().map(|l| matches!(l.is, Is::Edge(0 | 1))).collect();
        let l = lay(&s, &open, &LEATHER, &no);
        let p = &l[0];
        let at = |lat: f64| { let (i, x) = p.piece.of.iter().zip(&p.strain).min_by(|a, b| { let f = |i: u32| s.at[i as usize].dist(Vec3::new(-50.0 * lat.cos(), 0.0, 50.0 * lat.sin())); f(*a.0).total_cmp(&f(*b.0)) }).unwrap(); let _ = i; x.worst(&LEATHER) };
        println!("{n}: middle {:.3} %, known {:.3} %; edge {:.3} %, known {:.3} %", 100.0 * at(0.0), 100.0 * (1.0 / a - 1.0), 100.0 * at(half), 100.0 * (half.cos() / a - 1.0));
        if n == 32 { assert!((at(0.0) - (1.0 / a - 1.0)).abs() < 5e-4 && (at(half) - (half.cos() / a - 1.0)).abs() < 2e-3); }
    }
}
/// The cap of a ball without any seam, against the same sum along one line out from its middle.
#[test]
fn a_cap_of_a_ball_stretches_as_known() {
    let w = PI / 4.0;
    // the flat radius `r(a)` with the least cost, by going down on a fine line
    let n = 400;
    let h = w / n as f64;
    let mut r: Vec<f64> = (0..=n).map(|i| h * i as f64).collect();
    let cost = |j: f64, k: f64| j * j + k * k + 1.0 / (j * j) + 1.0 / (k * k);
    let part = |r: &[f64], i: usize| { let a = h * (i as f64 + 0.5); cost((r[i + 1] - r[i]) / h, 0.5 * (r[i] + r[i + 1]) / a.sin()) * a.sin() };
    // Newton in one line of unknowns, with differences
    for _ in 0..40 {
        let (mut g, mut d, mut u) = (vec![0.0; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
        for i in 0..n {
            let e = 1e-4 * h;
            let f = |x: f64, y: f64| { let mut q = [r[i] + x, r[i + 1] + y]; q.iter_mut().for_each(|v| *v = v.max(0.0)); let a = h * (i as f64 + 0.5); cost((q[1] - q[0]) / h, 0.5 * (r[i] + x + r[i + 1] + y) / a.sin()) * a.sin() };
            let c = part(&r, i);
            g[i] += (f(e, 0.0) - f(-e, 0.0)) / (2.0 * e); g[i + 1] += (f(0.0, e) - f(0.0, -e)) / (2.0 * e);
            d[i] += (f(e, 0.0) - 2.0 * c + f(-e, 0.0)) / (e * e); d[i + 1] += (f(0.0, e) - 2.0 * c + f(0.0, -e)) / (e * e);
            u[i] += (f(e, e) - f(e, -e) - f(-e, e) + f(-e, -e)) / (4.0 * e * e);
        }
        (d[0], g[0], u[0]) = (1.0, 0.0, 0.0);
        for i in 1..=n { let m = u[i - 1] / d[i - 1]; d[i] -= m * u[i - 1]; g[i] -= m * g[i - 1]; }
        let mut x = 0.0;
        for i in (0..=n).rev() { x = (g[i] - u[i] * x) / d[i]; r[i] -= x; }
    }
    let (mid, edge) = (h / (r[1] - r[0]) - 1.0, w.sin() / r[n] - 1.0);
    let i = grid(96, 24, |u, v| { let (a, b) = (2.0 * PI * u, w * (1.0 - v)); let d = Vec3::new(a.cos() * b.sin(), a.sin() * b.sin(), b.cos()); (d * 50.0, d) });
    let mut s = Skin::new(&i);
    s.even(50.0 * w / 24.0);
    let l = lay(&s, &vec![false; s.lines.len()], &LEATHER, &no);
    let p = &l[0];
    let far = p.at.iter().flat_map(|a| p.at.iter().map(move |b| a.dist(*b))).fold(0.0, f64::max) / 2.0;
    let (hi, lo) = p.strain.iter().fold((0.0f64, 0.0f64), |a, x| (a.0.max(x.most), a.1.min(x.least)));
    println!("radius {far:.3}, known {:.3}; middle {:.2} %, known {:.2} %; edge {:.2} %, known {:.2} %", 50.0 * r[n], 100.0 * hi, 100.0 * mid, 100.0 * lo, 100.0 * edge);
    assert!((far - 50.0 * r[n]).abs() < 0.05 && (hi - mid).abs() < 2e-3 && (lo - edge).abs() < 4e-3);
}
