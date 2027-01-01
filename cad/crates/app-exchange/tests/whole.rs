//! Assemblies. Those of Fusion are held against what Fusion shows, as its fixtures describe it. For SolidWorks there is no
//! file from the program itself: the assembly is put together here, around two parts that SolidWorks did write.
use app_doc::names::Body as Name;
use app_doc::{Does, Part};
use app_engine::{Engine, Is, Order};
use app_exchange::{How, Kind, Opened, open, open_with};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
use std::io::Write;

fn data(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{n}: {e}")) }
struct There { id: Name, low: Vec3, high: Vec3, volume: f64, hidden: bool, name: String }
/// Builds a part afresh: every solid with its corners, what it is called and whether it is hidden.
#[track_caller]
fn there(p: &Part) -> Vec<There> {
    let b = Engine::default().build(p, &Order::default()).expect("nothing stops it");
    for (d, s) in b.steps.iter().zip(&p.steps) { assert!(matches!(d.is, Is::Fine | Is::Off), "{}: {:?}", s.name, d.is); }
    b.bodies.iter().map(|s| {
        let (m, l) = (Occt.bounds(&s.body).unwrap(), p.bodies.get(&s.id).cloned().unwrap_or_default());
        There { id: s.id, low: m.min, high: m.max, volume: Occt.mass(&s.body).unwrap().volume, hidden: l.hide, name: l.name }
    }).collect()
}
fn close(a: Vec3, b: Vec3) -> bool { (a - b).norm() < 1e-4 }
fn fusion(n: &str) -> Opened { open(&data(&format!("f3z/{n}.f3z")), n).unwrap_or_else(|e| panic!("{n}: {e}")) }

#[test]
fn components_stand_where_fusion_has_them() {
    let (a, b) = (fusion("F30a"), fusion("F30b"));
    for o in [&a, &b] { assert!(o.kind == Kind::Fusion && o.report.exact, "{}", o.report); }
    let (a, b) = (there(&a.part), there(&b.part));
    assert_eq!((a.len(), b.len()), (2, 2));
    // An L of 40 by 20 by 10 stands in both owners, and the outer one was moved with everything in it.
    let by = Vec3::new(20.0, 30.0, 50.0);
    for x in &a {
        assert!((x.volume - 5000.0).abs() < 1e-3, "{}", x.volume);
        assert!(b.iter().any(|y| close(x.low + by, y.low) && close(x.high + by, y.high)), "{:?} {:?}", x.low, b.iter().map(|y| y.low).collect::<Vec<_>>());
    }
}

#[test]
fn hidden_copies_stay_hidden() {
    let o = fusion("hidden_part_in_linked_design");
    assert!(o.report.exact, "{}", o.report);
    let l = there(&o.part);
    assert_eq!(l.len(), 8);
    assert!(l.iter().all(|b| !b.name.is_empty()));
    let hidden: Vec<&There> = l.iter().filter(|b| b.hidden).collect();
    // `b` of the first copy, which stands at 0, and the second copy of the single part.
    assert_eq!(hidden.len(), 2, "{:?}", hidden.iter().map(|b| (&b.name, b.low)).collect::<Vec<_>>());
    assert!(hidden.iter().any(|b| b.low.x < 99.0 && b.low.y > -30.0 && b.name.starts_with('b')));
    assert!(hidden.iter().any(|b| b.low.y < -30.0 && b.low.x > 30.0));
}

#[test]
fn the_designs_come_along_with_their_steps() {
    let o = fusion("hidden_part_in_linked_design");
    assert_eq!(o.parts.len(), 2, "{}", o.report);
    for (p, r) in &o.parts {
        assert!(r.exact, "{}: {r}", p.name);
        assert!(p.steps.iter().any(|s| !s.off) && !p.steps.iter().any(|s| matches!(s.does, Does::File(_)) && !s.off), "{}", p.name);
        assert!(!there(p).is_empty());
    }
    let mut names: Vec<&str> = o.parts.iter().map(|p| &*p.0.name).collect();
    names.dedup();
    assert_eq!(names.len(), 2);
}

// ---- SolidWorks ----

fn block(section: &str, inside: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    e.write_all(inside).unwrap();
    let small = e.finish().unwrap();
    let mut b = vec![0x14, 0, 6, 0, 8, 0];
    for n in [0x42, crc32fast::hash(inside), small.len() as u32, inside.len() as u32, section.len() as u32] { b.extend(n.to_le_bytes()); }
    b.extend(section.bytes().map(|c| c.rotate_left(4)));
    b.extend(small);
    b
}
const HERE: &str = "1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1";
const ASIDE: &str = "1 0 0 0 0 1 0 0 0 0 1 0 0.2 0 0 1";
/// A quarter turn about z, then 100 up. SolidWorks writes rows, and metres.
const TURNED: &str = "0 1 0 0 -1 0 0 0 0 0 1 0 0 0 0.1 1";
fn assembly() -> Vec<u8> {
    let copy = |id: u32, name: &str, n: u32, of: u32, hidden: &str, off: &str, at: &str| format!(r#"<swReference id="{id}" swName="{name}" swReferenceNumber="{n}" swModelRef="{of}" swSuppressed="{off}" swHidden="{hidden}" swIsVirtualComponent="NO" swTransform="{at}"/>"#);
    let tree = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<swSolidWorks xmlns="http://www.solidworks.com/sw2003/schema" swVersion="17000">
 <swHeader>
  <swFile id="3" swDocType="ASSEMBLY" swPath="C:\work\Top.SLDASM"/>
  <swFile id="6" swDocType="ASSEMBLY" swPath="C:\work\Sub.SLDASM"/>
  <swFile id="9" swDocType="PART" swPath="C:\work\parts\Plate.SLDPRT"/>
  <swFile id="12" swDocType="PART" swPath="C:\work\parts\Turned.SLDPRT"/>
  <swFile id="15" swDocType="PART" swPath="C:\work\parts\Gone.SLDPRT"/>
 </swHeader>
 <swModelList>
  <swModel id="8" swName="Plate" swConfigurationName="Default" swFileRef="9"/>
  <swModel id="13" swName="Turned" swConfigurationName="Default" swFileRef="12"/>
  <swModel id="16" swName="Gone" swConfigurationName="Default" swFileRef="15"/>
  <swModel id="5" swName="Sub" swConfigurationName="Default" swFileRef="6">{}</swModel>
  <swModel id="2" swName="Top" swConfigurationName="Default" swFileRef="3">{}{}{}{}{}</swModel>
 </swModelList>
 <swConfigurationList><swConfiguration id="1" swName="Default" swMostRecentConfiguration="YES" swModelRef="2"/></swConfigurationList>
</swSolidWorks>"#,
        copy(20, "Turned", 1, 13, "NO", "NO", ASIDE),
        copy(21, "Plate", 1, 8, "NO", "NO", HERE), copy(22, "Plate", 2, 8, "YES", "NO", TURNED), copy(23, "Plate", 3, 8, "NO", "YES", HERE), copy(24, "Sub", 1, 5, "NO", "NO", TURNED), copy(25, "Gone", 1, 16, "NO", "NO", HERE));
    let mut f = 1u32.to_le_bytes().to_vec();
    f.extend(4u32.to_be_bytes());
    f.extend(block("swXmlContents/COMPINSTANCETREE", tree.as_bytes()));
    f
}
fn beside(path: &str) -> Option<Vec<u8>> {
    if path.ends_with("Plate.SLDPRT") { Some(data("sldprt/plane_front_blind.SLDPRT")) } else if path.ends_with("Turned.SLDPRT") { Some(data("sldprt/revolve_90_flipped.SLDPRT")) } else { None }
}

#[test]
fn an_assembly_of_solidworks_finds_its_parts() {
    let o = open_with(&assembly(), "Top", &beside, &|_, _, _| ()).unwrap();
    assert_eq!(o.kind, Kind::SolidWorks);
    let l = there(&o.part);
    // One is switched off and one cannot be found.
    assert_eq!(l.len(), 3, "{}", o.report);
    let alone = |n: &str| there(&open(&data(&format!("sldprt/{n}.SLDPRT")), n).unwrap().part).remove(0);
    let (plate, round) = (alone("plane_front_blind"), alone("revolve_90_flipped"));
    assert!(l.iter().any(|b| close(b.low, plate.low) && close(b.high, plate.high) && !b.hidden));
    // The quarter turn takes x to y, and y to the other side of x.
    let turn = |b: &There, by: Vec3| (Vec3::new(-b.high.y, b.low.x, b.low.z) + by, Vec3::new(-b.low.y, b.high.x, b.high.z) + by);
    let (low, high) = turn(&plate, Vec3::new(0.0, 0.0, 100.0));
    assert!(l.iter().any(|b| close(b.low, low) && close(b.high, high) && b.hidden), "{low:?}");
    let (low, high) = turn(&round, Vec3::new(0.0, 200.0, 100.0));
    assert!(l.iter().any(|b| close(b.low, low) && close(b.high, high) && (b.volume - round.volume).abs() < 1e-6 * round.volume && !b.hidden), "{low:?}");
    // The missing one is said by name, and the whole is not called the same.
    assert!(!o.report.exact);
    assert!(o.report.steps.iter().any(|s| matches!(&s.how, How::Lost(w) if w == "Gone.SLDPRT was not found beside the assembly.")), "{}", o.report);
    assert!(o.report.short().starts_with("3 of 4 components stand in their places. The 2 designs"), "{}", o.report.short());
    // Each file once, with its steps.
    assert_eq!(o.parts.iter().map(|p| &*p.0.name).collect::<Vec<_>>(), ["Plate", "Turned"]);
    assert!(o.parts.iter().all(|p| p.1.exact && p.0.steps.iter().any(|s| matches!(s.does, Does::Extrude(_) | Does::Revolve(_)) && !s.off)));
}

/// The files of an assembly are read on all cores at once. What comes out must not depend on which is done first.
#[test]
fn many_cores_put_together_what_one_does() {
    let on = |cores: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(cores).stack_size(256 << 20).build().unwrap();
        pool.install(|| open_with(&assembly(), "Top", &beside, &|_, _, _| ())).map(|o| (o.part, o.report, o.parts)).unwrap()
    };
    let (one, many) = (on(1), on(8));
    assert_eq!(one.1, many.1);
    assert!(one == many, "the parts differ although the reports agree");
}

