//! Handing a part on. The question is what it is for, not which kind of file that needs.
use crate::app::{App, Sheet, Want};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::sheets::over;
use app_doc::tables::material;
use app_ui::el::{Cursor, Put, col, icon, row, text};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_occt::show::{Fine, show};
use kern_script::kernel::{Cancel, Ctx, Format, Kernel, Part as Named};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Way { id: &'static str, icon: &'static str, name: &'static str, say: &'static str, label: &'static str, end: &'static str }
const WAYS: [Way; 8] = [
    Way { id: "print", icon: "printer", name: "3D printing", say: "Units, names and colours travel along", label: "3MF", end: "3mf" },
    Way { id: "stl", icon: "mesh", name: "An older slicer", say: "Only the triangles", label: "STL", end: "stl" },
    Way { id: "step", icon: "export", name: "Another CAD program or a machine shop", say: "Exact faces, no steps", label: "STEP", end: "step" },
    Way { id: "drawing", icon: "drawing", name: "A workshop drawing", say: "Views, sizes and tolerances on paper", label: "PDF", end: "pdf" },
    Way { id: "fusion", icon: "export", name: "Fusion 360", say: "Exact faces, with parameters and sketches", label: "F3D", end: "f3d" },
    Way { id: "solidworks", icon: "export", name: "SolidWorks", say: "Exact faces, with parameters and sketches", label: "SLDPRT", end: "sldprt" },
    Way { id: "picture", icon: "image", name: "A picture", say: "The view as it is now, twice as large", label: "PNG", end: "png" },
    Way { id: "text", icon: "script", name: "Backup or Git", say: "All steps as text, readable in ten years", label: "Text", end: crate::files::END },
];
const FINE: [(&str, f64, f64); 3] = [("Coarse", 0.1, 0.5), ("Fine", 0.02, 0.25), ("Finest", 0.005, 0.12)];
/// Millimetres between two bodies on the plate of the printer.
const GAP: f64 = 5.0;

/// Triangles of one body with shared corners.
pub struct Skin { pub name: String, pub material: String, /** Its own, if it does not look like its material. */ pub color: Option<[u8; 3]>, pub at: Vec<Vec3>, pub tri: Vec<[u32; 3]>, /** Direction and size of the flat faces it can lie on. */ pub rests: Vec<(Vec3, f64)> }

/// What was chosen, and the triangles for it.
pub struct Export { way: usize, fine: usize, lay: bool, asked: Option<(u32, u64, usize)>, skins: Option<Result<Arc<Vec<Skin>>, String>> }

