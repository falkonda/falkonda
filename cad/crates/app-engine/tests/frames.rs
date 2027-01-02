//! Frames of profiles, held against numbers worked out by hand.
use app_doc::frames::{Cap, Frame, Gusset, Joint, Meet, Seat, Unlike, bar};
use app_doc::names::Side;
use app_doc::steps::{Bow, Curve, Does, Num, On, Strut, Sketch, Stop};
use app_doc::{At, Part};
use app_engine::bars::Cut;
use app_engine::{Built, Engine, Is, Order};
use kern_occt::Occt;
use kern_script::Kernel;
use std::f64::consts::PI;

mod common;

const T: f64 = 4.0 - PI;
/// The area of a tube 40 × 40 × 3 with corners of 6 outside and 3 inside.
const TUBE: f64 = 1600.0 - T * 36.0 - (1156.0 - T * 9.0);

fn stop(x: &str, y: &str, z: &str) -> Stop { Stop { x: Num(x.into()), y: Num(y.into()), z: Num(z.into()), ..Default::default() } }
fn net(at: &[[&str; 3]], rods: &[(u32, u32)]) -> Does { Does::Curve(Curve { how: Bow::Net, stops: at.iter().map(|p| stop(p[0], p[1], p[2])).collect(), rods: rods.iter().enumerate().map(|(i, r)| Strut { id: i as u32 + 1, a: r.0, b: r.1 }).collect(), ..Default::default() }) }
/// Four legs and four rails.
fn table(high: &str) -> Does {
    net(&[["0", "0", "0"], ["1200", "0", "0"], ["1200", "800", "0"], ["0", "800", "0"], ["0", "0", high], ["1200", "0", high], ["1200", "800", high], ["0", "800", high]], &[(4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)])
}
#[track_caller]
fn built(e: &Engine, p: &Part) -> Built {
    let b = e.build(p, &Order::default()).unwrap();
    for s in &b.steps { assert_eq!(s.is, Is::Fine, "step {}", s.id); assert!(s.remarks.is_empty(), "{:?}", s.remarks); }
    for s in &b.bodies { assert!(Occt.check(&s.body).unwrap().is_empty(), "{:?}: {:?}", s.id, Occt.check(&s.body).unwrap()); }
    b
}
fn volume(b: &Built, piece: u32) -> f64 { Occt.mass(&b.bodies.iter().find(|s| s.id.piece == piece).unwrap().body).unwrap().volume }
fn cut(b: &Built, piece: u32) -> Cut { b.bars.iter().find(|s| s.0.piece == piece).unwrap().1.cut() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}"); }
/// No two of them are in the same place.
#[track_caller]
fn apart(b: &Built) {
    let all: Vec<&kern_occt::Body> = b.bodies.iter().map(|s| &s.body).collect();
    let cx = kern_script::kernel::Ctx::new(1, Default::default());
    for i in 0..all.len() { for j in i + 1..all.len() {
        let v: f64 = Occt.boolean(&cx, kern_script::kernel::BoolOp::Intersection, &[all[i]], &[all[j]]).unwrap().iter().map(|b| Occt.mass(b).unwrap().volume).sum();
        assert!(v < 1e-3, "{:?} and {:?} share {v} mm³", b.bodies[i].id, b.bodies[j].id);
    } }
}

