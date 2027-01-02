//! Free curves at the desk: drawn, changed afterwards, held by rules and sizes, and made into bodies.
use crate::walk::Desk;
use app_doc::app_sketch::{ConKind, Entity, EntityId, Piece, Point2, Sketch, Spline};
use std::f64::consts::PI;
use std::sync::Arc;

impl Desk {
    fn draft(&self) -> &Sketch { &self.app().session().expect("no sketch is open").sk }
    /// Takes a tool whose name may not stand on the bar, since there is no room for all of them.
    pub fn take_pen(&mut self, id: &'static str) -> &mut Self { self.s.f.app.pencil(Some(id)); self.go("wait 20") }
    pub fn twice(&mut self, x: f64, y: f64) -> &mut Self { let p = self.at(x, y); self.go(&format!("double {p}")) }
    pub fn hover(&mut self, x: f64, y: f64) -> &mut Self { let p = self.at(x, y); self.go(&format!("move {p}")) }
    fn pull(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(Point2::new(a.0, a.1)), f.px(Point2::new(b.0, b.1)));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
    fn curve(&self) -> EntityId { self.draft().entities().iter().find(|e| e.what.is_curve()).expect("there is no curve").id }
    fn bow(&self) -> Arc<Spline> { if let Some(Entity::Spline(s)) = self.draft().entity(self.curve()) { s } else { panic!("this is no spline") } }
    fn shape(&self) -> Piece { self.draft().piece(self.curve()).unwrap() }
    /// The curve runs through this place.
    #[track_caller]
    fn passes(&self, x: f64, y: f64) { let p = Point2::new(x, y); let far = self.beside(x, y); assert!(far < 1e-5, "{p:?} lies {far} beside it: {:?}", self.draft().entities().iter().map(|e| (e.id, self.draft().piece(e.id))).collect::<Vec<_>>()); }
    /// How far a place is from the curve, between its ends.
    fn beside(&self, x: f64, y: f64) -> f64 { let (p, g) = (Point2::new(x, y), self.shape()); g.at(g.nearest(p)).0.dist(p) }
    /// The middle of the curve that is there.
    pub fn halfway(&self) -> (f64, f64) { let p = self.shape().at(0.5).0; (p.x, p.y) }
    /// The words stand somewhere, also in the middle of a text.
    pub fn shows(&self, words: &str) -> bool { self.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words))) }
    fn has(&self, f: impl Fn(&ConKind) -> bool) -> bool { self.draft().constraints().iter().any(|c| f(&c.kind)) }
}

#[test]
fn a_spline_through_points() {
    let mut d = Desk::sketch("spline");
    d.go("key B").click(-30.0, 0.0).click(-10.0, 15.0).click(10.0, -15.0).hover(20.0, 0.0);
    assert!(d.draft().entities().is_empty(), "it is kept only when it ends");
    // the last point goes back, the next one takes its place, and a double click ends it
    d.go("key Del").click(12.0, -10.0).twice(30.0, 5.0);
    assert_eq!(d.draft().entities().len(), 1, "{}", d.told());
    assert_eq!((d.bow().count(), d.bow().is_through()), (4, true));
    for (x, y) in [(-30.0, 0.0), (-10.0, 15.0), (12.0, -10.0), (30.0, 5.0)] { d.passes(x, y); }
    // the pencil goes on: one more, ended with Enter, and one ended with Esc
    d.click(-30.0, 25.0).click(0.0, 32.0).click(30.0, 25.0).go("key Enter");
    assert_eq!(d.draft().entities().len(), 2);
    d.click(-30.0, -25.0).click(0.0, -32.0).click(30.0, -25.0).go("key Esc");
    assert_eq!(d.draft().entities().len(), 3, "{}", d.told());
    // one step back is one curve
    d.go("key Esc; key Esc; key Ctrl Z");
    assert_eq!(d.draft().entities().len(), 2);
}

#[test]
fn a_closed_spline_becomes_a_body() {
    let mut d = Desk::sketch("blob");
    d.go("key B").click(-20.0, 0.0).click(0.0, -15.0).click(25.0, 0.0).click(0.0, 15.0).hover(-20.0, 0.0);
    d.click(-20.0, 0.0);
    assert!(d.bow().is_closed() && d.bow().count() == 4, "{}", d.told());
    assert_eq!(d.app().session().unwrap().know.regions.list.len(), 1);
    let area = d.app().session().unwrap().know.regions.list[0].area;
    d.go("key Esc; key E; type 10; key Enter");
    assert!((d.volume() - 10.0 * area).abs() < 1e-3 * area, "{} and not {}", d.volume(), 10.0 * area);
}