#[test]
fn an_assembly_without_its_files_says_so() {
    let e = open(&assembly(), "Top").err().expect("nothing to show").0;
    assert_eq!(e, "Its part files were not found beside the assembly: Gone.SLDPRT, Plate.SLDPRT, Turned.SLDPRT.");
}

#[test]
fn a_colour_goes_out_and_comes_back() {
    let mut p = open(&data("f3d/box_edited.f3d"), "Box").unwrap().part;
    let id = there(&p)[0].id;
    let mut l = p.look(id);
    l.color = "#c8372d".into();
    p.set_look(id, l);
    for k in [Kind::Fusion, Kind::SolidWorks] {
        let f = app_exchange::save(&p, k).unwrap_or_else(|e| panic!("{k:?}: {e}"));
        let o = open(&f.bytes, "Box").unwrap();
        let n = there(&o.part)[0].id;
        assert_eq!(o.part.look(n).color, "#c8372d", "{k:?}: {:?}", o.report.notes);
    }
}

#[test]
fn every_body_keeps_its_own_colour() {
    let mut p = fusion("hidden_part_in_linked_design").parts.into_iter().map(|p| p.0).find(|p| there(p).len() == 3).expect("the design with three boxes");
    let mut want: Vec<(Vec3, &str)> = vec![];
    for (b, c) in there(&p).iter().zip(["#c8372d", "#3f9b57", "#2f67c4"]) {
        let mut l = p.look(b.id);
        l.color = c.into();
        p.set_look(b.id, l);
        want.push((b.low, c));
    }
    for k in [Kind::Fusion, Kind::SolidWorks] {
        let o = open(&app_exchange::save(&p, k).unwrap_or_else(|e| panic!("{k:?}: {e}")).bytes, "Boxes").unwrap();
        let l = there(&o.part);
        assert_eq!(l.len(), 3);
        for b in &l { let c = want.iter().find(|w| close(w.0, b.low)).expect("the same places").1; assert_eq!(o.part.look(b.id).color, c, "{k:?}"); }
    }
}

