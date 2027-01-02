//! Every tool, used the way somebody at the desk would, with a check of what comes out of it.
use crate::walk::Desk;
use crate::work::Sel;
use app_doc::steps::Does;
use app_ui::el::key;
use kern_math::Vec3;
use std::f64::consts::{PI, TAU};

impl Desk {
    /// An empty part.
    pub fn empty(name: &str) -> Self { let mut d = Self::new(name); d.go("click New project; key Enter"); d }
    /// A block around the middle of the space, made with its tool: the numbers one after another, as they stand on its card.
    pub fn block(name: &str, w: f64, l: f64, h: f64) -> Self {
        let mut d = Self::empty(name);
        d.tool("block").go(&format!("type {h}; key Tab; type {w}; key Tab; type {l}; key Enter"));
        d.holds(w * l * h);
        d
    }
    pub fn tool(&mut self, id: &'static str) -> &mut Self { self.s.f.app.start(id); self.s.f.app.dirty = true; self.s.rest().unwrap(); self }
    /// Clicks on what is seen of the part at this point.
    pub fn hit(&mut self, x: f64, y: f64, z: f64) -> &mut Self { let p = self.on(x, y, z); self.go(&format!("click {} {}", p.x, p.y)) }
    /// The volume is this, no step has failed and no tool is open.
    #[track_caller]
    pub fn holds(&self, v: f64) {
        let w = self.app().work().unwrap();
        assert!(w.tool.is_none(), "the tool is still open");
        let bad: Vec<String> = w.built.as_ref().unwrap().steps.iter().filter(|s| !matches!(s.is, app_engine::Is::Fine)).map(|s| format!("{} {:?}", w.part.step(s.id).map_or("", |s| &s.name), s.is)).collect();
        assert!(bad.is_empty(), "{bad:?}");
        let is = self.volume();
        assert!((is - v).abs() < 1e-3 + v.abs() * 1e-6, "{is} instead of {v}, said: {}", self.told());
    }
    pub fn steps(&self) -> Vec<&str> { self.app().work().unwrap().part.steps.iter().map(|s| s.name.as_str()).collect() }
}

#[test]
fn ready_shapes() {
    let mut d = Desk::block("block", 60.0, 40.0, 12.0);
    // the planes make room for the first body and come back without it
    let planes = |d: &Desk| d.app().work().unwrap().planes.len();
    assert_eq!(planes(&d), 0);
    d.go("key Ctrl Z");
    assert_eq!(planes(&d), 3);
    d.go("key Ctrl Y");
    assert_eq!(planes(&d), 0);
    let mut d = Desk::empty("cylinder");
    d.tool("cylinder").go("type 30; key Tab; type 20; key Enter");
    d.holds(PI * 100.0 * 30.0);
    let mut d = Desk::empty("cone");
    d.tool("cone").go("type 20; key Tab; type 10; key Tab; type 15; key Enter");
    d.holds(PI * 15.0 / 3.0 * (100.0 + 50.0 + 25.0));
    let mut d = Desk::empty("ball");
    d.tool("ball").go("type 20; key Enter");
    d.holds(PI * 4.0 / 3.0 * 1000.0);
    let mut d = Desk::empty("ring");
    d.tool("ring").go("type 40; key Tab; type 6; key Enter");
    d.holds(2.0 * PI * PI * 20.0 * 9.0);
}

#[test]
fn holes_where_they_are_clicked() {
    let mut d = Desk::block("holes", 60.0, 40.0, 12.0);
    d.go("key H").hit(15.0, 5.0, 12.0);
    let one = 28800.0 - d.volume();
    let bore = (one / 12.0 * 4.0 / PI).sqrt();
    assert!((2.0..12.0).contains(&bore), "the first click made a hole of {bore} mm");
    d.hit(-15.0, 5.0, 12.0).go("key Enter");
    d.holds(28800.0 - 2.0 * one);
    let at: Vec<(f64, f64)> = { let w = d.app().work().unwrap(); let Does::Hole(h) = &w.part.steps[1].does else { panic!() }; h.spots.iter().map(|s| (w.vals.num(&s.x).unwrap(), w.vals.num(&s.y).unwrap())).collect() };
    assert_eq!(at, [(15.0, 5.0), (-15.0, 5.0)]);
    d.go("key Ctrl Z");
    d.holds(28800.0);
    d.go("key Ctrl Y");
    d.holds(28800.0 - 2.0 * one);
}

/// A minus in front of a height points into the part, as in Fusion: there the shape cuts.
#[test]
fn a_minus_goes_into_the_part() {
    let mut d = Desk::block("minus", 60.0, 40.0, 12.0);
    d.hit(0.0, 0.0, 12.0).go("key Shift S; key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key E; type -5");
    assert!(!d.says("Use 0 or more") && !d.says("The sum is not finished"));
    d.go("key Enter");
    d.holds(28800.0 - PI * 100.0 * 5.0);
    assert_eq!(d.steps(), ["Box", "Sketch", "Cut"]);
    // its number has no minus, and the tool shows the depth
    d.go("double Cut");
    assert!(d.says("Depth"));
    d.go("type -(2+1); key Enter");
    d.holds(28800.0 - PI * 100.0 * 3.0);
    // where there is no other side the reason stands below the field, and what was typed stays in it
    d.go("key Esc").hit(20.0, 12.0, 12.0).go("type -4; key Enter");
    assert!(d.says("Use 0 or more") && d.s.f.ui.text() == Some("-4"), "{:?}", d.s.f.ui.text());
    let (n, e) = (d.s.place("Use 0 or more", 0).unwrap(), d.s.f.ui.rect(d.s.f.ui.focused().unwrap()).unwrap());
    assert!(n.y >= e.bottom() && n.w > 60.0, "{n:?} {e:?}");
    d.go("key Esc");
    assert!(!d.says("Use 0 or more"));
    d.holds(28800.0 - PI * 100.0 * 3.0);
}

#[test]
fn an_edge_is_rounded_or_cut_whatever_comes_first() {
    // the edge first, then the tool
    let mut d = Desk::block("round", 60.0, 40.0, 12.0);
    d.hit(30.0, -20.0, 6.0).go("key F; type 5; key Enter");
    d.holds(28800.0 - (1.0 - PI / 4.0) * 25.0 * 12.0);
    // smooth instead, and the next one is smooth from the start
    let mut d = Desk::block("smooth", 60.0, 40.0, 12.0);
    d.hit(30.0, -20.0, 6.0).go("key F; type 5; click Smooth; key Enter");
    d.holds(28800.0 - 2.5 * 12.0);
    d.hit(-30.0, -20.0, 6.0).go("key F; key Enter");
    d.holds(28800.0 - 5.0 * 12.0);
    // the tool first, then the edge
    let mut d = Desk::block("chamfer", 60.0, 40.0, 12.0);
    d.go("key Shift F").hit(0.0, -20.0, 12.0).go("type 2; key Enter");
    d.holds(28800.0 - 2.0 * 60.0);
    // two sizes, then the other way round
    let mut d = Desk::block("chamfer-two", 60.0, 40.0, 12.0);
    d.go("key Shift F").hit(0.0, -20.0, 12.0).go("type 2; click Two; type 5");
    let sizes = |d: &Desk| { let w = d.app().work().unwrap(); let Some(Does::Chamfer(c)) = w.part.steps.last().map(|s| &s.does) else { panic!("no chamfer") }; (c.r.0.clone(), c.other.clone().map_or(String::new(), |o| o.0)) };
    d.go("click Swap sides; key Enter");
    assert_eq!(sizes(&d), ("2".into(), "5".into()));
    d.holds(28800.0 - 0.5 * 2.0 * 5.0 * 60.0);
    // a size and an angle: on the face that was picked, then on the other one
    let mut d = Desk::block("chamfer-angle", 60.0, 40.0, 12.0);
    d.go("key Shift F").hit(0.0, -20.0, 12.0).go("type 2; click Angle; key Tab; type 60; key Enter");
    let a = 60f64.to_radians().tan();
    d.holds(28800.0 - 0.5 * 2.0 * 2.0 * a * 60.0);
    let turn = |d: &Desk| matches!(d.app().work().unwrap().part.steps.last().map(|s| &s.does), Some(Does::Chamfer(c)) if c.turn);
    assert!(!turn(&d));
    let mut d = Desk::block("chamfer-angle-swap", 60.0, 40.0, 12.0);
    d.go("key Shift F").hit(0.0, -20.0, 12.0).go("type 2; click Angle; key Tab; type 30; click Swap sides; key Enter");
    assert!(turn(&d));
    d.holds(28800.0 - 0.5 * 2.0 * 2.0 / a * 60.0);
    // back to one size, the angle is gone
    let mut d = Desk::block("chamfer-angle-back", 60.0, 40.0, 12.0);
    d.go("key Shift F").hit(0.0, -20.0, 12.0).go("type 2; click Angle; key Tab; type 30; click One size; key Enter");
    d.holds(28800.0 - 2.0 * 60.0);
}

#[test]
fn a_part_is_hollowed() {
    let mut d = Desk::block("shell", 60.0, 40.0, 20.0);
    d.hit(0.0, 0.0, 20.0).tool("shell").go("type 2; key Enter");
    d.holds(60.0 * 40.0 * 20.0 - 56.0 * 36.0 * 18.0);
}

#[test]
fn a_wall_is_tilted() {
    let mut d = Desk::block("draft", 40.0, 40.0, 20.0);
    d.tool("draft").hit(0.0, -20.0, 10.0).go("type 5; key Enter");
    d.holds(32000.0 - 40.0 * 200.0 * 5f64.to_radians().tan());
}

#[test]
fn a_hole_is_repeated() {
    let hole = |name: &str, w: f64, l: f64, x: f64| { let mut d = Desk::block(name, w, l, 10.0); d.go("key H").hit(x, 0.0, 10.0).go("key Enter"); let one = w * l * 10.0 - d.volume(); assert!(one > 1.0); (d, one) };
    let (mut d, one) = hole("rows", 100.0, 40.0, -40.0);
    d.go("step Screw hole; key P; click Rectangular; type 4; key Enter");
    d.holds(40000.0 - 4.0 * one);
    let (mut d, one) = hole("circle", 60.0, 60.0, 20.0);
    d.go("step Screw hole; key P; type 6; key Enter");
    d.holds(36000.0 - 6.0 * one);
    let (mut d, one) = hole("mirror", 60.0, 60.0, 20.0);
    d.go("step Screw hole; key Shift M; key Enter");
    d.holds(36000.0 - 2.0 * one);
}

#[test]
fn bodies_are_split_moved_and_joined() {
    let mut d = Desk::block("bodies", 40.0, 40.0, 10.0);
    d.tool("split").go("key Enter");
    d.holds(16000.0);
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
    d.tool("combine").go("key Enter");
    d.holds(16000.0);
    assert_eq!(d.app().work().unwrap().shown.len(), 1);
    d.go("key M; type 15; key Enter");
    d.holds(16000.0);
    let b = d.app().work().unwrap().bounds();
    assert!((b.min.x + 5.0).abs() < 1e-6 && (b.max.x - 35.0).abs() < 1e-6, "{b:?}");
}

/// Of many bodies with names like "Pull up 7" nobody knows which one they clicked on, unless the list shows it.
#[test]
fn the_list_shows_the_body_that_was_clicked() {
    const MANY: usize = 24;
    let mut d = Desk::new("body-list");
    // blocks beside each other, six in a row, each a body of its own
    let at = |i: usize| ((i % 6) as f64 * 15.0, (i / 6) as f64 * 15.0);
    let steps: String = (0..MANY).map(|i| {
        let ((x, y), id) = (at(i), i * 2 + 1);
        let (r, b) = (x + 10.0, y + 10.0);
        format!("\n  (step (id {id} name \"Outline {id}\" does (sketch (draw \"sketch 1 last 4\np1 {x} {y}\np2 {r} {y}\np3 {r} {b}\np4 {x} {b}\ne1 line p1 p2\ne2 line p2 p3\ne3 line p3 p4\ne4 line p4 p1\nend\n\"))))\n  (step (id {} name \"Block {id}\" does (extrude (of {id} shapes ((lines (1 2 3 4))) h 5 result new))))", id + 1)
    }).collect();
    let dir = d.app().homes.data.clone();
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("blocks.cad");
    std::fs::write(&p, format!("(cad-project 1 \"Blocks\")\n\n(part 1 \"Blocks\" material \"al6061\" now {0} last {0}){steps}\n", MANY * 2)).unwrap();
    d.go(&format!("open {}; key F6", p.display()));
    d.holds(500.0 * MANY as f64);
    let all = d.app().work().unwrap().bodies();
    assert_eq!(all.len(), MANY);
    let row = |d: &Desk, i: usize| { let t = &d.s.f.ui.tree; t.find(key(("body", all[i]))).map(|n| &t.n[n]).map(|n| (n.s.paint.ring.is_some() || n.s.paint.fill.is_some(), n.r.bottom() <= n.seen.bottom() + 0.5 && n.r.y >= n.seen.y - 0.5)).expect("no row for a body") };
    let lit = |d: &Desk| (0..MANY).filter(|i| row(d, *i).0).collect::<Vec<_>>();
    let top = |i: usize| (at(i).0 + 5.0, at(i).1 + 5.0, 5.0);
    assert!(lit(&d).is_empty() && !row(&d, MANY - 1).1, "the list has to be longer than the window here");
    // from the last to the first and back: each time the list goes there
    for i in [MANY - 1, 0, MANY - 1] {
        let (x, y, z) = top(i);
        d.hit(x, y, z);
        assert!(matches!(d.app().work().unwrap().one().map(|p| &p.what), Some(Sel::Face(_))), "no face was clicked");
        assert_eq!(lit(&d), [i]);
        assert!(row(&d, i).1, "the row of body {i} is out of sight");
    }
    // an edge says the same as a face, and with Shift there are two
    d.hit(at(0).0 + 5.0, at(0).1, 5.0);
    assert!(matches!(d.app().work().unwrap().one().map(|p| &p.what), Some(Sel::Edge(_))), "no edge was clicked");
    assert_eq!(lit(&d), [0]);
    let p = d.on(top(8).0, top(8).1, 5.0);
    d.go(&format!("click {} {} +shift", p.x, p.y));
    assert_eq!(lit(&d), [0, 8]);
    d.go("key Esc");
    assert!(lit(&d).is_empty());
    // the other way round: a click in the list goes to the body, and the button beside the view tools leads back
    let cam = |d: &Desk| d.app().work().unwrap().scene.cam;
    let hit_row = |d: &mut Desk, i: usize| { let r = { let t = &d.s.f.ui.tree; t.n[t.find(key(("body", all[i]))).unwrap()].r }; d.go(&format!("click {} {}; wait 1500", r.x + r.w * 0.5, r.y + r.h * 0.5)); };
    let middle = |d: &Desk, i: usize| { let p = d.on(top(i).0, top(i).1, 2.5); d.app().work().unwrap().room.mid().x - p.x };
    d.go("key F6; wait 1500");
    let before = cam(&d);
    let p = d.on(0.0, 0.0, 5.0);
    d.go(&format!("move {} {}; wheel -160; wheel -160; wheel -160; wheel -160; wheel -160; wait 200", p.x, p.y));
    let close = cam(&d);
    assert!(close != before);
    let i = (0..MANY).filter(|i| row(&d, *i).1).max_by(|a, b| middle(&d, *a).abs().total_cmp(&middle(&d, *b).abs())).unwrap();
    hit_row(&mut d, i);
    assert!(matches!(d.app().work().unwrap().one().map(|p| &p.what), Some(Sel::Body(b)) if *b == all[i]));
    assert!(cam(&d) != close && middle(&d, i).abs() < 40.0, "body {i} is {} beside the middle", middle(&d, i));
    let r = { let t = &d.s.f.ui.tree; t.n[t.find(key("view-back")).expect("no way back")].r.mid() };
    d.go(&format!("click {} {}; wait 1500", r.x, r.y));
    assert_eq!(cam(&d), close);
    assert!(lit(&d).is_empty() && d.s.f.ui.tree.find(key("view-back")).is_none());
}

#[test]
fn a_plane_carries_a_sketch_and_two_sketches_a_loft() {
    let mut d = Desk::sketch("loft");
    d.go("key R").click(-10.0, -10.0).go("type 20; key Tab; type 20; key Enter; key Esc; key Enter");
    d.tool("plane").go("type 30; key Enter");
    assert_eq!(d.app().work().unwrap().built.as_ref().unwrap().planes.len(), 1);
    let plane = d.app().work().unwrap().part.steps[1].name.clone();
    d.go(&format!("step {plane}; key Shift S"));
    assert!(d.app().session().is_some(), "no sketch on the plane, said: {}", d.told());
    d.go("key R").click(-10.0, -10.0).go("type 20; key Tab; type 20; key Enter; key Esc; key Enter");
    d.tool("loft").go("key Enter");
    d.holds(12000.0);
    assert!((d.app().work().unwrap().bounds().max.z - 30.0).abs() < 1e-6);
}

#[test]
fn a_shape_is_turned_around_a_line() {
    let mut d = Desk::empty("revolve");
    d.go("key Shift S; key 2; key R").click(10.0, 0.0).go("type 5; key Tab; type 20; key Enter; key Esc; key Enter");
    d.tool("revolve").go("key Enter");
    d.holds(2.0 * PI * 12.5 * 100.0);
}

#[test]
fn a_shape_follows_a_path() {
    let mut d = Desk::sketch("sweep");
    d.go("key C").click(0.0, 0.0).go("type 6; key Enter; key Esc; key Enter; key Shift S; key 2; key L").click(0.0, 0.0).click(0.0, 40.0).go("key Esc; key Esc; key Enter");
    assert_eq!(d.steps().len(), 2);
    let long = { let w = d.app().work().unwrap(); let s = w.part.steps[1].sketch().unwrap(); s.piece(s.entities()[0].id).unwrap().length() };
    d.go("key W; key Enter");
    d.holds(PI * 9.0 * long);
}

#[test]
fn a_face_is_pulled_and_its_step_changes() {
    let mut d = Desk::block("pull", 60.0, 40.0, 12.0);
    d.go("key Q").hit(0.0, 0.0, 12.0).go("type 20; key Enter");
    d.holds(48000.0);
    assert_eq!(d.steps().len(), 1, "a step was added: {:?}", d.steps());
    // the arrow does the same by hand
    d.go("key Esc").hit(0.0, 0.0, 20.0);
    let g = crate::tools::grips(d.app()).into_iter().next().expect("a picked face has no arrow");
    let m = d.s.f.ui.rect(app_ui::el::key(("grip", g.place))).expect("the arrow is not in the view").mid();
    let by = d.on(0.0, 0.0, 30.0) - d.on(0.0, 0.0, 20.0);
    d.go(&format!("drag {} {} {} {}", m.x, m.y, by.x, by.y));
    let z = d.app().work().unwrap().bounds().max.z;
    assert!((z - 30.0).abs() < 1.01 && (z - z.round()).abs() < 1e-9, "pulled to {z}");
}

#[test]
fn things_are_measured_and_cut_open() {
    let mut d = Desk::block("measure", 60.0, 40.0, 12.0);
    d.go("key I").hit(0.0, -20.0, 12.0).hit(0.0, -20.0, 0.0);
    assert!(d.says("12 mm"), "the distance of two edges is not there");
    d.go("key Esc; key Esc; key X; type 10; key Enter");
    let w = d.app().work().unwrap();
    assert!(w.cut.open && w.cut.at == 10.0);
    d.go("key X");
    assert!(!d.app().work().unwrap().cut.open);
    assert!((d.volume() - 28800.0).abs() < 1e-3);
    assert!(d.app().work().unwrap().bounds().min.dist(Vec3::new(-30.0, -20.0, 0.0)) < 1e-6);
}

/// Whichever way the cut lies, and after going round it, its face looks at the eye.
#[test]
fn a_cut_is_seen() {
    let mut d = Desk::block("cutseen", 60.0, 40.0, 12.0);
    d.go("key X");
    let seen = |d: &Desk, say: &str| { let w = d.app().work().unwrap(); let n = w.cut.cut(); assert!(w.eye().at.dot(n.n) > n.d, "{say}: the cut looks away"); w.cut.flip };
    for way in ["Along", "Across", "Level"] {
        d.go(&format!("click {way}"));
        let first = seen(&d, way);
        d.go("click See the other side; wait 2000");
        assert!(seen(&d, way) != first, "{way}: the same half is gone");
        d.go("click See the other side; wait 2000");
        assert!(seen(&d, way) == first);
    }
}

/// A cut exactly at the height of a floor shows the floor: the way to it is free, and it is not counted as cut.
#[test]
fn a_cut_on_a_floor_shows_it() {
    let mut d = Desk::block("cutfloor", 60.0, 40.0, 12.0);
    d.go("key X; click Level");
    d.s.f.app.set_cut(|c, _| c.at = 12.0);
    let w = d.app().work().unwrap();
    let e = w.eye();
    let (x, y, _) = e.project(Vec3::new(0.0, 0.0, 12.0));
    assert!(w.scene.face(&e, x, y).is_some(), "the top is taken for the cut");
    assert!(w.sliced.as_ref().is_none_or(|s| s.area < 1e-6));
}

/// The cut tells how much material it goes through and how thin that is, and nothing behind it is found through it.
#[test]
fn a_cut_is_measured() {
    let mut d = Desk::block("cut", 60.0, 40.0, 12.0);
    d.go("key X");
    let told = |d: &Desk| { let s = d.app().work().unwrap().sliced.as_ref().expect("nothing is cut"); (s.area, s.thin.as_ref().map_or(0.0, |w| w.t)) };
    for (way, area, thin) in [("Along", 720.0, 12.0), ("Across", 480.0, 12.0), ("Level", 2400.0, 40.0)] {
        d.go(&format!("click {way}"));
        let (a, t) = told(&d);
        assert!((a - area).abs() < 1e-6 && (t - thin).abs() < 1e-6, "{way}: {a} {t}");
        assert!(d.says(&format!("{} mm²", crate::kit::wide(area))) && d.says(&format!("{thin} mm")), "{way}: the card does not say it");
    }
    d.go("click Along");
    // the middle of what is cut, then the top behind it
    let (w, m) = (d.app().work().unwrap(), Vec3::new(0.0, 0.0, 6.0));
    let back = w.cut.cut().n * -10.0;
    let (p, q) = (d.on(m.x, m.y, m.z), d.on(back.x, back.y, 12.0));
    d.go(&format!("move {} {}", p.x, p.y));
    assert!(d.app().work().unwrap().hot.is_none(), "the pointer reaches through the cut");
    d.go(&format!("move {} {}", q.x, q.y));
    assert!(d.app().work().unwrap().hot.is_some(), "nothing is found beside the cut");
    // the arrow stands at the side of the frame and moves the cut
    let by = { let w = d.app().work().unwrap(); let (a, b) = (w.seen_at(w.cut_frame().1), w.seen_at(w.cut_frame().1 + w.cut.dir() * 8.0)); (b.x - a.x, b.y - a.y) };
    let g = crate::tools::grips(d.app()).into_iter().next().expect("the cut has no arrow");
    let m = d.s.f.ui.rect(app_ui::el::key(("grip", g.place))).expect("the arrow is not in the view").mid();
    d.go(&format!("drag {} {} {} {}", m.x, m.y, by.0, by.1));
    let at = d.app().work().unwrap().cut.at;
    assert!((at.abs() - 8.0).abs() < 1.5, "the cut is at {at}");
    // it stays open behind the closed card, and the key brings the card back with the cut where it was
    d.go("click Keep open");
    assert!(d.app().tool().is_none() && d.app().work().unwrap().cut.open);
    d.go("key X");
    assert!(d.app().tool().is_some() && d.app().work().unwrap().cut.open && d.app().work().unwrap().cut.at == at);
    d.go("click Close cut");
    assert!(d.app().tool().is_none() && !d.app().work().unwrap().cut.open);
}

/// All tools on one sheet: by key and by mouse, and a word of another program finds the tool.
#[test]
fn every_tool_is_on_the_sheet() {
    let mut d = Desk::block("sheet", 60.0, 40.0, 12.0);
    d.go("key Shift A");
    for t in crate::table::TOOLS { assert!(d.says(t.name.english()), "{} is not on the sheet", t.name.english()); }
    // the strip above shows some of them too, so this one is only on the sheet
    assert!(d.says("Cylinder"));
    d.go("type fillet");
    assert!(d.says("Fillet") && !d.says("Cylinder"));
    d.go("key Enter");
    assert_eq!(d.app().tool().map(|t| t.id), Some("round"));
    // Enter takes what was meant, not what stands first
    d.go("key Esc; key Esc; key Shift A; type plane; key Enter");
    assert_eq!(d.app().tool().map(|t| t.id), Some("plane"));
}

/// A tool that still asks for something is no fault, and digits go into its number.
#[test]
fn a_tool_that_waits_is_no_fault() {
    let mut d = Desk::sketch("waits");
    d.go("key R").click(0.0, 0.0).go("type 20; key Tab; type 20; key Enter; key Esc; key Enter");
    assert!(d.app().work().unwrap().planes.is_empty(), "the planes stay in front of the first sketch");
    d.tool("loft");
    assert!(!d.says("One step does not fit") && d.app().work().unwrap().failed() == 0);
    d.go("key Esc; key Esc").tool("plane").go("type 30; key Enter");
    let f = *d.app().work().unwrap().built.as_ref().unwrap().planes.values().next().unwrap();
    assert!(f.origin().dist(Vec3::new(0.0, 0.0, 30.0)) < 1e-9, "{f:?}");
}

/// Any size of the table, also those that are not in sight, and what each kind of hole is drilled with.
#[test]
fn holes_for_every_screw() {
    use app_doc::tables::{SCREWS, screw};
    let mut d = Desk::block("screws", 60.0, 60.0, 30.0);
    let whole = d.volume();
    let bore = |w: f64| PI * w * w / 4.0 * 30.0;
    d.go("key H; click All sizes");
    for s in SCREWS { assert!(d.says(s.name), "{} is not in the list", s.name); }
    d.go("click M12").hit(0.0, 0.0, 30.0);
    let s = screw("M12").unwrap();
    let seat = |s: &app_doc::tables::Screw| PI / 4.0 * (s.sunk.0 * s.sunk.0 - s.clear * s.clear) * s.sunk.1;
    let is = |d: &Desk, gone: f64, what: &str| assert!((whole - d.volume() - gone).abs() < 1e-3, "{what}: {} instead of {gone}", whole - d.volume());
    is(&d, bore(s.clear) + seat(s), "M12, sunk");
    assert!(d.says("Hole ⌀13.5 lets it through, head pocket ⌀20 × 12.6 for ISO 4762."));
    // the neighbours stand beside it now
    d.go("click M8");
    let s = screw("M8").unwrap();
    is(&d, bore(s.clear) + seat(s), "M8, sunk");
    d.go("click Countersink");
    let (a, b) = (s.cone / 2.0, s.clear / 2.0);
    is(&d, bore(s.clear) + PI * (a - b) / 3.0 * (a * a + a * b + b * b) - PI * b * b * (a - b), "M8, cone");
    d.go("click Threaded");
    is(&d, bore(s.tap), "M8, threaded");
    assert!(d.says("Drilled ⌀6.8, with a thread for M8."));
    // the list says what is drilled for this kind of hole
    d.go("click All sizes");
    assert!(d.says("⌀6.8") && d.says("⌀3.3") && !d.says("⌀9"));
    d.go("key Esc");
    d.go("click Insert");
    is(&d, bore(s.insert.unwrap().0), "M8, insert");
    // there is no insert for M10: it gets a thread instead
    d.go("click M10");
    assert!(!d.says("Insert"));
    is(&d, bore(screw("M10").unwrap().tap), "M10");
    // not deep enough for the insert is said, and one click sets it right
    d.go("click All sizes; click M5; click Insert; click Stops at; key Enter");
    assert!(d.told().is_empty() || d.app().tool().is_none());
    let w = d.app().work().unwrap();
    let r = &w.built.as_ref().unwrap().steps.last().unwrap().remarks;
    assert!(r.iter().any(|f| f.why.contains("10.5 mm")), "{r:?}");
    // the search takes the kind of hole along
    d.go("key Ctrl K; type m3 insert");
    assert!(d.says("M3 insert: ⌀4"));
    d.go("key Enter").hit(20.0, 20.0, 30.0);
    let Does::Hole(h) = &d.app().work().unwrap().part.steps.last().unwrap().does else { panic!() };
    assert_eq!((h.screw.as_str(), &h.fit), ("M3", &app_doc::steps::Fit::Insert));
    // for M10 there is no insert, and the list says so before it is picked
    d.go("click All sizes");
    assert!(d.says("no insert") && d.says("⌀4"));
    d.go("key Esc");
}

/// The numbers of a plain hole can be set before the first click, and the card stays as it is after it.
#[test]
fn a_hole_has_its_numbers_first() {
    let mut d = Desk::block("first", 60.0, 40.0, 12.0);
    let whole = d.volume();
    d.go("key H; click Counterbore; click Stops at; click Own size");
    let names = ["Bore", "Seat", "Seat depth", "Depth", "Hole type", "Stops at"];
    for n in names { assert!(d.says(n), "{n} is not there before the first click"); }
    // Tab goes through them in the order they stand in
    d.go("key Tab; type 6; key Tab; type 11; key Tab; type 3; key Tab; type 9; key Enter");
    let h = d.app().last.hole.clone();
    assert_eq!([&h.d.0, &h.seat.0, &h.deep.0, &h.h.as_ref().unwrap().0], ["6", "11", "3", "9"]);
    d.hit(0.0, 0.0, 12.0);
    for n in names { assert!(d.says(n), "{n} is gone after the first click"); }
    // the bore, the tip of the drill below it, and what the seat takes around it
    let gone = PI * (9.0 * 9.0 + 9.0 * 3.0 * 31f64.to_radians().tan() / 3.0 + 30.25 * 3.0 - 9.0 * 3.0);
    assert!((whole - d.volume() - gone).abs() < 1e-3, "{} instead of {gone}", whole - d.volume());
}

/// Nothing on a card needs the mouse: Tab goes through the numbers, then through everything that can be pressed, and round again.
#[test]
fn the_keyboard_reaches_everything() {
    let mut d = Desk::empty("tab");
    d.tool("cylinder").go("type 30; key Tab; type 20; key Enter; key T").hit(0.0, -10.0, 15.0);
    let round = |d: &Desk| { let Some(Does::Thread(q)) = d.app().work().unwrap().part.steps.last().map(|s| &s.does) else { panic!("no thread") }; q.clone() };
    let edge = d.app().stage();
    let keys: Vec<u64> = d.s.f.ui.tree.n.iter().filter(|e| (e.on.focus || e.on.keys) && e.r.x >= edge.right() && e.r.y >= edge.y - 1.0 && e.r.bottom() <= edge.bottom() + 1.0).map(|e| e.key).collect();
    let mut seen = vec![];
    for _ in 0..keys.len() { d.go("key Tab"); seen.push(d.s.f.ui.focused().expect("the keyboard is nowhere")); }
    let mut sorted = (keys.clone(), seen.clone());
    sorted.0.sort_unstable();
    sorted.1.sort_unstable();
    assert_eq!(sorted.0, sorted.1, "not everything is reached, or something twice");
    // round again, and back
    d.go("key Tab");
    assert_eq!(d.s.f.ui.focused(), Some(seen[0]));
    d.go("key Shift Tab");
    assert_eq!(d.s.f.ui.focused(), seen.last().copied());
    // Space presses what has the ring
    let left = app_ui::el::key(app_ui::el::key(("hand", 1usize)));
    while d.s.f.ui.focused() != Some(left) { d.go("key Tab"); }
    assert!(!round(&d).left);
    d.go("key Space");
    assert!(round(&d).left);
    // Enter is still the OK of the tool
    d.go("key Enter");
    assert!(d.app().tool().is_none() && round(&d).left);
    // a click on a button in the bar leaves the keyboard there, and Tab still goes to the card
    d.go("click Fillet").hit(0.0, -10.0, 30.0);
    d.go("key Tab; type 2; key Enter; key Enter");
    assert!(d.app().left && d.app().right && d.app().tool().is_none());
    let (all, off) = (PI * 100.0 * 30.0, (4.0 - PI) * TAU * (10.0 - 2.0 * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI)));
    assert!((all - d.volume() - off).abs() < 0.01, "{} went off instead of {off}: {}", all - d.volume(), d.told());
}

