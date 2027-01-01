//! Faces that are deleted, and faces that give way to another one, at the desk.
use crate::tools::{Slot, waits};
use crate::walk::Desk;
use app_doc::steps::*;
use kern_script::{Kernel, kernel};
use std::sync::Arc;

impl Desk {
    pub fn last(&self) -> &Does { &self.app().work().unwrap().part.steps.last().unwrap().does }
    pub fn waits(&self) -> String { let w = self.app().work().unwrap(); waits(w, w.tool.as_ref().unwrap()).into() }
    #[track_caller]
    fn is(&self, v: f64) { let is = self.volume(); assert!((is - v).abs() < 1e-6 * v, "{is} instead of {v}, said: {}, {:?} {:?}", self.told(), self.last(), self.app().work().unwrap().built.as_ref().unwrap().steps.last().map(|s| &s.is)); }
}

#[test]
fn a_round_is_deleted_by_a_click() {
    let mut d = Desk::block("erase", 60.0, 40.0, 20.0);
    d.hit(30.0, -20.0, 10.0).go("key F; type 5; key Enter");
    let less = d.volume();
    assert!(less < 47999.0);
    // the tool waits for a face, and nothing is wrong yet
    d.tool("erase");
    assert!(d.says("Click the faces that should go"), "{:?}", d.last()); assert!(d.app().work().unwrap().failed() == 0);
    d.go("key Enter");
    assert!(d.told() == "Click the faces that should go", "{}", d.told());
    let q = 30.0 - 5.0 * (1.0 - 0.5f64.sqrt());
    d.hit(q, 10.0 - q, 10.0);
    d.is(48000.0);
    d.go("key Enter");
    assert_eq!(d.steps(), ["Box", "Fillet", "Deleted faces"]);
    d.is(48000.0);
    d.go("key Ctrl Z; wait 300");
    d.is(less);
}

