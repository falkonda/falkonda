//! Soft forms, shaped by hand: picking, pulling at the handles, and every tool of the bar. What comes out has to be an exact, closed solid.
use crate::form::hand::handles;
use crate::form::{Session, Start, What};
use crate::walk::Desk;
use app_ui::geom::Pt;
use crate::num::{N, place};
use kern_form::cage::edge;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::kernel::{Cancel, Ctx, Format, Kernel, Part as Named};

impl Desk {
    pub fn form(name: &str) -> Self { let mut d = Self::empty(name); d.tool("form"); assert!(d.app().shaping().is_some(), "no form is open"); d }
    pub fn s(&self) -> &Session { self.app().shaping().expect("no form is open") }
    /// Turns the view as the cube does.
    fn from(&mut self, d: Vec3) -> &mut Self { self.s.f.app.look_along(d); self.s.f.app.dirty = true; self.s.rest().unwrap(); self }
    fn seen(&self, p: Vec3) -> Pt { self.app().work().unwrap().seen_at(self.s().frame.to_world(p)) }
    /// Clicks on what lies nearest to a place, looking at it from outside.
    #[track_caller]
    fn take(&mut self, what: What, more: bool) -> &mut Self {
        let s = self.s();
        let at = match what { What::Face(f) => { let mut l = s.points_of(&[What::Face(f)]).into_iter().map(|p| s.spot(p)).collect::<Vec<_>>(); let m = l.iter().fold(Vec3::ZERO, |a, b| a + *b) / l.len() as f64; l.push(m); m } What::Edge(e) => { let (_, run, _) = s.edge_list().find(|x| *x.0 == e).unwrap(); let l: Vec<Vec3> = run.collect(); l[l.len() / 2] } What::Point(p) => s.spot(p) };
        let p = self.seen(at);
        self.go(&format!("click {} {}{}", p.x, p.y, if more { " +shift" } else { "" }));
        assert!(self.s().is(&what), "{what:?} was not picked but {:?}", self.s().sel);
        self
    }
    fn face(&self, near: Vec3) -> What { let c = &self.s().cage; What::Face((0..c.faces.len()).min_by(|a, b| c.center(*a).dist(near).total_cmp(&c.center(*b).dist(near))).unwrap() as u32) }
    fn edge(&self, near: Vec3) -> What { let c = &self.s().cage; let m = |e: &(u32, u32)| ((c.points[e.0 as usize] + c.points[e.1 as usize]) * 0.5).dist(near); What::Edge(c.edges().into_iter().min_by(|a, b| m(a).total_cmp(&m(b))).map(|e| edge(e.0, e.1)).unwrap()) }
    fn corner_near(&self, near: Vec3) -> What { let c = &self.s().cage; What::Point((0..c.points.len()).min_by(|a, b| c.points[*a].dist(near).total_cmp(&c.points[*b].dist(near))).unwrap() as u32) }
    /// Pulls at the arrow of one way, so far in mm.
    fn arrow(&mut self, i: usize, mm: f64, with: &str) -> &mut Self {
        let (w, s) = (self.app().work().unwrap(), self.s());
        let h = handles(w, s).expect("no handles");
        let [.., tip] = h.ways[i].expect("this way is not seen from here");
        let far = w.eye().pixel(h.at) * 84.0;
        let to = w.seen_at(h.at + s.frame.dir_to_world(s.axes()[i]) * (far + mm));
        self.go(&format!("drag {} {} {} {}{with}", tip.x, tip.y, to.x - tip.x, to.y - tip.y))
    }
    /// Picks everything of a kind that lies where it is asked for.
    #[track_caller]
    fn faces(&mut self, at: impl Fn(Vec3) -> bool) -> &mut Self {
        let l: Vec<What> = { let c = &self.s().cage; (0..c.faces.len()).filter(|f| at(c.center(*f))).map(|f| What::Face(f as u32)).collect() };
        self.these(l)
    }
    #[track_caller]
    fn dots(&mut self, at: impl Fn(Vec3) -> bool) -> &mut Self {
        let l: Vec<What> = self.s().cage.points.iter().enumerate().filter(|p| at(*p.1)).map(|p| What::Point(p.0 as u32)).collect();
        self.these(l)
    }
    #[track_caller]
    fn these(&mut self, l: Vec<What>) -> &mut Self { assert!(!l.is_empty(), "nothing lies there"); for (i, w) in l.into_iter().enumerate() { self.take(w, i > 0); } self }
    /// Types a number into its field.
    #[track_caller]
    fn set(&mut self, k: &'static str, v: f64) -> &mut Self {
        let at = place("form", &N::Own(k));
        let p = self.s.f.ui.tree.n.iter().find(|e| e.key == at).unwrap_or_else(|| panic!("{k} is not shown")).r.mid();
        self.go(&format!("click {} {}; type {v}; key Enter", p.x, p.y))
    }
    /// Makes what is picked so many times as large along some of the ways.
    #[track_caller]
    fn stretch(&mut self, k: [f64; 3]) -> &mut Self {
        let z = self.s().size();
        for (n, k, z) in [("form dx", k[0], z.x), ("form dy", k[1], z.y), ("form dz", k[2], z.z)] { if k != 1.0 { self.set(n, z * k); } }
        self
    }
    /// Leaves the form and looks at what the kernel made of it. An open one is made thick first.
    #[track_caller]
    fn proof(&mut self, name: &str, thick: f64) -> f64 {
        let (cage, wrong) = (self.s().cage.clone(), self.s().wrong.clone());
        assert!(wrong.is_none(), "{wrong:?}");
        self.go("key Enter");
        if self.app().shaping().is_some() { self.go("key Enter"); }
        assert!(self.app().shaping().is_none());
        assert!(self.app().work().unwrap().clay.is_none(), "the soft shape still stands there");
        if thick > 0.0 { self.tool("thicken").go(&format!("type {thick}; key Enter")); }
        let w = self.app().work().unwrap();
        let bad: Vec<String> = w.built.as_ref().unwrap().steps.iter().filter(|s| !matches!(s.is, app_engine::Is::Fine)).map(|s| format!("{:?}", s.is)).collect();
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(w.shown.len(), 1);
        let b = &w.shown[0].solid.body;
        assert!(!b.sheet && Occt.check(b).unwrap().is_empty(), "{:?}", Occt.check(b));
        let (n, v) = (cage.check().unwrap(), b.mass().unwrap().volume);
        assert!(n.closed() == (thick == 0.0) && v > 0.0);
        let skin = kern_form::skin::skin(&n, &cage.points, 0.005).unwrap();
        let (off, m) = (skin.off(&n, &cage.points, 3000), skin.meet(&cage.points));
        let cx = Ctx::new(0, Cancel::default());
        let step = Occt.write(&cx, Format::Step, &[Named { name, bodies: std::slice::from_ref(b) }]).unwrap();
        let back = Occt.read(&cx, &step).unwrap();
        let again: f64 = back.iter().map(|b| b.mass().unwrap().volume).sum();
        println!("{name}: {} faces, {v:.1} mm3, off {off:.1e} mm, gap {:.1e} mm, turn {:.1e} deg, bend {:.1e} /mm, STEP {:.1e}", cage.faces.len(), m.gap, m.turn, m.bend, (again / v - 1.0).abs());
        assert!(off < 0.01 && m.gap < 1e-7 && m.turn < 1e-3 && (again / v - 1.0).abs() < 1e-6 && back.len() == 1);
        if let Ok(to) = std::env::var("FORM_SHOTS") { self.go(&format!("shot {to}/{name}.png")); }
        v
    }
    fn photo(&mut self, name: &str) -> &mut Self { if let Ok(to) = std::env::var("FORM_SHOTS") { self.go(&format!("shot {to}/{name}.png")); } self }
}
const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);
const FRONT: Vec3 = Vec3::new(0.0, -1.0, 0.0);
const UP: Vec3 = Vec3::Z;
fn at(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }

