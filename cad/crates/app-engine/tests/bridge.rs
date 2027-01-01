//! Bridges: from the end of one curve to that of another, of every kind, what is led along them, and what is said when they do not work.
use app_doc::steps::*;
use app_doc::{Edge, Part, Project};
use app_engine::script::write;
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::kernel::{Path, Seg3};
use kern_script::{Kernel, Options, Runner};

fn at(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn sketch(p: &mut Part, on: On, f: impl FnOnce(&mut Paper)) -> u32 { let mut s = Paper::new(); f(&mut s); p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() })) }
fn pipe(p: &mut Part, on: On, d: f64, h: f64, result: Blend) -> u32 { p.add(Does::Simple(Simple { on, shape: Outline::Circle, d: d.into(), h: h.into(), to: To::Both, result, ..Default::default() })) }
fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }
fn way(b: &Built, id: u32) -> Path { b.step(id).unwrap().did.way.clone().unwrap() }
fn places(p: &Path) -> Vec<Vec3> {
    p.segs.iter().flat_map(|s| match s { Seg3::Line { a, b } => vec![*a, *b], Seg3::Arc { a, mid, b } => vec![*a, *mid, *b], Seg3::Nurbs(c) => c.points(16), _ => panic!("{s:?}") }).collect()
}
/// Builds it, and holds it against its script and its file.
#[track_caller]
fn fine(p: &Part) -> (Built, String) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let text = write(&e, p, &b).text();
    let r = Runner::new(Occt).run(&text, &Options::default());
    if !b.bodies.is_empty() { assert!(r.ok(), "{text}\n{r}"); }
    let sum = |l: Vec<f64>| l.iter().sum::<f64>();
    let ours = sum(b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).collect());
    let theirs = sum(r.bodies.iter().flat_map(|x| x.1.iter()).map(|b| Occt.mass(b).unwrap().volume).collect());
    assert!((ours - theirs).abs() < 1e-6 * ours.max(1.0), "{ours} {theirs}\n{text}");
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    (b, text)
}
fn line(of: u32, line: u32, last: bool) -> Tip { Tip { of, line, last, ..Default::default() } }
fn bow(of: u32, last: bool) -> Tip { line(of, 0, last) }
fn on(edge: Edge, last: bool) -> Tip { Tip { edge: Some(edge), last, ..Default::default() } }
fn over(p: &mut Part, a: Tip, b: Tip) -> u32 { p.add(Does::Bridge(Bridge { a, b, whole: false })) }
fn wire(p: &mut Part, along: u32, d: f64) { p.add(Does::Sweep(Sweep { along, wire: Some(d.into()), result: Blend::New, ..Default::default() })); }
fn ends(b: &Built, id: u32) -> Vec<(Vec3, Vec3)> { b.step(id).unwrap().did.ends.clone() }
/// How it goes at its two ends, from places close to each other.
fn goes(p: &Path) -> [Vec3; 2] {
    let Seg3::Nurbs(c) = &p.segs[0] else { panic!("{p:?}") };
    let (a, b) = c.domain();
    [(c.at(a + 1e-6) - c.at(a)).normalized().unwrap(), (c.at(b) - c.at(b - 1e-6)).normalized().unwrap()]
}

#[test]
fn two_lines_of_two_sketches() {
    let mut p = Part::new("t");
    let (mut l, mut m) = (0, 0);
    let a = sketch(&mut p, On::Top, |s| l = s.line([-40.0, 0.0], [-10.0, 0.0]).unwrap().number());
    let b = sketch(&mut p, On::Right, |s| m = s.line([25.0, 20.0], [25.0, 60.0]).unwrap().number());
    let c = over(&mut p, line(a, l, true), line(b, m, false));
    wire(&mut p, c, 3.0);
    let (b, text) = fine(&p);
    assert!(text.contains("# Bridge curve: from the end of Sketch to that of Sketch 2"), "{text}");
    let w = way(&b, c);
    let e = ends(&b, c);
    assert!(e[0].0.dist(Vec3::new(-10.0, 0.0, 0.0)) < 1e-9 && e[0].1.dist(Vec3::X) < 1e-9, "{e:?}");
    let g = goes(&w);
    assert!(g[0].dist(e[0].1) < 1e-4 && g[1].dist(-e[1].1) < 1e-4, "{g:?} {e:?}");
}

#[test]
fn a_straight_gap_is_filled_with_a_line() {
    let mut p = Part::new("t");
    let (mut l, mut m) = (0, 0);
    let a = sketch(&mut p, On::Top, |s| { l = s.line([0.0, 0.0], [10.0, 0.0]).unwrap().number(); m = s.line([40.0, 0.0], [25.0, 0.0]).unwrap().number(); });
    let c = over(&mut p, line(a, l, true), line(a, m, true));
    let b = built(&p);
    assert!(matches!(way(&b, c).segs[..], [Seg3::Line { a, b }] if a.dist(Vec3::new(10.0, 0.0, 0.0)) < 1e-9 && b.dist(Vec3::new(25.0, 0.0, 0.0)) < 1e-9));
}

