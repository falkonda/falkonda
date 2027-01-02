//! A solid that becomes a sheet, forms pressed into one and a sheet between two lines, each made with the hands.
use crate::metal::report;
use crate::tools::Slot;
use crate::walk::Desk;
use app_doc::metal::{Convert, Gives, Press, Stamp};
use app_doc::app_sketch::{Point2, Sketch};
use app_doc::steps::{Does, Drawing, On, Plane, Sketch as Drawn};

impl Desk {
    /// A picture of the window, if somebody asks for them: `SHOTS=folder cargo test …`.
    pub fn frame_it(&mut self, name: &str) -> &mut Self { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("wait 400; shot {to}/{name}.png")); } self }
    #[track_caller]
    fn fine(&self) { let w = self.app().work().unwrap(); assert_eq!(w.failed(), 0, "{} {:?}", self.told(), w.built.as_ref().unwrap().steps.iter().map(|s| &s.is).collect::<Vec<_>>()); }
    fn convert(&self) -> &Convert { let Some(Does::Convert(q)) = self.app().tool_step().map(|s| &s.does) else { panic!("no solid becomes a sheet: {}", self.told()) }; q }
    fn stamp(&self) -> &Stamp { let Some(Does::Stamp(q)) = self.app().tool_step().map(|s| &s.does) else { panic!("no form is pressed: {}", self.told()) }; q }
}

/// The block opens as a tray at once; clicks turn bends into torn edges and back; the face that stays can be another one.
#[test]
fn a_block_becomes_a_sheet() {
    let mut d = Desk::block("tosheet", 100.0, 60.0, 30.0);
    d.tool("tosheet").go("wait 300").frame_it("tosheet-1");
    d.fine();
    assert_eq!(d.convert().bends.len(), 4);
    assert!(d.says("Around it") && d.says("Mitred") && d.says("4 bends"));
    let four = d.volume();
    // the lower edge at the front: bent before, torn now, and the front with it
    d.hit(0.0, -30.0, 0.0).go("wait 300").frame_it("tosheet-2");
    assert_eq!(d.convert().bends.len(), 3);
    d.fine();
    assert!(d.volume() < four - 80.0 * 20.0 * 1.5, "{} {four}", d.volume());
    // the front hangs on the side at its right instead
    d.hit(50.0, -30.0, 15.0).go("wait 300").frame_it("tosheet-3");
    assert_eq!(d.convert().bends.len(), 4);
    d.fine();
    assert!((d.volume() - four).abs() < 0.05 * four, "{} {four}", d.volume());
    d.go("click All around the face; wait 300");
    assert!((d.volume() - four).abs() < 1e-3);
    // the top stays: the box stands on its opening
    d.s.f.app.set_slot(Slot::Fixed); d.go("wait 100").hit(0.0, 0.0, 2.0).go("wait 300").frame_it("tosheet-4");
    d.go("key Enter; wait 300");
    d.fine();
    let t = match &d.app().work().unwrap().part.steps.last().unwrap().does { Does::Convert(q) => d.app().work().unwrap().vals.num(&q.rule.t).unwrap(), _ => panic!() };
    d.go("click Flat pattern; wait 1500").frame_it("tosheet-5");
    let text = report(d.app()).unwrap();
    assert_eq!(text.matches("90°").count(), 4, "{t} {text}");
}

/// A round edge of the block is a bend already, and a click chooses that one.
#[test]
fn a_hole_and_a_face_that_is_clicked() {
    let mut d = Desk::block("tosheet-pick", 100.0, 60.0, 30.0);
    d.go("key H; click M4").hit(0.0, 0.0, 30.0).go("key Enter; wait 300");
    // the face that is picked first is the one that stays
    d.hit(30.0, 0.0, 30.0).tool("tosheet").go("wait 300");
    let f = d.convert().face.unwrap();
    assert!((f.near[2] - 30.0).abs() < 1e-6, "{f:?}");
    d.go("key Enter; wait 300");
    d.fine();
    d.go("click Flat pattern; wait 1500");
    let Some(Ok(b)) = &d.app().laid().unwrap().blank else { panic!("it is not flat") };
    assert_eq!((b.rings.len(), b.bends.len()), (2, 4));
}