/// The bar holds what can be used right now: sketch tools in a sketch, and on the part those that find something to work on.
#[test]
fn the_bar_follows_the_work() {
    use app_ui::el::key;
    let bar = |d: &Desk| -> Vec<&'static str> { crate::table::TOOLS.iter().map(|t| t.id).filter(|id| d.s.f.ui.tree.n.iter().any(|e| e.key == key(("tool", *id)))).collect() };
    let draws = |d: &Desk| crate::sketch::DRAW.iter().filter(|p| d.s.f.ui.tree.n.iter().any(|e| e.key == key(("draw", p.id)))).count();
    let mut d = Desk::empty("bar");
    d.go("size 2560x1200; wait 50");
    assert_eq!(bar(&d), ["sketch", "extrude", "form"]);
    // L begins a sketch, with the line in the hand
    d.go("key L; key 1; wait 50");
    assert_eq!(d.app().session().and_then(|s| s.tool.as_ref()).map(|t| t.id()), Some("line"));
    assert_eq!((bar(&d).len(), draws(&d)), (0, crate::sketch::DRAW.len()));
    d.go("key Esc; key R").click(-10.0, -10.0).click(10.0, 10.0).go("key Esc; key Esc; click Done; wait 600");
    assert_eq!((bar(&d), draws(&d)), (vec!["sketch", "extrude", "revolve", "sweep", "loft", "form"], 0));
    // while a tool is in the hand nothing moves, afterwards the tools for solids are there
    d.go("key E; type 8; wait 300");
    assert_eq!(bar(&d).len(), 6);
    d.go("key Enter; wait 100");
    let one = bar(&d);
    assert!(["hole", "round", "pattern", "split", "measure"].iter().all(|t| one.contains(t)), "{one:?}");
    assert!(["project", "curve", "rib", "combine", "sheet", "sew", "plate", "flange"].iter().all(|t| !one.contains(t)), "{one:?}");
    // what is not in the bar still comes by its key, and beside a sketch that is picked
    d.go("key Shift P");
    assert_eq!(d.app().tool().map(|t| t.id), Some("project"));
    d.go("key Esc; wait 100");
    let sketch = d.steps()[0].to_string();
    d.go(&format!("step {sketch}; wait 50"));
    assert!(d.says("Put it onto a face") && d.says("Make ribs from its lines"));
    // a second body brings Combine, a sheet its own tools, and going back takes them away
    d.go("key Esc");
    d.tool("ball").go("type 5; click New body; key Enter; wait 100");
    assert!(d.app().work().unwrap().shown.len() == 2 && bar(&d).contains(&"combine"), "{:?}", bar(&d));
    d.go("key Ctrl Z; wait 100");
    assert_eq!(bar(&d), one);
}

