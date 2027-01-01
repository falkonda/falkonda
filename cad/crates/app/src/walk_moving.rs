//! Moving, turning, scaling and copying in a sketch, at the desk.
use crate::walk::Desk;
use app_doc::app_sketch::{ConKind, Point2, Sketch};

impl Desk {
    fn sketched(&self) -> &Sketch { &self.app().session().expect("no sketch is open").sk }
    fn dragged(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(Point2::new(a.0, a.1)), f.px(Point2::new(b.0, b.1)));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
    fn slab60(&mut self) -> &mut Self { self.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc; key Esc") }
    /// Whether a corner stands here.
    fn corner_at(&self, x: f64, y: f64) -> bool { self.sketched().entities().iter().filter_map(|e| e.what.ends()).flatten().filter_map(|p| self.sketched().point(p)).any(|p| p.dist(Point2::new(x, y)) < 1e-6) }
    fn shapes(&self) -> Vec<f64> { self.app().session().unwrap().know.regions.list.iter().map(|r| r.area).collect() }
    fn typed(&mut self, k: &'static str, v: f64) -> &mut Self { assert!(self.s.f.app.moving_set(k, v)); self.go("wait 10") }
}

#[test]
fn an_outline_is_pulled_from_the_origin_and_back() {
    let mut d = Desk::sketch("move1");
    d.slab60().go("key M").click(30.0, 40.0).click(30.0, 60.0);
    assert_eq!(d.app().session().unwrap().sel.len(), 4, "{}", d.told());
    d.dragged((20.0, 20.0), (40.0, 30.0));
    // nothing is kept before Enter, and Esc brings it back
    assert!(d.corner_at(0.0, 0.0));
    d.go("key Esc");
    assert!(d.app().session().unwrap().moving().is_some_and(|m| !m.pending()));
    d.dragged((20.0, 20.0), (40.0, 30.0)).go("key Enter");
    assert!(d.corner_at(20.0, 10.0) && !d.corner_at(0.0, 0.0), "{}", d.told());
    assert_eq!(d.app().session().unwrap().know.state.free, 2);
    d.go("key Ctrl Z");
    assert!(d.corner_at(0.0, 0.0));
    // by a corner it goes exactly onto a point
    d.go("key Esc; key C").click(100.0, 70.0).go("type 10; key Enter; key Esc; key M").click(30.0, 40.0).dragged((60.3, 39.8), (99.6, 70.2)).go("key Enter");
    assert!(d.corner_at(100.0, 70.0) && d.corner_at(40.0, 30.0), "{}", d.told());
}

#[test]
fn numbers_a_copy_and_a_turn() {
    let mut d = Desk::sketch("move2");
    d.slab60().go("key M").click(30.0, 40.0).go("type 80; key Enter");
    assert!(d.app().session().unwrap().moving().is_some_and(|m| m.pending()), "typing alone does not end it: {}", d.told());
    d.go("click Leave a copy; key Enter");
    assert!(d.corner_at(0.0, 0.0) && d.corner_at(80.0, 0.0) && d.corner_at(140.0, 40.0), "{}", d.told());
    assert_eq!(d.shapes().len(), 2);
    // the copy keeps the size of the original
    let id = d.sketched().constraints().iter().find(|c| c.value == 60.0 && c.leader.is_none()).unwrap().id;
    d.s.f.app.sk_set(id, 50.0, true).unwrap();
    assert!(d.shapes().iter().all(|a| (a - 2000.0).abs() < 1e-6), "{:?}", d.shapes());
    // turned about its middle by the knob
    let mut d = Desk::sketch("move3");
    d.slab60().go("key M").click(30.0, 40.0);
    let f = d.app().flat().unwrap();
    let m = f.px(Point2::new(30.0, 20.0));
    d.go(&format!("drag {} {} -74 -73", m.x + 74.0, m.y)).go("key Enter");
    assert!(d.corner_at(50.0, -10.0) && d.corner_at(10.0, 50.0), "{}: {:?}", d.told(), d.sketched().points());
    assert_eq!(d.app().session().unwrap().know.state.free, 2);
    // about another place, and larger
    let mut d = Desk::sketch("move4");
    d.slab60().go("key M").click(30.0, 40.0).dragged((30.0, 20.0), (60.2, 0.2));
    d.typed("sk move turn", 30.0).typed("sk move size", 2.0).go("key Enter");
    assert!(d.corner_at(60.0, 0.0), "{:?}", d.sketched().points());
    assert!((d.shapes()[0] - 9600.0).abs() < 1e-3 && d.sketched().constraints().iter().any(|c| matches!(c.kind, ConKind::Angle(..))));
}

#[test]
fn texts_go_along() {
    let mut d = Desk::sketch("move5");
    d.s.f.app.pencil(Some("text"));
    d.go("wait 10").click(10.0, 10.0).go("key Esc; key Esc");
    let t = d.app().session().unwrap().texts[0].clone();
    d.go("key Esc");
    d.s.f.app.pick_thing(Some(crate::sketch::Thing::Text(t.id)), false, None);
    d.go("key M; click Leave a copy").typed("sk move y", 40.0).typed("sk move turn", 90.0).typed("sk move size", 0.5).go("key Enter");
    let l = &d.app().session().unwrap().texts;
    assert_eq!(l.len(), 2, "{}", d.told());
    let v = |n: &app_doc::steps::Num| n.0.parse::<f64>().unwrap();
    assert!(l[0] == t && l[1].id != t.id && l[1].on != t.on && l[1].words == t.words && v(&l[1].turn) == 90.0 && (v(&l[1].tall) * 2.0 - v(&t.tall)).abs() < 1e-9);
    let p = d.sketched().entity(app_doc::app_sketch::EntityId::new(l[1].on)).and_then(|e| e.points().next()).and_then(|p| d.sketched().point(p)).unwrap();
    assert!(p.dist(Point2::new(10.0, 50.0)) < 1e-6, "{p:?}");
}

#[test]
fn another_tool_keeps_it_and_the_origin_stays() {
    let mut d = Desk::sketch("move6");
    d.slab60().go("key M").click(30.0, 40.0).typed("sk move x", 15.0).go("key L; key Esc");
    assert!(d.corner_at(15.0, 0.0) && d.corner_at(75.0, 40.0), "{}", d.told());
    // cancel leaves all as it was
    d.go("key M").click(45.0, 40.0).typed("sk move x", 15.0).go("click Cancel");
    assert!(d.corner_at(15.0, 0.0) && d.app().session().unwrap().tool.is_none());
    // one line alone, when only one is asked for
    d.go("key Esc; key M; click One line").click(45.0, 40.0);
    assert_eq!(d.app().session().unwrap().sel.len(), 1);
    d.typed("sk move y", 10.0).go("key Enter");
    assert!(d.corner_at(15.0, 50.0) && d.corner_at(15.0, 40.0), "{}", d.told());
}

/// The marks of the constraints lie over a thin shape, and a click for a dimension goes through all of them, their edges too.
#[test]
fn marks_are_not_in_the_way_of_a_dimension() {
    let mut d = Desk::sketch("marks");
    d.go("key R").click(-20.0, 0.0).go("type 40; key Tab; type 1; key Enter; key Esc; key Esc; key D");
    let mut n = 0;
    for x in -19..19 {
        d.click(x as f64, 1.0);
        n += usize::from(d.app().session().unwrap().tool.is_some());
        assert!(d.sketched().entities().len() == 4 && d.app().session().unwrap().sel.iter().all(|s| !matches!(s, crate::sketch::Thing::Con(_))), "{x}: {}", d.told());
        d.go("key Esc; key Esc; key D");
    }
    assert_eq!(n, 38);
}
