//! Drawings of AutoCAD (`.dwg`). What is drawn becomes a DXF text, which the app reads as it reads any other. Solids in it are ACIS bodies, and
//! become a part.
use ecad_say::{Said, code, plain, say, word};
use crate::look::Look;
use crate::parts::{self, Design};
use crate::report::{How, Report};
use crate::solid::{self, Solid, Solids};
use crate::{Kind, Opened, Res, bad, plain};
use acadrust::entities::{AcisData, EntityType as Is};
use acadrust::types::{Color, DxfVersion, Matrix4};
use acadrust::{CadDocument, DwgReadOptions, DwgReader, DxfWriter};
use app_doc::pic::Wear;
use cadmpeg_ir::ids::BodyId;
use cadmpeg_ir::transform::Transform;
use std::collections::HashMap;
use std::io::Cursor;

/// The first letters of a drawing: `AC10` and the year of its format.
pub fn is_one(bytes: &[u8]) -> bool { bytes.starts_with(b"AC10") || bytes.starts_with(b"AC2.") || bytes.starts_with(b"AC1.") }

/// What was in a drawing.
pub struct Drawn {
    /// Its solids as a part, if it has some.
    pub part: Option<Opened>,
    /// Everything that is drawn, as DXF. None if there is nothing but solids.
    pub dxf: Option<Vec<u8>>,
    pub notes: Vec<String>,
}

pub fn open(bytes: &[u8], name: &str) -> Res<Drawn> { drawn(bytes, name).map_err(|e| crate::damage::told(bytes, e)) }
fn drawn(bytes: &[u8], name: &str) -> Res<Drawn> {
    let (doc, hurt) = read(bytes)?;
    let hurt = hurt || crate::damage::of(bytes).is_some();
    let mut notes = vec![];
    if hurt { notes.push(word!("This file is damaged. What could be read is here, but something may be missing. Open it in the program it comes from and save it again to have it all.").into()); }
    let part = solids(&doc, name)?;
    let strange = doc.model_space_entities().filter(|e| matches!(e, Is::Unknown(_) | Is::Extended(_))).count();
    if strange > 0 { notes.push(String::from(say!("{n} thing was made by an add-on of the other program and cannot be shown here.|{n} things were made by an add-on of the other program and cannot be shown here.", n = strange))); }
    let flat = doc.model_space_entities().any(|e| !matches!(e, Is::Solid3D(_) | Is::Body(_) | Is::Surface(_) | Is::Block(_) | Is::BlockEnd(_) | Is::Viewport(_))) || part.is_none() && doc.entities().next().is_some();
    let dxf = if flat { Some(DxfWriter::new(&doc).with_version(DxfVersion::AC1027).write_to_vec().map_err(|e| bad(say!("The drawing could not be read: {e}")))?) } else { None };
    if part.is_none() && dxf.is_none() { return Err(bad(say!("There is nothing drawn in this file."))); }
    Ok(Drawn { part, dxf, notes })
}

fn read(bytes: &[u8]) -> Res<(CadDocument, bool)> {
    let age = bytes.get(..6).map_or(String::new(), |b| String::from_utf8_lossy(b).into_owned());
    let hard = std::panic::catch_unwind(|| DwgReader::from_stream(Cursor::new(bytes)).read());
    if let Ok(Ok(d)) = &hard && d.entities().next().is_some() { return hard.ok().and_then(Result::ok).map(|d| (d, false)).ok_or_else(|| bad("")); }
    let strict = match hard { Ok(Ok(d)) => return Ok((d, false)), Ok(Err(e)) => e.to_string(), Err(_) => word!("its records do not fit together").to_string() };
    crate::loud(|| format!("{age}: {strict}"));
    let l = strict.to_lowercase();
    if l.contains("password") || l.contains("encrypt") { return Err(bad(say!("This drawing is locked with a password. Open it in the program it comes from and save it without one."))); }
    // a broken file may still give up most of what is in it
    let soft = std::panic::catch_unwind(|| DwgReader::from_stream_with_options(Cursor::new(bytes), DwgReadOptions::failsafe()).read());
    if let Ok(Ok(d)) = soft && d.entities().next().is_some() { return Ok((d, true)); }
    if matches!(&age[..], "AC1.2" | "AC1.40" | "AC1.50" | "AC2.10" | "AC1002" | "AC1003" | "AC1004" | "AC1006") { return Err(bad(say!("This drawing is from AutoCAD Release 10 or older. Open it in a newer program and save it as DXF, then open that."))); }
    Err(bad(format!("{} ({strict})", crate::damage::SAYS)))
}