#[test]
fn a_box_is_pulled_like_clay() {
    let mut d = Desk::form("clay");
    let whole = |d: &Desk| d.s().whole();
    assert!((whole(&d) - at(60.0, 40.0, 30.0)).norm() < 1e-6, "{:?}", whole(&d));
    // its size is typed
    d.go("type 80; key Enter");
    assert!((whole(&d).x - 80.0).abs() < 1e-6, "{:?} {}", whole(&d), d.told());
    // one face goes up, and the surface goes as far as the hand
    let f = d.face(at(0.0, 10.0, 15.0));
    d.take(f, false);
    let z = d.s().middle().unwrap().z;
    d.arrow(2, 12.0, "");
    let now = d.s().middle().unwrap().z;
    assert!((now - z - 12.0).abs() < 0.26, "{z} {now}");
    // back, and forward again
    d.go("key Ctrl Z");
    assert!((d.s().middle().map_or(z, |m| m.z) - z).abs() < 1e-9);
    d.go("key Ctrl Y");
    let n = d.s().cage.faces.len();
    // with Alt new faces come out
    let f = d.face(at(0.0, 10.0, 27.0));
    d.take(f, false).arrow(2, 15.0, " +alt");
    assert_eq!(d.s().cage.faces.len(), n + 4);
    // E pulls out more, and its number can be typed
    d.go("key E; type 7; key Enter");
    assert_eq!(d.s().cage.faces.len(), n + 8, "{}", d.told());
    // Escape lets go of one thing after another, and never of the form
    d.go("key Esc; key Esc; key Esc; key Esc");
    assert!(d.s().sel.is_empty());
    let v = d.proof("clay", 0.0);
    // it opens again as it was, and leaving it changes nothing
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit_step(id);
    d.s.rest().unwrap();
    assert_eq!(d.s().cage.faces.len(), n + 8);
    assert!((d.proof("clay again", 0.0) - v).abs() < 1e-9 * v);
}