/// "All tools" and the search say what a tool waits for: one that says nothing there really starts. Those with a page or a file dialog of their own aside, and those that open an assembly.
#[test]
fn a_tool_says_what_it_waits_for() {
    let check = |d: &mut Desk, wanted: &str| {
        for t in crate::table::TOOLS.iter().filter(|t| !matches!(t.id, "case" | "norm" | "gear" | "image" | "nest" | "shaft" | "bearing" | "boltjoint" | "spring")) {
            let lacks = d.app().lacks(t.id);
            d.tool(t.id).go("wait 20");
            let runs = d.app().tool().is_some() || d.app().session().is_some() || d.app().shaping().is_some() || d.app().laid().is_some() || d.app().makes().is_some() || d.app().differs().is_some() || d.app().cloths().is_some()
                || d.app().check().is_some() || d.app().remarks.is_some() || d.app().work().is_some_and(|w| w.scene.mode != app_stage::Mode::Normal);
            if lacks.is_none() && !runs { panic!("{wanted}: {} does not start: {}", t.id, d.told()); }
            d.go("key Esc; key Esc; key Esc; key Esc; wait 20");
        }
    };
    let mut d = Desk::empty("waits-empty");
    check(&mut d, "empty");
    let mut d = Desk::block("waits-block", 60.0, 40.0, 12.0);
    check(&mut d, "block");
    d.go("key Shift A; wait 50");
    assert!(d.says("Draw and build") && d.says("Edges and walls"));
}

