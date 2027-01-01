//! Fastening, the way somebody at the desk would do it: all holes at once, where there is no hole, and after a part changed.
use crate::asm::Asm;
use crate::walk::Desk;
use app_doc::app_joint::{CompId, Connector, Kind, Place};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::norms::Norm;
use app_doc::steps::{Does, Fit, Head, Hole, On, Simple, Spot};
use kern_math::Vec3;

pub fn hole(fit: Fit, screw: &str, head: Head, at: &[(f64, f64)]) -> Hole { Hole { fit, screw: screw.into(), head, spots: at.iter().map(|p| Spot { x: p.0.into(), y: p.1.into() }).collect(), ..Default::default() } }
impl Desk {
    /// Plates of 60 × 35 that lie on each other, the lowest first: how thick, and the holes from its top.
    pub fn pile(name: &str, l: &[(f64, Vec<Hole>)]) -> Self {
        let mut d = Self::block(name, 60.0, 40.0, l[0].0);
        d.pile_up(l);
        d
    }
    pub fn pile_up(&mut self, l: &[(f64, Vec<Hole>)]) {
        self.go("key Esc; wait 500");
        let app = &mut self.s.f.app;
        let first = app.here.unwrap();
        let mut ids = vec![first];
        for (i, q) in l.iter().enumerate() {
            let mut p = app_doc::Part::new(&format!("Plate {}", i + 1));
            p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: q.0.into(), ..Default::default() }));
            // the holes stand on a plane at its top
            let plane = p.add(Does::Plane(app_doc::steps::Plane { d: q.0.into(), ..Default::default() }));
            for h in &q.1 { p.add(Does::Hole(Hole { on: On::Plane(plane), ..h.clone() })); }
            if i > 0 { ids.push(app.add_work(p)); } else { let w = app.works.iter_mut().find(|w| w.id == first).unwrap(); w.part = p; w.changed(); }
        }
        app.new_assembly(Some(first));
        self.go("wait 1500; key Esc");
        let app = &mut self.s.f.app;
        let mut z = l[0].0;
        for (id, q) in ids.iter().zip(l).skip(1) {
            let id = *id;
            app.asm_edit(|d: &mut Assembly| {
                let c = d.insert(&format!("Plate {id}"), Comp { of: Of::Part(id), ..Comp::default() }, Place { at: Vec3::new(0.0, 0.0, z), ..Place::HOME });
                let g = d.mech.components()[0].id;
                d.mech.tie(Kind::Rigid.between(Connector::new(g, Vec3::new(0.0, 0.0, z), Vec3::Z, Vec3::X), Connector::new(c, Vec3::ZERO, Vec3::Z, Vec3::X)).flip(false).start(0.0)).map_err(|e| e.why)?;
                Ok(())
            }).unwrap();
            z += q.0;
        }
        self.go("wait 2500; key Shift F; wait 1500");
    }
    /// Another height for one of them, as somebody would type it in its part.
    pub fn thick(&mut self, i: usize, h: f64) {
        let id = self.app().asm().unwrap().doc.comps.values().filter_map(|c| if let Of::Part(p) = c.of { Some(p) } else { None }).nth(i).unwrap();
        let w = self.s.f.app.works.iter_mut().find(|w| w.id == id).unwrap();
        for s in &mut w.part.steps { match &mut std::sync::Arc::make_mut(s).does { Does::Simple(q) => q.h = h.into(), Does::Plane(q) => q.d = h.into(), _ => {} } }
        w.changed();
        self.go("wait 3000");
    }
    fn it(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    /// The standard parts in it, sorted.
    fn screws(&self) -> Vec<String> { let mut l: Vec<String> = self.it().doc.mech.components().iter().filter_map(|c| { let n = self.app().norm_of(c.id)?; let s = n.short(n.len.0.parse().ok()); assert!(c.name.starts_with(s.english()), "{} is called {}", s.english(), c.name); Some(String::from(s)) }).collect(); l.sort(); l }
    fn first_screw(&self) -> CompId { self.it().doc.mech.components().iter().map(|c| c.id).find(|c| self.app().norm_of(*c).is_some_and(|n: &Norm| n.family().unwrap().group == app_doc::norms::Group::Screws)).unwrap() }
    fn spot_at(&mut self, x: f64, y: f64, z: f64) -> &mut Self { let p = self.on(x, y, z); self.go(&format!("move {0} {1}; click {0} {1}; wait 3500", p.x, p.y)) }
}