/// Three screws in a plate. Their heads have a round edge whose angle passes zero, which the kernel takes for the rest of the ring
/// if nobody draws its seam.
#[test]
fn screws_stand_in_their_plate() {
    let Ok(f) = std::fs::read(format!("{}/tests/data/f3z/component_insert_moved_by_joint.f3z", env!("CARGO_MANIFEST_DIR"))) else { panic!("the sample is missing") };
    let o = open(&f, "Plate with screws").unwrap();
    assert!(o.report.exact, "{}", o.report);
    let l = there(&o.part);
    assert_eq!(l.len(), 4, "{}", o.report);
    // M3, 12 long below a head of 5.5 across and 3 high.
    let screws: Vec<&There> = l.iter().filter(|b| b.name.starts_with("Hexagon")).collect();
    assert_eq!(screws.len(), 3);
    for s in screws { let d = s.high - s.low; let mut d = [d.x, d.y, d.z]; d.sort_by(f64::total_cmp); assert!((d[2] - 15.0).abs() < 1e-3 && (d[0] - 5.5).abs() < 1e-3 && (s.volume - 144.174).abs() < 1e-2, "{d:?} {}", s.volume); }
}

#[test]
fn a_material_comes_with_its_name_and_numbers() {
    let o = open(&data("f3d/box_edited.f3d"), "Box").unwrap();
    let m = app_doc::materials::material(&o.part.material);
    assert_eq!((m.name, m.density, m.stiffness, m.yields, m.leads, m.group.metal()), ("Steel, mill finish", 7.85, 210_000.0, 207.0, 56.0, true));
    assert!(o.part.bodies.values().all(|b| b.color.is_empty() && b.coat.is_none()), "it looks like its material");
    assert!(o.report.notes.is_empty(), "{:?}", o.report.notes);
}