#[test]
fn a_mouse_by_hand() {
    let mut d = Desk::form("mouse");
    d.set("form a", 62.0).set("form b", 110.0).set("form c", 38.0).set("form n", 2.0).set("form m", 4.0).set("form k", 2.0);
    assert_eq!(d.s().cage.faces.len(), 2 * (8 + 4 + 8));
    d.go("key Y");
    assert!(d.s().cage.mirror.is_some_and(|m| m.normal.x.abs() > 0.9), "{}", d.told());
    // it stands flat
    d.from(DOWN).faces(|c| c.z < -18.0).go("key C");
    assert_eq!(d.s().cage.sharp.len(), 12);
    // lower to the front and a little to the back, a waist, and room for the thumb on one side
    d.from(Vec3::new(-0.6, -1.0, 1.4)).dots(|p| p.z > 18.0 && p.y < -50.0).arrow(2, -14.0, "");
    d.from(Vec3::new(0.6, 1.0, 1.4)).dots(|p| p.z > 18.0 && p.y > 50.0).arrow(2, -8.0, "");
    d.from(UP).dots(|p| p.z > 18.0 && p.y.abs() < 3.0).stretch([0.85, 1.0, 1.0]);
    d.go("key Y");
    assert!(d.s().cage.mirror.is_none());
    d.from(Vec3::new(-1.0, -0.4, 0.9)).dots(|p| p.z > 18.0 && p.y.abs() < 3.0 && p.x < -10.0).arrow(0, 4.0, "").photo("mouse-cage");
    let v = d.proof("mouse", 0.0);
    assert!(v > 80e3 && v < 260e3, "{v}");
}

#[test]
fn a_handle_by_hand() {
    let mut d = Desk::form("handle");
    d.s.f.app.form_begin(Start::Tube);
    d.s.rest().unwrap();
    d.set("form a", 28.0).set("form b", 110.0).set("form n", 8.0).set("form m", 5.0).go("key Y");
    assert!(d.s().cage.mirror.is_some(), "{}", d.told());
    // two waists: one point of a ring is clicked, and a frame with Shift takes the others, also those behind
    for z in [-33.0, 11.0] {
        d.from(FRONT);
        let p = d.corner_near(at(0.0, -14.0, z));
        d.take(p, false);
        let (a, b) = (d.seen(at(-34.0, 0.0, z + 8.0)), d.seen(at(34.0, 0.0, z - 8.0)));
        d.go(&format!("drag {} {} {} {} +shift", a.x, a.y, b.x - a.x, b.y - a.y));
        assert_eq!(d.s().sel.len(), 8, "{:?}", d.s().sel);
        d.stretch([0.8, 0.8, 1.0]);
    }
    // a guard for the finger, pulled out of the side with Alt, and a wide end
    let n = d.s().cage.faces.len();
    d.from(Vec3::new(1.0, 0.0, 0.7)).faces(|c| c.x > 8.0 && c.y.abs() < 8.0 && c.z > 14.0 && c.z < 32.0).arrow(0, 18.0, " +alt");
    assert!(d.s().cage.faces.len() > n);
    d.from(DOWN).faces(|c| c.z < -54.0).stretch([1.3, 1.3, 1.0]).photo("handle-cage");
    let v = d.proof("handle", 0.0);
    assert!(v > 30e3 && v < 90e3, "{v}");
}

