//! Sets of gears put together and turned a whole round: the teeth come close to each other everywhere and stand in each other nowhere.
use app_cog::plan::{Set, propose};
use app_doc::app_joint::{CompId, JointId};
use kern_math::Transform;
use app_doc::assembly::Assembly;
use app_doc::sets::{GearSet, Style};
use app_doc::Part;
use app_engine::Engine;
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{Cancel, Ctx};
use rayon::prelude::*;
use std::time::Instant;

fn laid(g: GearSet) -> (Assembly, GearSet, Vec<Body>) {
    let plan = g.plan().unwrap();
    let mut solids: Vec<(app_doc::gears::Gear, Body)> = vec![];
    let mut ids = vec![];
    for m in &plan.parts {
        let i = solids.iter().position(|s| s.0 == m.gear).unwrap_or_else(|| {
            let b = Engine::default().build(&Part::of_gear(m.name, "steel", m.gear.clone()), &Default::default()).unwrap();
            assert_eq!(b.failed(), 0, "{}: {:?} {:?}", m.name, b.steps[0].is, m.gear);
            solids.push((m.gear.clone(), b.bodies[0].body.clone()));
            solids.len() - 1
        });
        ids.push(i as u32);
    }
    let mut a = Assembly::new("Set");
    let id = a.lay_gears(None, g, &plan, &ids).unwrap();
    let g = a.gears[&id].clone();
    let bodies = ids.iter().map(|i| solids[*i as usize].1.clone()).collect();
    (a, g, bodies)
}
/// Turns the one that drives once around, and measures how near every two that touch come. In mm.
fn turned(name: &str, g: GearSet, steps: usize) {
    let t = Instant::now();
    let (mut a, g, bodies) = laid(g);
    let built = t.elapsed();
    assert_eq!(a.mech.state().free, 1, "{name}: one turns, all turn");
    let first = JointId::new(g.joints[0]);
    let around = match g.style { Style::Planets => 360.0 * g.set().ratio(), _ => 360.0 };
    let pairs: Vec<(usize, usize)> = match g.style {
        Style::Pair | Style::Worm => vec![(1, 2), (0, 1), (0, 2)],
        // what one planet does, all do. Two planets beside each other, and the carrier under ring and sun
        Style::Planets => vec![(1, 3), (0, 3), (1, 4), (3, 4), (0, 2), (2, 3)],
    };
    let mut jobs = vec![];
    for i in 0..steps {
        let to = around * (i as f64 + 0.37) / steps as f64 * if i % 2 == 0 { 1.0 } else { -1.0 };
        let s = a.mech.drive(first, to).unwrap();
        assert!(s.ok, "{name}: at {to}");
        let places: Vec<Transform> = g.comps.iter().map(|c| a.mech.world(CompId::new(*c)).transform()).collect();
        for p in &pairs { jobs.push((to, *p, places[p.0], places[p.1])); }
    }
    let cx = || Ctx::new(1, Cancel::new());
    let near: Vec<(f64, (usize, usize), f64)> = jobs.par_iter().map(|(to, p, x, y)| {
        let moved = |b: &Body, t: &Transform| { let mut l: Vec<u32> = b.face_tags.iter().chain(&b.edge_tags).flatten().copied().collect(); l.sort_unstable(); l.dedup(); Occt.transform(&cx(), b, t, &l.iter().map(|f| (*f, *f)).collect::<Vec<_>>()).unwrap() };
        let (u, v) = (moved(&bodies[p.0], x), moved(&bodies[p.1], y));
        (*to, *p, Occt.distance(&cx(), &u, &v).unwrap())
    }).collect();
    println!("{name}: built {:.1} s, looked {:.1} s, play {}", built.as_secs_f64(), (t.elapsed() - built).as_secs_f64(), g.play);
    for p in &pairs {
        let l: Vec<f64> = near.iter().filter(|n| n.1 == *p).map(|n| n.2).collect();
        println!("   {p:?} {}", l.iter().map(|d| format!("{d:.4}")).collect::<Vec<_>>().join(" "));
    }
    let meet = |p: (usize, usize)| match g.style { Style::Planets => matches!(p, (1, 3 | 4) | (0, 3 | 4)), _ => p == (1, 2) };
    for (to, p, d) in &near {
        // half of the play on each side, square to the flank, and not much more
        if meet(*p) { assert!(*d > 0.2 * g.play && *d < 0.75 * g.play, "{name}: {p:?} at {to}: {d}"); } else { assert!(*d > 0.02, "{name}: {p:?} at {to}: {d}"); }
    }
}
fn set(style: Style, torque: f64, ratio: f64, lean: f64, of: [&str; 2]) -> GearSet {
    let mut g = GearSet { style, torque, ratio, lean, of: of.map(String::from), ..GearSet::default() };
    g.usual();
    let (s, _): (Set, _) = propose(&g.ask().unwrap()).unwrap();
    g.take(&s);
    g
}
#[test]
fn pairs() {
    turned("straight", set(Style::Pair, 2.0, 2.0, 0.0, ["C45", "C45"]), 6);
    turned("leaning", set(Style::Pair, 5.0, 3.0, 20.0, ["16MnCr5", "16MnCr5"]), 6);
    turned("faster", set(Style::Pair, 1.0, 0.5, -15.0, ["PETG", "PETG"]), 6);
}
#[test]
fn planetary() {
    turned("straight", set(Style::Planets, 2.0, 4.0, 0.0, ["16MnCr5", "42CrMo4"]), 4);
    turned("leaning", set(Style::Planets, 5.0, 5.0, 15.0, ["16MnCr5", "42CrMo4"]), 3);
}
#[test]
fn worms() {
    turned("one thread", set(Style::Worm, 1.0, 40.0, 0.0, ["16MnCr5", "CuSn12Ni"]), 5);
    turned("more threads", set(Style::Worm, 2.0, 12.0, 0.0, ["16MnCr5", "CuSn12Ni"]), 5);
}
