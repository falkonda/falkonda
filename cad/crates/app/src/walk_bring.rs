//! Drawings and pictures as a start for a sketch, the way somebody at the desk brings them in.
use crate::walk::Desk;
use app_doc::Does;
use app_doc::steps::{Image, On};
use app_picture::base::{Points, jpeg};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A plate of 40 x 20 with a hole of 10, and a frame around it on a layer of its own. It says that it is in mm.
const PLATE: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\nOUTLINE\n90\n4\n70\n1\n10\n0\n20\n0\n10\n40\n20\n0\n10\n40\n20\n20\n10\n0\n20\n20\n\
0\nCIRCLE\n8\nOUTLINE\n10\n20\n20\n10\n40\n5\n\
0\nLWPOLYLINE\n8\nFRAME\n90\n4\n70\n1\n10\n-5\n20\n-5\n10\n45\n20\n-5\n10\n45\n20\n25\n10\n-5\n20\n25\n0\nENDSEC\n0\nEOF\n";
const HOLE: f64 = std::f64::consts::PI * 25.0;

pub fn file(d: &Desk, name: &str, what: &[u8]) -> PathBuf {
    let dir = d.app().homes.data.join("from others");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, what).unwrap();
    p
}
/// 600 x 400 points: a dark plate from 100 to 500 and 80 to 320, with a round hole of 100 in the middle.
fn scan() -> Vec<u8> {
    let (w, h) = (600usize, 400usize);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h { for x in 0..w {
        let (a, b) = (x as f64 + 0.5, y as f64 + 0.5);
        let dark = (100.0..500.0).contains(&a) && (80.0..320.0).contains(&b) && (a - 300.0).hypot(b - 200.0) > 50.0;
        let v = if dark { 60 } else { 230 };
        px.extend([v, v, v, 255]);
    } }
    jpeg(&Points { w, h, px })
}
/// Lets time go by until something is so.
pub fn until(d: &mut Desk, what: &str, f: impl Fn(&Desk) -> bool) {
    let from = Instant::now();
    while !f(d) {
        assert!(from.elapsed() < Duration::from_secs(300), "it never came to this: {what}. {}", d.told());
        if let Some(o) = d.app().worker.wait(20) { d.s.f.app.got(o); }
        d.s.f.ahead += 50.0;
        d.s.f.tick();
        d.s.f.view();
    }
}
fn drawing(name: &str) -> Desk { let mut d = Desk::new(name); bring_drawing(&mut d); d }
pub fn bring_drawing(d: &mut Desk) {
    let p = file(d, "plate.dxf", PLATE.as_bytes());
    d.s.f.app.open_path(p);
    until(d, "the drawing on the screen", |d| d.says("Put it in"));
}
fn picture(name: &str) -> Desk { let mut d = Desk::new(name); bring_picture(&mut d); d }
pub fn bring_picture(d: &mut Desk) {
    let p = file(d, "scan.jpg", &scan());
    d.s.f.app.open_path(p);
    until(d, "the card of the picture", |d| d.says("True size"));
    d.s.rest().unwrap();
}
/// The plate of 40 x 20 x 5 with the hole of 10 as triangles, as a slicer wants them. Of the hole's walls one triangle can be missing.
pub fn plate(whole: bool) -> String {
    const N: usize = 48;
    let turn = |k: usize| { let a = std::f64::consts::TAU * k as f64 / N as f64; (a.cos(), a.sin()) };
    let rim = |k: usize| { let (c, s) = turn(k); (20.0 + 5.0 * c, 10.0 + 5.0 * s) };
    // the outline, met by rays from the middle: every corner of it lies on one, as 48 rays and the four corners
    let mut out: Vec<(f64, f64, usize)> = (0..N).map(|k| { let (c, s) = turn(k); let l = (20.0 / c.abs().max(1e-12)).min(10.0 / s.abs().max(1e-12)); (20.0 + l * c, 10.0 + l * s, k) }).collect();
    for (x, y) in [(40.0, 20.0), (0.0, 20.0), (0.0, 0.0), (40.0, 0.0)] { let a = (y - 10.0f64).atan2(x - 20.0).rem_euclid(std::f64::consts::TAU); out.push((x, y, (a / std::f64::consts::TAU * N as f64) as usize)); }
    out.sort_by(|a, b| { let w = |p: &(f64, f64, usize)| (p.1 - 10.0).atan2(p.0 - 20.0).rem_euclid(std::f64::consts::TAU); w(a).total_cmp(&w(b)) });
    let mut t: Vec<[[f64; 3]; 3]> = vec![];
    let mut four = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| { t.push([a, b, c]); t.push([a, c, d]); };
    for k in 0..N { let (a, b) = (rim(k), rim(k + 1)); four([b.0, b.1, 0.0], [a.0, a.1, 0.0], [a.0, a.1, 5.0], [b.0, b.1, 5.0]); }
    for i in 0..out.len() { let (a, b) = (out[i], out[(i + 1) % out.len()]); four([a.0, a.1, 0.0], [b.0, b.1, 0.0], [b.0, b.1, 5.0], [a.0, a.1, 5.0]); }
    for i in 0..out.len() {
        let (a, b) = (out[i], out[(i + 1) % out.len()]);
        let (p, q) = (rim(a.2), rim(b.2));
        for (z, up) in [(5.0, true), (0.0, false)] {
            let mut one = |l: [(f64, f64); 3]| { let l = l.map(|p| [p.0, p.1, z]); t.push(if up { l } else { [l[0], l[2], l[1]] }); };
            one([p, (a.0, a.1), (b.0, b.1)]);
            if a.2 != b.2 { one([p, (b.0, b.1), q]); }
        }
    }
    if !whole { t.remove(3); }
    let mut s = String::from("solid plate\n");
    for c in t { s += "facet normal 0 0 0\nouter loop\n"; for p in c { s += &format!("vertex {} {} {}\n", p[0], p[1], p[2]); } s += "endloop\nendfacet\n"; }
    s + "endsolid plate\n"
}
pub fn bring_plate(d: &mut Desk, whole: bool) {
    let p = file(d, "plate.stl", plate(whole).as_bytes());
    d.s.f.app.open_path(p);
    until(d, "the card of the mesh", |d| d.says("Triangles"));
    d.s.rest().unwrap();
}
fn image(d: &Desk) -> &Image { d.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Image(q) = &s.does { Some(q) } else { None }).expect("no picture") }
/// Where a point of the scan is on the screen, counted from its upper left corner.
fn spot(d: &Desk, x: f64, y: f64) -> String {
    let w = d.app().work().unwrap();
    let id = w.part.steps.iter().find(|s| matches!(s.does, Does::Image(_))).unwrap().id;
    let l = w.laid(id).unwrap();
    let p = w.seen_at(l.space(kern_math::Vec2::new(x / 600.0 - 0.5, (200.0 - y) / 600.0)));
    format!("{} {}", p.x, p.y)
}
/// Whether some text on the screen holds these words.
pub fn reads(d: &Desk, words: &str) -> bool { d.s.f.ui.tree.n.iter().any(|e| if let app_ui::el::Kind::Text(q) = &e.kind { q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words) } else { false }) }
fn width(d: &Desk) -> f64 { let w = d.app().work().unwrap(); w.vals.num(&image(d).w).unwrap() }
fn no_words_are_cut(d: &mut Desk, place: &str, button: &str) {
    for s in ["1280x720", "960x600", "1600x940"] {
        let z = crate::shot::size_of(s).unwrap();
        d.s.f.resize(z, 1.0); d.s.f.tick(); d.s.f.view();
        let c = d.s.cut();
        assert!(c.is_empty(), "{place} in {s}: {c:?}");
        assert!(d.s.place(button, 0).is_some(), "{place} in {s}: no {button}");
    }
}

