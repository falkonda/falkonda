//! Rounds whose radius changes along the edge: in a part, in its script, and when they do not fit.
use app_doc::names::Side;
use app_doc::steps::*;
use app_doc::{Part, Project};
use app_engine::script::{Said, read, write};
use app_engine::{Built, Engine, Is, Order, pick_edge};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::{Options, Runner};
use std::f64::consts::PI;

const AREA: f64 = 1.0 - PI / 4.0;

fn block(q: &mut Part, w: f64, l: f64, h: f64) -> u32 { q.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: h.into(), ..Default::default() })) }
fn edges(b: &Built, f: impl Fn(kern_math::Vec3) -> bool) -> Vec<Pick> { let s = &b.bodies[0]; s.body.edges().unwrap().iter().enumerate().filter(|e| f(e.1.mid)).filter_map(|e| pick_edge(s, e.0)).collect() }
fn built(p: &Part) -> Built { Engine::default().build(p, &Order::default()).unwrap() }
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 2e-6 * b.abs().max(1.0), "{a} instead of {b}"); }
/// Builds it, and holds the shape against that of its script, of the script read again line by line, and of its file.
#[track_caller]
fn fine(p: &Part) -> Built {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{} ({:?})", s.name, s.does); }
    for s in &b.bodies { let c = Occt.check(&s.body).unwrap(); assert!(c.is_empty(), "{c:?}"); }
    let text = write(&e, p, &b).text();
    let r = Runner::new(Occt).run(&text, &Options::default());
    assert!(r.ok(), "{text}\n{r}");
    near(r.bodies.iter().flat_map(|x| x.1.iter()).map(|b| Occt.mass(b).unwrap().volume).sum(), volume(&b));
    let mut all = Project::new("t");
    all.add(app_doc::What::Part(p.clone()));
    let t = all.write();
    assert_eq!(Project::read(&t).unwrap(), all, "{t}");
    b
}
fn sum(f: impl Fn(f64) -> f64) -> f64 { const N: usize = 20000; (0..N).map(|i| f((i as f64 + 0.5) / N as f64)).sum::<f64>() / N as f64 }
fn why(p: &Part) -> String { let b = built(p); let Is::Fails(f) = &b.steps.last().unwrap().is else { panic!("it works") }; f.why.english().to_string() }

#[test]
fn along_an_edge() {
    let mut p = Part::new("t");
    p.params.push(app_doc::Param { id: "half".into(), v: 50.0.into(), ..Default::default() });
    block(&mut p, 60.0, 40.0, 20.0);
    let at = edges(&built(&p), |m| m.z > 19.0 && m.y < -19.0);
    let round = |to: f64, by: Vec<Width>, soft: bool| Round { at: at.clone(), r: 2.0.into(), smooth: false, ends: false, vary: Some(Vary { to: to.into(), by, soft }) };
    let made = |r: Round| { let mut q = p.clone(); q.add(Does::Round(r)); volume(&fine(&q)) };
    near(made(round(8.0, vec![], false)), 48000.0 - AREA * 60.0 * sum(|x| (2.0 + 6.0 * x).powi(2)));
    near(made(round(8.0, vec![], true)), 48000.0 - AREA * 60.0 * sum(|x| (2.0 + 6.0 * x * x * (3.0 - 2.0 * x)).powi(2)));
    // the places may stand in any order, and a parameter can say where
    let by = vec![Width { at: 75.0.into(), r: 3.0.into() }, Width { at: "half".into(), r: 6.0.into() }];
    let line = |x: f64| if x < 0.5 { 2.0 + 8.0 * x } else if x < 0.75 { 6.0 - 12.0 * (x - 0.5) } else { 3.0 + 4.0 * (x - 0.75) };
    near(made(round(4.0, by, false)), 48000.0 - AREA * 60.0 * sum(|x| line(x).powi(2)));
}

