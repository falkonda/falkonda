//! Standard parts, used the way somebody at the desk would: found by a word, put into a hole with a click, changed later.
use crate::asm::Asm;
use crate::walk::Desk;
use app_doc::app_joint::CompId;
use app_doc::norms::{FAMILIES, Norm};
use app_doc::steps::{Does, Fit, Head, Hole, Num, On, Spot};
use kern_math::Vec3;
use kern_occt::show::Sits;

pub fn hole(fit: Fit, screw: &str, head: Head, at: &[(f64, f64)]) -> Hole { Hole { fit, screw: screw.into(), head, spots: at.iter().map(|p| Spot { x: p.0.into(), y: p.1.into() }).collect(), ..Default::default() } }
impl Desk {
    fn all(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn all_names(&self) -> Vec<&str> { self.all().doc.mech.components().iter().map(|c| c.name.as_str()).collect() }
    fn who(&self, name: &str) -> CompId { self.all().doc.mech.components().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name} among {:?}, {}", self.all_names(), self.told())).id }
    fn spot(&self, name: &str, p: [f64; 3]) -> Vec3 { self.all().doc.mech.world(self.who(name)).transform().point(Vec3::new(p[0], p[1], p[2])) }
    /// Clicks the hole of the plate that stands there.
    pub fn fill(&mut self, x: f64, y: f64, z: f64) -> &mut Self { let p = self.on(x, y, z); self.go(&format!("move {0} {1}; click {0} {1}; wait 1500", p.x, p.y)) }
    /// A plate of 60 × 40 × 12 with these holes in its top, in an assembly, and the list of standard parts open.
    pub fn plate(name: &str, holes: Vec<Hole>) -> Self { let mut d = Self::block(name, 60.0, 40.0, 12.0); d.drilled(holes); d }
    /// What the pictures of the cards begin with.
    pub fn bench(&mut self) { self.tool("block").go("type 12; key Tab; type 60; key Tab; type 40; key Enter"); self.drilled(vec![hole(Fit::Clear, "M5", Head::None, &[(-15.0, 0.0), (15.0, 0.0), (15.0, 12.0)])]); }
    /// The first screw or the like in the assembly.
    pub fn a_norm(&self) -> CompId { self.all().doc.mech.components().iter().map(|c| c.id).find(|c| self.app().norm_of(*c).is_some()).unwrap() }
    pub fn drilled(&mut self, holes: Vec<Hole>) {
        let d = self;
        let w = d.app().work().unwrap();
        let s = &w.shown[0];
        let top = s.seen.faces.iter().position(|f| matches!(f.sits, Sits::Plane { o, n, .. } if n.z > 0.9 && o.z > 11.0)).unwrap();
        let on = On::Face(s.solid.faces[top]);
        d.s.f.app.edit(|p| { for h in holes { p.add(Does::Hole(Hole { on: on.clone(), ..h })); } Ok(()) }).unwrap();
        d.go("key Esc; wait 1500");
        let id = d.app().here;
        d.s.f.app.new_assembly(id);
        d.go("wait 1500; key Esc");
        d.s.f.app.open_norms();
        d.go("wait 300");
    }
}
#[track_caller]
fn near(a: Vec3, b: [f64; 3]) { assert!(a.dist(Vec3::new(b[0], b[1], b[2])) < 1e-6, "{a:?} and not {b:?}"); }

#[test]
fn a_screw_goes_through_and_brings_its_nut() {
    let mut d = Desk::plate("norm-through", vec![hole(Fit::Clear, "M5", Head::None, &[(-15.0, 0.0), (15.0, 0.0), (15.0, 12.0)])]);
    assert!(d.says("Cap screw") && d.says("Threaded rod"));
    d.go("type cap; wait 100");
    assert!(d.says("Cap screw") && !d.says("Threaded rod"));
    d.go("key Enter; wait 100");
    assert!(d.app().norms_aims());
    d.fill(-15.0, 0.0, 12.0);
    assert_eq!(d.all_names(), ["Project 1", "Cap screw M5 × 20", "Hex nut M5"], "{}", d.told());
    near(d.spot("Cap screw M5 × 20", [0.0; 3]), [-15.0, 0.0, 12.0]);
    near(d.spot("Hex nut M5", [0.0, 0.0, 1.0]), [-15.0, 0.0, -1.0]);
    // a thread in its nut is meant and no clash
    assert!(d.all().check.hits.is_empty(), "{:?}", d.all().check.hits);
    d.go("wait 2000; click Fill 2 holes like it; wait 2000");
    assert_eq!(d.all_names().len(), 7, "{}", d.told());
    assert_eq!(d.app().works.len(), 4, "every size is one part of the project");
    assert!(d.all().check.hits.is_empty() && d.all().doc.mech.state().loose.is_empty());
    // one step back takes all of these out again
    d.go("key Ctrl Z; wait 500");
    assert_eq!(d.all_names().len(), 3);
    // the same hole is full
    d.fill(-15.0, 0.0, 12.0);
    assert_eq!(d.all_names().len(), 3, "{}", d.told());
}

#[test]
fn seats_threads_and_inserts() {
    let mut d = Desk::plate("norm-seats", vec![hole(Fit::Clear, "M4", Head::Sunk, &[(-20.0, 10.0)]), hole(Fit::Clear, "M4", Head::Cone, &[(0.0, 10.0)]), hole(Fit::Thread, "M6", Head::None, &[(20.0, 10.0)]), Hole { h: Some(Num::from(9.0)), ..hole(Fit::Insert, "M3", Head::None, &[(-20.0, -10.0)]) }]);
    d.go("type iso 4762; key Enter; wait 100");
    d.fill(-20.0, 10.0, 12.0);
    let cap = d.all_names()[1].to_string();
    assert!(cap.starts_with("Cap screw M4"), "{cap}, {}", d.told());
    assert!(d.spot(&cap, [0.0; 3]).z < 10.0, "its head lies in the seat");
    d.fill(20.0, 10.0, 12.0);
    assert!(d.all_names().iter().any(|n| n.starts_with("Cap screw M6")), "{:?}, {}", d.all_names(), d.told());
    assert_eq!(d.all_names().iter().filter(|n| n.contains("nut")).count(), 1, "in a thread there is no nut: {:?}", d.all_names());
    d.fill(-20.0, -10.0, 12.0);
    assert!(d.all_names().contains(&"Melt-in insert M3"), "{:?}, {}", d.all_names(), d.told());
    d.go("click Another kind; wait 100; type flat head; key Enter; wait 100");
    d.fill(0.0, 10.0, 12.0);
    let flat = d.all_names().into_iter().find(|n| n.starts_with("Flat head screw M4")).unwrap_or_else(|| panic!("{:?}, {}", d.all_names(), d.told())).to_string();
    // its cone lies in the cone of the hole, which is a little wider
    let z = d.spot(&flat, [0.0; 3]).z;
    near(d.spot(&flat, [0.0; 3]), [0.0, 10.0, z]);
    assert!((11.8..=12.0).contains(&z), "{z}");
    assert!(d.all().check.hits.is_empty(), "{:?}", d.all().check.hits);
}

#[test]
fn a_bearing_and_a_pin_find_their_size() {
    let plain = |w: f64, deep: Option<f64>, x: f64| Hole { d: w.into(), h: deep.map(Num::from), ..hole(Fit::Plain, "M4", Head::None, &[(x, 0.0)]) };
    let mut d = Desk::plate("norm-bearing", vec![plain(22.0, Some(7.0), -12.0), plain(6.0, None, 15.0)]);
    d.go("type bearing; key Enter; wait 100");
    d.fill(-12.0, 0.0, 5.0);
    assert!(d.all_names().contains(&"Ball bearing 608"), "{:?}, {}", d.all_names(), d.told());
    near(d.spot("Ball bearing 608", [0.0; 3]), [-12.0, 0.0, 5.0]);
    d.go("click Another kind; wait 100; type dowel; key Enter; wait 100");
    d.fill(15.0, 0.0, 12.0);
    assert!(d.all_names().contains(&"Dowel pin ⌀6 × 12"), "{:?}, {}", d.all_names(), d.told());
}

#[test]
fn it_changes_its_size_later_and_is_kept() {
    let mut d = Desk::plate("norm-edit", vec![hole(Fit::Clear, "M5", Head::None, &[(-15.0, 0.0), (15.0, 0.0)])]);
    d.go("type cap; key Enter; wait 100");
    d.fill(-15.0, 0.0, 12.0);
    d.go("click Fill 1 hole like it; wait 1500; click Done; wait 300");
    let c = d.who("Cap screw M5 × 20");
    // the parts made for it stand in no list
    d.go("key I");
    assert!(!d.says("Cap screw M5 × 20, ISO 4762"));
    d.go("key Esc");
    d.s.f.app.norms_edit(c);
    d.go("wait 300");
    assert!(d.says("All 2 of them"));
    d.go("click 25; wait 1500");
    assert_eq!(d.all_names().iter().filter(|n| n.starts_with("Cap screw M5 × 25")).count(), 2, "{:?}", d.all_names());
    near(d.spot("Cap screw M5 × 25", [0.0; 3]), [-15.0, 0.0, 12.0]);
    d.go("click Another kind; wait 100; type hex bolt; key Enter; wait 1500");
    assert_eq!(d.all_names().iter().filter(|n| n.starts_with("Hex bolt M5 × 25")).count(), 2, "{:?}", d.all_names());
    d.go("click Done; wait 300");
    // only what is used is written, and it comes back
    let p = d.app().project();
    assert_eq!(p.items.len(), 4);
    let q = app_doc::Project::read(&p.write()).unwrap();
    assert_eq!(q.items.len(), 4);
    let has = |t: &str| p.items.iter().any(|i| if let app_doc::file::What::Part(p) = &i.what { p.name.starts_with(t) } else { false });
    assert!(has("Hex bolt M5 × 25") && !has("Cap screw"));
}

#[test]
fn a_part_takes_one_as_a_step() {
    let mut d = Desk::block("norm-step", 60.0, 40.0, 12.0);
    let was = d.volume();
    d.go("key Esc");
    d.s.f.app.open_norms();
    d.go("wait 100; type nut; key Enter; wait 500");
    assert!(d.app().tool().is_some_and(|t| t.id == "norm"), "{}", d.told());
    let p = d.on(10.0, 5.0, 12.0);
    d.go(&format!("click {} {}; wait 1500", p.x, p.y));
    let n = |d: &Desk| -> Norm { d.app().work().unwrap().part.is_norm().map(|n| n.1.clone()).or_else(|| d.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Norm(n) = &s.does { Some(n.clone()) } else { None })).unwrap() };
    assert!(matches!(n(&d).on, On::Face(_)) && n(&d).x.0 != "0", "{:?}", n(&d));
    assert!(d.volume() > was + 10.0);
    d.go("click All sizes; click M8#1; wait 1000");
    assert_eq!(n(&d).size, "M8");
    d.go("key Enter; wait 500");
    assert!(d.app().tool().is_none() && d.app().work().unwrap().bodies().len() == 2);
}

