//! Curves in space at the desk: springs, spirals and pipes, from the first click to the body.
use crate::walk::Desk;
use app_doc::steps::*;
use kern_math::Vec3;
use std::f64::consts::PI;

impl Desk {
    fn coil(&self) -> &Curve { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Curve(c) = &s.does { Some(c) } else { None }).expect("there is no curve") }
    /// Writes one of the three sums of a formula.
    pub fn law(&mut self, i: usize, s: &str) {
        let p = self.s.f.ui.rect(crate::curve::law_key(i)).expect("there is no such field").mid();
        self.go(&format!("click {} {}; key Ctrl A; type {s}", p.x, p.y));
    }
    fn led(&self) -> &Sweep { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Sweep(c) = &s.does { Some(c) } else { None }).expect("there is no sweep") }
    fn stops(&self) -> Vec<Vec3> { self.app().work().unwrap().stops(self.coil()) }
    fn drags(&mut self, a: Vec3, b: Vec3) -> &mut Self { let (p, q) = (self.on(a.x, a.y, a.z), self.on(b.x, b.y, b.z)); self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y)) }
}
/// How long a helix is that begins at `r` and grows by `grow` with each turn.
fn long(r: f64, pitch: f64, turns: f64, grow: f64) -> f64 { (0..50_000).map(|i| (2.0 * PI * (r + grow * turns * (i as f64 + 0.5) / 5e4)).hypot(pitch).hypot(grow) * turns / 5e4).sum() }

#[test]
fn a_spring() {
    let mut d = Desk::empty("spring");
    d.go("key Shift W; type 24; key Tab; type 40; key Tab; type 8; key Enter");
    assert_eq!((d.steps(), d.volume()), (vec!["Helix"], 0.0), "{}", d.told());
    let c = d.coil().clone();
    assert_eq!((c.d.0.as_str(), c.h.0.as_str(), c.pitch.0.as_str()), ("24", "40", "8"));
    // sweep finds the curve by itself and leads a wire along it
    d.go("key W");
    assert_eq!(d.led().wire, Some(3.0.into()));
    d.go("type 2; key Enter");
    d.holds(PI * long(12.0, 8.0, 5.0, 0.0));
    // a tube in place of the wire, and back
    d.go("step Wire").go("key Enter").go("click Tube");
    assert_eq!(d.led().wall, Some(0.3.into()));
    d.go("key Enter");
    d.holds(PI * (1.0 - 0.49) * long(12.0, 8.0, 5.0, 0.0));
    assert_eq!(d.steps(), ["Helix", "Tube"]);
}

/// The switch is there for a helix alone.
#[test]
fn a_wire_in_the_plane_of_the_axis() {
    let mut d = Desk::empty("axial");
    d.go("key Shift W; type 24; key Tab; type 40; key Tab; type 8; key Enter; key W; type 2; click In the plane of the axis");
    assert!(d.led().axial, "{}", d.told());
    d.go("key Enter");
    d.holds(PI * 2.0 * PI * 12.0 * 5.0);
    let mut d = Desk::empty("axial cone");
    d.go("key Shift W; click Cone; key Enter; key W");
    assert!(d.says("Path") && !d.says("In the plane of the axis"));
}

#[test]
fn a_cone_and_a_spiral() {
    let mut d = Desk::empty("cone");
    d.go("key Shift W; click Cone; click Turns; type 5; key Enter");
    let c = d.coil().clone();
    assert!(c.counted && c.d2 == Some(10.0.into()), "{c:?}");
    d.go("key Shift W; click Spiral");
    assert_eq!(d.coil().how, Bow::Spiral);
    d.go("click Left-handed; key Enter");
    assert!(d.coil().left);
    assert_eq!(d.steps(), ["Helix", "Spiral"]);
}

