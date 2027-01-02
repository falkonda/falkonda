//! What air and water do, asked as the document asks it: with faces and numbers.
use app_doc::case::{Board, Thing};
use app_doc::names::{Body as Name, Face, Side};
use app_doc::tables::material;
use app_doc::trial::*;
use app_solve::cells::{P, Skin, made};
use app_stage::Mesh;
use app_stage::mesh::corner;
use app_trial::{Ask, Body, Lack, Stood};
use kern_math::Vec3;
use std::sync::Arc;

/// A body whose faces are the flat pieces of its skin, or what has the same number there if `kept`.
fn body(step: u32, s: &Skin, face: &[u32]) -> Body {
    let (mut c, mut tri) = (vec![], vec![]);
    for (t, f) in s.tri.iter().zip(face) { let q = t.map(|i| { let p = s.pts[i as usize]; Vec3::new(p[0], p[1], p[2]) }); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalized().unwrap_or(Vec3::Z); tri.push([0, 1, 2].map(|k| c.len() as u32 + k)); c.extend(q.map(|p| corner(p, n, *f))); }
    let faces = face.iter().max().map_or(0, |f| f + 1);
    let near = |f: u32| { let t = face.iter().position(|g| *g == f).unwrap_or(0); s.corners(t)[0] };
    Body { comp: 0, stock: None, id: Name { step, piece: 0 }, mesh: Arc::new(Mesh::new(c, tri, faces as usize, vec![])), faces: (0..faces).map(|i| Face { comp: 0, step, side: Side::Tip, copy: i, near: near(i) }).collect(), rounds: vec![None; faces as usize], material: material("abs") }
}
fn go(q: &Ask, rough: bool) -> app_trial::Answer {
    let a = q.answer(rough, &mut |_| true).unwrap_or_else(|e| panic!("{e:?}"));
    let f = a.flowed.as_ref().unwrap();
    println!("{} cells of {:.2} mm, {:.1} s, fastest {:.2} m/s, drag {:?}, fall {:?}, mouths {:?}, warmest {:?}, chips {:?}, press {:?}, {} ways, Re {:.0}, whirls {}, unsure {:.3}, coarse {:.3}, out {:?}", a.cells, a.size, a.seconds, f.fastest, f.drag, f.fall, f.mouths, f.warmest.map(|w| w.1), f.chips, f.press, f.paths.len(), f.re, f.whirls, f.unsure, f.coarse, f.out);
    a
}
#[test]
fn a_block_in_the_wind() {
    let s = made::block([-20.0, -30.0, 0.0], [20.0, 30.0, 40.0]);
    let b = body(1, &s, &s.face);
    let mut q = Ask { moves: vec![], bodies: vec![b], trial: Trial { asks: Asks::Flow, flow: Flow { speed: 0.0, ..Flow::default() }, ..Trial::default() }, boards: vec![] };
    assert_eq!(q.answer(true, &mut |_| true).err(), Some(Lack::Still));
    q.trial.flow.speed = 200.0;
    assert!(matches!(q.answer(true, &mut |_| true), Err(Lack::Sound(s)) if s > 0.5));
    q.trial.flow.speed = 8.0;
    let a = go(&q, true);
    let f = a.flowed.unwrap();
    let d = f.drag.unwrap();
    assert!((d.front / 0.0024 - 1.0).abs() < 0.02, "{d:?}");
    // a block across the wind lies between a cube and a plate
    assert!((0.75..1.35).contains(&d.cd), "{d:?}");
    assert!(f.paths.len() > 30 && f.lines.is_some());
}
/// A pipe whose end faces and inside are faces of their own.
fn pipe() -> Body {
    let s = made::warp([1, 48, 1], |q| { let (a, w) = (6.0 + 2.0 * q[0], if q[1] == 1.0 { 0.0 } else { q[1] * std::f64::consts::TAU }); [a * w.cos(), a * w.sin(), q[2] * 120.0] });
    let f: Vec<u32> = (0..s.tri.len()).map(|t| { let c = s.corners(t); if c.iter().all(|p| p[2] < 0.01) { 0 } else if c.iter().all(|p| p[2] > 119.99) { 1 } else if c.iter().all(|p| p[0].hypot(p[1]) < 7.0) { 2 } else { 3 } }).collect();
    body(1, &s, &f)
}
#[test]
fn water_through_a_pipe() {
    let b = pipe();
    let m = |id, i: usize, does| Mouth { id, faces: vec![b.faces[i]], does, size: 0.3, ..Mouth::default() };
    let mut q = Ask { moves: vec![], bodies: vec![b.clone()], trial: Trial { asks: Asks::Flow, flow: Flow { place: Place::Through, fluid: Fluid::Water, mouths: vec![m(1, 0, Does::In)], ..Flow::default() }, ..Trial::default() }, boards: vec![] };
    assert_eq!(q.lacks(), Some(Lack::NoOut));
    let rims = q.rims(&q.trial.flow.mouths[0]);
    assert!(rims.len() == 1 && rims[0].1[2] < -0.99 && rims[0].0.iter().all(|p| (p[0].hypot(p[1]) - 6.0).abs() < 0.01), "{rims:?}");
    q.trial.flow.mouths.push(m(2, 1, Does::Out));
    let a = go(&q, true);
    let f = a.flowed.unwrap();
    assert!((f.mouths[0].1 - 0.3).abs() < 1e-3 && (f.mouths[1].1 - 0.3).abs() < 0.01, "{:?}", f.mouths);
    // Re 530: twice as fast in the middle at the end, less near the beginning; Poiseuille's fall is the least
    let v = 0.3 / 60_000.0 / (std::f64::consts::PI * 36e-6);
    let least = 32.0 * 1.0e-3 * v * 0.12 / 144e-6;
    assert!((1.5 * v..2.1 * v).contains(&f.fastest) && (least..2.6 * least).contains(&f.fall.unwrap()), "{v} {least} {f:?}", f = (f.fastest, f.fall));
    // the inside of the pipe has two ends: it cannot tell which one is meant, but it finds one
    assert_eq!(q.rims(&m(3, 2, Does::In)).len(), 1);
}
/// Four walls, a floor and a lid, with a square hole for a fan in one wall and slits in the other.
fn case() -> Body {
    let g: [Vec<f64>; 3] = [vec![0.0, 3.0, 117.0, 120.0], vec![0.0, 3.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 67.0, 70.0], vec![0.0, 3.0, 10.0, 40.0, 47.0, 50.0]];
    let solid = |i: usize, j: usize, k: usize| {
        let wall = i == 0 || i == 2 || j == 0 || j == 8 || k == 0 || k == 4;
        let fan = i == 0 && (3..6).contains(&j) && k == 2;
        let slit = i == 2 && matches!(j, 2 | 4 | 6) && k == 2;
        wall && !fan && !slit
    };
    let (mut pts, mut tri, mut face) = (vec![], vec![], vec![]);
    let n = [3usize, 9, 5];
    // sides that lie in one plane and look the same way belong to one face
    let mut planes: Vec<(usize, bool, usize)> = vec![];
    for k in 0..n[2] { for j in 0..n[1] { for i in 0..n[0] { if !solid(i, j, k) { continue; } for c in 0..3 { for up in [false, true] {
        let mut o = [i as i64, j as i64, k as i64];
        o[c] += if up { 1 } else { -1 };
        if (0..3).all(|a| o[a] >= 0 && o[a] < n[a] as i64) && solid(o[0] as usize, o[1] as usize, o[2] as usize) { continue; }
        let q = [i, j, k];
        let at = q[c] + usize::from(up);
        let key = (c, up, at);
        let f = planes.iter().position(|p| *p == key).unwrap_or_else(|| { planes.push(key); planes.len() - 1 });
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let p = |x: usize, y: usize| { let mut p = [0.0; 3]; (p[c], p[a], p[b]) = (g[c][at], g[a][q[a] + x], g[b][q[b] + y]); p };
        let from = pts.len() as u32;
        pts.extend([p(0, 0), p(1, 0), p(1, 1), p(0, 1)]);
        tri.extend(if up { [[from, from + 1, from + 2], [from, from + 2, from + 3]] } else { [[from, from + 2, from + 1], [from, from + 3, from + 2]] });
        face.extend([f as u32; 2]);
    } } } } }
    let s = Skin { pts, tri, face: face.clone() };
    body(1, &s, &face)
}
fn at(b: &Body, out: P, on: P) -> Face {
    let m = &b.mesh;
    let t = (0..m.tri.len()).find(|t| { let c = m.tri[*t].map(|i| m.v[i as usize]); (0..3).all(|k| (c[0][3 + k] as f64 - out[k]).abs() < 1e-3) && { let k = (0..3).find(|k| out[*k].abs() > 0.5).unwrap(); (c[0][k] as f64 - on[k]).abs() < 1e-3 } }).expect("a face");
    b.faces[m.face_of(t) as usize]
}
#[test]
fn a_fan_in_a_case_with_a_board() {
    let b = case();
    let fan = at(&b, [-1.0, 0.0, 0.0], [0.0; 3]);
    let board = Board { w: 90.0, d: 50.0, stamp: "a".into(), things: vec![Thing { no: 7, id: "U1".into(), above: Some([-8.0, -8.0, 8.0, 8.0, 2.0]), ..Thing::default() }, Thing { no: 8, id: "L1".into(), above: Some([20.0, -6.0, 32.0, 6.0, 9.0]), ..Thing::default() }], ..Board::default() };
    let flow = Flow { place: Place::Case, mouths: vec![Mouth { id: 1, faces: vec![fan], does: Does::Fan, size: 12.0, push: 25.0, inward: false }], chips: vec![Chip { id: 2, step: 1, no: 7, size: 3.0 }], ..Flow::default() };
    let mut q = Ask { moves: vec![], bodies: vec![b.clone()], trial: Trial { asks: Asks::Flow, flow, ..Trial::default() }, boards: vec![Stood { step: 1, board: Arc::new(board), at: [60.0, 35.0, 12.0] }] };
    // the wall has one hole, the other one three slits
    assert_eq!(q.rims(&q.trial.flow.mouths[0]).len(), 1);
    assert_eq!(q.rims(&Mouth { faces: vec![at(&b, [1.0, 0.0, 0.0], [120.0; 3])], ..Mouth::default() }).len(), 3);
    let blown = go(&q, true).flowed.unwrap();
    let (_, much, pa, _) = blown.mouths[0];
    assert!((4.0..12.0).contains(&much) && (0.0..25.0).contains(&pa), "{:?}", blown.mouths);
    q.trial.flow.mouths.clear();
    let still = go(&q, true).flowed.unwrap();
    // a fan helps
    assert!(still.chips[0].1 > blown.chips[0].1 + 3.0 && blown.chips[0].1 > 26.0, "{:?} {:?}", still.chips, blown.chips);
    q.trial.flow.chips.clear();
    assert_eq!(q.lacks(), Some(Lack::Still));
}
