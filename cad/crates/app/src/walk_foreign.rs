//! Files of other programs, from the dialog's answer to the report. A script plays the part of `cad-exchange` here, so that
//! every turn it can take is tried; the real one is tested where it lives, and by `it_works_with_the_real_one`.
use crate::app::Sheet;
use crate::walk::Desk;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PLATE: &str = include_str!("../tests/plate.cad");

/// A desk with a program beside it that does this.
fn desk(name: &str, does: &str) -> (Desk, PathBuf) {
    let mut d = Desk::new(name);
    let dir = d.app().homes.data.join("other");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plate.cad"), PLATE).unwrap();
    std::fs::write(dir.join("Part.f3d"), "not looked at").unwrap();
    let p = dir.join("cad-exchange");
    std::fs::write(&p, format!("#!/bin/sh\nhere='{}'\nsay() {{ printf \"$1\\n\"; }}\n{does}\n", dir.display())).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    d.s.f.app.helper = Some(p);
    (d, dir)
}
/// Lets time go by until something is so.
fn until(d: &mut Desk, what: &str, f: impl Fn(&Desk) -> bool) {
    let from = Instant::now();
    while !f(d) {
        assert!(from.elapsed() < Duration::from_secs(300), "it never came to this: {what}. {}", d.told());
        if let Some(o) = d.app().worker.wait(20) { d.s.f.app.got(o); }
        d.s.f.ahead += 50.0;
        d.s.f.tick();
        d.s.f.view();
    }
}
fn no_words_are_cut(d: &mut Desk, place: &str, button: &str) {
    // back to the first size at the end
    for s in ["1280x720", "960x540", "1600x940"] { let z = crate::shot::size_of(s).unwrap(); d.s.f.resize(z, 1.0); d.s.f.tick(); d.s.f.view(); let c = d.s.cut(); assert!(c.is_empty(), "{place} in {s}: {c:?}"); let b = d.s.place(button, 0).unwrap_or_else(|| panic!("{place} in {s}: no {button}")); assert!(b.bottom() + 6.0 <= z.h as f32 - 24.0, "{place} in {s}: {button} is cut off"); }
}
fn alive(pid: &Path) -> bool {
    std::fs::read_to_string(pid).is_ok_and(|p| if cfg!(target_os = "macos") { std::process::Command::new("kill").args(["-0", p.trim()]).output().is_ok_and(|o| o.status.success()) } else { Path::new("/proc").join(p.trim()).join("cwd").symlink_metadata().is_ok() })
}

const REPORT: &str = r#"say 'step\tsame\tPlate\t'; say 'step\tsolid\tCoil1\tCoils have no match here.'; say 'step\tsolid\tCoil2\tCoils have no match here.'; say 'step\tpiece\tRib1\tRibs have no match here.'; say 'step\tleft\tPoint1\tPoints for construction are not needed here.'; say 'note\t1 surface without a volume was left out.'; say 'done\tyes\t1 step can be edited, 1 came over as an exact piece, 2 came over as exact solids. The solid is the same as in the file.'"#;

#[test]
fn a_file_shows_how_far_it_is_and_what_became_of_it() {
    let (mut d, dir) = desk("foreign-open", &format!("say alive; say 'at\\t3\\t12\\tFillet of the outer rim'\nwhile [ ! -e \"$here/go\" ]; do say alive; sleep 0.05; done\ncp \"$here/plate.cad\" \"$3\"\n{REPORT}"));
    let from = dir.join("Part.f3d");
    d.s.f.app.open_path(from.clone());
    until(&mut d, "the window about it", |d| matches!(d.app().sheet, Some(Sheet::Coming)) && d.says("3 of 12"));
    assert!(d.says("Opening Part.f3d") && d.says("Fillet of the outer rim"));
    no_words_are_cut(&mut d, "progress", "Stop");
    std::fs::write(dir.join("go"), "").unwrap();
    until(&mut d, "the report", |d| matches!(d.app().sheet, Some(Sheet::Came)));
    d.s.rest().unwrap();
    assert!(d.says("What became of Part.f3d") && d.says("Coil1, Coil2") && d.says("Coils have no match here."));
    assert!(d.says("Rib1") && d.says("Came as a finished piece: the steps before it can still be edited"));
    no_words_are_cut(&mut d, "report", "Good");
    d.go("click Good");
    assert!(d.app().sheet.is_none() && (d.volume() - 5000.0).abs() < 1e-3, "{}", d.volume());
    // it is a project of its own now, and the file is what it was
    d.go("wait 5000");
    let p = d.app().file.path.clone().expect("it was never saved");
    assert!(p.extension().is_some_and(|e| e == "cad") && p != from);
    assert_eq!(std::fs::read_to_string(from).unwrap(), "not looked at");
    assert_eq!(std::fs::read_dir(d.app().homes.data.join("between")).unwrap().count(), 0);
    d.s.f.app.show_came();
    assert!(matches!(d.app().sheet, Some(Sheet::Came)));
}