#[test]
fn a_pipe_through_points() {
    let mut d = Desk::empty("pipe");
    d.go("key Shift W; click Points").hit(-30.0, 0.0, 0.0).hit(0.0, 20.0, 0.0).hit(30.0, 0.0, 0.0);
    assert_eq!(d.stops(), [Vec3::new(-30.0, 0.0, 0.0), Vec3::new(0.0, 20.0, 0.0), Vec3::new(30.0, 0.0, 0.0)], "{}", d.told());
    // the last one is chosen: its arrow lifts it, and a drag moves it in its own height
    let g = crate::tools::grips(d.app());
    assert_eq!(g.len(), 3);
    let m = d.s.f.ui.rect(app_ui::el::key(("grip", g[2].place))).expect("the arrow is not in the view").mid();
    let by = d.on(30.0, 0.0, 15.0) - d.on(30.0, 0.0, 0.0);
    d.go(&format!("drag {} {} {} {}", m.x, m.y, by.x, by.y));
    let z = d.stops()[2].z;
    assert!((z - 15.0).abs() < 1.01 && (d.stops()[2].x, d.stops()[2].y) == (30.0, 0.0), "{:?}", d.stops());
    d.drags(Vec3::new(30.0, 0.0, z), Vec3::new(40.0, -10.0, z));
    assert!(d.stops()[2].dist(Vec3::new(40.0, -10.0, z)) < 1.01 && d.stops()[2].z == z, "{:?}", d.stops());
    // a further one goes on level with it, and Del takes it out again
    d.hit(50.0, 10.0, z);
    assert!(d.stops().len() == 4 && d.stops()[3].z == z, "{:?}", d.stops());
    d.go("key Del");
    assert_eq!(d.stops().len(), 3);
    // straight, with round corners, and a wire along it
    d.go("click Straight; key Enter; key W; type 3; key Enter");
    assert!(d.volume() > 0.0, "{}", d.told());
    let w = d.app().work().unwrap();
    let l = app_engine::length(w.built.as_ref().unwrap().steps[0].did.way.as_ref().unwrap());
    d.holds(PI * 2.25 * l);
}

#[test]
fn a_ring_through_points_closes_on_its_first() {
    let mut d = Desk::empty("ring");
    d.go("key Shift W; click Points").hit(-20.0, 0.0, 0.0).hit(0.0, -20.0, 0.0).hit(20.0, 0.0, 0.0).hit(0.0, 20.0, 0.0).hit(-20.0, 0.0, 0.0);
    assert!(d.coil().closed && d.stops().len() == 4, "{:?}", d.coil());
    // opened again; a click on a point that is not the last one only chooses it
    d.go("click Closed");
    assert!(!d.coil().closed);
    d.hit(0.0, -20.0, 0.0).hit(-20.0, 0.0, 0.0);
    assert!(!d.coil().closed && d.stops().len() == 4);
    d.go("click Closed");
    assert!(d.coil().closed);
    d.go("key Enter; key W; type 4; key Enter");
    let w = d.app().work().unwrap();
    let l = app_engine::length(w.built.as_ref().unwrap().steps[0].did.way.as_ref().unwrap());
    d.holds(PI * 4.0 * l);
}

/// A sketch that lies anywhere is put at the start of a curve.
#[test]
fn a_sketch_goes_along_a_curve() {
    let mut d = Desk::sketch("band");
    d.go("key R").click(-1.5, -0.5).go("type 3; key Tab; type 1; key Enter; key Esc; key Enter");
    d.go("key Shift W; key Enter");
    d.go("key W");
    assert!(d.led().put && d.led().wire.is_none(), "{:?}", d.led());
    d.go("key Enter");
    assert!(d.volume() > 0.0, "{}", d.told());
}

#[test]
fn on_a_block() {
    let mut d = Desk::block("block", 60.0, 40.0, 12.0);
    // corners, faces and the space beside it
    d.go("key Shift W; click Points").hit(30.0, -20.0, 12.0).hit(0.0, 0.0, 12.0);
    assert_eq!(d.stops(), [Vec3::new(30.0, -20.0, 12.0), Vec3::new(0.0, 0.0, 12.0)]);
}