/// Every form from its button, set with clicks, and each leaves the sheet whole.
#[test]
fn forms_are_pressed_with_clicks() {
    let mut d = Desk::empty("stamp");
    d.a_sheet().tool("stamp").go("wait 100").frame_it("stamp-0");
    d.hit(-20.0, 0.0, 2.0).go("wait 300").frame_it("stamp-1");
    assert_eq!(d.stamp().press, Press::Louver);
    d.fine();
    for p in [Press::Bridge, Press::Emboss, Press::Bead, Press::Dimple, Press::Collar, Press::Louver] {
        d.go(&format!("click {}; wait 300", p.name())).frame_it(&format!("stamp-{}", p.name()));
        assert_eq!(d.stamp().press, p);
        assert!(d.app().work().unwrap().failed() == 0, "{}: {:?}", p.name(), d.app().work().unwrap().built.as_ref().unwrap().steps.iter().map(|s| &s.is).collect::<Vec<_>>());
    }
    d.go("click Extruded hole; wait 300").hit(25.0, 15.0, 2.0).go("wait 300");
    assert_eq!(d.stamp().spots.len(), 2);
    d.s.f.app.alter_tool(|d| if let Does::Stamp(q) = d { q.spots.pop(); });
    d.go("wait 300");
    assert_eq!(d.stamp().spots.len(), 1, "the last one goes again");
    d.go("key Enter; wait 300");
    d.fine();
    // the next one begins like the last
    d.frame_it("stamp-again");
    d.tool("stamp").hit(25.0, 15.0, 2.0).go("wait 300").frame_it("stamp-again-2");
    assert_eq!(d.stamp().press, Press::Collar);
    d.go("key Enter; wait 300; click Flat pattern; wait 1500").frame_it("stamp-flat");
    d.fine();
}

/// A form that does not fit on a narrow side goes to the face that is clicked next, and leaves no broken step behind.
#[test]
fn a_form_that_does_not_fit_goes_elsewhere() {
    let mut d = Desk::empty("stamp-else");
    d.a_sheet().tool("flange").hit(0.0, -30.0, 2.0).go("type 8; key Enter; wait 300");
    d.fine();
    let n = d.steps().len();
    d.tool("stamp").hit(0.0, -30.0, 5.0).go("wait 300");
    assert!(d.stamp().spots.len() == 1 && d.app().work().unwrap().failed() == 1, "{}", d.told());
    d.hit(0.0, 5.0, 2.0).go("wait 300");
    d.fine();
    assert!(d.stamp().spots.len() == 1 && d.steps().len() == n + 1, "{:?}", d.steps());
}

/// Points of a sketch each get a form, and a point that is clicked is left out.
#[test]
fn forms_stand_at_the_points_of_a_sketch() {
    let mut d = Desk::empty("stamp-dots");
    d.a_sheet();
    let n = d.volume();
    d.dotted(&[(-30.0, 0.0), (0.0, 0.0), (30.0, 0.0)]);
    d.tool("stamp").go("click Dimple; wait 300; click Points of a sketch; wait 300").frame_it("stamp-dots");
    d.fine();
    assert_eq!(d.app().work().unwrap().taken(&crate::forming::places(&d.app().tool_step().unwrap().does).unwrap()).len(), 3, "{}", d.told());
    let three = n - d.volume();
    d.hit(30.0, 0.0, 2.0).go("wait 300");
    d.fine();
    assert!(((n - d.volume()) / three - 2.0 / 3.0).abs() < 0.02, "{} {three}", n - d.volume());
}