/// Corners of neighbouring faces become one, which every slicer wants. The same corner can come a hair apart from each face, when they
/// were moved there on different ways: what is no farther apart than a millionth of a millimetre is the same.
pub fn join(at: &[Vec3], tri: &[[u32; 3]]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    const NEAR: f64 = 1e-6;
    const CELL: f64 = 64.0 * NEAR;
    // the last corner in each box, and for each corner the one in its box before it
    let mut of: HashMap<[i64; 3], u32> = HashMap::with_capacity(at.len());
    let (mut out, mut before): (Vec<Vec3>, Vec<u32>) = (vec![], vec![]);
    let to: Vec<u32> = at.iter().map(|p| {
        // its own box, and the next one only where it lies at the side of its own
        let [x, y, z] = [p.x, p.y, p.z].map(|v| [((v - NEAR) / CELL).floor() as i64, ((v + NEAR) / CELL).floor() as i64]);
        let sides = |r: [i64; 2]| r[0]..=r[1];
        for a in sides(x) { for b in sides(y) { for c in sides(z) {
            let mut i = of.get(&[a, b, c]).copied().unwrap_or(u32::MAX);
            while let Some(q) = out.get(i as usize) { if q.dist(*p) <= NEAR { return i; } i = before[i as usize]; }
        } } }
        let me = out.len() as u32;
        out.push(*p);
        before.push(of.insert([p.x, p.y, p.z].map(|v| (v / CELL).floor() as i64), me).unwrap_or(u32::MAX));
        me
    }).collect();
    let t = tri.iter().map(|t| t.map(|i| to[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    (out, t)
}
/// Along every edge as many triangles run one way as the other.
pub fn closed(tri: &[[u32; 3]]) -> bool {
    let mut n: HashMap<(u32, u32), i32> = HashMap::with_capacity(tri.len() * 2);
    for t in tri { for i in 0..3 { let (a, b) = (t[i], t[(i + 1) % 3]); *n.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { 1 << 16 }; } }
    !tri.is_empty() && n.values().all(|v| v & 0xffff == v >> 16)
}

/// Turns the largest flat face it can stand on to the ground, and puts it there.
fn lay_down(skins: &[Skin]) -> (f64, [Vec3; 3]) {
    let all = || skins.iter().flat_map(|s| s.at.iter());
    let mut rests: Vec<(Vec3, f64)> = vec![];
    for (n, a) in skins.iter().flat_map(|s| s.rests.iter()) { if let Some(r) = rests.iter_mut().find(|r| r.0.dot(*n) > 1.0 - 1e-9) { r.1 += a; } else { rests.push((*n, *a)); } }
    rests.sort_by(|a, b| b.1.total_cmp(&a.1));
    let down = rests.first().map_or(-Vec3::Z, |r| r.0);
    let z = -down;
    let x = if z.z.abs() > 0.999_999 { if z.z > 0.0 { Vec3::X } else { -Vec3::X } } else { Vec3::Z.cross(z).normalized().unwrap_or(Vec3::X) };
    let y = z.cross(x);
    let low = all().map(|p| p.dot(z)).fold(f64::INFINITY, f64::min);
    (if low.is_finite() { low } else { 0.0 }, [x, y, z])
}
/// Where every body goes: x, y and z of the file, and what is taken off them.
type Place = ([Vec3; 3], Vec3);
/// `apart` puts each body on its own best side and all of them next to each other, as they are printed.
fn places(skins: &[Skin], lay: bool, apart: bool) -> Vec<Place> {
    if !lay { return vec![([Vec3::X, Vec3::Y, Vec3::Z], Vec3::ZERO); skins.len()]; }
    if !apart { let (low, q) = lay_down(skins); return vec![(q, Vec3::new(0.0, 0.0, low)); skins.len()]; }
    let mut out: Vec<Place> = vec![];
    let mut size = vec![];
    for s in skins {
        let (low, q) = lay_down(std::slice::from_ref(s));
        let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &s.at { for i in 0..2 { let v = p.dot(q[i]); a[i] = a[i].min(v); b[i] = b[i].max(v); } }
        out.push((q, Vec3::new(a[0], a[1], low)));
        size.push([(b[0] - a[0]).max(0.0), (b[1] - a[1]).max(0.0)]);
    }
    // in rows from the largest to the smallest, about as wide as they are deep
    let mut order: Vec<usize> = (0..skins.len()).collect();
    order.sort_by(|a, b| size[*b][1].total_cmp(&size[*a][1]));
    let wide = size.iter().map(|s| (s[0] + GAP) * (s[1] + GAP)).sum::<f64>().sqrt() * 1.1;
    let (mut x, mut y, mut deep) = (0.0, 0.0, 0.0f64);
    for i in order {
        if x > 0.0 && x + size[i][0] > wide { x = 0.0; y += deep + GAP; deep = 0.0; }
        out[i].1 = Vec3::new(out[i].1.x - x, out[i].1.y - y, out[i].1.z);
        x += size[i][0] + GAP;
        deep = deep.max(size[i][1]);
    }
    out
}
fn at(p: Vec3, (q, o): &Place) -> Vec3 { Vec3::new(p.dot(q[0]) - o.x, p.dot(q[1]) - o.y, p.dot(q[2]) - o.z) }

/// The flat faces with everything on one side of them: the part stands on those without falling through.
fn rests(at: &[Vec3], tri: &[[u32; 3]], face: &[u32], sits: &[Option<(Vec3, Vec3)>]) -> Vec<(Vec3, f64)> {
    let mut area = vec![0.0; sits.len()];
    for t in tri { let [a, b, c] = t.map(|i| at[i as usize]); if let Some(q) = area.get_mut(face[t[0] as usize] as usize) { *q += (b - a).cross(c - a).norm() / 2.0; } }
    sits.iter().zip(area).filter_map(|(s, a)| { let (o, n) = (*s)?; at.iter().all(|p| (*p - o).dot(n) < 1e-6).then_some((n, a)) }).collect()
}

/// A body that goes out.
#[derive(Clone)]
struct Goes { name: String, material: String, color: Option<[u8; 3]>, /** Faces that look different, and how many there are. */ faces: Vec<(usize, [u8; 3])>, count: usize, body: kern_occt::Body, /** Where it still has to be moved to. */ place: Option<kern_math::Transform> }

fn skins(bodies: &[Goes], chord: f64, turn: f64) -> Result<Vec<Skin>, String> {
    bodies.iter().map(|g| {
        let s = show(&g.body, Fine { chord, turn, small: 0.0 }).map_err(|e| e.message)?;
        let sits: Vec<Option<(Vec3, Vec3)>> = s.faces.iter().map(|f| if let kern_occt::show::Sits::Plane { o, n } = f.sits { Some((o, n)) } else { None }).collect();
        let r = rests(&s.at, &s.tri, &s.face, &sits);
        let (at, tri) = join(&s.at, &s.tri);
        Ok(Skin { name: g.name.clone(), material: g.material.clone(), color: g.color, at, tri, rests: r })
    }).collect()
}

fn stl(skins: &[Skin], to: &[Place]) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend((skins.iter().map(|s| s.tri.len()).sum::<usize>() as u32).to_le_bytes());
    for (s, q) in skins.iter().zip(to) { for t in &s.tri {
        let [a, b, c] = t.map(|i| at(s.at[i as usize], q));
        let n = (b - a).cross(c - a).normalized().unwrap_or(Vec3::ZERO);
        for v in [n, a, b, c] { for x in [v.x, v.y, v.z] { out.extend((x as f32).to_le_bytes()); } }
        out.extend([0, 0]);
    } }
    out
}

/// One body as 3MF, just as it lies on the plate of a printer.
pub fn placed(name: &str, material: &str, color: Option<[u8; 3]>, s: app_print::Shape, m: &app_print::Place) -> Vec<u8> {
    let skin = Skin { name: name.into(), material: material.into(), color, at: s.points.iter().map(|p| Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))).collect(), tri: s.tri.to_vec(), rests: vec![] };
    let row = |k: usize| Vec3::new(m[k], m[k + 1], m[k + 2]);
    three_mf(name, &[skin], &[([row(0), row(4), row(8)], Vec3::new(-m[3], -m[7], -m[11]))])
}