/// A curve from a formula: from the ready ones, typed, with a parameter, and with a mistake that says what it is.
#[test]
fn a_formula_makes_a_curve() {
    let mut d = Desk::empty("formula");
    d.go("key Shift W; click Formula");
    assert_eq!((d.coil().how.clone(), d.coil().fy.0.as_str()), (Bow::Formula, "10 * sin(2 * t)"));
    assert_eq!(d.steps(), ["Formula curve"]);
    d.go("click Examples; click Coil around a ring");
    assert_eq!((d.coil().fz.0.as_str(), d.coil().high.0.as_str()), ("5 * sin(12*t)", "360"));
    // each sum is a field of its own, and the curve follows with every key
    d.law(0, "10*cos(t)");
    d.law(1, "10*sin(t)");
    d.law(2, "t/72*foo");
    assert!(d.says("Z: No parameter is called foo"), "{}", d.told());
    d.law(2, "t/72");
    assert!(!d.says("Z: No parameter is called foo"));
    let c = d.coil();
    assert_eq!([&c.fx, &c.fy, &c.fz].map(|n| n.0.as_str()), ["10*cos(t)", "10*sin(t)", "t/72"]);
    // that is one turn of a helix, five high
    d.go("key Enter; key W; type 2; key Enter");
    assert_eq!(d.steps(), ["Formula curve", "Wire"]);
    let v = PI * (20.0 * PI).hypot(5.0);
    assert!((d.volume() / v - 1.0).abs() < 1e-4, "{} instead of {v}", d.volume());
    // every ready one can carry what Sweep begins with
    for i in [0, 1, 2, 4, 5] {
        let mut d = Desk::empty("ready");
        d.go("key Shift W; click Formula; click Examples").go(&format!("click {}", crate::curve::LAWS[i].0.english()));
        d.go("key Enter; key W; key Enter");
        assert!(d.steps() == ["Formula curve", "Wire"] && d.volume() > 0.0, "{}: {}", crate::curve::LAWS[i].0.english(), d.told());
    }
    // it opens again with what was typed
    d.go("step Formula curve; key Enter");
    assert!(d.says("t from") && d.s.f.ui.rect(crate::curve::law_key(2)).is_some());
}

/// A curve from a formula is projected into a sketch with one click, makes a plate there, and the plate follows the formula.
#[test]
fn a_formula_shapes_a_plate() {
    let mut d = Desk::empty("plate");
    d.go("key Shift W; click Formula");
    for (i, s) in ["(20+3*cos(8*t))*cos(t)", "(20+3*cos(8*t))*sin(t)", "4*sin(t)"].into_iter().enumerate() { d.law(i, s); }
    d.go("key Enter; key Shift S; key 1; key P");
    let p = d.at(23.0, 0.0);
    d.go(&format!("move {p}"));
    assert_eq!(d.app().pointer_word().map(|w| String::from(w.0)).as_deref(), Some("Formula curve"));
    d.go(&format!("click {p}"));
    let s = |d: &Desk| { let s = d.app().session().unwrap(); (s.base().entities().len(), s.ties.len(), s.know.state.free, s.know.regions.list.len()) };
    assert_eq!(s(&d), (2, 2, 0, 1), "{}", d.told());
    d.go(&format!("click {p}"));
    assert_eq!(d.told(), "This is in the sketch already");
    // its many points belong to the formula: a click on one of them means the curve
    d.go("key Esc").go(&format!("click {p}"));
    d.go("key E; type 5; key Enter");
    let plate = |k: f64| PI * (400.0 + k * k / 2.0) * 5.0;
    assert!((d.volume() / plate(3.0) - 1.0).abs() < 1e-5, "{} instead of {}", d.volume(), plate(3.0));
    d.go("step Formula curve; key Enter");
    d.law(0, "(20+5*cos(8*t))*cos(t)");
    d.law(1, "(20+5*cos(8*t))*sin(t)");
    d.go("key Enter; wait 500");
    assert!((d.volume() / plate(5.0) - 1.0).abs() < 1e-5, "{} instead of {}: {}", d.volume(), plate(5.0), d.told());
}

