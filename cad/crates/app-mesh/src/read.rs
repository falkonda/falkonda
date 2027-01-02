//! The files that hold triangles.
use ecad_say::{Said, say};
use crate::Mesh;
use kern_math::{Aabb3, Transform, Vec3};
use std::collections::HashMap;
use std::io::Read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Stl, Obj, ThreeMf, Ply, Dae }
impl Kind {
    pub const ENDS: [&'static str; 5] = ["stl", "obj", "3mf", "ply", "dae"];
    pub fn of(end: &str) -> Option<Self> { Some(match end.to_ascii_lowercase().as_str() { "stl" => Self::Stl, "obj" => Self::Obj, "3mf" => Self::ThreeMf, "ply" => Self::Ply, "dae" => Self::Dae, _ => return None }) }
}
/// One thing in a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body { pub name: String, pub color: Option<[u8; 3]>, pub mesh: Mesh }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meshes { pub bodies: Vec<Body>, /** How many mm one unit is, if the file says it. Then it is in mm already. */ pub unit: Option<f64> }

/// What a number in a file can mean, and how many millimetres that is.
pub const UNITS: [(&str, f64); 4] = [("mm", 1.0), ("cm", 10.0), ("m", 1000.0), (ecad_say::word!("inch"), 25.4)];
impl Meshes {
    /// How long, deep and high all of it is, in units of the file.
    pub fn size(&self) -> Vec3 { let b = Aabb3::from_points(self.bodies.iter().flat_map(|b| b.mesh.triangles.iter().flatten().map(|c| b.mesh.corners[*c as usize]))); if b.is_empty() { Vec3::ZERO } else { b.size() } }
    /// Which of the units it most likely is in: millimetres, unless nothing in it would be larger than one of them.
    pub fn guess(&self) -> usize { let s = self.size(); if self.unit.is_none() && s.x.max(s.y).max(s.z) < 1.0 { 2 } else { 0 } }
}

/// More than this no part has, and no memory should be asked for it.
const MOST: usize = 60_000_000;

pub fn read(kind: Kind, b: &[u8]) -> Result<Meshes, Said> {
    let mut m = match kind { Kind::Stl => stl(b)?, Kind::Obj => obj(b)?, Kind::ThreeMf => threemf(b)?, Kind::Ply => ply(b)?, Kind::Dae => crate::dae::read(b)? };
    for q in &mut m.bodies {
        let n = q.mesh.corners.len() as u32;
        q.mesh.triangles.retain(|t| t.iter().all(|c| *c < n));
        let bad: Vec<bool> = q.mesh.corners.iter().map(|c| !c.is_finite() || c.norm() > 1e9).collect();
        if bad.contains(&true) { q.mesh.triangles.retain(|t| !t.iter().any(|c| bad[*c as usize])); for (c, b) in q.mesh.corners.iter_mut().zip(bad) { if b { *c = Vec3::ZERO; } } }
    }
    m.bodies.retain(|b| !b.mesh.triangles.is_empty());
    if m.bodies.is_empty() { Err(say!("there are no triangles in it")) } else { Ok(m) }
}

fn stl(b: &[u8]) -> Result<Meshes, Said> {
    let int = |at: usize| b.get(at..at + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    let n = int(80).unwrap_or(0) as usize;
    // some binary files begin with the word of the others, so what counts is whether the length fits
    let text = b.trim_ascii_start().starts_with(b"solid") && !(n > 0 && b.len() == 84 + 50 * n) && b.windows(5).take(4000).any(|w| w == b"facet");
    if text { return stl_text(b); }
    if b.len() < 84 { return Err(say!("it is cut off")); }
    let real = |at: usize| f64::from(f32::from_bits(int(at).unwrap_or(0)));
    let mut m = Mesh::default();
    // a file that was cut off still has what is in it
    let n = n.min((b.len() - 84) / 50);
    m.corners.reserve(3 * n);
    for i in 0..n {
        let at = 84 + 50 * i + 12;
        let c = m.corners.len() as u32;
        for k in 0..3 { m.corners.push(Vec3::new(real(at + 12 * k), real(at + 12 * k + 4), real(at + 12 * k + 8))); }
        m.triangles.push([c, c + 1, c + 2]);
    }
    Ok(Meshes { bodies: vec![Body { mesh: m, ..Body::default() }], unit: None })
}
fn stl_text(b: &[u8]) -> Result<Meshes, Said> {
    let s = String::from_utf8_lossy(b);
    let mut out = Meshes::default();
    let mut now = Body::default();
    let mut row: Vec<Vec3> = vec![];
    for l in s.lines() {
        let l = l.trim();
        let mut w = l.split_whitespace();
        match w.next().map(str::to_ascii_lowercase).as_deref() {
            Some("solid") => now.name = l[5..].trim().to_string(),
            Some("vertex") => { let v: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect(); if let [x, y, z, ..] = v[..] { row.push(Vec3::new(x, y, z)); } }
            Some("endloop" | "endfacet") => { if row.len() >= 3 { let c = now.mesh.corners.len() as u32; now.mesh.corners.extend(&row); now.mesh.triangles.extend((1..row.len() as u32 - 1).map(|i| [c, c + i, c + i + 1])); } row.clear(); }
            Some("endsolid") => out.bodies.push(std::mem::take(&mut now)),
            _ => {}
        }
    }
    out.bodies.push(now);
    Ok(out)
}

fn obj(b: &[u8]) -> Result<Meshes, Said> {
    let s = String::from_utf8_lossy(b);
    let mut all: Vec<Vec3> = vec![];
    let mut parts: Vec<(String, Vec<[u32; 3]>)> = vec![(String::new(), vec![])];
    let mut more = String::new();
    for l in s.lines() {
        // a line that ends with \ goes on in the next one
        if let Some(l) = l.trim_end().strip_suffix('\\') { more.push_str(l); more.push(' '); continue; }
        let whole = std::mem::take(&mut more) + l;
        let mut w = whole.split_whitespace();
        match w.next() {
            Some("v") => { let v: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect(); all.push(if let [x, y, z] = v[..] { Vec3::new(x, y, z) } else { Vec3::ZERO }); }
            Some("f") => {
                let n = all.len() as i64;
                let c: Vec<u32> = w.filter_map(|x| x.split('/').next()?.parse::<i64>().ok()).filter_map(|i| u32::try_from(if i < 0 { n + i } else { i - 1 }).ok()).collect();
                if let Some(p) = parts.last_mut() && c.len() >= 3 { p.1.extend((1..c.len() - 1).map(|i| [c[0], c[i], c[i + 1]])); }
            }
            // groups are often only names for some faces of one thing, so only objects count
            Some("o") => { let n = w.collect::<Vec<_>>().join(" "); if let Some(p) = parts.last_mut() && p.1.is_empty() { p.0 = n; } else { parts.push((n, vec![])); } }
            _ => {}
        }
        if all.len() > MOST { return Err(say!("it is too large")); }
    }
    let one = parts.iter().filter(|p| !p.1.is_empty()).count() <= 1;
    Ok(Meshes { unit: None, bodies: parts.into_iter().filter(|p| !p.1.is_empty()).map(|(name, t)| Body { name, color: None, mesh: if one { Mesh { corners: all.clone(), triangles: t } } else { some(&all, &t) } }).collect() })
}
/// Only the corners that these triangles need.
fn some(all: &[Vec3], t: &[[u32; 3]]) -> Mesh {
    let mut to: HashMap<u32, u32> = HashMap::new();
    let mut m = Mesh::default();
    for q in t { if q.iter().any(|c| *c as usize >= all.len()) { continue; } let q = q.map(|c| *to.entry(c).or_insert_with(|| { m.corners.push(all[c as usize]); m.corners.len() as u32 - 1 })); m.triangles.push(q); }
    m
}

fn threemf(b: &[u8]) -> Result<Meshes, Said> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).map_err(|_| say!("it is damaged"))?;
    let names: Vec<String> = z.file_names().filter_map(|n| Some(n.ok()?.into_owned())).collect();
    let mut open = |name: &str| -> Option<String> { let mut s = vec![]; z.by_name(name).ok()?.take(1 << 31).read_to_end(&mut s).ok()?; Some(String::from_utf8_lossy(&s).into_owned()) };
    // where the model lies is said by the file about how the others belong together
    let main = open("_rels/.rels").and_then(|r| { let d = roxmltree::Document::parse(&r).ok()?; d.descendants().find(|n| n.attribute("Type").is_some_and(|t| t.ends_with("/3dmodel"))).and_then(|n| n.attribute(ecad_say::code("Target"))).map(|t| t.trim_start_matches('/').to_string()) })
        .or_else(|| names.iter().find(|n| n.ends_with(".model")).cloned()).ok_or(say!("there is no model in it"))?;
    let mut texts: HashMap<String, String> = HashMap::new();
    for n in names.iter().filter(|n| n.ends_with(".model")) { if let Some(t) = open(n) { texts.insert(n.clone(), t); } }
    let docs: HashMap<&str, roxmltree::Document<'_>> = texts.iter().filter_map(|(n, t)| Some((n.as_str(), roxmltree::Document::parse_with_options(t, roxmltree::ParsingOptions { nodes_limit: u32::MAX, ..Default::default() }).ok()?))).collect();
    let top = docs.get(main.as_str()).ok_or(say!("the model in it cannot be read"))?;
    let unit = match top.root_element().attribute("unit").unwrap_or("millimeter") { "micron" => 1e-3, "centimeter" => 10.0, "inch" => 25.4, "foot" => 304.8, "meter" => 1000.0, _ => 1.0 };
    let mut out = Meshes { bodies: vec![], unit: Some(unit) };
    let scale = Transform::scaling(Vec3::ZERO, unit).unwrap_or(Transform::IDENTITY);
    let mut of = Inside { objects: docs.iter().flat_map(|(f, d)| d.descendants().filter(|n| n.tag_name().name() == "object").filter_map(move |n| Some(((*f, n.attribute("id")?), (d, n))))).collect(), way: vec![], steps: 0, size: 0, out: &mut out.bodies };
    for i in top.descendants().filter(|n| n.has_tag_name(("http://schemas.microsoft.com/3dmanufacturing/core/2015/02", "item")) || n.tag_name().name() == "item") {
        if i.attribute("printable") == Some("0") { continue; }
        of.put(path(&i).unwrap_or(&main), i.attribute("objectid").unwrap_or_default(), &|p| scale.point(moved(i.attribute("transform"), p)), "")?;
    }
    Ok(out)
}
/// The other file in which something lies.
fn path<'a>(n: &roxmltree::Node<'a, '_>) -> Option<&'a str> { n.attributes().find(|a| a.name() == "path").map(|a| a.value().trim_start_matches('/')) }
/// A place after what `transform` says: twelve numbers, row by row.
fn moved(t: Option<&str>, p: Vec3) -> Vec3 {
    let m: Vec<f64> = t.unwrap_or_default().split_whitespace().filter_map(|v| v.parse().ok()).collect();
    if m.len() != 12 { return p; }
    let c = |k: usize| p.x * m[k] + p.y * m[3 + k] + p.z * m[6 + k] + m[9 + k];
    Vec3::new(c(0), c(1), c(2))
}
/// The things in a 3MF file, and what has been made of them. A file of a few lines can name the same one in itself again and again, so what it asks for is counted.
struct Inside<'a, 'o> { objects: HashMap<(&'a str, &'a str), (&'a roxmltree::Document<'a>, roxmltree::Node<'a, 'a>)>, /** Those that are open now. */ way: Vec<roxmltree::Node<'a, 'a>>, steps: usize, size: usize, out: &'o mut Vec<Body> }
impl<'a> Inside<'a, '_> {
    fn put(&mut self, file: &'a str, id: &'a str, at: &dyn Fn(Vec3) -> Vec3, called: &str) -> Result<(), Said> {
        self.steps += 1;
        if self.steps > 100_000 || self.out.len() > 5000 { return Err(say!("it is too large")); }
        let Some((d, o)) = self.objects.get(&(file, id)).copied() else { return Ok(()) };
        if o.attribute("type").is_some_and(|t| t == "support" || t == "other") { return Ok(()); }
        if self.way.len() > 60 || self.way.contains(&o) { return Err(say!("it is damaged")); }
        let name = o.attribute("name").filter(|n| !n.is_empty()).unwrap_or(called).to_string();
        let child = |n: &str| o.children().find(|c| c.tag_name().name() == n);
        if let Some(m) = child("mesh") {
            let number = |n: &roxmltree::Node<'_, '_>, k: &str| n.attribute(k).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
            let count = |n: &roxmltree::Node<'_, '_>, k: &str| n.attribute(k).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(u32::MAX);
            let mut mesh = Mesh::default();
            for v in m.descendants().filter(|n| n.tag_name().name() == "vertex") { mesh.corners.push(at(Vec3::new(number(&v, "x"), number(&v, "y"), number(&v, "z")))); }
            for t in m.descendants().filter(|n| n.tag_name().name() == "triangle") { mesh.triangles.push([count(&t, "v1"), count(&t, "v2"), count(&t, "v3")]); }
            self.size += mesh.corners.len().max(mesh.triangles.len());
            if self.size > MOST { return Err(say!("it is too large")); }
            // mirrored, the inside would be outside
            if (at(Vec3::X) - at(Vec3::ZERO)).cross(at(Vec3::Y) - at(Vec3::ZERO)).dot(at(Vec3::Z) - at(Vec3::ZERO)) < 0.0 { for t in &mut mesh.triangles { t.swap(1, 2); } }
            self.out.push(Body { name, color: color(d, &o), mesh });
            return Ok(());
        }
        let Some(l) = child("components") else { return Ok(()) };
        self.way.push(o);
        for c in l.children().filter(|c| c.tag_name().name() == "component") {
            let t = c.attribute("transform");
            self.put(path(&c).unwrap_or(file), c.attribute("objectid").unwrap_or_default(), &|p| at(moved(t, p)), &name)?;
        }
        self.way.pop();
        Ok(())
    }
}
/// The colour an object has as a whole.
fn color(d: &roxmltree::Document<'_>, o: &roxmltree::Node<'_, '_>) -> Option<[u8; 3]> {
    let (id, n) = (o.attribute("pid")?, o.attribute("pindex").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0));
    let g = d.descendants().find(|n| matches!(n.tag_name().name(), "basematerials" | "colorgroup") && n.attribute("id") == Some(id))?;
    let c = g.children().filter(roxmltree::Node::is_element).nth(n)?;
    let c = c.attribute("displaycolor").or(c.attribute("color"))?.trim_start_matches('#');
    let two = |i: usize| u8::from_str_radix(c.get(i..i + 2)?, 16).ok();
    Some([two(0)?, two(2)?, two(4)?])
}

