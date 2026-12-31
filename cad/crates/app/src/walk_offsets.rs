//! Copies of free curves at a distance, at the desk.
use crate::walk::Desk;
use app_doc::app_sketch::{ConKind, Entity, EntityId, Piece, Point2, Sketch};

impl Desk {
    fn paper(&self) -> &Sketch { &self.app().session().expect("no sketch is open").sk }
    fn copies(&self) -> Vec<EntityId> { self.paper().entities().iter().filter(|e| e.what.beside().is_some()).map(|e| e.id).collect() }
    fn first(&self) -> EntityId { self.paper().entities().iter().find(|e| e.what.is_curve() && e.what.beside().is_none()).expect("there is no curve").id }
    fn line_of(&self, e: EntityId) -> Piece { self.paper().piece(e).unwrap() }
    /// The copy is everywhere this far from the curve, and on one side of it.
    #[track_caller]
    fn is_away(&self, far: f64) {
        let (a, l) = (self.line_of(self.first()), self.copies());
        assert_eq!(l.len(), 1, "{}", self.told());
        let g = self.line_of(l[0]);
        for i in 0..=60 {
            let p = g.at(f64::from(i) / 60.0).0;
            let d = a.at(a.nearest(p)).0.dist(p);
            assert!((d - far).abs() < 1e-5, "{d} and not {far} at {p:?}: {}", self.told());
        }
    }
    fn tug(&mut self, a: Point2, b: Point2) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(a), f.px(b));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
    fn drawn_wave(name: &str) -> Desk {
        let mut d = Desk::sketch(name);
        d.go("key B").click(-30.0, 0.0).click(-10.0, 10.0).click(10.0, -4.0).twice(30.0, 5.0).go("key Esc; key Esc");
        d
    }
}

#[test]
fn a_spline_gets_a_copy_that_follows() {
    let mut d = Desk::drawn_wave("beside");
    d.go("key O").hover(-10.0, 14.0);
    d.click(-10.0, 14.0).go("type 5; key Enter; key Esc; key Esc");
    d.is_away(5.0);
    let c = d.copies()[0];
    assert!(d.line_of(c).at(0.4).0.y > d.line_of(d.first()).at(0.4).0.y, "it lies where the click was");
    // the number is one size, and its card shows it
    let sizes = d.paper().constraints().iter().filter(|c| matches!(c.kind, ConKind::Apart(..)) && !c.quiet).count();
    assert_eq!(sizes, 1);
    let p = d.line_of(c).at(0.6).0;
    d.click(p.x, p.y);
    assert!(d.says("Distance"), "{}", d.told());
    d.go("type 3.5; key Enter");
    d.is_away(3.5);
    // a point of the first one is pulled, and the copy goes along
    let was = d.line_of(c).at(0.35).0;
    d.go("key Esc; key Esc").tug(Point2::new(-10.0, 10.0), Point2::new(-12.0, 14.0));
    d.is_away(3.5);
    assert!(d.line_of(c).at(0.35).0.dist(was) > 1.0, "{}", d.told());
    // one step back and forth
    d.go("key Ctrl Z");
    assert!(d.line_of(c).at(0.35).0.dist(was) < 1e-6);
    d.is_away(3.5);
    d.go("key Ctrl Shift Z");
    d.is_away(3.5);
}

#[test]
fn a_ring_between_a_closed_curve_and_its_copy() {
    let mut d = Desk::sketch("rim");
    d.go("key B").click(-20.0, 0.0).click(0.0, -15.0).click(25.0, 0.0).click(0.0, 15.0).hover(-20.0, 0.0);
    d.click(-20.0, 0.0).go("key Esc; key Esc; key O").click(0.0, 18.0).go("type 2; key Enter; key Esc; key Esc");
    d.is_away(2.0);
    let k = &d.app().session().unwrap().know.regions.list;
    assert_eq!(k.len(), 2, "a rim and what is inside");
    // a rim is as large as its width times the length of the line in its middle
    let g = d.line_of(d.first());
    let n = 20000;
    let long: f64 = (0..n).map(|i| g.at(f64::from(i) / f64::from(n)).0.dist(g.at(f64::from(i + 1) / f64::from(n)).0)).sum();
    let rim = long * 2.0 + std::f64::consts::PI * 4.0;
    let i = k.iter().position(|r| !r.holes.is_empty()).expect("no rim");
    assert!((k[i].area - rim).abs() < 1e-3, "{} and not {rim}", k[i].area);
    let (whole, inner) = (k.iter().map(|r| r.area).sum::<f64>(), k[1 - i].area);
    assert!(whole > inner);
    // it becomes a body, and the number changes it later
    d.go("key E; type 10; key Enter");
    let v = d.volume();
    assert!((v - 10.0 * rim).abs() < 0.05 || (v - 10.0 * whole).abs() < 0.05, "{v}, a rim of {rim}, all of {whole}");
}