/// What is left on both sides of a cut goes on following.
#[test]
fn both_parts_of_a_projected_curve_follow() {
    let mut d = Desk::empty("halves");
    d.go("key Shift W; click Formula");
    for (i, s) in ["t/9", "5*sin(t)", "0"].into_iter().enumerate() { d.law(i, s); }
    d.go("key Enter; key Shift S; key 1; key P");
    let p = d.at(10.0, 5.0);
    d.go(&format!("click {p}; key Esc; key L")).click(15.0, -12.0).click(15.0, 12.0).go("key Esc; key L").click(25.0, -12.0).click(25.0, 12.0).go("key Esc; key Esc; key T");
    let q = d.at(20.0, 0.0);
    d.go(&format!("click {q}"));
    let s = d.app().session().unwrap();
    assert_eq!((s.base().entities().len(), s.ties.len()), (4, 2), "{}", d.told());
    d.go("key Ctrl Z");
    assert_eq!(d.app().session().unwrap().ties.len(), 1);
}

/// Two views of one curve: from above a wave, from the front an arc.
pub fn two_views(d: &mut Desk) {
    use app_doc::app_sketch::{Place, Sketch as Paper};
    let (mut a, mut b) = (Paper::new(), Paper::new());
    let l: Vec<Place> = [[-30.0, 0.0], [-10.0, 9.0], [10.0, -9.0], [30.0, 0.0]].map(Into::into).to_vec();
    a.spline(&l, false).unwrap();
    b.arc([0.0, -20.0], [35.0, 15.0], [-35.0, 15.0]).unwrap();
    d.s.f.app.edit(|q| { for (on, k) in [(On::Top, a), (On::Front, b)] { q.add(Does::Sketch(Sketch { on, draw: Drawing(k), ..Default::default() })); } Ok(()) }).unwrap();
    d.go("wait 300; key Home; wait 300");
}

#[test]
fn two_sketches_and_a_wire_along_the_curve_they_make() {
    let mut d = Desk::empty("two views");
    two_views(&mut d);
    // two new sketches that look different ways need no click at all
    d.tool("meet").go("wait 300");
    let m = |d: &Desk| if let Does::Meet(m) = d.last() { m.clone() } else { panic!("{:?}", d.last()) };
    assert!(m(&d).a.of != 0 && m(&d).b.of != 0 && d.app().work().unwrap().failed() == 0);
    d.go("key Enter; wait 300");
    assert_eq!(d.steps().last(), Some(&"Intersection curve"));
    assert_eq!(d.app().work().unwrap().free_curves().len(), 1);
    // a wire takes it by itself
    d.go("key W; type 2; key Enter; wait 300");
    assert_eq!(d.steps().last(), Some(&"Wire"));
    assert!(d.volume() > PI * 60.0 && d.volume() < PI * 90.0, "{}", d.volume());
    // and it follows when a sketch changes
    let was = d.volume();
    d.s.f.app.edit(|q| { let id = q.steps[1].id; let k = q.step_mut(id).unwrap().sketch_mut().unwrap(); *k = app_doc::app_sketch::Sketch::new(); k.line([-35.0, 0.0], [35.0, 0.0]).unwrap(); Ok(()) }).unwrap();
    d.go("wait 300");
    assert!(d.volume() < was && d.app().work().unwrap().failed() == 0, "{} {was}", d.volume());
}