#[test]
fn a_table_is_right_by_hand_and_follows_its_height() {
    let e = Engine::default();
    let mut p = Part::new("Table");
    p.params.push(app_doc::Param { id: "high".into(), v: 750.0.into(), ..Default::default() });
    let n = p.add(table("high"));
    let f = p.add(Does::Frame(Frame { of: vec![n], ..Default::default() }));
    let key = |i| bar(n, i);
    let b = built(&e, &p);
    assert_eq!(b.bodies.len(), 8);
    // the rails are slanted at both ends: 1200 in the middle of the tube, 40 more outside
    for (i, l) in [(1, 1200.0), (2, 800.0), (3, 1200.0), (4, 800.0)] {
        let c = cut(&b, key(i));
        near(c.len, l + 40.0); near(c.least, l - 40.0); near(c.whole, l + 40.0);
        near(c.ends[0].angle, 45.0); near(c.ends[1].angle, 45.0);
        near(c.twist.unwrap(), 0.0);
        near(volume(&b, key(i)), TUBE * l);
    }
    // the legs end under them
    for i in 5..=8 { let c = cut(&b, key(i)); near(c.len, 730.0); near(c.least, 730.0); assert_eq!((c.ends[0].angle, c.ends[1].angle, c.twist), (0.0, 0.0, None)); near(volume(&b, key(i)), TUBE * 730.0); }
    apart(&b);
    common::said(&e, &p, &b);
    // each end has a name
    for s in &b.bodies { let ends = |w: fn(&Side) -> bool| s.faces.iter().filter(|f| w(&f.side)).count(); assert_eq!((ends(|s| matches!(s, Side::Start(_))), ends(|s| matches!(s, Side::End(_)))), (1, 1), "{:?}", s.faces); }
    // higher
    p.set_text(&At::Param("high".into()), "900").unwrap();
    let b = built(&e, &p);
    near(cut(&b, key(5)).len, 880.0);
    near(volume(&b, key(5)), TUBE * 880.0);
    near(cut(&b, key(1)).len, 1240.0);
    // the legs run through
    if let Does::Frame(q) = &mut p.step_mut(f).unwrap().does { q.meet = Meet::Butt; }
    let b = built(&e, &p);
    for i in 5..=8 { near(cut(&b, key(i)).len, 920.0); }
    for (i, l) in [(1, 1160.0), (2, 760.0)] { let c = cut(&b, key(i)); near(c.len, l); assert_eq!(c.ends[0].angle, 0.0); near(volume(&b, key(i)), TUBE * l); }
    apart(&b);
}

#[test]
fn the_line_can_be_the_outside_of_a_frame() {
    let e = Engine::default();
    let mut p = Part::new("Table");
    let n = p.add(table("750"));
    p.add(Does::Frame(Frame { of: vec![n], spot: 0, ..Default::default() }));
    let b = built(&e, &p);
    apart(&b);
    near(cut(&b, bar(n, 1)).len, 1200.0);
    near(cut(&b, bar(n, 5)).len, 710.0);
    let all = b.bodies.iter().map(|s| Occt.bounds(&s.body).unwrap()).reduce(|a, b| kern_math::Aabb3 { min: a.min.min(b.min), max: a.max.max(b.max) }).unwrap();
    for (a, b) in [(all.min.x, 0.0), (all.min.y, 0.0), (all.min.z, 0.0), (all.max.x, 1200.0), (all.max.y, 800.0), (all.max.z, 750.0)] { assert!((a - b).abs() < 1e-6, "{all:?}"); }
}

#[test]
fn every_profile_makes_a_table() {
    let one = std::env::var("KIND").ok();
    for q in app_doc::norms::FAMILIES.iter().filter(|f| one.as_ref().is_none_or(|k| k == f.id)).filter(|f| f.group == app_doc::norms::Group::Profiles) {
        for meet in [Meet::Mitre, Meet::Butt] {
            for spot in [4, 0] {
                let e = Engine::default();
                let mut p = Part::new("Table");
                let n = p.add(table("750"));
                p.add(Does::Frame(Frame { of: vec![n], kind: q.id.into(), size: q.usual.into(), meet: meet.clone(), spot, ..Default::default() }));
                let b = built(&e, &p);
                assert_eq!(b.bodies.len(), 8, "{}", q.id);
                eprintln!("{} {meet:?} {spot}: rail {:?}, leg {:?}", q.id, cut(&b, bar(n, 1)).len, cut(&b, bar(n, 5)).len);
                apart(&b);
            }
        }
    }
}

/// A flat drawing in the front plane: a gate with a slanted bar in it.
fn drawn(lines: &[[f64; 4]], on: On) -> Does {
    let mut k = app_sketch::Sketch::new();
    for l in lines { k.line(app_sketch::Point2::new(l[0], l[1]), app_sketch::Point2::new(l[2], l[3])).unwrap(); }
    Does::Sketch(Sketch { on, draw: app_doc::steps::Drawing(k), ..Default::default() })
}

