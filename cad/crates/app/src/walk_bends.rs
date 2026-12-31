//! Equal curvature and the comb that shows it, at the desk.
use crate::walk::Desk;
use app_doc::app_sketch::{ConKind, Entity, EntityId, Piece, Point2, PointId, Sketch};

impl Desk {
    fn seamed(&self) -> &Sketch { &self.app().session().expect("no sketch is open").sk }
    fn sort_of(&self, f: impl Fn(&Entity) -> bool) -> EntityId { self.seamed().entities().iter().find(|e| !e.help && f(&e.what)).expect("there is no such thing").id }
    /// How much the line and the curve that begins at its end are off: by direction as the sine, and by bend.
    fn seam(&self) -> (f64, f64) {
        let one = |id: EntityId| -> Piece { self.seamed().piece(id).unwrap() };
        let (l, c) = (one(self.sort_of(Entity::is_line)), one(self.sort_of(Entity::is_curve)));
        let (u, v) = (l.at(1.0).1, c.at(0.0).1);
        (u.cross(v).abs() / (u.norm() * v.norm()), c.bend(0.0).abs())
    }
    pub fn along(&self, t: f64) -> Point2 { self.seamed().piece(self.sort_of(Entity::is_curve)).unwrap().at(t).0 }
    fn tip(&self) -> PointId { let Some(Entity::Spline(s)) = self.seamed().entity(self.sort_of(Entity::is_curve)) else { panic!("no spline") }; let b = s.bends().next().expect("no point for the bend")[2]; b }
    /// How many strokes the comb adds to the picture.
    fn teeth(&self) -> usize {
        let (a, t) = (self.app(), crate::theme::of(false, false));
        let (s, f) = (a.session().unwrap(), a.flat().unwrap());
        let mut o = crate::sketch::flat::Inks::default();
        crate::sketch::comb::draw(s, &s.sk, &f, t, &mut o);
        o.0.len()
    }
}

/// A level line and a spline that goes on from its end.
pub fn joined(d: &mut Desk) {
    d.go("key L").click(-34.0, -8.0).click(-14.0, -8.0).go("key Esc; key Esc; key B").click(-14.0, -8.0).click(6.0, 8.0).twice(28.0, -4.0).go("key Esc; key Esc");
}
pub fn both(d: &mut Desk) {
    let p = d.along(0.3);
    let q = d.at(p.x, p.y);
    d.click(-26.0, -8.0).go(&format!("click {q} +shift"));
}

#[test]
fn a_line_runs_into_a_curve_without_a_step() {
    let mut d = Desk::sketch("seam");
    joined(&mut d);
    assert!(d.seam().1 > 1e-3 || d.seam().0 > 1e-3);
    both(&mut d);
    assert!(d.says("Equal curvature"), "no rule is offered: {}", d.told());
    d.go("click Equal curvature");
    assert!(d.seamed().constraints().iter().any(|c| matches!(c.kind, ConKind::Curvature(..))), "{}", d.told());
    let (w, k) = d.seam();
    assert!(w < 1e-7 && k < 1e-7, "{w} {k}");
    // the line kept its place, and the curve its points
    let l = d.seamed().piece(d.sort_of(Entity::is_line)).unwrap();
    assert!(l.at(0.0).0.dist(Point2::new(-34.0, -8.0)) + l.at(1.0).0.dist(Point2::new(-14.0, -8.0)) < 1e-6);
    // one step back takes the rule and what came with it away
    d.go("key Ctrl Z");
    assert!(d.seamed().constraints().iter().all(|c| !matches!(c.kind, ConKind::Curvature(..))) && d.seamed().entities().len() == 2);
    d.go("key Ctrl Shift Z");
    // it is kept in the file
    assert_eq!(&Sketch::from_text(&d.seamed().to_text()).unwrap(), d.seamed());
    // the comb: none before it is asked for, then along the curve and the line that runs into it
    let p = d.along(0.3);
    d.go("key Esc; key Esc").click(p.x, p.y);
    assert_eq!(d.teeth(), 0);
    d.go("click Show the curvature comb");
    let n = d.teeth();
    assert!(n > 30, "{n} strokes");
    assert!(d.says("Tightest radius"), "{}", d.told());
    d.go("click Hide the curvature comb");
    assert_eq!(d.teeth(), 0);
}

#[test]
fn an_end_bends_as_it_is_told() {
    let mut d = Desk::sketch("told");
    joined(&mut d);
    d.click(28.0, -4.0).go("click Set the bend here");
    let (b, k) = (d.tip(), |d: &Desk| d.seamed().piece(d.sort_of(Entity::is_curve)).unwrap().bend(1.0));
    // a new one changes nothing, and the comb shows what it does
    let was = k(&d);
    assert!(d.teeth() > 30);
    let p = d.seamed().point(b).unwrap();
    let f = d.app().flat().unwrap();
    let (a, z) = (f.px(p), f.px(p + Point2::new(3.0, 6.0)));
    d.go("key Esc; key Esc").go(&format!("drag {} {} {} {}", a.x, a.y, z.x - a.x, z.y - a.y));
    assert!((k(&d) - was).abs() > 1e-3, "{was} {}: {}", k(&d), d.told());
    d.go("key Esc").click(28.0, -4.0).go("click Let the bend go");
    let Some(Entity::Spline(s)) = d.seamed().entity(d.sort_of(Entity::is_curve)) else { panic!() };
    assert_eq!((s.bends().count(), s.handles().count()), (0, 1), "the direction stays");
}