#[test]
fn a_curve_where_two_shafts_meet() {
    let mut d = Desk::empty("shafts");
    let pipe = |on: On, w: f64| Does::Simple(Simple { on, shape: Outline::Circle, d: w.into(), h: 60.0.into(), to: app_doc::steps::To::Both, result: Blend::New, ..Default::default() });
    d.s.f.app.edit(|q| { q.add(pipe(On::Top, 24.0)); q.add(pipe(On::Front, 14.0)); Ok(()) }).unwrap();
    d.go("wait 300; key Home; wait 300; key Esc");
    d.tool("meet");
    assert_eq!((d.waits().as_str(), d.app().work().unwrap().failed()), ("Click a line of a sketch, a face or a plane", 0));
    let round = |d: &Desk, k: usize| { let s = &d.app().work().unwrap().shown[k]; s.solid.faces.iter().zip(&s.seen.faces).find(|f| matches!(f.1.sits, kern_occt::show::Sits::Cylinder { .. })).map(|f| crate::work::Sel::Face(*f.0)).unwrap() };
    let (a, b) = (round(&d, 0), round(&d, 1));
    d.s.f.app.give(&a);
    d.go("wait 100");
    assert_eq!((d.waits().as_str(), d.app().tool().unwrap().slot), ("Click what it meets: a line of a sketch, a face or a plane", Some(crate::tools::Slot::By)));
    d.s.f.app.give(&b);
    d.go("wait 300");
    assert!(d.says("They meet in 2 curves"));
    let mid = |d: &Desk| { let w = d.app().work().unwrap(); let l = w.trails(w.part.steps.last().unwrap().id).unwrap(); l[0].1.iter().map(|p| p.y).sum::<f64>() };
    let was = mid(&d);
    // both show, and a click on the other one takes it
    let other = { let w = d.app().work().unwrap(); let (l, now) = w.meetings().unwrap(); w.seen_at(l[1 - now][l[1 - now].len() / 3]) };
    d.go(&format!("click {} {}; wait 300", other.x, other.y));
    assert!(mid(&d) * was < 0.0 && matches!(d.last(), Does::Meet(m) if m.which == 1 && !m.b.is_empty()), "{:?}", d.last());
    // the same face again leaves the field
    d.s.f.app.give(&b);
    d.go("wait 100");
    assert!(matches!(d.last(), Does::Meet(m) if m.b.is_empty()), "{:?}", d.last());
    d.go("key Esc; wait 100");
    assert_eq!(d.steps(), ["Cylinder", "Cylinder 2"]);
}

/// Two lines that look different ways, with a gap between them.
pub fn two_ends(d: &mut Desk) {
    use app_doc::app_sketch::Sketch as Paper;
    let (mut a, mut b) = (Paper::new(), Paper::new());
    a.line([-50.0, 0.0], [-15.0, 0.0]).unwrap();
    b.line([20.0, 25.0], [20.0, 55.0]).unwrap();
    d.s.f.app.edit(|q| { for (on, k) in [(On::Top, a), (On::Right, b)] { q.add(Does::Sketch(Sketch { on, draw: Drawing(k), ..Default::default() })); } Ok(()) }).unwrap();
    d.go("wait 300; key Home; wait 300");
}