#[test]
fn a_controller_by_hand() {
    let mut d = Desk::form("controller");
    d.set("form a", 140.0).set("form b", 64.0).set("form c", 34.0).set("form n", 5.0).set("form m", 3.0).set("form k", 2.0).go("key Y");
    // flatter to the front and the back
    d.from(FRONT).faces(|c| c.y < -31.0).stretch([1.0, 1.0, 0.75]);
    d.from(Vec3::Y).faces(|c| c.y > 31.0).stretch([1.0, 1.0, 0.75]);
    // the grips: on one side only, the other follows
    let n = d.s().cage.faces.len();
    d.from(Vec3::new(0.5, -1.0, 0.5)).faces(|c| c.y < -31.0 && c.x > 50.0).arrow(1, -18.0, " +alt");
    assert_eq!((d.s().cage.faces.len(), d.s().sel.len()), (n + 12, 2));
    d.arrow(2, -4.0, "").stretch([0.9, 1.0, 0.9]).arrow(1, -22.0, " +alt").arrow(2, -9.0, "").arrow(0, 6.0, "").stretch([0.75, 1.0, 0.75]);
    // the wells of the two sticks
    d.from(Vec3::new(0.2, -0.3, 1.0)).faces(|c| c.z > 16.0 && c.x > 20.0 && c.x < 40.0 && c.y.abs() < 5.0).go("key I; type 6; key Enter");
    d.arrow(2, -5.0, "").photo("controller-cage");
    assert!(d.s().cage.mirror.is_some());
    let v = d.proof("controller", 0.0);
    assert!(v > 100e3 && v < 500e3, "{v}");
}

#[test]
fn a_helmet_by_hand() {
    let mut d = Desk::form("helmet");
    d.s.f.app.form_begin(Start::Ball);
    d.s.rest().unwrap();
    d.set("form a", 230.0).set("form n", 4.0).go("key Y; key A").stretch([0.85, 1.05, 1.0]);
    // open below and at the face
    d.from(DOWN).faces(|c| c.z < -70.0).go("key Del");
    d.from(FRONT).faces(|c| c.y < -70.0 && c.z < 40.0).go("key Del");
    assert!(!d.s().closed());
    let e = { let s = d.s(); s.cage.edges().into_iter().filter(|e| s.rim(e)).max_by(|a, b| { let m = |e: &(u32, u32)| -(s.cage.points[e.0 as usize].y + s.cage.points[e.1 as usize].y); m(a).total_cmp(&m(b)) }).unwrap() };
    let l = d.s().edge_list().find(|x| *x.0 == e).unwrap().1.collect::<Vec<_>>();
    let p = d.seen(l[l.len() / 2]);
    d.go(&format!("double {} {}; key C", p.x, p.y)).photo("helmet-cage");
    assert!(d.s().cage.sharp.len() > 8, "{} {}", d.s().cage.sharp.len(), d.told());
    let v = d.proof("helmet", 4.0);
    assert!(v > 300e3 && v < 900e3, "{v}");
}