fn xml(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn three_mf(title: &str, skins: &[Skin], to: &[Place]) -> Vec<u8> {
    use std::fmt::Write;
    let n = |v: f64| { let s = format!("{v:.6}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".to_string() } else { s.to_string() } };
    let mut m = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n");
    let _ = writeln!(m, "<metadata name=\"Title\">{}</metadata>\n<resources>\n<basematerials id=\"1\">", xml(title));
    let mut kinds: Vec<(&str, Option<[u8; 3]>)> = vec![];
    for s in skins { if !kinds.contains(&(&*s.material, s.color)) { kinds.push((&s.material, s.color)); } }
    for (k, own) in &kinds { let c = own.map_or_else(|| crate::work::swatch(k).0, |c| [f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0]); let h = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8; let _ = writeln!(m, "<base name=\"{}\" displaycolor=\"#{:02X}{:02X}{:02X}\"/>", xml(Some(material(k)).filter(|m| m.known()).map_or("Default", |m| m.name)), h(c[0]), h(c[1]), h(c[2])); }
    m += "</basematerials>\n";
    for (i, (s, q)) in skins.iter().zip(to).enumerate() {
        let k = kinds.iter().position(|k| *k == (&*s.material, s.color)).unwrap_or(0);
        let _ = writeln!(m, "<object id=\"{}\" type=\"model\" name=\"{}\" pid=\"1\" pindex=\"{k}\"><mesh><vertices>", i + 2, xml(&s.name));
        for p in &s.at { let p = at(*p, q); let _ = writeln!(m, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", n(p.x), n(p.y), n(p.z)); }
        m += "</vertices><triangles>\n";
        for t in &s.tri { let _ = writeln!(m, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]); }
        m += "</triangles></mesh></object>\n";
    }
    m += "</resources>\n<build>";
    for i in 0..skins.len() { let _ = write!(m, "<item objectid=\"{}\"/>", i + 2); }
    m += "</build>\n</model>\n";
    zip(&[("[Content_Types].xml", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n"),
        ("_rels/.rels", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>\n"),
        ("3D/3dmodel.model", m.as_bytes())])
}

pub fn crc(b: &[u8]) -> u32 {
    let mut t = [0u32; 256];
    for (i, v) in t.iter_mut().enumerate() { let mut c = i as u32; for _ in 0..8 { c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } *v = c; }
    !b.iter().fold(!0u32, |c, b| t[((c ^ *b as u32) & 255) as usize] ^ (c >> 8))
}
/// The few lines of the ZIP format that a package needs.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut list) = (vec![], vec![]);
    for (name, data) in files {
        let at = out.len() as u32;
        let z = miniz_oxide::deflate::compress_to_vec(data, 6);
        let mut h = vec![];
        // version, flags, deflate, a date that says nothing, checksum, sizes, length of the name
        for v in [20u16, 0, 8, 0, 33] { h.extend(v.to_le_bytes()); }
        for v in [crc(data), z.len() as u32, data.len() as u32] { h.extend(v.to_le_bytes()); }
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&h);
        out.extend(name.as_bytes());
        out.extend(&z);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&h);
        list.extend([0u8; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 { out.extend((files.len() as u16).to_le_bytes()); }
    for v in [list.len() as u32, at] { out.extend(v.to_le_bytes()); }
    out.extend([0, 0]);
    out
}

pub fn sheet(v: &mut V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let (Some(w), Some(e)) = (a.work(), &a.export) else { return vec![] };
    let mut list = col().grow(1.0).gap(2.0).margin(0.0, 0.0, 0.0, -12.0);
    for (i, q) in WAYS.iter().enumerate() {
        // other programs get a whole assembly as STEP
        if w.asm.is_some() && crate::foreign::other(q.end).is_some() { continue; }
        let on = i == e.way;
        let r = row().id(("way", q.id)).pad(12.0, 6.0).gap(13.0).round(9.0).cursor(Cursor::Hand).click(act(move |a| { if let Some(e) = &mut a.export { e.way = i; } a.prepare_export(); }))
            .kid(icon(q.icon, 25.0).ink(if on { t.blue_ink } else { t.ink2 })).kid(col().grow(1.0).kid(para(q.name, bold(), t.ink)).kid(para(q.say, size(14.0), t.ink2))).kid(text(q.label, if on { bold() } else { body() }).ink(if on { t.blue_ink } else { t.ink2 }));
        list = list.kid(if on { r.fill(t.blue_soft).ring(1.5, t.blue) } else { r.hover(t.hover) });
    }
    let way = &WAYS[e.way];
    let mut side = col().w(260.0).shrink(0.0);
    let tri = matches!(way.id, "print" | "stl");
    if tri {
        side = side.kid(row().h(30.0).kid(line("Fineness", body(), t.ink2))).kid(seg(t, "fineness", true, FINE.iter().enumerate().map(|(i, f)| (None, f.0.to_string(), i == e.fine, act(move |a| { if let Some(e) = &mut a.export { e.fine = i; } a.prepare_export(); }))).collect()));
        let on = e.lay;
        let apart = a.work().is_some_and(|w| w.cases().next().is_some() || w.asm.is_some());
        side = side.kid(switch(t, if apart { "Laid out for printing" } else { "Put it on its best side" }, on, act(move |a| { if let Some(e) = &mut a.export { e.lay = !on; } a.dirty = true; })).min_h(38.0)).kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
        side = match &e.skins {
            Some(Ok(s)) => side.kid(kv(t, "Triangles", value(t, wide(s.iter().map(|s| s.tri.len()).sum::<usize>() as f64)))),
            Some(Err(why)) => side.kid(note(t, Mood::Bad, why, vec![])),
            None => side.kid(kv(t, "Triangles", text("Counting", body()).ink(t.ink3))),
        };
        let out = w.asm.as_ref().map_or_else(|| bodies(w).iter().filter(|g| g.body.sheet).count(), |a| a.placed().iter().filter(|p| p.body.sheet).count());
        if out > 0 && matches!(e.skins, Some(Ok(_))) { side = side.kid(note(t, Mood::Warn, &if out == 1 { "The surface is left out, it has no thickness".to_string() } else { format!("{out} surfaces are left out, they have no thickness") }, vec![])); }
        side = side.kid(kv(t, "Off by at most", value(t, format!("{} mm", fmt(FINE[e.fine].1, 3)))));
    }
    if way.id != "picture" && way.id != "text" { let n = w.asm.as_ref().map_or_else(|| bodies(w).len(), |a| a.pieces.len()); if n > 1 { side = side.kid(kv(t, "Bodies", value(t, n.to_string()))); } let s = w.bounds().size(); side = side.kid(kv(t, "Size", value(t, format!("{} × {} × {}", fmt(s.x, 1), fmt(s.y, 1), fmt(s.z, 1))))); }
    if let Some(o) = crate::foreign::other(way.end) { side = side.kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 10.0, 0.0)).kid(para(o.keeps(), size(14.0), t.ink2)).kid(note(t, Mood::Warn, &o.untried(), vec![]).margin(12.0, 0.0, 0.0, 0.0)); }
    if way.id == "picture" { side = side.kid(para("For a page or a shop, with real light and real surfaces:", size(14.0), t.ink2).margin(0.0, 0.0, 10.0, 0.0)).kid(btn(t, Some("sun"), "Make a real picture", Look::Plain, act(|a| a.open_picture()))); }
    if way.id == "drawing" { side = side.kid(para(if w.sheets().is_empty() { "It is laid out by itself, and you can change everything on it before you save it." } else { if w.asm.is_some() { "This assembly has one already. It follows its parts." } else { "This part has one already. It follows the part." } }, size(14.0), t.ink2).margin(10.0, 0.0, 0.0, 0.0)); }
    if way.id == "text" { side = side.kid(kv(t, "Parts", value(t, a.works.len().to_string()))); }
    if w.asm.is_none() && w.failed() > 0 && way.id != "text" {
        let say = if w.pale { "A step does not fit. The file would hold the last shape that worked." } else { "A step does not fit. The file would be without it." };
        side = side.kid(note(t, Mood::Warn, say, vec![chip(t, None, "Show the step", act(|a| { a.sheet = None; a.dirty = true; a.show_trouble(); }))]).margin(12.0, 0.0, 0.0, 0.0));
    }
    let ready = !tri || matches!(e.skins, Some(Ok(_)));
    let foot = row().pads(12.0, 24.0, 16.0, 24.0).gap(10.0).line_top(t.line2).kid(off(btn(t, Some(if way.id == "drawing" { "drawing" } else { "export" }), if way.id == "drawing" { "Open the drawing" } else { "Save file" }, Look::Main, act(|a| a.ask_export())), !ready)).kid(line("The next export starts with this choice", size(14.0), t.ink3));
    over(v, 760.0, &format!("Export {}", w.part.name), col().shrink(1.0).kid(para("What is it for?", body(), t.ink2).margin(-6.0, 24.0, 10.0, 24.0)).kid(row().align(Put::Start).gap(20.0).pads(4.0, 24.0, 14.0, 24.0).scroll().kid(list).kid(side)).kid(foot.shrink(0.0)))
}

/// Moves every body to its place. That takes a while for a large assembly, so it is not done where the window waits for it.
fn settle(list: &[Goes]) -> Result<Vec<Goes>, String> {
    let cx = Ctx::new(0, Cancel::default());
    list.iter().map(|g| {
        let body = match &g.place {
            Some(t) if *t != kern_math::Transform::IDENTITY => {
                // every feature keeps its number
                let mut same: Vec<(u32, u32)> = g.body.face_tags.iter().chain(&g.body.edge_tags).flatten().map(|f| (*f, *f)).collect();
                same.sort_unstable();
                same.dedup();
                Occt.transform(&cx, &g.body, t, &same).map_err(|e| format!("{}: {}", g.name, e.message))?
            }
            _ => g.body.clone(),
        };
        Ok(Goes { name: g.name.clone(), material: g.material.clone(), color: g.color, faces: g.faces.clone(), count: g.count, body, place: None })
    }).collect()
}
pub fn painted(l: &[(u32, app_doc::Wear)]) -> Vec<(usize, [u8; 3])> { l.iter().map(|(f, w)| (*f as usize, w.rgb())).collect() }
/// Exact shapes with their names, and what they look like. A material shows by its colour, unless nobody has chosen one.
fn step(list: &[Goes]) -> Result<Vec<u8>, String> {
    let list = settle(list)?;
    let parts: Vec<Named<'_, kern_occt::Body>> = list.iter().map(|b| Named { name: &b.name, bodies: std::slice::from_ref(&b.body) }).collect();
    let bytes = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &parts).map_err(|e| e.message)?;
    let looks: Vec<_> = list.iter().map(|g| app_doc::stepfile::Paint { color: g.color.or_else(|| crate::picture::chosen(&g.material).then(|| material(&g.material).look.rgb())), faces: g.faces.clone(), count: g.count, stuff: Some(material(&g.material)).filter(|m| crate::picture::chosen(m.id) && m.density > 0.0).map(|m| (m.name.to_string(), m.density)) }).collect();
    Ok(match String::from_utf8(bytes) { Ok(t) => app_doc::stepfile::paint(&t, &looks).into_bytes(), Err(e) => e.into_bytes() })
}
fn bodies(w: &crate::work::Work) -> Vec<Goes> {
    if let Some(a) = &w.asm {
        return a.placed().into_iter().map(|p| Goes { body: p.body, place: Some(p.place), name: p.name, material: p.material, color: p.color, count: p.count, faces: p.faces })
            .chain(a.cable_bodies().0.iter().map(|c| Goes { count: 0, body: c.body.clone(), place: None, name: c.name.clone(), material: String::new(), color: Some(c.color), faces: vec![] })).collect();
    }
    let all = w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).count();
    w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).map(|s| Goes { name: if all == 1 { w.part.name.clone() } else { w.body_name(s.solid.id) }, material: w.part.material_of(s.solid.id).to_string(), color: w.part.look(s.solid.id).rgb(), faces: painted(&crate::wear::faces_of(&w.part, &s.solid)), count: s.solid.faces.len(), body: s.solid.body.clone(), place: None }).collect()
}

