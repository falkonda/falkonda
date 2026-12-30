//! Standard parts as solids.
mod common;
use app_doc::norms::{FAMILIES, Long, Make, Norm, family};
use app_doc::steps::Does;
use app_doc::{Num, Part};
use app_engine::{Built, Engine};
use kern_occt::Occt;
use kern_script::Kernel;
use rayon::prelude::*;

fn part(id: &str, size: &str, len: Option<f64>) -> Part {
    let f = family(id).unwrap();
    Part::of_norm(Norm { of: id.into(), size: size.into(), len: len.unwrap_or(f.usual_length(size)).into(), ..Norm::default() })
}
#[track_caller]
fn built(p: &Part) -> Built { let b = Engine::default().build(p, &Default::default()).unwrap(); assert_eq!(b.failed(), 0, "{}: {:?}", p.name, b.steps[0].is); b }
fn norm(p: &mut Part) -> &mut Norm { let Does::Norm(n) = &mut p.step_mut(1).unwrap().does else { panic!() }; n }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| s.body.mass().unwrap().volume).sum() }

#[test]
fn every_size_is_a_sound_solid() {
    let all: Vec<(&str, &str)> = FAMILIES.iter().flat_map(|f| f.sizes().into_iter().map(move |s| (f.id, s))).collect();
    let bad: Vec<String> = all.par_iter().filter_map(|(id, size)| {
        let mut p = part(id, size, None);
        // also the shortest one, where there is least room
        for len in [None, family(id).unwrap().lengths(size).first().copied()] {
            if let Some(l) = len { norm(&mut p).len = l.into(); }
            let b = Engine::default().build(&p, &Default::default())?;
            if b.failed() > 0 { return Some(format!("{} {:?}", p.name, b.steps[0].is)); }
            for s in &b.bodies { let w = Occt.check(&s.body).unwrap(); if !w.is_empty() { return Some(format!("{} {:?} {w:?}", p.name, s.id)); } }
            if family(id).unwrap().winds() && b.steps[0].did.threads.is_empty() { return Some(format!("{} shows no thread", p.name)); }
        }
        None
    }).collect();
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), all.len(), bad.join("\n"));
}

#[test]
fn sizes_are_those_of_the_norm() {
    let size = |id, z, len| { let b = built(&part(id, z, len)); let q = b.bodies[0].body.bounds().unwrap(); let (lo, hi) = (q.min, q.max); ([hi.x - lo.x, hi.y - lo.y], [lo.z, hi.z]) };
    let near = |a: ([f64; 2], [f64; 2]), w: [f64; 2], z: [f64; 2]| assert!((0..2).all(|i| (a.0[i] - w[i]).abs() < 0.02 && (a.1[i] - z[i]).abs() < 1e-3), "{a:?} instead of {w:?} {z:?}");
    near(size("iso4762", "M5", Some(20.0)), [8.5, 8.5], [-20.0, 5.0]);
    near(size("iso7380", "M5", Some(16.0)), [9.5, 9.5], [-16.0, 2.75]);
    near(size("iso10642", "M5", Some(16.0)), [10.0, 10.0], [-16.0, 0.0]);
    near(size("iso4017", "M8", Some(30.0)), [13.0 / 0.75f64.sqrt(), 13.0], [-30.0, 5.3]);
    near(size("iso4032", "M8", None), [13.0 / 0.75f64.sqrt(), 13.0], [0.0, 6.8]);
    near(size("din562", "M4", None), [7.0, 7.0], [0.0, 2.2]);
    near(size("ball", "608", None), [22.0, 22.0], [0.0, 7.0]);
    near(size("slots", "20 × 40", Some(300.0)), [20.0, 40.0], [0.0, 300.0]);
    near(size("ipe", "IPE 200", Some(1000.0)), [100.0, 200.0], [0.0, 1000.0]);
}

