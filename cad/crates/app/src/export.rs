//! Handing a part on. The question is what it is for, not which kind of file that needs.
use ecad_say::{Said, say};
use crate::app::{App, Sheet, Want};
use crate::kit::*;
use crate::show3d::{Scene, Thing};
use crate::show_page::{Load, Wish};
use crate::theme::*;
use crate::view::V;
use crate::view::sheets::over;
use app_doc::Wear;
use app_doc::tables::material;
use app_ui::el::{Cursor, Put, col, icon, row, text};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_occt::show::{Fine, show};
use kern_script::kernel::{Cancel, Ctx, Format, Kernel, Part as Named};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Way { id: &'static str, icon: &'static str, name: Said, say: Said, label: Said, end: &'static str }
const WAYS: [Way; 12] = [
    Way { id: "print", icon: "printer", name: say!("3D printing"), say: say!("Units, names and colours travel along"), label: say!("3MF"), end: "3mf" },
    Way { id: "page", icon: "people", name: say!("Somebody without this program"), say: say!("Opens in any browser: turn, cut open, measure, move"), label: Said::same("HTML"), end: "html" },
    Way { id: "stl", icon: "mesh", name: say!("An older slicer"), say: say!("Only the triangles"), label: say!("STL"), end: "stl" },
    Way { id: "step", icon: "export", name: say!("Another CAD program or a machine shop"), say: say!("Exact faces, no steps"), label: say!("STEP"), end: "step" },
    Way { id: "robot", icon: "motor", name: say!("A robot simulator"), say: say!("ROS, Gazebo, MuJoCo and Isaac Sim, with joints and masses"), label: say!("URDF"), end: "urdf" },
    Way { id: "glb", icon: "turn", name: say!("A website or a presentation"), say: say!("Turns in a browser, PowerPoint or Blender"), label: Said::same("GLB"), end: "glb" },
    Way { id: "usd", icon: "phone", name: say!("A phone, to see it in the room"), say: say!("In its true size through the camera"), label: Said::same("USDZ"), end: "usdz" },
    Way { id: "drawing", icon: "drawing", name: say!("A workshop drawing"), say: say!("Views, sizes and tolerances on paper"), label: say!("PDF"), end: "pdf" },
    Way { id: "fusion", icon: "export", name: say!("Fusion 360"), say: say!("Exact faces, with parameters and sketches"), label: say!("F3D"), end: "f3d" },
    Way { id: "solidworks", icon: "export", name: say!("SolidWorks"), say: say!("Exact faces, with parameters and sketches"), label: say!("SLDPRT"), end: "sldprt" },
    Way { id: "picture", icon: "image", name: say!("A picture"), say: say!("The view as it is now, twice as large"), label: say!("PNG"), end: "png" },
    Way { id: "text", icon: "script", name: say!("Backup or Git"), say: say!("All steps as text, readable in ten years"), label: say!("Text"), end: crate::files::END },
];
const FINE: [(Said, f64, f64); 3] = [(say!("Coarse"), 0.1, 0.5), (say!("Fine"), 0.02, 0.25), (say!("Finest"), 0.005, 0.12)];
/// Millimetres between two bodies on the plate of the printer.
const GAP: f64 = 5.0;

/// Triangles of one body with shared corners.
pub struct Skin { pub name: String, pub material: String, /** Its own, if it does not look like its material. */ pub color: Option<[u8; 3]>, pub at: Vec<Vec3>, pub tri: Vec<[u32; 3]>, /** Direction and size of the flat faces it can lie on. */ pub rests: Vec<(Vec3, f64)> }

/// The triangles for what was chosen: bare ones for a printer, or with everything one sees.
#[derive(Clone)]
enum Made { Skins(Arc<Vec<Skin>>), Scene(Arc<Scene>), Page(Arc<app_page::pack::Model>, /** How many bytes the file takes. */ usize) }
impl Made { fn count(&self) -> usize { match self { Made::Skins(s) => s.iter().map(|s| s.tri.len()).sum(), Made::Scene(s) => s.triangles(), Made::Page(m, _) => m.stands.iter().map(|s| m.forms[s.form as usize].faces.iter().map(|f| f.tri.len()).sum::<usize>()).sum() } } }
/// Which of the two a way needs, if any.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Needs { Skins, Scene, Page }
fn needs(id: &str) -> Option<Needs> { match id { "print" | "stl" => Some(Needs::Skins), "glb" | "usd" => Some(Needs::Scene), "page" => Some(Needs::Page), _ => None } }
/// What was chosen, and the triangles for it.
pub struct Export { way: usize, fine: usize, lay: bool, /** All sizes of the part, one file each. */ every: bool, /** The sizes of the drawing go into a STEP file. */ sizes: bool, /** What goes into a page for the browser. */ page: Wish, asked: Option<(u32, u64, usize, Needs, Wish)>, made: Option<Result<Made, Said>>, /** For a simulator. */ pub robot: crate::robots::Choice }

/// Corners of neighbouring faces become one, which every slicer wants. The same corner can come a hair apart from each face, when they
/// were moved there on different ways: what is no farther apart than a millionth of a millimetre is the same.
pub fn join(at: &[Vec3], tri: &[[u32; 3]]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let (out, to) = same(at);
    let t = tri.iter().map(|t| t.map(|i| to[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    (out, t)
}
/// The places without those that are the same, and which of them each one is.
pub fn same(at: &[Vec3]) -> (Vec<Vec3>, Vec<u32>) {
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
    (out, to)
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
pub struct Goes { name: String, material: String, color: Option<[u8; 3]>, /** Faces that look different, and how many there are. */ faces: Vec<(usize, [u8; 3])>, count: usize, /** The same with everything one sees of it. */ look: Wear, skins: Vec<(usize, Wear)>, body: kern_occt::Body, /** Where it still has to be moved to. */ place: Option<kern_math::Transform> }

fn skins(bodies: &[Goes], chord: f64, turn: f64) -> Result<Vec<Skin>, Said> {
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

/// A body as it lies on the plate of a printer.
pub struct Laid<'a> { pub name: &'a str, pub material: &'a str, pub color: Option<[u8; 3]>, pub shape: app_print::Shape<'a>, pub place: app_print::Place }
/// Bodies as 3MF, just as they lie there.
pub fn placed(title: &str, all: &[Laid]) -> Vec<u8> {
    let skins: Vec<Skin> = all.iter().map(|l| Skin { name: l.name.into(), material: l.material.into(), color: l.color, at: l.shape.points.iter().map(|p| Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))).collect(), tri: l.shape.tri.to_vec(), rests: vec![] }).collect();
    let to: Vec<Place> = all.iter().map(|l| { let m = &l.place; let row = |k: usize| Vec3::new(m[k], m[k + 1], m[k + 2]); ([row(0), row(4), row(8)], Vec3::new(-m[3], -m[7], -m[11])) }).collect();
    three_mf(title, &skins, &to)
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

/// A surface: there is nothing of it to print. A mesh with holes is still a mesh, and can be saved.
/// A robot is an assembly. Other programs get a whole assembly as STEP.
fn fits(w: &crate::work::Work, q: &Way) -> bool { if w.asm.is_some() { crate::foreign::other(q.end).is_none() } else { q.id != "robot" } }
fn bare(b: &kern_occt::Body) -> bool { b.sheet && b.mesh().is_none() }
pub fn sheet(v: &mut V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let (Some(w), Some(e)) = (a.work(), &a.export) else { return vec![] };
    let mut list = col().grow(1.0).gap(2.0).margin(0.0, 0.0, 0.0, -12.0);
    // In a low window everything still has to be seen at once, so only the chosen one says more.
    let low = a.size.y < 760.0;
    for (i, q) in WAYS.iter().enumerate() {
        // other programs get a whole assembly as STEP
        if !fits(w, q) { continue; }
        let on = i == e.way;
        let r = row().id(("way", q.id)).pad(12.0, if low { 3.0 } else { 6.0 }).gap(13.0).round(9.0).cursor(Cursor::Hand).click(act(move |a| { if let Some(e) = &mut a.export { e.way = i; } a.prepare_export(); }))
            .kid(icon(q.icon, 25.0).ink(if on { t.blue_ink } else { t.ink2 })).kid(col().grow(1.0).kid(para(&q.name, bold(), t.ink)).kids((on || !low).then(|| para(&q.say, size(14.0), t.ink2)))).kid(text(if q.id == "robot" { Said::known(e.robot.form.name()) } else { q.label.clone() }, if on { bold() } else { body() }).ink(if on { t.blue_ink } else { t.ink2 }));
        list = list.kid(if on { r.fill(t.blue_soft).ring(1.5, t.blue) } else { r.hover(t.hover) });
    }
    let way = &WAYS[e.way];
    let mut side = col().w(260.0).shrink(0.0);
    let tri = needs(way.id);
    let every = e.every && goes_every(way.id, w);
    if goes_every(way.id, w) {
        let on = e.every;
        side = side.kid(switch(t, say!("All {} sizes", w.part.variants.len()), on, act(move |a| { if let Some(e) = &mut a.export { e.every = !on; } a.dirty = true; })).min_h(38.0))
            .kid(para(if on { say!("One file for each size, named after it") } else { say!("Only the size that shows") }, size(14.0), t.ink3)).kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
    }
    if tri == Some(Needs::Page) { side = page_side(v, e, side); }
    else if let Some(tri) = tri {
        side = side.kid(row().h(30.0).kid(line(say!("Fineness"), body(), t.ink2))).kid(seg(t, "fineness", true, FINE.iter().enumerate().map(|(i, f)| (None, f.0.clone(), i == e.fine, act(move |a| { if let Some(e) = &mut a.export { e.fine = i; } a.prepare_export(); }))).collect()));
        if tri == Needs::Skins {
            let on = e.lay;
            let apart = a.work().is_some_and(|w| w.cases().next().is_some() || w.built.as_ref().is_some_and(|b| !b.moulds.is_empty()) || w.asm.is_some());
            side = side.kid(switch(t, if apart { say!("Laid out for printing") } else { say!("Put it on its best side") }, on, act(move |a| { if let Some(e) = &mut a.export { e.lay = !on; } a.dirty = true; })).min_h(38.0));
        }
        side = side.kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
        side = match &e.made {
            Some(Ok(s)) => side.kid(kv(t, say!("Triangles"), value(t, wide(s.count() as f64)))),
            Some(Err(why)) => side.kid(note(t, Mood::Bad, why, vec![])),
            None => side.kid(kv(t, say!("Triangles"), text(say!("Counting"), body()).ink(t.ink3))),
        };
        let out = w.asm.as_ref().map_or_else(|| bodies(w).iter().filter(|g| bare(&g.body)).count(), |a| a.placed().iter().filter(|p| bare(&p.body)).count());
        if out > 0 && matches!(e.made, Some(Ok(Made::Skins(_)))) { side = side.kid(note(t, Mood::Warn, &if out == 1 { say!("The surface is left out, it has no thickness") } else { say!("{out} surfaces are left out, they have no thickness") }, vec![])); }
        if matches!(e.made, Some(Ok(Made::Skins(_)))) && bodies(w).iter().any(|g| g.body.sheet && !bare(&g.body)) { side = side.kid(note(t, Mood::Warn, say!("The mesh has holes, so a printer does not know its inside. Repair mesh closes them."), vec![])); }
        side = side.kid(kv(t, say!("Off by at most"), value(t, say!("{} mm", fmt(FINE[e.fine].1, 3)))));
    }
    if !matches!(way.id, "picture" | "text" | "robot") { let n = w.asm.as_ref().map_or_else(|| bodies(w).len(), |a| a.pieces.len()); if n > 1 { side = side.kid(kv(t, say!("Bodies"), value(t, n.to_string()))); } let s = w.bounds().size(); side = side.kid(kv(t, say!("Size"), value(t, format!("{} × {} × {}", fmt(s.x, 1), fmt(s.y, 1), fmt(s.z, 1))))); }
    if let Some(o) = crate::foreign::other(way.end) { side = side.kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 10.0, 0.0)).kid(para(o.keeps(), size(14.0), t.ink2)).kid(note(t, Mood::Warn, &o.untried(), vec![]).margin(12.0, 0.0, 0.0, 0.0)); }
    if way.id == "step" && w.asm.is_none() {
        let (n, on) = (w.sheets().iter().map(|s| s.sizes.len()).sum::<usize>(), e.sizes);
        side = side.kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
        side = if n > 0 && every { side.kid(para(say!("The sizes and tolerances of its drawing go only into the file of a single size."), size(14.0), t.ink2)) }
            else if n > 0 { side.kid(switch(t, say!("Sizes and tolerances"), on, act(move |a| { if let Some(e) = &mut a.export { e.sizes = !on; } a.dirty = true; })).id("step-sizes").min_h(38.0)).kid(para(say!("Those of its drawing, tied to the faces, so that machines and measuring programs can read them (AP242)."), size(14.0), t.ink2)) }
            else { side.kid(para(say!("Sizes and tolerances go along if the part has a drawing."), size(14.0), t.ink2)).kid(row().margin(10.0, 0.0, 0.0, 0.0).kid(btn(t, Some("drawing"), say!("Make a drawing"), Look::Plain, act(|a| a.open_paper())))) };
    }
    if way.id == "usd" { side = side.kid(para(say!("It stands with its middle on the floor. Send it to an iPhone or iPad and open it there. Android takes the GLB."), size(14.0), t.ink2).margin(10.0, 0.0, 0.0, 0.0)); }
    if way.id == "picture" { side = side.kid(para(say!("For a page or a shop, with real light and real surfaces:"), size(14.0), t.ink2).margin(0.0, 0.0, 10.0, 0.0)).kid(btn(t, Some("sun"), say!("Make a real picture"), Look::Plain, act(|a| a.open_picture()))); }
    if way.id == "drawing" { side = side.kid(para(if w.sheets().is_empty() { say!("It is laid out by itself, and you can change everything on it before you save it.") } else { if w.asm.is_some() { say!("This assembly has one already. It follows its parts.") } else { say!("This part has one already. It follows the part.") } }, size(14.0), t.ink2).margin(10.0, 0.0, 0.0, 0.0)); }
    if way.id == "text" { side = side.kid(kv(t, say!("Parts"), value(t, a.works.len().to_string()))); }
    if way.id == "robot" && let Some(m) = &w.asm { side = side.kid(crate::robots::side(a, t, m, &e.robot)); }
    if w.asm.is_none() && w.failed() > 0 && way.id != "text" {
        let say = if w.pale { say!("A step does not fit. The file would hold the last shape that worked.") } else { say!("A step does not fit. The file would be without it.") };
        side = side.kid(note(t, Mood::Warn, say, vec![chip(t, None, say!("Show the step"), act(|a| { a.sheet = None; a.dirty = true; a.show_trouble(); }))]).margin(12.0, 0.0, 0.0, 0.0));
    }
    let ready = (tri.is_none() || matches!(e.made, Some(Ok(_)))) && (way.id != "robot" || e.robot.ready());
    let foot = row().pads(12.0, 24.0, 16.0, 24.0).gap(10.0).line_top(t.line2).kid(off(btn(t, Some(if way.id == "drawing" { "drawing" } else { "export" }), if way.id == "drawing" { say!("Open the drawing") } else { say!("Save file") }, Look::Main, act(|a| a.ask_export())), !ready)).kid(line(say!("The next export starts with this choice"), size(14.0), t.ink3));
    over(v, 760.0, &say!("Export {}", if every { w.part.name.clone() } else { w.part.called() }), col().shrink(1.0).kid(para(say!("What is it for?"), body(), t.ink2).margin(-6.0, 24.0, 10.0, 24.0)).kid(row().align(Put::Start).gap(20.0).pads(4.0, 24.0, 14.0, 24.0).scroll().kid(list).kid(side)).kid(foot.shrink(0.0)))
}

/// What one should know before a page for the browser leaves the house, and what goes into it.
fn page_side(v: &V<'_>, e: &Export, mut side: El) -> El {
    let (t, p) = (v.t, e.page);
    let wish = |f: fn(&mut Wish)| act(move |a| { if let Some(e) = &mut a.export { f(&mut e.page); } a.prepare_export(); });
    let pinned = v.a.work().map_or(0, |w| w.remarks().len());
    let off = v.a.work().map_or(0.1, |w| Load::off(w.bounds().size().norm()));
    side = side.kid(row().h(30.0).kid(line(say!("Shape"), body(), t.ink2))).kid(seg(t, "page-shape", true, vec![(None, say!("Exact"), p.exact, wish(|p| p.exact = true)), (None, say!("Rounded"), !p.exact, wish(|p| p.exact = false))]));
    side = side.kid(if p.exact { note(t, Mood::Warn, say!("Whoever gets this file can measure the exact shape and rebuild it. Choose “Rounded” if they should only look at it."), vec![]) } else { note(t, Mood::Plain, &say!("Only to look at: the shape is off by up to {} mm, and there is no measuring.", fmt(off, 2)), vec![]) }.margin(8.0, 0.0, 6.0, 0.0));
    side = side.kid(switch(t, say!("Names and materials"), p.names, wish(|p| p.names = !p.names)).id("page-names").min_h(38.0)).kid(if pinned > 0 { switch(t, say!("Notes ({pinned})"), p.notes, wish(|p| p.notes = !p.notes)).id("page-notes").min_h(38.0) } else { row().min_h(38.0).justify(Put::Between).kid(line(say!("Notes"), body(), t.ink)).kid(link(t, say!("Pin one to a place"), act(|a| { a.sheet = None; a.open_remarks(); }))) }).kid(para(say!("What is hidden stays out of the file."), size(14.0), t.ink2)).kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
    match &e.made {
        Some(Ok(Made::Page(m, n))) => side.kid(kv(t, say!("Parts"), value(t, m.parts().to_string()))).kid(kv(t, say!("File"), value(t, mega(*n)))),
        Some(Err(why)) => side.kid(note(t, Mood::Bad, why, vec![])),
        _ => side.kid(kv(t, say!("File"), text(say!("Working it out"), body()).ink(t.ink3))),
    }
}
fn mega(n: usize) -> String { let m = n as f64 / 1e6; format!("{} MB", fmt(m, if m < 10.0 { 1 } else { 0 })) }

/// Moves every body to its place. That takes a while for a large assembly, so it is not done where the window waits for it.
fn settle(list: &[Goes]) -> Result<Vec<Goes>, Said> {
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
        Ok(Goes { name: g.name.clone(), material: g.material.clone(), color: g.color, faces: g.faces.clone(), count: g.count, look: g.look, skins: g.skins.clone(), body, place: None })
    }).collect()
}
fn scene(title: &str, list: &[Goes], chord: f64, turn: f64) -> Result<Scene, String> {
    let things: Vec<Thing<'_>> = list.iter().map(|g| Thing { name: &g.name, body: &g.body, place: g.place.unwrap_or(kern_math::Transform::IDENTITY), look: g.look, faces: &g.skins }).collect();
    Scene::new(title, &things, chord, turn)
}
pub fn painted(l: &[(u32, app_doc::Wear)]) -> Vec<(usize, [u8; 3])> { l.iter().map(|(f, w)| (*f as usize, w.rgb())).collect() }
/// Exact shapes with their names, and what they look like. A material shows by its colour, unless nobody has chosen one.
pub fn step(list: &[Goes]) -> Result<Vec<u8>, Said> {
    let list = settle(list)?;
    let parts: Vec<Named<'_, kern_occt::Body>> = list.iter().map(|b| Named { name: &b.name, bodies: std::slice::from_ref(&b.body) }).collect();
    let bytes = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &parts).map_err(|e| e.message)?;
    let looks: Vec<_> = list.iter().map(|g| app_doc::stepfile::Paint { color: g.color.or_else(|| crate::picture::chosen(&g.material).then(|| material(&g.material).look.rgb())), faces: g.faces.clone(), count: g.count, stuff: Some(material(&g.material)).filter(|m| crate::picture::chosen(m.id) && m.density > 0.0).map(|m| (m.name.to_string(), m.density)) }).collect();
    Ok(match String::from_utf8(bytes) { Ok(t) => app_doc::stepfile::paint(&t, &looks).into_bytes(), Err(e) => e.into_bytes() })
}
/// The same file with the sizes and tolerances of the drawing, and what there is to say about them.
fn with_sizes(b: Vec<u8>, of: Option<(crate::paper::Made, Vec<app_engine::Solid>)>, sheets: &[Arc<app_paper::Sheet>]) -> (Vec<u8>, Said) {
    let Some((made, bodies)) = of else { return (b, say!("The part was still being built, so its sizes stayed out")) };
    let (told, left) = crate::paper::carried(&made, &bodies, sheets);
    let text = match String::from_utf8(b) { Ok(t) => t, Err(e) => return (e.into_bytes(), say!("Its sizes stayed out")) };
    let (text, n) = app_doc::pmi::write(&text, &told);
    let left = left + told.len() - n;
    let note = say!("{n} size or tolerance is in it|{n} sizes and tolerances are in it"); (text.into_bytes(), if left > 0 { note.then(say!("{left} has no word in STEP|{left} have no word in STEP"), ", ") } else { note })
}
pub fn bodies(w: &crate::work::Work) -> Vec<Goes> {
    if let Some(a) = &w.asm {
        return a.placed().into_iter().map(|p| Goes { body: p.body, place: Some(p.place), name: p.name, material: p.material, color: p.color, count: p.count, faces: p.faces, look: p.look, skins: p.skins })
            .chain(a.cable_bodies().0.iter().map(|c| Goes { count: 0, body: c.body.clone(), place: None, name: c.name.clone(), material: String::new(), color: Some(c.color), faces: vec![], look: app_doc::Wear::Paint(c.color), skins: vec![] })).collect();
    }
    let all = w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).count();
    w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).map(|s| Goes { name: if all == 1 { w.part.called() } else { String::from(w.body_name(s.solid.id)) }, material: w.part.material_of(s.solid.id).to_string(), color: w.part.look(s.solid.id).rgb(), faces: painted(&crate::wear::faces_of(&w.part, &s.solid)), count: s.solid.faces.len(), look: crate::work::shows(&w.part, s.solid.id), skins: crate::wear::faces_of(&w.part, &s.solid).into_iter().map(|(f, w)| (f as usize, w)).collect(), body: s.solid.body.clone(), place: None }).collect()
}