#[test]
fn a_gap_that_cannot_close_is_said() {
    let mut d = Desk::block("gap", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("erase").go("wait 300");
    assert!(d.says("The faces around cannot close the gap"));
    // the part is still there, and leaving the tool leaves nothing behind
    d.is(48000.0);
    d.go("key Esc");
    assert_eq!(d.steps(), ["Box"]);
}

#[test]
fn a_part_of_another_program_loses_a_face_with_del() {
    let mut a = Desk::block("from", 60.0, 40.0, 20.0);
    a.go("key H").hit(0.0, 0.0, 20.0).go("key Enter");
    let hole = 48000.0 - a.volume();
    assert!(hole > 1.0);
    let data = { let w = a.app().work().unwrap(); let cx = kernel::Ctx::new(1, Default::default()); String::from_utf8(kern_occt::Occt.write(&cx, kernel::Format::Step, &[kernel::Part { name: "t", bodies: &[w.shown[0].solid.body.clone()] }]).unwrap()).unwrap() };
    let mut d = Desk::new("to");
    d.go("click New project; key Enter");
    d.s.f.app.edit(|q| { q.add(Does::File(File { name: "a.step".into(), data: Arc::new(data), seen: true })); Ok(()) }).unwrap();
    d.go("wait 300; key 0; wait 300");
    d.is(48000.0 - hole);
    // the floor of the seat is a ring around the bore
    let at = d.app().work().unwrap().shown[0].seen.faces.iter().find(|f| f.out.z > 0.9 && f.spot.z < 19.0).map(|f| f.spot).expect("no seat");
    d.hit(at.x, at.y, at.z).go("key Del; wait 300");
    assert!(matches!(d.last(), Does::Erase(e) if e.faces.len() == 1), "{}", d.told());
}

#[test]
fn a_face_gives_way_to_a_plane() {
    let mut d = Desk::block("swap", 60.0, 40.0, 20.0);
    d.tool("swap");
    assert_eq!(d.waits(), "Click the face that should give way");
    d.hit(0.0, 0.0, 20.0);
    assert_eq!((d.waits().as_str(), d.app().tool().unwrap().slot), ("Click the new face or a plane", Some(Slot::By)));
    assert_eq!(d.app().work().unwrap().failed(), 0);
    // the same one again takes it back, it cannot take its own place
    d.hit(10.0, 5.0, 20.0);
    assert!(matches!(d.last(), Does::Swap(Swap { by: None, faces }) if faces.is_empty()));
    d.go("key Esc");
    assert_eq!(d.steps(), ["Box"]);
    // a plane above
    d.tool("plane").go("type 35; key Enter").hit(0.0, 0.0, 20.0).tool("swap");
    let id = d.app().work().unwrap().part.steps[1].id;
    d.s.f.app.give(&crate::work::Sel::Plane(On::Plane(id)));
    d.go("wait 300");
    d.is(60.0 * 40.0 * 35.0);
    d.go("key Enter; key Ctrl Z; wait 300");
    d.is(48000.0);
}

#[test]
fn a_boss_is_levelled_with_its_neighbour() {
    let mut d = Desk::block("level", 60.0, 40.0, 20.0);
    d.hit(-15.0, 0.0, 20.0).tool("block").go("type 6; key Tab; type 10; key Tab; type 10; key Enter");
    d.is(48600.0);
    d.hit(15.0, 0.0, 20.0).tool("cylinder").go("type 14; key Tab; type 8; key Enter").hit(-15.0, 0.0, 26.0).tool("swap");
    // a face that was picked before stands in the field already
    assert_eq!(d.app().tool().unwrap().slot, Some(Slot::By));
    d.hit(15.0, 0.0, 34.0).go("wait 300; key Enter");
    d.is(48000.0 + 1400.0 + 16.0 * std::f64::consts::PI * 14.0);
    assert_eq!(d.steps().last(), Some(&"Replaced face"));
}

#[test]
fn a_wall_follows_a_curved_one() {
    let mut d = Desk::block("curved", 60.0, 40.0, 20.0);
    // a round post stands in front, a body of its own
    d.go("key Esc; key Esc").tool("cylinder").go("type 40; key Tab; type 100; click New body; wait 300");
    d.s.f.app.alter_tool(|q| if let Does::Simple(s) = q { s.y = (-100.0).into(); });
    d.go("wait 300; key Enter; wait 300; key 0; wait 300");
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
    let post = d.volume() - 48000.0;
    // the post hides the wall, so both are handed over
    let front = { let w = d.app().work().unwrap(); w.shown[0].solid.faces.iter().zip(&w.shown[0].seen.faces).find(|x| x.1.out.y < -0.9).map(|x| *x.0).unwrap() };
    d.tool("swap");
    d.s.f.app.give(&crate::work::Sel::Face(front));
    let f = { let w = d.app().work().unwrap(); w.shown.iter().flat_map(|s| s.solid.faces.iter().zip(&s.seen.faces)).find(|x| matches!(x.1.sits, kern_occt::show::Sits::Cylinder { .. })).map(|x| *x.0).unwrap() };
    d.s.f.app.give(&crate::work::Sel::Face(f));
    d.go("wait 500; key Enter; wait 300");
    // up to y = -100 + sqrt(50² - x²)
    let n = 200000;
    let s: f64 = (0..n).map(|i| { let x = -30.0 + 60.0 * (i as f64 + 0.5) / n as f64; 100.0 + 20.0 - (2500.0 - x * x).sqrt() }).sum::<f64>() * 60.0 / n as f64;
    d.is(post + s * 20.0);
}

#[test]
fn a_face_is_offset_by_a_number_and_by_its_arrow() {
    let mut d = Desk::block("push", 60.0, 40.0, 20.0);
    d.tool("push");
    assert!(d.says("Click the faces that should move"));
    d.hit(0.0, 0.0, 20.0).go("wait 300");
    d.is(2400.0 * 22.0);
    d.go("key Ctrl A; type -5; wait 300");
    d.is(2400.0 * 15.0);
    d.go("key Ctrl A; type 10; wait 300");
    d.is(2400.0 * 30.0);
    // the arrow stands on the moved face
    let g = crate::tools::grips(d.app()).into_iter().next().expect("no arrow");
    let m = d.s.f.ui.rect(app_ui::el::key(("grip", g.place))).expect("the arrow is not in the view").mid();
    let by = d.on(0.0, 0.0, 20.0) - d.on(0.0, 0.0, 30.0);
    d.go(&format!("drag {} {} {} {}; wait 300", m.x, m.y, by.x, by.y));
    let z = d.app().work().unwrap().bounds().max.z;
    assert!((z - 20.0).abs() < 1.01, "pulled to {z}");
    d.go("key Enter");
    assert_eq!(d.steps(), ["Box", "Offset face"]);
    d.go("key Ctrl Z; wait 300");
    d.is(48000.0);
}

#[test]
fn too_far_is_said_and_mended_by_a_click() {
    let mut d = Desk::block("push far", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("push").go("type -30; wait 300");
    assert_eq!(d.app().work().unwrap().failed(), 1);
    assert!(d.says("Use -19 mm"), "{:?}", d.app().work().unwrap().built.as_ref().unwrap().steps.last().map(|s| &s.is));
    d.go("click Use -19 mm; wait 300");
    d.is(2400.0);
}

#[test]
fn pull_offers_to_offset_what_no_number_moves() {
    let mut a = Desk::block("from push", 60.0, 40.0, 20.0);
    let data = { let w = a.app().work().unwrap(); let cx = kernel::Ctx::new(1, Default::default()); String::from_utf8(kern_occt::Occt.write(&cx, kernel::Format::Step, &[kernel::Part { name: "t", bodies: &[w.shown[0].solid.body.clone()] }]).unwrap()).unwrap() };
    a.go("key Esc");
    let mut d = Desk::new("to push");
    d.go("click New project; key Enter");
    d.s.f.app.edit(|q| { q.add(Does::File(File { name: "a.step".into(), data: Arc::new(data), seen: true })); Ok(()) }).unwrap();
    d.go("wait 300; key 0; wait 300; key Q").hit(0.0, 0.0, 20.0);
    assert!(d.told().starts_with("No single number moves this face"), "{}", d.told());
    d.go("click Offset face; wait 300; type 4; key Enter");
    d.is(2400.0 * 24.0);
}

#[test]
fn a_body_grows_by_another_size_in_each_direction() {
    let mut d = Desk::block("grow", 60.0, 40.0, 20.0);
    d.go("key M; wait 300; click Each direction; wait 300");
    d.is(48000.0);
    let id = d.app().work().unwrap().part.steps.last().unwrap().id;
    let n = |k| crate::num::N::Doc(app_doc::At::Step(id, app_doc::Key::new(k)));
    assert_eq!(d.app().info(&n("sz")).map(|i| (i.value, i.name)), Some((100.0, "Size along Z".into())));
    assert!(d.app().info(&n("scale")).is_none());
    // shrinkage of plastic has decimals
    d.s.f.app.set_num(&n("sx"), 101.5, true).unwrap();
    d.s.f.app.set_num(&n("sz"), 250.0, true).unwrap();
    d.go("wait 300");
    d.is(48000.0 * 1.015 * 2.5);
    assert_eq!(crate::num::shown(&d.app().info(&n("sx")).unwrap()).0, "101.5");
    d.go("click One size; wait 300");
    d.is(48000.0 * 1.015f64.powi(3));
    d.go("click Each direction; wait 300; key Enter");
    assert_eq!(d.steps(), ["Box", "Move"]);
    d.go("key Ctrl Z; wait 300");
    d.is(48000.0);
}

fn parts(d: &Desk) -> Vec<f64> { let w = d.app().work().unwrap(); let mut v: Vec<f64> = w.shown[0].solid.body.faces().unwrap().iter().filter(|f| matches!(f.kind, kernel::FaceKind::Flat { normal } if normal.z > 0.9)).map(|f| f.area).collect(); v.sort_by(f64::total_cmp); v }
/// A sketch with this in it on the top of the block, as if it had been drawn.
pub fn drawn(d: &mut Desk, f: impl FnOnce(&mut app_doc::app_sketch::Sketch)) -> u32 {
    let mut k = app_doc::app_sketch::Sketch::new();
    f(&mut k);
    let on = { let w = d.app().work().unwrap(); w.shown[0].solid.faces.iter().zip(&w.shown[0].seen.faces).find(|x| x.1.out.z > 0.9).map(|x| *x.0).unwrap() };
    let mut id = 0;
    d.s.f.app.edit(|q| { id = q.add(Does::Sketch(Sketch { on: On::Face(on), draw: Drawing(k), ..Default::default() })); Ok(()) }).unwrap();
    d.go("wait 300");
    id
}
fn at(x: f64, y: f64) -> kern_math::Point2 { kern_math::Point2::new(x, y) }

#[test]
fn a_face_is_divided_by_what_is_drawn_on_it() {
    let mut d = Desk::block("score", 60.0, 40.0, 20.0);
    let k = drawn(&mut d, |s| { s.circle(at(10.0, 0.0), 6.0).unwrap(); });
    d.go("key Esc");
    // the sketch on the face says it all
    d.tool("score").go("wait 300");
    assert!(matches!(d.last(), Does::Score(q) if q.of == k && q.faces.len() == 1), "{:?}", d.last());
    assert_eq!(parts(&d).len(), 2);
    d.go("key Enter; wait 300");
    assert_eq!(d.steps().last(), Some(&"Split face"));
    d.is(48000.0);
    // the marked part moves alone, and it can still be told from the rest
    d.hit(10.0, 0.0, 20.0).tool("push").go("wait 300; key Ctrl A; type 5; key Enter; wait 300");
    d.is(48000.0 + 36.0 * std::f64::consts::PI * 5.0);
    d.go("key Ctrl Z; wait 300");
    // both parts are chosen together, each with one click, and each leaves again alone
    d.go("key Esc").tool("push").hit(10.0, 0.0, 20.0).go("wait 300").hit(-15.0, 0.0, 20.0).go("wait 300");
    assert!(matches!(d.last(), Does::Push(q) if q.faces.len() == 2), "{:?}", d.last());
    d.is(2400.0 * 22.0);
    // the moved one is the same face still
    d.hit(10.0, 0.0, 22.0).go("wait 300");
    d.is(48000.0 + (2400.0 - 36.0 * std::f64::consts::PI) * 2.0);
    d.go("key Esc");
}

#[test]
fn lines_and_planes_divide_what_is_clicked() {
    let mut d = Desk::block("score by hand", 60.0, 40.0, 20.0);
    d.tool("score");
    assert_eq!(d.waits(), "Click the faces to divide");
    assert_eq!(d.app().work().unwrap().failed(), 0);
    d.hit(0.0, 0.0, 20.0);
    assert_eq!((d.waits().as_str(), d.app().tool().unwrap().slot), ("Click a line of a sketch, a plane, a face or a surface", Some(Slot::By)));
    d.s.f.app.give(&crate::work::Sel::Plane(On::Right));
    d.go("wait 300; key Enter; wait 300");
    assert_eq!(parts(&d).len(), 2);
    d.go("key Ctrl Z; wait 300");
    // two lines: the first click takes both, the next one takes one of them
    let k = drawn(&mut d, |s| { s.line(at(-10.0, -30.0), at(-10.0, 30.0)).unwrap(); s.line(at(12.0, -30.0), at(12.0, 30.0)).unwrap(); });
    d.go("key Esc");
    d.tool("score").go("wait 300");
    assert_eq!(parts(&d).len(), 3);
    d.s.f.app.set_slot(Slot::By);
    d.hit(12.0, 5.0, 20.0).go("wait 300");
    assert!(matches!(d.last(), Does::Score(q) if q.of == k && q.lines.len() == 1), "{:?}", d.last());
    assert_eq!(parts(&d).iter().map(|a| a.round()).collect::<Vec<_>>(), [720.0, 1680.0]);
    // the sketch lies on the face, so that is met both ways
    d.go("click One way; wait 300");
    assert_eq!(parts(&d).len(), 2);
    d.go("click The other way; wait 300");
    assert_eq!((d.app().work().unwrap().failed(), parts(&d).len()), (0, 2));
    d.go("click Both ways; wait 300; key Enter; wait 300");
    assert_eq!(parts(&d).len(), 2);
    d.is(48000.0);
}
