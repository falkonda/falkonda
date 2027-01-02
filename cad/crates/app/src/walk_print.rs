//! Getting a part ready for a 3D printer, the way somebody at the desk would, down to the file for the printer.
use crate::print::Page;
use crate::walk::Desk;
use app_print::Kind;

impl Desk {
    /// A block of 60 by 40 by 20, ready to be printed.
    fn printing(name: &str) -> Self { let mut d = Self::empty(name); d.go("click A box; key Enter; wait 300; click Print it; wait 500"); assert!(d.app().prints().is_some(), "{}", d.told()); d }
    fn page(&self) -> &Page { self.app().prints().expect("the page is open") }
    fn secs(&self) -> f64 { self.page().done.as_ref().unwrap().print.time }
}

/// Everything is worked out as soon as the page opens, and the part is as it was when it closes.
#[test]
fn a_block_is_ready_at_once() {
    let mut d = Desk::printing("print-block");
    let told = crate::print::report(d.app()).unwrap();
    for s in ["Filament", "Where the time goes", "Will it work?", "Which side down?", "Quality"] { assert!(d.says(s), "{s}: {told}"); }
    assert!(d.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans[0].text.starts_with("Started now, it is done "))));
    let r = &d.page().done.as_ref().unwrap().print;
    // 60 by 40 by 20 of which most is filling
    assert!((r.hi[2] - 20.0).abs() < 0.11 && r.vol > 9000.0 && r.vol < 25000.0, "{told}");
    assert!(told.contains("P1S, PETG"), "{told}");
    assert_eq!(d.app().print_ranked().len(), d.app().print_sides().unwrap().turns.len(), "all sides were tried");
    let had = std::sync::Arc::as_ptr(d.page().done.as_ref().unwrap());
    let cam = d.app().work().unwrap().scene.cam;
    d.go("key Esc; wait 600");
    assert!(d.app().prints().is_none());
    assert!(d.app().work().unwrap().bed.is_none() && d.app().work().unwrap().scene.cut.is_none());
    assert!(d.app().work().unwrap().scene.cam.yaw != cam.yaw, "the view of the part is back");
    d.go("click Print it");
    assert_eq!(std::sync::Arc::as_ptr(d.page().done.as_ref().unwrap()), had, "nothing is sliced twice");
}

/// Settings belong to the part: they can be undone, and the print follows them.
#[test]
fn settings_can_be_undone() {
    let mut d = Desk::printing("print-settings");
    let normal = d.secs();
    d.go("click Fine; wait 300");
    assert!(d.secs() > normal * 1.3, "{} {normal}", d.secs());
    d.go("key Ctrl Z; wait 300");
    assert!((d.secs() - normal).abs() < 1e-6);
    d.go("click Draft; wait 300");
    assert!(d.secs() < normal);
    d.go("move 100 600; wheel 3000; click Settings as at the start; wait 300");
    assert!((d.secs() - normal).abs() < 1e-6);
}

/// Another printer, and the file for it.
#[test]
fn the_file_for_the_printer() {
    let mut d = Desk::printing("print-file");
    assert!(d.says("Save for Bambu Studio") || d.says("Open in Bambu Studio"));
    d.go("click Bambu Lab P1S; click Prusa MK4S; wait 300");
    assert!(d.says("Send to the printer") && d.says("Save the G-code"), "{}", d.app().printer().name);
    let (a, b) = (d.home.join("a.gcode"), d.home.join("a.3mf"));
    d.go(&format!("print {}; print {}", a.display(), b.display()));
    let text = std::fs::read_to_string(&a).unwrap();
    assert_eq!(text.matches(";LAYER_CHANGE").count(), d.page().layers());
    assert!(text.contains("M862.3 P \"MK4S\""), "it asks whether this is the right printer");
    assert!(std::fs::read(&b).unwrap().starts_with(b"PK"));
    assert_eq!(d.app().print_name("gcode"), format!("{}-mk4s-petg.gcode", d.app().work().unwrap().part.name.to_lowercase().replace(' ', "-")));
    // the text beside the stage: a click on a line takes the nozzle there
    d.go("key G; wait 300; key Up; key Down");
    assert!(d.says("Save the file"));
    let n = d.page().layers();
    d.go("key Shift Down; key Shift Down; wait 100");
    assert_eq!(d.page().at, n - 22);
    d.go("key Esc");
    assert!(d.page().code.is_none());
}

