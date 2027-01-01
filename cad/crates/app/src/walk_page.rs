//! A design for somebody without this program: what goes into the page for the browser, the notes pinned to a place, and whether the page
//! in a real browser looks like the stage of the window.
#[path = "../../app-page/tests/browser/mod.rs"]
mod browser;
use crate::walk::Desk;
use app_page::pack::{Model, On};
use std::path::{Path, PathBuf};

fn at(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("cad-page-{}-{name}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
fn choose(d: &mut Desk) { d.go("click Export; wait 200; click Somebody without this program; wait 1500"); }
fn save(d: &mut Desk, to: &Path) -> Model { d.go(&format!("write {}; wait 1500", to.display())); inside(&std::fs::read_to_string(to).unwrap_or_else(|e| panic!("{e}: {}", d.told()))) }
/// What the page holds, taken out of it as the browser does.
fn inside(t: &str) -> Model {
    let b = t.split("id=\"design\">").nth(1).unwrap().split('<').next().unwrap();
    let mut o = vec![];
    let (mut n, mut k) = (0u32, 0);
    for c in b.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => break }; n = n << 6 | u32::from(v); k += 6; if k >= 8 { k -= 8; o.push((n >> k) as u8); n &= (1 << k) - 1; } }
    Model::read(&miniz_oxide::inflate::decompress_to_vec_zlib(&o).unwrap()).unwrap()
}
fn barrier(d: &mut Desk) {
    // a copy, so that the example stays as it is
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/barrier");
    std::fs::create_dir_all(&d.home).unwrap();
    for f in ["barrier.cad", "barrier.kicad_pcb", "barrier.kicad_pro", "barrier.kicad_sch"] { std::fs::copy(from.join(f), d.home.join(f)).unwrap(); }
    d.s.f.app.open_path(d.home.join("barrier.cad"));
    d.s.rest().unwrap();
    d.go("wait 1500");
}

#[test]
fn only_what_is_shown_goes_into_the_page() {
    let mut d = Desk::new("page-hidden");
    barrier(&mut d);
    let dir = at("hidden");
    choose(&mut d);
    assert!(d.says("Exact") && d.says("Parts") && d.app().export.as_ref().is_some());
    let m = save(&mut d, &dir.join("all.html"));
    assert_eq!((m.title.as_str(), m.exact, m.parts(), m.stands.len()), ("Barrier", true, 3, 3));
    assert!(["Post", "Arm", "Board"].iter().all(|n| m.stands.iter().any(|s| s.name == *n)));
    // the board is the real one, in all its colours
    let board = m.stands.iter().find(|s| s.name == "Board").unwrap();
    assert!(m.forms[board.form as usize].faces.iter().map(|f| f.look).collect::<std::collections::BTreeSet<_>>().len() > 5);
    assert!(!m.joints.is_empty() && m.forms.iter().any(|f| f.faces.iter().any(|f| matches!(f.on, On::Flat { .. }))));
    // hidden is gone, by name, shape and joint
    let arm = d.app().asm().unwrap().doc.mech.components().iter().find(|c| c.name == "Arm").unwrap().id;
    d.s.f.app.asm_edit(|a| { a.comps.get_mut(&arm.number()).unwrap().hide = true; a.remarks.push(app_doc::remark::Remark::new(arm.number(), kern_math::Vec3::ZERO, kern_math::Vec3::Z, "Secret")); Ok(()) });
    d.go("wait 500");
    choose(&mut d);
    let m = save(&mut d, &dir.join("less.html"));
    assert_eq!((m.parts(), m.notes.len()), (2, 0));
    let t = String::from_utf8_lossy(&m.write()).into_owned();
    assert!(!t.contains("Arm") && !t.contains("Secret") && t.contains("Post"), "{}", m.joints);
}

#[test]
fn the_rounded_one_has_no_sizes_and_no_names() {
    let mut d = Desk::new("page-rounded");
    barrier(&mut d);
    let dir = at("rounded");
    choose(&mut d);
    d.go("click Rounded; wait 1500");
    assert!(d.says("File size") || d.says("File"));
    d.go("click Names and materials; wait 1500");
    let m = save(&mut d, &dir.join("rounded.html"));
    assert!(!m.exact && m.title.is_empty() && m.groups.is_empty());
    assert!(m.forms.iter().all(|f| f.faces.iter().all(|f| f.on == On::Free && f.area == 0.0) && f.edges.iter().all(|e| e.len == 0.0)));
    assert!(m.stands.iter().enumerate().all(|(i, s)| s.name == format!("Part {}", i + 1) && s.stuff.is_empty() && s.grams == 0.0), "{:?}", m.stands[0]);
    let t = String::from_utf8_lossy(&m.write()).into_owned();
    assert!(["Post", "Arm", "Board", "Barrier"].iter().all(|n| !t.contains(n)), "{}", m.joints);
    // every place lies on a grid that is as coarse as the sheet says
    assert!(m.forms.iter().all(|f| f.grid > 0.2));
}

