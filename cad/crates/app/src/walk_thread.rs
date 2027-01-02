//! Threads at the desk: drawn on a shaft and in bores, then cut for real.
use crate::walk::Desk;
use app_doc::steps::Does;
use std::f64::consts::PI;

impl Desk {
    fn coils(&self) -> usize { self.app().work().unwrap().coils.len() }
    fn thread(&self) -> &app_doc::steps::Thread { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Thread(q) = &s.does { Some(q) } else { None }).expect("there is no thread") }
}

#[test]
fn a_bolt() {
    let mut d = Desk::empty("bolt");
    d.tool("cylinder").go("type 20; key Tab; type 8; key Enter");
    let plain = PI * 16.0 * 20.0;
    d.holds(plain);
    // the tool asks for a round face, and takes no flat one
    d.go("key T");
    assert!(d.says("Click a bore or a shaft"));
    d.hit(0.0, 1.0, 20.0);
    assert!(d.thread().on.is_empty(), "a flat face was taken");
    d.hit(0.0, -4.0, 10.0);
    assert_eq!((d.thread().size.as_str(), d.thread().on.len(), d.coils()), ("M8", 1, 1), "{}", d.told());
    assert!(d.says("Full") && d.says("1.25 mm, standard") && d.says("Cut the real thread"));
    d.go("key Enter");
    // it is only drawn: the part has the same volume, and the line is still there
    d.holds(plain);
    assert_eq!((d.coils(), d.steps().last().copied()), (1, Some("Thread")));

    // only so far, to the left, and for real
    let id = d.app().work().unwrap().part.steps.last().unwrap().id;
    d.s.f.app.edit_step(id);
    d.s.rest().unwrap();
    d.go("click Stops at; click Left");
    assert!(d.thread().left && d.thread().len.is_some());
    d.go("click Cut the real thread; wait 400; key Enter; wait 400");
    let w = d.app().work().unwrap().built.as_ref().unwrap().step(id).unwrap().did.threads[0];
    assert_eq!((w.pitch, w.left, w.open), (1.25, true, (true, false)));
    let gone = plain - d.volume();
    assert!(gone < w.takes(4.0) * w.len && gone > w.takes(4.0) * (w.len - 1.25 * w.pitch), "{gone} of {}", w.takes(4.0) * w.len);
    assert_eq!(d.coils(), 0, "what is cut for real needs no line");

    // a second one begins the way the last one ended: cut for real
    d.go("key Ctrl Z; key Ctrl Z");
    assert!(d.app().last.real);
}

#[test]
fn bores_and_nuts() {
    let mut d = Desk::block("nut", 60.0, 40.0, 10.0);
    // a hole for a screw to hold in shows its thread by itself
    d.go("key H").hit(-15.0, 0.0, 10.0).go("click Threaded; key Enter; key Esc");
    assert_eq!(d.coils(), 1, "{}", d.told());
    let was = d.volume();
    // a plain bore gets the thread that goes with it
    d.go("key H; click Own size; click Simple").hit(15.0, 0.0, 10.0).go("key Enter; key Esc");
    let d5 = d.app().work().unwrap().part.steps.last().unwrap().id;
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Step(d5, app_doc::Key::new("d")), "5").map_err(Into::into)).unwrap();
    d.go("wait 300");
    assert!((was - d.volume() - PI * 6.25 * 10.0).abs() < 1e-6, "{}", was - d.volume());
    let f = d.app().work().unwrap().built.as_ref().unwrap().bodies[0].faces.iter().find(|f| f.step == d5 && f.side == app_doc::Side::Bore).copied().unwrap();
    d.s.f.app.pick(crate::work::Sel::Face(f), false);
    d.go("key T");
    assert_eq!((d.thread().size.as_str(), d.coils()), ("M6", 2), "{}", d.told());
    // another size does not go with this bore: the sentence says so, and how to make it fit
    d.go("click All sizes; click M8; wait 400");
    assert!(d.says("M8 needs a bore of ⌀6.8, and this one has ⌀5"), "{}", d.told());
    d.go("click Make the bore ⌀6.8; wait 400; key Enter");
    assert_eq!(d.coils(), 2);
    assert!((was - d.volume() - PI * 3.4 * 3.4 * 10.0).abs() < 1e-6);
}
