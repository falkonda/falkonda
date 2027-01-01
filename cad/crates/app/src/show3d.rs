//! Files that others look at: glTF for websites, presentations and Blender, and USD for phones and films. Both get the shapes as
//! triangles with smooth directions, the names, and how everything looks. A part that stands somewhere several times is in the file once.
//!
//! Both want metres and Y upwards, and here everything is in millimetres with Z upwards. The points themselves are turned, so that
//! nobody finds a part lying on its side.
use ecad_say::{code, plain, say, word};
use app_doc::pic::Wear;
use kern_math::{Transform, Vec3};
use kern_occt::show::{Fine, show};
use std::fmt::Write;

/// Who wrote the file.
const MAKER: &str = code("Falkonda");

/// The triangles of one body, sorted by what they look like.
pub struct Form { at: Vec<[f32; 3]>, out: Vec<[f32; 3]>, looks: Vec<(Wear, Vec<[u32; 3]>)>, /** It has no inside, so it shows from both sides. */ open: bool }
/// One body where it stands. `rows` turn and `shift` moves, in metres.
struct Stands { name: String, form: usize, cols: [Vec3; 3], shift: Vec3 }
pub struct Scene { title: String, forms: Vec<Form>, stands: Vec<Stands> }

/// What goes in: a body, where it stands, how it looks, and its faces that look different.
pub struct Thing<'a> { pub name: &'a str, pub body: &'a kern_occt::Body, pub place: Transform, pub look: Wear, pub faces: &'a [(usize, Wear)] }

/// From millimetres with Z upwards to metres with Y upwards.
fn turned(v: Vec3) -> Vec3 { Vec3::new(v.x, v.z, -v.y) }
fn small(v: Vec3) -> [f32; 3] { [v.x as f32, v.y as f32, v.z as f32] }

impl Scene {
    pub fn new(title: &str, things: &[Thing<'_>], chord: f64, turn: f64) -> Result<Self, String> {
        let mut s = Self { title: title.into(), forms: vec![], stands: vec![] };
        // the same body in the same dress is one shape, however often it stands there
        let mut had: std::collections::HashMap<*const (), Vec<(usize, usize)>> = Default::default();
        for (i, t) in things.iter().enumerate() {
            let l = had.entry(std::ptr::from_ref(&**t.body).cast()).or_default();
            let form = match l.iter().find(|(k, _)| things[*k].look == t.look && things[*k].faces == t.faces) {
                Some(f) => f.1,
                None => { s.forms.push(Form::new(t, chord, turn).map_err(|e| format!("{}: {e}", t.name))?); l.push((i, s.forms.len() - 1)); s.forms.len() - 1 }
            };
            // the axes of the file are turned ones, so x stays, y was z, and z was -y
            let m = |v: Vec3| turned(t.place.vector(v));
            s.stands.push(Stands { name: t.name.into(), form, cols: [m(Vec3::X), m(Vec3::Z), m(-Vec3::Y)], shift: turned(t.place.point(Vec3::ZERO)) * 0.001 });
        }
        if s.triangles() == 0 { return Err(word!("there is nothing in it that could be shown").into()); }
        Ok(s)
    }
    /// All that are seen, each copy counted.
    pub fn triangles(&self) -> usize { self.stands.iter().map(|s| self.forms[s.form].looks.iter().map(|l| l.1.len()).sum::<usize>()).sum() }
    /// All looks that are used, each once.
    fn looks(&self) -> Vec<(Wear, bool)> {
        let mut out = vec![];
        for f in &self.forms { for l in &f.looks { if !out.contains(&(l.0, f.open)) { out.push((l.0, f.open)); } } }
        out
    }
    /// The lowest and the highest corner of everything.
    fn reach(&self) -> (Vec3, Vec3) {
        let (mut a, mut b) = (Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN));
        for s in &self.stands { for p in &self.forms[s.form].at {
            let p = s.cols[0] * f64::from(p[0]) + s.cols[1] * f64::from(p[1]) + s.cols[2] * f64::from(p[2]) + s.shift;
            a = Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z));
            b = Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z));
        } }
        (a, b)
    }
}
impl Form {
    fn new(t: &Thing<'_>, chord: f64, turn: f64) -> Result<Self, String> {
        let s = show(t.body, Fine { chord, turn, small: 0.0 }).map_err(|e| e.message)?;
        let mut of = vec![t.look; s.faces.len()];
        for (i, w) in t.faces { if let Some(q) = of.get_mut(*i) { *q = *w; } }
        let mut looks: Vec<(Wear, Vec<[u32; 3]>)> = vec![];
        for q in &s.tri {
            let w = of.get(s.face[q[0] as usize] as usize).copied().unwrap_or(t.look);
            match looks.iter_mut().find(|l| l.0 == w) { Some(l) => l.1.push(*q), None => looks.push((w, vec![*q])) }
        }
        let unit = |v: Vec3| small(turned(v).normalized().unwrap_or(Vec3::Y));
        Ok(Self { at: s.at.iter().map(|p| small(turned(*p) * 0.001)).collect(), out: s.out.iter().map(|v| unit(*v)).collect(), looks, open: t.body.sheet })
    }
    fn reach(&self) -> ([f32; 3], [f32; 3]) { self.at.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), p| (std::array::from_fn(|i| a[i].min(p[i])), std::array::from_fn(|i| b[i].max(p[i])))) }
}