#[test]
fn a_curve_that_is_pulled() {
    let mut d = Desk::sketch("pulled");
    d.go("key B; click Is pulled").click(-30.0, 0.0).click(-10.0, 20.0).click(10.0, 20.0).twice(30.0, 0.0);
    let s = d.bow();
    assert_eq!((s.count(), s.is_through()), (4, false), "{}", d.told());
    // a cubic with four poles: its middle is an eighth of the ends and three eighths of the others
    d.passes(0.0, 15.0);
    // a pulling point is dragged
    d.go("key Esc; key Esc").pull((10.0, 20.0), (10.0, 28.0));
    d.passes(0.0, 18.0);
    // the choice is kept for the next curve, until it is changed
    d.go("key B; click Runs through").click(-30.0, -20.0).click(0.0, -30.0).twice(30.0, -20.0);
    assert!(d.draft().entities().iter().any(|e| matches!(&e.what, Entity::Spline(s) if s.is_through())));
}

#[test]
fn points_and_directions_of_a_curve() {
    let mut d = Desk::sketch("points");
    d.go("key B").click(-30.0, 0.0).click(0.0, 12.0).twice(30.0, 0.0).go("key Esc; key Esc");
    let (was, at) = (d.shape(), d.shape().at(0.25).0);
    // a point more leaves its form nearly as it was
    d.click(at.x, at.y);
    assert!(d.shows("It runs through its points."), "{:?}", d.app().session().unwrap().sel);
    d.go("click Add a point here");
    assert_eq!(d.bow().count(), 4, "{}", d.told());
    let now = d.shape();
    for i in 0..=20 { let p = was.at(f64::from(i) / 20.0).0; assert!(now.foot(p).dist(p) < 0.5, "{p:?}"); }
    // it is taken off again with Del, and with the button
    d.go("key Del");
    assert_eq!(d.bow().count(), 3, "{}", d.told());
    d.go("key Esc").click(0.0, 12.0).go("click Set the direction here");
    assert_eq!(d.bow().handles().count(), 1, "{}", d.told());
    // the handle is a helper line that a rule can hold: the curve is level at its middle and stays so
    let line = d.draft().entities().iter().find(|e| e.help && e.what.is_line()).expect("no handle").id;
    let mid = d.bow().pts[1];
    let mut t = d.draft().clone();
    t.add(ConKind::Upright(app_doc::app_sketch::Span::Line(line))).unwrap();
    t.solve();
    let e = t.entity(d.curve()).unwrap();
    let k = t.piece(d.curve()).unwrap();
    let w = k.nearest(t.point(mid).unwrap());
    assert!(k.at(w).1.x.abs() < 1e-6, "{e:?}");
    d.go("key Esc").click(0.0, 12.0).go("click Let the direction go");
    assert_eq!((d.bow().handles().count(), d.draft().entities().len()), (0, 1));
    // a curve keeps two points at least
    d.go("click Take it off the curve");
    assert_eq!(d.bow().count(), 2, "{}", d.told());
    d.go("key Esc").click(30.0, 0.0).go("key Del");
    assert!(d.draft().entities().is_empty() || d.bow().count() == 2, "{}", d.told());
}

#[test]
fn an_ellipse_with_typed_numbers() {
    let mut d = Desk::sketch("oval");
    d.take_pen("ellipse").click(0.0, 0.0).hover(20.0, 0.3).go("type 25; key Enter").hover(3.0, 9.0).go("type 12.5; key Enter; key Esc; key Esc");
    let Piece::Free(_) = d.shape() else { panic!() };
    d.passes(25.0, 0.0); d.passes(0.0, 12.5); d.passes(-25.0 * 0.6, -12.5 * 0.8);
    let list = &d.app().session().unwrap().know.regions.list;
    assert!(list.len() == 1 && (list[0].area - PI * 25.0 * 12.5).abs() < 1e-6, "{}", list[0].area);
    // its card has both numbers, and one of them is typed anew
    d.click(25.0 * 0.6, 12.5 * 0.8);
    assert!(d.says("Half length") && d.says("Half width"));
    d.go("type 30; key Enter");
    d.passes(30.0, 0.0); d.passes(0.0, 12.5);
    d.go("key Esc; key E; type 4; key Enter");
    assert!((d.volume() - PI * 30.0 * 12.5 * 4.0).abs() < 1e-2, "{}", d.volume());
}

#[test]
fn a_part_of_an_ellipse() {
    let mut d = Desk::sketch("arch");
    d.take_pen("ellipse").go("click A part").click(0.0, 0.0).click(30.0, 0.0).click(0.0, 15.0).click(30.0, 0.0).hover(20.0, 14.0).hover(0.0, 15.0).hover(-20.0, 14.0).click(-30.0, 0.0).go("key Esc; key Esc");
    assert_eq!(d.draft().entities().iter().filter(|e| !e.help).count(), 1, "{}", d.told());
    d.passes(0.0, 15.0); d.passes(30.0, 0.0); d.passes(-30.0, 0.0);
    assert!(d.beside(0.0, -15.0) > 20.0, "it goes the way of the hand");
    // a line closes it
    d.go("key L").click(-30.0, 0.0).click(30.0, 0.0).go("key Esc; key Esc");
    let list = &d.app().session().unwrap().know.regions.list;
    assert!(list.len() == 1 && (list[0].area - PI * 30.0 * 15.0 / 2.0).abs() < 1e-4, "{}", d.told());
}

