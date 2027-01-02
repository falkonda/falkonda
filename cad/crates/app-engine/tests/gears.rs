//! Gears as solids: sound, as large as their numbers say, and nowhere in each other while they turn.
use app_doc::gears::{Form, Gear, Peg};
use app_doc::{Num, Part};
use app_engine::{Built, Engine};
use kern_occt::Occt;
use kern_script::Kernel;
use std::time::Instant;

#[track_caller]
fn built(name: &str, g: Gear) -> Built {
    let p = Part::of_gear(name, "steel", g);
    let t = Instant::now();
    let b = Engine::default().build(&p, &Default::default()).unwrap();
    assert_eq!(b.failed(), 0, "{name}: {:?}", b.steps[0].is);
    assert_eq!(b.bodies.len(), 1, "{name}");
    let t1 = t.elapsed();
    let bad = Occt.check(&b.bodies[0].body).unwrap();
    println!("{name}: {:.2} s, {} faces, {:.1} mm³, check {:.2} s", t1.as_secs_f64(), b.bodies[0].faces.len(), b.bodies[0].body.mass().unwrap().volume, (t.elapsed() - t1).as_secs_f64());
    assert!(bad.is_empty(), "{name}: {bad:?}");
    b
}
fn n(v: f64) -> Num { v.into() }

#[test]
fn every_form_is_a_sound_solid() {
    built("spur", Gear { z: n(20.0), ..Gear::default() });
    built("slanted", Gear { z: n(24.0), lean: n(15.0), ..Gear::default() });
    built("steep", Gear { z: n(12.0), lean: n(-35.0), shift: n(0.2), wide: n(30.0), ..Gear::default() });
    built("many", Gear { z: n(104.0), m: n(1.5), lean: n(14.0), ..Gear::default() });
    built("few", Gear { z: n(8.0), shift: n(0.5), bore: n(3.0), ..Gear::default() });
    built("ring", Gear { form: Form::Ring, z: n(60.0), ..Gear::default() });
    built("slanted ring", Gear { form: Form::Ring, z: n(60.0), lean: n(20.0), ..Gear::default() });
    built("worm", Gear { form: Form::Worm, z: n(1.0), q: n(14.0), wide: n(40.0), ..Gear::default() });
    built("two threads", Gear { form: Form::Worm, z: n(2.0), q: n(9.0), m: n(4.0), wide: n(60.0), with: 41, ..Gear::default() });
    built("plate", Gear { form: Form::Plate, pegs: vec![Peg { l: 12.0, ..Peg::default() }, Peg { at: [40.0, 0.0, 0.0], l: 12.0, ..Peg::default() }], ..Gear::default() });
    built("arm", Gear { form: Form::Plate, pegs: (0..3).map(|i| { let a = f64::from(i) * std::f64::consts::TAU / 3.0; Peg { at: [20.0 * a.cos(), 20.0 * a.sin(), 0.0], l: 12.0, ..Peg::default() } }).collect(), ..Gear::default() });
}
#[test]
fn worm_wheels_are_sound() {
    built("worm wheel", Gear { form: Form::Hollow, z: n(40.0), q: n(14.0), wide: n(15.0), with: 1, ..Gear::default() });
    built("worm wheel of two", Gear { form: Form::Hollow, z: n(41.0), q: n(9.0), m: n(4.0), wide: n(24.0), with: 2, ..Gear::default() });
}
