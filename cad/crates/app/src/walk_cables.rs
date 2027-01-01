//! Cables, hoses and pipes, put in and pulled the way somebody at the desk would. The product is a case with a board at its floor, a lid that
//! opens at its back, and a second board under that lid.
use crate::asm::Asm;
use crate::walk::Desk;
use app_cable::plan::Run;
use app_doc::app_joint::{CompId, Connector, JointId, Kind, Place, Vec3 as V3};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::steps::{Does, Simple};
use app_doc::{Part, circuit::PLATE};
use kern_math::Vec3;

/// A part out of boxes that stand on the ground: middle x and y, then width, depth and height.
fn boxes(name: &str, l: &[[f64; 5]]) -> Part {
    let mut p = Part::new(name);
    p.material = "petg".into();
    for b in l { p.add(Does::Simple(Simple { x: b[0].into(), y: b[1].into(), w: b[2].into(), l: b[3].into(), h: b[4].into(), ..Simple::default() })); }
    p
}
/// A board of 60 x 40 with plugs at these places, from the middle of the board. Each has three pins.
fn board(plugs: &[(&str, [f64; 2])], foot: &str) -> String {
    let one = |(i, (name, at)): (usize, &(&str, [f64; 2]))| format!(r#"	(footprint "{foot}" (layer "F.Cu") (uuid "00000000-0000-4000-8000-00000000002{i}") (at {} {})
		(property "Reference" "{name}" (at 0 0) (layer "F.Fab"))
		(fp_rect (start -4 -2.5) (end 4 2.5) (stroke (width 0.1) (type default)) (fill no) (layer "F.Fab"))
		(pad "1" thru_hole circle (at -2 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu") (net 1 "GND")) (pad "2" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu") (net 2 "+5V")) (pad "3" thru_hole circle (at 2 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu") (net 3 "LED")))
"#, 130.0 + at[0], 120.0 - at[1]);
    format!(r#"(kicad_pcb (version 20241229) (generator "by hand") (general (thickness 1.6)) (paper "A4")
	(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (31 "F.CrtYd" user "F.Courtyard") (35 "F.Fab" user)) (net 0 "") (net 1 "GND") (net 2 "+5V") (net 3 "LED")
	(gr_rect (start 100 100) (end 160 140) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts") (uuid "00000000-0000-4000-8000-000000000001"))
{})"#, plugs.iter().enumerate().map(one).collect::<String>())
}
const JST: &str = "Connector_JST:JST_PH_B3B-PH-K_1x03_P2.00mm_Vertical";
/// 120 wide, 80 deep and 40 high inside of walls of 2 mm. The lid turns about an edge at the back, from 0 to 110°.
pub fn case(dir: &std::path::Path) -> Project {
    std::fs::create_dir_all(dir).unwrap();
    let mut p = Project::new("Case");
    let mut put = |q: Part| p.add(What::Part(q));
    let shell = put(boxes("Case", &[[0.0, 0.0, 120.0, 80.0, 2.0], [-59.0, 0.0, 2.0, 80.0, 40.0], [59.0, 0.0, 2.0, 80.0, 40.0], [0.0, -39.0, 120.0, 2.0, 40.0], [0.0, 39.0, 120.0, 2.0, 40.0]]));
    let lid = put(boxes("Lid", &[[0.0, 0.0, 120.0, 80.0, 2.0]]));
    let mut one = |name: &str, plugs: &[(&str, [f64; 2])]| { let f = dir.join(format!("{name}.kicad_pcb")); std::fs::write(&f, board(plugs, JST)).unwrap(); let r = app_board::read(&f, None).unwrap(); let mut b = Part::new(name); b.material = PLATE.into(); b.add(Does::Circuit(r.circuit())); put(b) };
    let (main, panel) = (one("Main board", &[("J1", [10.0, -5.0]), ("J3", [-20.0, 12.0])]), one("Panel board", &[("J2", [-10.0, 4.0])]));
    let mut a = Assembly::new("Product");
    let comp = |of| Comp { of: Of::Part(of), ..Comp::default() };
    let shell = a.insert("Case", comp(shell), Place::HOME);
    let main = a.insert("Main board", comp(main), Place::shift(0.0, 0.0, 7.0));
    let lid = a.insert("Lid", comp(lid), Place::shift(0.0, 0.0, 40.0));
    // hangs under the lid with its plug downwards
    let panel = a.insert("Panel board", comp(panel), Place { turn: [0.0, 1.0, 0.0, 0.0], at: Vec3::new(0.0, 0.0, 34.0) });
    a.mech.set_ground(shell, true).unwrap();
    a.mech.tie(Kind::Rigid.between(Connector::along(shell, V3::new(0.0, 0.0, 7.0), V3::Z), Connector::along(main, V3::ZERO, V3::Z)).name("Main board sits")).unwrap();
    a.mech.tie(Kind::Rigid.between(Connector::along(lid, V3::new(0.0, 0.0, -6.0), V3::Z), Connector::along(panel, V3::ZERO, -V3::Z)).name("Panel board sits")).unwrap();
    a.mech.tie(Kind::Turning.between(Connector::along(shell, V3::new(0.0, 40.0, 41.0), -V3::X), Connector::along(lid, V3::new(0.0, 40.0, 1.0), -V3::X)).name("Hinge").limits(0.0, 110.0)).unwrap();
    assert!(a.mech.solve().ok);
    p.add(What::Assembly(a));
    p
}
impl Desk {
    fn q(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn cased(name: &str) -> Self { let mut d = Self::new(name); d.bring_case(); d }
    pub fn bring_case(&mut self) {
        let d = self;
        // each one is new: what is open already would not be opened again
        let f = (0..).map(|n| d.home.join(format!("case{n}.cad"))).find(|f| !f.exists()).unwrap();
        case(&d.home.clone()).save_to(&f).unwrap();
        d.go(&format!("open {}; wait 1500", f.display()));
        if d.app().asm().is_none() { let id = d.app().works.iter().find(|w| w.asm.is_some()).unwrap().id; d.s.f.app.go(Some(id)); d.go("wait 1500"); }
        assert_eq!(d.q().doc.mech.components().len(), 4);
    }
    fn hinge(&self) -> JointId { self.q().doc.mech.joints().iter().find(|j| j.name == "Hinge").unwrap().id }
    fn lid(&mut self, deg: f64) -> &mut Self { let h = self.hinge(); self.s.f.app.asm_edit(|d| d.mech.go(h.val(0), deg).map(|_| ()).map_err(|e| e.why)); self.go("wait 600") }
    fn comp_no(&self, name: &str) -> CompId { self.q().doc.mech.components().iter().find(|c| c.name == name).unwrap().id }
    fn px_at(&self, name: &str, p: [f64; 3]) -> String { let q = self.q().doc.mech.world(self.comp_no(name)).transform().point(Vec3::new(p[0], p[1], p[2])); let s = self.on(q.x, q.y, q.z); format!("{} {}", s.x, s.y) }
    fn run(&self, k: u32) -> &Run { self.q().cables.runs.get(&k).unwrap_or_else(|| panic!("cable {k} was not laid: {}", self.told())) }
    pub fn press_id(&mut self, id: &'static str) -> &mut Self { let m = self.s.f.ui.rect(app_ui::el::key(id)).unwrap_or_else(|| panic!("nothing is called {id}")).mid(); self.go(&format!("click {} {}; wait 600", m.x, m.y)) }
    fn snap_cable(&mut self, name: &str) { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("shot {to}/cable-{name}.png")); } }
    /// From plug to plug, with the lid open so that one sees both.
    pub fn cabled(name: &str) -> Self { let mut d = Self::cased(name); d.bring_cable(); d }
    /// Looks from high enough to see into the case.
    fn above(&mut self) -> &mut Self { self.s.f.app.work_mut().unwrap().scene.cam.pitch = 48f64.to_radians(); self }
    pub fn bring_cable(&mut self) {
        let d = self;
        d.lid(100.0).go("wait 1500; key Home; wait 1200");
        d.above().go("wait 300; key C");
        assert!(d.says("Where it begins"), "{}", d.told());
        let (p, q) = (d.px_at("Main board", [10.0, -5.0, 6.0]), d.px_at("Panel board", [-10.0, 4.0, 6.0]));
        d.go(&format!("move {p}; click {p}"));
        d.snap_cable("1-first");
        d.go(&format!("move {q}; click {q}; wait 500"));
        assert_eq!(d.q().doc.cables.len(), 1, "{}", d.told());
    }
}

#[test]
fn from_plug_to_plug_and_the_lid_opens() {
    let mut d = Desk::cabled("cable-lid");
    d.snap_cable("2-done");
    let k = d.q().cable().expect("the new cable is not picked");
    let c = d.q().doc.cables[&k].clone();
    println!("{:?}", c.stops);
    assert_eq!((c.stops[0].name.as_str(), c.stops[1].name.as_str()), ("J1", "J2"));
    let r = d.run(k).clone();
    println!("long {} least {} bend {} of {} gap {}", r.length, r.least, r.bend, r.allowed, r.gap);
    for w in &r.wrong { println!("{}", crate::asm::cables::say(d.q(), k, w).english()); }
    assert!(r.wrong.is_empty());
    assert!(d.says("Neither too short nor caught, in 23 positions of Hinge"), "{}", d.told());
    // at every angle, also between those it was tried at, the cable on the stage is as long as it says
    for deg in [0.0, 7.0, 33.3, 61.0, 84.0, 110.0] {
        d.lid(deg);
        let l = d.q().cables.line(k).expect("it does not show").to_vec();
        let sum: f64 = l.windows(2).map(|w| w[0].dist(w[1])).sum();
        println!("{deg}: {sum:.3}");
        assert!((sum / r.length - 1.0).abs() < 0.01, "{deg}°: {sum} instead of {}", r.length);
        // its ends are at the plugs
        for (s, p) in c.stops.iter().zip([l[0], *l.last().unwrap()]) { assert!(d.q().stop_at(s).dist(p) < 1e-6); }
        d.snap_cable(&format!("3-at-{deg}"));
    }
    // undone and done again
    d.go("key Ctrl Z; wait 300");
    for _ in 0..6 { d.go("key Ctrl Z; wait 200"); }
    assert!(d.q().doc.cables.is_empty());
}

/// Pulled over to the wall it is held there, a branch leaves it at that point, and everything goes with undo.
/// A component goes that the cable is not fastened to, and comes back: the cable stays with the two it joins.
#[test]
fn a_component_goes_and_comes_back() {
    let mut d = Desk::cabled("goes");
    let ends = |d: &Desk| { let q = d.q(); let l = d.run(1).line(&app_cable::travel::groups(&q.doc.mech)); let c = &q.doc.cables[&1].stops; [q.stop_at(&c[0]).dist(l[0]), q.stop_at(&c[1]).dist(l[l.len() - 1])] };
    assert!(ends(&d).iter().all(|e| *e < 1e-3), "{:?}", ends(&d));
    let n = d.q().doc.mech.components().len();
    let c = d.comp_no("Case");
    d.s.f.app.asm_mut().unwrap().sel = vec![crate::asm::On::Comp(c)];
    for (keys, left) in [("key Backspace", n - 1), ("key Ctrl Z", n), ("key Ctrl Shift Z", n - 1), ("key Ctrl Z", n)] {
        d.go(&format!("{keys}; wait 50; wait 3000"));
        assert_eq!(d.q().doc.mech.components().len(), left, "{keys}: {}", d.told());
        assert!(ends(&d).iter().all(|e| *e < 1e-3), "{keys}: {:?}", ends(&d));
    }
}

/// A component is left out of a variant that the cable is not fastened to: the cable stays where it is.
#[test]
fn a_component_is_left_out_and_comes_back() {
    let mut d = Desk::cabled("left-out");
    let ends = |d: &Desk| { let q = d.q(); let l = d.run(1).line(&app_cable::travel::groups(&q.doc.mech)); let c = &q.doc.cables[&1].stops; [q.stop_at(&c[0]).dist(l[0]), q.stop_at(&c[1]).dist(l[l.len() - 1])] };
    let c = d.comp_no("Case");
    for out in [true, false, true] {
        d.s.f.app.leave_out(c, out);
        d.go("wait 50; wait 3000");
        assert_eq!(d.q().doc.all_out().contains(&c), out, "{}", d.told());
        assert!(ends(&d).iter().all(|e| *e < 1e-3), "{out}: {:?}", ends(&d));
    }
}

#[test]
fn pulled_held_and_branched() {
    let mut d = Desk::cabled("cable-pull");
    let k = d.q().cable().unwrap();
    let before = d.run(k).length;
    d.lid(100.0).go("wait 800");
    // by its middle to the floor of the case, beside the board
    let (_, m) = d.app().work().unwrap().middles()[0];
    let (p, q) = (d.on(m.x, m.y, m.z), d.on(-45.0, 20.0, 2.0));
    d.go(&format!("drag {} {} {} {}; wait 1500", p.x, p.y, q.x - p.x, q.y - p.y));
    d.snap_cable("4-pulled");
    let c = &d.q().doc.cables[&k];
    assert_eq!(c.stops.len(), 3, "{}", d.told());
    let s = c.stops[1].clone();
    println!("{s:?} {} -> {}", before, d.run(k).length);
    assert_eq!(d.q().name(CompId::new(s.on)), "Case");
    assert!(s.up.is_some() && (s.at[2] - 2.0 - s.high).abs() < 1e-6 && (s.at[0] + 45.0).abs() < 2.0 && (s.at[1] - 20.0).abs() < 2.0);
    assert!(d.run(k).length > before);
    for w in &d.run(k).wrong { println!("{}", crate::asm::cables::say(d.q(), k, w).english()); }
    assert!(d.run(k).wrong.is_empty());
    // another one branches off there and goes to the wall
    d.s.f.app.asm_mut().unwrap().cables.point = Some(s.id);
    d.s.f.app.dirty = true;
    d.go("wait 200; click Branch off here; wait 200");
    let w = d.px_at("Case", [0.0, 38.0, 25.0]);
    d.go(&format!("move {w}; click {w}; wait 800"));
    d.snap_cable("5-branch");
    assert_eq!(d.q().doc.cables.len(), 2, "{}", d.told());
    let b = d.q().cable().unwrap();
    assert_eq!(d.q().doc.cables[&b].stops[0].tie, Some((k, s.id)));
    for w in &d.run(b).wrong { println!("{}", crate::asm::cables::say(d.q(), b, w).english()); }
    assert!(d.run(b).wrong.is_empty());
    // the same branch when the point goes somewhere else
    let from = d.q().doc.cables[&b].stops[0].at;
    d.s.f.app.cable_edit(k, |c| c.stop_mut(s.id).unwrap().at[1] += 5.0);
    d.go("wait 800");
    assert_eq!(d.q().doc.cables[&b].stops[0].at, [from[0], from[1] + 5.0, from[2]]);
    // the point goes, the cable stays, and what branched off keeps its place
    d.s.f.app.cable_drop_point(k, s.id);
    d.go("wait 500");
    assert!(d.q().doc.cables[&k].stops.len() == 2 && d.q().doc.cables[&b].stops[0].tie.is_none());
    // what is only called by its kind is called by the new one
    d.s.f.app.cable_becomes(b, app_doc::cables::Sort::Hose);
    assert_eq!((d.q().doc.cables[&k].name.as_str(), d.q().doc.cables[&b].name.as_str()), ("Bundle", "Hose"));
}

/// A pipe with elbows from hole to hole, and a hose: what they are cut to, and as bodies for other programs.
#[test]
fn a_pipe_and_a_hose_and_what_comes_out_of_them() {
    let mut d = Desk::cased("cable-pipe");
    d.lid(100.0).above().go("wait 500; key C; wait 200; click Pipe");
    let (p, q) = (d.px_at("Case", [-45.0, 5.0, 2.0]), d.px_at("Case", [40.0, 38.0, 22.0]));
    d.go(&format!("move {p}; click {p}; move {q}; click {q}; wait 800"));
    let k = d.q().cable().expect("no pipe");
    d.snap_cable("6-pipe");
    for w in &d.run(k).wrong { println!("{}", crate::asm::cables::say(d.q(), k, w).english()); }
    assert!(d.run(k).wrong.is_empty());
    assert_eq!(d.q().doc.cables[&k].name, "Pipe");
    let b = d.run(k).bends().unwrap();
    println!("{b:?}");
    // the sum by hand: straight pieces and quarter turns
    let r = d.run(k).allowed;
    let sum: f64 = b.bends.iter().map(|q| q.straight + q.angle.to_radians() * r).sum::<f64>() + b.last;
    assert!((sum - d.run(k).length).abs() < 1e-6 && !b.bends.is_empty());
    d.s.f.app.cable_edit(k, |c| c.elbows = true);
    d.go("wait 500");
    d.snap_cable("7-elbows");
    let elbows = d.run(k).bends().unwrap().bends.len();
    assert!(elbows > 0 && elbows <= b.bends.len());
    // the body is as heavy as its length says
    let (l, _) = d.q().cable_bodies();
    assert_eq!(l.len(), 1 + elbows, "{:?}", l.iter().map(|l| &l.name).collect::<Vec<_>>());
    let c = &d.q().doc.cables[&k];
    let (ro, ri) = (d.run(k).d / 2.0, d.run(k).d / 2.0 - c.wall);
    let v = l[0].body.mass().unwrap().volume;
    assert!((v / (std::f64::consts::PI * (ro * ro - ri * ri) * d.run(k).length) - 1.0).abs() < 2e-3, "{v}");
    // laid flat, in the window and as files
    d.go("click Laid flat; wait 300");
    d.snap_cable("8-flat-pipe");
    assert!(d.q().cables.page.is_some());
    let sheets = d.app().cable_sheets(false);
    assert_eq!(sheets.len(), 1);
    assert!(sheets[0].svg().contains("svg") && app_paper::pdf(&[&sheets[0]]).starts_with(b"%PDF") && sheets[0].dxf().contains("LINE"));
    d.go("key Esc; wait 200");
    assert!(d.q().cables.page.is_none());
    let t = crate::asm::flat::csv(d.q());
    assert!(t.lines().count() == 2 && t.contains("Pipe ⌀6 × 1"), "{t}");
    // one that begins at the outer side of a wall and is to end inside finds no way: no length, no sheet, nothing in the table
    d.go("key Esc; wait 200; key C; wait 200");
    let (p, q) = (d.px_at("Case", [-45.0, -40.0, 20.0]), d.px_at("Case", [10.0, 38.0, 22.0]));
    d.go(&format!("move {p}; click {p}; move {q}; click {q}; wait 3500"));
    let k = d.q().cable().expect("no second one");
    d.snap_cable("8-no-way");
    println!("{:?}", d.run(k).wrong);
    assert!(!d.run(k).found() && d.run(k).wrong.len() == 1 && d.run(k).length > 0.0 && d.says("not known"));
    assert_eq!((d.app().cable_sheets(false).len(), crate::asm::flat::csv(d.q())), (1, t));
}
#[test]
fn it_is_kept_and_opened_again() {
    let mut d = Desk::cabled("cable-keep");
    let k = d.q().cable().unwrap();
    // nobody typed a wire: the boards say what goes over from J1 to J2
    let l: Vec<String> = d.q().doc.cables[&k].wires.iter().map(|w| format!("{} {} {}>{}", w.name, w.color, w.from, w.to)).collect();
    assert_eq!(l, ["GND BK J1 pin 1>J2 pin 1", "+5V RD J1 pin 2>J2 pin 2", "LED YE J1 pin 3>J2 pin 3"]);
    d.snap_cable("9-wires");
    let was = (d.q().doc.cables.clone(), d.run(k).length);
    assert_eq!(was.0[&k].wires.len(), 3);
    let t = d.app().project().write();
    let f = d.home.join("again.cad");
    std::fs::write(&f, t).unwrap();
    d.go("click Laid flat; wait 300");
    d.snap_cable("10-flat");
    // the command says the same length
    crate::asm::flat::command(&[f.display().to_string(), "--table".into(), d.home.join("t.csv").display().to_string(), "--flat".into(), d.home.join("t.pdf").display().to_string()]).unwrap();
    let t = std::fs::read_to_string(d.home.join("t.csv")).unwrap();
    println!("{t}");
    assert!(t.contains(&format!(",{:.1},", was.1)) && t.lines().count() == 4, "{t} {}", was.1);
    assert!(std::fs::read(d.home.join("t.pdf")).unwrap().starts_with(b"%PDF"));
    // it is in the STEP file with its name, and on the drawing of the whole
    let s = d.home.join("all.step");
    d.go(&format!("key Esc; click Export; wait 500; click Another CAD program or a machine shop; wait 200; write {}; wait 1500; key Esc", s.display()));
    assert!(std::fs::read_to_string(&s).unwrap().contains("Bundle"), "{}", d.told());
    let p = d.home.join("all.pdf");
    d.go(&format!("click Drawing; wait 1500; paper {}", p.display()));
    d.snap_cable("13-drawing");
    // three wires of 0.22 mm² weigh their copper and their plastic, not a body of metal. By hand, 1.4 mm thick and 100 mm long:
    // 3 · (0.22 · 8.96 + (1.539 - 0.22) · 1.4) / 10 = 1.145 g
    let g = crate::asm::flat::grams(&d.q().doc.cables[&k], d.run(k)).unwrap();
    assert!((g - 1.145).abs() < 0.015, "{g}");
    assert!(p.exists());
}
/// The board app knows a harness with three plugs: it comes with its wires and its branch, and only once.
#[test]
fn the_cables_of_the_board_app() {
    let mut d = Desk::cased("cable-looms");
    for b in ["Main board", "Panel board"] { std::fs::write(d.home.join(format!("{b}.kicad_pro")), "{}").unwrap(); }
    std::fs::write(d.home.join("lamp.ecad_product"), r#"{"ecad_product": 1, "name": "Lamp", "boards": [{"name": "Main", "project": "Main board.kicad_pro"}, {"name": "Panel", "project": "Panel board.kicad_pro"}],
        "links": [{"from": "Main.J1", "to": "Panel.J2", "cable": {"length_mm": 200}, "colours": {"2": "RD"}}, {"from": "Main.J1", "to": "Main.J3", "cable": {"length_mm": 120}}],
        "bundles": [{"name": "Loom", "ways": [{"from": "Main.J1", "to": "A", "length_mm": 60}, {"from": "A", "to": "Panel.J2", "length_mm": 140}, {"from": "A", "to": "Main.J3", "length_mm": 60}]}]}"#).unwrap();
    let f = d.home.join("lamp.ecad_product");
    assert_eq!(app_board::harness::read(&f).unwrap().limbs.iter().map(|l| (l.name.as_str(), l.wires.len(), l.branches.len())).collect::<Vec<_>>(), [("Loom", 6, 1), ("Loom to J3", 3, 0)]);
    // it was not there when the assembly was opened
    d.s.f.app.asm_mut().unwrap().cables.looms = Default::default();
    d.lid(100.0).go("turn 700 500 0 260; key Esc; wait 800");
    assert!(d.says("Cables from the board app"), "{}", d.told());
    d.go("click Cables from the board app; wait 1500");
    println!("{}", d.told());
    d.snap_cable("11-loom");
    let all = &d.q().doc.cables;
    assert_eq!(all.len(), 2, "{all:#?}");
    let (main, side) = (&all[&1], &all[&2]);
    assert_eq!((main.name.as_str(), main.wires.len(), main.stops.len(), side.stops[0].tie), ("Loom", main.wires.len(), 3, Some((1, main.stops[1].id))));
    assert!(main.wires.iter().any(|w| w.color == "RD") && !side.wires.is_empty(), "{main:?}");
    for k in [1, 2] { for w in &d.run(k).wrong { println!("{k}: {}", crate::asm::cables::say(d.q(), k, w).english()); } assert!(d.run(k).wrong.is_empty()); }
    // once more changes nothing
    let was = all.clone();
    d.s.f.app.bring_looms();
    d.go("wait 800");
    assert_eq!(d.q().doc.cables, was, "{}", d.told());
    d.go("click Laid flat; wait 300");
    d.snap_cable("12-loom-flat");
}
/// In a video the cable goes along with the lid: its pieces hang together, and its ends stay in their plugs.
#[test]
fn it_bends_along_in_a_video() {
    let mut d = Desk::cabled("cable-video");
    let k = d.q().cable().unwrap();
    let long = d.run(k).length;
    d.lid(0.0).go("key Esc; key Esc; wait 500");
    d.s.f.app.pic_most = 1;
    d.s.f.app.pic_rough = true;
    d.go("click Picture; wait 500");
    let still = d.app().page().unwrap().things.len();
    d.go("click Video; wait 500");
    let at = d.app().reel_scenes().iter().position(|s| !s.drives.is_empty()).expect("nothing moves in it");
    let p = d.app().page().unwrap();
    let mine: Vec<usize> = p.things.iter().enumerate().filter(|(_, t)| t.name.is_some_and(|n| n.step == app_picture::motion::LINK + k)).map(|t| t.0).collect();
    assert!(mine.len() > 60 && p.things.len() > still && mine.len() % 3 == 0, "{} of {}", mine.len(), p.things.len());
    // three wires, one after the other
    let one = mine.len() / 3;
    let t = std::time::Instant::now();
    d.app().reel_scenes();
    println!("scenes {:?}", t.elapsed());
    let plan = p.reel.plan.as_ref().unwrap();
    let lid = p.things.iter().position(|t| t.name.is_some_and(|n| n.step == d.comp_no("Panel board").number())).unwrap();
    let mut spread = 0.0f64;
    let first = plan.at(plan.begins(at));
    for i in 0..=20 {
        let f = plan.at(plan.begins(at) + f64::from(i) / 20.0 * plan.scenes()[at].long());
        let mid = |i: usize| f.places[mine[i]].0.point(Vec3::ZERO);
        for w in 0..3 { for j in 1..one { let gap = mid(w * one + j).dist(mid(w * one + j - 1)); assert!((gap / (long / one as f64) - 1.0).abs() < 0.12, "{i}: {gap} between pieces of {}", long / one as f64); } }
        // the end goes where the plug goes
        let go = first.places[lid].0.inverse().then(&f.places[lid].0);
        let plug = |f: &app_picture::reel::Frame| f.places[mine[one - 1]].0.point(Vec3::ZERO);
        assert!(plug(&f).dist(go.point(plug(&first))) < 0.6, "{i}: {}", plug(&f).dist(go.point(plug(&first))));
        spread = spread.max(plug(&f).dist(plug(&first)));
    }
    assert!(spread > 60.0, "the lid went only {spread}");
    let mid = plan.begins(at) + 0.3 * plan.scenes()[at].long();
    d.s.f.app.reel_to(mid);
    d.go("wait 500");
    d.snap_cable("14-video");
}

#[test]
fn a_cable_stays_on_its_parts_when_an_earlier_one_goes() {
    let mut d = Desk::new("cables-earlier");
    d.bring_case();
    d.bring_cable();
    let k = d.q().cable().unwrap();
    let ends = |d: &Desk| { let c = &d.q().doc.cables[&k]; (d.q().stop_at(&c.stops[0]), d.q().stop_at(c.stops.last().unwrap())) };
    let case = d.comp_no("Case");
    d.s.f.app.asm_pick(Some(crate::asm::On::Comp(case)), false);
    d.go("key Del; wait 1500");
    assert!(d.q().doc.mech.component(case).is_none() && d.q().doc.cables.len() == 1, "{}", d.told());
    let (l, (a, b)) = (d.q().cables.line(k).expect("it does not show").to_vec(), ends(&d));
    assert!(l[0].dist(a) < 0.01 && l[l.len() - 1].dist(b) < 0.01, "{:?} {:?}, {a:?} {b:?}", l[0], l[l.len() - 1]);
    d.go("key Ctrl Z; wait 1500");
    let (l, (a, b)) = (d.q().cables.line(k).expect("it does not show").to_vec(), ends(&d));
    assert!(l[0].dist(a) < 0.01 && l[l.len() - 1].dist(b) < 0.01, "after undo");
}