/// Whether a part has several sizes that can go out this way.
fn goes_every(way: &str, w: &crate::work::Work) -> bool { w.asm.is_none() && w.part.variants.len() > 1 && matches!(way, "print" | "stl" | "step") }
/// The bodies of a size that was built beside the window.
fn bodies_of(p: &app_doc::Part, b: &app_engine::Built) -> Vec<Goes> {
    let all: Vec<_> = b.bodies.iter().filter(|s| !p.look(s.id).hide).collect();
    all.iter().enumerate().map(|(i, s)| Goes {
        name: Some(p.look(s.id).name).filter(|n| !n.is_empty()).or_else(|| p.norm_name(s.id).map(String::from)).unwrap_or_else(|| if all.len() == 1 { p.called() } else { format!("{} {}", p.called(), i + 1) }),
        material: p.material_of(s.id).to_string(), color: p.look(s.id).rgb(), faces: painted(&crate::wear::faces_of(p, s)), count: s.faces.len(), look: crate::work::shows(p, s.id), skins: crate::wear::faces_of(p, s).into_iter().map(|(f, w)| (f as usize, w)).collect(), body: s.body.clone(), place: None,
    }).collect()
}
/// One size as a file of this kind.
pub fn size_bytes(way: &str, fine: usize, lay: bool, p: &app_doc::Part, b: &app_engine::Built) -> Result<Vec<u8>, Said> {
    if let Some((step, why)) = b.trouble(p) { return Err(say!("{step}: {why}")); }
    let list = bodies_of(p, b);
    if way == "step" { return step(&list); }
    let list: Vec<Goes> = list.into_iter().filter(|g| !g.body.sheet).collect();
    if list.is_empty() { return Err(say!("a surface has no thickness to print")); }
    let f = &FINE[fine.min(FINE.len() - 1)];
    let s = skins(&list, f.1, f.2)?;
    let to = places(&s, lay, p.steps.iter().any(|s| matches!(s.does, app_doc::Does::Case(_)) && !s.off));
    Ok(if way == "stl" { stl(&s, &to) } else { three_mf(&p.called(), &s, &to) })
}
/// Every size in a file of its own beside `to`, named after it. Gives what was written, and what was not with the reason.
pub fn write_sizes(engine: &app_engine::Engine, rows: &[app_doc::Part], way: &str, fine: usize, lay: bool, to: &Path) -> (Vec<PathBuf>, Vec<(String, Said)>) {
    let (stem, end) = (to.file_stem().unwrap_or_default().to_string_lossy().into_owned(), to.extension().unwrap_or_default().to_string_lossy().into_owned());
    // two names can be the same once they are names of files
    let mut had = std::collections::HashSet::new();
    let files: Vec<PathBuf> = rows.iter().map(|p| { let n = crate::files::safe(&format!("{stem} {}", p.variant.and_then(|i| p.variants.get(i)).map_or("", |q| &q.name))); let n = (1..).map(|i| if i == 1 { n.clone() } else { format!("{n} {i}") }).find(|n| had.insert(n.to_lowercase())).unwrap_or_default(); to.with_file_name(format!("{n}.{end}")) }).collect();
    let r = app_engine::family::family(engine, rows, &Cancel::default(), |i, b| size_bytes(way, fine, lay, &rows[i], &b).and_then(|b| app_doc::file::replace(&files[i], &b)));
    let (mut out, mut bad) = (vec![], vec![]);
    for ((r, f), p) in r.into_iter().zip(files).zip(rows) { match r.unwrap_or_else(|| Err(say!("it could not be built"))) { Ok(()) => out.push(f), Err(e) => bad.push((p.variant.and_then(|i| p.variants.get(i)).map_or(String::new(), |q| q.name.clone()), e)) } }
    (out, bad)
}

