//! Whole parts, from the question to steps that can be changed.
use app_doc::steps::*;
use app_doc::trial::{Case, Comes, Grip, Hold, Load, Push, Way};
use app_doc::{Face, Part};
use app_engine::{Engine, Order};
use app_lighter::{Found, Made, No, Wish, lighter, once};

fn block(w: f64, l: f64, h: f64, x: f64, y: f64) -> Does { Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), x: x.into(), y: y.into(), ..Default::default() }) }
fn hole(at: &[[f64; 2]], d: f64, on: On) -> Does { Does::Hole(Hole { on, spots: at.iter().map(|p| Spot { x: p[0].into(), y: p[1].into() }).collect(), fit: Fit::Plain, head: Head::None, d: d.into(), ..Default::default() }) }
/// The faces of the part that lie where `f` says.
fn faces(p: &Part, f: impl Fn([f64; 3], &kern_occt::show::ShownFace) -> bool) -> Vec<Face> {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, app_engine::Is::Fine, "{}", s.name); }
    let s = e.seen(&b.bodies[0], app_engine::fine_for(100.0)).unwrap();
    b.bodies[0].faces.iter().zip(&s.faces).filter(|(n, q)| f(n.near, q)).map(|q| *q.0).collect()
}
fn bore(q: &kern_occt::show::ShownFace, x: f64, y: f64) -> bool { matches!(q.sits, kern_occt::show::Sits::Cylinder { o, .. } if q.hollow && (o.x - x).abs() < 0.01 && (o.y - y).abs() < 0.01) }
fn load(id: u32, faces: Vec<Face>, size: f64, way: Way) -> Load { Load { id, faces, push: Push::Force, size, way, even: false } }
/// A picture of it from where the most of it is seen.
fn draw(p: &Part, at: &std::path::Path) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    let s = e.seen(&b.bodies[0], app_engine::fine_for(100.0)).unwrap();
    // from the front, right and above
    let (ex, ey, ez) = match std::env::var("VIEW").as_deref() { Ok("top") => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), Ok("side") => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]), Ok("front") => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]), _ => ([0.87, 0.5, 0.0], [-0.32, 0.56, 0.77], [0.38, -0.66, 0.64]) };
    let to = |p: [f32; 3], w: [f64; 3]| (0..3).map(|c| p[c] as f64 * w[c]).sum::<f64>();
    let mut l: Vec<(f64, String)> = s.mesh.tri.iter().filter_map(|t| {
        let c = t.map(|i| { let v = s.mesh.v[i as usize]; [v[0], v[1], v[2]] });
        let q = c.map(|p| [to(p, ex), -to(p, ey), to(p, ez)]);
        let turn = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if turn >= 0.0 { return None; }
        let (a, b): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| (c[1][k] - c[0][k]) as f64), std::array::from_fn(|k| (c[2][k] - c[0][k]) as f64));
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let light = ((n[2] * 0.85 - n[1] * 0.4 + n[0] * 0.25) / n.iter().map(|v| v * v).sum::<f64>().sqrt()).clamp(0.0, 1.0) * 130.0 + 90.0;
        Some((q.iter().map(|q| q[2]).sum(), format!("<path d='M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}z' fill='rgb({light:.0},{light:.0},{light:.0})' stroke='rgb({light:.0},{light:.0},{light:.0})' stroke-width='.1'/>", q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1])))
    }).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let r = s.mesh.v.iter().map(|v| (v[0] as f64).hypot(v[1] as f64).hypot(v[2] as f64)).fold(0.0, f64::max) * 1.05;
    std::fs::write(at, format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}'>{}</svg>", -r, -r, 2.0 * r, 2.0 * r, l.into_iter().map(|l| l.1).collect::<String>())).unwrap();
}
fn tell(name: &str, r: &Found) {
    println!("{name}: {:.1} g, holds {:.2}, moves {:.3}; bars of {} mm, rounds of {} mm", r.was.grams, r.was.holds, r.was.moves, r.wall, r.corner);
    for o in &r.offers { println!("  {:.1} g ({:.0} %), holds {:.2}, moves {:.3}, {} steps", o.grams, (o.grams / r.was.grams - 1.0) * 100.0, o.holds, o.moves, o.steps.len()); }
    if let Some(d) = std::env::var_os("OUT") { for (i, o) in r.offers.iter().enumerate() { let mut p = app_doc::Project::new(name); p.add(app_doc::What::Part(o.part.clone())); p.save_to(&std::path::Path::new(&d).join(format!("{name}-{i}.cad"))).unwrap(); draw(&o.part, &std::path::Path::new(&d).join(format!("{name}-{i}.svg"))); } }
}

