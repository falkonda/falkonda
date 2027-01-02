//! Getting a part ready for a milling machine, the way somebody at the desk would, down to the files for it.
use crate::mill::Page;
use crate::walk::Desk;
use app_doc::mill::{Held, Mill, Sides, Zero};
use app_mill::{Grade, Hold};

impl Desk {
    /// A block of 60 by 40 by 20, ready to be milled.
    fn milling(name: &str) -> Self { let mut d = Self::empty(name); d.go("click A box; key Enter; wait 300; click Mill it; wait 500"); assert!(d.app().mills().is_some(), "{}", d.told()); d }
    fn mill(&self) -> &Page { self.app().mills().expect("the page is open") }
    fn cuts(&self) -> &crate::mill::Done { self.mill().done.as_ref().expect("it is planned") }
    fn asked(&self) -> &Mill { self.app().mill_doc().unwrap() }
    fn told_all(&self) -> String { crate::mill::report(self.app()).unwrap() }
}

/// Everything is worked out as soon as the page opens, and the part is as it was when it closes.
#[test]
fn a_block_is_milled_at_once() {
    let mut d = Desk::milling("mill-block");
    let told = d.told_all();
    for s in ["Machine", "Hold it", "Tools", "Will it work?", "Which side up?", "Save the G-code"] { assert!(d.says(s), "{s}: {told}"); }
    assert!(told.contains("Nobody has milled"), "{told}");
    assert!(!d.cuts().bad() && !d.cuts().film.ways.is_empty(), "{told}");
    assert_eq!(*d.asked(), Mill::default(), "looking changes nothing");
    let had = std::sync::Arc::as_ptr(d.mill().done.as_ref().unwrap());
    d.go("key Esc; wait 600");
    let cam = d.app().work().unwrap().scene.cam;
    assert!(d.app().mills().is_none());
    assert!(d.app().work().unwrap().bed.is_none() && d.app().work().unwrap().scene.cut.is_none());
    d.go("click Mill it; wait 300");
    assert_eq!(std::sync::Arc::as_ptr(d.mill().done.as_ref().unwrap()), had, "nothing is planned twice");
    d.go("drag 800 450 200 60; wait 100; key Esc; wait 600");
    let now = d.app().work().unwrap().scene.cam;
    assert!((now.yaw - cam.yaw).abs() < 1e-6 && (now.pitch - cam.pitch).abs() < 1e-6, "the view of the part is back");
}

/// Settings belong to the part: they can be undone, and the plan follows them.
#[test]
fn how_it_is_held_can_be_undone() {
    let mut d = Desk::milling("mill-settings");
    let normal = d.cuts().plan().secs();
    let board = d.cuts().plan().hold == Hold::Board;
    d.go(&format!("click {}; wait 300", if board { "Vise" } else { "Plate" }));
    assert_eq!(d.asked().held, if board { Held::Vise } else { Held::Plate });
    assert!((d.cuts().plan().hold == Hold::Board) != board, "{}", d.told_all());
    d.go("key Ctrl Z; wait 300");
    assert_eq!(*d.asked(), Mill::default());
    assert!((d.cuts().plan().secs() - normal).abs() < 1e-6);
    let two = d.cuts().plan().sides.len() > 1;
    d.go(&format!("click {}; wait 300", if two { "One side" } else { "Both sides" }));
    assert_eq!(d.asked().sides, if two { Sides::One } else { Sides::Both });
    assert_eq!(d.cuts().plan().sides.len() > 1, !two, "{}", d.told_all());
    d.go("move 100 600; wheel 3000; click Middle; click Underneath; wait 300");
    assert_eq!((d.asked().zero, d.asked().table), (Zero::Middle, true));
    d.go("click Settings as at the start; wait 300");
    assert_eq!(*d.asked(), Mill::default());
}

/// Another machine and material, and the files for it.
#[test]
fn the_files_for_the_machine() {
    let mut d = Desk::milling("mill-files");
    d.go("machine haas; stuff steel; wait 300");
    let slow = d.cuts().plan().secs();
    d.go("stuff alu; wait 300");
    assert!(d.cuts().plan().secs() < slow, "steel takes longer");
    let to = d.home.join("out.nc");
    d.go(&format!("mill {}", to.display()));
    let l = d.app().mill_files(&to);
    assert_eq!(l.len(), d.cuts().work.files.len() + 1);
    for (p, t) in &l { assert_eq!(std::fs::read_to_string(p).unwrap(), *t, "{}", p.display()); }
    assert!(l.last().unwrap().0.ends_with("out-setup.txt") && l.last().unwrap().1.contains("Nobody has milled"));
    assert!(l[0].1.contains("TRY IT IN THE AIR FIRST"), "{}", &l[0].1[..300]);
    // the text beside the stage: a click on a line takes the tool there
    d.go("key G; wait 300");
    assert!(d.mill().code.is_some());
    for _ in 0..40 { d.go("key Up"); }
    d.go("key Right; key Right; wait 100");
    let (l, c) = (d.app().mill_line().expect("a line runs"), d.mill().code.as_ref().unwrap());
    assert!(l.0 == 0 && c.file == 0 && l.1 < c.text.len(), "the text follows to the first file");
    d.go("key Esc");
    assert!(d.mill().code.is_none() && d.app().mills().is_some());
}

