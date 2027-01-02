//! Every card of every tool, in the states that change what stands on it. Nothing may be cut off, in any window. With CARDS set to a folder it
//! also keeps a picture of each (SIZE, LOOK = light, dark, clear or clear-dark), to look at them beside the design.
use app_doc::steps::*;
use crate::walk::Desk;
use crate::walk_bring::{bring_drawing, bring_picture, bring_plate};

type Setup = fn(&mut Desk);

/// Clicks words on the card, turning the wheel over it where the window is too low to show them, and goes back to its top.
pub fn press(d: &mut Desk, words: &str) {
    let (w, h) = (d.s.size.w as f32, d.s.size.h as f32);
    let (name, nth) = words.split_once('#').map_or((words, 0), |(a, n)| (a, n.parse().unwrap()));
    d.go(&format!("move {} {}", w - 130.0, h * 0.6));
    for _ in 0..12 { if d.s.place(name, nth).is_some_and(|r| r.bottom() < h - 110.0) { break; } d.go("wheel 60; wait 200"); }
    d.go(&format!("click {words}; wait 300; move {} {}; wheel -4000; wait 300", w - 130.0, h * 0.6));
}

fn new(d: &mut Desk) { d.go("home; click New project; key Enter"); }
fn block(d: &mut Desk) { new(d); d.tool("block").go("type 12; key Tab; type 60; key Tab; type 40; key Enter"); }
/// A hollow box cut in two.
fn halves(d: &mut Desk) { new(d); d.cut_in_two(); }
fn rod(d: &mut Desk) { new(d); d.tool("cylinder").go("type 30; key Tab; type 10; key Enter"); }
/// A box drawn on top of the block, right in the tool.
fn drawn(d: &mut Desk) {
    block(d);
    d.tool("extrude");
    let (a, b) = (d.on(-12.0, -8.0, 12.0), d.on(12.0, 8.0, 12.0));
    d.go(&format!("drag {} {} {} {}; wait 300", a.x, a.y, b.x - a.x, b.y - a.y));
}
/// A line in space that begins at a corner and leaves the block.
fn bent(d: &mut Desk) { d.go("key Shift W; click Points").hit(30.0, -20.0, 12.0).hit(0.0, 0.0, 12.0).hit(-30.0, 20.0, 12.0).hit(-50.0, 10.0, 12.0); let p = d.on(-18.0, 30.0, 12.0); d.go(&format!("move {} {}; wait 300", p.x, p.y)); }
/// Free lines, each on a plane of its own above the last.
fn waves(d: &mut Desk, n: usize) {
    use app_doc::app_sketch::{Point2, Sketch as Paper};
    use app_doc::steps::*;
    let p = |x: f64, y: f64| Point2::new(x, y).into();
    new(d);
    let mut part = app_doc::Part::new("Wave");
    for i in 0..n {
        let on = if i == 0 { On::Top } else { On::Plane(part.add(Does::Plane(Plane { d: (30.0 * i as f64).into(), ..Default::default() }))) };
        let mut s = Paper::new();
        let k = if i % 2 == 0 { 1.0 } else { -1.0 };
        s.spline(&[p(-40.0, 0.0), p(-15.0, 14.0 * k), p(12.0, -10.0 * k), p(40.0, 6.0)], false).unwrap();
        part.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() }));
    }
    let w = d.s.f.app.work_mut().unwrap();
    w.part = part;
    w.changed();
    d.s.f.app.ask(false);
    d.go("wait 400");
}
/// A block that a wave runs through, with Split open.
fn cleft(d: &mut Desk) {
    use app_doc::steps::*;
    waves(d, 1);
    d.go("key E; click Surface; type 30; key Enter");
    let w = d.s.f.app.work_mut().unwrap();
    let b = w.bodies()[0];
    w.part.add(Does::Simple(Simple { w: 70.0.into(), l: 50.0.into(), h: 22.0.into(), result: Blend::New, ..Default::default() }));
    w.changed();
    d.s.f.app.ask(false);
    d.go("wait 400");
    d.s.f.app.pick(crate::work::Sel::Body(b), false);
    d.tool("split");
}
fn hole(d: &mut Desk) { block(d); d.go("key H").hit(12.0, 4.0, 12.0).go("wait 300"); }
/// The wall of the seat of that hole, which cannot go alone.
fn seat(d: &mut Desk) {
    let f = { let w = d.app().work().unwrap(); w.shown[0].solid.faces.iter().find(|f| f.side == app_doc::Side::Seat).copied().unwrap() };
    d.s.f.app.give(&crate::work::Sel::Face(f));
}
fn bosses(d: &mut Desk) { block(d); d.hit(-15.0, 0.0, 12.0).tool("block").go("type 6; key Tab; type 10; key Tab; type 10; key Enter").hit(15.0, 0.0, 12.0).tool("cylinder").go("type 14; key Tab; type 8; key Enter"); }
/// A bridge between two lines, in the hand or with a wire along all three.
fn bridged(d: &mut Desk, done: bool) {
    crate::walk_space::two_ends(d);
    // in a low window the upper end lies behind the tools for the view
    if d.s.size.h < 600 { d.go("key Home; wait 600; move 450 300; wheel -300; wait 300"); }
    d.tool("bridge");
    for (x, y, z) in [(-20.0, 0.0, 0.0), (0.0, 20.0, 30.0)] { d.hit(x, y, z).go("wait 300"); }
    if done { d.s.f.app.alter_tool(|d| if let Does::Bridge(q) = d { q.whole = true; }); d.go("wait 300; key Enter; wait 300; key W; type 4; wait 300"); }
}
/// A pipe across an upright one, and a bead along the curve where they meet.
fn bosses_met(d: &mut Desk) {
    let pipe = |on: On, w: f64, h: f64| Does::Simple(Simple { on, shape: Outline::Circle, d: w.into(), h: h.into(), to: To::Both, result: Blend::New, ..Default::default() });
    d.s.f.app.edit(|q| { q.steps.clear(); q.now = 0; q.add(pipe(On::Top, 30.0, 60.0)); q.add(pipe(On::Front, 16.0, 60.0)); Ok(()) }).unwrap();
    d.go("wait 300; key Home; wait 300; key Esc").tool("meet");
    let round = |d: &Desk, k: usize| { let s = &d.app().work().unwrap().shown[k]; s.solid.faces.iter().zip(&s.seen.faces).find(|f| matches!(f.1.sits, kern_occt::show::Sits::Cylinder { .. })).map(|f| crate::work::Sel::Face(*f.0)).unwrap() };
    for k in 0..2 { let f = round(d, k); d.s.f.app.give(&f); d.go("wait 300"); }
}
/// Lines drawn on the top of the block.
fn marked(d: &mut Desk) { crate::walk_faces::drawn(d, |s| { let p = kern_math::Point2::new; s.circle(p(-12.0, 0.0), 7.0).unwrap(); s.line(p(6.0, -30.0), p(6.0, 30.0)).unwrap(); }); d.go("key Esc"); }
fn dots(d: &mut Desk) {
    block(d);
    d.go("key Shift S").hit(0.0, 0.0, 12.0).go("key C");
    for p in [(-20.0, -8.0), (20.0, -8.0), (20.0, 8.0), (-20.0, 8.0), (0.0, 0.0)] { d.click(p.0, p.1).go("type 4; key Enter"); }
    d.go("key Esc; key Esc; key Enter; wait 200");
}
fn copies(d: &mut Desk) {
    block(d);
    d.go("key H; click Own size; click Simple").hit(-20.0, 4.0, 12.0).go("key Enter; step Hole; key P; click Rectangular; wait 300");
    d.s.f.app.alter_tool(|x| if let Does::Pattern(p) = x && let app_doc::steps::Array::Grid(g) = &mut p.how { (g.n, g.gap) = (4.0.into(), 13.0.into()); });
    d.go("wait 400");
}
fn four(d: &mut Desk) { block(d); d.go("key H").hit(20.0, 4.0, 12.0).go("key Enter; step Screw hole; key P; wait 300"); }