/// A plate that is screwed down with two screws and pulled at a third hole.
fn bracket() -> Part {
    let mut p = Part::new("Bracket");
    p.add(block(120.0, 60.0, 8.0, 0.0, 0.0));
    let top = On::Face(faces(&p, |_, q| q.out.z > 0.9)[0]);
    p.add(hole(&[[-50.0, 20.0], [-50.0, -20.0]], 8.0, top.clone()));
    p.add(hole(&[[50.0, 0.0]], 10.0, top));
    let holds = faces(&p, |_, q| bore(q, -50.0, 20.0) || bore(q, -50.0, -20.0));
    let pin = faces(&p, |_, q| bore(q, 50.0, 0.0));
    assert_eq!((holds.len(), pin.len()), (2, 1));
    p.trial.holds = vec![Hold { id: 1, faces: holds, grip: Grip::Fixed }];
    p.trial.cases = vec![Case { id: 3, name: "Pull".into(), loads: vec![load(2, pin, 1500.0, Way::To([-90.0, 0.0]))], weight: false, comes: Comes::Once, often: 1e6 }];
    p
}
/// An L of two walls: screwed to a wall with the one, and something stands on the other.
fn angle() -> Part {
    let mut p = Part::new("Angle");
    p.add(block(80.0, 60.0, 6.0, 0.0, 0.0));
    p.add(block(6.0, 60.0, 70.0, -37.0, 0.0));
    let wall = On::Face(faces(&p, |_, q| q.out.x < -0.9)[0]);
    p.add(hole(&[[-20.0, 55.0], [20.0, 55.0], [-20.0, 20.0], [20.0, 20.0]], 6.0, wall));
    let top = On::Face(faces(&p, |n, q| q.out.z > 0.9 && n[2] < 10.0)[0]);
    p.add(hole(&[[25.0, 15.0], [25.0, -15.0]], 6.0, top));
    let holds = faces(&p, |n, q| matches!(q.sits, kern_occt::show::Sits::Cylinder { axis, .. } if axis.x.abs() > 0.9) && n[2] > 0.0);
    let pins = faces(&p, |_, q| matches!(q.sits, kern_occt::show::Sits::Cylinder { axis, .. } if axis.z.abs() > 0.9));
    assert_eq!((holds.len(), pins.len()), (4, 2));
    p.trial.holds = vec![Hold { id: 1, faces: holds, grip: Grip::Fixed }];
    p.trial.cases = vec![Case { id: 3, name: "Weight".into(), loads: vec![load(2, pins, 100.0, Way::To([0.0, -90.0]))], weight: false, comes: Comes::Once, often: 1e6 }];
    p
}
fn whole(name: &str, p: &Part, w: &Wish) -> Found {
    let t = std::time::Instant::now();
    let r = lighter(&Engine::default(), p, w, &mut |_| true).unwrap();
    tell(name, &r);
    println!("{:.1} s", t.elapsed().as_secs_f64());
    r
}
/// A file of your own, `FILE=part.cad`: only its shape with `SHARE`, or the whole search.
#[test]
fn a_file() {
    let Some(f) = std::env::var_os("FILE") else { return };
    let q = app_doc::Project::open(std::path::Path::new(&f)).unwrap();
    let p = q.items.iter().find_map(|i| i.part().cloned()).unwrap();
    let mut w = Wish::default();
    if std::env::var_os("SIDES").is_some() { w.made = Made::Sides; }
    if std::env::var_os("RIM").is_some() { w.outline = true; }
    w.want = p.trial.want;
    if let Ok(s) = std::env::var("SHARE") {
        let q = once(&Engine::default(), &p, &w, s.parse().unwrap()).unwrap();
        if let Some(d) = std::env::var_os("OUT") { draw(&q, &std::path::Path::new(&d).join("file.svg")); let mut f = app_doc::Project::new("file"); f.add(app_doc::What::Part(q)); f.save_to(&std::path::Path::new(&d).join("file.cad")).unwrap(); }
    } else { whole("file", &p, &w); }
}
/// Only the shapes, to look at: `SHARE=0.2 OUT=folder`.
#[test]
fn shapes() {
    let Some(d) = std::env::var_os("OUT") else { return };
    let share = std::env::var("SHARE").map_or(0.25, |s| s.parse().unwrap());
    for (name, p, w) in [("bracket", bracket(), Wish::default()), ("angle", angle(), Wish::default()), ("bridge", bridge(), Wish::default()), ("cantilever", cantilever(), Wish::default())] {
        if std::env::var("ONLY").is_ok_and(|o| o != name) { continue; }
        let mut f = app_doc::Project::new(name); f.add(app_doc::What::Part(p.clone())); f.save_to(&std::path::Path::new(&d).join(format!("{name}-was.cad"))).unwrap();
        let q = once(&Engine::default(), &p, &w, share).unwrap();
        draw(&q, &std::path::Path::new(&d).join(format!("{name}.svg")));
        let mut f = app_doc::Project::new(name); f.add(app_doc::What::Part(q)); f.save_to(&std::path::Path::new(&d).join(format!("{name}.cad"))).unwrap();
    }
}