#[test]
fn a_bridge_from_end_to_end() {
    let mut d = Desk::empty("bridge");
    two_ends(&mut d);
    d.tool("bridge");
    assert_eq!((d.waits().as_str(), d.app().work().unwrap().failed()), ("Click a line, an edge or a curve near its end", 0));
    let q = |d: &Desk| if let Does::Bridge(q) = d.last() { q.clone() } else { panic!("{:?}", d.last()) };
    // near the end it is that end, and the second click goes to the second one by itself
    for (x, y, z) in [(-20.0, 0.0, 0.0), (0.0, 20.0, 30.0)] { d.hit(x, y, z).go("wait 300"); }
    let b = q(&d);
    assert!(b.a.last && !b.b.is_empty() && !b.b.last && b.a.of != b.b.of, "{b:?}");
    assert_eq!(d.app().work().unwrap().failed(), 0);
    let ends = |d: &Desk| d.app().work().unwrap().built.as_ref().unwrap().steps.last().unwrap().did.ends.clone();
    assert!(ends(&d)[0].0.dist(Vec3::new(-15.0, 0.0, 0.0)) < 1e-6 && ends(&d)[1].0.dist(Vec3::new(0.0, 20.0, 25.0)) < 1e-6, "{:?}", ends(&d));
    // a click farther up takes the other end of the second
    d.hit(0.0, 20.0, 50.0).go("wait 300");
    assert!(q(&d).b.last && ends(&d)[1].0.dist(Vec3::new(0.0, 20.0, 55.0)) < 1e-6);
    d.hit(0.0, 20.0, 30.0).go("wait 300");
    assert!(!q(&d).b.last);
    d.go("key Enter; wait 300");
    assert_eq!(d.steps().last(), Some(&"Bridge curve"));
    // what it joins stays there to be used, and a wire takes the bridge by itself
    let w = d.app().work().unwrap();
    assert_eq!((w.free_curves().len(), w.free_sketches(false).len()), (1, 2));
    d.go("key W; type 2; key Enter; wait 300");
    let one = d.volume();
    assert!(one > PI * 30.0, "{one}");
    // all three as one: the wire gets longer by the two lines
    d.s.f.app.edit(|p| { for s in p.steps.clone() { if let Some(Does::Bridge(q)) = p.step_mut(s.id).map(|s| &mut s.does) { q.whole = true; } } Ok(()) }).unwrap();
    d.go("wait 300");
    assert!((d.volume() - one - PI * 65.0).abs() < 0.5, "{} {one}", d.volume());
    assert_eq!(d.app().work().unwrap().failed(), 0);
}

#[test]
fn a_bridge_between_edges_that_were_picked_before() {
    let mut d = Desk::empty("edges");
    let box_at = |x: f64, h: f64| Does::Simple(Simple { x: x.into(), w: 20.0.into(), l: 20.0.into(), h: h.into(), result: Blend::New, ..Default::default() });
    d.s.f.app.edit(|q| { q.add(box_at(0.0, 10.0)); q.add(box_at(60.0, 25.0)); Ok(()) }).unwrap();
    d.go("wait 300; key Home; wait 300; key Esc");
    let edge = |d: &Desk, k: usize, z: f64| {
        let s = &d.app().work().unwrap().shown[k];
        let i = s.solid.body.edges().unwrap().iter().position(|e| (e.mid.z - z).abs() < 1e-6 && (e.mid.y + 10.0).abs() < 1e-6).unwrap();
        let Some(app_doc::steps::Pick::Edge(e)) = app_engine::pick_edge(&s.solid, i) else { panic!() };
        crate::work::Sel::Edge(e)
    };
    let (a, b) = (edge(&d, 0, 10.0), edge(&d, 1, 25.0));
    d.s.f.app.pick_at(Some(crate::work::Picked { what: a, at: Some(Vec3::new(9.0, -10.0, 10.0)) }), false);
    d.s.f.app.pick_at(Some(crate::work::Picked { what: b, at: Some(Vec3::new(51.0, -10.0, 25.0)) }), true);
    d.tool("bridge").go("wait 300");
    let e = d.app().work().unwrap().built.as_ref().unwrap().steps.last().unwrap().did.ends.clone();
    assert!(e.len() == 2 && e[0].0.dist(Vec3::new(10.0, -10.0, 10.0)) < 1e-6 && e[1].0.dist(Vec3::new(50.0, -10.0, 25.0)) < 1e-6, "{e:?}");
    // the pull is a number like all others
    let id = d.app().work().unwrap().part.steps.last().unwrap().id;
    d.s.f.app.set_num(&crate::num::N::Doc(app_doc::At::Step(id, app_doc::Key::new("pull"))), 160.0, true).unwrap();
    d.go("wait 300; key Enter; wait 300");
    assert_eq!(d.app().work().unwrap().failed(), 0);
}