/// The cut view stays open while undo takes away everything there was to cut.
#[test]
fn nothing_can_be_cut_open_too() {
    let mut d = Desk::block("cut-none", 60.0, 40.0, 12.0);
    d.go("key X; wait 50");
    for _ in 0..6 { d.go("key Ctrl Z; wait 50"); }
    assert!(d.app().work().is_some_and(|w| w.shown.is_empty()), "something is left");
    d.go("key X; wait 50; key F6; wait 50; key Ctrl Y; key Ctrl Y; wait 300");
}

/// The bodies that are joined are gone from the part, but the card still tells them apart.
#[test]
fn joined_bodies_keep_their_names() {
    let mut d = Desk::sketch("combine-names");
    d.go("key R").click(-10.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key Enter; key E; type 10; key Enter").tool("split").go("key Enter");
    let w = d.app().work().unwrap();
    let names: Vec<String> = w.bodies().iter().map(|b| String::from(w.body_name(*b))).collect();
    assert_eq!(names.len(), 2);
    let b = w.bodies();
    d.tool("combine").go("wait 300");
    let w = d.app().work().unwrap();
    assert_eq!(w.bodies().len(), 1);
    assert_eq!(b.iter().map(|b| w.body_name(*b)).collect::<Vec<_>>(), names);
    assert_ne!(names[0], names[1]);
}

/// A page that needs the finished shape says what is in its way, instead of working for ever.
#[test]
fn pages_say_that_a_step_does_not_fit() {
    let mut d = Desk::new("stuck");
    // a wire that is thicker than the way from turn to turn
    d.go("home; click New project; key Enter; key Shift W; key Enter; key W; wait 300; click 1532 459 +ctrl; key 9; key Enter; wait 300");
    assert!(d.app().work().unwrap().stuck());
    for page in ["Strength and heat", "Drawing", "Picture"] {
        d.go(&format!("key Esc; click {page}; wait 300"));
        assert!(d.says("Wire does not fit"), "{page}");
        for never in ["Working it out", "is being made", "Making the drawing", "Getting ready"] { assert!(!d.says(never), "{page}: {never}"); }
        d.go("click Show the step; wait 300");
        assert!(d.app().page().is_none() && d.app().paper().is_none() && d.app().test().is_none());
    }
    for page in ["Can it be made", "Nest", "3D print", "Mill"] {
        d.go(&format!("key Esc; key Ctrl K; type {page}; wait 100; key Enter; wait 300"));
        assert!(d.app().makes().is_some() || d.app().nests().is_some() || d.app().prints().is_some() || d.app().mills().is_some(), "{page}");
        assert!(d.says("Wire does not fit"), "{page}");
        d.go("click Show the step; wait 300");
        assert!(d.app().makes().is_none() && d.app().nests().is_none() && d.app().prints().is_none() && d.app().mills().is_none());
    }
    d.go("click Export; wait 200");
    assert!(d.says("A step does not fit. The file would hold the last shape that worked."));
    d.go("click Show the step; wait 200");
    assert!(d.app().sheet.is_none());
}