#[test]
fn an_ellipse_gets_a_copy_inside() {
    let mut d = Desk::sketch("inside");
    d.take_pen("ellipse").click(0.0, 0.0).hover(20.0, 0.3).go("type 25; key Enter").hover(3.0, 9.0).go("type 14; key Enter; key Esc; key Esc; key O");
    d.click(0.0, 12.0).go("type 4; key Enter; key Esc; key Esc");
    d.is_away(4.0);
    assert!((d.line_of(d.copies()[0]).foot(Point2::new(0.0, 0.0)).norm() - 10.0).abs() < 1e-6);
    // the ellipse is rounder than 7.84 at its tips: at this distance its copy would fold
    let c = d.copies()[0];
    let p = d.line_of(c).at(0.2).0;
    d.click(p.x, p.y).go("type 9; key Enter");
    d.is_away(4.0);
    assert!(d.says("Use 7.8"), "it says what would fit");
    d.go("click Use 7.8");
    d.is_away(7.8);
}

#[test]
fn a_whole_outline_with_lines_and_a_curve() {
    let mut d = Desk::sketch("mixed");
    d.go("key B").click(-25.0, 10.0).click(0.0, 20.0).twice(25.0, 10.0).go("key Esc; key Esc; key L").click(25.0, 10.0).click(25.0, -15.0).click(-25.0, -15.0).click(-25.0, 10.0).go("key Esc; key Esc");
    assert_eq!(d.app().session().unwrap().know.regions.list.len(), 1, "{}", d.told());
    for (far, out) in [(3.0, false), (4.0, true)] {
        d.go("key O").click(if out { 27.0 } else { 23.0 }, 0.0).go(&format!("type {far}; key Enter; key Esc; key Esc"));
        let n = d.app().session().unwrap().know.regions.list.len();
        assert_eq!(n, if out { 3 } else { 2 }, "{}", d.told());
    }
    assert_eq!(d.copies().len(), 2);
    // both numbers can be changed, and all stays closed
    let l: Vec<_> = d.paper().constraints().iter().filter(|c| matches!(c.kind, ConKind::Apart(..)) && !c.quiet && c.leader.is_none()).map(|c| (c.id, c.value)).collect();
    assert_eq!(l.len(), 2, "{l:?}");
    let mut t = d.paper().clone();
    for (id, v) in l { t.set(id, v + 1.0).unwrap(); }
    assert_eq!(app_doc::app_sketch::Sketch::from_text(&t.to_text()).unwrap(), t);
}

#[test]
fn a_copy_stays_when_its_original_goes() {
    let mut d = Desk::drawn_wave("alone");
    d.go("key O").click(-10.0, 14.0).go("type 4; key Enter; key Esc; key Esc");
    let c = d.copies()[0];
    let was: Vec<Point2> = (0..=20).map(|i| d.line_of(c).at(f64::from(i) / 20.0).0).collect();
    let words = |d: &Desk, w: &str| d.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(w)));
    d.click(was[8].x, was[8].y);
    assert!(words(&d, "It follows the first one."));
    let p = d.line_of(d.first()).at(0.55).0;
    d.go("key Esc").click(p.x, p.y).go("key Del");
    assert_eq!(d.copies(), [c], "{}", d.told());
    assert!(!d.paper().entities().iter().any(|e| matches!(e.what, Entity::Spline(_))));
    for (i, p) in was.iter().enumerate() { assert!(d.line_of(c).at(i as f64 / 20.0).0.dist(*p) < 1e-6); }
    d.click(was[8].x, was[8].y);
    assert!(words(&d, "What it was copied from is gone."));
}

#[test]
fn a_copy_is_pulled_to_its_distance() {
    let mut d = Desk::drawn_wave("tugged");
    d.go("key O").click(-10.0, 14.0).go("type 4; key Enter; key Esc; key Esc");
    let c = d.copies()[0];
    // its number holds, so both go along. Without it the copy goes where the hand is, and the first one stays
    let p = d.line_of(c).at(0.35).0;
    d.tug(p, p + Point2::new(0.0, 2.0));
    d.is_away(4.0);
    assert!((d.line_of(c).at(0.35).0.y - p.y - 2.0).abs() < 0.3, "{}", d.told());
    let mut t = d.paper().clone();
    let size = t.constraints().iter().find(|c| matches!(c.kind, ConKind::Apart(..))).unwrap().id;
    t.remove(&[], &[size]);
    d.s.f.app.commit(t, true);
    let base = d.line_of(d.first());
    let p = d.line_of(c).at(0.35).0;
    let (foot, _) = base.at(base.nearest(p));
    let to = p + (p - foot).normalized().unwrap() * 3.0;
    d.tug(p, to);
    let far = base.at(base.nearest(d.line_of(c).at(0.35).0)).0.dist(d.line_of(c).at(0.35).0);
    assert!((far - 7.0).abs() < 0.6, "{far}: {}", d.told());
    let b = d.line_of(d.first());
    for i in 0..=10 { let t = f64::from(i) / 10.0; assert!(b.at(t).0.dist(base.at(t).0) < 1e-4, "the first one stays: {} {far}", b.at(t).0.dist(base.at(t).0)); }
}
