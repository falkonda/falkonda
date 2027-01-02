//! Handing a part on at the desk: to websites and phones, and to machines that read the sizes of its drawing.
use crate::show3d::{Scene, Thing, glb, usda, usdz};
use crate::walk::Desk;
use app_doc::Wear;
use kern_math::{Transform, Vec3};
use std::path::{Path, PathBuf};

fn at(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("cad-hand-{}-{name}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
fn n32(b: &[u8], i: usize) -> usize { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize }
/// The text and the numbers of a GLB file, with everything in its head checked.
fn opened(b: &[u8]) -> (String, &[u8]) {
    assert!(b.starts_with(b"glTF") && n32(b, 4) == 2 && n32(b, 8) == b.len() && &b[16..20] == b"JSON");
    let j = n32(b, 12);
    assert!(j % 4 == 0 && &b[24 + j..28 + j] == b"BIN\0" && n32(b, 20 + j) == b.len() - 28 - j);
    (String::from_utf8(b[20..20 + j].to_vec()).unwrap(), &b[28 + j..])
}
fn export(d: &mut Desk, what: &str, to: &Path) { d.go("click Export; wait 200").go(&format!("click {what}; wait 1500")).go(&format!("write {}; wait 1500", to.display())); }

#[test]
fn a_website_and_a_phone_get_it_as_it_looks() {
    let mut d = Desk::new("hand-show");
    d.go("sample; wait 100");
    let size = d.app().work().unwrap().bounds().size();
    let dir = at("show");
    let p = dir.join("link.glb");
    export(&mut d, "A website or a presentation", &p);
    let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{e}: {}", d.told()));
    let (t, bin) = opened(&b);
    assert!(t.contains("\"version\":\"2.0\"") && t.contains(&format!("\"buffers\":[{{\"byteLength\":{}}}]", bin.len())) && t.contains("Upper link"));
    // in metres, with what was up still up: the numbers of the corners say so
    let nums = |k: &str| -> Vec<f64> { let i = t.find(k).unwrap() + k.len(); t[i..i + t[i..].find(']').unwrap()].split(',').map(|s| s.parse().unwrap()).collect() };
    let (a, b) = (nums("\"min\":["), nums("\"max\":["));
    for (got, want) in [(b[0] - a[0], size.x), (b[1] - a[1], size.z), (b[2] - a[2], size.y)] { assert!((got * 1000.0 - want).abs() < 0.05, "{got} {want}"); }
    let p = dir.join("link.usdz");
    export(&mut d, "A phone, to see it in the room", &p);
    let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{e}: {}", d.told()));
    // phones only take it if nothing is packed and the file in it begins at a multiple of 64
    let from = 30 + usize::from(b[26]) + usize::from(b[28]) + 256 * usize::from(b[29]);
    assert!(b.starts_with(b"PK\x03\x04") && b[8] == 0 && b[9] == 0 && from % 64 == 0 && b[from..].starts_with(b"#usda 1.0"), "{from}");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click Export; wait 200; click A phone, to see it in the room; wait 300");
    assert!(d.says("USDZ") && d.says("Triangles"));
    for s in ["1280x720", "960x600", "1600x940"] { let z = crate::shot::size_of(s).unwrap(); d.s.f.resize(z, 1.0); d.s.f.tick(); d.s.f.view(); let c = d.s.cut(); assert!(c.is_empty(), "{s}: {c:?}"); }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn copies_share_one_shape_and_keep_their_size() {
    let mut d = Desk::new("hand-copies");
    d.go("sample; wait 100");
    let w = d.app().work().unwrap();
    let body = &w.shown[0].solid.body;
    let thing = |name, place, look| Thing { name, body, place, look, faces: &[] };
    let (red, blue) = (Wear::Paint([200, 0, 0]), Wear::Paint([0, 0, 200]));
    let there = Transform::translation(Vec3::new(100.0, 200.0, 300.0));
    let s = Scene::new("Two \"links\"\n", &[thing("Link", Transform::IDENTITY, red), thing("Link", there, red), thing("3 Link", there, blue)], 0.02, 0.25).unwrap();
    let (t, _) = (opened(&glb(&s).unwrap()).0, ());
    // the third one looks different, so it is a shape of its own
    assert_eq!((t.matches("\"primitives\"").count(), t.matches("\"mesh\":0").count(), t.matches("\"mesh\":1").count()), (2, 2, 1));
    // millimetres to metres, y to -z and z to y
    assert!(t.contains("0.1,0.3,-0.2,1]") || t.contains("0.1,0.3,-0.2"), "{t}");
    assert!(t.contains(r#""Two \"links\"\u000a""#));
    let u = usda(&s, false);
    assert_eq!((u.matches("def Mesh").count(), u.matches("instanceable = true").count()), (2, 1));
    assert!(u.contains("def Xform \"Link_2\"") && u.contains("def Xform \"_3_Link\"") && u.contains("references = </Two__links__/Link/Shape>"));
    assert_eq!(u.matches('{').count(), u.matches('}').count());
    assert!(usdz(&s).unwrap().len() > u.len());
    // nothing to show is a sentence and no empty file
    assert!(Scene::new("None", &[], 0.02, 0.25).is_err());
}

#[test]
fn a_step_file_carries_the_sizes_of_the_drawing_and_brings_them_back() {
    let mut d = Desk::new("hand-sizes");
    d.go("sample; wait 100; click Drawing; wait 100");
    // one tolerance that can be known again
    let (i, id) = { let w = d.app().work().unwrap(); let s = &w.sheets()[0]; (0, s.sizes.iter().find(|q| matches!(q.what, app_paper::Measure::Distance { .. })).unwrap().id) };
    {
        let l = d.s.f.app.work_mut().unwrap().sheets_mut();
        std::sync::Arc::make_mut(&mut l[i]).get_mut(id).unwrap().tolerance = app_paper::Tolerance::Limits { up: 0.123, lo: -0.045 };
    }
    d.go("click Back to the part; wait 50");
    let dir = at("sizes");
    let p = dir.join("link.step");
    export(&mut d, "Another CAD program or a machine shop", &p);
    let t = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{e}: {}", d.told()));
    assert!(d.told().contains("sizes and tolerances are in it"), "{}", d.told());
    let f = app_doc::pmi::read(&t);
    assert!(f.told.len() > 5 && f.told.iter().any(|t| t.tolerance == app_paper::Tolerance::Limits { up: 0.123, lo: -0.045 }), "{:?}", f.told);
    // without the switch nothing of them is in it
    d.go("click Export; wait 200; click Another CAD program or a machine shop; wait 100; click Sizes and tolerances; wait 50");
    let q = dir.join("bare.step");
    d.go(&format!("write {}; wait 1500", q.display()));
    assert!(!app_doc::pmi::has_some(&std::fs::read_to_string(&q).unwrap()));
    // the file comes back with them, onto a drawing that is made for it
    d.s.f.app.open_path(p);
    for _ in 0..30 { d.go("wait 500"); if d.told().contains("sizes and tolerances") { break; } }
    assert!(d.told().contains("sizes and tolerances"), "{}", d.told());
    d.go("click Open the drawing; wait 500");
    let l = d.app().sheet_now().expect("no drawing is open");
    assert!(l.sizes.iter().any(|q| q.tolerance == app_paper::Tolerance::Limits { up: 0.123, lo: -0.045 }));
    std::fs::remove_dir_all(dir).unwrap();
}
