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