/// A pipe is drawn like on paper: along the axes, with a swing in the middle, from a corner of the part to the end of a line.
#[test]
fn a_route_along_the_axes() {
    let mut d = Desk::block("route", 60.0, 40.0, 12.0);
    routed(&mut d);
    let (s, c) = (d.stops(), d.coil().clone());
    let corner = Vec3::new(30.0, -20.0, 12.0);
    assert!(s.len() == 4 && s[0].dist(corner) < 1e-6 && c.stops[0].tie.is_some(), "{c:?}");
    assert!(s[1].dist(corner + Vec3::Z * 20.0) < 1e-6 && s[2].dist(corner + Vec3::new(-40.0, 0.0, 20.0)) < 1e-6 && s[3].dist(corner + Vec3::new(-40.0, 0.0, 28.0)) < 1e-6, "{s:?}");
    // the second piece swings, the others stay straight
    assert_eq!((0..3).map(|i| c.is_straight(i)).collect::<Vec<_>>(), [true, false, true]);
    // the block grows and the first point goes with its corner, until it lets go
    let grow = |d: &mut Desk, h: f64| { d.s.f.app.edit(|p| { let id = p.steps[0].id; if let Does::Simple(q) = &mut p.step_mut(id).unwrap().does { q.h = h.into(); } Ok(()) }).unwrap(); d.go("wait 300"); };
    d.go("key Enter; wait 300");
    let first = |d: &Desk| { let w = d.app().work().unwrap(); let l = w.built.as_ref().unwrap().trails.values().next().unwrap().first().unwrap().1.clone(); l[0] };
    grow(&mut d, 20.0);
    assert!((first(&d).z - 20.0).abs() < 1e-6, "{:?}", first(&d));
    assert_eq!(d.app().work().unwrap().failed(), 0);
}
/// The clicks for it, with the tool still open.
pub fn routed(d: &mut Desk) {
    d.go("key Shift W; click Points; click Straight").hit(30.0, -20.0, 12.0).hit(30.0, -20.0, 32.0).hit(-10.0, -20.0, 32.0).hit(-10.0, -20.0, 40.0);
    // the second point in hand: from there on it is smooth
    d.hit(30.0, -20.0, 32.0).go("wait 300");
    crate::walk_cards::press(d, "Smooth#1");
}

/// A wire and a tube along a line that goes smoothly over into an arc, at sizes of all kinds: no gap in the skin.
#[test]
fn bent_tubes_have_no_gaps() {
    let mut bad = vec![];
    for (i, k) in [0.1, 1.0, 12.0, 30.0, 333.0].into_iter().enumerate() {
        for tube in [false, true] {
            for turn in [0.3, std::f64::consts::FRAC_PI_2, 2.5] {
                let mut d = Desk::empty(&format!("bent-{i}"));
                let mut s = app_doc::app_sketch::Sketch::new();
                let q = |x: f64, y: f64| app_doc::app_sketch::Point2::new(x * k, y * k);
                let [a, b, c] = [q(0.0, 0.0), q(0.0, 2.8), q(1.2, 2.8)].map(|p| s.add_point(p).unwrap());
                let e = s.add_point(q(1.2 - 1.2 * f64::cos(turn), 2.8 + 1.2 * f64::sin(turn))).unwrap();
                s.line(a, b).unwrap();
                s.arc(c, e, b).unwrap();
                d.s.f.app.edit(|p| {
                    let of = p.add(Does::Sketch(Sketch { on: On::Front, draw: Drawing(s), ..Default::default() }));
                    p.add(Does::Sweep(Sweep { along: of, wire: Some((k * 0.8).into()), wall: tube.then(|| (k * 0.1).into()), ..Default::default() }));
                    Ok(())
                }).unwrap();
                d.go("wait 1500");
                let w = d.app().work().unwrap();
                if w.checks.as_ref().and_then(|c| c.closed) != Some(true) {
                    bad.push(format!("size {k}, tube {tube}, bent {turn:.1}: {:?}", w.shown.len()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