/// A plate with holes that hold it, and one that is pulled down.
fn plate(name: &str, size: [f64; 2], held: &[[f64; 2]], pulled: [f64; 2], force: f64) -> Part {
    let mut p = Part::new(name);
    p.add(block(size[0], size[1], 8.0, 0.0, 0.0));
    let top = On::Face(faces(&p, |_, q| q.out.z > 0.9)[0]);
    p.add(hole(held, 8.0, top.clone()));
    p.add(hole(&[pulled], 10.0, top));
    let holds = faces(&p, |_, q| held.iter().any(|h| bore(q, h[0], h[1])));
    let pin = faces(&p, |_, q| bore(q, pulled[0], pulled[1]));
    assert_eq!((holds.len(), pin.len()), (held.len(), 1));
    p.trial.holds = vec![Hold { id: 1, faces: holds, grip: Grip::Fixed }];
    p.trial.cases = vec![Case { id: 3, name: "Pull".into(), loads: vec![load(2, pin, force, Way::To([-90.0, 0.0]))], weight: false, comes: Comes::Once, often: 1e6 }];
    p
}
fn bridge() -> Part { plate("Bridge", [140.0, 80.0], &[[-60.0, -32.0], [60.0, -32.0]], [0.0, -32.0], 1500.0) }
fn cantilever() -> Part { plate("Cantilever", [140.0, 80.0], &[[-60.0, -32.0], [-60.0, 0.0], [-60.0, 32.0]], [60.0, 0.0], 1500.0) }
/// The three of the books as real parts. Each answer is the one of the page Strength and heat for the part that came out.
fn good(r: &Found, less: f64) {
    assert!(r.offers.len() >= 2 && r.offers[0].grams < less * r.was.grams, "{} {}", r.offers.len(), r.offers[0].grams);
    for (i, o) in r.offers.iter().enumerate() {
        assert!(o.holds >= 2.0 && o.grams < r.was.grams && o.answers.len() == o.part.trial.cases.len());
        if i > 0 { let q = &r.offers[i - 1]; assert!(o.grams > q.grams && (o.holds > q.holds || o.moves < q.moves)); }
        // one solid out of steps that all work, and drawn with lines and arcs instead of thousands of points
        let b = Engine::default().build(&o.part, &Order::default()).unwrap();
        assert!(b.bodies.len() == 1 && b.steps.iter().all(|s| s.is == app_engine::Is::Fine));
        assert!(b.bodies[0].faces.len() < 150, "{}", b.bodies[0].faces.len());
    }
}
#[test]
fn a_bracket() { good(&whole("bracket", &bracket(), &Wish::default()), 0.4); }
#[test]
fn a_bridge() { good(&whole("bridge", &bridge(), &Wish::default()), 0.5); }
#[test]
fn a_cantilever() { good(&whole("cantilever", &cantilever(), &Wish::default()), 0.5); }
#[test]
fn an_angle() {
    let mut p = angle();
    p.trial.finely = app_doc::trial::Finely::Quick;
    good(&whole("angle", &p, &Wish::default()), 0.4);
}

