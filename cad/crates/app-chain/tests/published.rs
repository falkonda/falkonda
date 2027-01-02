//! Published examples, each to the last digit that is given there. Where a source is wrong or differs, it says so here.

use app_chain::{Chain, Link, Play, Lies, Rule, Spread, Want};

fn near(what: &str, is: f64, should: f64, by: f64) { assert!((is - should).abs() <= by, "{what}: {is}, published {should}"); }
fn both(what: &str, is: (f64, f64), should: (f64, f64), by: f64) { near(what, is.0, should.0, by); near(what, is.1, should.1, by); }
/// Half of the last digit that is given.
const D2: f64 = 0.005_000_1;
const D3: f64 = 0.000_500_1;
const D4: f64 = 0.000_050_1;
const EXACT: f64 = 1e-9;

/// casim, "Toleranzmanagement, Musterlösungen Teil 3", 2018: a disc with play between two walls, one bell and two sloped spreads.
#[test]
fn casim_row() {
    let s = Spread::Sloped { top: 0.5 };
    let c = Chain::of(vec![Link::new(1.75, 0.0, -0.06, -1.0), Link::new(18.0, 0.3, 0.1, 1.0).spread(s), Link::new(16.25, 0.1, 0.0, -1.0).spread(s)]);
    both("ends", c.worst(), (0.0, 0.36), EXACT);
    near("sigma", c.sigma(), 0.052_001_6, 1e-7);
    near("three sigma wide", 6.0 * c.sigma(), 0.312, D3);
    near("four sigma wide", 8.0 * c.sigma(), 0.416, D3);
    near("times narrower", 0.36 / (6.0 * c.sigma()), 1.153, D3 + 1e-3); // 1.1538: cut off there instead of rounded
}
/// The same, exercise 4: how many are good.
#[test]
fn casim_share() {
    let c = Chain::of(vec![Link::both(0.18, 3.0 * 0.042, 1.0)]);
    // they read a table with one digit: 1.7 and -1.9 standard deviations, and cut off what comes after 92.6 %
    near("good", 1.0 - c.fails(Want { min: Some(0.18 - 1.9 * 0.042), max: Some(0.18 + 1.7 * 0.042) }), 0.926, 1e-3);
    near("good, exactly", 1.0 - c.fails(Want { min: Some(0.1), max: Some(0.25) }), 0.923_804, 1e-6);
}
/// The same, exercise 7: a lever makes one size count three times.
#[test]
fn casim_lever() {
    let c = Chain::of(vec![Link::both(45.0, 0.3, 1.0), Link::new(31.0, 0.0, -0.3, -1.0), Link::both(11.0, 0.2, -1.0), Link::new(0.0, 0.5, 0.0, -3.0)]);
    both("ends", c.worst(), (1.0, 3.8), EXACT);
}
fn dswerk(a: f64, t: f64) -> Chain { Chain::of(vec![Link::both(a, t, 1.0), Link::new(1.6, 0.14, 0.0, 1.0), Link::new(1.5, 0.0, -0.06, -1.0), Link::new(16.0, 0.0, -0.12, -1.0), Link::new(20.0, 0.0, -0.13, -1.0), Link::new(30.0, 0.0, -0.13, -1.0)]) }
fn even(mut c: Chain) -> Chain { for l in &mut c.links { l.spread = Spread::Even; } c }
/// dswerk.de, "Toleranzkette": a shaft with a bearing, two wheels and a ring, in three versions.
#[test]
fn dswerk_shaft() {
    let want = Want { min: Some(0.05), max: Some(0.50) };
    let a = dswerk(66.1, 0.3);
    near("as drawn", a.gap, 0.20, EXACT);
    near("middle", a.mid(), 0.49, EXACT);
    both("ends", a.worst(), (-0.10, 1.08), EXACT);
    near("root of squares", 6.0 * a.sigma(), 0.657, D3);
    both("root of squares", a.rss(), (0.16, 0.82), D2);
    // "even" there: the spread of even sizes, added up as if it was a bell
    both("even", even(a.clone()).rss(), (-0.08, 1.06), D2);
    near("do not fit", even(a).fails(want), 0.49, 0.01);
    let b = dswerk(66.1, 0.05);
    both("ends", b.worst(), (0.15, 0.83), EXACT);
    both("root of squares", b.rss(), (0.35, 0.63), D2);
    both("even", even(b.clone()).rss(), (0.24, 0.74), D2);
    near("do not fit", even(b).fails(want), 0.45, 0.01);
    let c = dswerk(65.85, 0.05);
    near("middle", c.mid(), 0.24, EXACT);
    both("ends", c.worst(), (-0.10, 0.58), EXACT);
    both("root of squares", c.rss(), (0.097, 0.383), D3);
    both("even", even(c.clone()).rss(), (-0.007, 0.487), D3);
    // they tried many by chance: 0.86 % below 0.05, 0.08 % below 0, 0.02 % above 0.50
    let e = even(c.clone());
    near("below 0.05", e.fails_by(want).0, 0.0086, 5e-4);
    near("below 0", e.fails_by(Want { min: Some(0.0), max: None }).0, 0.0008, 1e-4);
    near("above 0.50", e.fails_by(want).1, 0.0002, 1e-4);
    near("bells", c.fails(want), 0.000_04, 1e-5);
}
fn jch(t: f64) -> Chain { Chain::of(vec![Link::both(39.80, t, 1.0), Link::new(12.0, 0.0, -0.12, -1.0), Link::both(8.0, 0.05, -1.0), Link::both(18.0, 0.08, -1.0), Link::both(1.5, 0.04, -1.0)]) }
/// jchtrade.com, example of their calculator: a housing with four parts.
#[test]
fn jch_housing() {
    let c = jch(0.15);
    near("middle", c.mid(), 0.36, EXACT);
    both("ends", c.worst(), (-0.02, 0.74), EXACT);
    near("root of squares", 3.0 * c.sigma(), 0.1913, D4);
    both("root of squares", c.rss(), (0.169, 0.551), D3);
    near("one and a half times", 4.5 * c.sigma(), 0.2870, D4);
    for (is, should) in c.shares(true).iter().zip([39.5, 15.8, 13.2, 21.1, 10.5]) { near("share of the ends", is * 100.0, should, 0.050_01); }
    for (is, should) in c.shares(false).iter().zip([61.5, 9.8, 6.8, 17.5, 4.4]) { near("share of the squares", is * 100.0, should, 0.050_01); }
    near("per million", c.fails(Want { min: Some(0.05), max: Some(0.80) }) * 1e6, 0.6, 0.050_01);
    near("repaired", jch(0.08).worst().0, 0.05, EXACT);
}
/// Wevolver, "Tolerance stack-up": a housing with two bearings, a spacer and a ring.
#[test]
fn bearings() {
    let c = Chain::of(vec![Link::both(52.4, 0.2, 1.0), Link::both(15.0, 0.05, -1.0), Link::both(20.0, 0.1, -1.0), Link::both(15.0, 0.05, -1.0), Link::both(2.0, 0.05, -1.0)]);
    both("ends", c.worst(), (-0.05, 0.85), EXACT);
    near("root of squares", 3.0 * c.sigma(), 0.240, D3);
    both("root of squares", c.rss(), (0.16, 0.64), D2);
    for (is, should) in c.shares(false).iter().zip([69.6, 4.3, 17.4, 4.3, 4.3]) { near("share", is * 100.0, should, 0.050_01); }
}
/// ASEE 33444: five equal blocks.
#[test]
fn blocks() {
    let c = Chain::of((0..5).map(|_| Link::both(2.0, 0.015, 1.0)).collect());
    both("ends", c.worst(), (9.925, 10.075), EXACT);
    near("root of squares", 3.0 * c.sigma(), 0.034, D3);
}

