//! Corners and ends of a sketch at the desk: chamfers, lines that go on, two that meet, and lines cut in two.
use crate::walk::Desk;
use app_doc::app_sketch::{ConKind, Point2, Sketch};

impl Desk {
    fn plan(&self) -> &Sketch { &self.app().session().expect("no sketch is open").sk }
    fn take_up(&mut self, id: &'static str) -> &mut Self { self.s.f.app.pencil(Some(id)); self.go("wait 10") }
    fn from_to(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(Point2::new(a.0, a.1)), f.px(Point2::new(b.0, b.1)));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
    fn holds_area(&self, v: f64) { let l = &self.app().session().unwrap().know.regions.list; let a: f64 = l.iter().map(|r| r.area).sum(); assert!((a - v).abs() < 1e-3, "{a} and not {v}, said: {}", self.told()); }
    fn lines(&self) -> usize { self.plan().entities().iter().filter(|e| !e.help).count() }
}

#[test]
fn chamfers_that_share_a_size() {
    let mut d = Desk::sketch("bevel");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    d.take_up("chamfer").click(60.0, 40.0).go("type 5; key Enter");
    d.holds_area(2400.0 - 12.5);
    // the next one keeps equal to it, without a number of its own
    d.click(0.0, 40.0).go("key Esc; key Esc");
    d.holds_area(2400.0 - 25.0);
    let five: Vec<_> = d.plan().constraints().iter().filter(|c| c.kind.is_size() && c.value == 5.0).map(|c| c.id).collect();
    assert_eq!(five.len(), 1, "{}", d.told());
    let at = d.app().session().unwrap().size_item(five[0]).unwrap().at;
    d.go(&format!("double {} {}; type 10; key Enter", at.x, at.y));
    d.holds_area(2400.0 - 100.0);
    // the whole of it can still be typed over, pulled up, and taken back
    d.go("key Esc; key Esc; key E; type 5; key Enter");
    assert!((d.volume() - 5.0 * 2300.0).abs() < 1e-3, "{}", d.volume());
}

#[test]
fn chamfers_with_two_sizes_and_with_an_angle() {
    // the number goes to the line one points at
    for (at, level) in [((57.0, 39.9), true), ((59.9, 37.0), false)] {
        let mut d = Desk::sketch("bevel2");
        d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
        d.take_up("chamfer").go("click Two");
        let p = d.at(at.0, at.1);
        d.go(&format!("click {p}; type 8; key Enter; key Esc; key Esc"));
        d.holds_area(2400.0 - 20.0);
        let long = d.plan().entities().iter().filter(|e| !e.help).filter_map(|e| d.plan().piece(e.id)).filter(|g| g.is_line()).any(|g| { let (a, b) = (g.start(), g.end()); (a - b).norm() - if level { 52.0 } else { 32.0 } < 1e-6 && (if level { a.y - b.y } else { a.x - b.x }).abs() < 1e-9 && ((a - b).norm() - if level { 52.0 } else { 32.0 }).abs() < 1e-6 });
        assert!(long, "{}", d.told());
    }
    let mut d = Desk::sketch("bevel3");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    d.take_up("chamfer").go("click Angle").click(60.0, 40.0).go("type 6; key Enter; key Esc; key Esc");
    d.holds_area(2400.0 - 18.0 * 30f64.to_radians().tan());
    assert!(d.plan().constraints().iter().any(|c| matches!(c.kind, ConKind::Angle(..)) && c.value == 30.0));
    // more than there is room for is made as large as it can be
    let mut d = Desk::sketch("bevel4");
    d.go("key R").click(0.0, 0.0).go("type 4; key Tab; type 4; key Enter; key Esc");
    d.s.f.app.habits.slant.far = 50.0;
    d.take_up("chamfer").click(4.0, 4.0).go("key Enter; key Esc; key Esc");
    assert_eq!(d.lines(), 5, "{}", d.told());
}

#[test]
fn a_line_goes_on_and_two_meet() {
    let mut d = Desk::sketch("reach");
    d.go("key L").click(-30.0, 0.0).click(0.0, 0.0).go("key Esc").click(20.0, -10.0).click(20.0, 20.0).go("key Esc; key Esc");
    d.take_up("extend").hover(-3.0, 0.0).click(-3.0, 0.0);
    let far = |d: &Desk| d.plan().entities().iter().filter(|e| !e.help).filter_map(|e| d.plan().piece(e.id)).flat_map(|g| [g.start(), g.end()]).collect::<Vec<_>>();
    assert!(far(&d).iter().any(|p| p.dist(Point2::new(20.0, 0.0)) < 1e-6), "{:?}, said: {}", far(&d), d.told());
    // nothing lies ahead on the other side
    d.click(-28.0, 0.0);
    assert!(d.told().contains("nothing ahead"), "{}", d.told());
    // pulled from one to the other they end in one corner
    d.from_to((-10.0, 0.0), (20.0, 15.0));
    let s = d.plan();
    let ends: Vec<_> = s.entities().iter().filter(|e| !e.help).flat_map(|e| e.what.ends().unwrap()).collect();
    assert!((0..ends.len()).any(|i| ends[..i].contains(&ends[i])), "{}", d.told());
    assert!(!far(&d).iter().any(|p| p.y < -1.0), "the lower part is gone: {:?}", far(&d));
    d.go("key Ctrl Z; key Ctrl Z");
    assert!(far(&d).iter().any(|p| p.dist(Point2::new(0.0, 0.0)) < 1e-6), "{:?}", far(&d));
}

#[test]
fn a_line_is_cut_in_two() {
    let mut d = Desk::sketch("halve");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    // near its middle it takes the middle
    d.take_up("split").hover(30.4, 0.0);
    assert_eq!(d.app().pointer_word().map(|w| String::from(w.0)).as_deref(), Some("Middle"));
    d.click(30.4, 0.0).go("key Esc");
    assert_eq!(d.lines(), 5, "{}", d.told());
    d.holds_area(2400.0);
    assert!(d.plan().points().iter().any(|p| p.dist(Point2::new(30.0, 0.0)) < 1e-9));
    // the size of the whole side is still there
    assert!(d.plan().constraints().iter().any(|c| c.kind.is_size() && c.value == 60.0));
    d.go("key E; type 2; key Enter");
    assert!((d.volume() - 4800.0).abs() < 1e-6);
}
