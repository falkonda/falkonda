//! The sample part is the measure for every change of the kernel: its numbers must not move.
use app_doc::{Part, Project, What};
use app_engine::{Engine, Is, Order};

mod common;

#[test]
fn the_sample_keeps_its_shape() {
    let all = Project::read(include_str!("../../app-doc/assets/upper-link.cad")).unwrap();
    let What::Part(p) = &all.items[0].what else { panic!("a part") };
    let eng = Engine::default();
    let build = |p: &Part| {
        let b = eng.build(p, &Order::default()).unwrap();
        for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{}", s.name); assert!(d.remarks.is_empty(), "{}: {:?}", s.name, d.remarks); }
        assert_eq!(b.bodies.len(), 1);
        let s = common::said(&eng, p, &b);
        if std::env::var_os("SCRIPTS").is_some() { println!("{}", s.text()); }
        (b.bodies[0].body.mass().unwrap().volume, b.bodies[0].faces.len())
    };
    let (v, n) = build(p);
    assert!((v - 139_226.8).abs() < 0.1, "{v} mm³");
    assert_eq!(n, 99);
    for (name, should) in [("Short", 131_432.1), ("Long", 145_643.3)] {
        let mut q = p.clone();
        q.set_variant(p.variants.iter().position(|v| v.name == name).expect(name));
        let (v, _) = build(&q);
        assert!((v - should).abs() < 0.1, "{name}: {v} mm³");
    }
}