/// Through the film with keys, the scale and by itself.
#[test]
fn through_the_film() {
    let mut d = Desk::milling("mill-film");
    assert!(d.mill().end);
    let all = d.cuts().film.secs();
    let r = d.s.f.ui.tree.n.iter().find(|e| e.key == app_ui::el::key("mill-scale")).unwrap().r;
    d.go(&format!("drag {} {} {} 0; wait 100", r.x + r.w - 12.0, r.mid().y, -r.w * 0.5));
    let half = d.app().mills().map(|p| d.cuts().share(p.t)).unwrap();
    assert!((half - 0.5).abs() < 0.03 && !d.mill().end, "{half}");
    d.go(&format!("drag {} {} {} 0; wait 100", r.mid().x, r.mid().y, -r.w));
    assert!(d.mill().t < all * 0.01, "{}", d.mill().t);
    let was = d.mill().t;
    d.go("key Right; key Shift Right");
    assert!(d.mill().t > was);
    for _ in 0..d.cuts().film.scenes.len() + 2 { d.go("key Down"); }
    assert!(d.mill().end || d.mill().t > all * 0.99);
    d.go("key Space; wait 100000");
    assert!(!d.mill().play && d.mill().end);
    let was = d.mill().ways;
    d.go("key W");
    assert!(d.mill().ways != was);
}

/// A step that is left out leaves its material, and that is told; its numbers can be changed.
#[test]
fn a_step_left_out_is_told() {
    let mut d = Desk::milling("mill-steps");
    let id = d.cuts().plan().sides[0].ops[0].id.clone();
    let name = d.cuts().plan().sides[0].ops[0].step.name().english().to_owned();
    let had = d.cuts().plan().secs();
    d.s.f.app.mill_step_on(&id);
    d.go("wait 300");
    assert!(d.cuts().plan().secs() < had && d.says("left out"), "{}", d.told_all());
    assert!(d.cuts().work.checks.iter().any(|c| c.grade != Grade::Good), "{}", d.told_all());
    d.go("key Ctrl Z; wait 300");
    assert!((d.cuts().plan().secs() - had).abs() < 1e-6);
    d.go(&format!("click {name}; wait 300; click Change its numbers; wait 300"));
    assert!(d.mill().tool.is_some() && d.says("Spindle speed"));
}

/// Every setting to its ends and back, one after the other and quickly: no crash, always a plan that belongs to what is asked.
#[test]
fn no_mercy() {
    let mut d = Desk::milling("mill-hard");
    let keys = ["mill around", "mill above", "mill below", "mill grip", "mill leave", "mill ridge", "mill hurry", "mill spindle"];
    for k in keys { for v in [1e9, 0.0] { d.s.f.app.mill_number(k, v); d.s.f.app.settle(); } d.go("wait 100"); assert!(d.mill().exact(), "{k}: {}", d.told()); }
    let tools: Vec<String> = d.cuts().tools.iter().map(|t| t.id()).collect();
    for t in tools { d.s.f.app.mill_tool_open(&t); for k in ["mill t turns", "mill t feed", "mill t deep"] { for v in [1e9, 0.0001] { d.s.f.app.mill_number(k, v); d.s.f.app.settle(); } } d.go("wait 100"); assert!(d.mill().exact(), "{t}: {}", d.told()); }
    d.s.f.app.mill_reset();
    for (m, s) in app_mill::machines().zip(["alu", "wood", "inox", "ti", "steel", "plastic", "fibre"]) { d.go(&format!("machine {}; stuff {s}", m.id)); assert!(d.mill().exact()); }
    // asked anew before the last one is ready
    for i in 0..20 { d.s.f.app.mill_put(|p| p.around = f64::from(i)); d.s.f.app.mill_play(); d.s.f.app.mill_go(f64::from(i) * 10.0); }
    d.go("wait 300; key Esc; key Esc; key Esc; wait 100");
    d.go("click Mill it; wait 300");
    assert!(d.mill().exact());
}
