//! How long the sample part takes to build, step by step, and after a change of one number.
use app_doc::{At, Key, Project, What};
use app_engine::{Engine, Order, fine_for};
use std::time::Instant;

fn main() {
    let all = Project::read(include_str!("../../app-doc/assets/upper-link.cad")).unwrap();
    let What::Part(p) = &all.items[0].what else { return };
    let eng = Engine::default();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let b = eng.build(p, &Order::default()).unwrap();
    println!("first time {:.0} ms", b.ms);
    for (s, d) in p.steps.iter().zip(&b.steps) { println!("  {:26} {:7.1} ms", s.name, d.ms); }
    let t = Instant::now();
    let s = eng.seen(&b.bodies[0], fine_for(200.0)).unwrap();
    println!("triangles {:.1} ms, {} of them, {} corners", ms(t), s.mesh.tri.len(), s.mesh.v.len());
    let t = Instant::now();
    eng.build(p, &Order::default()).unwrap();
    println!("nothing changed {:.2} ms", ms(t));
    let find = |n: &str| p.steps.iter().find(|s| s.name == n).unwrap().id;
    for (what, at, v) in [("reach", At::Param("reach".into()), 151.0), ("thickness", At::Param("thick".into()), 21.0), ("pocket depth", At::Step(find("Pockets"), Key::new("h")), 15.0), ("bolt circle", At::Step(find("Bolt circle"), Key("circle", 0)), 55.0), ("outer round", At::Step(find("Fillet outer edges"), Key::new("r")), 2.5), ("chamfer", At::Step(find("Chamfer bores"), Key::new("r")), 0.7)] {
        let mut q = p.clone();
        if let Err(e) = q.set_value(&at, v) { println!("{what}: {}", e.english()); continue; }
        let full = eng.build(&q, &Order::default()).unwrap();
        let t = Instant::now();
        let seen = eng.seen(&full.bodies[0], fine_for(200.0)).map(|s| s.mesh.tri.len());
        let mesh = ms(t);
        q.set_value(&at, v + 0.05).unwrap();
        let quick = eng.build(&q, &Order { quick: true, ..Default::default() }).unwrap();
        let t = Instant::now();
        let _ = eng.seen(&quick.bodies[0], fine_for(200.0));
        println!("{what:14} {:6.0} ms + {mesh:5.0} ms triangles ({} failed, {seen:?}); without rounds {:6.0} ms + {:5.0} ms", full.ms, full.failed(), quick.ms, ms(t));
        for (s, d) in p.steps.iter().zip(&full.steps).filter(|x| x.1.ms > 15.0) { println!("      {:26} {:7.1} ms", s.name, d.ms); }
    }
}