/// Volume and size of what the steps make, which has to be one solid.
fn solid(p: &Part) -> (f64, [f64; 3]) {
    let b = Engine::default().build(p, &Order::default()).unwrap();
    assert!(b.bodies.len() == 1 && b.steps.iter().all(|s| s.is == app_engine::Is::Fine), "{} bodies", b.bodies.len());
    let s = b.bodies[0].body.bounds().unwrap().size();
    (b.bodies[0].body.mass().unwrap().volume, [s.x, s.y, s.z])
}
/// What nobody can answer is said in words of its own, and at once.
#[test]
fn a_wrong_question_says_why() {
    let ask = |p: &Part| lighter(&Engine::default(), p, &Wish::default(), &mut |_| true).map(|r| r.offers.len());
    let mut p = bracket();
    p.trial.cases.clear();
    assert!(matches!(ask(&p), Err(No::Lacks(_))), "nothing pulls");
    let mut p = bracket();
    p.trial.holds.clear();
    assert!(matches!(ask(&p), Err(No::Lacks(_))), "nothing holds");
    let mut p = bracket();
    p.trial.finely = app_doc::trial::Finely::Quick;
    p.trial.cases[0].loads[0].size = 60_000.0;
    assert!(matches!(ask(&p), Err(No::Weak(h)) if h < 2.0), "too weak as it is");
    let mut p = bracket();
    let far = p.add(block(10.0, 10.0, 10.0, 200.0, 0.0));
    if let Does::Simple(s) = &mut p.step_mut(far).unwrap().does { s.result = Blend::New; }
    assert_eq!(ask(&p), Err(No::Many));
    assert_eq!(ask(&Part::new("Empty")), Err(No::Nothing));
    let mut n = 0;
    assert!(matches!(lighter(&Engine::default(), &bracket(), &Wish::default(), &mut |_| { n += 1; n < 4 }), Err(No::Stopped)));
}
/// The outside stays if that is wished, and so do the holes and other faces.
#[test]
fn what_has_to_stay_stays() {
    let (p, e) = (bracket(), Engine::default());
    let (was, size) = solid(&p);
    let q = once(&e, &p, &Wish { outline: true, ..Default::default() }, 0.3).unwrap();
    let (v, s) = solid(&q);
    assert!(v < 0.75 * was && (0..3).all(|c| (s[c] - size[c]).abs() < 1e-6), "{v} of {was}, {s:?}");
    let sides = faces(&q, |n, f| f.out.z.abs() < 0.1 && (n[0].abs() > 59.9 || n[1].abs() > 29.9));
    assert_eq!(sides.len(), 4, "a cut goes through the outside");
    // a face that is kept: the long side at the back
    let back = faces(&p, |_, f| f.out.y > 0.9);
    let q = once(&e, &p, &Wish { keep: back, ..Default::default() }, 0.3).unwrap();
    let k = faces(&q, |n, f| f.out.y > 0.9 && n[1] > 29.9);
    let s = e.seen(&e.build(&q, &Order::default()).unwrap().bodies[0], app_engine::fine_for(100.0)).unwrap();
    let long = s.mesh.v.iter().filter(|v| v[1] > 29.9).fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v[0]), r.1.max(v[0])));
    assert!(k.len() == 1 && long.1 - long.0 > 119.9, "{k:?} {long:?}");
}
/// Two loads at different times and the weight: every one counts, so more stays than for the first alone.
#[test]
fn every_load_case_counts() {
    let mut p = bracket();
    p.trial.finely = app_doc::trial::Finely::Quick;
    let mut l = p.trial.cases[0].loads[0].clone();
    l.id = 5;
    l.way = Way::To([0.0, 0.0]);
    p.trial.cases.push(Case { id: 6, name: "Sideways".into(), loads: vec![l], weight: true, comes: Comes::Once, often: 1e6 });
    let r = whole("two", &p, &Wish::default());
    good(&r, 0.6);
    for o in &r.offers { for a in &o.answers { assert!(a.strain.as_ref().unwrap().holds >= 2.0); } }
}
/// It may move only so far: the answer keeps to it.
#[test]
fn it_moves_no_further_than_wished() {
    let mut p = bracket();
    p.trial.finely = app_doc::trial::Finely::Quick;
    let r = whole("stiff", &p, &Wish { most: Some(0.12), ..Default::default() });
    assert!(r.offers.iter().all(|o| o.moves <= 0.12 && o.holds >= 2.0) && r.offers[0].grams < 0.8 * r.was.grams);
}
/// Cut from all sides it still is one solid that holds together.
#[test]
fn from_all_sides() {
    let p = angle();
    let q = once(&Engine::default(), &p, &Wish { made: Made::Sides, ..Default::default() }, 0.4).unwrap();
    assert!(solid(&q).0 < 0.9 * solid(&p).0);
}
/// A thin sheet that stands on its edge with something on it: it never breaks, it buckles, and that decides how much may go.
#[test]
fn a_thin_sheet_does_not_buckle() {
    let sheet = |force: f64| { let mut p = plate("Sheet", [100.0, 100.0], &[[-40.0, -42.0], [40.0, -42.0]], [0.0, 42.0], force); let Does::Simple(s) = &mut std::sync::Arc::make_mut(&mut p.steps[0]).does else { panic!() }; s.h = 2.0.into(); p };
    let r = whole("sheet", &sheet(250.0), &Wish::default());
    println!("buckles at {:.2}, then {:.2?}", r.was.buckles, r.offers.iter().map(|o| o.buckles).collect::<Vec<_>>());
    assert!(r.was.buckles.is_finite() && r.was.buckles < r.was.answers[0].strain.as_ref().unwrap().holds);
    for o in &r.offers { assert!(o.buckles >= 3.0 && o.holds >= 2.0 && o.grams < r.was.grams, "{:.1} g buckles at {:.2}", o.grams, o.buckles); }
    // more load: as it is it holds more than twice over, but it is too near to buckling to take anything away
    let more = 250.0 * r.was.buckles / 2.5;
    assert!(matches!(lighter(&Engine::default(), &sheet(more), &Wish::default(), &mut |_| true), Err(No::Thin(_))));
}
