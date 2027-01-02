//! What is proposed has to hold by the same sums, and has to be no bigger than it needs to be.
use app_bear::bearing::{self, Duty, Kind, Stretch};
use app_bear::bolt::{self, End, Head, Layer};
use app_bear::shaft::{self, Goal, Load, Seat, Sits, Use};
use app_bear::spring::{self, Ends, Stands, Want, Work};
use app_bear::stuff;

/// Numbers that look thrown, always the same.
struct Dice(u64);
impl Dice { fn roll(&mut self, lo: f64, hi: f64) -> f64 { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); lo + (hi - lo) * ((self.0 >> 33) as f64 / 2f64.powi(31)) } }

fn runs(speed: f64, across: f64, along: f64, hours: f64) -> Duty { Duty { stretches: vec![Stretch { share: 1.0, speed, across, along }], hours, ..Duty::default() } }

#[test]
fn bearings() {
    let all = bearing::pick(&[Kind::Deep], 0.0, 20.0, 0.0, &runs(1600.0, 2000.0, 300.0, 10_000.0));
    for (b, l) in all.iter().take(5) { println!("{} {}x{}x{}: {:.0} h simple, {:.0} h modern, kappa {:.2}, a_ISO {:.2}", b.name, b.bore, b.outer, b.wide, l.basic, l.modern, l.kappa, l.a_iso); }
    assert!(!all.is_empty());
    assert!(all.windows(2).all(|w| w[0].0.outer.powi(2) * w[0].0.wide <= w[1].0.outer.powi(2) * w[1].0.wide));
    assert!(bearing::pick(&[Kind::Deep], 25.0, 0.0, 0.0, &runs(1600.0, 2000.0, 300.0, 10_000.0)).iter().all(|(b, _)| b.bore == 25.0));
    // a cylindrical one takes nothing along its axis, a flat one nothing across
    assert!(bearing::pick(&[Kind::Roller], 0.0, 0.0, 0.0, &runs(1000.0, 2000.0, 300.0, 1000.0)).is_empty());
    assert!(bearing::pick(&[Kind::Thrust], 0.0, 0.0, 0.0, &runs(1000.0, 2000.0, 300.0, 1000.0)).is_empty());
    assert!(!bearing::pick(&[Kind::Thrust], 0.0, 0.0, 0.0, &runs(300.0, 0.0, 3000.0, 1000.0)).is_empty());
    let mut names: Vec<_> = app_bear::catalog::ALL.iter().map(|b| b.name).collect();
    names.sort_unstable();
    let n = names.len();
    names.dedup();
    assert_eq!(n, names.len(), "a name twice");
    for b in app_bear::catalog::ALL { assert!(b.bore < b.outer && b.wide > 1.0 && b.c > 100.0 && b.c0 > 50.0 && b.oil >= b.grease && b.grease > 500.0 && b.mass > 0.0 && b.mass < 20.0, "{b:?}"); }
}
/// Within a family a wider bore never comes with a smaller outside, and what it carries fits its size: catches a slip in the table.
#[test]
fn the_table_has_no_slips() {
    let family = |b: &bearing::Rolling| {
        let n = b.name.trim_start_matches("NU").trim_end_matches('E');
        format!("{:?} {}", b.kind, &n[..n.trim_end_matches('B').len() - 2])
    };
    let mut by: std::collections::BTreeMap<String, Vec<&bearing::Rolling>> = Default::default();
    for b in app_bear::catalog::ALL.iter().filter(|b| b.bore >= 10.0) { by.entry(family(b)).or_default().push(b); }
    for (f, mut l) in by {
        l.sort_by(|a, b| a.bore.total_cmp(&b.bore));
        println!("{f}: {}", l.len());
        for w in l.windows(2) {
            assert!(w[1].outer > w[0].outer && w[1].wide >= w[0].wide, "{f}: {} and {}", w[0].name, w[1].name);
            // from one to the next what it carries grows by less than half, and hardly ever falls (the 6913 really carries less than the 6912)
            let (c, c0) = (w[1].c / w[0].c, w[1].c0 / w[0].c0);
            assert!((0.88..2.0).contains(&c) && (0.88..2.0).contains(&c0), "{f}: {} {} and {} {}", w[0].name, w[0].c, w[1].name, w[1].c);
        }
    }
}
#[test]
fn bolts() {
    let plate = |t: f64| Layer { thick: t, outer: 60.0, stiff: 205_000.0, bears: 710.0, grows: 11.5e-6 };
    let g = bolt::grade("8.8").unwrap();
    let mut d = bolt::Duty { pull: (5000.0, 0.0), keep: 1000.0, ..bolt::Duty::default() };
    let mut last = 0.0;
    for pull in [500.0, 2000.0, 5000.0, 20_000.0, 60_000.0] {
        d.pull.0 = pull;
        let (s, long, f) = bolt::pick(Head::Hex, g, &[plate(12.0), plate(15.0)], End::Nut { wide: 0.0 }, &d).unwrap();
        println!("{pull} N: {} x {long}, {:.1} Nm, yield {:.2}, for ever {:.2}, left {:.0} N", s.name, f.torque / 1000.0, f.safe_yield, f.safe_endless, f.left);
        assert!(s.d >= last && f.weak(true).is_empty() && f.left >= d.keep);
        last = s.d;
    }
    // into aluminium it has to go deeper than into steel
    let deep = |breaks: f64| { let s = &bolt::SIZES[4]; let (j, _) = s.joint(Head::Cap, g, &[plate(12.0)], End::Tapped { stiff: 70_000.0, breaks, deep: 16.0, wide: 0.0 }).unwrap(); j.check(&d).thread_needs };
    assert!(deep(260.0) > deep(500.0) && deep(260.0) < 30.0, "{} {}", deep(260.0), deep(500.0));
    // the shares of several bolts add up to what acts
    let l = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0], [20.0, 50.0]];
    let on = bolt::share(&l, [0.0, 0.0, 1000.0], [70.0, -10.0, 0.0], [0.0; 3]);
    let sum: f64 = on.iter().map(|b| b.0).sum();
    let (mx, my): (f64, f64) = (on.iter().zip(&l).map(|(f, p)| f.0 * p[1]).sum(), on.iter().zip(&l).map(|(f, p)| f.0 * p[0]).sum());
    assert!((sum - 1000.0).abs() < 1e-6 && (mx + 10_000.0).abs() < 1e-6 && (my - 70_000.0).abs() < 1e-6, "{sum} {mx} {my}");
    let row = bolt::share(&[[0.0, 0.0], [0.0, 50.0]], [0.0, 0.0, 100.0], [0.0, 75.0, 0.0], [0.0; 3]);
    assert!((row[1].0 - 150.0).abs() < 1e-6 && (row[0].0 + 50.0).abs() < 1e-6, "{row:?}");
}
#[test]
fn springs() {
    let w = spring::wire("SH").unwrap();
    let want = Want { work: Work { low: 20.0, high: 80.0, often: 1e7, stands: Stands::Flat, peened: false }, travel: 15.0, tube: 30.0, rod: 0.0, length: 0.0, ends: Ends::Ground };
    let (p, f) = spring::pick_push(w, &want).unwrap();
    println!("pushed: {p:?}\n{f:#?}");
    assert!(f.holds(&want.work) && (p.middle + p.d) < 30.0 && ((f.at.0 - f.at.1) - 15.0).abs() < 0.8);
    let (p, f) = spring::pick_pull(w, &want).unwrap();
    println!("pulled: {p:?}\n{f:#?}");
    assert!(f.holds(&want.work) && p.start < 20.0 && ((f.at.1 - f.at.0) - 15.0).abs() < 0.8);
    let twist = Want { work: Work { low: 200.0, high: 1000.0, often: 1e5, ..want.work }, travel: 90.0, rod: 8.0, ..want };
    let (p, f) = spring::pick_twist(w, &twist, (20.0, 20.0)).unwrap();
    println!("twisted: {p:?}\n{f:#?}");
    assert!(f.holds(&twist.work, 8.0) && ((f.at.1 - f.at.0) - 90.0).abs() < 7.3);
    // nonsense gets no answer instead of a wrong one
    assert!(spring::pick_push(w, &Want { travel: 0.0, ..want }).is_none() && spring::pick_push(w, &Want { travel: -3.0, ..want }).is_none() && spring::pick_push(w, &Want { tube: 1.0, ..want }).is_none());
    let mut d = Dice(7);
    let mut found = 0;
    for _ in 0..300 {
        let low = d.roll(0.0, 200.0);
        let q = Want { work: Work { low, high: low + d.roll(1.0, 500.0), often: 10f64.powf(d.roll(2.0, 8.0)), stands: Stands::Led, peened: false }, travel: d.roll(0.5, 80.0), tube: d.roll(5.0, 90.0), ..want };
        if let Some((p, f)) = spring::pick_push(&spring::WIRES[(d.roll(0.0, 6.99)) as usize], &q) { found += 1; assert!(f.holds(&q.work) && (p.middle + p.d) <= q.tube && f.safe.is_finite() && f.safe_endless > 0.0, "{q:?} {p:?} {f:?}"); }
    }
    println!("{found} of 300 found a spring");
    assert!(found > 150);
}
fn seat(sits: Sits, at: f64, wide: f64, load: Load) -> Seat { Seat { sits, at, wide, load, tilt: if sits == Sits::Bearing { 0.001 } else { 0.0005 }, d: 0.0, fixed: at < 20.0 } }
#[test]
fn shafts() {
    let s = stuff::find("C45").unwrap();
    let gear = |t: f64, y: f64, z: f64| Load { across: [y, z], twist: t, ..Load::default() };
    let seats = [seat(Sits::Bearing, 10.0, 16.0, Load::default()), seat(Sits::Keyed, 60.0, 30.0, gear(200_000.0, -900.0, 2400.0)), seat(Sits::Bearing, 130.0, 16.0, Load::default()), seat(Sits::End, 170.0, 40.0, gear(-200_000.0, 0.0, 0.0))];
    let (u, g) = (Use::default(), Goal::default());
    let sh = shaft::pick(&seats, s, &u, &g).unwrap();
    for p in &sh.pieces { println!("  {:>6.1} x {:.1}", p.long, p.d); }
    let f = sh.check(s, &u).unwrap();
    for p in &f.places { println!("  at {:>6.1}: {:?} endless {:.2} still {:.2}", p.at, p.notch, p.safe.endless, p.safe.still); }
    println!("  whips at {:?}, {:.2} kg, twists {:.3}°", f.whips, f.mass, f.twisted);
    assert!(f.places[0].safe.endless >= 1.5 && f.places[0].safe.still >= 1.5 && f.whips[0] > 1875.0);
    // no bigger than it has to be: a tenth thinner breaks a rule
    let mut thin = sh.clone();
    for p in &mut thin.pieces { p.d *= 0.85; }
    let t = thin.check(s, &u).unwrap();
    let span = 120.0;
    assert!(t.places[0].safe.endless < 1.5 || t.line.iter().any(|p| p.sags() > span * g.sag * 0.8) || t.line.iter().any(|p| p.tilts() > 0.0004), "{:?}", t.places[0]);
    // what its bearings take holds what acts on it
    let y: f64 = f.holds.iter().map(|h| h[0]).sum();
    assert!((y - 900.0).abs() < 1e-3, "{y}");
    let mut d = Dice(3);
    let mut found = 0;
    for _ in 0..60 {
        let (a, l, t) = (d.roll(30.0, 200.0), d.roll(40.0, 300.0), 10f64.powf(d.roll(3.0, 6.0)));
        let w = d.roll(10.0, 30.0);
        let f = 2.0 * t / d.roll(40.0, 200.0);
        let q = [seat(Sits::Bearing, 10.0, 15.0, Load::default()), seat(Sits::Keyed, 10.0 + a, w, gear(t, -f * 0.36, f)), seat(Sits::Bearing, 10.0 + a + l, 15.0, Load::default()), seat(Sits::End, 60.0 + a + l, 30.0, gear(-t, 0.0, 0.0))];
        if let Some(sh) = shaft::pick(&q, s, &u, &g) { found += 1; let f = sh.check(s, &u).unwrap(); assert!(f.places[0].safe.endless >= 1.45 && f.places[0].safe.still >= 1.45, "{q:?} {sh:?} {:?}", f.places[0]); }
    }
    println!("{found} of 60 found a shaft");
    assert!(found > 50);
}
#[test]
fn faults() {
    use shaft::{Fault, Piece, Shaft, Support};
    let p = Piece { long: 50.0, d: 10.0, bore: 0.0, round: 0.0 };
    let s = |pieces, supports: &[f64]| Shaft { pieces, marks: Vec::new(), loads: Vec::new(), supports: supports.iter().map(|a| Support { at: *a, along: true }).collect() };
    assert_eq!(s(vec![], &[0.0, 50.0]).fault(), Some(Fault::Shape));
    assert_eq!(s(vec![Piece { bore: 12.0, ..p }], &[0.0, 50.0]).fault(), Some(Fault::Shape));
    assert_eq!(s(vec![p], &[0.0, 60.0]).fault(), Some(Fault::Outside));
    assert_eq!(s(vec![p], &[10.0, 10.0]).fault(), Some(Fault::Loose));
    assert_eq!(s(vec![p], &[0.0, 50.0]).fault(), None);
    assert!(s(vec![p], &[10.0]).check(stuff::find("C45").unwrap(), &Use::default()).is_none());
}