/// The lid of a real case is clear black plastic, and what it is made of says glass.
#[test]
fn a_look_lies_over_the_material() {
    use app_doc::pic::{Skin, Tint, Wear};
    let o = open(&data("f3d/1WireRGBWController.f3d"), "Case").unwrap();
    let l: Vec<_> = there(&o.part).iter().map(|b| { let l = o.part.look(b.id); (l.name.clone(), l.wear(), app_doc::materials::material(o.part.material_of(b.id)).name) }).collect();
    let of = |n: &str| l.iter().find(|l| l.0 == n).unwrap_or_else(|| panic!("{n} is missing: {l:?}"));
    assert_eq!((of("Bottom").2, of("Top").2), ("Cast glass, transparent gray", "Cast glass, transparent gray"));
    for n in ["Bottom", "Top"] { if let Some(Wear::Coat(c)) = of(n).1 { assert_eq!((c.skin, c.tint), (Skin::Clear, Tint::Black)); } }
    assert!([of("Bottom").1, of("Top").1].iter().flatten().count() == 1, "one of them looks like the material: {l:?}");
}

/// Nobody chose a material in these, so none is made up.
#[test]
fn without_a_material_none_is_made_up() {
    let o = open(&data("sldprt/plane_front_blind.SLDPRT"), "Plate").unwrap();
    assert!(!app_doc::materials::material(&o.part.material).known());
    assert!(o.part.bodies.values().all(|b| b.wear().is_none()) && o.part.faces.is_empty());
}

/// One face red, one blue, on a body in a colour: in the file of SolidWorks, and on the same faces when it is opened.
#[test]
fn faces_keep_their_colours() {
    use app_doc::pic::Wear;
    let mut p = open(&data("f3d/box_edited.f3d"), "Box").unwrap().part;
    let look = |p: &app_doc::Part| { let b = app_engine::Engine::default().build(p, &app_engine::Order::default()).unwrap(); let b = &b.bodies[0]; let mids: Vec<_> = b.body.faces().unwrap().iter().map(|f| Vec3::new(f.mid.x, f.mid.y, f.mid.z)).collect(); (b.id, b.faces.to_vec(), mids) };
    let (id, faces, mids) = look(&p);
    let mut l = p.look(id);
    l.color = "#c8372d".into();
    p.set_look(id, l);
    for (k, c) in [(1, [10, 20, 30]), (4, [40, 90, 200])] { p.faces.insert(faces[k].clone(), Wear::Paint(c)); }
    let f = app_exchange::save(&p, Kind::SolidWorks).unwrap();
    assert!(f.notes.iter().all(|n| !n.contains("faces")), "{:?}", f.notes);
    let o = open(&f.bytes, "Box").unwrap();
    let (id, there, now) = look(&o.part);
    assert_eq!((o.part.look(id).color.as_str(), o.part.faces.len()), ("#c8372d", 2), "{:?}", o.report.notes);
    for (k, c) in [(1, [10, 20, 30]), (4, [40, 90, 200])] {
        let at = now.iter().position(|m| m.dist(mids[k]) < 1e-3).expect("the same place");
        assert_eq!(o.part.faces.get(&there[at]), Some(&Wear::Paint(c)));
    }
}