/// A dial: words round it outside and inside, one across, and a wavy line with a text.
fn lettered(d: &mut Desk) {
    let open = |d: &mut Desk| { d.s.f.app.pencil(Some("text")); d.go("wait 20"); };
    sheet(d);
    d.go("key C").click(0.0, 0.0).click(26.0, 0.0).go("key Esc; key Esc");
    d.go("key B").click(-20.0, -4.0).click(-8.0, 4.0).click(8.0, -4.0).twice(20.0, 4.0).go("key Esc; key Esc; wait 100");
    open(d); d.click(0.0, 26.4).go("type TEMPERATURE °C; key Enter; wait 100");
    open(d); d.click(0.0, -25.6).go("type FALKONDA; key Enter; wait 100");
    open(d); d.click(-2.0, 1.3).go("type along a curve; wait 300");
}
/// A sketch in the middle of a lying shaft, on its way onto the shaft.
fn round(d: &mut Desk) { new(d); d.go("key Shift S; key 2; key C").click(0.0, 0.0).go("type 40; key Enter; key Esc; key E; click Both; type 60; key Enter; key Shift S; key 1; key R").click(-12.0, -20.0).go("type 24; key Tab; type 34; key Enter; key Esc; key C").click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter; key Shift P; wait 400"); }

/// A shelf bracket with a slanted line in its corner.
fn slanted(d: &mut Desk) {
    new(d);
    d.go("key Shift S; key 2; key L").click(0.0, 0.0).click(50.0, 0.0).click(50.0, 4.0).click(4.0, 4.0).click(4.0, 40.0).click(0.0, 40.0).click(0.0, 0.0).go("key Esc; key Esc; key E; click Both; type 40; key Enter");
    d.go("key Shift S; key 2; key L").click(10.0, 28.0).click(28.0, 10.0).go("key Esc; key Esc; key Enter");
}
/// A box with a cross drawn over its room.
fn tray(d: &mut Desk) {
    block(d);
    d.go("key Shift S").hit(0.0, 0.0, 12.0).go("key R").click(-27.0, -17.0).go("type 54; key Tab; type 34; key Enter; key Esc; key E").go("type -9; key Enter");
    d.go("key Shift S").hit(29.0, 0.0, 12.0).go("key L").click(-10.0, 0.0).click(10.0, 0.0).go("key Esc; key L").click(0.0, -5.0).click(0.0, 5.0).go("key Esc; key Esc; key Enter");
}
/// A wall along three lines that stay open.
fn angle(d: &mut Desk) { new(d); d.go("key Shift S; key 1; key L").click(-20.0, -10.0).click(20.0, -10.0).click(20.0, 15.0).click(5.0, 15.0).go("key Esc; key Esc; click Make a wall; wait 400"); }
fn sheet(d: &mut Desk) { new(d); d.go("key Shift S; key 1"); }
/// A pencil, also where a small window shows only its picture.
fn pen<'a>(d: &'a mut Desk, id: &'static str) -> &'a mut Desk { d.s.f.app.pencil(Some(id)); d.go("wait 10") }
/// A drawn rectangle around the middle.
fn plan_of(d: &mut Desk) { sheet(d); pen(d, "rect").click(-25.0, -15.0).click(25.0, 15.0).go("key Esc; key Esc"); }
/// Holes along a plate, repeated in two rows.
fn holes_of(d: &mut Desk) {
    d.go("key C").click(-18.0, -8.0).go("type 5; key Enter; key Esc; key Esc").click(-15.5, -8.0);
    pen(d, "repeat");
    let (s, id) = { let s = d.app().session().unwrap(); (s.step, s.repeats[0].id) };
    for (k, v) in [("many", "4"), ("apart", "12"), ("rows", "2"), ("beside", "16")] { d.s.f.app.edit(|p| p.set_text(&app_doc::At::Step(s, app_doc::Key(k, id)), v).map_err(Into::into)).unwrap(); }
    d.go("wait 100");
    let at = d.app().session().unwrap().repeats[0].id;
    d.s.f.app.flip_copy(at, (2, 1));
}
/// An open line seen from the side.
fn line_in(d: &mut Desk) { new(d); d.go("key Shift S; key 2; key L").click(-20.0, 20.0).click(-20.0, 0.0).click(20.0, 0.0).click(20.0, 20.0).go("key Esc; key Esc; key Enter; wait 300"); }
/// A mount with a narrow side, a side that goes down, a hem, and holes of which one lies close to a bend.
fn mount(d: &mut Desk) {
    new(d);
    d.a_sheet().tool("flange").hit(0.0, -30.0, 1.0).go("type 25; wait 300");
    d.s.f.app.alter_tool(|d| if let app_doc::steps::Does::Flange(q) = d { (q.from, q.upto) = (15.0.into(), 25.0.into()); });
    d.go("key Enter; wait 300").tool("flange").hit(50.0, 0.0, 1.0).go("type 18; wait 300");
    d.s.f.app.alter_tool(|d| if let app_doc::steps::Does::Flange(q) = d { q.flip = !q.flip; });
    d.go("key Enter; wait 300; key H; click Metric; click All sizes; click M4").hit(-30.0, 0.0, 2.0).hit(0.0, 10.0, 2.0).hit(-10.0, -22.0, 2.0).go("key Enter; wait 300; key Esc");
}
fn wave(d: &mut Desk) { sheet(d); d.go("key B; click Runs through").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).twice(24.0, 6.0).go("key Esc; key Esc"); }

/// Two plates' worth of holes in an assembly, with the list of standard parts open.
fn bench(d: &mut Desk) { new(d); d.bench(); }