impl App {
    pub fn open_export(&mut self) {
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        let Some(w) = self.work() else { self.tell("Open a part first", None); return };
        if w.bounds().is_empty() { self.tell("There is nothing solid to export yet", None); return; }
        let way = WAYS.iter().position(|q| q.id == self.set.export && !(w.asm.is_some() && crate::foreign::other(q.end).is_some())).unwrap_or(0);
        self.export = Some(Export { way, fine: (self.set.fine as usize).min(FINE.len() - 1), lay: self.set.lay, asked: None, skins: None });
        self.sheet = Some(Sheet::Export);
        self.prepare_export();
    }
    /// Works out the triangles as soon as it is known how fine they should be.
    fn prepare_export(&mut self) {
        self.dirty = true;
        let Some(w) = self.work() else { return };
        let Some(e) = &self.export else { return };
        let now = (w.id, w.no, e.fine);
        if !matches!(WAYS[e.way].id, "print" | "stl") || e.asked == Some(now) { return; }
        // a surface has no thickness, so there is nothing of it to print
        let (all, fine) = (bodies(w), FINE[e.fine]);
        let list: Vec<Goes> = all.iter().filter(|g| !g.body.sheet).cloned().collect();
        if list.is_empty() && !all.is_empty() { if let Some(e) = &mut self.export { (e.asked, e.skins) = (Some(now), Some(Err("A surface cannot be printed. Give it a thickness first.".into()))); } return; }
        if let Some(e) = &mut self.export { (e.asked, e.skins) = (Some(now), None); }
        self.worker.later(move |_| { let r = settle(&list).and_then(|l| skins(&l, fine.1, fine.2)).map(Arc::new); move |a: &mut App| if let Some(e) = &mut a.export && e.asked == Some(now) { e.skins = Some(r); a.dirty = true; } });
    }
    pub fn ask_export(&mut self) {
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let way = &WAYS[e.way];
        // the triangles are still being made
        if matches!(way.id, "print" | "stl") && !matches!(e.skins, Some(Ok(_))) { return; }
        if way.id == "drawing" { self.set.export = way.id.into(); self.keep_settings(); self.open_paper(); return; }
        let name = format!("{}.{}", crate::files::safe(if way.id == "text" && !self.file.name.is_empty() { &self.file.name } else { &w.part.name }), way.end);
        (self.set.export, self.set.fine, self.set.lay) = (way.id.into(), e.fine as u32, e.lay);
        self.keep_settings();
        crate::dialog::save(self, "Export", &name, (way.label, way.end), |a, p| a.write_export(p));
    }
    pub fn write_export(&mut self, p: PathBuf) {
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let way = &WAYS[e.way];
        let p = if p.extension().is_some() { p } else { p.with_extension(way.end) };
        let (list, title, lay, apart) = (bodies(w), w.part.name.clone(), e.lay, w.cases().next().is_some() || w.asm.is_some());
        let tri = match &e.skins { Some(Ok(s)) => Some(s.clone()), _ => None };
        let text = (way.id == "text").then(|| self.project());
        let id = way.id;
        let away = crate::foreign::other(way.end).map(|o| (o, w.part.clone()));
        self.sheet = None;
        self.dirty = true;
        if id == "picture" { self.wants.push(Want::Picture(p)); return; }
        if let Some((o, part)) = away { self.send_foreign(o, part, p); return; }
        let hold = self.long(format!("Writing {}", p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned())));
        self.worker.later(move |_| {
            let bytes = match (id, tri, text) {
                ("print", Some(s), _) => Ok(three_mf(&title, &s, &places(&s, lay, apart))),
                ("stl", Some(s), _) => Ok(stl(&s, &places(&s, lay, apart))),
                ("text", _, Some(t)) => Ok(t.write().into_bytes()),
                ("step", ..) => step(&list),
                _ => Err("the triangles are not ready".into()),
            };
            let r = bytes.and_then(|b| app_doc::file::replace(&p, &b));
            move |a: &mut App| { drop(hold); a.exported(&p, r) }
        });
    }
    pub fn exported(&mut self, p: &Path, r: Result<(), String>) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        match r { Err(e) => self.tell(&format!("{name} could not be written: {e}"), None), Ok(()) => { let q = p.to_path_buf(); let s = format!("{name} is in {}", p.parent().map_or(String::new(), crate::files::short)); self.tell(&s, Some(("Show it", act(move |a| a.show_file(&q))))); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cube() -> Skin {
        let at: Vec<Vec3> = (0..8).map(|i| Vec3::new((i & 1) as f64 * 30.0, (i >> 1 & 1) as f64 * 20.0, (i >> 2 & 1) as f64 * 5.0 + 7.0)).collect();
        let tri = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
        Skin { name: "A <box>".into(), material: "steel".into(), color: Some([200, 55, 45]), rests: vec![(-Vec3::X, 100.0), (Vec3::Z, 600.0)], at, tri }
    }
    #[test]
    fn corners_are_shared_and_gaps_are_seen() {
        let c = cube();
        // every triangle with corners of its own, as faces of a body bring them
        let loose: Vec<Vec3> = c.tri.iter().flatten().map(|i| c.at[*i as usize]).collect();
        let (at, tri) = join(&loose, &(0..12).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect::<Vec<_>>());
        assert_eq!((at.len(), tri.len()), (8, 12));
        assert!(closed(&tri) && !closed(&tri[1..]));
        // a hair apart, to every side of every place
        let off: Vec<Vec3> = loose.iter().enumerate().map(|(i, p)| { let k = |n: usize| [0.0, 3e-7, -3e-7, 1e-17][(i / n) % 4]; *p + Vec3::new(k(1), k(3), k(7)) }).collect();
        let (at, tri) = join(&off, &(0..12).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect::<Vec<_>>());
        assert!(at.len() == 8 && closed(&tri));
        // but nothing that is a place of its own
        assert_eq!(join(&[Vec3::ZERO, Vec3::X * 1e-5], &[]).0.len(), 2);
    }
    #[test]
    fn it_lies_on_its_largest_side() {
        let s = [cube()];
        let b = stl(&s, &places(&s, true, false));
        assert_eq!(b.len(), 84 + 12 * 50);
        let z: Vec<f32> = (0..12).flat_map(|i| (1..4).map(move |k| 84 + i * 50 + k * 12 + 8)).map(|i| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])).collect();
        assert_eq!((z.iter().copied().fold(f32::MAX, f32::min), z.iter().copied().fold(f32::MIN, f32::max)), (0.0, 5.0));
    }
    #[test]
    fn a_case_and_its_lid_lie_side_by_side() {
        let mut lid = cube();
        lid.rests = vec![(Vec3::Y, 900.0)];
        let s = [cube(), lid, cube()];
        let to = places(&s, true, true);
        let b: Vec<[Vec3; 2]> = s.iter().zip(&to).map(|(s, q)| { let c = |f: fn(f64, f64) -> f64, v: f64| s.at.iter().map(|p| at(*p, q)).fold(Vec3::new(v, v, v), |b, p| Vec3::new(f(b.x, p.x), f(b.y, p.y), f(b.z, p.z))); [c(f64::min, f64::MAX), c(f64::max, f64::MIN)] }).collect();
        for (i, a) in b.iter().enumerate() {
            assert!(a[0].z.abs() < 1e-9 && a[0].x > -1e-9 && a[0].y > -1e-9);
            for c in &b[..i] { assert!(a[0].x >= c[1].x + GAP - 1e-9 || c[0].x >= a[1].x + GAP - 1e-9 || a[0].y >= c[1].y + GAP - 1e-9 || c[0].y >= a[1].y + GAP - 1e-9); }
        }
        assert!((b[1][1].z - 20.0).abs() < 1e-9 && (b[0][1].z - 5.0).abs() < 1e-9);
    }
    #[test]
    fn a_package_can_be_opened_again() {
        let b = three_mf("Test & more", &[cube()], &places(&[cube()], false, false));
        assert_eq!(&b[..4], b"PK\x03\x04");
        assert_eq!(crc(b"123456789"), 0xcbf4_3926);
        // read it as any program does: from the list at the end
        let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let h = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
        let end = b.len() - 22;
        assert_eq!((&b[end..end + 4], h(end + 10)), (&b"PK\x05\x06"[..], 3));
        let mut at = u(end + 16);
        let mut last = String::new();
        for _ in 0..3 {
            assert_eq!(&b[at..at + 4], b"PK\x01\x02");
            let (sum, packed, full, name, from) = (u(at + 16), u(at + 20), u(at + 24), h(at + 28), u(at + 42));
            let data = from + 30 + h(from + 26) + h(from + 28);
            let t = miniz_oxide::inflate::decompress_to_vec(&b[data..data + packed]).unwrap();
            assert_eq!((t.len(), crc(&t) as usize), (full, sum));
            last = String::from_utf8(t).unwrap();
            at += 46 + name;
        }
        assert!(last.contains("name=\"A &lt;box&gt;\"") && last.matches("<vertex ").count() == 8 && last.matches("<triangle ").count() == 12);
    }
}
