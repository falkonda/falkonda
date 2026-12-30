//! Edges of the part in a drawing, at the desk: taken over with a click, and gone with the part when that changes.
use crate::walk::Desk;
use app_doc::app_sketch::{Entity, Point2};
use app_doc::{At, Key};

impl Desk {
    pub fn at(&self, x: f64, y: f64) -> String { let p = self.app().flat().unwrap().px(Point2::new(x, y)); format!("{} {}", p.x, p.y) }
    fn drawn(&self) -> usize { self.app().session().unwrap().base().entities().len() }
    fn ties(&self) -> usize { self.app().session().unwrap().ties.len() }
}

#[test]
fn a_drawing_with_edges_of_the_part() {
    let mut d = Desk::block("edges", 60.0, 40.0, 10.0);
    d.go("key H").hit(10.0, 5.0, 10.0).go("type 12; key Enter; key Esc");
    // a sketch on its top, and the edges that lie there
    d.hit(-20.0, 5.0, 10.0).go("key Shift S");
    assert!(d.app().session().is_some(), "no sketch is open: {}", d.told());
    d.go("key P");
    assert!(d.says("One click takes") && d.says("They follow when the part or the other sketch changes."));
    let p = d.at(30.0, 4.0);
    d.go(&format!("move {p}"));
    assert_eq!(d.app().pointer_word().map(|w| w.0).as_deref(), Some("Edge of Block"));
    d.go(&format!("click {p}"));
    assert_eq!((d.drawn(), d.ties(), d.told()), (4, 4, "4 lines projected. They follow when that changes."));
    d.go(&format!("click {p}"));
    assert_eq!((d.drawn(), d.told()), (4, "This is in the sketch already"));
    // one step back takes all four away, and only one of them comes when that is asked for
    d.go("key Ctrl Z");
    assert_eq!((d.drawn(), d.ties()), (0, 0));
    d.go("click One line").go(&format!("click {p}"));
    assert_eq!((d.drawn(), d.ties()), (1, 1));
    // the rest as well, then the drawing is held all around, and a copy of it further in follows too
    d.go("click The whole outline").go(&format!("click {p}"));
    assert_eq!((d.drawn(), d.ties(), d.app().session().unwrap().know.state.free), (4, 4, 0));
    let q = d.at(27.0, 4.0);
    d.go("key O").go(&format!("click {q}")).go("type 5; key Enter; key Esc");
    assert_eq!(d.drawn(), 8);
    // the ring between them becomes a rim
    d.go("key E; type 3; key Enter");
    let rim = |w: f64, l: f64| (w * l - (w - 10.0) * (l - 10.0)) * 3.0;
    let was = d.volume();
    let gain = 20.0 * 40.0 * 10.0 + rim(80.0, 40.0) - rim(60.0, 40.0);
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit(|p| p.set_text(&At::Step(id, Key::new("w")), "80")).unwrap();
    d.go("wait 300");
    assert!((d.volume() - was - gain).abs() < 1e-3, "{} and not {gain}", d.volume() - was);

    // a line that lets go of its edge stays behind
    let sk = d.app().work().unwrap().part.steps.iter().find(|s| s.sketch().is_some()).unwrap().id;
    d.s.f.app.open_sketch(sk);
    let q = d.at(40.0, 4.0);
    d.go(&format!("click {q}"));
    assert!(d.says("Projected. It goes where the original goes."));
    d.go("click Let go of the original");
    assert_eq!(d.ties(), 3);
    let k = d.app().session().unwrap().base();
    assert!(k.entities().iter().any(|e| matches!(e.what, Entity::Line { a, b } if (k.point(a).unwrap().x - 40.0).abs() < 1e-6 && (k.point(b).unwrap().x - 40.0).abs() < 1e-6)));
}