#[test]
fn one_click_fills_them_all() {
    let four = [(-20.0, -10.0), (20.0, -10.0), (-20.0, 10.0), (20.0, 10.0)];
    let mut d = Desk::pile("fasten-all", &[
        (15.0, vec![hole(Fit::Thread, "M5", Head::None, &four), hole(Fit::Clear, "M4", Head::None, &[(0.0, 10.0)]), hole(Fit::Clear, "M3", Head::None, &[(8.0, 0.0)])]),
        (8.0, vec![hole(Fit::Clear, "M5", Head::Sunk, &four), hole(Fit::Clear, "M4", Head::Cone, &[(0.0, 10.0)])]),
    ]);
    assert!(d.says("5 screw holes are empty"), "{:?}", d.it().fast.empty.iter().map(|e| (e.sure, e.plan.as_ref().map(|p| p.say()))).collect::<Vec<_>>());
    d.go("key F; wait 1000");
    assert!(d.says("Fill 5 holes") && d.says("Through one part only"), "{}", d.told());
    d.go("click Fill 5 holes; wait 2500");
    let l = d.screws();
    assert_eq!(l.iter().filter(|n| n.starts_with("Cap screw M5")).count(), 4, "{l:?} {}", d.told());
    assert_eq!(l.iter().filter(|n| n.starts_with("Flat head screw M4")).count(), 1, "{l:?}");
    assert_eq!(l.iter().filter(|n| n.starts_with("Hex nut M4")).count(), 1, "{l:?}");
    assert_eq!(l.len(), 6, "{l:?}");
    assert!(d.it().check.hits.is_empty(), "{:?}", d.it().check.hits);
    assert!(d.it().fast.stacks.len() == 5 && d.it().fast.stacks.iter().all(|s| s.fits && s.wrong.is_none()), "{:?}", d.it().fast.stacks);
    // the one that holds nothing together stays off until somebody wants it
    assert_eq!(d.it().fast.empty.iter().filter(|e| !e.sure).count(), 1);
    d.go("key Ctrl Z; wait 1500");
    assert!(d.screws().is_empty(), "one step back takes all out");
    d.go("click Lock; wait 1500; click Fill 5 holes; wait 2000");
    assert!(d.screws().iter().any(|n| n.starts_with("Lock nut M4")), "{:?}", d.screws());
}

#[test]
fn a_thicker_plate_gets_longer_screws() {
    let at = [(-20.0, 0.0), (20.0, 0.0)];
    let mut d = Desk::pile("fasten-follow", &[(20.0, vec![hole(Fit::Thread, "M5", Head::None, &at)]), (6.0, vec![hole(Fit::Clear, "M5", Head::None, &at)])]);
    d.go("key F; wait 1000; click Fill 2 holes; wait 2500; key Esc; wait 500");
    let was = d.screws();
    assert_eq!(was, ["Cap screw M5 × 16"; 2], "{}", d.told());
    // the upper plate becomes thicker
    d.thick(1, 16.0);
    assert_eq!(d.screws(), ["Cap screw M5 × 25", "Cap screw M5 × 25"], "{} {:?}", d.told(), d.it().fast.stacks);
    assert!(d.told().contains("fitted again"), "{}", d.told());
    let c = d.first_screw();
    let z = d.it().doc.mech.world(c).transform().point(Vec3::ZERO).z;
    assert!((z - 36.0).abs() < 1e-6, "its head lies on the plate: {z}");
    assert!(d.it().fast.stacks.iter().all(|s| s.fits));
    // one with a length somebody chose stays, and is told
    d.s.f.app.norms_edit(c);
    d.go("wait 300; click 35; wait 1500; click Done; wait 1500; key Esc");
    assert!(d.screws()[0].ends_with("× 35"), "{:?}", d.screws());
    d.thick(1, 60.0);
    assert!(d.screws().iter().all(|s| s.ends_with("× 35")), "{:?}", d.screws());
    assert!(d.says("Cap screw M5 × 35 does not reach its thread"), "{:?}", d.it().fast.stacks);
    d.go("click Fit all 2; wait 2500");
    assert!(d.screws().iter().all(|s| s.ends_with("× 70")), "{:?} {}", d.screws(), d.told());
}