/// What is worked out against the same by many tries, with everything in it at once.
#[test]
fn same_as_many_tries() {
    let mut c = Chain::of(vec![Link::both(20.0, 0.1, 1.0), Link::new(9.0, 0.0, -0.12, -1.0).spread(Spread::Even), Link::both(10.6, 0.08, -1.0).spread(Spread::Sloped { top: 0.5 })]);
    c.plays = vec![Play { hole: Link::new(8.0, 0.09, 0.0, 1.0), pin: Link::new(8.0, -0.03, -0.06, 1.0), slope: 1.0, lies: Lies::Any }];
    let mut s = 7u64;
    let mut one = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 11) as f64 / (1u64 << 53) as f64 };
    let mut out = vec![];
    for _ in 0..400_000 {
        let mut bell = |t: f64| { let (a, b) = (one(), one()); t / 3.0 * (-2.0 * a.max(1e-300).ln()).sqrt() * (std::f64::consts::TAU * b).cos() };
        let (a, h, p) = (bell(0.1), bell(0.045), bell(0.015));
        let (x, y, z, w) = (one(), one(), one(), one());
        let room = 0.5 * (8.045 + h - (8.0 - 0.045 + p));
        out.push(0.4 + a + 0.12 * x - 0.08 * (0.75 * (2.0 * y - 1.0) + 0.25 * (2.0 * z - 1.0)) + room * (2.0 * w - 1.0));
    }
    out.sort_by(f64::total_cmp);
    let (lo, hi) = c.usual();
    near("lower", lo, out[540], 0.003);
    near("upper", hi, out[400_000 - 541], 0.003);
    for m in [0.25, 0.3, 0.35] { near("below", c.fails_by(Want { min: Some(m), max: None }).0, out.partition_point(|v| *v < m) as f64 / 400_000.0, 0.002); }
}

/// The cheapest way out, against all there are.
#[test]
fn mends() {
    let mut c = jch(0.15);
    for (i, l) in c.links.iter_mut().enumerate() { l.same = i; }
    let w = Want { min: Some(0.05), max: Some(0.80) };
    let m = c.mend(w, Rule::Always, &|c| c).expect("does not fit as it is");
    assert!(!m.fails && m.chain.fits(w, Rule::Always), "{m:?}");
    // another housing length would do without any tighter tolerance: 0.72 ... 0.76 wide, 0.75 wanted
    assert!(!m.shift_does, "0.76 does not go into 0.75");
    let cost = |ts: &[f64]| c.links.iter().zip(ts).map(|(l, t)| app_chain::cost(l.size, *t) - app_chain::cost(l.size, 2.0 * l.half())).sum::<f64>();
    let found: f64 = m.tighter.iter().map(|t| app_chain::cost(c.links[t.same].size, t.up - t.lo) - app_chain::cost(c.links[t.same].size, 2.0 * c.links[t.same].half())).sum();
    // theirs: the housing from 0.15 to 0.08
    assert!(found <= cost(&[0.16, 0.12, 0.1, 0.16, 0.08]) + 1e-9, "{m:?}");
    // all but 1 of 1,000 fit already
    assert!(c.mend(w, Rule::But(0.001), &|c| c).is_none());
    // what is bought stays
    for l in c.links.iter_mut().skip(1) { l.fixed = true; }
    let m = c.mend(w, Rule::Always, &|c| c).expect("mend");
    assert_eq!(m.tighter.len(), 1);
    assert!((m.tighter[0].up - 0.08).abs() < 1e-9, "{m:?}");
    c.links[0].fixed = true;
    assert!(c.mend(w, Rule::Always, &|c| c).is_some_and(|m| m.fails && m.tighter.is_empty()));
}
