//! Rounds whose radius changes along the edge, at the desk.
use crate::num::N;
use crate::tools::grips;
use crate::walk::Desk;
use app_doc::At;
use app_doc::steps::*;
use std::f64::consts::PI;

const AREA: f64 = 1.0 - PI / 4.0;
fn sum(f: impl Fn(f64) -> f64) -> f64 { const N: usize = 20000; (0..N).map(|i| f((i as f64 + 0.5) / N as f64)).sum::<f64>() / N as f64 }

impl Desk {
    fn vary(&self) -> (String, String, Vec<(String, String)>, bool) {
        let Some(Does::Round(Round { r, vary: Some(v), .. })) = self.app().work().unwrap().part.steps.last().map(|s| &s.does) else { panic!("the radius does not change: {}", self.told()) };
        (r.0.clone(), v.to.0.clone(), v.by.iter().map(|w| (w.at.0.clone(), w.r.0.clone())).collect(), v.soft)
    }
    /// What the round takes from a block of 60 by 40 by 20.
    #[track_caller]
    fn loses(&self, v: f64) { let is = 48000.0 - self.volume(); assert!((is - v).abs() < 0.05, "{is} instead of {v}, said: {}", self.told()); }
}
fn some(l: &[(&str, &str)]) -> Vec<(String, String)> { l.iter().map(|x| (x.0.into(), x.1.into())).collect() }

#[test]
fn from_one_end_to_the_other() {
    let mut d = Desk::block("vary", 60.0, 40.0, 20.0);
    d.hit(0.0, -20.0, 20.0).go("key F; type 8; click Changing");
    assert_eq!(d.vary(), ("8".into(), "4".into(), vec![], true), "{}", d.told());
    let soft = |x: f64| x * x * (3.0 - 2.0 * x);
    // on the front edge the start is at the left
    d.loses(AREA * 60.0 * sum(|x| (8.0 - 4.0 * soft(x)).powi(2)));
    d.go("click Soft changes");
    d.loses(AREA * 60.0 * sum(|x| (8.0 - 4.0 * x).powi(2)));
    let l = grips(d.app());
    assert!(l.len() == 2 && l[0].at.x < -29.0 && l[1].at.x > 29.0 && l.iter().all(|g| g.dir.z > 0.7 && g.dir.y < -0.7), "{l:?}");
    // one more lies on the line there was, so nothing changes until it gets another size
    d.go("click One more radius");
    assert_eq!(d.vary().2, some(&[("50", "6")]));
    d.loses(AREA * 60.0 * sum(|x| (8.0 - 4.0 * x).powi(2)));
    let l = grips(d.app());
    assert!(l.len() == 4 && l[2].at.x.abs() < 1e-6 && (l[3].dir.x - 1.0).abs() < 1e-9 && matches!(&l[3].n, N::Doc(At::Step(_, Key("at", 0)))) && (l[3].gain - 100.0 / 60.0).abs() < 1e-6, "{l:?}");
    // the numbers stand below each other: start, end, place, radius
    d.go("type 8; key Tab; type 3; key Tab; type 25; key Tab; type 2; key Tab");
    assert_eq!(d.vary(), ("8".into(), "3".into(), some(&[("25", "2")]), false), "{}", d.told());
    let line = |x: f64| if x < 0.25 { 8.0 - 24.0 * x } else { 2.0 + (x - 0.25) / 0.75 };
    d.loses(AREA * 60.0 * sum(|x| line(x).powi(2)));
    d.go("click Other way");
    assert_eq!(d.vary(), ("3".into(), "8".into(), some(&[("75", "2")]), false));
    d.loses(AREA * 60.0 * sum(|x| line(x).powi(2)));
    d.go("key Enter");
    assert_eq!(d.steps(), ["Box", "Fillet"]);
    // the next one starts as an ordinary round again
    d.hit(0.0, 20.0, 20.0).go("key F");
    assert!(matches!(d.app().work().unwrap().part.steps.last().map(|s| &s.does), Some(Does::Round(Round { vary: None, .. }))));
    // and it becomes one of another kind
    d.go("key Esc; step Fillet; key Enter; click Smooth; key Enter");
    d.loses(0.1 * 9.0 * 60.0);
}