/// How many mm one unit of the drawing is.
fn unit(doc: &CadDocument) -> f64 {
    match doc.header.insertion_units { 1 => 25.4, 2 => 304.8, 5 => 10.0, 6 => 1000.0, 7 => 1e6, 8 => 25.4e-6, 9 => 0.0254, 10 => 914.4, 13 => 1e-3, 14 => 100.0, _ => 1.0 }
}
fn matrix(m: &Matrix4) -> Option<Transform> { Transform::affine([m.m[0], m.m[1], m.m[2]]) }

/// One solid of the drawing in its place.
struct Found<'a> { data: &'a AcisData, at: Matrix4, color: Option<[u8; 3]>, layer: &'a str, what: &'static str }
/// The most copies of solids that are taken.
const MOST: usize = 20_000;

/// All solids, also those in blocks, each copy by itself.
fn all<'a>(doc: &'a CadDocument, l: Vec<&'a Is>, at: Matrix4, by: Option<[u8; 3]>, deep: u32, off: &dyn Fn(&str) -> bool, out: &mut Vec<Found<'a>>) {
    for e in l {
        if out.len() >= MOST { return; }
        let c = e.common();
        if c.invisible || off(&c.layer) { continue; }
        let rgb = |c: &Color| c.rgb().map(|(r, g, b)| [r, g, b]);
        let color = match &c.color { Color::ByLayer | Color::None => doc.layers.get(&c.layer).and_then(|l| rgb(&l.color)), Color::ByBlock => by, own => rgb(own) };
        let mut put = |data: &'a AcisData, what| if data.has_data() { out.push(Found { data, at, color, layer: &c.layer, what }); };
        match e {
            Is::Solid3D(s) => put(&s.acis_data, "solid"),
            Is::Body(s) => put(&s.acis_data, "body"),
            Is::Surface(s) => put(&s.acis_data, "surface"),
            Is::Insert(i) if deep > 0 => {
                let inner: Vec<&Is> = doc.entities_in_block(&i.block_name).collect();
                if !inner.iter().any(|e| matches!(e, Is::Solid3D(_) | Is::Body(_) | Is::Surface(_) | Is::Insert(_))) { continue; }
                let base = inner.iter().find_map(|e| if let Is::Block(b) = e { Some(b.base_point) } else { None }).unwrap_or(acadrust::types::Vector3::ZERO);
                let (nx, ny) = (i.column_count.max(1), i.row_count.max(1));
                for k in 0..u32::from(nx) * u32::from(ny) {
                    // the steps of a grid are not scaled, only turned with the block
                    let (a, b) = (f64::from(k % u32::from(nx)) * i.column_spacing, f64::from(k / u32::from(nx)) * i.row_spacing);
                    let (sx, sy) = (if i.x_scale() == 0.0 { 1.0 } else { i.x_scale() }, if i.y_scale() == 0.0 { 1.0 } else { i.y_scale() });
                    let here = at * i.get_transform().matrix * Matrix4::translation(a / sx - base.x, b / sy - base.y, -base.z);
                    all(doc, inner.clone(), here, color, deep - 1, off, out);
                }
            }
            _ => {}
        }
    }
}