#[test]
fn a_good_file_opens_without_a_question() {
    let (mut d, dir) = desk("foreign-good", "cp \"$here/plate.cad\" \"$3\"; say 'step\\tsame\\tPlate\\t'; say 'done\\tyes\\tAll 1 step can be edited.'");
    // looked for all the time, because the message goes away by itself
    d.s.f.app.open_path(dir.join("Part.f3d"));
    until(&mut d, "the message", |d| d.told() == "All 1 step can be edited.");
    d.s.rest().unwrap();
    assert!(d.app().sheet.is_none());
    assert!((d.volume() - 5000.0).abs() < 1e-3);
}

/// A large file has more to tell than fits: the list scrolls, the button stays.
#[test]
fn a_long_report_stays_inside_the_window() {
    let (mut d, dir) = desk("foreign-long", "cp \"$here/plate.cad\" \"$3\"; i=0; while [ $i -lt 40 ]; do say \"step\\tsolid\\tStep$i\\tReason number $i.\"; i=$((i+1)); done; say 'done\\tno\\tNo step can be edited.'");
    d.go(&format!("open {}", dir.join("Part.f3d").display()));
    assert!(matches!(d.app().sheet, Some(Sheet::Came)));
    no_words_are_cut(&mut d, "long report", "Good");
    assert!(!d.says("Reason number 39."));
    d.go("move 800 470; wheel 9000");
    assert!(d.says("Reason number 39."), "it does not scroll");
}

#[test]
fn reading_can_be_stopped() {
    for how in ["click Stop", "key Esc"] {
        let (mut d, dir) = desk(if how == "key Esc" { "foreign-esc" } else { "foreign-stop" }, "echo $$ > \"$here/pid\"\nwhile :; do say alive; sleep 0.05; done");
        d.s.f.app.open_path(dir.join("Part.f3d"));
        until(&mut d, "the window about it", |d| matches!(d.app().sheet, Some(Sheet::Coming)));
        let pid = dir.join("pid");
        assert!(alive(&pid));
        d.go(how);
        until(&mut d, "the end of the other program", |_| !alive(&pid));
        assert!(d.app().coming.is_none() && d.app().sheet.is_none() && d.app().works.is_empty() && d.told() == "Part.f3d was not opened", "{how}: {}", d.told());
    }
}

#[test]
fn it_says_why_a_file_does_not_open() {
    let (mut d, dir) = desk("foreign-bad", "echo 'a first line' >&2; echo 'This is not a part file.' >&2; exit 1");
    let open = format!("open {}", dir.join("Part.f3d").display());
    d.go(&open);
    assert_eq!(d.told(), "Part.f3d cannot be opened: This is not a part file");
    d.s.f.app.helper = Some(dir.join("nothing"));
    d.go(&open);
    assert!(d.told().starts_with("Part.f3d cannot be opened: the program cad-exchange is missing"), "{}", d.told());
    assert!(d.app().works.is_empty() && d.app().coming.is_none());
}

#[test]
fn a_part_goes_out_to_other_programs() {
    let (mut d, dir) = desk("foreign-out", "[ \"$1 $2\" = 'save solidworks' ] && cp \"$3\" \"$4\" && say 'note\\tHole1 became one exact solid.'; say 'done\\tyes\\tIt holds the exact shape.'");
    d.go(&format!("open {}", dir.join("plate.cad").display()));
    d.go("key Ctrl E");
    for w in ["Fusion 360", "SolidWorks"] { d.go(&format!("click {w}")); let o = crate::foreign::OTHERS.into_iter().find(|o| o.name == w).unwrap(); assert!(d.says(o.keeps().english()) && d.says(o.untried().english()) && d.says("Save file"), "{w}"); no_words_are_cut(&mut d, w, "Save file"); }
    let to = dir.join("Plate.sldprt");
    d.s.f.app.write_export(to.clone());
    d.s.rest().unwrap();
    assert!(d.says("Plate.sldprt is saved") && d.says("It holds the exact shape. Hole1 became one exact solid."));
    assert!(std::fs::read_to_string(&to).unwrap().starts_with("(cad-project"));
    no_words_are_cut(&mut d, "what did not come along", "Good");
    d.go("click Good");
    assert!(d.app().sheet.is_none());
}