#[test]
fn a_drawing_becomes_a_part() {
    let mut d = drawing("bring-dxf");
    // nothing is in the sketch until it is wanted
    assert_eq!(d.app().session().unwrap().sk.entities().len(), 0);
    assert!(d.says("As the file says.") && d.says("OUTLINE") && d.says("FRAME"));
    no_words_are_cut(&mut d, "a drawing", "Put it in");
    d.go("click FRAME; key Enter");
    let s = d.app().session().unwrap();
    assert_eq!((s.sk.entities().iter().filter(|e| !e.help).count(), s.know.regions.list.len()), (5, 2), "{}", d.told());
    assert!(d.told().contains("closed shape"), "{}", d.told());
    d.go("key Ctrl Z");
    assert_eq!(d.app().session().unwrap().sk.entities().len(), 0);
    d.go("key Ctrl Y; key E; type 5; key Enter");
    // the hole stays a hole
    let v = d.volume();
    assert!((v - (800.0 - HOLE) * 5.0).abs() < 1e-3, "{v}");
}

#[test]
fn a_drawing_can_have_another_size_and_place() {
    let mut d = drawing("bring-size");
    d.go("click FRAME");
    let put = |d: &Desk| { let s = d.app().session().unwrap(); let w = s.bring().unwrap().put().unwrap(); (w.scale, w.off) };
    d.go("click inch");
    assert!((put(&d).0 - 25.4).abs() < 1e-9 && d.says("The file says something else."));
    d.go("click mm");
    assert!((put(&d).0 - 1.0).abs() < 1e-9);
    // it follows the hand
    let at = d.on(5.0, 0.0, 0.0);
    d.go(&format!("drag {} {} 60 0", at.x, at.y));
    assert!(put(&d).1.x > 0.5, "{:?}", put(&d));
    d.go("key Esc");
    assert_eq!(d.app().session().map_or(0, |s| s.sk.entities().len()), 0);
}