/// Through the layers with keys, the scale and by itself, and a click on a strand.
#[test]
fn through_the_layers() {
    let mut d = Desk::printing("print-layers");
    let n = d.page().layers();
    assert_eq!((d.page().at, d.page().all), (n - 1, true));
    d.go("key Down; key Down");
    assert_eq!(d.page().at, n - 3);
    d.go("key Right; key Left");
    // the scale: from its middle down to the plate
    let r = d.s.f.ui.tree.n.iter().find(|e| e.key == app_ui::el::key("layers")).unwrap().r;
    d.go(&format!("drag {} {} 0 {}", r.x + 40.0, r.mid().y, r.h));
    assert_eq!(d.page().at, 0, "{r:?}");
    d.go("key Up; key Up; key Up");
    // a strand in the middle of the open layer
    let l = &d.page().done.as_ref().unwrap().print.layers[3];
    let s = l.steps.iter().find(|s| s.run.kind == Kind::Outer).unwrap();
    let (p, z) = (s.run.p[0].map(f64::from), l.z);
    let at = d.on(p[0], p[1], z);
    d.go(&format!("click {} {}", at.x, at.y));
    assert!(d.page().strand.is_some_and(|s| s.0 == 3), "{:?}", d.page().strand);
    for s in ["Outer wall", "Speed", "This layer"] { assert!(d.says(s), "{s}"); }
    d.go("key Esc");
    assert!(d.page().strand.is_none());
    d.go("key Space; wait 100000");
    assert!(d.page().play.is_none() && d.page().all);
    d.go("key L");
    assert!(d.page().plain);
}

/// The sides next to each other, another one down, turned on the plate, and all of it taken back.
#[test]
fn another_side_down() {
    let mut d = Desk::printing("print-sides");
    let was = d.app().print_turn().unwrap();
    d.go("key O; wait 600");
    assert!(d.says("Keep it like this"));
    d.go("key Right");
    assert!(d.says("Lay it down like this"));
    d.go("key Enter; wait 600");
    let now = d.app().print_turn().unwrap();
    assert!(d.page().compare.is_none() && now != was);
    // the ring: its grip a quarter further
    d.go("key R; wait 300");
    let g = d.page().ring_now(0.0).unwrap();
    let (a, b) = (g.at(-32.0), g.at(13.0));
    let (a, b) = (d.on(a.x, a.y, a.z), d.on(b.x, b.y, b.z));
    d.go(&format!("drag {} {} {} {}", a.x, a.y, b.x - a.x, b.y - a.y));
    assert!((d.app().print_doc().unwrap().turn - 45.0).abs() < 1e-6, "{}", d.app().print_doc().unwrap().turn);
    d.go("key Esc; key Ctrl Z; wait 300");
    assert_eq!(d.app().print_doc().unwrap().turn, 0.0, "one pull is one step");
    d.go("key Ctrl Z; wait 300");
    assert_eq!(d.app().print_turn().unwrap(), was);
}

/// A round at the bottom is told as what it is, also along a curved outline, and nothing is put below it.
#[test]
fn a_round_at_the_bottom() {
    let mut d = Desk::new("print-round");
    d.go("sample; wait 300; click Print it; wait 900");
    let told = crate::print::report(d.app()).unwrap();
    assert!(told.contains("The fillet at the bottom starts almost flat") && !told.contains("hangs out"), "{told}");
    assert_eq!(d.page().done.as_ref().unwrap().print.sum(Kind::Support).vol, 0.0);
    d.go("click Chamfer it instead; wait 1500");
    let told = crate::print::report(d.app()).unwrap();
    assert!(!told.contains("The fillet at the bottom") && told.contains("No overhang"), "{} {told}", d.told());
    d.go("key Ctrl Z; wait 1500");
    assert!(crate::print::report(d.app()).unwrap().contains("The fillet at the bottom"));
}