#[test]
fn a_note_stays_at_its_place() {
    let mut d = Desk::new("page-notes");
    d.go("home; click New project; key Enter").tool("block").go("type 12; key Tab; type 60; key Tab; type 40; key Enter");
    d.tool("remark").hit(10.0, 5.0, 12.0).go("wait 200; type Glue this side; key Enter; wait 200");
    let l = d.app().work().unwrap().remarks().to_vec();
    assert_eq!((l.len(), l[0].words.as_str(), l[0].on), (1, "Glue this side", 0));
    assert!((l[0].at() - kern_math::Vec3::new(10.0, 5.0, 12.0)).norm() < 0.1 && l[0].out().z > 0.999, "{:?}", l[0]);
    // one without words leaves nothing behind
    d.hit(-20.0, -10.0, 12.0).go("wait 200; key Enter; wait 200");
    assert_eq!(d.app().work().unwrap().remarks().len(), 1);
    // other words, then back and again
    d.hit(10.0, 5.0, 12.0).go("wait 200");
    assert_eq!(d.app().work().unwrap().remarks().len(), 1, "a click on a note picks it");
    d.hit(-20.0, 10.0, 12.0).go("wait 200; type Second; key Enter; wait 200; key Ctrl Z; wait 300");
    assert_eq!(d.app().work().unwrap().remarks().len(), 1);
    d.go("key Ctrl Y; wait 300");
    assert_eq!(d.app().work().unwrap().remarks().len(), 2);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // the block gets thicker, and the note lies on it again
    d.s.f.app.alter(|p| { let id = p.steps[0].id; p.set_text(&app_doc::part::At::Step(id, app_doc::steps::Key::new("h")), "16").unwrap(); });
    d.go("wait 800");
    let w = d.app().work().unwrap();
    let f = w.remark_at(&w.remarks()[0]).unwrap();
    assert!((f.at.z - 16.0).abs() < 1e-3, "{:?}", f.at);
    // saved, read, and on the page
    let q = app_doc::Project::read(&d.app().project().write()).unwrap();
    assert_eq!(q.items[0].part().unwrap().remarks, w.remarks());
    d.go("click Make that page; wait 1500");
    let m = save(&mut d, &at("notes").join("notes.html"));
    assert_eq!(m.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["Glue this side", "Second"]);
    assert!((m.notes[0].at.z - 16.0).abs() < 1e-3);
}

/// What is mirrored in an assembly is where the window has it, a circuit board with all that is drawn on it too.
#[test]
fn mirrored_parts_stand_where_the_window_has_them() {
    use kern_math::{Aabb3, Transform};
    let mut d = Desk::new("page-mirrored");
    barrier(&mut d);
    let to = at("mirrored").join("m.html");
    for flip in [false, true] {
        d.s.f.app.asm_edit(|a| { a.comps.values_mut().for_each(|c| c.flip = flip); Ok(()) });
        d.go("wait 1500");
        choose(&mut d);
        let m = save(&mut d, &to);
        let a = d.app().asm().unwrap();
        let (mech, page) = (&a.doc.mech, app_doc::app_joint::Assembly::from_text(&m.joints).unwrap());
        for (i, c) in mech.components().iter().enumerate() {
            let world: Transform = page.world(page.components()[i].id).transform();
            let mut b = Aabb3::EMPTY;
            for s in m.stands.iter().filter(|s| s.comp == Some(i as u32)) {
                let (f, t) = (&m.forms[s.form as usize], app_page::pack::placed(&s.place).unwrap().then(&world));
                for p in f.faces.iter().flat_map(|q| &q.at) { let p = t.point(f.place(*p)); b = b.union(Aabb3 { min: p, max: p }); }
            }
            let w = a.bounds(Some(c.id));
            // what is drawn on a board is a little larger than the boxes it is made of
            let most = if c.name == "Board" { 1.5 } else { 0.1 };
            assert!((b.min - w.min).norm() < most && (b.max - w.max).norm() < most, "{} {flip}: {b:?} {w:?}", c.name);
        }
    }
}