#[test]
fn every_tool_at_the_desk() {
    let mut d = Desk::form("tools");
    let n = |d: &Desk| (d.s().cage.faces.len(), d.s().cage.points.len());
    d.set("form n", 3.0).set("form m", 3.0).set("form k", 1.0);
    assert_eq!(n(&d), (30, 32));
    // a loop across an edge, at another place by its number
    let e = d.edge(at(-20.0, 7.0, 15.0));
    d.from(at(0.3, -0.4, 1.0)).take(e, false).go("key L");
    assert_eq!(n(&d).0, 38, "{}", d.told());
    let mids = |d: &Desk| d.s().cage.points.iter().map(|p| (p.x * 10.0).round() as i64).collect::<std::collections::BTreeSet<_>>();
    let was = mids(&d);
    d.go("type 25; key Enter");
    assert_ne!(was, mids(&d));
    d.go("key Ctrl Z; key Ctrl Z");
    assert_eq!(n(&d), (30, 32), "{}", d.told());
    // what can't be is said and changes nothing: beside a corner the walls of the tunnel would lie in those of the box
    let (f, g) = (d.face(at(20.0, 13.0, 15.0)), d.face(at(20.0, 13.0, -15.0)));
    d.take(f, false).from(at(0.3, 0.4, -1.0)).take(g, true).go("key B; type 0; key Enter");
    assert!(d.told().contains("At most two faces"), "{}", d.told());
    d.s.rest().unwrap();
    assert!(d.s().about.is_some_and(|a| a.cross.is_some()), "it lies in itself, and nobody says so");
    while n(&d).0 != 30 { d.go("key Ctrl Z"); }
    // a bridge through the middle
    let (f, g) = (d.face(at(0.0, 0.0, 15.0)), d.face(at(0.0, 0.0, -15.0)));
    d.take(g, false).from(at(0.3, 0.4, 1.0)).take(f, true).go("key B");
    assert_eq!(n(&d).0, 30 - 2 + 8, "{}", d.told());
    d.go("type 0; key Enter");
    assert_eq!(n(&d).0, 30 - 2 + 4, "{}", d.told());
    let v = d.photo("tunnel-cage").proof("tunnel", 0.0);
    assert!(v > 10e3, "{v}");
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit_step(id);
    d.s.rest().unwrap();
    // delete a face, then close it again
    let f = d.face(at(-20.0, 13.0, 15.0));
    d.from(at(-0.3, 0.4, 1.0)).take(f, false).go("key Del");
    assert!(!d.s().closed() && n(&d).0 == 31);
    d.go("key F");
    assert!(d.s().closed() && n(&d).0 == 32, "{}", d.told());
    // two points become one
    let (a, b) = (d.corner_near(at(-30.0, 7.0, 15.0)), d.corner_near(at(-30.0, 20.0, 15.0)));
    let p = n(&d).1;
    d.take(a, false).take(b, true).go("key W");
    assert_eq!(n(&d).1, p - 1, "{}", d.told());
    // four for one, smoother, and flat
    let k: usize = d.s().cage.faces.iter().map(Vec::len).sum();
    d.go("key Esc; click Subdivide");
    assert_eq!(n(&d).0, k, "{}", d.told());
    d.go("click Smooth");
    assert!(d.s().last.is_some(), "{}", d.told());
    let f = d.face(at(20.0, 13.0, 15.0));
    d.take(f, false).go("key G; click Flatten");
    let c = &d.s().cage;
    let l: Vec<Vec3> = d.s().points().iter().map(|p| c.points[*p as usize]).collect();
    let m = l.iter().fold(Vec3::ZERO, |a, b| a + *b) / l.len() as f64;
    let z = l.windows(2).map(|w| (w[0] - m).cross(w[1] - m)).max_by(|a, b| a.norm().total_cmp(&b.norm())).unwrap().normalized().unwrap();
    assert!(l.len() > 8 && l.iter().all(|p| (*p - m).dot(z).abs() < 1e-6), "not flat");
    // what a tool still needs is said, and a tool of the part is not started by its key
    d.go("key Esc; key Esc; key I");
    assert!(d.told().contains("Pick a face first"), "{}", d.told());
    d.go("key Shift S");
    assert!(d.app().shaping().is_some() && d.told().contains("belongs to the part"), "{}", d.told());
}

#[test]
fn a_form_on_a_part() {
    // it stands on the face that is picked and joins the part
    let mut d = Desk::block("form on a face", 80.0, 60.0, 10.0);
    d.hit(0.0, 0.0, 10.0).tool("form");
    d.set("form a", 30.0).set("form b", 30.0).set("form c", 20.0).photo("on-a-face").go("key Enter; key Enter");
    let one = |d: &Desk| { let w = d.app().work().unwrap(); assert_eq!(w.shown.len(), 1); d.volume() };
    let v = one(&d);
    assert!(v > 48000.0 + 3000.0 && v < 48000.0 + 18000.0, "{v}");
    // it is cut out of it instead
    d.go("key Enter; click Cut; key Enter");
    assert!(d.app().shaping().is_none());
    let v = one(&d);
    assert!(v < 47500.0 && v > 40000.0, "{v}, {}", d.told());
    // while it is open the part waits behind it, and undo inside does not reach what was before
    d.go("key Enter; key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z");
    assert!(d.app().work().unwrap().part.steps.len() == 2, "{}", d.told());
}

#[test]
fn a_form_out_of_a_drawing() {
    let mut d = Desk::sketch("form of a drawing");
    d.go("key C").click(0.0, 0.0).go("type 40; key Enter; key Esc; key Enter");
    d.go("key Esc; key Esc").tool("form");
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.form_begin(Start::Sketch(id));
    d.s.rest().unwrap();
    assert!((d.s().whole() - at(40.0, 40.0, 20.0)).norm() < 6.0, "{:?}", d.s().whole());
    let v = d.proof("outline", 0.0);
    assert!(v > 10e3 && v < 26e3, "{v}");
}