#[test]
fn assemblies_go_the_same_way() {
    for (end, name) in [("f3z", "Fusion 360"), ("sldasm", "SolidWorks"), ("f3d", "Fusion 360"), ("sldprt", "SolidWorks")] { assert_eq!(crate::foreign::other(end).map(|o| o.name), Some(name), "{end}"); }
    let (mut d, dir) = desk("foreign-whole", "cp \"$here/plate.cad\" \"$3\"\nsay 'step\\tsame\\tScrew\\t'; say 'step\\tsolid\\tThread1\\tNo match here.\\tScrew M3'; say 'step\\tsolid\\tThread1\\tNo match here.\\tScrew M4'; say 'done\\tyes\\tBoth components stand in their places.'");
    let from = dir.join("Part.F3Z");
    std::fs::write(&from, "not looked at").unwrap();
    d.s.f.app.open_path(from);
    until(&mut d, "the assembly", |d| d.app().file.name == "Plate" && d.app().work().is_some() && matches!(d.app().sheet, Some(Sheet::Came)));
    d.s.rest().unwrap();
    assert!(d.says("Both components stand in their places.") && d.says("Screw M3") && d.says("Screw M4"));
    no_words_are_cut(&mut d, "report of an assembly", "Good");
}

/// An assembly of Fusion that is opened while an assembly is open stands in it as one piece, and its parts are parts of the project.
#[test]
fn an_assembly_goes_into_the_open_one() {
    use app_doc::assembly::{Assembly, Comp, Of};
    use app_doc::file::{Project, What};
    let (mut d, dir) = desk("foreign-into", "cp \"$here/whole.cad\" \"$3\"\nsay 'done\\tyes\\tBoth components stand in their places.'");
    let mut q = Project::read(PLATE).unwrap();
    let plate = q.items[0].id;
    let mut whole = Assembly::new("Whole");
    for x in [0.0, 200.0] { whole.insert("Plate", Comp { of: Of::Part(plate), ..Comp::default() }, app_doc::app_joint::Place::shift(x, 0.0, 0.0)); }
    q.add(What::Assembly(whole));
    std::fs::write(dir.join("whole.cad"), q.write()).unwrap();
    // by itself it opens as the assembly
    let from = dir.join("Part.f3z");
    std::fs::write(&from, "not looked at").unwrap();
    d.s.f.app.open_path(from.clone());
    until(&mut d, "the assembly by itself", |d| d.app().asm().is_some_and(|a| a.doc.mech.components().len() == 2));
    d.s.rest().unwrap();
    // and into another one
    d.s.f.app.new_assembly(None);
    d.s.rest().unwrap();
    let before = d.app().works.len();
    d.s.f.app.open_path(from);
    until(&mut d, "the assembly in the other one", |d| d.app().asm().is_some_and(|a| a.doc.mech.components().len() == 1));
    d.s.rest().unwrap();
    assert_eq!(d.app().works.len(), before + 2);
    let Some(Of::Assembly(id)) = d.app().asm().and_then(|a| a.doc.comps.values().next()).map(|c| c.of.clone()) else { panic!("it is one piece") };
    let w = d.app().works.iter().find(|w| w.id == id).unwrap();
    let parts: Vec<u32> = w.asm.as_ref().unwrap().doc.comps.values().filter_map(|c| if let Of::Part(p) = c.of { Some(p) } else { None }).collect();
    assert!(parts.len() == 2 && parts[0] == parts[1] && parts[0] != plate && d.app().works.iter().any(|w| w.id == parts[0]), "{parts:?}");
}