// ---- as an assembly of ours ----

use app_doc::assembly::{Assembly, Of};
use app_doc::file::{Project, What};
use app_exchange::parts::project;

/// The project of a file, written and read again, and its assembly.
fn as_ours(n: &str, o: Opened) -> (Project, Assembly, app_exchange::Report) {
    let (p, r) = project(n, o).unwrap_or_else(|e| panic!("{n}: {e}"));
    let p = Project::read(&p.write()).expect("it can be read again");
    let a = p.items.iter().find_map(|i| if let What::Assembly(a) = &i.what { Some(a.clone()) } else { None }).expect("an assembly");
    (p, a, r)
}
/// Every solid that the assembly shows: its middle, its volume and whether it is hidden.
fn shown(p: &Project, a: &Assembly) -> Vec<(Vec3, f64, bool)> {
    let mut parts = std::collections::HashMap::new();
    let mut out = vec![];
    for c in a.mech.components() {
        let comp = a.comp(c.id);
        let Of::Part(of) = comp.of else { continue };
        let built = parts.entry(of).or_insert_with(|| { let Some(What::Part(q)) = p.items.iter().find(|i| i.id == of).map(|i| &i.what) else { panic!("part {of}") }; Engine::default().build(q, &Order::default()).expect("it is built").bodies.iter().map(|b| (b.id, Occt.mass(&b.body).unwrap())).collect::<Vec<_>>() });
        let at = a.mech.world(c.id);
        for (id, m) in built.iter() { if comp.only.is_none_or(|o| o == *id) { out.push((at.point(m.center), m.volume, comp.hide)); } }
    }
    out
}
/// The same solids as in the part where every copy was put in its place.
#[track_caller]
fn same_as_fixed(n: &str, p: &Project, a: &Assembly) {
    same_places(n, &fusion(n).part, p, a);
}
#[track_caller]
fn same_places(n: &str, fixed: &Part, p: &Project, a: &Assembly) {
    let b = Engine::default().build(fixed, &Order::default()).unwrap();
    let mut left = shown(p, a);
    assert_eq!(left.len(), b.bodies.len(), "{n}");
    for s in &b.bodies {
        let (m, hide) = (Occt.mass(&s.body).unwrap(), fixed.look(s.id).hide);
        let i = left.iter().position(|l| l.0.dist(m.center) < 1e-4 && (l.1 - m.volume).abs() < 1e-3 && l.2 == hide).unwrap_or_else(|| panic!("{n}: {:?} is not in {left:?}", m.center));
        left.swap_remove(i);
    }
}

#[test]
fn designs_become_parts_and_copies_components() {
    for n in ["F30a", "F30b", "hidden_part_in_linked_design", "component_insert_moved_by_joint"] {
        let (p, a, r) = as_ours(n, fusion(n));
        assert!(r.exact, "{n}: {r}");
        same_as_fixed(n, &p, &a);
        let used: std::collections::BTreeSet<u32> = a.comps.values().filter_map(|c| if let Of::Part(i) = c.of { Some(i) } else { None }).collect();
        assert!(used.len() < a.comps.len(), "{n}: a design that stands there twice is one part");
    }
}

#[test]
fn the_joints_of_fusion_come_along() {
    let n = "component_insert_moved_by_joint";
    let (_, a, r) = as_ours(n, fusion(n));
    assert_eq!(a.mech.joints().len(), 4, "{r}");
    assert!(r.notes.iter().any(|n| n == "4 joints came along.") && !r.notes.iter().any(|n| n.contains("left out")), "{r}");
    assert!(a.mech.clone().solve().ok);
}

#[test]
fn a_single_file_with_joints_keeps_its_steps() {
    let n = "as_built_rigid_joint";
    let o = open(&data(&format!("f3d/{n}.f3d")), n).unwrap();
    let steps = o.part.steps.len();
    let volume: f64 = there(&o.part).iter().map(|b| b.volume).sum();
    let (p, a, r) = as_ours(n, o);
    assert_eq!(p.items.len(), 2);
    let Some(What::Part(q)) = p.items.iter().find(|i| matches!(i.what, What::Part(_))).map(|i| &i.what) else { panic!() };
    assert_eq!(q.steps.len(), steps);
    assert_eq!(a.mech.joints().len(), 1, "{r}");
    assert!((shown(&p, &a).iter().map(|s| s.1).sum::<f64>() - volume).abs() < 1e-3);
}