/// A sheet from one open line to another one, chosen by themselves, changed by clicks.
#[test]
fn a_sheet_goes_between_two_lines() {
    let mut d = Desk::empty("loftedbend");
    let q = Point2::new;
    let (mut a, mut c) = (Sketch::new(), Sketch::new());
    a.line(q(-40.0, 0.0), q(-40.0, 30.0)).unwrap();
    a.arc(q(-30.0, 30.0), q(-30.0, 40.0), q(-40.0, 30.0)).unwrap();
    a.line(q(-30.0, 40.0), q(30.0, 40.0)).unwrap();
    a.arc(q(30.0, 30.0), q(40.0, 30.0), q(30.0, 40.0)).unwrap();
    a.line(q(40.0, 30.0), q(40.0, 0.0)).unwrap();
    c.arc(q(0.0, 0.0), q(25.0, 0.0), q(-25.0, 0.0)).unwrap();
    d.s.f.app.edit(|p| {
        p.add(Does::Sketch(Drawn { on: On::Top, draw: Drawing(a), ..Default::default() }));
        let k = p.add(Does::Plane(Plane { from: On::Top, d: 60.0.into(), ..Default::default() }));
        p.add(Does::Sketch(Drawn { on: On::Plane(k), draw: Drawing(c), ..Default::default() }));
        Ok(())
    }).unwrap();
    d.go("wait 300; key Shift F; wait 300").tool("loftedbend").go("wait 300").frame_it("loftedbend");
    assert!(d.says("Begins at") && d.says("Ends at"));
    let Some(Does::Morph(m)) = d.app().tool_step().map(|s| s.does.clone()) else { panic!("{}", d.told()) };
    assert_eq!((m.from, m.to), (1, 3));
    d.fine();
    // the first one is clicked as the end: they change places
    d.go("wait 100"); d.s.f.app.set_slot(Slot::By); d.go("wait 100").hit(0.0, 40.0, 0.0).go("wait 300");
    let Some(Does::Morph(m)) = d.app().tool_step().map(|s| s.does.clone()) else { panic!() };
    assert_eq!((m.from, m.to), (3, 1), "{}", d.told());
    d.go("key Enter; wait 300");
    d.fine();
    d.go("click Flat pattern; wait 1500").frame_it("loftedbend-flat");
    assert!(report(d.app()).unwrap().matches("Up").count() >= 8, "{}", report(d.app()).unwrap());
}

/// The order of the bends: shown in the press, changed by hand and proposed again, with the tool that is in the way told.
#[test]
fn the_bends_get_an_order() {
    let mut d = Desk::empty("order");
    d.a_tray().go("click Flat pattern; wait 1500").frame_it("order-1");
    let n = |d: &Desk| d.app().laid().and_then(|p| p.plan().cloned()).expect("no order was found");
    let first = n(&d);
    assert_eq!(first.strokes.len(), 4);
    assert!(first.fits() && d.says("Bent in 4 strokes"));
    d.go("click In the press; wait 1500").frame_it("order-0");
    assert!(d.says("Order of the bends") && d.says("In this order nothing is in the way"));
    d.s.f.app.flat_stroke(Some(3));
    d.go("wait 2500").frame_it("order-2");
    assert!(d.says("Leave the press") && d.says("Straight punch") && d.says("4 of 4"));
    let tall = |d: &Desk| { let w = d.app().work().unwrap(); w.scene.items[w.laid.unwrap().item].mesh.bounds };
    // both sides of the bend stand at the same angle, and the tip of the tool touches the sheet
    let b = tall(&d);
    assert!(b.min.z > -3.5 && b.max.z > 10.0, "{b:?}");
    d.go("key Up; wait 2500");
    assert_eq!(d.app().laid().unwrap().stroke, Some(2));
    d.go("click Earlier; wait 2500");
    d.frame_it("order-3");
    let p = n(&d);
    assert_eq!(p.order(), [first.order()[0], first.order()[2], first.order()[1], first.order()[3]]);
    assert!(d.says("Propose one") && d.app().laid().unwrap().stroke == Some(1));
    d.go("click Propose one; wait 1500");
    assert_eq!(n(&d).order(), first.order());
    // another tool, chosen by hand
    d.s.f.app.flat_punch("goose");
    d.go("wait 1500");
    assert!(n(&d).strokes.iter().all(|s| s.punch == 1));
    d.s.f.app.flat_punch("");
    d.go("key Esc; wait 1500");
    assert!(d.app().laid().is_some_and(|p| p.stroke.is_none()));
    let text = report(d.app()).unwrap();
    assert!(text.contains("Stroke 1: bend") && text.contains("straight punch"), "{text}");
    let at = d.home.join("order.csv");
    d.go(&format!("flat {}", at.display()));
    let csv = std::fs::read_to_string(&at).unwrap();
    assert!(csv.lines().next().unwrap().ends_with("Stroke,Upper tool,Opening of the lower tool,Stop,In the way") && csv.contains("Straight punch"), "{csv}");
}