/// Two bars that leave a corner nearly the same way lie in each other. Nobody can say how long they are, so the list says that.
#[test]
fn a_corner_without_an_answer_says_so() {
    let mut p = Part::new("Sharp");
    let mut c = Curve { how: Bow::Net, stops: [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [900.0, 20.0, 0.0], [0.0, 500.0, 0.0]].iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: p[2].into(), ..Default::default() }).collect(), ..Default::default() };
    for (a, b) in [(0, 1), (0, 2), (0, 3)] { c.rod(a, b); }
    let k = p.add(Does::Curve(c));
    let f = p.add(Does::Frame(Frame { of: vec![k], meet: Meet::Butt, ..Default::default() }));
    let b = Engine::default().build(&p, &Order::default()).unwrap();
    let s = b.step(f).unwrap();
    assert!(s.remarks.iter().any(|r| r.why.contains("not certain") && r.at.is_some_and(|q| q.norm() < 1e-6)), "{:?}", s.remarks);
    let l = app_engine::cuts::list(&p, &b);
    assert_eq!(l.rows.iter().filter(|r| r.doubt).map(|r| r.count()).sum::<usize>(), 2, "{:?}", l.rows.iter().map(|r| r.note()).collect::<Vec<_>>());
    for r in &l.rows { assert_eq!(r.doubt, r.note().contains("not certain") && r.ends_told().contains("not certain"), "{}", r.note().english()); }
    assert!(l.csv(6000.0, 3.0).contains("not certain"));
}

#[test]
fn a_gate_with_a_slanted_bar() {
    let e = Engine::default();
    let mut p = Part::new("Gate");
    let k = p.add(drawn(&[[0.0, 0.0, 1000.0, 0.0], [1000.0, 0.0, 1000.0, 1000.0], [1000.0, 1000.0, 0.0, 1000.0], [0.0, 1000.0, 0.0, 0.0], [0.0, 0.0, 1000.0, 1000.0]], On::Front));
    p.add(Does::Frame(Frame { of: vec![k], ..Default::default() }));
    let b = built(&e, &p);
    assert_eq!(b.bodies.len(), 5);
    apart(&b);
    let l: Vec<Cut> = b.bars.values().map(|b| b.cut()).collect();
    let slant = l.iter().find(|c| c.len > 1100.0).unwrap();
    // it ends in the inner corners, cut to a point there: twice at each end
    assert!(slant.ends.iter().all(|s| s.twice), "{slant:?}");
    near(slant.len, 960.0 * 2f64.sqrt());
}

#[test]
fn bars_that_cross_are_cut_and_bars_in_a_row_are_one() {
    let e = Engine::default();
    let mut p = Part::new("Cross");
    let n = p.add(net(&[["0", "0", "0"], ["1000", "0", "0"], ["500", "-300", "0"], ["500", "300", "0"], ["2000", "0", "0"], ["1500", "0", "400"]], &[(0, 1), (2, 3), (1, 4), (1, 5)]));
    let f = p.add(Does::Frame(Frame { of: vec![n], ..Default::default() }));
    let b = built(&e, &p);
    // the two in a row, the two halves of the one across, and the slanted one that stands on it
    assert_eq!(b.bodies.len(), 4);
    near(cut(&b, bar(n, 1)).len, 2000.0);
    near(cut(&b, bar(n, 2)).len, 280.0);
    apart(&b);
    if let Does::Frame(q) = &mut p.step_mut(f).unwrap().does { q.whole = false; }
    let b = built(&e, &p);
    assert_eq!(b.bodies.len(), 5);
    near(cut(&b, bar(n, 1)).len, 1000.0);
    apart(&b);
    common::said(&e, &p, &b);
}

#[test]
fn round_tubes_are_cut_to_the_shape_of_each_other() {
    let e = Engine::default();
    let mut p = Part::new("Tubes");
    let n = p.add(net(&[["0", "0", "0"], ["1000", "0", "0"], ["500", "0", "300"], ["200", "0", "0"], ["0", "0", "300"]], &[(0, 1), (0, 1), (2, 3)]));
    if let Does::Curve(c) = &mut p.step_mut(n).unwrap().does { c.rods.remove(1); c.stops.push(stop("500", "0", "0")); c.rods.push(Strut { id: 9, a: 2, b: 5 }); }
    let f = p.add(Does::Frame(Frame { of: vec![n], kind: "tube".into(), size: "30 × 2".into(), ..Default::default() }));
    let b = built(&e, &p);
    apart(&b);
    // the upright one: its lowest points hang beside the middle of the other, its highest lie on top of it
    let c = cut(&b, bar(n, 9));
    assert!(c.ends.iter().any(|s| s.coped), "{c:?}");
    common::said(&e, &p, &b);
    if let Does::Frame(q) = &mut p.step_mut(f).unwrap().does { q.cope = false; }
    let b = built(&e, &p);
    apart(&b);
    assert!(cut(&b, bar(n, 9)).ends.iter().all(|s| !s.coped));
}

