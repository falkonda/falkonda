//! Shapes for when a part is small in the picture: fewer triangles, the same faces and edges, and nearly the same place.
use app_doc::Part;
use app_doc::norms::Norm;
use app_doc::steps::*;
use app_engine::{Engine, Order, Seen, fine_for, simpler};

fn seen(does: Does) -> (kern_occt::Body, Seen) {
    let mut p = Part::new("t");
    p.add(does);
    let b = Engine::default().build(&p, &Order::default()).unwrap().bodies[0].body.clone();
    let s = Seen::new(&b, fine_for(30.0)).unwrap();
    (b, s)
}

#[test]
fn a_small_part_gets_fewer_triangles_and_keeps_its_faces() {
    for (what, does) in [("pot", Does::Simple(Simple { shape: Outline::Circle, d: 30.0.into(), h: 20.0.into(), ..Default::default() })), ("screw", Does::Norm(Norm { size: "M5".into(), len: 20.0.into(), ..Default::default() }))] {
        let (b, s) = seen(does);
        simpler(&b, &s.mesh);
        let l: Vec<_> = s.mesh.far.iter().map(|f| f.get().unwrap()).collect();
        let (mut before, size) = (s.mesh.tri.len(), s.mesh.bounds.size().norm());
        for m in l {
            assert!(!m.tri.is_empty() && m.tri.len() < before, "{what}: {} of {before}", m.tri.len());
            before = m.tri.len();
            assert_eq!((m.faces, m.edges.len()), (s.mesh.faces, s.mesh.edges.len()), "{what}");
            // no corner is further off than a point of the picture, where the part is as small as these are for
            let off = (m.bounds.min - s.mesh.bounds.min).norm().max((m.bounds.max - s.mesh.bounds.max).norm());
            assert!(off < size / 16.0, "{what}: {off} of {size}");
        }
        assert!(s.mesh.tri.len() > before * 3, "{what}: {} and {before}", s.mesh.tri.len());
    }
}

#[test]
fn what_cannot_get_simpler_stays() {
    let (b, s) = seen(Does::Simple(Simple { w: 8.0.into(), l: 8.0.into(), h: 20.0.into(), ..Default::default() }));
    simpler(&b, &s.mesh);
    assert!(s.mesh.far.iter().all(|f| f.get().is_some_and(|m| m.tri.is_empty())));
}