/// A base with a lid on it, and holes that wait for their screws.
fn lid(d: &mut Desk) {
    use app_doc::steps::{Fit, Head};
    let four = [(-24.0, -14.0), (24.0, -14.0), (-24.0, 14.0), (24.0, 14.0)];
    let h = crate::walk_fasten::hole;
    block(d);
    d.pile_up(&[(20.0, vec![h(Fit::Thread, "M5", Head::None, &four), h(Fit::Clear, "M6", Head::None, &[(0.0, 0.0)]), h(Fit::Clear, "M3", Head::None, &[(0.0, 14.0)])]), (10.0, vec![h(Fit::Clear, "M5", Head::Sunk, &four), h(Fit::Clear, "M6", Head::Cone, &[(0.0, 0.0)])])]);
}
/// Three tabs are too many for the smallest window: the one of the housing is closed, and it still stands there.
fn housing(d: &mut Desk) { new(d); d.tool("block").go("type 20; key Tab; type 60; key Tab; type 40; key Enter").housed(); d.tabless("Housing"); }
fn stack(d: &mut Desk) { block(d); d.pile_up(&[(20.0, vec![]), (6.0, vec![])]); }

/// A curve with waves round a circle, and an empty sketch on the floor.
fn flower(d: &mut Desk) {
    new(d);
    d.go("key Shift W; click Formula");
    for (i, s) in ["(20+3*cos(8*t))*cos(t)", "(20+3*cos(8*t))*sin(t)", "0"].into_iter().enumerate() { d.law(i, s); }
    d.go("key Enter; key Shift S; key 1; wait 300");
}