/// The nut on the far side belongs to its screw, also when that has become too short to reach it.
#[test]
fn a_nut_comes_along() {
    let mut d = Desk::pile("fasten-nut", &[(10.0, vec![hole(Fit::Clear, "M6", Head::None, &[(0.0, 0.0)])]), (10.0, vec![hole(Fit::Clear, "M6", Head::Cone, &[(0.0, 0.0)])])]);
    d.go("key F; wait 1000; click Fill 1 hole; wait 2500; key Esc; wait 500");
    assert_eq!(d.screws(), ["Flat head screw M6 × 30", "Hex nut M6"], "{}", d.told());
    d.thick(1, 40.0);
    assert_eq!(d.screws(), ["Flat head screw M6 × 60", "Hex nut M6"], "{} {:?}", d.told(), d.it().fast.stacks);
    assert!(d.it().fast.stacks[0].fits);
    // the lower one: its nut moves along on its face
    d.thick(0, 30.0);
    assert!(d.it().fast.stacks[0].fits || d.it().fast.stacks[0].wrong.is_some(), "{:?}", d.it().fast.stacks);
}

/// An insert melted into the lower part, and two of the same part, where only a nut can hold.
#[test]
fn inserts_and_equal_parts() {
    let mut d = Desk::pile("fasten-insert", &[(20.0, vec![]), (6.0, vec![])]);
    d.s.f.app.last.fasten.ask = crate::asm::fasten::Ask { hold: crate::asm::fasten::Hold::Insert, size: Some("M3"), ..Default::default() };
    d.go("key F; wait 500");
    d.spot_at(-15.0, 8.0, 26.0);
    let l = d.screws();
    assert!(l.len() == 2 && l[0].starts_with("Cap screw M3") && l[1] == "Melt-in insert M3", "{l:?} {}", d.told());
    assert!(d.it().fast.stacks[0].fits && d.it().check.hits.is_empty(), "{:?} {:?}", d.it().fast.stacks, d.it().check.hits);
    // one more of the lower plate on top of both
    let id = d.app().works[0].id;
    d.s.f.app.asm_edit(|q| { let g = q.mech.components()[0].id; let c = q.insert("Again", Comp { of: Of::Part(id), ..Comp::default() }, Place { at: Vec3::new(100.0, 0.0, 0.0), ..Place::HOME }); let e = q.insert("Once more", Comp { of: Of::Part(id), ..Comp::default() }, Place { at: Vec3::new(100.0, 0.0, 20.0), ..Place::HOME }); for (c, z) in [(c, 0.0), (e, 20.0)] { q.mech.tie(Kind::Rigid.between(Connector::new(g, Vec3::new(100.0, 0.0, z), Vec3::Z, Vec3::X), Connector::new(c, Vec3::ZERO, Vec3::Z, Vec3::X)).flip(false).start(0.0)).map_err(|e| e.why)?; } Ok(()) }).unwrap();
    d.s.f.app.last.fasten.ask = Default::default();
    d.go("wait 2500; key Shift F; wait 1500");
    let was = d.screws().len();
    d.spot_at(110.0, 5.0, 40.0);
    let l = d.screws();
    assert!(l.len() == was + 2 && l.iter().any(|n| n.starts_with("Hex nut")), "{l:?} {}", d.told());
    assert!(d.it().check.hits.is_empty(), "{:?}", d.it().check.hits);
}