/// A body is painted, goes back with one step, and is like its material again on request.
#[test]
fn a_body_has_a_colour_of_its_own() {
    let (mut d, dir) = desk("foreign-colour", "exit 1");
    d.go(&format!("open {}", dir.join("plate.cad").display()));
    let b = d.app().work().unwrap().shown[0].solid.id;
    // the only body of a part shows its colour without being picked
    d.go("wait 200");
    assert!(d.app().work().unwrap().sel.is_empty() && d.says("Appearance"));
    let color = |d: &Desk| d.app().work().unwrap().part.look(b).color;
    let coat = |d: &Desk| crate::work::coat(&d.app().work().unwrap().part, b);
    let plain = coat(&d);
    assert!(d.says("As the material") && color(&d).is_empty());
    d.go("click As the material; wait 200");
    assert!(d.says("Colour") && d.says("Anodised aluminium") && d.says("Done"));
    for s in ["1280x720", "960x540", "1600x940"] {
        let z = crate::shot::size_of(s).unwrap();
        d.s.f.resize(z, 1.0);
        d.s.f.tick();
        d.s.f.view();
        assert!(d.s.cut().is_empty(), "{s}: {:?}", d.s.cut());
        let r = d.s.place("Done", 0).unwrap_or_else(|| panic!("{s}: no Done"));
        assert!(r.bottom() + 6.0 <= z.h as f32, "Done is cut off in {s}");
    }
    let red = app_doc::Wear::Paint([0xc8, 0x37, 0x2d]);
    d.s.f.app.wear(Some(red));
    d.go("wait 200; click Done; wait 200");
    assert_eq!(color(&d), "#c8372d");
    assert!(d.says("Red") && !d.says("Done") && coat(&d) != plain && d.app().work().unwrap().scene.items.iter().any(|i| i.surface == coat(&d)));
    d.go("key Ctrl Z; wait 200");
    assert!(color(&d).is_empty() && coat(&d) == plain);
    // one that came with a file is not in the list, and is shown all the same
    d.s.f.app.wear(Some(app_doc::Wear::Paint([0x12, 0xab, 0x56])));
    d.go("wait 200");
    assert!(d.says("#12AB56"));
    d.go("click #12AB56; wait 200; click As the material; wait 200");
    assert!(color(&d).is_empty());
}

/// With the program that is really beside this one: `CAD_EXCHANGE=… cargo test -p app -- --ignored real_one`.
#[test]
#[ignore = "needs cad-exchange, which takes long to compile"]
fn it_works_with_the_real_one() {
    let mut d = Desk::new("foreign-real");
    let dir = d.app().homes.data.join("other");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plate.cad"), PLATE).unwrap();
    d.go(&format!("open {}", dir.join("plate.cad").display()));
    let was = d.volume();
    for (way, end) in [("Fusion 360", "f3d"), ("SolidWorks", "sldprt")] {
        let to = dir.join(format!("Out.{end}"));
        d.go(&format!("key Ctrl E; click {way}"));
        d.s.f.app.write_export(to.clone());
        d.s.rest().unwrap();
        assert!(to.is_file(), "{way}: {}", d.told());
        d.go(&format!("key Esc; open {}", to.display()));
        assert!((d.volume() - was).abs() < 1e-6 * was, "{way}: {} after {was}", d.volume());
        assert!(d.app().file.name == "Out" && d.app().came.as_ref().is_some_and(|c| c.exact), "{way}: {}", d.told());
    }
}

