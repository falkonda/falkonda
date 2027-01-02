//! What a cable comes to in a whole assembly, with its joints.
mod help;
use app_cable::plan::*;
use app_doc::app_joint::{Assembly, CompId, Connector, Kind};
use app_doc::cables::{Cable, Sort, Stop, Wire};
use help::{block, v};
use kern_math::{Transform, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Case { mech: Assembly, all: Vec<Solid>, base: CompId, lid: CompId }
/// 120 wide, 80 deep, 40 high, with a board below and one in a lid that hangs at the back.
fn case(limits: Option<(f64, f64)>) -> Case {
    let mut mech = Assembly::new();
    let (base, lid) = (mech.part("Case"), mech.part("Lid"));
    mech.set_ground(base, true).unwrap();
    let at = |c| Connector::along(c, v(0.0, 80.0, 40.0), -Vec3::X);
    let ask = Kind::Turning.between(at(base), at(lid)).name("Hinge").flip(false);
    mech.add(match limits { Some((a, b)) => ask.limits(a, b), None => ask }).unwrap();
    let mut all = vec![];
    let mut put = |comp, lo, hi| { let tag = all.len(); all.push(Solid { comp, at: Transform::IDENTITY, skin: block(lo, hi), sheet: false, tag }); };
    put(base, [0.0, 0.0, 0.0], [120.0, 80.0, 2.0]);
    put(base, [0.0, 0.0, 2.0], [2.0, 80.0, 40.0]);
    put(base, [118.0, 0.0, 2.0], [120.0, 80.0, 40.0]);
    put(base, [2.0, 0.0, 2.0], [118.0, 2.0, 40.0]);
    put(base, [2.0, 78.0, 2.0], [118.0, 80.0, 40.0]);
    put(base, [10.0, 10.0, 6.0], [110.0, 70.0, 7.6]);
    put(base, [55.0, 30.0, 7.6], [65.0, 36.0, 13.6]);
    put(lid, [0.0, 0.0, 40.0], [120.0, 80.0, 42.0]);
    put(lid, [20.0, 15.0, 34.0], [100.0, 60.0, 35.6]);
    put(lid, [40.0, 40.0, 28.0], [50.0, 46.0, 34.0]);
    Case { mech, all, base, lid }
}
fn stop(id: u32, on: CompId, at: [f64; 3], way: Option<[f64; 3]>) -> Stop { Stop { id, on: on.number(), at, way, ..Stop::default() } }
fn cable(c: &Case) -> Cable { Cable { stops: vec![stop(1, c.base, [60.0, 33.0, 13.6], Some([0.0, 0.0, 1.0])), stop(2, c.lid, [45.0, 43.0, 28.0], Some([0.0, 0.0, -1.0]))], wires: vec![Wire::default()], sort: Sort::Bundle, bend: Some(7.5), gap: 0.5, ..Cable::default() } }
fn run(c: &Case, l: &[(u32, Cable)]) -> BTreeMap<u32, std::sync::Arc<Run>> {
    let t = Instant::now();
    let r = plan(&c.mech, &l.iter().cloned().collect(), &c.all, &BTreeSet::new(), &BTreeMap::new(), &AtomicBool::new(false)).unwrap();
    for (k, r) in &r { println!("{k}: long {} least {:.1} bend {:.2} of {} gap {:.2} spots {} in {:?} {:?}", r.length, r.least, r.bend, r.allowed, r.gap, r.travel.moves.spots.len(), t.elapsed(), r.travel.ways); for w in &r.wrong { println!("   {w:?} {}", r.travel.say(w.spot).english()); } }
    r
}

#[test]
fn it_follows_the_hinge() {
    let mut c = case(Some((0.0, 110.0)));
    let r = run(&c, &[(1, cable(&c))]);
    assert!(r[&1].wrong.is_empty() && r[&1].moves());
    // where the lid stands now changes nothing
    let j = c.mech.joints()[0].id;
    c.mech.go(j, 60.0).unwrap();
    let again = plan(&c.mech, &BTreeMap::from([(1, cable(&c))]), &c.all, &BTreeSet::new(), &r, &AtomicBool::new(false)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&again[&1], &r[&1]));
    // one that is given too short says how much is missing, and where
    let short = run(&c, &[(1, Cable { long: Some(70.0), ..cable(&c) })]);
    let w = short[&1].wrong.iter().find(|w| matches!(w.what, Trouble::Short(_))).expect("too short");
    assert!(short[&1].travel.say(w.spot).starts_with("Hinge at "), "{}", short[&1].travel.say(w.spot).english());
    let long = run(&c, &[(1, Cable { long: Some(100.0), ..cable(&c) })]);
    assert_eq!(long[&1].length, 100.0);
}
#[test]
fn a_hinge_without_limits() {
    let c = case(None);
    let r = run(&c, &[(1, cable(&c))]);
    let w = &r[&1].travel.ways[0];
    assert!(w.open && w.lo > -10.0 && w.hi > 170.0, "{w:?}");
    assert!(r[&1].length.is_finite());
}
#[test]
fn a_clip_a_branch_and_a_pipe() {
    let c = case(Some((0.0, 110.0)));
    let mut a = cable(&c);
    a.stops.insert(1, Stop { up: Some([0.0, 0.0, 1.0]), ..stop(3, c.base, [60.0, 60.0, 9.0], None) });
    let b = Cable { stops: vec![stop(1, c.base, [60.0, 60.0, 9.0], None), stop(2, c.base, [20.0, 20.0, 7.6], Some([0.0, 0.0, 1.0]))], ..cable(&c) };
    let p = Cable { sort: Sort::Pipe, d: Some(4.0), bend: None, stops: vec![stop(1, c.base, [15.0, 2.0, 25.0], Some([0.0, 1.0, 0.0])), stop(2, c.base, [118.0, 65.0, 20.0], Some([-1.0, 0.0, 0.0]))], ..cable(&c) };
    let r = run(&c, &[(1, a), (2, b), (3, p.clone())]);
    assert_eq!(r[&1].spans.iter().map(|s| s.1).collect::<Vec<_>>(), [false, true]);
    assert!(r.values().all(|r| r.wrong.is_empty()));
    let bends = r[&3].bends().unwrap();
    println!("{bends:?}");
    // a pipe that would have to follow the lid
    let r = run(&c, &[(1, Cable { stops: vec![p.stops[0].clone(), stop(2, c.lid, [60.0, 40.0, 34.0], Some([0.0, 0.0, -1.0]))], ..p })]);
    assert!(r[&1].wrong.iter().any(|w| w.what == Trouble::Stiff));
}
#[test]
fn a_branch_in_the_air_and_no_room() {
    let c = case(Some((0.0, 110.0)));
    let mut a = cable(&c);
    a.stops.insert(1, stop(3, c.base, [58.0, 38.0, 20.0], None));
    let b = Cable { stops: vec![stop(1, c.base, [58.0, 38.0, 20.0], None), stop(2, c.base, [25.0, 45.0, 13.6], Some([0.0, 0.0, 1.0]))], ..cable(&c) };
    let t = Instant::now();
    let r = run(&c, &[(1, Cable { bend: Some(26.0), ..a.clone() })]);
    println!("no room: {:?}", t.elapsed());
    assert!(!r[&1].wrong.is_empty());
    let t = Instant::now();
    run(&c, &[(1, a), (2, b)]);
    println!("room: {:?}", t.elapsed());
}
/// The usual bend has no room between two plugs that nearly touch: then it takes the widest that fits, and says what would be usual.
#[test]
fn the_widest_bend_that_fits() {
    let c = case(Some((0.0, 110.0)));
    let w = Wire { mm2: 0.14, ..Wire::default() };
    for (d, wires) in [(None, vec![w.clone(); 3]), (Some(5.0), vec![])] {
        let t = Instant::now();
        let r = run(&c, &[(1, Cable { bend: None, d, gap: 1.0, wires, sort: if d.is_some() { Sort::Cable } else { Sort::Bundle }, ..cable(&c) })]);
        let r = &r[&1];
        println!("d {} usual {} allowed {:.1} in {:?}", r.d, r.usual, r.allowed, t.elapsed());
        assert!(r.allowed <= r.usual && r.length < 250.0);
    }
}
/// The case of the window's test: smaller boards, and a clip on the floor beside them.
fn small(limits: (f64, f64)) -> Case {
    let mut c = case(Some(limits));
    c.all.truncate(5);
    let mut put = |comp, lo, hi| { let tag = c.all.len(); c.all.push(Solid { comp, at: Transform::IDENTITY, skin: block(lo, hi), sheet: false, tag }); };
    put(c.base, [30.0, 20.0, 5.4], [90.0, 60.0, 7.0]);
    put(c.base, [66.0, 32.5, 7.0], [74.0, 37.5, 13.0]);
    put(c.base, [36.0, 49.5, 7.0], [44.0, 54.5, 13.0]);
    put(c.lid, [0.0, 0.0, 40.0], [120.0, 80.0, 42.0]);
    put(c.lid, [30.0, 20.0, 34.0], [90.0, 60.0, 35.6]);
    put(c.lid, [66.0, 41.5, 28.0], [74.0, 46.5, 34.0]);
    c
}
#[test]
fn a_clip_on_the_floor() {
    let c = small((0.0, 110.0));
    let w = Wire { mm2: 0.22, ..Wire::default() };
    let mut a = Cable { bend: None, gap: 1.0, wires: vec![w; 3], stops: vec![stop(1, c.base, [70.0, 35.0, 13.0], Some([0.0, 0.0, 1.0])), stop(2, c.lid, [70.0, 44.0, 28.0], Some([0.0, 0.0, -1.0]))], ..cable(&c) };
    let t = Instant::now();
    let r = run(&c, &[(1, a.clone())]);
    println!("free: {:?}", t.elapsed());
    assert!(r[&1].wrong.is_empty());
    a.stops.insert(1, Stop { up: Some([0.0, 0.0, 1.0]), ..stop(3, c.base, [15.0, 60.0, 3.65], None) });
    let t = Instant::now();
    let r = run(&c, &[(1, a)]);
    println!("clip: {:?} allowed {} spans {:?}", t.elapsed(), r[&1].allowed, r[&1].spans);
    assert!(r[&1].wrong.is_empty());
}
/// However it runs along the floor at its clip, it gets there without a bend that is too tight.
#[test]
fn into_a_clip_from_everywhere() {
    let c = small((0.0, 110.0));
    for k in 0..12 {
        let (s, q) = (f64::from(k) * std::f64::consts::PI / 6.0).sin_cos();
        for bend in [9.3, 6.0] {
        let a = Cable { bend: Some(bend), gap: 1.0, d: Some(3.1), wires: vec![], stops: vec![stop(1, c.base, [70.0, 35.0, 13.0], Some([0.0, 0.0, 1.0])), stop(2, c.base, [15.0, 60.0, 3.65], Some([-q, -s, 0.0]))], ..cable(&c) };
        let r = plan(&c.mech, &BTreeMap::from([(1, a)]), &c.all, &BTreeSet::new(), &BTreeMap::new(), &AtomicBool::new(false)).unwrap();
        let r = &r[&1];
        assert!(r.wrong.is_empty(), "{} R{bend}: {:?}", k * 30, r.wrong);
        }
    }
}
/// From the floor of a case that shuts to the outside of its wall: it says so soon, and does not look for it all day.
#[test]
fn nothing_leads_out_of_a_shut_case() {
    let c = case(Some((0.0, 110.0)));
    for (from, way) in [([15.0, 60.0, 5.0], None), ([60.0, 60.0, 11.0], Some([0.0, 0.0, 1.0]))] {
        let t = Instant::now();
        let r = run(&c, &[(1, Cable { stops: vec![stop(1, c.base, from, way), stop(2, c.base, [120.0, 40.0, 25.0], Some([1.0, 0.0, 0.0]))], d: Some(5.0), wires: vec![], bend: None, gap: 1.0, ..cable(&c) })]);
        assert_eq!(r[&1].wrong.iter().map(|w| w.what.clone()).collect::<Vec<_>>(), [Trouble::NoWay]);
        println!("shut: {:?}", t.elapsed());
    }
}
/// Twelve cables through the same hinge: how long all of them take together, and one of them on the stage while the lid moves.
#[test]
fn a_dozen_at_once() {
    let c = case(Some((0.0, 110.0)));
    let l: Vec<(u32, Cable)> = (0..12).map(|i| { let x = 14.0 + 8.0 * f64::from(i); (i + 1, Cable { stops: vec![stop(1, c.base, [x, 22.0, 7.6], Some([0.0, 0.0, 1.0])), stop(2, c.lid, [x.clamp(22.0, 98.0), 30.0, 34.0], Some([0.0, 0.0, -1.0]))], bend: None, wires: vec![Wire { mm2: 0.14, ..Wire::default() }; 2], ..cable(&c) }) }).collect();
    let t = Instant::now();
    let r = run(&c, &l);
    let all = t.elapsed();
    let bad: Vec<_> = r.iter().filter(|r| !r.1.wrong.is_empty()).map(|r| (*r.0, r.1.wrong.clone())).collect();
    let at = r[&1].travel.moves.spots[9].at.clone();
    let t = Instant::now();
    for r in r.values() { r.line(&at); }
    println!("dozen: {all:?}, one picture {:?}, wrong {bad:?}", t.elapsed());
    assert!(bad.is_empty());
}