#[test]
fn around_a_rim_and_over_corners() {
    let mut p = Part::new("t");
    let a = block(&mut p, 60.0, 40.0, 20.0);
    let up = edges(&built(&p), |m| (m.z - 10.0).abs() < 1e-6);
    p.add(Does::Round(Round { at: up, r: 10.0.into(), ..Default::default() }));
    let top = *fine(&p).bodies[0].faces.iter().find(|f| f.step == a && f.side == Side::End(1)).unwrap();
    let plain = volume(&built(&p));
    // what is at the end does not count here, so it does not have to be told either
    let mut q = p.clone();
    q.add(Does::Round(Round { at: vec![Pick::Face(top)], r: 2.0.into(), smooth: false, ends: false, vary: Some(Vary { to: 7.0.into(), by: vec![Width { at: 50.0.into(), r: 5.0.into() }], soft: true }) }));
    let lost = plain - volume(&fine(&q));
    let two = |r: f64| { let mut q = p.clone(); q.add(Does::Round(Round { at: vec![Pick::Face(top)], r: r.into(), ..Default::default() })); plain - volume(&fine(&q)) };
    assert!(two(2.0) < lost && lost < two(5.0), "{lost}");
}

#[test]
fn what_does_not_fit_says_so() {
    let mut p = Part::new("t");
    block(&mut p, 60.0, 40.0, 20.0);
    let at = edges(&built(&p), |m| m.z > 19.0 && m.y < -19.0);
    let with = |r: f64, to: f64, by: &[(f64, f64)]| { let mut q = p.clone(); q.add(Does::Round(Round { at: at.clone(), r: r.into(), smooth: false, ends: false, vary: Some(Vary { to: to.into(), by: by.iter().map(|b| Width { at: b.0.into(), r: b.1.into() }).collect(), soft: false }) })); why(&q) };
    assert_eq!(with(2.0, 30.0, &[]), "This is too wide here. With the same proportions the widest place can have about 19 mm");
    assert_eq!(with(2.0, 0.0, &[]), "The size has to be more than zero");
    assert!(with(2.0, 3.0, &[(100.0, 4.0)]).contains("between the ends"));
    assert_eq!(with(2.0, 3.0, &[(40.0, 4.0), (40.0, 5.0)]), "Two radii stand at 40 percent");
}

#[test]
fn typed_as_a_line() {
    let eng = Engine::default();
    let say = |lines: &[&str]| -> Result<Part, String> {
        let mut p = Part::new("t");
        for l in lines { let b = eng.build(&p, &Order::default()).unwrap(); let Said::Part { part, .. } = read(&eng, &p, &b, &write(&eng, &p, &b), l)? else { panic!() }; p = *part; }
        Ok(p)
    };
    let vary = |l: &str| say(&["b=box(60,40,20)", l]).map(|p| { fine(&p); let Some(Does::Round(Round { r, vary: Some(v), .. })) = p.steps.last().map(|s| s.does.clone()) else { panic!("{l}") }; (r.0, v.to.0, v.by.iter().map(|w| (w.at.0.clone(), w.r.0.clone())).collect::<Vec<_>>(), v.soft) });
    let w = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(vary("b.fillet(2,top and front,to=6)").unwrap(), ("2".into(), "6".into(), vec![], false));
    assert_eq!(vary("b.fillet(2,top and front,to=[6,3],ease=True)").unwrap(), ("2".into(), "3".into(), vec![w("50", "6")], true));
    assert_eq!(vary("b.fillet(2,top and front,to=[[0.3,5]])").unwrap(), ("2".into(), "5".into(), vec![w("30", "5")], false));
    assert_eq!(vary("b.fillet(2,top and front,to=[[30/100,5],[1,2]])").unwrap(), ("2".into(), "2".into(), vec![w("30", "5")], false));
    assert!(vary("b.fillet(2,Z,to=[[0.5,3],[0.2,4]])").unwrap_err().contains("go up from 0 to 1"));
    assert!(vary("b.fillet(2,Z,ease=True)").unwrap_err().contains("radius that changes"));
    assert!(vary("b.fillet(2,Z,to=3,smooth=True)").unwrap_err().contains("cannot change its size"));
}