fn solids(doc: &CadDocument, name: &str) -> Res<Option<Opened>> {
    let mut found = vec![];
    let hidden: HashMap<String, bool> = doc.layers.iter().map(|l| (l.name.to_lowercase(), l.is_off() || l.is_frozen())).collect();
    let u = unit(doc);
    all(doc, doc.model_space_entities().collect(), Matrix4::scaling(u, u, u), None, 16, &|l| hidden.get(&l.to_lowercase()).copied().unwrap_or(false), &mut found);
    if found.is_empty() { return Ok(None); }
    let mut report = Report { exact: true, plain: Some(0), ..Report::default() };
    if found.len() >= MOST { report.exact = false; report.notes.push(String::from(say!("It has more than {MOST} solids. The first ones are here."))); }
    // copies of a block have the same body: it is read once
    let mut known: HashMap<*const AcisData, Result<Vec<(Solid, Look)>, String>> = HashMap::new();
    let (mut out, mut lost, mut bent): (Vec<(Solid, Look)>, Vec<String>, usize) = (vec![], vec![], 0);
    for (n, f) in found.iter().enumerate() {
        let made = known.entry(std::ptr::from_ref(f.data)).or_insert_with(|| body(f.data, &mut report.notes));
        let l = match made { Ok(l) => l, Err(e) => { lost.push(e.clone()); continue } };
        let k = 1.0 / millis(f.data);
        let Some((at, change)) = matrix(&(f.at * Matrix4::scaling(k, k, k))).and_then(|t| solid::parted(&t)) else { bent += 1; continue };
        for (k, (s, look)) in l.iter().enumerate() {
            let Some(b) = (match &change { Some(c) => solid::changed(&s.body, c), None => Some(s.body.clone()) }).and_then(|b| solid::placed(&b, &at)) else { bent += 1; continue };
            let mut look = look.clone();
            if look.wear.is_none() { look.wear = f.color.map(Wear::Paint); }
            let Ok(id) = BodyId::mint(format!("exchange:dwg:body#{n}x{k}")) else { continue };
            out.push((Solid { id, name: Some(if f.layer == "0" { f.what[..1].to_uppercase() + &f.what[1..] } else { f.layer.to_string() }), hidden: false, body: b, lay: None, piece: None }, look));
        }
    }
    if !lost.is_empty() { report.exact = false; report.add(&String::from(say!("{n} solid|{n} solids", n = lost.len())), How::Lost(String::from(say!("The reader does not understand the shape. {}", Said::known(lost[0].clone()))))); }
    if bent > 0 { report.exact = false; report.notes.push(String::from(say!("{n} solid is stretched in one direction by its block. That is not possible here, so it is missing.|{n} solids are stretched in one direction by their block. That is not possible here, so they are missing.", n = bent))); }
    if out.is_empty() { return if lost.is_empty() { Ok(None) } else { Err(bad(say!("The solids in this drawing could not be read. {}", Said::known(lost[0].clone())))) }; }
    report.solids = out.iter().filter(|s| !s.0.body.sheet).count();
    report.plain = Some(out.len() - report.solids);
    let part = parts::solid_part(&Design { name: name.into(), part: None, solids: out }, &mut report.notes)?;
    Ok(Some(Opened { kind: Kind::Acis, part, report, parts: vec![], whole: None }))
}

/// How many millimetres the reader of ACIS takes one unit for: what the head of the body says, or centimetres if it is binary. In a
/// drawing the body has the units of the drawing, whatever that says.
fn millis(d: &AcisData) -> f64 {
    if d.is_binary && !d.sab_data.is_empty() { return 10.0; }
    d.sat_data.trim_start().lines().nth(2).and_then(|l| l.split_whitespace().next()?.parse().ok()).filter(|s: &f64| s.is_finite() && *s > 0.0).unwrap_or(1.0)
}

/// The body of one solid in the drawing, as if its head were right about the units: see `millis`.
fn body(d: &AcisData, notes: &mut Vec<String>) -> Result<Vec<(Solid, Look)>, String> {
    let bytes = if d.is_binary && !d.sab_data.is_empty() { d.sab_data.clone() } else { let mut t = d.sat_data.trim_start().to_string(); if !t.ends_with('\n') { t.push('\n'); } if !t.contains("End-of-A") { t.push_str(code("End-of-ACIS-data\n")); } t.into_bytes() };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Res<Vec<(Solid, Look)>> {
        let ir = crate::decode_as(Kind::Acis, &bytes)?.into_parts().0;
        let ids: Vec<BodyId> = ir.geometry.bodies.iter().map(|b| b.id.clone()).collect();
        let mut own = Report::default();
        let l = plain::bodies(&ir, &Solids::default(), &ids, &mut own, &|| ())?;
        if l.is_empty() { return Err(bad(own.steps.iter().find_map(|s| if let How::Lost(w) = &s.how { Some(w.clone()) } else { None }).unwrap_or_else(|| word!("There is no surface in it.").into()))); }
        for n in own.notes { if !notes.contains(&n) { notes.push(n); } }
        Ok(l)
    }));
    r.unwrap_or_else(|_| Err(bad(say!("Something in it is not understood.")))).map_err(|e| e.0)
}