#[test]
fn around_a_rim_there_is_no_end() {
    let mut d = Desk::empty("rim");
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 40; key Enter; key Esc; key E; type 20; key Enter");
    let plain = d.volume();
    d.hit(20.0 / 2f64.sqrt(), -20.0 / 2f64.sqrt(), 20.0).go("key F; type 4; click Changing");
    assert_eq!(d.vary().2, some(&[("50", "2")]), "{}", d.told());
    assert!(!d.says("At the end") && !d.says("Other way") && d.says("At the start"));
    assert_eq!(grips(d.app()).len(), 3);
    // what the two halves lose, each with its centre a little further in
    let (r, m) = (|x: f64| 4.0 - 2.0 * x * x * (3.0 - 2.0 * x), (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI));
    let lost = 2.0 * PI * 20.0 * sum(|x| AREA * r(x).powi(2) * (1.0 - m * r(x) / 20.0));
    assert!((plain - d.volume() - lost).abs() < 0.05, "{} instead of {lost}, said: {}", plain - d.volume(), d.told());
    d.go("key Enter");
    assert_eq!(d.steps().last().copied(), Some("Fillet"));
}

#[test]
fn too_wide_a_place_is_told() {
    let mut d = Desk::block("wide", 60.0, 40.0, 20.0);
    d.hit(0.0, -20.0, 20.0).go("key F; type 2; click Changing; type 2; key Tab; type 30; key Tab");
    let b = d.app().work().unwrap().built.clone().unwrap();
    let app_engine::Is::Fails(f) = &b.steps[1].is else { panic!("it works: {:?}", d.vary()) };
    assert!(f.why.contains("about 19 mm"), "{f:?}");
    // the part stays as it was, and a smaller number helps
    d.go("key Shift Tab; type 10; key Enter");
    assert_eq!(d.vary().1, "10");
    assert!(d.volume() < 48000.0 - 60.0);
}

#[test]
fn only_the_edge_that_was_picked() {
    let mut d = Desk::block("ends", 60.0, 40.0, 20.0);
    d.hit(0.0, -20.0, 20.0).go("key F; type 2; wait 500");
    let offered = |d: &Desk| { let w = d.app().work().unwrap(); let Some(Does::Round(q)) = w.part.steps.last().map(|s| &s.does) else { panic!("no round") }; w.goes_on(&q.at) };
    assert!(!offered(&d), "nothing goes on here");
    d.go("key Esc; key Esc");
    assert_eq!(d.steps(), ["Box"]);
    let p = d.on(30.0, -20.0, 10.0);
    d.go(&format!("click {} {}; key F; type 10; key Enter", p.x, p.y));
    let p = d.on(-30.0, -20.0, 10.0);
    d.go(&format!("click {} {}; key F; type 10; key Enter", p.x, p.y));
    let was = d.volume();
    d.hit(0.0, -20.0, 20.0).go("key F; type 1; wait 500");
    let around = was - d.volume();
    assert!(offered(&d));
    d.go("click Go on along smooth edges");
    let one = was - d.volume();
    // straight on past both ends, until the round corner has left the strip
    let left = |e: f64| (1.0 - e) * sum(|u| { let u = e + (1.0 - e) * u; 1.0 - (1.0 - (1.0 - u) * (1.0 - u)).sqrt() });
    let reach = 19.0f64.sqrt();
    let want = 40.0 * AREA + 2.0 * reach * sum(|x| left(10.0 - (100.0 - (reach * x).powi(2)).sqrt()));
    assert!((one - want).abs() < 0.02, "{one} instead of {want}, all around {around}, said: {}", d.told());
    assert!(around > one + 5.0);
    d.go("click Go on along smooth edges");
    assert!((was - d.volume() - around).abs() < 1e-3);
}
