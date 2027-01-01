use std::collections::{BTreeSet, HashMap};
use crate::block::{Body, clash};
use crate::plan::*;
use app_stage::mesh::corner;
use app_stage::touch::{Skin, Under};
use app_stage::{EdgeLine, Mesh};
use kern_math::{Transform, Vec3};
use std::sync::Arc;

fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
/// Upright walls over closed outlines, the first one outside and the others holes, given as points and as the round face they are, if any.
pub fn prism(outer: &[[f64; 2]], hole: Option<(f64, f64, f64)>, z: (f64, f64), round: Option<(f64, f64, f64)>) -> Skin {
    let (mut c, mut t, mut under, mut edges) = (vec![], vec![], vec![], vec![]);
    let area: f64 = (0..outer.len()).map(|i| { let (a, b) = (outer[i], outer[(i + 1) % outer.len()]); a[0] * b[1] - a[1] * b[0] }).sum();
    assert!(area > 0.0);
    let mut tri = |p: [Vec3; 3], f: u32| { let n = (p[1] - p[0]).cross(p[2] - p[0]).normalized().unwrap_or(Vec3::Z); let i = c.len() as u32; c.extend(p.map(|p| corner(p, n, f))); t.push([i, i + 1, i + 2]); };
    let n = outer.len();
    let mut face = 0;
    for i in 0..n {
        let (a, b) = (outer[i], outer[(i + 1) % n]);
        let f = if round.is_some() { 0 } else { i as u32 };
        tri([v(a[0], a[1], z.0), v(b[0], b[1], z.0), v(b[0], b[1], z.1)], f);
        tri([v(a[0], a[1], z.0), v(b[0], b[1], z.1), v(a[0], a[1], z.1)], f);
        if round.is_none() { under.push((Under::Flat, false)); edges.push(EdgeLine { pts: vec![v(a[0], a[1], z.0), v(a[0], a[1], z.1)], sharp: true, faces: [f, f] }); }
        face = f + 1;
    }
    if let Some((x, y, r)) = round { under.push((Under::Cylinder { o: v(x, y, 0.0), axis: Vec3::Z, r }, false)); }
    let ring: Vec<[f64; 2]> = hole.map_or(vec![], |(x, y, r)| (0..48).map(|i| { let a = f64::from(i) / 48.0 * std::f64::consts::TAU; [x + r * a.cos(), y + r * a.sin()] }).collect());
    let two = |l: &[[f64; 2]]| l.iter().map(|p| kern_math::Vec2::new(p[0], p[1])).collect::<Vec<_>>();
    let flat = app_stage::fill::triangles(&two(outer), &if ring.is_empty() { vec![] } else { vec![two(&ring)] });
    for (k, up) in [(z.0, false), (z.1, true)] {
        for q in &flat { let p = q.map(|p| v(p.x, p.y, k)); let n = (p[1] - p[0]).cross(p[2] - p[0]).z > 0.0; tri(if n == up { p } else { [p[0], p[2], p[1]] }, face); }
        under.push((Under::Flat, false));
        edges.push(EdgeLine { pts: outer.iter().chain(outer.first()).map(|p| v(p[0], p[1], k)).collect(), sharp: true, faces: [face, face] });
        face += 1;
    }
    if let Some((x, y, r)) = hole {
        for i in 0..48 { let (a, b) = (ring[i], ring[(i + 1) % 48]); tri([v(a[0], a[1], z.0), v(b[0], b[1], z.1), v(b[0], b[1], z.0)], face); tri([v(a[0], a[1], z.0), v(a[0], a[1], z.1), v(b[0], b[1], z.1)], face); }
        under.push((Under::Cylinder { o: v(x, y, 0.0), axis: Vec3::Z, r }, true));
        face += 1;
    }
    Skin { mesh: Arc::new(Mesh::new(c, t, face as usize, edges)), under: Arc::new(under), chord: 0.02 }
}
pub fn block(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Skin { prism(&[[x.0, y.0], [x.1, y.0], [x.1, y.1], [x.0, y.1]], None, z, None) }
pub fn rod(x: f64, y: f64, r: f64, z: (f64, f64)) -> Skin { prism(&(0..40).map(|i| { let a = f64::from(i) / 40.0 * std::f64::consts::TAU; [x + r * a.cos(), y + r * a.sin()] }).collect::<Vec<_>>(), None, z, Some((x, y, r))) }
pub fn plate(x: (f64, f64), y: (f64, f64), z: (f64, f64), hole: (f64, f64, f64)) -> Skin { prism(&[[x.0, y.0], [x.1, y.0], [x.1, y.1], [x.0, y.1]], Some(hole), z, None) }
pub fn b(skin: Skin) -> Body { Body { skin, place: Transform::IDENTITY } }
pub fn unit(name: &str, key: u64, bodies: Vec<Body>) -> Unit { Unit { name: name.into(), key, bodies, fix: false, out: None, ways: vec![], bite: None, nut: false, ground: false } }
/// A screw with its head above: shank and head as one part of two bodies.
fn screw(x: f64, y: f64, top: f64, long: f64, r: f64) -> Unit { Unit { fix: true, out: Some(Vec3::Z), ..unit("Screw", 99, vec![b(rod(x, y, r, (top - long, top))), b(rod(x, y, 1.7 * r, (top, top + 2.0 * r)))]) } }

/// Each comes once, and nobody goes through anybody on the way in, looked at step by step.
pub fn sound(w: &World, l: &[Chapter]) {
    let ways = w.follow(l);
    for (c, (ch, ws)) in l.iter().zip(&ways).enumerate() {
        let mut there: Vec<usize> = vec![];
        for (s, ws) in ch.steps.iter().zip(ws) { for (p, way) in s.puts.iter().zip(ws) {
            let u = World::units_of(l, *p);
            assert!(way.through.is_empty(), "{} of {} goes through {:?}", w.units[u[0]].name, ch.name, way.through.iter().map(|i| &w.units[*i].name).collect::<Vec<_>>());
            let hit = w.runs_into(&u, way, &there, 60);
            assert!(hit.is_empty(), "chapter {c}: {:?}", hit.iter().map(|h| (&w.units[h.0].name, &w.units[h.1].name, h.2)).collect::<Vec<_>>());
            there.extend(u);
        } }
    }
    let mut all = World::units_of(l, Put::Chapter(l.len() - 1));
    all.sort_unstable();
    assert_eq!(all, (0..w.units.len()).collect::<Vec<_>>());
}
fn told(w: &World, l: &[Chapter]) -> Vec<String> { l.iter().flat_map(|c| std::iter::once(format!("# {}", c.name)).chain(c.steps.iter().map(|s| s.puts.iter().map(|p| match p { Put::Unit(u) => w.units[*u].name.clone(), Put::Chapter(c) => format!("[{}]", l[*c].name) }).collect::<Vec<_>>().join(" + ")))).collect() }

#[test]
fn a_shaft_slides_out_of_its_hole_and_only_that_way() {
    let (p, s) = (b(plate((0.0, 40.0), (0.0, 40.0), (0.0, 10.0), (20.0, 20.0, 5.0))), b(rod(20.0, 20.0, 5.0, (-5.0, 30.0))));
    for d in [Vec3::Z, -Vec3::Z] { assert_eq!(clash(&s, &p, d, 200.0, 0.0, false, None), None, "{d:?}"); assert_eq!(clash(&p, &s, d, 200.0, 0.0, false, None), None); }
    for d in [Vec3::X, Vec3::Y, v(0.6, 0.0, 0.8), v(0.02, 0.0, 0.9998)] { assert!(clash(&s, &p, d, 200.0, 0.0, false, None).is_some(), "{d:?}"); }
    // half a millimetre too thick for it on the way: a collar
    let collar = b(rod(20.0, 20.0, 5.25, (12.0, 14.0)));
    assert!(clash(&collar, &p, -Vec3::Z, 200.0, 0.0, false, None).is_some());
    assert_eq!(clash(&collar, &p, Vec3::Z, 200.0, 0.0, false, None), None);
}
#[test]
fn a_small_thing_in_the_way_is_seen() {
    let (big, tab) = (b(block((0.0, 500.0), (0.0, 500.0), (10.0, 20.0))), b(block((310.0, 310.5), (77.0, 77.6), (30.0, 31.0))));
    assert!(clash(&big, &tab, Vec3::Z, 1e4, 0.0, false, None).is_some());
    assert_eq!(clash(&big, &tab, -Vec3::Z, 1e4, 0.0, false, None), None);
    // one that only slides along it is none
    assert_eq!(clash(&big, &b(block((500.0, 520.0), (0.0, 500.0), (0.0, 90.0))), Vec3::Z, 1e4, 0.0, false, None), None);
}
#[test]
fn a_box_with_a_lid_and_four_screws() {
    let mut u = vec![unit("Floor", 1, vec![b(block((0.0, 80.0), (0.0, 60.0), (0.0, 5.0)))]), unit("Lid", 2, vec![b(block((0.0, 80.0), (0.0, 60.0), (40.0, 43.0)))]), unit("Motor", 3, vec![b(block((20.0, 60.0), (15.0, 45.0), (5.0, 30.0)))])];
    u.push(unit("Wall", 4, vec![b(block((0.0, 80.0), (0.0, 4.0), (5.0, 40.0)))]));
    u.push(unit("Wall", 4, vec![b(block((0.0, 80.0), (56.0, 60.0), (5.0, 40.0)))]));
    for (x, y) in [(5.0, 2.0), (75.0, 2.0), (5.0, 58.0), (75.0, 58.0)] { let mut s = screw(x, y, 43.0, 3.0, 1.0); s.name = "Screw".into(); u.push(s); }
    // the lid has no holes here, so the screws stand in it: that is as it is and no reason to stop
    let w = World::new(u);
    let l = w.plan("Box", &[]);
    let t = told(&w, &l);
    assert_eq!(t[1], "Floor", "{t:#?}");
    assert_eq!(t.last().unwrap(), "Lid + Screw + Screw + Screw + Screw", "{t:#?}");
    assert!(t.contains(&"Wall + Wall".to_string()), "{t:#?}");
    sound(&w, &l);
}
#[test]
fn two_that_can_only_go_in_together_are_built_first() {
    // a tray that is pushed into a sleeve from the front, with a block in it that is too high to go in after
    let sleeve = unit("Sleeve", 1, vec![b(block((0.0, 100.0), (0.0, 60.0), (0.0, 2.0))), b(block((0.0, 100.0), (0.0, 60.0), (30.0, 32.0))), b(block((0.0, 2.0), (0.0, 60.0), (2.0, 30.0))), b(block((98.0, 100.0), (0.0, 60.0), (2.0, 30.0)))]);
    let tray = unit("Tray", 2, vec![b(block((3.0, 97.0), (0.0, 58.0), (2.0, 4.0))), b(block((3.0, 97.0), (0.0, 2.0), (4.0, 28.0))), b(block((3.0, 97.0), (56.0, 58.0), (4.0, 28.0)))]);
    let inside = unit("Block", 3, vec![b(block((20.0, 60.0), (10.0, 40.0), (4.0, 29.0)))]);
    let w = World::new(vec![Unit { ground: true, ..sleeve }, tray, inside]);
    let l = w.plan("Drawer", &[]);
    sound(&w, &l);
    let t = told(&w, &l);
    assert_eq!(l.len(), 2, "{t:#?}");
}
#[test]
fn round_a_corner() {
    // a hook under a lip: down, then aside
    let shelf = unit("Shelf", 1, vec![b(block((0.0, 60.0), (0.0, 40.0), (0.0, 5.0))), b(block((0.0, 5.0), (0.0, 40.0), (5.0, 30.0))), b(block((5.0, 20.0), (0.0, 40.0), (25.0, 30.0))), b(block((55.0, 60.0), (0.0, 40.0), (5.0, 15.0))), b(block((0.0, 60.0), (-5.0, 0.0), (0.0, 30.0))), b(block((0.0, 60.0), (40.0, 45.0), (0.0, 30.0)))]);
    let bar = unit("Bar", 2, vec![b(block((6.0, 40.0), (1.0, 39.0), (5.0, 12.0)))]);
    let w = World::new(vec![Unit { ground: true, ..shelf }, bar]);
    let l = w.plan("Rack", &[]);
    sound(&w, &l);
    assert_eq!(w.follow(&l)[0][1][0].legs.len(), 2);
}
#[test]
fn what_cannot_be_is_told() {
    // a ball in a closed box
    let shell = unit("Shell", 1, vec![b(block((0.0, 50.0), (0.0, 50.0), (0.0, 2.0))), b(block((0.0, 50.0), (0.0, 50.0), (48.0, 50.0))), b(block((0.0, 2.0), (0.0, 50.0), (2.0, 48.0))), b(block((48.0, 50.0), (0.0, 50.0), (2.0, 48.0))), b(block((2.0, 48.0), (0.0, 2.0), (2.0, 48.0))), b(block((2.0, 48.0), (48.0, 50.0), (2.0, 48.0)))]);
    let w = World::new(vec![shell, unit("Stone", 2, vec![b(block((20.0, 30.0), (20.0, 30.0), (2.0, 12.0)))])]);
    let l = w.plan("Riddle", &[]);
    let f = w.follow(&l);
    assert_eq!(f[0][1][0].through.len(), 1);
    // whoever turns an order round hears of it, too
    let w = World::new(vec![unit("Lower", 1, vec![b(block((0.0, 50.0), (0.0, 50.0), (0.0, 2.0)))]), unit("Peg", 2, vec![b(rod(25.0, 25.0, 4.0, (2.0, 20.0)))])]);
    assert!(w.follow(&w.plan("x", &[])).iter().flatten().flatten().all(|w| w.through.is_empty()));
}
#[test]
fn a_picture() {
    use crate::art::*;
    let l = [b(plate((0.0, 80.0), (0.0, 60.0), (0.0, 10.0), (20.0, 20.0, 5.0))), b(rod(20.0, 20.0, 5.0, (25.0, 60.0))), b(block((40.0, 70.0), (20.0, 50.0), (10.0, 30.0)))];
    let t: Vec<Thing> = l.iter().enumerate().map(|(i, b)| Thing { mesh: &b.skin.mesh, place: b.place, fill: if i == 1 { [245, 166, 35] } else { [246, 247, 249] }, line: [28, 32, 38] }).collect();
    let all = l.iter().fold(kern_math::Aabb3::EMPTY, |a, b| a.union(b.bounds()));
    let size = (1600, 1100);
    let e = Eye::from(-35.0, 28.0).fit(&all, size, 0.1);
    let over = [Over::Line(e.at(v(20.0, 20.0, 25.0), size), e.at(v(20.0, 20.0, 10.0), size), 3.0, [40, 110, 220], true)].into_iter().chain(arrow(e.at(v(30.0, 20.0, 45.0), size), e.at(v(30.0, 20.0, 20.0), size), 26.0, [28, 32, 38], [255, 255, 255])).collect::<Vec<_>>();
    let s = std::time::Instant::now();
    let p = draw(&t, &e, size, &over, [255; 3]);
    println!("{:?}", s.elapsed());
    // what is new can be seen, and the paper around it is white
    assert!(p.rgb.chunks(3).filter(|c| c[0] > 180 && c[2] < 80).count() > 20_000);
    assert_eq!(&p.rgb[..3], [255; 3]);
    if let Some(f) = std::env::var_os("SHOW") { std::fs::write(f, [format!("P6 {} {} 255\n", p.w, p.h).into_bytes(), p.rgb].concat()).unwrap(); }
}
fn write(f: &std::path::Path, p: &crate::art::Picture) { std::fs::write(f, [format!("P6 {} {} 255\n", p.w, p.h).into_bytes(), p.rgb.clone()].concat()).unwrap(); }
#[test]
fn the_pages_of_a_box() {
    use crate::show::*;
    let mut u = vec![unit("Floor", 1, vec![b(block((0.0, 80.0), (0.0, 60.0), (0.0, 5.0)))]), unit("Lid", 2, vec![b(block((0.0, 80.0), (0.0, 60.0), (40.0, 43.0)))]), unit("Motor", 3, vec![b(block((20.0, 60.0), (15.0, 45.0), (5.0, 30.0)))])];
    u.push(unit("Wall", 4, vec![b(block((0.0, 80.0), (0.0, 4.0), (5.0, 40.0)))]));
    u.push(unit("Wall", 4, vec![b(block((0.0, 80.0), (56.0, 60.0), (5.0, 40.0)))]));
    for (x, y) in [(5.0, 2.0), (75.0, 2.0), (5.0, 58.0), (75.0, 58.0)] { u.push(screw(x, y, 43.0, 3.0, 1.0)); }
    let w = World::new(u);
    let l = w.plan("Box", &[]);
    let (ways, kinds, own) = (w.follow(&l), [(99, Kind { name: "Cap screw M2 × 3".into(), tool: Some("Hex key 1.5 mm".into()), ..Kind::default() })].into(), Default::default());
    let s = Story { title: "Box".into(), w: &w, chapters: &l, ways: &ways, kinds: &kinds, own: &own, lines: &[] };
    let p = s.parts();
    let last = p[0].pages.last().unwrap();
    assert_eq!(last.words, ["Put Lid onto 2 × x from above.", "Fasten with 4 × Cap screw M2 × 3 from above. Tool: Hex key 1.5 mm."].map(|t| t.replace("2 × x", "Wall")));
    assert_eq!(s.list().iter().map(|r| r.count).sum::<usize>(), 9);
    if let Some(f) = std::env::var_os("SHOW") {
        { let k = s.book(&Default::default(), &Default::default()).unwrap(); let f = std::path::Path::new(&f); std::fs::write(f.join("box.html"), crate::html::html(&k, None)).unwrap(); let font = std::fs::read("../app/assets/fonts/UbuntuSans.ttf").unwrap(); std::fs::write(f.join("box.pdf"), crate::pdf::pdf(&k, &crate::pdf::Faces::new(&[&font]).unwrap()).unwrap()).unwrap(); }
        for q in &p[0].pages { let t = std::time::Instant::now(); write(&std::path::Path::new(&f).join(format!("{}.ppm", q.no)), &s.picture(q, BIG)); println!("{} {:?} {:?} {:?}", q.title, q.words, q.view, t.elapsed()); } }
}
#[test]
fn a_new_part_finds_its_step_and_a_blocked_one_a_better_place() {
    // a box with something in it, and a lid
    let u = || vec![unit("Floor", 1, vec![b(block((0.0, 80.0), (0.0, 60.0), (0.0, 5.0)))]), unit("Walls", 2, vec![b(block((0.0, 80.0), (0.0, 4.0), (5.0, 40.0))), b(block((0.0, 80.0), (56.0, 60.0), (5.0, 40.0))), b(block((0.0, 4.0), (4.0, 56.0), (5.0, 40.0))), b(block((76.0, 80.0), (4.0, 56.0), (5.0, 40.0)))]), unit("Motor", 3, vec![b(block((20.0, 60.0), (15.0, 45.0), (5.0, 30.0)))]), unit("Lid", 4, vec![b(block((0.0, 80.0), (0.0, 60.0), (40.0, 43.0)))])];
    let w = World::new(u());
    let one = |u: usize| Step { puts: vec![Put::Unit(u)] };
    let of = |l: &[usize]| vec![Chapter { name: "Box".into(), steps: l.iter().map(|u| one(*u)).collect() }];
    // the motor is new: it has to go in before the lid
    let l = w.complete(of(&[0, 1, 3]), "Box");
    assert_eq!(l, of(&[0, 1, 2, 3]));
    // walls and lid are new, and nothing is known at all
    sound(&w, &w.complete(of(&[0, 2]), "Box"));
    sound(&w, &w.complete(vec![], "Box"));
    // the lid was dragged before the motor
    let bad = of(&[0, 1, 3, 2]);
    assert_eq!(w.follow(&bad)[0][3][0].through.len(), 1);
    assert_eq!(w.better(&bad, 0, 3), Some(2));
    assert_eq!(w.better(&bad, 0, 2), Some(3));
    assert_eq!(w.better(&of(&[0, 1, 2, 3]), 0, 2), None);
}
#[test]
fn a_film_of_a_box() {
    use crate::{film::*, show::*};
    let w = World::new(vec![unit("Floor", 1, vec![b(block((0.0, 80.0), (0.0, 60.0), (0.0, 5.0)))]), unit("Motor", 3, vec![b(block((20.0, 60.0), (15.0, 45.0), (5.0, 30.0)))]), screw(5.0, 5.0, 5.0, 4.0, 1.0)]);
    let (l, k, o) = (w.plan("Box", &[]), HashMap::new(), HashMap::new());
    let ways = w.follow(&l);
    let s = Story { title: "Box".into(), w: &w, chapters: &l, ways: &ways, kinds: &k, own: &o, lines: &[] };
    let p = s.parts();
    let size = (640, 360);
    let f = Film::new(&s, &p, size);
    let t = f.times();
    assert_eq!(t.len(), p[0].pages.len());
    assert!(t.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 1e-9) && t.iter().all(|t| t.1 > t.0));
    let at = |s: f64| (s * RATE as f64) as usize;
    let orange = |p: &crate::art::Picture| p.rgb.chunks(3).filter(|c| c[0] > 180 && c[2] < 80).count();
    // nothing jumps: the last picture of a step and the first of the next are nearly the same
    for q in &t[1..] { let (a, b) = (f.picture(at(q.0) - 1), f.picture(at(q.0))); let d = a.rgb.iter().zip(&b.rgb).filter(|(a, b)| a.abs_diff(**b) > 60).count(); assert!(d * 25 < a.rgb.len(), "{d}"); assert!(orange(&a) > 300, "{}", orange(&a)); }
    assert_eq!(orange(&f.picture(0)), 0);
    assert!((0..f.len()).filter(|i| f.same(*i)).all(|i| i > 0) && f.same(5) && !f.same(at(t[1].0) + 3));
    let i = (0..f.len()).filter(|i| f.same(*i)).nth(60).unwrap();
    assert_eq!(f.picture(i), f.picture(i - 1));
    let s = std::time::Instant::now();
    for i in [60, 80, 100] { Film::new(&Story { title: String::new(), ..s_of(&w, &l, &ways, &k, &o) }, &p, (1280, 720)).picture(i); }
    println!("one picture of a film takes {:?}", s.elapsed() / 3);
    if let Some(d) = std::env::var_os("SHOW") { for i in (0..f.len()).step_by(12) { write(&std::path::Path::new(&d).join(format!("film-{i:04}.ppm")), &f.picture(i)); } }
}
fn s_of<'a>(w: &'a World, l: &'a [Chapter], ways: &'a [Vec<Vec<crate::plan::Way>>], kinds: &'a HashMap<u64, crate::show::Kind>, own: &'a HashMap<(usize, usize), crate::show::Own>) -> crate::show::Story<'a> { crate::show::Story { title: String::new(), w, chapters: l, ways, kinds, own, lines: &[] } }
#[test]
fn a_nut_comes_after_its_screw_and_a_rivet_never() {
    let (p, q) = (unit("Plate", 1, vec![b(plate((-20.0, 20.0), (-20.0, 20.0), (0.0, 5.0), (0.0, 0.0, 3.2)))]), unit("Cover", 2, vec![b(plate((-15.0, 15.0), (-15.0, 15.0), (5.0, 8.0), (0.0, 0.0, 3.2)))]));
    let nut = Unit { fix: true, nut: true, ..unit("Nut", 3, vec![b(plate((-6.0, 6.0), (-6.0, 6.0), (-3.0, 0.0), (0.0, 0.0, 3.0)))]) };
    let l = World::new(vec![Unit { ground: true, ..p.clone() }, q.clone(), screw(0.0, 0.0, 8.0, 12.0, 3.0), nut.clone()]).plan("It", &[]);
    let all: Vec<Put> = l[0].steps.iter().flat_map(|s| s.puts.clone()).collect();
    assert_eq!(all, [Put::Unit(0), Put::Unit(1), Put::Unit(2), Put::Unit(3)]);
    // a head on both ends: nobody gets it in
    let rivet = unit("Rivet", 4, vec![b(rod(0.0, 0.0, 3.0, (0.0, 8.0))), b(rod(0.0, 0.0, 5.0, (8.0, 10.0))), b(rod(0.0, 0.0, 5.0, (-2.0, 0.0)))]);
    let w = World::new(vec![Unit { ground: true, ..p }, q, rivet, unit("Hat", 5, vec![b(block((-25.0, 25.0), (-25.0, 25.0), (10.0, 12.0)))])]);
    w.plan("It", &[]);
    assert_eq!(w.stuck(), [BTreeSet::from([0, 1, 2])]);
}