#[test]
fn a_conic_between_two_lines() {
    let mut d = Desk::sketch("conic");
    d.go("key L").click(-30.0, -20.0).click(-30.0, 0.0).go("key Esc").click(0.0, 20.0).click(30.0, 20.0).go("key Esc; key Esc");
    // it leaves both lines smoothly where the pointer comes near that corner
    d.take_pen("conic").click(-30.0, 0.0).click(0.0, 20.0).hover(-29.6, 19.5);
    assert_eq!(d.app().pointer_word().map(|w| String::from(w.0)).as_deref(), Some("Smooth at both ends"));
    d.click(-29.6, 19.5).hover(-22.0, 13.0).go("type 0.5; key Enter; key Esc; key Esc");
    let id = d.curve();
    assert!((d.draft().rho(id).unwrap() - 0.5).abs() < 1e-9, "{}", d.told());
    // a parabola: halfway between the corner and the middle of the ends
    d.passes(-22.5, 15.0);
    assert_eq!(d.draft().constraints().iter().filter(|c| matches!(c.kind, ConKind::Tangent(..))).count(), 2);
    d.click(-22.5, 15.0);
    assert!(d.shows("A parabola."));
    d.go("type 0.7; key Enter");
    assert!((d.draft().rho(id).unwrap() - 0.7).abs() < 1e-9, "{}", d.told());
    d.passes(-15.0 - 15.0 * 0.7, 10.0 + 10.0 * 0.7);
    assert!(d.shows("A hyperbola."));
    d.go("type 1.5; key Enter");
    assert!((d.draft().rho(id).unwrap() - 0.7).abs() < 1e-9, "a fullness of 1 and more is no curve");
}

#[test]
fn a_curve_takes_the_other_tools() {
    // a corner between a line and a curve is rounded
    let mut d = Desk::sketch("others");
    d.go("key L").click(-30.0, 20.0).click(-30.0, -10.0).go("key Esc; key B").click(-30.0, -10.0).click(0.0, -14.0).twice(30.0, 0.0).go("key Esc; key Esc; key F").click(-30.0, -10.0).go("type 4; key Enter; key Esc");
    let s = d.draft();
    let arc = s.entities().iter().find(|e| matches!(e.what, Entity::Arc { .. })).unwrap_or_else(|| panic!("{}", d.told()));
    assert!((s.radius(arc.id).unwrap() - 4.0).abs() < 1e-6);
    assert_eq!(s.constraints().iter().filter(|c| matches!(c.kind, ConKind::Tangent(..))).count(), 2);
    // a line across it cuts off what is outside
    d.go("key L").click(15.0, -25.0).click(15.0, 25.0).go("key Esc; key Esc; key T").click(28.0, -1.5).go("key Esc");
    let e = d.shape();
    assert!((e.start().x.max(e.end().x) - 15.0).abs() < 1e-6, "{:?} {:?} {}", e.start(), e.end(), d.told());
    // and it is mirrored
    let mut d = Desk::sketch("mirrored");
    d.go("key L").click(0.0, -25.0).click(0.0, 25.0).go("key Esc; key Esc; key B").click(5.0, 0.0).click(15.0, 12.0).twice(30.0, 5.0).go("key Esc; key Esc").click(15.0, 12.0);
    let p = d.shape().at(0.7).0;
    d.go("key Esc").click(p.x, p.y).go("click Mirror").click(0.0, -22.0).go("key Esc");
    let all: Vec<Piece> = d.draft().entities().iter().filter(|e| e.what.is_curve()).filter_map(|e| d.draft().piece(e.id)).collect();
    assert_eq!(all.len(), 2, "{}", d.told());
    assert!(all.iter().any(|g| g.foot(Point2::new(-p.x, p.y)).dist(Point2::new(-p.x, p.y)) < 1e-6));
}

#[test]
fn rules_for_curves() {
    let mut d = Desk::sketch("rules");
    d.go("key B").click(-30.0, 0.0).click(-10.0, 12.0).twice(10.0, 0.0).go("key Esc; key Esc; key L").click(10.0, 0.0).click(30.0, 8.0).go("key Esc; key Esc");
    let p = d.shape().at(0.3).0;
    let q = d.at(24.0, 5.6);
    d.click(p.x, p.y).go(&format!("click {q} +shift"));
    assert!(d.says("Tangent"), "no rule is offered: {}", d.told());
    d.go("click Tangent");
    assert!(d.has(|k| matches!(k, ConKind::Tangent(..))), "{}", d.told());
    let line = d.draft().entities().iter().find(|e| e.what.is_line()).and_then(|e| d.draft().piece(e.id)).unwrap();
    let (a, b) = (line.at(0.0).1, d.shape().at(1.0).1);
    assert!(a.cross(b).abs() < 1e-6 * a.norm() * b.norm());
}