#[test]
fn all_three_are_one_way_with_the_lines_that_lead_there() {
    let mut p = Part::new("t");
    let (mut l, mut m) = (0, 0);
    // the first is two lines, of which only the last one is picked
    let a = sketch(&mut p, On::Top, |s| { let k = s.line([-40.0, 20.0], [-40.0, 0.0]).unwrap(); let _ = k; l = s.line([-10.0, 0.0], [-40.0, 0.0]).unwrap().number(); });
    let q = sketch(&mut p, On::Top, |s| m = s.line([20.0, 30.0], [50.0, 30.0]).unwrap().number());
    let c = p.add(Does::Bridge(Bridge { a: line(a, l, false), b: line(q, m, false), whole: true }));
    let b = built(&p);
    let w = way(&b, c);
    assert_eq!(w.segs.len(), 4, "{w:?}");
    let l = places(&w);
    assert!(l[0].dist(Vec3::new(-40.0, 20.0, 0.0)) < 1e-9 && l[l.len() - 1].dist(Vec3::new(50.0, 30.0, 0.0)) < 1e-9, "{l:?}");
}

#[test]
fn a_spring_gets_its_straight_ends() {
    let mut p = Part::new("t");
    let s = p.add(Does::Curve(Curve { how: Bow::Helix, d: 20.0.into(), pitch: 8.0.into(), h: 40.0.into(), ..Default::default() }));
    let mut l = 0;
    let k = sketch(&mut p, On::Right, |s| l = s.line([0.0, 60.0], [0.0, 80.0]).unwrap().number());
    let c = p.add(Does::Bridge(Bridge { a: bow(s, true), b: line(k, l, false), whole: true }));
    wire(&mut p, c, 2.0);
    let (b, _) = fine(&p);
    let w = way(&b, c);
    assert!(matches!(w.segs[..], [Seg3::Nurbs(_), Seg3::Nurbs(_), Seg3::Line { .. }]), "{w:?}");
    // and from below, where the spring runs the other way
    let mut l = 0;
    let k = sketch(&mut p, On::Right, |s| l = s.line([0.0, -40.0], [0.0, -20.0]).unwrap().number());
    let d = p.add(Does::Bridge(Bridge { a: line(k, l, true), b: bow(c, false), whole: true }));
    wire(&mut p, d, 2.0);
    let (b, _) = fine(&p);
    assert_eq!(way(&b, d).segs.len(), 5);
}

#[test]
fn an_open_curve_closes_with_itself() {
    let mut p = Part::new("t");
    let mut l = 0;
    let a = sketch(&mut p, On::Top, |s| l = s.arc([0.0, 0.0], [20.0, 0.0], [0.0, 20.0]).unwrap().number());
    let c = p.add(Does::Bridge(Bridge { a: line(a, l, true), b: line(a, l, false), whole: true }));
    wire(&mut p, c, 3.0);
    let (b, _) = fine(&p);
    let w = way(&b, c);
    assert_eq!(w.segs.len(), 2, "{w:?}");
    let l = places(&w);
    assert!(l[0].dist(l[l.len() - 1]) < 1e-9);
    // it is three quarters of the same circle, nearly
    for q in &l { assert!((q.norm() - 20.0).abs() < 4.0, "{q:?}"); }
}

#[test]
fn edges_of_two_blocks() {
    let mut p = Part::new("t");
    for x in [0.0, 60.0] { p.add(Does::Simple(Simple { x: x.into(), w: 20.0.into(), l: 20.0.into(), h: (10.0 + x / 4.0).into(), result: Blend::New, ..Default::default() })); }
    let b = built(&p);
    // the edges on top that run along x, in front
    let pick = |k: usize| { let s = &b.bodies[k]; let top = 10.0 + 15.0 * k as f64; let e = s.body.edges().unwrap(); let e = e.iter().find(|e| (e.mid.z - top).abs() < 1e-6 && (e.mid.y + 10.0).abs() < 1e-6).unwrap(); let i = s.body.edges().unwrap().iter().position(|q| q.mid.dist(e.mid) < 1e-9).unwrap(); (Edge::new(s.faces[e.faces[0]], s.faces[e.faces[1]], [e.mid.x, e.mid.y, e.mid.z]), app_engine::ends(&s.body, i).unwrap()) };
    let ((e, u), (f, v)) = (pick(0), pick(1));
    let c = over(&mut p, on(e, u[1].x > u[0].x), on(f, v[1].x < v[0].x));
    wire(&mut p, c, 2.0);
    let (b, _) = fine(&p);
    let l = places(&way(&b, c));
    assert!(l[0].dist(Vec3::new(10.0, -10.0, 10.0)) < 1e-6 && l[l.len() - 1].dist(Vec3::new(50.0, -10.0, 25.0)) < 1e-6, "{l:?}");
    // it leaves both along the edge
    let g = goes(&way(&b, c));
    assert!(g[0].dist(Vec3::X) < 1e-4 && g[1].dist(Vec3::X) < 1e-4, "{g:?}");
}

#[test]
fn what_does_not_work_says_why() {
    let mut p = Part::new("t");
    let (mut l, mut r) = (0, 0);
    let a = sketch(&mut p, On::Top, |s| { l = s.line([0.0, 0.0], [10.0, 0.0]).unwrap().number(); r = s.circle([50.0, 0.0], 5.0).unwrap().number(); });
    let mut say = |a: Tip, b: Tip| { let id = over(&mut p, a, b); let s = why(&p); p.steps.retain(|s| s.id != id); p.now = p.steps.len(); s };
    assert_eq!(say(line(a, l, true), Tip::default()), "Pick the second end: a line of a sketch, an edge or a curve, near where it stops");
    assert_eq!(say(line(a, l, true), line(a, l, true)), "Both are the same end. Pick another one for the second");
    assert_eq!(say(line(a, r, true), line(a, l, true)), "The first line goes all the way round, so it has no end");
    assert_eq!(say(line(a, 999, true), line(a, l, true)), "The first line is gone");
    assert!(say(Tip { pull: 5000.0.into(), ..line(a, l, true) }, line(a, l, false)).starts_with("So much pull"));
}