/// Every kind can be found by its name and its norm, and has a picture of its own.
#[test]
fn all_kinds_are_found() {
    let mut seen = std::collections::BTreeSet::new();
    for f in &FAMILIES {
        assert_eq!(crate::norms::best(f.name).map(|q| q.id), Some(f.id), "{}", f.name);
        // cap screws and flat heads in inches are in the same norm
        if !f.norm.is_empty() { assert_eq!(crate::norms::best(f.norm).map(|q| q.norm), Some(f.norm), "{}", f.norm); }
        let s = crate::norms::sign(f);
        assert!(include_str!("../assets/icons.txt").lines().any(|l| l.split(' ').next() == Some(s)), "{s}");
        assert!(seen.insert(s), "{s} twice");
    }
    assert_eq!(crate::norms::best("m5x20 hex bolt").unwrap().id, "iso4017");
    assert_eq!(crate::norms::best("6204").unwrap().id, "ball");
    assert_eq!(crate::norms::best("2020").unwrap().id, "slots");
    assert!(crate::norms::meant("m5x20") && !crate::norms::meant("m5") && !crate::norms::meant("round 2"));
}

/// Washers on both sides and another nut, then a hole that is too short, and a view from below.
#[test]
fn washers_lock_nuts_and_what_does_not_fit() {
    let mut d = Desk::plate("norm-washer", vec![hole(Fit::Clear, "M5", Head::None, &[(-15.0, 0.0), (15.0, 0.0)]), Hole { h: Some(Num::from(3.0)), ..hole(Fit::Thread, "M8", Head::None, &[(0.0, 10.0)]) }]);
    d.go("type button; key Enter; wait 100; click Washers; click Lock; wait 100");
    d.fill(-15.0, 0.0, 12.0);
    assert_eq!(d.all_names(), ["Project 1", "Button head screw M5 × 25", "Washer M5", "Washer M5 2", "Lock nut M5"], "{}", d.told());
    near(d.spot("Button head screw M5 × 25", [0.0; 3]), [-15.0, 0.0, 13.0]);
    near(d.spot("Lock nut M5", [0.0; 3]), [-15.0, 0.0, -1.0]);
    assert!(d.all().check.hits.is_empty(), "{:?}", d.all().check.hits);
    d.fill(0.0, 10.0, 12.0);
    assert_eq!(d.all_names().len(), 5, "{}", d.told());
    assert!(d.told().contains("too short"), "{}", d.told());
    // a size chosen by hand is taken as it is
    d.go("click M4; wait 100");
    d.fill(15.0, 0.0, 12.0);
    assert!(d.all_names().iter().any(|n| n.starts_with("Button head screw M4")), "{:?}, {}", d.all_names(), d.told());
}
