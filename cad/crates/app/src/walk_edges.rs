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
    assert_eq!(d.app().pointer_word().map(|w| String::from(w.0)).as_deref(), Some("Edge of Box"));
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
    d.s.f.app.edit(|p| p.set_text(&At::Step(id, Key::new("w")), "80").map_err(Into::into)).unwrap();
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

#[test]
fn a_sketch_through_the_middle_takes_what_it_cuts() {
    let mut d = Desk::block("cuts", 60.0, 40.0, 10.0);
    d.go("key H").hit(10.0, 0.0, 10.0).go("type 12; key Enter; key Esc");
    d.s.f.app.edit(|p| { let l: Vec<u32> = p.steps.iter().map(|s| s.id).collect(); for i in l { if let Some(app_doc::steps::Does::Hole(h)) = p.step_mut(i).map(|s| &mut s.does) { (h.fit, h.head, h.d) = (app_doc::steps::Fit::Plain, app_doc::steps::Head::None, 12.0.into()); } } Ok(()) }).unwrap();
    d.go("key Esc; key Shift S; key 2; wait 400");
    assert!(d.app().session().is_some(), "no sketch is open: {}", d.told());
    d.go("key P; click Cut through; wait 50");
    let l = |d: &Desk| d.app().session().unwrap().know.regions.list.iter().map(|r| r.area.round()).sum::<f64>();
    // the outline on one side of the hole, and then all of it with a click inside
    let p = d.at(-30.0, 5.0);
    d.go(&format!("move {p}"));
    assert_eq!(d.app().pointer_word().map(|w| String::from(w.0)).as_deref(), Some("Cut through Box"));
    d.go(&format!("click {p}"));
    assert_eq!((d.drawn(), d.ties(), d.told(), l(&d)), (4, 4, "4 lines projected. They follow when that changes.", 340.0));
    let p = d.at(30.0, 5.0);
    d.go(&format!("click {p}"));
    assert_eq!((d.drawn(), l(&d), d.app().session().unwrap().know.state.free), (8, 480.0, 0));
    // the way back to what is seen from above
    d.go("click Seen from above; wait 50; key Esc; key Esc");
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit(|p| p.set_text(&At::Step(id, Key::new("w")), "80").map_err(Into::into)).unwrap();
    d.go("wait 400");
    assert_eq!(l(&d), 680.0, "{}", d.told());
}

/// Two pipes that cross, and an empty sketch on a plane that leans over them.
pub fn pipes(d: &mut Desk) {
    use app_doc::steps::*;
    let mut leaning = String::new();
    d.s.f.app.edit(|p| {
        p.add(Does::Simple(Simple { shape: Outline::Circle, d: 20.0.into(), h: 60.0.into(), ..Default::default() }));
        let mut k = app_doc::app_sketch::Sketch::new();
        k.circle([1.0, 30.0], 6.0).map_err(|r| r.why)?;
        let of = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(k), ..Default::default() }));
        p.add(Does::Extrude(Extrude { of, h: 40.0.into(), result: Blend::Join, ..Default::default() }));
        let q = p.add(Does::Plane(Plane { from: On::Top, d: 70.0.into(), about: Axis::X, angle: 30.0.into(), ..Default::default() }));
        leaning = p.step(q).unwrap().name.clone();
        Ok(())
    }).unwrap();
    d.go(&format!("wait 600; step {leaning}; key Shift S; wait 400"));
}

#[test]
fn curves_come_as_they_are() {
    let mut d = Desk::new("pipes");
    d.go("home; click New project; key Enter");
    pipes(&mut d);
    assert!(d.app().session().is_some(), "no sketch is open: {}", d.told());
    d.go("key P; wait 200");
    // the rim of the upright one is an ellipse from here, in one piece
    let rim = |d: &Desk| d.app().session().unwrap().know.regions.list.iter().map(|r| r.area).fold(0.0, f64::max);
    let ends = d.at(10.0, 0.0);
    d.go(&format!("move {ends}; wait 50; click {ends}"));
    assert_eq!((d.drawn(), d.ties()), (1, 1), "{}", d.told());
    let k = d.app().session().unwrap().base().clone();
    assert!(matches!(k.entities()[0].what, Entity::Ellipse { ends: None, .. }), "{:?}", k.entities());
    let area = rim(&d);
    assert!((area - std::f64::consts::PI * 100.0 * 30f64.to_radians().cos()).abs() < 1e-6, "{area}");
    // where the pipes meet it is a free curve, and both can be worked with: a copy at a distance
    d.go("key Esc; key Esc; key O").click(12.0, 0.0).go("type 2; key Enter; key Esc; key Esc; wait 100");
    let all = |d: &Desk| d.app().session().unwrap().know.regions.list.iter().map(|r| r.area).sum::<f64>();
    assert!(all(&d) > area + 100.0 && d.drawn() == 2, "{} {}", all(&d), d.told());
    // it goes along when the pipe gets wider
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit(|p| p.set_text(&At::Step(id, Key::new("d")), "24").map_err(Into::into)).unwrap();
    d.go("wait 600");
    let k = d.app().session().unwrap().base().clone();
    let g = k.piece(k.entities()[0].id).unwrap();
    assert!((0..20).map(|i| g.at(i as f64 / 20.0).0).all(|p| p.x.abs() < 12.0 + 1e-6), "{g:?}");
    assert!(d.app().work().unwrap().built.as_ref().unwrap().steps.iter().all(|s| s.remarks.is_empty()));
}