/// An assembly inside of another one: every part is there under its own name, and each counts.
#[test]
fn parts_of_an_assembly_inside_keep_their_names() {
    use app_doc::{app_joint::Place, assembly::{Comp, Of}};
    let mut d = Desk::new("page-nested");
    barrier(&mut d);
    let inner = d.app().work().unwrap().id;
    d.s.f.app.new_assembly(None);
    d.go("wait 300");
    d.s.f.app.asm_edit(|a| { for (n, x) in [("Left gate", 0.0), ("Right gate", 900.0)] { a.insert(n, Comp { of: Of::Assembly(inner), ..Comp::default() }, Place { at: kern_math::Vec3::new(x, 0.0, 0.0), ..Place::HOME }); } Ok(()) });
    d.go("wait 1500");
    choose(&mut d);
    let m = save(&mut d, &at("nested").join("n.html"));
    assert_eq!(m.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Left gate", "Right gate"]);
    for g in [Some(0), Some(1)] { let mut l: Vec<&str> = m.stands.iter().filter(|s| s.group == g).map(|s| s.name.as_str()).collect(); l.sort_unstable(); assert_eq!(l, ["Arm", "Board", "Post"]); }
    assert_eq!((m.parts(), m.forms.len()), (6, 3));
}

/// How alike two pictures are: the middle difference of a colour, and how much of one shape is the other's too.
fn alike(a: &[u8], b: &[u8], back: impl Fn(&[u8]) -> bool) -> (f64, f64) {
    let (mut off, mut both, mut any) = (0u64, 0u32, 0u32);
    for (p, q) in a.chunks(4).zip(b.chunks(4)) {
        let (x, y) = (!back(p), !back(q));
        both += u32::from(x && y);
        any += u32::from(x || y);
        if x && y { off += (0..3).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>(); }
    }
    (off as f64 / 3.0 / f64::from(both.max(1)), f64::from(both) / f64::from(any.max(1)))
}
#[test]
fn the_page_looks_like_the_window() {
    const W: u32 = 800;
    const H: u32 = 600;
    let dir = at("looks");
    let mut shows: Vec<(&str, fn(&mut Desk))> = vec![("link", |d| { d.go("sample; wait 300"); }), ("barrier", barrier)];
    for (name, open) in shows.drain(..) {
        let mut d = Desk::new(&format!("page-looks-{name}"));
        open(&mut d);
        d.go("light; wait 300");
        choose(&mut d);
        let to = dir.join(format!("{name}.html"));
        save(&mut d, &to);
        d.go("key Esc; wait 300");
        let Some(mut b) = browser::open(W, H, false) else { return };
        b.show(&to);
        b.says("['tools','hint','side','list','flags'].map(i=>document.getElementById(i).style.display='none')&&(document.querySelector('header').style.display='none')");
        b.rest(900);
        let page = b.shot();
        let mut r = png::Decoder::new(std::io::Cursor::new(&page[..])).read_info().unwrap();
        let mut got = vec![0; r.output_buffer_size().unwrap()];
        let i = r.next_frame(&mut got).unwrap();
        assert_eq!((i.width, i.height), (W, H));
        if i.color_type == png::ColorType::Rgb { got = got.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(); }
        // the same view on the stage of the window, without what lies over it
        let Ok(want) = d.s.stage_for(W, H, |w| { let c = w.scene.cam; app_stage::Cam { yaw: c.yaw, pitch: c.pitch, fov: app_stage::DEEP, ..c }.fit(w.bounds(), f64::from(W), f64::from(H), [0.0, 64.0, 0.0, 84.0], 1.12) }) else { eprintln!("No graphics card here, not even a pretended one, so the page was NOT compared with the window."); return };
        if let Ok(k) = std::env::var("KEEP") { std::fs::write(format!("{k}/{name}-page.png"), &page).unwrap(); std::fs::write(format!("{k}/{name}-window.png"), crate::front::png(&want, W, H).unwrap()).unwrap(); }
        let (all, _) = alike(&want, &got, |_| false);
        // what is not the light ground: darker, or with a colour
        let (on, shape) = alike(&want, &got, |p| { let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2])); lo > 196 && hi - lo < 14 });
        eprintln!("{name}: a colour is off by {all:.2} of 255 in the whole picture and {on:.2} on the parts, {:.2} % of the shape are the same", shape * 100.0);
        assert!(all < 2.5 && on < 8.0 && shape > 0.985, "{name}: {all} {on} {shape}");
        assert_eq!(b.bad(), Vec::<&String>::new());
    }
}