/// The pieces of a mould, each as a file of its own: exact, and as triangles on the side on which it is printed.
pub fn mould_files(w: &crate::work::Work, step_no: u32, to: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, Said> {
    let (dir, stem) = (to.parent().unwrap_or(Path::new("")), to.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()));
    let tri = to.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl"));
    w.shown.iter().filter(|s| s.solid.id.step == step_no).map(|s| {
        let name = w.body_name(s.solid.id);
        let g = [Goes { name: name.english().to_string(), material: String::new(), color: None, faces: vec![], count: s.solid.faces.len(), body: s.solid.body.clone(), look: crate::work::shows(&w.part, s.solid.id), skins: vec![], place: None }];
        let bytes = if tri { let k = skins(&g, FINE[1].1, FINE[1].2)?; stl(&k, &places(&k, true, true)) } else { step(&g)? };
        Ok((dir.join(format!("{stem} {}.{}", crate::files::safe(&name.english().to_lowercase()), if tri { "stl" } else { "step" })), bytes))
    }).collect()
}

impl App {
    /// All sizes as files beside this one.
    pub fn write_every(&mut self, p: PathBuf) {
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let way = &WAYS[e.way];
        let p = if p.extension().is_some() { p } else { p.with_extension(way.end) };
        let (rows, id, fine, lay): (Vec<_>, _, _, _) = ((0..w.part.variants.len()).filter_map(|i| w.part.row(i)).collect(), way.id, e.fine, e.lay);
        self.sheet = None;
        self.dirty = true;
        let hold = self.long(say!("Writing {} sizes", rows.len()));
        self.worker.later(move |engine| {
            let (out, bad) = write_sizes(engine, &rows, id, fine, lay, &p);
            move |a: &mut App| {
                drop(hold);
                let mut why: Vec<Said> = bad.iter().take(2).map(|b| say!("{} ({})", Said::name(b.0.clone()), b.1)).collect();
                if bad.len() > 2 { why.push(say!("and {} more", bad.len() - 2)); }
                let why = Said::join(why, ", ");
                let Some(first) = out.first().cloned() else { a.tell(say!("No size could be written: {why}"), None); return };
                let mut s = say!("{n} file is in {}|{n} files are in {}", first.parent().map_or(String::new(), crate::files::short), n = out.len());
                if !bad.is_empty() { s = s.then(say!("Not written: {why}"), ". "); }
                a.tell(s, Some((say!("Show them"), act(move |a| a.show_file(&first)))));
            }
        });
    }
    /// Every piece of the mould that is being looked at, beside each other in one folder.
    pub fn save_mould(&mut self) {
        let Some((id, app_doc::steps::Does::Mould(q))) = self.tool_step().map(|s| (s.id, &s.does)) else { return };
        let way = if q.cast == app_doc::mould::Cast::Inject { (Said::same("STEP"), "step") } else { (say!("STL for a 3D printer"), "stl") };
        let Some(w) = self.work() else { return };
        let name = Said::from(format!("{} mould.{}", crate::files::safe(&w.part.called()), way.1));
        crate::dialog::save(self, say!("Save each piece"), name, way, move |a, p| {
            let Some(w) = a.work() else { return };
            let r = mould_files(w, id, &p).and_then(|l| { for (p, b) in &l { app_doc::file::replace(p, b)?; } l.first().map(|f| (f.0.clone(), l.len())).ok_or(say!("there is no mould yet")) });
            match r { Err(e) => a.tell(say!("The pieces could not be written: {e}"), None), Ok((f, n)) => { let place = f.parent().map_or(String::new(), crate::files::short); a.tell(say!("{n} piece is in {place}|{n} pieces are in {place}"), Some((say!("Show them"), act(move |a| a.show_file(&f))))); } }
        });
    }
    pub fn open_export(&mut self) {
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        let Some(w) = self.work() else { self.tell(say!("Open a part first"), None); return };
        if w.bounds().is_empty() { self.tell(say!("There is nothing solid to export yet"), None); return; }
        let way = WAYS.iter().position(|q| q.id == self.set.export && fits(w, q)).unwrap_or(0);
        self.export = Some(Export { way, fine: (self.set.fine as usize).min(FINE.len() - 1), lay: self.set.lay, every: false, sizes: true, page: Wish { exact: self.set.page_exact, names: self.set.page_names, notes: self.set.page_notes }, asked: None, made: None, robot: crate::robots::Choice::new(&self.set.robot) });
        self.sheet = Some(Sheet::Export);
        self.prepare_export();
    }
    /// The same with the page for the browser chosen.
    pub fn export_page(&mut self) { self.open_export(); if let (Some(e), Some(i)) = (&mut self.export, WAYS.iter().position(|w| w.id == "page")) { e.way = i; } self.prepare_export(); }
    /// Works out the triangles as soon as it is known how fine they should be.
    fn prepare_export(&mut self) {
        self.dirty = true;
        let Some(w) = self.work() else { return };
        let Some(e) = &self.export else { return };
        if WAYS[e.way].id == "robot" { self.prepare_robot(); return; }
        let Some(what) = needs(WAYS[e.way].id) else { return };
        let now = (w.id, w.no, e.fine, what, e.page);
        if e.asked == Some(now) { return; }
        if what == Needs::Page {
            let names = self.names_of_parts();
            let Some(w) = self.work_mut() else { return };
            let l = Load::new(w, now.4, &names);
            if let Some(e) = &mut self.export { (e.asked, e.made) = (Some(now), None); }
            self.worker.later(move |_| { let r = l.model().map(|m| { let n = app_page::html::page(&m, Some(&app_page::poster::png(&m))).len(); Made::Page(Arc::new(m), n) }).map_err(Said::known); move |a: &mut App| if let Some(e) = &mut a.export && e.asked == Some(now) { e.made = Some(r); a.dirty = true; } });
            return;
        }
        let (all, fine, title) = (bodies(w), FINE[e.fine].clone(), w.part.name.clone());
        if what == Needs::Scene {
            if let Some(e) = &mut self.export { (e.asked, e.made) = (Some(now), None); }
            self.worker.later(move |_| { let r = scene(&title, &all, fine.1, fine.2).map(|s| Made::Scene(Arc::new(s))).map_err(Said::known); move |a: &mut App| if let Some(e) = &mut a.export && e.asked == Some(now) { e.made = Some(r); a.dirty = true; } });
            return;
        }
        // a surface has no thickness, so there is nothing of it to print
        let list: Vec<Goes> = all.iter().filter(|g| !bare(&g.body)).cloned().collect();
        if list.is_empty() && !all.is_empty() { if let Some(e) = &mut self.export { (e.asked, e.made) = (Some(now), Some(Err(say!("A surface cannot be printed. Give it a thickness first.")))); } return; }
        if let Some(e) = &mut self.export { (e.asked, e.made) = (Some(now), None); }
        self.worker.later(move |_| { let r = settle(&list).and_then(|l| skins(&l, fine.1, fine.2)).map(|s| Made::Skins(Arc::new(s))); move |a: &mut App| if let Some(e) = &mut a.export && e.asked == Some(now) { e.made = Some(r); a.dirty = true; } });
    }
    pub fn ask_export(&mut self) {
        let (Some(_), Some(e)) = (self.work(), &self.export) else { return };
        let way = &WAYS[e.way];
        // the triangles are still being made
        if needs(way.id).is_some() && !matches!(e.made, Some(Ok(_))) { return; }
        if way.id == "drawing" { self.set.export = way.id.into(); self.keep_settings(); self.open_paper(); return; }
        let (label, end) = if way.id == "robot" { (Said::known(e.robot.form.name()), e.robot.form.end()) } else { (way.label.clone(), way.end) };
        if way.id == "robot" { if !e.robot.ready() { return; } self.set.robot = end.into(); }
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let every = e.every && goes_every(way.id, w);
        let called = if every { w.part.name.clone() } else { w.part.called() };
        let name = format!("{}.{}", crate::files::safe(if way.id == "text" && !self.file.name.is_empty() { Said::from(&self.file.name) } else { Said::from(&called) }), end);
        (self.set.export, self.set.fine, self.set.lay, self.set.page_exact, self.set.page_names, self.set.page_notes) = (way.id.into(), e.fine as u32, e.lay, e.page.exact, e.page.names, e.page.notes);
        self.keep_settings();
        if every { crate::dialog::save(self, say!("Every size gets a file, and its name behind this one"), Said::from(&name), (way.label.clone(), way.end), |a, p| a.write_every(p)); return; }
        crate::dialog::save(self, say!("Export"), Said::from(&name), (label.clone(), end), |a, p| a.write_export(p));
    }
    pub fn write_export(&mut self, p: PathBuf) {
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let way = &WAYS[e.way];
        if way.id == "robot" { self.write_robot(p); return; }
        let p = if p.extension().is_some() { p } else { p.with_extension(way.end) };
        let (list, title, lay, apart) = (bodies(w), w.part.called(), e.lay, w.cases().next().is_some() || w.asm.is_some());
        let tri = match &e.made { Some(Ok(s)) => Some(s.clone()), _ => None };
        // a USD file can also be text, for those who look into it
        let as_text = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("usda"));
        let text = (way.id == "text").then(|| self.project());
        let id = way.id;
        let sizes = (id == "step" && e.sizes && w.asm.is_none() && !w.sheets().is_empty()).then(|| (self.paper_of(), w.sheets().clone()));
        let away = crate::foreign::other(way.end).map(|o| (o, w.part.clone()));
        self.sheet = None;
        self.dirty = true;
        if id == "picture" { self.wants.push(Want::Picture(p)); return; }
        if let Some((o, part)) = away { self.send_foreign(o, part, p); return; }
        let hold = self.long(say!("Writing {}", p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned())));
        self.worker.later(move |_| {
            let mut more = None;
            let bytes = match (id, tri, text) {
                ("print", Some(Made::Skins(s)), _) => Ok(three_mf(&title, &s, &places(&s, lay, apart))),
                ("stl", Some(Made::Skins(s)), _) => Ok(stl(&s, &places(&s, lay, apart))),
                ("glb", Some(Made::Scene(s)), _) => crate::show3d::glb(&s).map_err(Said::known),
                ("usd", Some(Made::Scene(s)), _) => if as_text { Ok(crate::show3d::usda(&s, false).into_bytes()) } else { crate::show3d::usdz(&s).map_err(Said::known) },
                ("page", Some(Made::Page(m, _)), _) => Ok(app_page::html::page(&m, Some(&app_page::poster::png(&m))).into_bytes()),
                ("text", _, Some(t)) => Ok(t.write().into_bytes()),
                ("step", ..) => step(&list).map(|b| match sizes { Some((of, sheets)) => { let (b, s) = with_sizes(b, of, &sheets); more = Some(s); b } None => b }),
                _ => Err(say!("the triangles are not ready")),
            };
            let r = bytes.and_then(|b| app_doc::file::replace(&p, &b));
            move |a: &mut App| { drop(hold); let good = r.is_ok(); a.exported(&p, r); if let (true, Some(s), Some(say)) = (good, more, &mut a.say) { say.text = std::mem::take(&mut say.text).then(s, ". "); say.until += 3000.0; } }
        });
    }
    pub fn exported(&mut self, p: &Path, r: Result<(), Said>) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        match r { Err(e) => self.tell(&say!("{name} could not be written: {e}"), None), Ok(()) => { let q = p.to_path_buf(); let s = say!("{name} is in {}", p.parent().map_or(String::new(), crate::files::short)); self.tell(&s, Some((say!("Show it"), act(move |a| a.show_file(&q))))); } }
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