/// Two blocks apart, one of them red: printed one by one, side by side, in two colours and as copies.
fn two() -> Desk {
    let mut d = Desk::empty("print-two");
    d.go("click A box; key Enter; wait 300");
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Does, Move};
        let b = app_doc::names::Body { step: p.steps[p.steps.len() - 1].id, piece: 0 };
        p.add(Does::Move(Move { bodies: vec![b], x: app_doc::steps::Num::from(100.0), copy: true, ..Default::default() }));
        Ok(())
    }).unwrap();
    d.go("wait 600; click Print it; wait 600");
    d
}
#[test]
fn several_bodies_on_one_plate() {
    let mut d = two();
    let all = d.app().print_bodies();
    assert_eq!((all.len(), all.iter().filter(|b| b.2).count()), (2, 1), "{all:?}");
    let one = d.page().done.as_ref().unwrap().print.grams();
    d.go(&format!("click {}; wait 600", all[1].1.english()));
    let p = &d.page().done.as_ref().unwrap();
    assert!((p.print.grams() / one - 2.0).abs() < 0.05 && p.lies.len() == 2 && d.says("Side by side"), "{} {one}", p.print.grams());
    assert!(d.app().print_doc().unwrap().apart, "they do not touch, so each lies by itself");
    // the second one in red: on a plate beside the first one it is a change in every layer
    d.s.f.app.print_dye(&[all[1].0], Some(crate::spools::COLORS[3].1));
    d.go("wait 800");
    let p = d.page().done.as_ref().unwrap();
    assert!(p.print.swaps > 50 && p.print.inks.len() == 2, "{}", p.print.swaps);
    assert!(crate::print::report(d.app()).unwrap().contains("by hand"), "{}", crate::print::report(d.app()).unwrap());
    let (a, b) = (d.home.join("a.3mf"), d.home.join("b.gcode"));
    d.go(&format!("printer mk4s; print {}; print {}", a.display(), b.display()));
    assert!(std::fs::read_to_string(&b).unwrap().matches("M600").count() > 50);
    d.go("key Ctrl Z; key Ctrl Z; key Ctrl Z; wait 500");
    assert_eq!(d.page().done.as_ref().unwrap().lies.len(), 1, "every step can be undone");
}
#[test]
fn copies_as_many_as_fit() {
    let mut d = Desk::printing("print-copies");
    d.s.f.app.print_number("print copies", 4.0);
    d.s.f.app.settle();
    d.go("wait 500");
    assert_eq!(d.page().done.as_ref().unwrap().lies.len(), 4);
    d.s.f.app.print_number("print copies", 99.0);
    d.s.f.app.settle();
    d.go("wait 900");
    let told = crate::print::report(d.app()).unwrap();
    assert!(told.contains("of the 99 copies fit"), "{told}");
    let n = d.page().done.as_ref().unwrap().checks.iter().find_map(|c| if let Some(app_print::Fix::Copies(n)) = c.fix { Some(n) } else { None }).unwrap();
    d.go(&format!("click Print {n}; wait 900"));
    let told = crate::print::report(d.app()).unwrap();
    assert!(!told.contains("  x "), "{told}");
}
/// Places, heights, colours by height, seam and smooth tops, each from the page and back.
#[test]
fn places_heights_and_colours() {
    let mut d = Desk::printing("print-places");
    let was = d.page().done.as_ref().unwrap().print.grams();
    // the middle of its top
    d.s.f.app.print_placing(Some(app_doc::print::Here::Fill));
    d.go("wait 200");
    let (lo, hi) = { let p = &d.page().done.as_ref().unwrap().print; (p.lo, p.hi) };
    let at = d.on((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]);
    d.go(&format!("click {} {}; wait 600", at.x, at.y));
    let s = d.app().print_doc().unwrap().spots.clone();
    assert!(s.len() == 1 && (s[0].at[2] - 20.0).abs() < 0.1 && d.page().placing.is_none() && !d.page().plain, "{s:?} {}", d.told());
    assert!(d.page().done.as_ref().unwrap().print.grams() > was + 0.1, "{} {was}", d.page().done.as_ref().unwrap().print.grams());
    d.go("key Ctrl Z; wait 300");
    d.s.f.app.print_band();
    d.go("wait 300");
    let l = &d.page().done.as_ref().unwrap().print.layers;
    assert!(l.iter().filter(|l| (l.h - 0.1).abs() < 0.011).count() > 60, "{}", l.len());
    d.go("key Ctrl Z; wait 300");
    d.s.f.app.print_recolor();
    d.go("wait 500");
    let p = d.page().done.as_ref().unwrap();
    assert!(p.print.swaps == 1 && crate::print::report(d.app()).unwrap().contains("1 change of filament by hand"));
    // the way back to the start takes the numbers, not the colours
    d.s.f.app.print_band();
    d.go("wait 400; move 130 600; wheel 3000; wait 300; click Settings as at the start; wait 300");
    let q = d.app().print_doc().unwrap();
    assert!(q.bands.is_empty() && q.changes.len() == 1);
}
/// The letters of a name are many bodies of one step: one switch and one colour for all of them, or one by one.
#[test]
fn letters_go_together() {
    let mut d = Desk::empty("print-letters");
    d.go("code b=box(70,30,4); code t=text(\"FALK\",14).extrude(1.6).at(z=4); key Esc; key Esc; wait 600; click Print it; wait 600");
    let on = |d: &Desk| d.app().print_bodies().iter().filter(|b| b.2).count();
    assert!(on(&d) == 1 && d.app().print_bodies().len() == 5 && d.says("4 bodies"), "{}", d.told());
    d.go("click T; wait 600");
    assert!(on(&d) == 5 && !d.app().print_doc().unwrap().apart, "they stand on the plate of the sign");
    let l: Vec<_> = d.app().print_bodies().iter().skip(1).map(|b| b.0).collect();
    d.s.f.app.print_dye(&l, Some(crate::spools::COLORS[3].1));
    d.go("wait 800");
    let p = &d.page().done.as_ref().unwrap().print;
    assert!(p.inks.len() == 2 && p.swaps == 1, "red letters on top are one change, not one each: {}", p.swaps);
    d.go("click 4 bodies; wait 200; click T 3; wait 600");
    assert_eq!(on(&d), 4);
    d.go("key Ctrl Z; key Ctrl Z; key Ctrl Z; wait 600");
    assert_eq!(on(&d), 1, "each was one step to undo");
}
/// A test print: what it says is kept for this filament on this printer, and used from then on.
#[test]
fn a_test_print_sets_up_the_filament() {
    let mut d = Desk::printing("print-test");
    d.go("printer mk4s; wait 300; click Test prints; wait 800");
    for s in ["Nozzle temperature", "Pull back", "1. Print it", "Best floor, from below", "Use it from now on"] { assert!(d.says(s), "{s}"); }
    let high = d.page().done.as_ref().unwrap().print.height();
    assert!(high > 60.0, "{high}");
    d.s.f.app.print_number("print answer", 2.0);
    d.go("click Use it from now on; wait 300");
    let v = d.app().print_found("nozzle").unwrap();
    d.go("key Esc; wait 600");
    assert!(d.page().test.is_none() && (d.page().done.as_ref().unwrap().print.height() - 20.0).abs() < 0.11, "the part is back");
    let b = d.home.join("b.gcode");
    d.go(&format!("print {}", b.display()));
    assert!(std::fs::read_to_string(&b).unwrap().contains(&format!("M109 S{v}")));
    // another filament has to be asked itself
    d.go("filament pla; wait 300");
    assert!(d.app().print_found("nozzle").is_none());
    // a printer that only takes jobs from its own program
    d.go("printer p1s; wait 300; click Test prints; wait 500");
    assert!(d.says("Size of holes") && !d.says("Pull back"));
}
