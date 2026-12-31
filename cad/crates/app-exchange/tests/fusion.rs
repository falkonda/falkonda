//! The files from Fusion in `tests/data/f3d`, held against what Fusion itself measured in them.
use app_engine::{Engine, Is, Order};
use app_exchange::{Kind, change, open, raw, save, solid::Measure};
use kern_occt::Occt;
use kern_script::Kernel;
use std::collections::BTreeMap;

const ALL: [&str; 8] = ["1WireRGBWController", "as_built_rigid_joint", "box_edited", "box_neg", "cylinder_primitive_prefixed_489", "extrude_offset_start_minus5", "extrude_offset_start_plus5", "extrude_sign_user_parameter"];
fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/f3d/{n}.f3d", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{n}: {e}")) }

/// Opens it, builds it afresh and gives the volume of every body.
#[track_caller]
fn volumes(n: &str) -> Vec<f64> {
    let o = open(&file(n), n).unwrap_or_else(|e| panic!("{n}: {e}"));
    assert!(o.report.exact, "{n}: {}", o.report);
    let b = Engine::default().build(&o.part, &Order::default()).expect("nothing stops it");
    for (d, s) in b.steps.iter().zip(&o.part.steps) { assert!(matches!(d.is, Is::Fine | Is::Off), "{n}, {}: {:?}", s.name, d.is); }
    for s in &b.bodies { assert!(Occt.check(&s.body).unwrap().is_empty(), "{n}"); }
    b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).collect()
}
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} instead of {b}"); }

#[test]
fn a_box_that_was_changed() { let v = volumes("box_edited"); assert_eq!(v.len(), 1); near(v[0], 36.0 * 24.0 * 12.0); }

#[test]
fn small_files_open_exactly() { for n in &ALL[1..] { assert!(!volumes(n).is_empty(), "{n}"); } }

#[test]
#[ignore = "a real part with 76 steps, some minutes without optimisation"]
fn a_real_part_opens_exactly() { assert!(!volumes(ALL[0]).is_empty()); }

/// The ways to say a step are tried on all cores at once. Which one is taken must not depend on which core is done first.
#[test]
fn many_cores_find_what_one_finds() {
    let on = |cores: usize, n: &str| {
        let f = file(n);
        let pool = rayon::ThreadPoolBuilder::new().num_threads(cores).stack_size(256 << 20).build().unwrap();
        pool.install(|| open(&f, n)).map(|o| (o.part, o.report)).unwrap_or_else(|e| panic!("{n}: {e}"))
    };
    for n in ALL[1..].iter().chain(&["coil_face_cut"]) {
        let ((p, r), (q, s)) = (on(1, n), on(8, n));
        assert_eq!(r, s, "{n}");
        assert!(p == q, "{n}: the parts differ although the reports agree");
    }
}

#[test]
fn nothing_changed_is_the_same_file() { for n in ALL { let f = file(n); assert!(change(&f, &BTreeMap::new()).unwrap() == f, "{n}"); } }

#[test]
fn a_parameter_is_changed_in_place() {
    let f = file("extrude_sign_user_parameter");
    let mut a = raw::Archive::open(f.clone()).unwrap();
    let p = a.parameters().unwrap().into_iter().next().expect("it has a parameter");
    let out = change(&f, &BTreeMap::from([(p.name.clone(), "12.5".to_string())])).unwrap();
    assert!(out != f);
    let q = raw::Archive::open(out.clone()).unwrap().parameters().unwrap().into_iter().find(|q| q.name == p.name).unwrap();
    near(q.value * 10.0, 12.5);
}

#[test]
fn broken_files_are_refused_and_never_crash() {
    assert!(open(b"", "x").is_err());
    assert!(open(b"PK\x03\x04 but nothing else", "x").is_err());
    let f = file("box_neg");
    for cut in [10, 100, f.len() / 3, f.len() / 2, f.len() - 30] { assert!(open(&f[..cut], "x").is_err(), "cut at {cut}"); }
    // Changed bytes may still give a file, but never a crash.
    for at in (0..f.len()).step_by(f.len() / 40) { let mut g = f.clone(); g[at] ^= 0x5a; let _ = open(&g, "x"); }
}

#[test]
fn opened_files_can_be_written_again() {
    for n in ["box_edited", "box_neg", "extrude_sign_user_parameter", "cylinder_primitive_prefixed_489"] {
        let part = open(&file(n), n).unwrap().part;
        let w = save(&part, Kind::Fusion).unwrap_or_else(|e| panic!("{n}: {e}"));
        let of = |p: &app_doc::Part| -> Vec<Measure> { Engine::default().build(p, &Order::default()).unwrap().bodies.iter().map(|b| Measure::of(&b.body).unwrap()).collect() };
        let (a, b) = (of(&part), of(&open(&w.bytes, n).unwrap().part));
        assert_eq!(a.len(), b.len(), "{n}");
        assert!(a.iter().all(|a| b.iter().any(|b| a.same(b))), "{n}");
    }
}

/// An extrude that starts on a leaning face has no match here, but the steps before it stay ones to edit.
#[test]
fn an_extrude_from_a_leaning_face_is_an_exact_piece() {
    use app_exchange::How;
    let o = open(&file("extrude_from_inclined_face_plus2"), "inclined").unwrap();
    let how = |n: &str| &o.report.steps.iter().find(|l| l.name == n).unwrap_or_else(|| panic!("{n} is not in {}", o.report)).how;
    assert!(o.report.exact && matches!(how("Extrude2"), How::Piece(_)), "{}", o.report);
    for n in ["WS", "Extrude1"] { assert_eq!(*how(n), How::Same, "{n}: {}", o.report); }
    assert!(o.report.short().starts_with("3 steps can be edited, 1 came over as an exact piece"), "{}", o.report.short());
}
/// A coil comes over as a helix and a wire along it. It stands in the plane through the axis there.
#[test]
fn a_coil_can_be_edited() {
    use app_doc::steps::Does;
    use app_exchange::How;
    let o = open(&file("coil_face_cut"), "coil").unwrap();
    let how = |n: &str| &o.report.steps.iter().find(|l| l.name == n).unwrap_or_else(|| panic!("{n} is not in {}", o.report)).how;
    assert!(o.report.exact, "{}", o.report);
    let last: Vec<&Does> = o.part.steps.iter().rev().take(2).map(|s| &s.does).collect();
    assert!(matches!(&last[..], [Does::Sweep(e), Does::Curve(_)] if e.axial && e.wire.is_some()), "{last:?}");
    for n in ["Sketch1", "Extrude1", "CentreMark", "CoilPrimitive1"] { assert_eq!(*how(n), How::Same, "{n}: {}", o.report); }
}