#[test]
fn a_hinge_of_fusion_turns() {
    use cadmpeg_ir::design::construction::FrameAxis;
    use cadmpeg_ir::design::feature::FeatureOperation as Op;
    use cadmpeg_ir::design::ops::shared::{JointKind, JointMotion};
    // no fixture has a joint that moves, so a rigid one of the program itself is made one
    let bytes = data("f3z/component_insert_moved_by_joint.f3z");
    let (_, d) = app_exchange::decode(&bytes).unwrap();
    let mut ir = d.ir().clone();
    for f in &mut ir.design.features { if let Op::Joint(j) = &mut f.definition.operation && let JointKind::Motion { motion, .. } = &mut j.kind { *motion = JointMotion::Revolute { axis: FrameAxis::Z }; } }
    let mut o = fusion("component_insert_moved_by_joint");
    o.whole.as_mut().unwrap().joins = app_exchange::joints::read(&ir);
    let (_, mut a, r) = as_ours("Hinges", o);
    assert_eq!(a.mech.joints().len(), 4, "{r}");
    // the frames of the program agree at 0, also where the axes point against each other
    for j in a.mech.joints() { assert!(j.now().abs() < 1e-6, "{}: {}", j.name, j.now()); }
    assert!(r.notes.iter().any(|n| n == "4 joints came along: drag a part to move it."), "{r}");
    let j = a.mech.joints()[0].id;
    let s = a.mech.go(j, 40.0).unwrap();
    assert!(s.ok && (a.mech.joint(j).unwrap().now() - 40.0).abs() < 1e-6);
}

/// What is shown before the steps are there must be what stands there afterwards, with the same numbers.
#[test]
fn the_first_look_shows_the_same() {
    let mut files: Vec<(String, Vec<u8>)> = vec![("Assembly".into(), assembly())];
    for d in ["f3d", "f3z", "sldprt"] {
        for e in std::fs::read_dir(format!("{}/tests/data/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.ends_with(".STEP") { files.push((n.clone(), data(&format!("{d}/{n}")))); }
        }
    }
    let sum = |p: &Project| p.items.iter().filter_map(|i| if let What::Part(p) = &i.what { Some(there(p).iter().map(|b| b.volume).sum::<f64>()) } else { None }).collect::<Vec<_>>();
    let mut seen = 0;
    for (n, bytes) in files {
        let apart = app_exchange::Apart::default();
        let first = app_exchange::glance(&bytes, &n, &beside, &apart);
        let whole = app_exchange::open_after(&bytes, &n, &beside, &|_, _, _| (), &apart).unwrap();
        let first = match first { Ok(f) => f, Err(e) => { println!("{n}: no first look: {e}"); continue } };
        let (a, _) = app_exchange::parts::project(&n, first).unwrap();
        let (b, r) = app_exchange::parts::project(&n, whole).unwrap();
        if !r.exact { continue; }
        let doc = |p: &Project| p.items.iter().find_map(|i| if let What::Assembly(d) = &i.what { Some(d.clone()) } else { None });
        if let (Some(x), Some(y)) = (doc(&a), doc(&b)) {
            let (x, mut y) = (shown(&a, &x), shown(&b, &y));
            assert_eq!(x.len(), y.len(), "{n}");
            for x in x { let i = y.iter().position(|y| x.0.dist(y.0) < 1e-3 && (x.1 - y.1).abs() < 1e-3 * y.1 && x.2 == y.2).unwrap_or_else(|| panic!("{n}: {x:?} is not in {y:?}")); y.swap_remove(i); }
        } else if let (None, Some(y)) = (doc(&a), doc(&b)) {
            // with joints it is one part first, with every body where it stands in the end
            let Some(What::Part(x)) = a.items.first().map(|i| &i.what) else { panic!("{n}: no part") };
            same_places(&n, x, &b, &y);
        } else {
            assert_eq!(a.items.len(), b.items.len(), "{n}");
            for (x, y) in sum(&a).iter().zip(sum(&b)) { assert!((x - y).abs() < 1e-4 * y.max(1.0), "{n}: {x} is not {y}"); }
        }
        seen += 1;
    }
    println!("{seen} files show the same at once");
    assert!(seen >= 18, "only {seen}");
}