#[test]
fn a_line_with_round_corners_is_one_bent_bar() {
    let e = Engine::default();
    let mut p = Part::new("Handle");
    let c = Curve { how: Bow::Through, straight: true, r: 60.0.into(), stops: vec![stop("0", "0", "0"), stop("0", "0", "200"), stop("400", "0", "200"), stop("400", "0", "0")], ..Default::default() };
    let n = p.add(Does::Curve(c));
    p.add(Does::Frame(Frame { of: vec![n], kind: "tube".into(), size: "30 × 2".into(), ..Default::default() }));
    let b = built(&e, &p);
    assert_eq!(b.bodies.len(), 1);
    let c = b.bars.values().next().unwrap().cut();
    // 140 + a quarter + 280 + a quarter + 140
    assert!(c.bent);
    near(c.len, 560.0 + 60.0 * PI);
    near(Occt.mass(&b.bodies[0].body).unwrap().volume, PI * (15.0 * 15.0 - 13.0 * 13.0) * (560.0 + 60.0 * PI));
    assert_eq!(b.bodies[0].faces.iter().filter(|f| matches!(f.side, Side::Start(_) | Side::End(_))).count(), 2);
}

#[test]
fn corners_and_bars_can_be_unlike_the_others() {
    let e = Engine::default();
    let mut p = Part::new("Table");
    let n = p.add(table("750"));
    let q = Frame { of: vec![n], joints: vec![Joint { bar: bar(n, 1), last: false, how: Meet::Butt, first: bar(n, 1) }], unlike: vec![Unlike { bar: bar(n, 5), size: "50 × 50 × 3".into(), turn: 0.0.into() }], gap: 2.0.into(), ..Default::default() };
    p.add(Does::Frame(q));
    let b = built(&e, &p);
    apart(&b);
    // the first rail runs through in this corner: as far as the outer side of the leg, which is 25 away
    near(cut(&b, bar(n, 1)).ends.iter().map(|s| s.angle).fold(0.0, f64::max), 45.0);
    assert!(cut(&b, bar(n, 1)).ends.iter().any(|s| s.angle == 0.0));
}

#[test]
fn caps_and_gussets() {
    let e = Engine::default();
    let mut p = Part::new("Table");
    let n = p.add(table("750"));
    p.add(Does::Frame(Frame { of: vec![n], ..Default::default() }));
    let b = built(&e, &p);
    let leg = |b: &Built, i: u32| b.bodies.iter().find(|s| s.id.piece == bar(n, i)).unwrap().clone();
    let low = |b: &Built, i: u32| *leg(b, i).faces.iter().filter(|f| matches!(f.side, Side::Start(_) | Side::End(_))).min_by(|a, b| a.near[2].total_cmp(&b.near[2])).unwrap();
    let feet: Vec<_> = (5..=8).map(|i| low(&b, i)).collect();
    let c = p.add(Does::Cap(Cap { ends: feet, ..Default::default() }));
    let b = built(&e, &p);
    assert_eq!(b.bodies.len(), 12);
    apart(&b);
    near(cut(&b, bar(n, 5)).len, 727.0);
    near(volume(&b, 0), (1600.0 - T * 36.0) * 3.0);
    common::said(&e, &p, &b);
    if let Does::Cap(q) = &mut p.step_mut(c).unwrap().does { q.seat = Seat::In; q.back = 2.0.into(); }
    let b = built(&e, &p);
    near(cut(&b, bar(n, 5)).len, 730.0);
    near(volume(&b, 0), (1156.0 - T * 9.0) * 3.0);
    apart(&b);
    // a plate between a leg and a rail
    let (leg, rail) = (leg(&b, 5), leg(&b, 1));
    let a = *leg.faces.iter().filter(|f| matches!(f.side, Side::Wall(_))).max_by(|a, b| a.near[0].total_cmp(&b.near[0])).unwrap();
    let r = *rail.faces.iter().filter(|f| matches!(f.side, Side::Wall(_))).min_by(|a, b| a.near[2].total_cmp(&b.near[2])).unwrap();
    p.add(Does::Gusset(Gusset { at: vec![(a, r)], ..Default::default() }));
    let b = built(&e, &p);
    apart(&b);
    let g = b.bodies.last().unwrap();
    // 80 × 80 with points of 10: a triangle to 80 + 80 / 7 less the points and the corner
    let area = [[10.0, 0.0], [80.0, 0.0], [80.0, 10.0], [10.0, 80.0], [0.0, 80.0], [0.0, 10.0]];
    let area: f64 = (0..6).map(|i| { let (a, b): ([f64; 2], [f64; 2]) = (area[i], area[(i + 1) % 6]); (a[0] * b[1] - a[1] * b[0]) / 2.0 }).sum();
    near(Occt.mass(&g.body).unwrap().volume, area * 5.0);
    let m = Occt.bounds(&g.body).unwrap();
    near(m.min.x, 20.0); near(m.max.z, 730.0); near(m.max.y, 2.5);
    common::said(&e, &p, &b);
}