/// Colour as light, how much it is a metal, how rough, and how much one sees of it.
fn seen(w: Wear) -> ([f32; 3], f32, f32, f32) {
    let (rgb, metal, rough) = match w { Wear::Paint(c) => (c, 0.0, 0.45), Wear::Coat(c) => c.seen() };
    let light = rgb.map(|v| { let v = f32::from(v) / 255.0; if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    (light, metal, rough, if w.clear() { 0.3 } else { 1.0 })
}
fn called(w: Wear) -> String { match w { Wear::Paint(c) => plain!("Colour {:02x}{:02x}{:02x}", c[0], c[1], c[2]), Wear::Coat(c) => crate::view::picture::full_name(c).into() } }

// ---- glTF ----

fn quoted(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => { let _ = write!(o, "\\u{:04x}", c as u32); } c => o.push(c) } }
    o.push('"');
    o
}
/// A number that is one in every language. Turned axes give zeros with a sign.
fn num(v: f64) -> String { if v == 0.0 || !v.is_finite() { "0".into() } else { format!("{v}") } }

/// One file with everything in it (`.glb`).
pub fn glb(s: &Scene) -> Result<Vec<u8>, String> {
    let looks = s.looks();
    let (mut bin, mut views, mut reads, mut meshes): (Vec<u8>, Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![], vec![]);
    let mut view = |bin: &mut Vec<u8>, from: usize, target: u32| { views.push(format!("{{\"buffer\":0,\"byteOffset\":{from},\"byteLength\":{},\"target\":{target}}}", bin.len() - from)); while bin.len() % 4 != 0 { bin.push(0); } views.len() - 1 };
    for f in &s.forms {
        let from = bin.len();
        for p in f.at.iter().flatten() { bin.extend(p.to_le_bytes()); }
        let v = view(&mut bin, from, 34962);
        let (a, b) = f.reach();
        let three = |p: [f32; 3]| format!("[{},{},{}]", p[0], p[1], p[2]);
        reads.push(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":{},\"max\":{}}}", f.at.len(), three(a), three(b)));
        let from = bin.len();
        for p in f.out.iter().flatten() { bin.extend(p.to_le_bytes()); }
        let v = view(&mut bin, from, 34962);
        reads.push(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}", f.out.len()));
        let (at, out) = (reads.len() - 2, reads.len() - 1);
        let mut l = vec![];
        for (w, t) in &f.looks {
            let from = bin.len();
            let short = f.at.len() < 65535;
            for i in t.iter().flatten() { if short { bin.extend((*i as u16).to_le_bytes()); } else { bin.extend(i.to_le_bytes()); } }
            let v = view(&mut bin, from, 34963);
            reads.push(format!("{{\"bufferView\":{v},\"componentType\":{},\"count\":{},\"type\":\"SCALAR\"}}", if short { 5123 } else { 5125 }, t.len() * 3));
            l.push(format!("{{\"attributes\":{{\"POSITION\":{at},\"NORMAL\":{out}}},\"indices\":{},\"material\":{}}}", reads.len() - 1, looks.iter().position(|q| *q == (*w, f.open)).unwrap_or(0)));
        }
        meshes.push(format!("{{\"primitives\":[{}]}}", l.join(",")));
    }
    let mats: Vec<String> = looks.iter().map(|(w, open)| {
        let (c, metal, rough, alpha) = seen(*w);
        format!("{{\"name\":{},\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},{alpha}],\"metallicFactor\":{metal},\"roughnessFactor\":{rough}}}{}{}}}", quoted(&called(*w)), c[0], c[1], c[2], if alpha < 1.0 { ",\"alphaMode\":\"BLEND\"" } else { "" }, if *open { ",\"doubleSided\":true" } else { "" })
    }).collect();
    let nodes: Vec<String> = s.stands.iter().map(|q| {
        let still = q.cols == [Vec3::X, Vec3::Y, Vec3::Z] && q.shift == Vec3::ZERO;
        let m: Vec<String> = q.cols.iter().chain([&q.shift]).enumerate().flat_map(|(i, c)| [num(c.x), num(c.y), num(c.z), if i == 3 { "1" } else { "0" }.to_string()]).collect();
        format!("{{\"name\":{},\"mesh\":{}{}}}", quoted(&q.name), q.form, if still { String::new() } else { format!(",\"matrix\":[{}]", m.join(",")) })
    }).chain([format!("{{\"name\":{},\"children\":[{}]}}", quoted(&s.title), (0..s.stands.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(","))]).collect();
    let mut json = format!("{{\"asset\":{{\"version\":\"2.0\",\"generator\":{}}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        quoted(MAKER), s.stands.len(), nodes.join(","), meshes.join(","), mats.join(","), reads.join(","), views.join(","), bin.len()).into_bytes();
    while json.len() % 4 != 0 { json.push(b' '); }
    let all = 12 + 8 + json.len() + 8 + bin.len();
    let n = |v: usize| u32::try_from(v).map(u32::to_le_bytes).map_err(|_| say!("it has more than 4 GB, which this kind of file cannot hold. Choose a coarser one"));
    let mut out = Vec::with_capacity(all);
    out.extend(b"glTF\x02\0\0\0");
    out.extend(n(all)?);
    out.extend(n(json.len())?);
    out.extend(b"JSON");
    out.extend(json);
    out.extend(n(bin.len())?);
    out.extend(b"BIN\0");
    out.extend(bin);
    Ok(out)
}

// ---- USD ----

/// Names there are words without spaces, each once among its neighbours.
fn word(s: &str, had: &mut std::collections::HashSet<String>) -> String {
    let mut w: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if w.is_empty() || w.starts_with(|c: char| c.is_ascii_digit()) { w.insert(0, '_'); }
    (1..).map(|i| if i == 1 { w.clone() } else { format!("{w}_{i}") }).find(|n| had.insert(n.clone())).unwrap_or(w)
}
/// A text of USD. Quotes and line breaks cannot end it.
fn told(s: &str) -> String { format!("\"{}\"", s.chars().map(|c| match c { '"' => "\\\"".to_string(), '\\' => "\\\\".into(), c if (c as u32) < 32 => " ".into(), c => c.to_string() }).collect::<String>()) }

/// The scene as text (`.usda`). `ground` puts it with its middle on the floor, as a phone wants it that places it in a room.
pub fn usda(s: &Scene, ground: bool) -> String {
    let mut had = Default::default();
    let top = word(&s.title, &mut had);
    let three = |p: &[f32; 3]| format!("({}, {}, {})", p[0], p[1], p[2]);
    let mut o = format!("#usda 1.0\n(\n    defaultPrim = \"{top}\"\n    metersPerUnit = 1\n    upAxis = \"Y\"\n    customLayerData = {{\n        string creator = {}\n    }}\n)\n\ndef Xform \"{top}\" (\n    displayName = {}\n    kind = \"{}\"\n)\n{{\n", told(MAKER), told(&s.title), if s.stands.len() > 1 { "assembly" } else { "component" });
    if ground {
        let (a, b) = s.reach();
        let _ = writeln!(o, "    double3 xformOp:translate = ({}, {}, {})\n    uniform token[] xformOpOrder = [\"xformOp:translate\"]", num(-(a.x + b.x) / 2.0), num(-a.y), num(-(a.z + b.z) / 2.0));
    }
    let mut own = Default::default();
    // the first that stands somewhere has the shape, and its copies point there
    let mut first: Vec<Option<String>> = s.forms.iter().map(|_| None).collect();
    for q in &s.stands {
        let n = word(&q.name, &mut own);
        let row = |v: Vec3, w: u8| format!("({}, {}, {}, {w})", num(v.x), num(v.y), num(v.z));
        let place = format!("matrix4d xformOp:transform = ( {}, {}, {}, {} )\n        uniform token[] xformOpOrder = [\"xformOp:transform\"]", row(q.cols[0], 0), row(q.cols[1], 0), row(q.cols[2], 0), row(q.shift, 1));
        if let Some(f) = &first[q.form] {
            let _ = writeln!(o, "    def Xform \"{n}\" (\n        displayName = {}\n    )\n    {{\n        {place}\n        def \"Shape\" (\n            instanceable = true\n            references = </{top}/{f}/Shape>\n        )\n        {{\n        }}\n    }}", told(&q.name));
            continue;
        }
        let f = &s.forms[q.form];
        let _ = writeln!(o, "    def Xform \"{n}\" (\n        displayName = {}\n    )\n    {{\n        {place}\n        def Xform \"Shape\"\n        {{\n", told(&q.name));
        // what is used several times may only point to what it has in itself, so every shape has its own looks
        let mut colors = Default::default();
        let names: Vec<String> = f.looks.iter().map(|l| word(&called(l.0), &mut colors)).collect();
        let looks = format!("/{top}/{n}/Shape/Looks");
        o += "            def Scope \"Looks\"\n            {\n";
        for ((w, _), m) in f.looks.iter().zip(&names) {
            let (c, metal, rough, alpha) = seen(*w);
            let _ = writeln!(o, "                def Material \"{m}\"\n                {{\n                    token outputs:surface.connect = <{looks}/{m}/Surface.outputs:surface>\n                    def Shader \"Surface\"\n                    {{\n                        uniform token info:id = \"UsdPreviewSurface\"\n                        color3f inputs:diffuseColor = {}\n                        float inputs:metallic = {metal}\n                        float inputs:roughness = {rough}\n                        float inputs:opacity = {alpha}\n                        token outputs:surface\n                    }}\n                }}", three(&c));
        }
        o += "            }\n            def Mesh \"Mesh\" (\n                prepend apiSchemas = [\"MaterialBindingAPI\"]\n            )\n            {\n";
        let list = |o: &mut String, head: &str, l: &mut dyn Iterator<Item = String>| { let _ = write!(o, "                {head} = ["); for (i, s) in l.enumerate() { if i > 0 { o.push_str(", "); } o.push_str(&s); } o.push_str("]\n"); };
        let count: usize = f.looks.iter().map(|l| l.1.len()).sum();
        let (a, b) = f.reach();
        list(&mut o, "float3[] extent", &mut [a, b].iter().map(three));
        list(&mut o, "int[] faceVertexCounts", &mut (0..count).map(|_| "3".to_string()));
        list(&mut o, "int[] faceVertexIndices", &mut f.looks.iter().flat_map(|l| l.1.iter().flatten()).map(u32::to_string));
        list(&mut o, "point3f[] points", &mut f.at.iter().map(three));
        list(&mut o, "normal3f[] normals", &mut f.out.iter().map(three));
        let _ = writeln!(o, "                uniform token subdivisionScheme = \"none\"\n                uniform bool doubleSided = {}", u8::from(f.open));
        let _ = writeln!(o, "                rel material:binding = <{looks}/{}>", names.first().map_or("", |n| n));
        if f.looks.len() > 1 {
            o += "                uniform token subsetFamily:materialBind:familyType = \"partition\"\n";
            let mut from = 0;
            for (i, (_, t)) in f.looks.iter().enumerate() {
                let _ = writeln!(o, "                def GeomSubset \"Look_{}\" (\n                    prepend apiSchemas = [\"MaterialBindingAPI\"]\n                )\n                {{\n                    uniform token elementType = \"face\"\n                    uniform token familyName = \"materialBind\"", i + 1);
                list(&mut o, "    int[] indices", &mut (from..from + t.len()).map(|i| i.to_string()));
                let _ = writeln!(o, "                    rel material:binding = <{looks}/{}>\n                }}", names[i]);
                from += t.len();
            }
        }
        o += "            }\n        }\n    }\n";
        first[q.form] = Some(n);
    }
    o += "}\n";
    o
}

/// The scene as a package for phones (`.usdz`): a ZIP archive in which nothing is packed, and every file begins at a multiple of 64.
pub fn usdz(s: &Scene) -> Result<Vec<u8>, String> {
    const NAME: &[u8] = b"model.usda";
    let data = usda(s, true).into_bytes();
    let (len, sum) = (u32::try_from(data.len()).map_err(|_| say!("it has more than 4 GB, which this kind of file cannot hold. Choose a coarser one"))?, crate::export::crc(&data));
    let pad = (64 - (30 + NAME.len() + 4) % 64) % 64;
    let mut h = vec![];
    for v in [10u16, 0, 0, 0, 33] { h.extend(v.to_le_bytes()); }
    for v in [sum, len, len] { h.extend(v.to_le_bytes()); }
    h.extend((NAME.len() as u16).to_le_bytes());
    let mut out = b"PK\x03\x04".to_vec();
    out.extend(&h);
    out.extend((pad as u16 + 4).to_le_bytes());
    out.extend(NAME);
    // a field that says nothing fills the gap
    out.extend([0x86, 0x19]);
    out.extend((pad as u16).to_le_bytes());
    out.extend(std::iter::repeat_n(0u8, pad));
    out.extend(&data);
    let at = u32::try_from(out.len()).map_err(|_| say!("it has more than 4 GB, which this kind of file cannot hold. Choose a coarser one"))?;
    out.extend(b"PK\x01\x02\x14\0");
    out.extend(&h);
    out.extend([0u8; 16]);
    out.extend(NAME);
    let size = out.len() as u32 - at;
    out.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    for v in [size, at] { out.extend(v.to_le_bytes()); }
    out.extend([0, 0]);
    Ok(out)
}
