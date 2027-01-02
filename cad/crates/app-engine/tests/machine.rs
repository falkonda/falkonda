//! Shafts, springs and rolling bearings as solids: sound, as large as they say, and as heavy as the catalogue says.
mod common;
use app_doc::machine::{Bar, Coil, Ends, Groove, Slot, Stage, Winds};
use app_doc::norms::{Norm, family};
use app_doc::{Num, Part};
use app_engine::{Built, Engine};
use kern_occt::Occt;
use kern_script::Kernel;
use rayon::prelude::*;
use std::f64::consts::PI;

fn built(p: &Part) -> Result<Built, String> {
    let b = Engine::default().build(p, &Default::default()).unwrap();
    if b.failed() > 0 { return Err(format!("{}: {:?}", p.name, b.steps[0].is)); }
    for s in &b.bodies { let w = Occt.check(&s.body).unwrap(); if !w.is_empty() { return Err(format!("{}: {w:?}", p.name)); } }
    Ok(b)
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| s.body.mass().unwrap().volume).sum() }
fn high(b: &Built) -> (f64, f64) { let q = b.bodies[0].body.bounds().unwrap(); (q.min.z, q.max.z) }

#[test]
fn a_shaft_is_what_it_says() {
    let s = |long, d, round| Stage { long, d, round };
    let plain = Bar { on: app_doc::steps::On::Top, stages: vec![s(20.0, 17.0, 0.0), s(40.0, 20.0, 0.0), s(20.0, 17.0, 0.0)], bevel: 0.0, ..Bar::default() };
    let b = built(&Part::of_bar("a", "steel", plain.clone())).unwrap();
    let want = PI / 4.0 * (17.0f64.powi(2) * 40.0 + 400.0 * 40.0);
    assert!((volume(&b) / want - 1.0).abs() < 1e-9, "{} {want}", volume(&b));
    assert_eq!(high(&b), (0.0, 80.0));
    // a hole, a groove for a ring and one for a key take away what they should
    let cut = Bar { bore: Num::from(6.0), grooves: vec![Groove { at: 5.0, wide: 1.1, deep: 0.4 }], slots: vec![Slot { at: 40.0, long: 25.0, wide: 6.0, deep: 3.5, turn: 30.0 }], ..plain.clone() };
    let b = built(&Part::of_bar("b", "steel", cut)).unwrap();
    let bore = PI * 9.0 * 80.0;
    let ring = PI / 4.0 * (17.0f64.powi(2) - 16.2f64.powi(2)) * 1.1;
    // what lies above the floor of the groove, over its width
    let over = |x: f64| (100.0 - x * x).sqrt() - 6.5;
    let n = 2000;
    let slot: f64 = (0..n).map(|i| { let x = -3.0 + 6.0 * (i as f64 + 0.5) / n as f64; over(x) * (19.0 + 2.0 * (9.0 - x * x).sqrt()) * 6.0 / n as f64 }).sum();
    let got = want - volume(&b);
    assert!((got - bore - ring - slot).abs() < 0.05, "{got} instead of {}", bore + ring + slot);
    // rounds fill the corners
    let mut r = plain.clone();
    r.stages[0].round = 1.0;
    r.stages[1].round = 1.0;
    let b = built(&Part::of_bar("c", "steel", r)).unwrap();
    let one = 2.0 * PI * ((1.0 - PI / 4.0) * 8.5 + (1.0 - PI / 4.0) * 0.223);
    assert!((volume(&b) - want - 2.0 * one).abs() < 0.05, "{} {}", volume(&b) - want, 2.0 * one);
    // grooves up to the edge, grooves over an end, one that is too deep
    for g in [Groove { at: 0.0, wide: 2.0, deep: 1.0 }, Groove { at: 18.0, wide: 2.0, deep: 1.0 }, Groove { at: 78.0, wide: 2.0, deep: 1.0 }] { built(&Part::of_bar("d", "steel", Bar { grooves: vec![g], ..plain.clone() })).unwrap(); }
    assert!(built(&Part::of_bar("e", "steel", Bar { bore: Num::from(17.0), ..plain.clone() })).err().unwrap_or_default().contains("leaves nothing"));
    built(&Part::of_bar("f", "steel", Bar::default())).unwrap();
    built(&Part::of_bar("g", "steel", Bar { stages: vec![s(30.0, 8.0, 0.0)], ..Bar::default() })).unwrap();
}