/// A table of the workshop: begun from this sheet, written over, saved, loaded into another part, and it says how long the sheet is.
#[test]
fn a_bend_table_says_how_long_the_sheet_is() {
    let mut d = Desk::empty("chart");
    d.a_tray().go("click Flat pattern; wait 1500");
    let wide = |d: &Desk| { let Some(Ok(b)) = &d.app().laid().unwrap().blank else { panic!() }; b.size.x };
    let was = wide(&d);
    d.frame_it("chart-0");
    d.s.f.app.flat_chart_new();
    d.go("wait 1500").frame_it("chart-1");
    assert!((wide(&d) - was).abs() < 0.005, "a fresh table changes nothing: {} {was}", wide(&d));
    let c = d.app().flat_chart().unwrap().clone();
    assert_eq!((c.rows.len(), c.t, c.gives.clone()), (1, 2.0, Gives::Deduction));
    // a deduction of 3.5 for R2 and 90°
    d.s.f.app.flat_chart_set(|c| { c.rows[0].v = 3.5; c.name = "Shop".into(); });
    d.go("wait 1500");
    assert!((wide(&d) - (100.0 + 2.0 * 20.0 - 2.0 * 3.5)).abs() < 1e-6, "{}", wide(&d));
    d.s.f.app.flat_chart_gives(Gives::Allowance);
    d.go("wait 1500");
    assert!((wide(&d) - 133.0).abs() < 1e-3, "{}", wide(&d));
    assert!((d.app().flat_chart().unwrap().rows[0].v - 4.5).abs() < 1e-9);
    d.s.f.app.flat_chart_row();
    assert_eq!(d.app().flat_chart().unwrap().rows.len(), 2);
    d.s.f.app.flat_chart_set(|c| { c.rows.pop(); });
    d.frame_it("chart");
    // the K factor of a test strip becomes a row
    d.s.f.app.flat_try();
    d.s.f.app.flat_number("flat strip", 100.0 - 3.4);
    d.s.f.app.flat_take_k();
    d.go("wait 1500");
    assert!((wide(&d) - (140.0 - 2.0 * 3.4)).abs() < 2e-3, "{}", wide(&d));
    // another part of the same sheet is offered the table, and a file from elsewhere is read
    d.s.f.app.flat_chart_drop();
    d.go("wait 1500");
    assert!((wide(&d) - was).abs() < 1e-6);
    assert!(d.app().flat_shop().iter().any(|c| c.name == "Shop"));
    let at = d.home.join("maker.csv");
    std::fs::write(&at, "Thickness;2\nAngle;Radius;Deduction\n90;2;3,7\n").unwrap();
    d.s.f.app.flat_chart_read(&at);
    d.go("wait 1500");
    assert!((wide(&d) - (140.0 - 7.4)).abs() < 1e-6, "{} {}", wide(&d), d.told());
    let _ = std::fs::write(&at, "nothing of use");
    d.s.f.app.flat_chart_read(&at);
    assert!(d.told().contains("no table"), "{}", d.told());
}

/// The forms stand in the file for the laser on layers of their own, and the drawing and the nesting know them.
#[test]
fn forms_go_into_every_file() {
    let mut d = Desk::empty("formed");
    d.a_sheet().tool("stamp").go("click Louver; wait 100").hit(-10.0, 0.0, 2.0).go("key Enter; wait 300").tool("stamp").go("click Dimple; wait 300").hit(32.0, 10.0, 2.0).go("key Enter; wait 300").tool("flange").go("click All sides; type 20; key Enter; wait 300");
    d.fine();
    d.go("click Flat pattern; wait 1500").frame_it("formed-flat");
    let text = report(d.app()).unwrap();
    assert!(text.contains("Louver up") || text.contains("Louver down"), "{text}");
    let at = d.home.join("formed.dxf");
    d.go(&format!("flat {}", at.display()));
    let dxf = std::fs::read_to_string(&at).unwrap();
    for l in ["OUTSIDE", "HOLES", "BEND_UP", "LOUVER_UP", "DIMPLE_DOWN"] { assert!(dxf.contains(l), "{l}"); }
    d.go("key Space; wait 1500").frame_it("formed-bent");
    d.go("key Esc; key Esc; wait 300");
    let w = d.app().work().unwrap();
    let s = &w.shown[0];
    let b = crate::blank::blank(&s.solid, 1, w.metal_of(s.solid.id).as_ref()).unwrap();
    assert_eq!(b.forms.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Louver", "Dimple"]);
    let c = app_engine::cutout::cutout(&s.solid.body, w.metal_of(s.solid.id).as_ref()).unwrap();
    assert_eq!((c.forms.len(), c.holes.len()), (2, 1));
}