/// The weights in the catalogues, in grams. The insides of a bearing are drawn simply, so they only have to be near.
#[test]
fn parts_weigh_what_the_catalogue_says() {
    let grams = |p: &Part| built(p).bodies.iter().map(|s| app_doc::materials::material(p.material_of(s.id)).grams(s.body.mass().unwrap().volume)).sum::<f64>();
    let mut bad = vec![];
    for (id, size, len, want, off) in [
        ("ball", "608", None, 12.0, 0.2), ("ball", "6000", None, 19.0, 0.2), ("ball", "6200", None, 31.0, 0.2), ("ball", "61800", None, 5.3, 0.25),
        ("ipe", "IPE 100", Some(1000.0), 8100.0, 0.007), ("hea", "HEA 200", Some(1000.0), 42300.0, 0.007), ("angle", "40 × 4", Some(1000.0), 2420.0, 0.007),
        ("slots", "20 × 20", Some(1000.0), 500.0, 0.12), ("slots", "20 × 40", Some(1000.0), 1000.0, 0.12), ("slots", "30 × 30", Some(1000.0), 900.0, 0.15), ("slots", "40 × 40", Some(1000.0), 1730.0, 0.12),
    ] {
        let size = if size == "61800" { "6800" } else { size };
        let g = grams(&part(id, size, len));
        if (g / want - 1.0).abs() > off { bad.push(format!("{id} {size}: {g:.1} g instead of {want}")); }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn threads_are_cut_for_real() {
    let all: Vec<(&str, &str)> = FAMILIES.iter().filter(|f| f.winds()).flat_map(|f| ["M3", "M5", "M8"].into_iter().filter(|s| f.make(s).is_some()).map(move |s| (f.id, s))).collect();
    let bad: Vec<String> = all.par_iter().filter_map(|(id, size)| {
        let mut p = part(id, size, (family(id).unwrap().long() == Long::Cut).then_some(30.0));
        let smooth = volume(&built(&p));
        norm(&mut p).real = true;
        let b = Engine::default().build(&p, &Default::default())?;
        if b.failed() > 0 { return Some(format!("{} {:?}", p.name, b.steps[0].is)); }
        let w = b.steps[0].did.threads[0];
        let (cut, want) = (smooth - volume(&b), w.takes(w.face) * w.len);
        let q = family(id)?.make(size)?;
        // a little less where it runs out, and more where the bevel of a thin nut is cut too
        (!(0.7..1.25).contains(&(cut / want))).then(|| format!("{} {cut:.2} of {want:.2} {q:?}", p.name))
    }).collect();
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), all.len(), bad.join("\n"));
}

#[test]
fn an_open_bearing_shows_its_balls_and_nothing_overlaps() {
    let mut p = part("ball", "608", None);
    norm(&mut p).open = true;
    let b = built(&p);
    assert_eq!(b.bodies.len(), 2 + 7);
    let cx = kern_script::kernel::Ctx::new(1, Default::default());
    for i in 0..3 { for j in 0..i { let d = Occt.distance(&cx, &b.bodies[i].body, &b.bodies[j].body).unwrap(); assert!(d > 1e-3, "{i} {j} {d}"); } }
}

#[test]
fn it_says_what_is_wrong() {
    let mut p = part("iso4762", "M5", None);
    norm(&mut p).size = "M7".into();
    let b = Engine::default().build(&p, &Default::default()).unwrap();
    assert!(format!("{:?}", b.steps[0].is).contains("There is no cap screw in the size M7"));
    norm(&mut p).size = "M5".into();
    norm(&mut p).len = Num::from(0.4);
    let b = Engine::default().build(&p, &Default::default()).unwrap();
    assert!(format!("{:?}", b.steps[0].is).contains("at least"));
    assert!(matches!(family("iso4762").unwrap().make("M5"), Some(Make::Cap { .. })));
}

#[test]
fn it_goes_into_a_script() { for id in ["iso4762", "din985", "slots"] { let p = part(id, family(id).unwrap().usual, None); let e = Engine::default(); let b = e.build(&p, &Default::default()).unwrap(); common::said(&e, &p, &b); } }