#[test]
fn two_points_give_a_picture_its_true_size() {
    let mut d = picture("bring-size-of-picture");
    assert!((width(&d) - 100.0).abs() < 1e-9);
    no_words_are_cut(&mut d, "a picture", "Trace it");
    let (a, b) = (spot(&d, 100.0, 200.0), spot(&d, 500.0, 200.0));
    d.go(&format!("click {a}; click {b}"));
    assert!(d.says("Real distance"), "{}", d.told());
    no_words_are_cut(&mut d, "a picture with two points", "Line them up");
    d.go("type 80; key Enter; wait 200");
    assert!((width(&d) - 120.0).abs() < 0.6, "{}", width(&d));
    // the first of them can lie at the origin
    d.go("click First to the origin; key Enter; wait 200");
    let q = image(&d);
    let w = d.app().work().unwrap();
    assert!((w.vals.num(&q.x).unwrap() - 40.0).abs() < 0.3 && w.vals.num(&q.y).unwrap().abs() < 0.3, "{:?} {:?}", q.x, q.y);
    assert!(w.tool.is_none());
    // one step back for all of it
    d.go("key Ctrl Z");
    assert!(d.app().work().unwrap().part.steps.is_empty());
}

#[test]
fn one_drag_is_as_good_as_two_clicks() {
    let mut d = picture("bring-drag");
    let (a, b) = (spot(&d, 100.0, 320.0), spot(&d, 500.0, 80.0));
    let v: Vec<f32> = [a, b].iter().flat_map(|s| s.split(' ').map(|x| x.parse::<f32>().unwrap()).collect::<Vec<_>>()).collect();
    d.go(&format!("drag {} {} {} {}", v[0], v[1], v[2] - v[0], v[3] - v[1]));
    assert!(d.says("Real distance"), "{}", d.told());
    // now a drag moves the picture itself
    d.go("key Esc");
    let c = spot(&d, 200.0, 350.0);
    d.go(&format!("drag {c} 50 0"));
    let w = d.app().work().unwrap();
    assert!(w.vals.num(&image(&d).x).unwrap() > 0.5 && (width(&d) - 100.0).abs() < 1e-9);
}

#[test]
fn a_picture_is_traced_into_exact_lines() {
    let mut d = picture("bring-trace");
    d.go("click Trace it");
    until(&mut d, "the outlines", |d| d.says("Put it in"));
    d.s.rest().unwrap();
    no_words_are_cut(&mut d, "a traced picture", "Put it in");
    d.go("key Enter");
    let s = d.app().session().unwrap();
    assert_eq!((s.sk.entities().iter().filter(|e| !e.help).count(), s.know.regions.list.len()), (5, 2), "{}", d.told());
    let area = s.know.regions.list.iter().map(|r| r.area).sum::<f64>();
    // 600 points are 100 mm wide: the plate is 66.67 x 40 mm
    assert!((area - 400.0 * 240.0 / 36.0).abs() < 8.0, "{area}");
    d.go("key E; type 3; key Enter");
    assert!(d.app().session().is_none() && d.volume() > 7000.0, "{}", d.volume());
}

#[test]
fn a_picture_stays_with_the_file() {
    let mut d = picture("bring-keep");
    d.go("click Much; key Enter; wait 200");
    let w = d.app().work().unwrap();
    let mut all = app_doc::Project::new("Kept");
    all.add(app_doc::file::What::Part(w.part.clone()));
    let back = app_doc::Project::read(&all.write()).unwrap();
    let Some(Does::Image(q)) = back.items[0].part().unwrap().steps.first().map(|s| &s.does) else { panic!("no picture") };
    assert_eq!((q.size, q.clear, q.on.clone(), q.data.len()), ((600, 400), 80, On::Top, image(&d).data.len()));
    // picked on the stage, opened with a double click, and gone with Del
    let p = spot(&d, 50.0, 50.0);
    d.go(&format!("click {p}"));
    assert!(d.says("Trace it") && d.says("Draw over it"), "the picture is not picked");
    d.go(&format!("double {p}"));
    assert!(d.app().work().unwrap().tool.is_some());
    d.go("key Esc; wait 100");
    let p = spot(&d, 50.0, 50.0);
    d.go(&format!("click {p}; key Del"));
    assert!(d.app().work().unwrap().part.steps.is_empty());
}