/// The shapes alone come first, and the steps when somebody lets them.
const TWICE: &str = "sed 's/Plate/Shape/g' \"$here/plate.cad\" > \"$3.first\"; say \"first\\t$3.first\"\nwhile [ ! -e \"$here/go\" ]; do say alive; sleep 0.05; done\ncp \"$here/plate.cad\" \"$3\"; say 'step\\tsame\\tPlate\\t'; say 'done\\tyes\\tAll 1 step can be edited.'";
fn early(name: &str, does: &str) -> (Desk, PathBuf) {
    let (mut d, dir) = desk(name, does);
    d.s.f.app.open_path(dir.join("Part.f3d"));
    until(&mut d, "the shapes", |d| d.app().file.glance.is_some() && d.app().work().is_some_and(|w| !w.shown.is_empty()));
    assert!(d.app().sheet.is_none() && d.app().file.path.is_none());
    (d, dir)
}
#[test]
fn the_shapes_show_before_the_steps_are_there() {
    let (mut d, dir) = early("foreign-early", &TWICE.replace("s/Plate/Shape/g", "s/Outline/Solid/g"));
    d.s.f.app.work_mut().unwrap().scene.cam.yaw = 0.25;
    d.s.f.app.work_mut().unwrap().own_view = false;
    until(&mut d, "words about the wait", |d| d.app().longest().is_some_and(|l| l.0 == "Working out the steps of Part.f3d"));
    std::fs::write(dir.join("go"), "").unwrap();
    until(&mut d, "the steps", |d| d.app().file.glance.is_none() && d.app().came.is_some());
    d.go("wait 5000");
    assert!((d.volume() - 5000.0).abs() < 1e-3 && d.app().sheet.is_none() && d.app().coming.is_none());
    assert_eq!(d.app().work().unwrap().scene.cam.yaw, 0.25, "the view was turned back");
    assert!(d.app().file.path.is_some(), "it was never saved");
    assert_eq!(std::fs::read_dir(d.app().homes.data.join("between")).unwrap().count(), 0);
}
#[test]
fn steps_never_replace_what_somebody_changed() {
    for keep in [true, false] {
        let (mut d, dir) = early(if keep { "foreign-mine" } else { "foreign-theirs" }, TWICE);
        d.s.f.app.alter(|p| p.material = "steel".into());
        std::fs::write(dir.join("go"), "").unwrap();
        until(&mut d, "the question", |d| matches!(d.app().sheet, Some(Sheet::Ask(_))));
        d.s.rest().unwrap();
        assert!(d.says("The steps of Part.f3d are ready"));
        d.go(if keep { "click Keep mine" } else { "click Open with steps" });
        assert_eq!(d.app().work().unwrap().part.material == "steel", keep);
        d.go("wait 5000");
        assert_eq!(std::fs::read_dir(d.app().homes.projects()).unwrap().count(), if keep { 1 } else { 2 });
    }
}
#[test]
fn shapes_stay_when_the_steps_cannot_be_read() {
    let (mut d, dir) = early("foreign-half", "cp \"$here/plate.cad\" \"$3.first\"; say \"first\\t$3.first\"\nwhile [ ! -e \"$here/go\" ]; do say alive; sleep 0.05; done\necho 'It broke.' >&2; exit 1");
    std::fs::write(dir.join("go"), "").unwrap();
    until(&mut d, "the end", |d| d.told().contains("Its steps cannot be read: It broke"));
    assert!((d.volume() - 5000.0).abs() < 1e-3 && d.app().coming.is_none());
}
#[test]
fn another_project_ends_the_wait_for_the_steps() {
    let (mut d, dir) = early("foreign-other", TWICE);
    d.s.f.app.open_path(dir.join("plate.cad"));
    until(&mut d, "the end", |d| d.app().coming.is_none());
    std::fs::write(dir.join("go"), "").unwrap();
    d.go("wait 2000");
    assert!(d.app().came.is_none() && d.app().sheet.is_none());
}

#[test]
fn files_that_only_have_shapes_open_and_a_drawing_goes_into_a_sketch() {
    // every kind of file that can be read leads to the other program, whoever wrote its ending in capitals
    for end in ["FCStd", "igs", "IGES", "3dm", "x_t", "x_b", "sat", "sab"] {
        let (mut d, dir) = desk(&format!("foreign-kinds-{end}"), "cp \"$here/plate.cad\" \"$3\"; say 'done\\tyes\\tThe solid came as it is.'");
        let p = dir.join(format!("Part.{end}"));
        std::fs::write(&p, "x").unwrap();
        d.s.f.app.open_path(p);
        until(&mut d, "the part", |d| d.app().coming.is_none() && d.app().work().is_some());
        d.go("wait 200");
        assert!((d.volume() - 5000.0).abs() < 1e-3 && d.told().contains("The solid came"), "{end}: {}", d.told());
    }
    // a drawing alone
    let lines = "0\\nSECTION\\n2\\nENTITIES\\n0\\nLINE\\n10\\n0\\n20\\n0\\n11\\n40\\n21\\n0\\n0\\nCIRCLE\\n10\\n10\\n20\\n10\\n40\\n5\\n0\\nENDSEC\\n0\\nEOF\\n";
    let (mut d, dir) = desk("foreign-dwg", &format!("printf '{lines}' > \"$3.dxf\"; say \"drawing\\t$3.dxf\"; say 'done\\tyes\\tIt is a drawing.'"));
    let p = dir.join("plan.dwg");
    std::fs::write(&p, "x").unwrap();
    d.s.f.app.open_path(p.clone());
    until(&mut d, "the drawing on the screen", |d| d.says("Put it in"));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // and a program that gives up says why
    let (mut d, _) = desk("foreign-dwg-bad", "echo 'this drawing is locked with a password.' >&2; exit 1");
    d.s.f.app.open_path(p);
    until(&mut d, "the sentence", |d| d.told().contains("plan.dwg cannot be opened: this drawing is locked with a password"));
}