/// Numbers that look like chance and are always the same.
struct Dice(u64);
impl Dice { fn roll(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }

/// Frames nobody would draw: any points, any lines between them, any profile. Nothing may fail or overlap, and what the cut list says has to be
/// what the solid bars measure.
#[test]
fn frames_drawn_by_chance_fit_together() {
    use rayon::prelude::*;
    let many = std::env::var("MANY").ok().and_then(|s| s.parse().ok()).unwrap_or(48u64);
    let from = std::env::var("FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(0u64);
    // and two that were wrong once: halves that reached into each other over a slanted bar, and a round bar that the kernel left uncut
    let more: Vec<u64> = if many == 48 { vec![270, 1058, 1519, 1784, 1993, 2201, 2366, 2454, 2882, 2957, 2981, 6143, 6575] } else { vec![] };
    let doubts = std::sync::atomic::AtomicUsize::new(0);
    let bad: Vec<String> = (from..from + many).chain(more).collect::<Vec<_>>().into_par_iter().filter_map(|seed| {
        let mut d = Dice(0x9e37_79b9_7f4a_7c15 ^ (seed + 1).wrapping_mul(0x1234_5678_9abc_def1));
        for _ in 0..5 { d.roll(9); }
        // places on a coarse grid, so that there are right angles, rows and crossings as well as slanted lines
        let n = 4 + d.roll(4) as usize;
        let mut at: Vec<[f64; 3]> = vec![];
        while at.len() < n { let p = [400.0 * d.roll(3) as f64, 400.0 * d.roll(3) as f64, 300.0 * d.roll(3) as f64]; if !at.contains(&p) { at.push(p); } }
        let mut c = Curve { how: Bow::Net, stops: at.iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: p[2].into(), ..Default::default() }).collect(), ..Default::default() };
        for i in 1..n { c.rod(i, d.roll(i as u64) as usize); }
        for _ in 0..d.roll(3) { let (a, b) = (d.roll(n as u64) as usize, d.roll(n as u64) as usize); c.rod(a, b); }
        let kinds = [("box", "40 × 40 × 3"), ("box", "40 × 20 × 2"), ("tube", "30 × 2"), ("angle", "40 × 4"), ("flat", "30 × 5"), ("ipe", "IPE 80"), ("round", "20")];
        let (kind, size) = kinds[d.roll(7) as usize];
        let mut p = Part::new("Chance");
        let k = p.add(Does::Curve(c.clone()));
        let q = Frame { of: vec![k], kind: kind.into(), size: size.into(), meet: if d.roll(2) == 0 { Meet::Mitre } else { Meet::Butt }, spot: [4, 4, 0, 1][d.roll(4) as usize], turn: [0.0, 0.0, 90.0, 30.0][d.roll(4) as usize].into(), gap: [0.0, 2.0][d.roll(2) as usize].into(), ..Default::default() };
        let say = format!("{seed}: {kind} {size} {:?} spot {} turn {} gap {}", q.meet, q.spot, q.turn.0, q.gap.0);
        p.add(Does::Frame(q));
        if many == 1 { eprintln!("{say}\n{at:?}\n{:?}", c.rods); }
        let b = Engine::default().build(&p, &Order::default()).unwrap();
        if many == 1 { for (n, b) in &b.bars { eprintln!("{} {} {:?} x {:?} y {:?}\n   {:?}", n.piece, b.len, b.frame.origin(), b.frame.x(), b.frame.y(), b.ends); } }
        let s = &b.steps[1];
        // a bar with no room between its corners is told and not made
        if let Is::Fails(f) = &s.is && f.why.contains("too short for its corners") && f.at.is_some() { return None; }
        if s.is != Is::Fine { return Some(format!("{say}: {:?}", s.is)); }
        let told = b.bars.values().any(|b| b.doubt);
        if told { doubts.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if many > 48 && s.remarks.iter().any(|r| r.why.contains("cross each other")) { eprintln!("not certain, {say}: {:?}", s.remarks.iter().map(|r| &r.why).collect::<Vec<_>>()); } if s.remarks.is_empty() { return Some(format!("{say}: not certain, and nothing says so")); } }
        let all: Vec<_> = b.bodies.iter().collect();
        for q in &all {
            if let Some(w) = Occt.check(&q.body).unwrap().first() { return Some(format!("{say}: {:?} {w}", q.id)); }
            let bar = &b.bars[&q.id];
            if bar.doubt { continue; }
            let c = bar.cut();
            // how much is left of it, added up over its profile
            let v = Occt.mass(&q.body).unwrap().volume;
            let want = bar.filled();
            // a scrap of an open profile that two cuts, or those of both ends, take off is no longer part of the bar
            let scrap = (kind == "angle" || kind == "ipe") && (c.least < 1e-3 || c.ends.iter().any(|e| e.twice)) && v < want && v > 0.97 * want;
            if (v - want).abs() > 0.001 * want + 20.0 && !scrap { return Some(format!("{say}: {:?} holds {v:.0} mm³ and not {want:.0}", q.id)); }
            // along the bar, from its first place to its last
            let z = bar.frame.z();
            let f = kern_math::Frame::from_z(bar.frame.origin(), z).unwrap();
            let t = kern_math::Transform::from_frame(&f).inverse();
            let m = Occt.bounds(&Occt.transform(&kern_script::kernel::Ctx::new(1, Default::default()), &q.body, &t, &kern_occt::show::features(&q.body).into_iter().map(|f| (f, f)).collect::<Vec<_>>()).unwrap()).unwrap();
            if (m.max.z - m.min.z - c.whole).abs() > 0.025 { return Some(format!("{say}: {:?} is {} long and not {c:?}", q.id, m.max.z - m.min.z)); }
        }
        let cx = kern_script::kernel::Ctx::new(1, Default::default());
        for i in 0..all.len() { for j in i + 1..all.len() {
            if b.bars[&all[i].id].doubt && b.bars[&all[j].id].doubt { continue; }
            let v: f64 = match Occt.boolean(&cx, kern_script::kernel::BoolOp::Intersection, &[&all[i].body], &[&all[j].body]) { Ok(l) => l.iter().map(|b| Occt.mass(b).unwrap().volume).sum(), // the kernel cannot always tell for two that are cut to each other's round shape
                Err(_) if kind == "tube" || kind == "round" => 0.0, Err(e) => return Some(format!("{say}: {e:?}")) };
            // two bars that only pass each other in the air are not the frame's fault, those that meet are
            let near = s.did.corners.iter().any(|c| { let has = |k: u32| c.bars.contains(&k) || c.past.contains(&k); has(all[i].id.piece) && has(all[j].id.piece) });
            if near && v > 1.0 { return Some(format!("{say}: {:?} and {:?} share {v:.1} mm³", all[i].id.piece, all[j].id.piece)); }
        } }
        None
    }).collect();
    let doubts = doubts.into_inner();
    eprintln!("{doubts} of {many} frames say that a length is not certain");
    assert!(bad.is_empty(), "{} of {many}:\n{}", bad.len(), bad.join("\n"));
    assert!(doubts * 10 <= many as usize + 10, "{doubts} of {many} are not certain");
}