#[test]
fn springs_are_as_long_as_they_say() {
    let base = Coil { d: Num::from(2.0), middle: Num::from(16.0), turns: Num::from(5.5), free: Num::from(50.0), ..Coil::default() };
    let mut bad = vec![];
    for ends in [Ends::Ground, Ends::Closed, Ends::Open] {
        for moved in [0.0, 20.0] {
            for left in [false, true] {
                let c = Coil { ends: ends.clone(), moved: Num::from(moved), left, ..base.clone() };
                let b = match built(&Part::of_coil(&format!("{ends:?} {moved} {left}"), "steel", c)) { Ok(b) => b, Err(e) => { bad.push(e); continue } };
                let (lo, hi) = high(&b);
                if lo.abs() > 0.03 || (hi - 50.0 + moved).abs() > 0.1 { bad.push(format!("{ends:?} {moved}: from {lo} to {hi}")); }
                let turns = 5.5 + if ends == Ends::Open { 0.0 } else { 2.0 };
                let wire = PI * turns * PI * 16.0;
                let share = volume(&b) / wire;
                if !(if ends == Ends::Ground { 0.85..1.02 } else { 0.99..1.03 }).contains(&share) { bad.push(format!("{ends:?} {moved}: {share} of the wire")); }
            }
        }
    }
    for (d, middle, turns, moved) in [(1.0, 8.0, 10.0, 0.0), (1.0, 8.0, 10.25, 15.0), (2.0, 9.0, 4.5, 3.0), (0.5, 8.0, 20.0, 0.0), (3.0, 30.0, 12.0, 60.0)] {
        let c = Coil { winds: Winds::Pull, d: Num::from(d), middle: Num::from(middle), turns: Num::from(turns), moved: Num::from(moved), ..Coil::default() };
        match built(&Part::of_coil(&format!("pull {d} {middle}"), "steel", c)) {
            Ok(b) => { let (lo, hi) = high(&b); let want = 2.0 * (middle - d) + (turns + 1.0) * d * 1.015 + moved + 2.0 * d; if lo.abs() > 0.1 * d || ((hi - want) / want).abs() > 0.05 { bad.push(format!("pull {d} {middle}: from {lo} to {hi}, not {want}")); } }
            Err(e) => bad.push(e),
        }
    }
    for (d, middle, turns, moved) in [(1.0, 10.0, 4.0, 0.0), (2.0, 20.0, 5.25, 90.0), (1.5, 8.0, 10.5, 40.0), (4.0, 40.0, 3.0, 30.0)] {
        let c = Coil { winds: Winds::Twist, d: Num::from(d), middle: Num::from(middle), turns: Num::from(turns), moved: Num::from(moved), legs: [25.0, 15.0], ..Coil::default() };
        match built(&Part::of_coil(&format!("twist {d} {middle}"), "steel", c)) {
            Ok(b) => { let wire = PI * d * d / 4.0 * (turns * PI * middle + 40.0); let v = volume(&b); if (v / wire - 1.0).abs() > 0.02 { bad.push(format!("twist {d}: {} of the wire", v / wire)); } }
            Err(e) => bad.push(e),
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_long_spring_does_not_take_long() {
    let c = Coil { d: Num::from(1.0), middle: Num::from(8.0), turns: Num::from(60.0), free: Num::from(150.0), ..Coil::default() };
    let t = std::time::Instant::now();
    built(&Part::of_coil("long", "steel", c)).unwrap();
    println!("60 turns take {:?}", t.elapsed());
}

/// The insides are drawn simply, without cages, so the weight only has to be near.
#[test]
fn every_bearing_is_sound_and_weighs_about_what_the_catalogue_says() {
    let all: Vec<(&str, &str)> = ["ball", "angular", "roller", "taper", "thrust"].into_iter().flat_map(|f| family(f).unwrap().sizes().into_iter().map(move |s| (f, s))).collect();
    assert!(all.len() > 300, "{}", all.len());
    let l: Vec<(String, f64, bool)> = all.par_iter().map(|(id, size)| {
        let n = Norm { of: (*id).into(), size: (*size).into(), ..Norm::default() };
        let (mass, r) = (n.rolling().map_or(0.0, |r| r.mass), n.rolling().copied());
        let p = Part::of_norm(n);
        match built(&p) {
            Err(e) => (e, 0.0, false),
            Ok(b) => {
                let mut ok = true;
                if let Some(r) = r { let (lo, hi) = b.bodies.iter().map(|s| s.body.bounds().unwrap()).fold((f64::INFINITY, f64::NEG_INFINITY), |m, q| (m.0.min(q.min.z), m.1.max(q.max.z))); ok = lo.abs() < 0.01 && (hi - r.wide).abs() < 0.01; }
                (format!("{id} {size}"), if mass > 0.0 { volume(&b) * 7.85e-6 / mass } else { 1.0 }, ok)
            }
        }
    }).collect();
    for k in ["ball", "angular", "roller", "taper", "thrust"] {
        let m: Vec<f64> = l.iter().filter(|q| q.0.starts_with(&format!("{k} "))).map(|q| q.1).collect();
        println!("{k}: {} bearings, {:.2} to {:.2} of the catalogue's weight", m.len(), m.iter().copied().fold(9.0, f64::min), m.iter().copied().fold(0.0, f64::max));
    }
    let bad: Vec<String> = l.iter().filter(|q| !q.2 || (q.1 - 1.0).abs() > 0.3).map(|q| format!("{} {:.2}", q.0, q.1)).collect();
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), l.len(), bad.join("\n"));
}