#[test]
fn a_mesh_becomes_a_solid_with_a_round_hole() {
    let mut d = Desk::new("bring-mesh");
    bring_plate(&mut d, false);
    assert!(d.says("7, 1 of them round") && reads(&d, "1 gap was closed.") && d.says("40 × 20 × 5 mm"), "{}", d.told());
    no_words_are_cut(&mut d, "a mesh", "Only flat");
    let v = d.volume();
    assert!((v - (800.0 - HOLE) * 5.0).abs() < 1e-3, "{v}");
    // in inches everything is as much larger
    d.go("click inch");
    until(&mut d, "inches", |d| d.app().meshes.busy.is_none());
    d.s.rest().unwrap();
    assert!(d.says("1,016 × 508 × 127 mm") || d.says("1\u{202f}016 × 508 × 127 mm") || d.says("1016 × 508 × 127 mm"), "the size is not told");
    assert!((d.volume() / v / 25.4f64.powi(3) - 1.0).abs() < 1e-6, "{}", d.volume());
    // back in one step, and the card with it
    d.go("key Ctrl Z");
    assert!((d.volume() - v).abs() < 1e-3 && d.says("40 × 20 × 5 mm"));
    // flat faces hold a little more than the round hole leaves
    d.go("click Only flat");
    until(&mut d, "flat faces", |d| d.app().meshes.busy.is_none());
    d.s.rest().unwrap();
    assert!(d.says("54") && d.volume() > v + 0.5, "{}", d.volume());
    // it is a part like any other one: the next step stands on it
    d.go("click Round and flat");
    until(&mut d, "round faces", |d| d.app().meshes.busy.is_none());
    d.s.rest().unwrap();
    d.go("key Esc; key F").hit(20.0, 0.0, 5.0).go("type 1; key Enter; wait 200");
    assert!(d.app().work().unwrap().part.steps.len() == 2 && d.volume() < v - 1.0, "{} {}", d.volume(), d.told());
}

#[test]
fn a_mesh_without_an_inside_stays_one() {
    let mut d = Desk::new("bring-skin");
    let p = file(&d, "paper.stl", b"solid p\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 9 0 0\nvertex 0 9 0\nendloop\nendfacet\nendsolid p\n");
    d.s.f.app.open_path(p);
    until(&mut d, "the card of the mesh", |d| d.says("Triangles"));
    d.s.rest().unwrap();
    assert!(d.says("Mesh") && reads(&d, "This is very small"), "{}", d.told());
    assert!(d.volume().abs() < 1e-9 && !d.app().work().unwrap().bodies().is_empty(), "{}", d.told());
    assert!(d.app().work().unwrap().shown[0].solid.body.mesh().is_some());
    d.go("click Solid");
    until(&mut d, "a surface", |d| d.app().work().unwrap().shown.first().is_some_and(|s| s.solid.body.mesh().is_none()) && reads(d, "it is a surface"));
    assert!(d.volume().abs() < 1e-9, "{}", d.told());
    // what is broken is refused, and nothing changes
    let p = file(&d, "broken.3mf", b"not a zip");
    d.s.f.app.open_path(p);
    until(&mut d, "the answer", |d| d.told().contains("broken.3mf"));
    assert!(d.app().work().unwrap().part.steps.len() == 1);
}

#[test]
fn a_picture_dropped_on_a_sketch_lies_on_its_plane() {
    let mut d = Desk::sketch("bring-on-sketch");
    d.go("key R").click(0.0, 0.0).go("type 30; key Tab; type 20; key Enter; key Esc");
    let p = file(&d, "scan.jpg", &scan());
    d.s.f.app.open_path(p);
    until(&mut d, "the card of the picture", |d| d.says("True size"));
    d.go("key Enter; wait 200");
    // back in the sketch it was called from
    assert!(d.app().session().is_some(), "the sketch is closed");
    assert_eq!(d.app().session().unwrap().sk.entities().len(), 4);
}