#[test]
fn the_cut_list_of_a_table_is_right_by_hand() {
    use app_engine::cuts::list;
    let e = Engine::default();
    let mut p = Part::new("Table");
    p.params.push(app_doc::Param { id: "high".into(), v: 750.0.into(), ..Default::default() });
    let n = p.add(table("high"));
    let f = p.add(Does::Frame(Frame { of: vec![n], ..Default::default() }));
    let l = list(&p, &built(&e, &p));
    let told = |l: &app_engine::cuts::List| l.rows.iter().map(|r| format!("{} × {} | {} | {} | {}", r.count(), r.name, app_engine::cuts::mm(r.cut.len), r.ends().english(), r.note().english())).collect::<Vec<_>>();
    assert_eq!(told(&l), ["2 × Square tube 40 × 40 × 3 | 1240 | 45° and 45° | both slants to the same side", "2 × Square tube 40 × 40 × 3 | 840 | 45° and 45° | both slants to the same side", "4 × Square tube 40 × 40 × 3 | 730 | square | "]);
    // steel, 7.85 g/cm³: 4 m of rails in the middle of the tube and four legs
    near(l.grams(), TUBE * (4000.0 + 4.0 * 730.0) * 7.85 / 1000.0);
    // 2 × 1240 + 2 × 840 + 4 × 730 = 7080, so two bars of 6 m
    let b = l.buy(6000.0, 3.0);
    assert_eq!((b.len(), b[0].bars.len()), (1, 2));
    near(b[0].bars.iter().map(|b| b.rest).sum::<f64>(), 12000.0 - 7080.0 - 8.0 * 3.0);
    assert!(l.csv(6000.0, 3.0).contains("3,4,Square tube 40 × 40 × 3,"), "{}", l.csv(6000.0, 3.0));
    // nothing fits into bars of 800 but the legs
    assert_eq!(l.buy(800.0, 3.0)[0].long, [0, 1]);
    p.set_text(&At::Param("high".into()), "900").unwrap();
    let b = built(&e, &p);
    assert_eq!(told(&list(&p, &b))[1], "4 × Square tube 40 × 40 × 3 | 880 | square | ");
    // a copy counts as well, also a mirrored one, and so does what is joined
    let all: Vec<app_doc::names::Body> = b.bodies.iter().map(|b| b.id).collect();
    let mut q = p.clone();
    q.add(Does::Mirror(app_doc::steps::Mirror { about: app_doc::steps::On::Face(b.bodies[4].faces.iter().find(|f| matches!(f.side, Side::Start(_))).unwrap().clone()), what: vec![], bodies: all.clone(), join: false }));
    let c = e.build(&q, &Order::default()).unwrap();
    assert_eq!(c.bodies.len(), 16);
    assert_eq!(list(&q, &c).rows.iter().map(|r| r.count()).collect::<Vec<_>>(), [4, 8, 4], "{:?}", list(&q, &c));
    let mut q = p.clone();
    q.add(Does::Combine(app_doc::steps::Combine { to: vec![all[0]], with: all[1..].to_vec(), result: app_doc::steps::Blend::Join, keep: false }));
    let c = e.build(&q, &Order::default()).unwrap();
    assert_eq!(c.bodies.len(), 1, "{:?}", c.steps.iter().map(|s| s.is.clone()).collect::<Vec<_>>());
    let l = list(&q, &c);
    assert_eq!(told(&l), told(&list(&p, &b)));
    near(l.grams(), TUBE * (4000.0 + 4.0 * 880.0) * 7.85 / 1000.0);
    // the same frame with legs that run through
    if let Does::Frame(q) = &mut p.step_mut(f).unwrap().does { q.meet = Meet::Butt; }
    assert_eq!(told(&list(&p, &built(&e, &p))), ["2 × Square tube 40 × 40 × 3 | 1160 | square | ", "4 × Square tube 40 × 40 × 3 | 920 | square | ", "2 × Square tube 40 × 40 × 3 | 760 | square | "]);
}