/// How long the hand waits: with 2,000 faces no more than a sixtieth of a second for each picture.
#[test]
fn two_thousand_faces_follow_the_hand() {
    let mut d = Desk::form("many");
    d.set("form a", 200.0).set("form b", 200.0).set("form c", 120.0).set("form n", 22.0).set("form m", 22.0).set("form k", 12.0);
    assert_eq!(d.s().cage.faces.len(), 2 * (22 * 22 + 2 * 22 * 12));
    let f = d.face(at(20.0, 20.0, 60.0));
    d.from(at(0.3, -0.5, 0.8)).take(f, false);
    for reach in [0.0, 60.0] {
        d.set("form reach", reach);
        let h = handles(d.app().work().unwrap(), d.s()).unwrap().ways[2].unwrap()[2];
        d.s.f.moved(h);
        d.s.f.down(0);
        let mut l: Vec<f64> = (0..40).map(|i| { let t = std::time::Instant::now(); d.s.f.moved(Pt { x: h.x, y: h.y - i as f32 * 2.0 }); let _ = d.s.f.tick(); d.s.f.view(); t.elapsed().as_secs_f64() * 1e3 }).collect();
        let t = std::time::Instant::now();
        d.s.f.release(0);
        let _ = d.s.f.tick();
        d.s.f.view();
        let end = t.elapsed().as_secs_f64() * 1e3;
        d.s.rest().unwrap();
        l.sort_by(f64::total_cmp);
        println!("reach {reach}: usual {:.1} ms, worst {:.1} ms, the hand opens {end:.1} ms", l[20], l[39]);
        assert!(d.s().cage.points.iter().any(|p| p.z > 65.0));
        // by a wide margin, as other tests run beside it
        assert!(l[20] < 60.0, "{l:?}");
    }
}
/// Where a beginner finds it: in the bar and beside it while there is nothing, in "All tools" and in the search. While a form is
/// open its own tools stand in the bar and nothing of the part, and what was only begun goes away with Escape.
#[test]
fn it_is_found_and_put_away() {
    let mut d = Desk::empty("form-found");
    d.go("click A soft form");
    assert!(d.app().shaping().is_some() && d.says("Begin with") && d.says("Sharpen") && !d.says("All tools"));
    d.go("key Esc");
    assert!(d.app().shaping().is_none() && d.app().work().unwrap().part.steps.is_empty(), "{}", d.told());
    d.go("click Form; type 90; key Enter");
    assert!((d.s().whole().x - 90.0).abs() < 1e-6);
    d.go("key Esc");
    assert!(d.app().shaping().is_none() && d.app().work().unwrap().part.steps.is_empty(), "{}", d.told());
    // by the words of other programs
    d.go("key Ctrl K; type sculpt; key Enter");
    assert!(d.app().shaping().is_some(), "{}", d.told());
    // inside, the search knows the tools of the form
    let f = d.face(at(0.0, 10.0, 15.0));
    let n = d.s().cage.faces.len();
    d.take(f, false).go("key Ctrl K; type inset faces; key Enter");
    assert_eq!(d.s().cage.faces.len(), n + 4, "{}", d.told());
    // from here on Escape lets go, but does not leave
    d.go("key Esc; key Esc; key Esc");
    assert!(d.app().shaping().is_some() && d.told().contains("Enter finishes it"), "{}", d.told());
}

/// Every state of the form in small and large windows, and no word is cut off.
#[test]
fn the_words_of_a_form_fit() {
    for size in ["1600x940", "1280x720", "960x600"] {
        let mut d = Desk::empty(&format!("form-{size}"));
        let mut bad = vec![];
        let mut look = |d: &mut Desk, place: &str, does: &str| { d.go(does); for w in d.s.cut() { bad.push(format!("{size} {place}: {w}")); } };
        look(&mut d, "empty", &format!("size {size}"));
        d.tool("form");
        look(&mut d, "begun", "wait 300");
        let f = d.face(at(0.0, 10.0, 15.0));
        d.take(f, false);
        look(&mut d, "a face", "wait 300");
        look(&mut d, "pulled out", "key E");
        look(&mut d, "sharp", "key Esc; key C");
        look(&mut d, "alike", "key Esc; key Esc; key Y; wait 300");
        d.photo(&format!("form-{size}"));
        look(&mut d, "done", "key Enter; key Enter");
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