/// Two hundred holes are found and filled without anybody having to wait.
#[test]
fn many_holes_at_once() {
    let at: Vec<(f64, f64)> = (0..200).map(|i| (f64::from(i % 20) * 2.9 - 27.5, f64::from(i / 20) * 3.8 - 17.0)).collect();
    let mut d = Desk::pile("fasten-many", &[(8.0, vec![hole(Fit::Thread, "M1.6", Head::None, &at)]), (3.0, vec![hole(Fit::Clear, "M1.6", Head::None, &at)])]);
    let from = std::time::Instant::now();
    d.go("key F; wait 1500");
    let a = d.app().asm().unwrap();
    assert_eq!(a.fast.empty.len(), 200);
    let known = d.app().known();
    let look = crate::asm::fasten::Look { a: { let mut q = Asm::new(a.doc.clone()); q.pieces.clone_from(&a.pieces); q }, known, norms: Default::default(), style: Default::default(), own: vec![] };
    // the best of three, for other tests run at the same time
    let one = (0..3).map(|_| { let t = std::time::Instant::now(); assert_eq!(look.run().empty.len(), 200); t.elapsed() }).min().unwrap();
    let found = from.elapsed();
    let from = std::time::Instant::now();
    d.go("click Fill 200 holes; wait 3000");
    println!("one look {one:?}, found {found:?}, filled {:?}", from.elapsed());
    assert_eq!(d.screws().len(), 200, "{}", d.told());
    assert!(one.as_secs_f64() < 2.0);
}

#[test]
fn it_drills_where_there_is_no_hole() {
    let mut d = Desk::pile("fasten-drill", &[(20.0, vec![]), (6.0, vec![])]);
    d.go("key F; wait 500; click 4; wait 100");
    d.spot_at(20.0, 12.0, 26.0);
    let l = d.screws();
    assert_eq!(l, ["Cap screw M6 × 16"; 4], "{}", d.told());
    let holes = |d: &Desk, i: usize| -> Vec<Hole> { d.app().works[i].part.steps.iter().filter_map(|s| if let Does::Hole(h) = &s.does { Some(h.clone()) } else { None }).collect() };
    let (low, high) = (holes(&d, 0), holes(&d, 1));
    assert!(low.len() == 1 && low[0].spots.len() == 4 && low[0].fit == Fit::Thread && low[0].h.is_some(), "{low:?}");
    assert!(high.len() == 1 && high[0].spots.len() == 4 && high[0].fit == Fit::Clear && high[0].h.is_none(), "{high:?}");
    assert!(d.it().check.hits.is_empty(), "{:?}", d.it().check.hits);
    // one step back takes the screws and the holes
    d.go("key Ctrl Z; wait 2500");
    assert!(d.screws().is_empty() && holes(&d, 0).is_empty() && holes(&d, 1).is_empty());
    d.go("key Ctrl Y; wait 2500");
    assert!(d.screws().len() == 4 && holes(&d, 0).len() == 1 && holes(&d, 1).len() == 1);
    d.go("key Ctrl Z; wait 2500; click 1; click Nut; click Sink the heads; wait 200");
    d.spot_at(-15.0, 8.0, 26.0);
    let l = d.screws();
    assert!(l.len() == 2 && l[1].starts_with("Hex nut"), "{l:?} {}", d.told());
    assert_eq!(holes(&d, 1)[0].head, Head::Sunk);
    // beside the plates, and too near to an edge
    let n = d.screws().len();
    d.go("click Sink the heads; wait 4000");
    let p = d.on(29.5, 0.0, 26.0);
    d.go(&format!("click {} {}; wait 500", p.x, p.y));
    assert_eq!(d.screws().len(), n);
    assert!(d.told().contains("Too near to an edge"), "{}", d.told());
}