pub const CARDS: &[(&str, Setup)] = &[
    ("mould 1", |d| { d.put_tub(true); d.tool("mould").go("wait 900"); }),
    ("mould 2", |d| { d.put_tub(true); d.tool("mould").go("wait 900"); press(d, "Silicone"); d.go("wait 900"); }),
    ("mould 3", |d| { d.put_tub(false); d.tool("mould").go("wait 900"); press(d, "Printed"); d.go("wait 900"); press(d, "Another number"); press(d, "Make it thicker or thinner"); }),
    ("run 1", |d| { d.bring_barrier(true); d.go("click Simulate; wait 500"); }),
    ("run 2", |d| { d.bring_barrier(true); d.go("click Simulate; wait 500; run 0.3; press SW1; run 0.4"); }),
    ("run 4", |d| { d.bring_swing(); d.s.f.app.asm_edit(|a| { a.runs.loose = a.mech.components()[2..].iter().map(|c| c.id.number()).collect(); Ok(()) }); d.go("click Simulate; wait 300"); }),
    ("run 5", |d| { d.bring_swing(); d.s.f.app.asm_edit(|a| { a.runs.loose = a.mech.components()[2..].iter().map(|c| c.id.number()).collect(); Ok(()) }); d.go("click Simulate; wait 300; run 0.4"); }),
    ("run 3", |d| { d.bring_barrier(true); d.s.f.app.asm_edit(|a| { a.runs.feels[0].to = "SW12".into(); Ok(()) }); d.go("click Simulate; wait 500"); }),
    ("norms 1", |d| { bench(d); }),
    ("norms 2", |d| { bench(d); d.go("type cap; key Enter; wait 200"); let p = d.on(-15.0, 0.0, 12.0); d.go(&format!("move {} {}; wait 200", p.x, p.y)); }),
    ("norms 3", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("wait 3000"); }),
    ("norms 4", |d| { bench(d); d.go("type 6204; key Enter; wait 200"); }),
    ("norms 5", |d| { bench(d); d.go("type 2020; key Enter; wait 200"); }),
    ("norms 6", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("click Done; wait 200"); let c = d.a_norm(); d.s.f.app.norms_edit(c); d.go("wait 300"); }),
    ("norms 7", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("click Done; wait 200"); let c = d.a_norm(); d.s.f.app.asm_pick(Some(crate::asm::On::Comp(c)), false); d.go("wait 300"); }),
    ("norms 8", |d| { block(d); d.go("key Esc"); d.s.f.app.open_norms(); d.go("wait 100; type cap; key Enter; wait 300"); let p = d.on(10.0, 5.0, 12.0); d.go(&format!("click {} {}; wait 500", p.x, p.y)); }),
    ("many 1", |d| { new(d); d.copied(0); }),
    ("many 2", |d| { new(d); d.copied(1); }),
    ("many 3", |d| { new(d); d.copied(2); }),
    ("many 4", |d| { new(d); d.copied(3); }),
    ("many 5", |d| { new(d); d.copied(4); }),
    ("many 6", |d| { new(d); d.copied(5); }),
    ("many 7", |d| { new(d); d.copied(6); }),
    ("cable 1", |d| { d.bring_case(); d.go("wait 500; key C; wait 200"); }),
    ("cable 2", |d| { d.bring_case(); d.bring_cable(); }),
    ("cable 3", |d| { d.bring_case(); d.bring_cable(); let k = d.app().asm().unwrap().cable().unwrap(); d.s.f.app.cable_edit(k, |c| for n in ["4", "5"] { c.wires.push(app_doc::cables::Wire { name: n.into(), color: "GN".into(), ..Default::default() }); }); d.go("wait 900"); }),
    ("cable 4", |d| { d.bring_case(); d.bring_cable(); d.go("click Pipe; wait 600"); }),
    ("cable 5", |d| { d.bring_case(); d.bring_cable(); d.go("click Hose; wait 600"); d.press_id("cable-fixed"); }),
    ("cable 6", |d| { d.bring_case(); d.bring_cable(); d.go("key Esc; key Esc; wait 300"); }),
    ("cable 7", |d| { d.bring_case(); d.bring_cable(); d.press_id("cable-flat"); }),
    ("cable 8", |d| { d.bring_case(); d.bring_cable(); d.go("key Esc"); d.s.f.app.show_list(true); d.go("wait 300"); }),
    ("fasten 1", |d| { lid(d); d.go("key F; wait 1500"); }),
    ("fasten 2", |d| { lid(d); d.go("key F; wait 1500; click Fill 5 holes; wait 5500"); }),
    ("fasten 3", |d| { stack(d); d.s.f.app.last.fasten.ask.many = 4; d.go("key F; wait 600"); let p = d.on(22.0, 12.0, 26.0); d.go(&format!("move {} {}; wait 300", p.x, p.y)); }),
    ("fasten 4", |d| { stack(d); d.s.f.app.last.fasten.ask.many = 4; d.go("key F; wait 600"); let p = d.on(22.0, 12.0, 26.0); d.go(&format!("click {} {}; wait 6500; key Esc; wait 500", p.x, p.y)); }),
    ("fasten 5", |d| { lid(d); }),
    ("fasten 6", |d| { lid(d); d.go("key F; wait 1500; click Fill 5 holes; wait 2500; key Esc"); d.thick(1, 40.0); }),
    ("extrude 1", |d| { block(d); d.tool("extrude"); }),
    ("extrude 2", drawn),
    ("extrude 3", |d| { drawn(d); d.go("click Both; wait 300"); }),
    ("extrude 4", |d| { drawn(d); d.go("click Both; click A distance for each side; wait 300"); }),
    ("extrude 5", |d| { drawn(d); press(d, "Cut"); press(d, "Through"); }),
    ("extrude 6", |d| { drawn(d); d.go("click Up to; wait 300"); }),
    ("extrude 7", |d| { drawn(d); press(d, "Intersect"); }),
    ("extrude 8", |d| { drawn(d); d.go("type -40; wait 400"); }),
    ("extrude 9", |d| { angle(d); }),
    ("extrude wall", |d| { sheet(d); d.go("key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key E; wait 300"); press(d, "Wall"); press(d, "Outside"); }),
    ("extrude wall start", |d| { angle(d); d.go("key Tab; key Tab; key Tab; type 5; key Tab; wait 300"); }),
    ("round changing", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key F; type 8; click Variable; click One more radius; key Enter; step Fillet; key Enter; wait 300"); }),
    ("rib", |d| { slanted(d); d.tool("rib").go("wait 300"); }),
    ("rib grid", |d| { tray(d); d.tool("rib").go("wait 300"); }),
    ("revolve wall", |d| { new(d); d.go("key Shift S; key 2; key L").click(10.0, 0.0).click(10.0, 20.0).click(20.0, 30.0).go("key Esc; key Esc; key Enter").tool("revolve").go("wait 300"); }),
    ("revolve", |d| { new(d); d.go("key Shift S; key 2; key R").click(10.0, 0.0).go("type 5; key Tab; type 20; key Enter; key Esc; key Enter").tool("revolve"); }),
    ("sweep", |d| { new(d); d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 6; key Enter; key Esc; key Enter; key Shift S; key 2; key L").click(0.0, 0.0).click(0.0, 40.0).go("key Esc; key Esc; key Enter; key W; wait 300"); }),
    ("curve 1", |d| { new(d); d.go("key Shift W; wait 300"); }),
    ("curve 2", |d| { new(d); d.go("key Shift W; type 30; wait 100"); press(d, "Cone"); press(d, "Turns"); }),
    ("curve 3", |d| { new(d); d.go("key Shift W; click Spiral; wait 300"); }),
    ("curve 4", |d| { new(d); d.go("key Shift W; click Points").hit(-20.0, -10.0, 0.0); let p = d.on(10.0, 10.0, 0.0); d.go(&format!("move {} {}; wait 300", p.x, p.y)); }),
    ("curve 5", |d| { block(d); bent(d); }),
    ("intersection curve", |d| { new(d); crate::walk_space::two_views(d); d.tool("meet").go("wait 300"); }),
    ("intersection curve 2", |d| { block(d); bosses_met(d); }),
    ("curve route", |d| { block(d); crate::walk_space::routed(d); }),
    ("bridge curve", |d| { new(d); bridged(d, false); }),
    ("bridge curve 2", |d| { new(d); bridged(d, true); }),
    ("curve 6", |d| { block(d); bent(d); d.go("click Straight; type 4; wait 300"); }),
    ("formula 1", |d| { new(d); d.go("key Shift W; click Formula; wait 300"); }),
    ("formula 2", |d| { new(d); d.go("key Shift W; click Formula; click Examples; wait 300"); }),
    ("formula 3", |d| { new(d); d.go("key Shift W; click Formula; click Examples; click Coil around a ring; key Enter; key W; wait 300"); }),
    ("project a curve", |d| { flower(d); d.go("key P; wait 100"); let p = d.at(23.0, 0.0); d.go(&format!("move {p}; wait 300")); }),
    ("project an edge", |d| { new(d); crate::walk_edges::pipes(d); d.go("key P; wait 200"); let p = d.at(10.0, 0.0); d.go(&format!("move {p}; wait 300")); }),
    ("projected edges", |d| { new(d); crate::walk_edges::pipes(d); d.go("key P; wait 200; wait 100"); let (p, q) = (d.at(0.5, 3.4), d.at(10.0, 0.0)); d.go(&format!("click {p}; click {q}; key Esc; key Esc; wait 300")); }),
    ("sweep 2", |d| { new(d); d.go("key Shift W; key Enter; key W; wait 300"); }),
    ("sweep 3", |d| { new(d); d.go("key Shift W; click Cone; type 12; key Enter; key W; click Tube; wait 300"); }),
    ("loft", |d| {
        new(d);
        d.go("key Shift S; key 1; key R").click(-10.0, -10.0).go("type 20; key Tab; type 20; key Enter; key Esc; key Enter").tool("plane").go("type 30; key Enter");
        let plane = d.app().work().unwrap().part.steps[1].name.clone();
        d.go(&format!("step {plane}; key Shift S; key C")).click(0.0, 0.0).go("type 14; key Enter; key Esc; key Enter").tool("loft").go("wait 300");
    }),
    ("blend surface", |d| { new(d); crate::walk_smooth::tubes(d); d.tool("blendsurface").hit(10.0, 0.0, 10.0).hit(6.0, 0.0, 30.0).go("wait 400"); }),
    ("boundary surface", |d| { new(d); crate::walk_smooth::frame(d); d.tool("boundary").hit(0.0, 0.0, 0.0).hit(0.0, 30.0, 0.0).go("wait 400"); }),
    ("match edge", |d| { new(d); crate::walk_smooth::tubes(d); d.tool("matchedge").hit(6.0, 0.0, 30.0).hit(10.0, 0.0, 10.0).go("wait 400"); }),
    ("untrim", |d| { new(d); crate::walk_smooth::tubes(d); d.tool("untrim").go("wait 300"); }),
    ("trim surface", |d| { new(d); crate::walk_smooth::tubes(d); d.tool("trim").go("wait 300"); }),
    ("patch each edge", |d| { new(d); d.go("key Shift S; key 1; key R").click(-20.0, -10.0).go("type 40; key Tab; type 20; key Enter; key Esc; key Enter; key E; click Surface; type 10; key Enter; wait 200").tool("patch").hit(20.0, 0.0, 10.0).go("wait 200; click Each edge its own way; wait 300"); }),
    ("curvature", |d| { round(d); d.tool("bends").go("wait 400"); }),
    ("edge joins", |d| { block(d); d.go("key F").hit(30.0, 0.0, 12.0).go("type 4; key Enter; wait 200").tool("joins").go("wait 400"); }),
    ("reflection lines", |d| { round(d); d.tool("reflect").go("wait 300"); }),
    ("project 1", round), ("project 2", |d| { round(d); d.go("click Engraved; wait 400"); }), ("project 3", |d| { round(d); d.go("click Embossed; type 3; wait 400"); }),
    ("spline 1", |d| { sheet(d); d.go("key B; click Runs through"); }),
    ("spline 2", |d| { sheet(d); d.go("key B; click Runs through").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).hover(20.0, 4.0).go("wait 300"); }),
    ("spline 3", |d| { sheet(d); d.go("key B; click Is pulled").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).hover(20.0, 4.0).go("wait 300"); }),
    ("spline 4", |d| { wave(d); d.click(-8.0, 12.0).go("wait 300"); }),
    ("offset a curve", |d| { sheet(d); d.go("key B").click(-24.0, 0.0).click(0.0, -14.0).click(26.0, 2.0).click(4.0, 13.0).click(-24.0, 0.0).go("key Esc; key Esc; key O").click(4.0, 17.0).go("type 4; key Enter; key Esc; key Esc"); let p = d.app().session().unwrap().sk.entities().iter().find(|e| e.what.beside().is_some()).map(|e| d.app().session().unwrap().sk.piece(e.id).unwrap().at(0.3).0).unwrap(); d.click(p.x, p.y).go("wait 300"); }),
    ("curvature 1", |d| { sheet(d); crate::walk_bends::joined(d); crate::walk_bends::both(d); d.go("wait 300"); }),
    ("curvature 2", |d| { sheet(d); crate::walk_bends::joined(d); crate::walk_bends::both(d); d.go("click Equal curvature; key Esc; key Esc"); let p = d.along(0.3); d.click(p.x, p.y).go("click Show the curvature comb; wait 300"); }),
    ("spline 5", |d| { wave(d); d.click(-8.0, 12.0).go("click Set the direction here; wait 300"); }),
    ("spline 6", |d| { wave(d); let p = d.halfway(); d.click(p.0, p.1).go("wait 300"); }),
    ("ellipse 1", |d| { sheet(d); pen(d, "ellipse").go("click All of it").click(0.0, 0.0).click(20.0, 0.0).hover(4.0, 9.0).go("wait 300"); }),
    ("ellipse 2", |d| { sheet(d); pen(d, "ellipse").go("click A part").click(0.0, 0.0).click(20.0, 0.0).click(0.0, 10.0).click(20.0, 0.0).hover(10.0, 9.0).hover(-9.0, 9.0).go("wait 300"); }),
    ("ellipse 3", |d| { sheet(d); pen(d, "ellipse").go("click All of it").click(0.0, 0.0).click(20.0, 0.0).click(0.0, 10.0).go("key Esc; key Esc").click(12.0, 8.0).go("wait 300"); }),
    ("conic 1", |d| { sheet(d); pen(d, "conic").click(-20.0, 0.0).click(0.0, 14.0).click(-20.0, 14.0).hover(-15.0, 11.0).go("wait 300"); }),
    ("conic 2", |d| { sheet(d); pen(d, "conic").click(-20.0, 0.0).click(0.0, 14.0).click(-20.0, 14.0).hover(-15.0, 11.0).go("type 0.5; key Enter; key Esc; key Esc").click(-15.0, 10.5).go("wait 300"); }),
    ("block", |d| { new(d); d.tool("block"); }),
    ("cylinder", |d| { new(d); d.tool("cylinder"); }),
    ("cone", |d| { new(d); d.tool("cone"); }),
    ("ball", |d| { new(d); d.tool("ball"); }),
    ("ring", |d| { new(d); d.tool("ring"); }),
    ("block on a part", |d| { block(d); d.tool("block").hit(0.0, 0.0, 12.0).go("wait 300"); }),
    ("hole 1", |d| { block(d); d.go("key H"); }),
    ("hole 2", hole),
    ("hole 3", |d| { hole(d); d.go("click Threaded; wait 300"); }),
    ("hole 4", |d| { hole(d); d.go("click Insert; wait 300"); }),
    ("hole 5", |d| { hole(d); d.go("click Simple; click Stops at; wait 300"); }),
    ("hole 6", |d| { hole(d); press(d, "Countersink"); press(d, "On a circle"); }),
    ("hole 7", |d| { hole(d); d.go("click All sizes; wait 300"); }),
    ("thread 1", |d| { rod(d); d.tool("thread"); }),
    ("thread 2", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("wait 400"); }),
    ("thread 3", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("click Stops at; wait 400; click All sizes; wait 300"); }),
    ("round 1", |d| { block(d); d.go("key F"); }),
    ("round 2", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 5; wait 400"); }),
    ("chamfer 1", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key Shift F; wait 300"); }),
    ("chamfer 2", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key Shift F; click Two; type 5; wait 400"); }),
    ("chamfer 3", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key Shift F; type 3; click Angle; key Tab; type 25; wait 400"); }),
    ("shell", |d| { block(d); d.hit(0.0, 0.0, 12.0).tool("shell").go("wait 300"); }),
    ("surface 1", |d| { waves(d, 1); d.go("key E; click Surface; type 30; wait 400"); }),
    ("surface 2", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter").tool("thicken").go("wait 400"); }),
    ("surface 3", |d| { waves(d, 2); d.tool("loft").go("wait 400"); }),
    ("surface 4", |d| { block(d); d.hit(0.0, 0.0, 12.0).tool("sheet").hit(0.0, -20.0, 6.0).go("wait 400"); }),
    ("surface 5", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter; wait 300"); let b = d.app().work().unwrap().bodies()[0]; d.s.f.app.pick(crate::work::Sel::Body(b), false); d.go("wait 300"); }),
    ("surface 6", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter; key X; wait 400"); }),
    ("surface 7", |d| { waves(d, 2); d.tool("loft").go("key Enter").tool("thicken").go("click Middle; type 3; wait 400"); }),
    ("surface 8", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter; wait 300; click Drawing; wait 600"); }),
    ("surface 9", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter").tool("extend").go("type 12; wait 400"); }),
    ("surface 10", |d| { block(d); d.hit(0.0, 0.0, 12.0).tool("sheet").hit(0.0, -20.0, 6.0).go("type 6; wait 400"); }),
    ("surface 11", |d| { cleft(d); d.go("wait 500"); }),
    ("surface 12", |d| { cleft(d); d.go("click One side; key Enter; wait 200"); let b = d.app().work().unwrap().skins()[0]; d.s.f.app.pick(crate::work::Sel::Body(b), false); d.go("key V; wait 400"); }),
    ("surface 13", |d| { new(d); d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 30; key Enter; key Esc; key Enter; key E; click Surface; type 16; key Enter; wait 200").tool("patch").hit(15.0, 0.0, 16.0).go("click Tangent; wait 500"); }),
    ("surface 14", |d| { waves(d, 2); d.tool("loft").go("key Enter; wait 300"); let b = d.app().work().unwrap().skins()[0]; d.s.f.app.pick(crate::work::Sel::Body(b), false); d.go("wait 300"); }),
    ("surface 15", |d| { block(d); d.tool("ruled").hit(0.0, 0.0, 12.0).go("type 10; wait 400"); }),
    ("surface 16", |d| { waves(d, 1); d.go("key E; click Surface; type 30; key Enter; wait 200").tool("ruled"); let m = d.app().work().unwrap().shown[0].seen.mesh.edges.iter().filter(|e| e.pts.iter().all(|p| p.z > 29.9)).map(|e| e.pts[e.pts.len() / 2]).next().unwrap(); d.hit(m.x, m.y, m.z).go("click A direction; type 14; wait 400"); }),
    ("draft", |d| { block(d); d.tool("draft").hit(0.0, -20.0, 6.0).go("wait 300"); }),
    ("delete face", |d| { block(d); d.tool("erase"); }),
    ("delete face 2", |d| { hole(d); d.go("key Enter").tool("erase"); seat(d); d.go("wait 300"); }),
    ("offset face", |d| { bosses(d); d.hit(-15.0, 0.0, 18.0).tool("push").go("type 6; wait 300"); }),
    ("offset face 2", |d| { bosses(d); d.hit(-15.0, 0.0, 18.0).tool("push").go("type -200; wait 300"); }),
    ("replace face", |d| { bosses(d); d.hit(-15.0, 0.0, 18.0).tool("swap").go("wait 300"); }),
    ("replace face 2", |d| { bosses(d); d.hit(-15.0, 0.0, 18.0).tool("swap").hit(15.0, 0.0, 26.0).go("wait 300"); }),
    ("split face", |d| { bosses(d); d.tool("score").go("wait 300"); }),
    ("split face 2", |d| { block(d); marked(d); d.tool("score").go("wait 300"); }),
    ("split face 3", |d| { block(d); marked(d); d.tool("score").go("wait 300; click One way; wait 300"); }),
    ("pull", |d| { block(d); d.go("key Q").hit(0.0, 0.0, 12.0).go("wait 300"); }),
    ("pattern 1", four),
    ("pattern 2", |d| { four(d); d.go("click Rectangular; wait 300"); }),
    ("pattern 3", |d| { four(d); press(d, "Rectangular"); press(d, "Second direction"); }),
    ("mirror", |d| { block(d); d.go("key H").hit(20.0, 4.0, 12.0).go("key Enter; step Screw hole; key Shift M; wait 300"); }),
    ("split", |d| { block(d); d.tool("split").go("wait 300"); }),
    ("combine", |d| { block(d); d.tool("split").go("key Enter").tool("combine").go("wait 300"); }),
    ("move", |d| { block(d); d.go("key M; wait 300"); }),
    ("bend body", |d| { block(d); d.tool("flex").go("wait 300"); }),
    ("bend body 2", |d| { block(d); d.tool("flex").go("click Twist; wait 300"); }),
    ("bend body 3", |d| { block(d); d.tool("flex").go("click Taper; click One direction; wait 300"); }),
    ("bend body 4", |d| { block(d); d.tool("flex").go("click Stretch; wait 300"); }),
    ("bend body 5", |d| { block(d); d.tool("flex").go("type 400; key Enter; wait 300"); }),
    ("move sizes", |d| { bosses(d); d.go("key M; click Each direction; wait 300"); }),
    ("plane", |d| { block(d); d.tool("plane").go("wait 300"); }),
    ("help 1", |d| { dots(d); d.go("key H; click M5"); press(d, "Points of a sketch"); d.hit(22.0, 8.0, 12.0).go("wait 300").hit(20.0, 8.0, 12.0).go("wait 400"); }),
    ("help 2", |d| { hole(d); press(d, "Inch"); }),
    ("help 3", |d| { hole(d); press(d, "Pipe"); press(d, "NPT"); }),
    ("help 4", |d| { hole(d); press(d, "Pipe"); d.go("click All sizes; wait 300"); }),
    ("help 5", |d| { hole(d); press(d, "Own size"); press(d, "Tapered"); }),
    ("help 6", |d| { hole(d); d.go("click Own size; click Simple; key Enter").tool("axis").hit(12.0, 8.0, 10.0).go("wait 300"); }),
    ("help 7", |d| { block(d); d.tool("plane").go("click 3 points").hit(-30.0, -20.0, 12.0).hit(30.0, -20.0, 12.0).hit(30.0, 20.0, 0.0).go("wait 400"); }),
    ("help 8", |d| { rod(d); d.tool("plane").go("click Tangent").hit(0.0, -5.0, 15.0).go("wait 400"); }),
    ("help 9", |d| { block(d); d.tool("plane").go("click Across a line").hit(0.0, -20.0, 12.0).go("wait 400"); }),
    ("help a", |d| { block(d); d.tool("point").go("click Between").hit(-30.0, -20.0, 12.0).hit(30.0, 20.0, 12.0).go("wait 400"); }),
    ("help b", |d| { copies(d); let p = d.app().work().unwrap().copies()[1].1; d.hit(p.x, p.y, p.z).go("click Leave it out; wait 200"); let p = d.app().work().unwrap().copies()[2].1; d.hit(p.x, p.y, p.z).go("click Its own size; wait 300"); }),
    ("help c", |d| { copies(d); let p = d.app().work().unwrap().copies()[2].1; d.hit(p.x, p.y, p.z).go("click Its own size; wait 300; click Diameter; type 9; key Tab; wait 400"); }),
    ("help d", |d| { block(d); d.tool("axis").go("wait 300"); }),
    ("help e", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("wait 400"); press(d, "Inch"); }),
    ("help f", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("wait 400"); press(d, "Pipe"); }),
    ("measure", |d| { block(d); d.go("key I").hit(0.0, -20.0, 12.0).hit(0.0, -20.0, 0.0).go("wait 300"); }),
    ("section", |d| { block(d); d.go("key X; wait 300"); }),
    ("notes 1", |d| { block(d); d.tool("remark").go("wait 300"); }),
    ("notes 2", |d| { block(d); d.tool("remark").hit(0.0, 0.0, 12.0).go("wait 200; type Drill this one only after the plate is glued on; key Enter").hit(20.0, 10.0, 12.0).go("wait 300"); }),
    ("page 1", |d| { block(d); d.go("click Export; wait 200; click Somebody without this program; wait 900"); }),
    ("page 2", |d| { block(d); d.go("click Export; wait 200; click Somebody without this program; click Rounded; wait 900; click Exact; wait 300"); }),
    ("text 1", |d| { block(d); d.tool("text3d"); }),
    ("text 2", |d| { block(d); d.tool("text3d").hit(0.0, 0.0, 12.0).go("type M8 x 20; wait 400"); }),
    ("letters 1", |d| { lettered(d); }),
    ("letters 2", |d| { lettered(d); d.go("key Esc; wait 200"); }),
    ("letters 3", |d| { lettered(d); d.go("key Esc; key Esc; key E; type 3; wait 500"); }),
    ("corners 1", |d| { plan_of(d); pen(d, "chamfer").click(25.0, 15.0).go("type 6; key Enter").click(-25.0, 15.0); d.hover(-25.0, -15.0).go("wait 300"); }),
    ("corners 2", |d| { plan_of(d); d.s.f.app.habits.slant.by = crate::sketch::reach::By::Angle; pen(d, "chamfer").click(25.0, 15.0).go("type 8; wait 300"); }),
    ("corners 3", |d| { new(d); d.go("key Shift S; key 1; key L").click(-25.0, 0.0).click(-5.0, 6.0).go("key Esc").click(20.0, -15.0).click(20.0, 20.0).go("key Esc; key Esc"); pen(d, "extend"); d.hover(-8.0, 5.1).go("wait 300"); }),
    ("shove 1", |d| { plan_of(d); pen(d, "move"); d.click(0.0, 15.0).go("wait 300"); }),
    ("shove 2", |d| { plan_of(d); pen(d, "move"); d.click(0.0, 15.0); d.go("click Leave a copy"); d.s.f.app.moving_set("sk move x", 30.0); d.s.f.app.moving_set("sk move turn", 25.0); d.go("wait 300"); }),
    ("copies 1", |d| { plan_of(d); holes_of(d); d.go("wait 300"); }),
    ("copies 2", |d| { plan_of(d); holes_of(d); d.go("click Circular; wait 300"); }),
    ("copies 3", |d| { plan_of(d); pen(d, "repeat"); d.click(0.0, 15.0).go("wait 300"); }),
    ("through 1", |d| { block(d); d.go("key H").hit(0.0, 0.0, 12.0).go("type 8; key Enter; key Esc; key Esc; key Shift S; key 2; wait 400; key P; click Cut through; wait 300"); }),
    ("corners 4", |d| { plan_of(d); pen(d, "split"); d.hover(0.3, 15.0).go("wait 300"); }),
    ("drawing", |d| { new(d); bring_drawing(d); d.go("wait 300"); }),
    ("picture 1", |d| { new(d); bring_picture(d); }),
    ("picture 2", |d| { new(d); bring_picture(d); let (w, h) = (d.s.size.w as f32, d.s.size.h as f32); d.go(&format!("click {} {}; click {} {}; wait 300", w * 0.4, h * 0.5, w * 0.55, h * 0.5)); }),
    ("mesh", |d| { new(d); bring_plate(d, false); }),
    ("net 1", |d| { new(d); bring_plate(d, false); d.go("click Mesh; wait 900"); }),
    ("net 2", |d| { new(d); bring_plate(d, false); d.go("click Mesh; wait 900; key Esc").tool("mend").go("wait 900"); }),
    ("net 3", |d| { new(d); bring_plate(d, true); d.go("click Mesh; wait 900; key Esc").tool("mend").go("click Small ones; wait 900"); }),
    ("net 4", |d| { new(d); d.tool("ball").go("type 40; key Enter").tool("tomesh").go("wait 500; key Enter").tool("fewer").go("click 25 %; wait 900"); }),
    ("net 5", |d| { new(d); d.tool("ball").go("type 40; key Enter").tool("tomesh").go("wait 500; key Enter").tool("calm").go("click Set a limit; wait 900"); }),
    ("net 6", |d| { new(d); bring_plate(d, false); d.go("click Mesh; wait 900; key Esc").tool("unmesh").go("wait 900"); }),
    ("net 7", |d| { new(d); bring_plate(d, false); d.go("click Mesh; wait 900; key Esc").hit(5.0, 5.0, 5.0).go("wait 900"); }),
    ("sheet 1", |d| { new(d); d.tool("plate"); }),
    ("sheet 2", |d| { new(d); d.tool("plate"); press(d, "Its own width"); }),
    ("sheet 3", |d| { line_in(d); d.tool("plate").go("click Bent line; wait 400"); }),
    ("flange 1", |d| { new(d); d.a_sheet().tool("flange"); }),
    ("flange 2", |d| { new(d); d.a_sheet().tool("flange").go("click All sides; type 20; wait 400"); }),
    ("flange 3", |d| { new(d); d.a_sheet().tool("flange").hit(0.0, -30.0, 1.0).go("click Outside; wait 400"); press(d, "Its own bend radius"); }),
    ("hem 1", |d| { new(d); d.a_sheet().tool("hem").hit(0.0, -30.0, 1.0).go("wait 400"); }),
    ("hem 2", |d| { new(d); d.a_sheet().tool("hem").hit(0.0, -30.0, 1.0).go("click Rolled; wait 400"); }),
    ("fold 1", |d| { new(d); d.a_sheet(); d.go("key Shift S").hit(0.0, 0.0, 2.0).go("wait 400; key L").click(20.0, -30.0).click(20.0, 30.0).go("key Esc; key Esc; key Enter; wait 300").tool("fold").go("wait 400"); }),
    ("fold 2", |d| { new(d); d.a_sheet(); d.go("key Shift S").hit(0.0, 0.0, 2.0).go("wait 400; key L").click(20.0, -30.0).click(20.0, 30.0).go("key Esc; key Esc; key Enter; wait 300").tool("fold").go("click Jog; wait 400"); }),
    ("plastic 1", |d| { halves(d); d.tool("snapfit").go("wait 400"); }),
    ("plastic 2", |d| { halves(d); d.tool("lip").go("wait 400"); press(d, "More sizes"); }),
    ("plastic 3", |d| { halves(d); d.tool("boss").hit(0.0, 0.0, 2.0).go("wait 400; click One in each corner; wait 400"); }),
    ("plastic 4", |d| { halves(d); d.tool("vent").hit(0.0, 0.0, 40.0).go("wait 400"); }),
    ("plastic 5", |d| { halves(d); d.tool("feet").go("wait 400"); }),
    ("plastic 6", |d| { new(d); d.a_sheet().tool("livinghinge").hit(0.0, 0.0, 2.0).go("wait 400"); }),
    ("flat 1", |d| { new(d); d.a_tray(); d.s.f.app.open_flat(None); d.go("wait 1800"); }),
    ("flat 2", |d| { new(d); d.a_tray(); d.s.f.app.open_flat(None); d.go("wait 1800; key Down; wait 300"); d.s.f.app.flat_try(); d.go("wait 300"); }),
    ("flat 3", |d| { new(d); d.a_tray(); d.s.f.app.open_flat(None); d.go("wait 1800"); d.s.f.app.flat_slide(0.45); d.go("key Home; wait 900"); }),
    ("flat 5", |d| { mount(d); d.go("key Home; wait 900"); }),
    ("flat 6", |d| { mount(d); d.s.f.app.open_flat(None); d.go("wait 1800"); }),
    ("flat 7", |d| { mount(d); d.s.f.app.open_flat(None); d.go("wait 1800; key Space; wait 1800"); }),
    ("flat 4", |d| { block(d); d.s.f.app.open_flat(None); d.go("wait 500"); }),
    ("net 1", |d| { new(d); d.tool("net"); }),
    ("net 2", |d| { new(d); d.tool("net").go("click Table; wait 900"); d.hit(0.0, 0.0, 720.0).go("wait 300"); }),
    ("frame 1", |d| { d.a_table().go("wait 1500"); }),
    ("frame 2", |d| { d.a_table().hit(600.0, 0.0, 720.0).go("wait 900"); }),
    ("frame 3", |d| { d.a_table().hit(0.0, 0.0, 720.0).go("wait 300"); }),
    ("frame 4", |d| { d.a_table().go("key Enter; wait 900"); }),
    ("gusset 1", |d| { d.a_table().go("key Enter; wait 900").tool("gusset").go("wait 300"); }),
    ("gusset 2", |d| { d.a_table().go("key Enter; wait 900").tool("gusset").go("click All 12 corners; wait 1500"); }),
    ("endcap 1", |d| { d.a_table().go("key Enter; wait 900").tool("endcap").go("wait 1500"); }),
    ("cuts 2", |d| { d.a_table().go("key Enter; wait 900").tool("endcap").go("wait 900; key Enter; wait 900"); d.s.f.app.open_paper(); d.go("wait 1500"); }),
    ("cuts 1", |d| { d.a_table().go("key Enter; wait 900").tool("cutlist").go("wait 900"); }),
    ("fails 1", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 50; wait 400"); }),
    ("place 1", |d| { housing(d); d.go("key I; click A new part; wait 1500"); }),
    ("place 2", |d| { housing(d); d.go("key I; click A new part; wait 1500; key Shift S").hit(29.0, 0.0, 20.0).go("wait 1200"); }),
    ("place 3", |d| { housing(d); d.cover(); }),
    ("place 4", |d| { housing(d); d.cover(); let s = d.app().work().unwrap().part.steps[0].id; d.s.f.app.pick(crate::work::Sel::Step(s), false); d.go("wait 300"); }),
    ("place 5", |d| { housing(d); d.cover(); d.s.f.app.back_to_assembly(); d.s.f.app.dirty = true; d.go("wait 500"); }),
    ("fails 2", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 50; key Enter; wait 400"); }),
    ("paper view 1", |d| { new(d); d.draw_it(crate::walk_paper::SLANTED).go("click View A; wait 300"); }),
    ("paper view 2", |d| { new(d); d.draw_it(crate::walk_paper::SHAFT).go("click From the left; wait 300"); }),
    ("paper view 3", |d| { new(d); d.draw_it(crate::walk_paper::DISC).go("click View; wait 300"); }),
    ("paper view 4", |d| { new(d); d.draw_it(crate::walk_paper::DISC).go("click Section A-A; wait 300"); }),
    ("paper rules 1", |d| { new(d); d.draw_it(crate::walk_paper::DISC); d.s.f.app.paper_select(Some(crate::paper::On::Rules)); d.go("wait 300"); }),
    ("paper rules 2", |d| { new(d); d.draw_it(crate::walk_paper::DISC); d.s.f.app.paper_select(Some(crate::paper::On::Rules)); d.s.f.app.rules_begin(); d.go("wait 1000; click A3; wait 1000"); }),
];

fn walk(size: &'static str) {
    let mut d = Desk::new(&format!("cards-{size}"));
    d.go(&format!("size {size}"));
    let to = std::env::var("CARDS").ok();
    if to.is_some() {
        let look = std::env::var("LOOK").unwrap_or_default();
        d.go(if look.contains("dark") { "dark" } else { "light" });
        if look.contains("clear") { d.s.f.app.desktop_asks(crate::desktop::Asks { clear: true, dark: look.contains("dark"), ..Default::default() }); }
    }
    let mut bad = vec![];
    let only = std::env::var("ONLY").unwrap_or_default();
    for (name, setup) in CARDS.iter().filter(|c| c.0.starts_with(&only)) {
        // what cannot be done is named too, and the picture shows why
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup(&mut d))) { bad.push(format!("{size} {name}: {}", e.downcast_ref::<String>().map_or("it stopped", |s| s))); }
        d.go("wait 10");
        for w in d.s.cut() { bad.push(format!("{size} {name}: {w}")); }
        if let Some(to) = &to { d.go(&format!("shot {to}/{}.png", name.replace(' ', "-"))); }
        d.go("key Esc; key Esc; key Esc");
    }
    assert!(bad.is_empty(), "{} cards are not right:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn every_card_fits_a_large_window() { walk("1600x940"); }
#[test]
fn every_card_fits_a_laptop() { walk("1280x720"); }
#[test]
fn every_card_fits_the_smallest_window() { walk("960x540"); }
/// Only for looking: `CARDS=folder SIZE=1600x940 LOOK=dark ONLY=curve`.
#[test]
#[ignore]
fn pictures() { let s = std::env::var("SIZE").unwrap_or("1600x940".into()); walk(Box::leak(s.into_boxed_str())); }

/// Whoever asks for less motion sees no gliding: the view jumps, at most once for each thing that comes in. Only colours still fade, for a
/// quarter of a second.
#[test]
fn nothing_glides_when_it_should_not() {
    let glides = |calm: bool, l: &[usize]| {
        let mut d = Desk::new(&format!("calm-{calm}"));
        d.s.f.app.desktop_asks(crate::desktop::Asks { calm, ..Default::default() });
        d.go("light; wait 50");
        let mut bad = vec![];
        for i in l {
            let (name, setup) = &CARDS[*i];
            d.s.beats.clear();
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup(&mut d)));
            d.go("key Home; wait 10");
            let run = |f: &dyn Fn(&[(Option<app_stage::cam::Cam>, bool)]) -> bool| { let (mut n, mut most) = (0, 0); for w in d.s.beats.windows(2) { n = if f(w) { n + 1 } else { 0 }; most = most.max(n); } most };
            let (cam, more) = (run(&|w| w[0].0.is_some() && w[1].0.is_some() && w[0].0 != w[1].0), run(&|w| w[0].1 && w[1].1));
            if cam > 4 || more > 7 { bad.push(format!("{name}: the view moves {cam} times in a row, and {more} times something goes on")); }
            d.go("key Esc; key Esc; key Esc");
        }
        bad
    };
    // with motion it does glide, or this test sees nothing
    assert!(!glides(false, &[0, 1]).is_empty());
    let l: Vec<usize> = (0..CARDS.len()).collect();
    let bad = glides(true, &l);
    assert!(bad.is_empty(), "{} cards move:\n{}", bad.len(), bad.join("\n"));
}