fn ply(b: &[u8]) -> Result<Meshes, Said> {
    let end = b.windows(10).take(100_000).position(|w| w == b"end_header").ok_or(say!("it does not begin like a PLY file"))?;
    let head = String::from_utf8_lossy(&b[..end]).into_owned();
    let mut at = end + 10;
    while b.get(at).is_some_and(|c| *c != b'\n') { at += 1; }
    at += 1;
    #[derive(Clone, Copy, PartialEq)]
    enum T { I1, U1, I2, U2, I4, U4, F4, F8 }
    let t = |s: &str| Some(match s { "char" | "int8" => T::I1, "uchar" | "uint8" => T::U1, "short" | "int16" => T::I2, "ushort" | "uint16" => T::U2, "int" | "int32" => T::I4, "uint" | "uint32" => T::U4, "float" | "float32" => T::F4, "double" | "float64" => T::F8, _ => return None });
    // what there is, how often, and what each has: a number, or a row of them with its length before
    let mut parts: Vec<(String, usize, Vec<(String, Option<T>, T)>)> = vec![];
    let (mut text, mut big) = (true, false);
    for l in head.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[..] {
            ["format", f, ..] => { text = f == "ascii"; big = f == "binary_big_endian"; }
            ["element", n, c] => parts.push((n.into(), c.parse().map_err(|_| say!("it is damaged"))?, vec![])),
            ["property", "list", n, v, name] => if let (Some(p), Some(n), Some(v)) = (parts.last_mut(), t(n), t(v)) { p.2.push((name.into(), Some(n), v)); } else { return Err(say!("it is damaged")); },
            ["property", v, name] => if let (Some(p), Some(v)) = (parts.last_mut(), t(v)) { p.2.push((name.into(), None, v)); } else { return Err(say!("it is damaged")); },
            _ => {}
        }
    }
    let rest = if text { String::from_utf8_lossy(&b[at.min(b.len())..]).into_owned() } else { String::new() };
    // in a text every thing stands on a line of its own: what a line holds beyond the head is passed over, as some programs write more than they say
    let (mut lines, mut words) = (rest.lines(), "".split_whitespace());
    let mut next = |k: T, begins: bool| -> Option<f64> {
        if text {
            if begins { words = "".split_whitespace(); }
            loop { if let Some(w) = words.next() { return w.parse().ok(); } words = lines.next()?.split_whitespace(); }
        }
        let n = match k { T::I1 | T::U1 => 1, T::I2 | T::U2 => 2, T::I4 | T::U4 | T::F4 => 4, T::F8 => 8 };
        let mut v = [0u8; 8];
        v[..n].copy_from_slice(b.get(at..at + n)?);
        at += n;
        if big { v[..n].reverse(); }
        let u = u64::from_le_bytes(v);
        Some(match k { T::I1 => f64::from(u as u8 as i8), T::U1 => f64::from(u as u8), T::I2 => f64::from(u as u16 as i16), T::U2 => f64::from(u as u16), T::I4 => f64::from(u as u32 as i32), T::U4 => f64::from(u as u32), T::F4 => f64::from(f32::from_bits(u as u32)), T::F8 => f64::from_bits(u) })
    };
    let mut m = Mesh::default();
    'all: for (name, count, has) in &parts {
        if *count > MOST { return Err(say!("it is too large")); }
        // what has no numbers takes no room in the file, and would take as much here as the file likes
        if has.is_empty() { continue; }
        for _ in 0..*count {
            let mut p = [0.0; 3];
            for (i, (what, row, kind)) in has.iter().enumerate() {
                if let Some(n) = row {
                    let Some(n) = next(*n, i == 0) else { break 'all };
                    let mut c = vec![];
                    for _ in 0..n as usize { let Some(v) = next(*kind, false) else { break 'all }; c.push(v); }
                    if name == "face" && what.starts_with("vertex_ind") && c.len() >= 3 && c.iter().all(|v| *v >= 0.0) { m.triangles.extend((1..c.len() - 1).map(|i| [c[0] as u32, c[i] as u32, c[i + 1] as u32])); }
                } else {
                    let Some(v) = next(*kind, i == 0) else { break 'all };
                    match what.as_str() { "x" => p[0] = v, "y" => p[1] = v, "z" => p[2] = v, _ => {} }
                }
            }
            if name == "vertex" { m.corners.push(Vec3::new(p[0], p[1], p[2])); }
        }
    }
    Ok(Meshes { bodies: vec![Body { mesh: m, ..Body::default() }], unit: None })
}
