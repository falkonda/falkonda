//! The files from SolidWorks in `tests/data/sldprt`, held against the STEP files that SolidWorks itself wrote of the same parts.
use app_doc::Does;
use app_engine::{Engine, Is, Order};
use app_exchange::{How, Kind, change, names, open, save, solid::Measure};
use kern_occt::{Body, Occt};
use kern_script::{Kernel, kernel::Ctx};
use std::collections::BTreeMap;

const ALL: [&str; 10] = ["plane_front_blind", "plane_front_flip", "plane_right_blind", "plane_top_blind", "extrude_start_offset_flip", "sketch_concentric_ring", "sketch_ellipse", "revolve_90_flipped", "cut_two_dir_unequal", "extrude_up_to_vertex_low"];
fn file(n: &str, end: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/sldprt/{n}.{end}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{n}: {e}")) }
fn built(p: &app_doc::Part) -> Vec<Body> {
    let b = Engine::default().build(p, &Order::default()).expect("nothing stops it");
    for (d, s) in b.steps.iter().zip(&p.steps) { assert!(matches!(d.is, Is::Fine | Is::Off), "{}: {:?}", s.name, d.is); }
    b.bodies.iter().map(|b| b.body.clone()).collect()
}
/// The same solids in the same place, in any order.
#[track_caller]
fn same(n: &str, a: &[Body], b: &[Body]) {
    let of = |l: &[Body]| -> Vec<Measure> { l.iter().map(|b| Measure::of(b).unwrap()).collect() };
    let (a, b) = (of(a), of(b));
    assert_eq!(a.len(), b.len(), "{n}");
    assert!(a.iter().all(|a| b.iter().any(|b| a.same(b))), "{n}: {a:?}\n{b:?}");
}

#[test]
fn they_are_what_solidworks_exported() {
    for n in ALL {
        let o = open(&file(n, "SLDPRT"), n).unwrap_or_else(|e| panic!("{n}: {e}"));
        assert_eq!(o.kind, Kind::SolidWorks);
        assert!(o.report.exact, "{n}: {}", o.report);
        let step = Occt.read(&Ctx::new(1, Default::default()), &file(n, "STEP")).unwrap();
        assert!(!step.is_empty(), "{n}");
        same(n, &built(&o.part), &step);
    }
}

#[test]
fn their_steps_can_be_edited() {
    for n in ALL.iter().filter(|n| **n != "sketch_ellipse") {
        let o = open(&file(n, "SLDPRT"), n).unwrap();
        assert!(!o.part.steps.iter().any(|s| matches!(s.does, Does::File(_)) && !s.off), "{n}: {}", o.report);
        assert!(o.part.steps.iter().any(|s| matches!(s.does, Does::Extrude(_) | Does::Revolve(_)) && !s.off), "{n}");
    }
}

#[test]
fn nothing_changed_is_the_same_file() { for n in ALL { let f = file(n, "SLDPRT"); assert!(change(&f, &BTreeMap::new()).unwrap() == f, "{n}"); } }

#[test]
fn a_size_is_changed_in_place() {
    let f = file("plane_front_blind", "SLDPRT");
    let all = names(&f).unwrap();
    assert_eq!(all, ["D1@Boss-Extrude1", "D2", "D1@Sketch1"]);
    // `change` reads the file again itself and refuses if the number is not in it.
    for name in &all[..2] {
        let out = change(&f, &BTreeMap::from([(name.clone(), "12.5".to_string())])).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(out != f, "{name}");
        assert_eq!(names(&out).unwrap(), all);
    }
    // The solid in the file is as SolidWorks left it. Opened here again, it wins over the new depth, and the report says so.
    let out = change(&f, &BTreeMap::from([(all[0].clone(), "12.5".to_string())])).unwrap();
    let o = open(&out, "changed").unwrap();
    assert!(o.report.steps.iter().any(|l| l.name == "Boss-Extrude1" && matches!(l.how, How::Solid(_))), "{}", o.report);
    same("changed", &built(&o.part), &built(&open(&f, "before").unwrap().part));
    // SolidWorks measured this one a second time, and only one of the two places can be written. Then there is no file at all.
    let e = change(&f, &BTreeMap::from([(all[2].clone(), "12.5".to_string())])).unwrap_err().to_string();
    assert!(e.contains("could not be changed"), "{e}");
    // D1 is there twice, so by itself it says too little.
    let e = change(&f, &BTreeMap::from([("D1".to_string(), "12.5".to_string())])).unwrap_err().to_string();
    assert!(e.contains("D1@"), "{e}");
}

#[test]
fn broken_files_never_crash() {
    let f = file("plane_front_blind", "SLDPRT");
    for cut in [0, 6, 40, f.len() / 3, f.len() / 2, f.len() - 30] { let _ = open(&f[..cut], "x"); }
    for at in (0..f.len()).step_by(f.len() / 40) { let mut g = f.clone(); g[at] ^= 0x5a; let _ = open(&g, "x"); }
}

#[test]
fn both_formats_can_be_turned_into_each_other() {
    for n in ["plane_front_blind", "plane_right_blind", "sketch_concentric_ring", "revolve_90_flipped", "cut_two_dir_unequal"] {
        let part = open(&file(n, "SLDPRT"), n).unwrap().part;
        for kind in [Kind::Fusion, Kind::SolidWorks] {
            let w = save(&part, kind).unwrap_or_else(|e| panic!("{n} as {kind:?}: {e}"));
            assert_eq!(Kind::of(&w.bytes), Some(kind));
            same(n, &built(&part), &built(&open(&w.bytes, n).unwrap_or_else(|e| panic!("{n} as {kind:?}: {e}")).part));
        }
    }
}
