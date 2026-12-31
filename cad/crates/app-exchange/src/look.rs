//! What a body is made of, what it looks like, and the faces that look different. Fusion keeps every material with its name and its numbers, and
//! every look as numbers too. SolidWorks names the material of a configuration in [`KEYS`] and has a colour for every face.
use crate::solid::Solid;
use crate::unread::blocks;
use app_doc::materials::{Amount, Material, UNKNOWN};
use app_doc::meant::Stuff;
use app_doc::names::Body as Name;
use app_doc::pic::{Coat, Skin, Wear};
use app_doc::{BodyLook, Part};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::appearance::{Appearance, AppearanceTarget};
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::ids::{AppearanceId, BodyId, FaceId, PhysicalMaterialId};
use cadmpeg_ir::physics::{PhysicalMaterial, PhysicsTarget};
use cadmpeg_ir::scalar::PositiveReal;
use cadmpeg_ir::topology::Color;
use kern_math::Vec3;
use kern_occt::Body;
use kern_script::kernel::{FaceInfo, FaceKind};
use std::collections::{BTreeMap, HashMap};

/// The colour that SolidWorks gives a part when nobody chose one.
const PLAIN: [u8; 3] = [202, 209, 238];
/// Where a SolidWorks file lists its configurations, each with the name of its material.
const KEYS: &str = "swXmlContents/KeyWords";
/// The material of a SolidWorks part among the records of the file. It has no other of this kind.
const OF_PART: &str = "exchange:part:material#";

/// What is known about one body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// With the name and the numbers of the file. Nothing if it does not say.
    pub material: Option<&'static Material>,
    /// Only where it does not simply look like its material.
    pub wear: Option<Wear>,
    /// Faces that look different, by their place in the body as it was read.
    pub faces: Vec<(usize, Wear)>,
    /// So many more have a look of their own, but it is not certain which ones they are here.
    pub lost: usize,
    /// Looks that there are none of here: what it is in the file, and what stands in for it.
    pub instead: Vec<(String, String)>,
}

fn bytes(c: Color) -> [u8; 3] { [c.r, c.g, c.b].map(|v| (v.get() * 255.0).round().clamp(0.0, 255.0) as u8) }
/// Fusion keeps the colours of its looks as light, not as numbers for a screen.
fn lit(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| { let v = v.get(); ((if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round().clamp(0.0, 255.0) as u8 })
}

/// A colour as the files hold it.
pub fn said(c: [u8; 3]) -> Option<Color> {
    let f = cadmpeg_ir::scalar::Fraction::new;
    let [r, g, b] = c.map(|v| f(f64::from(v) / 255.0));
    Some(Color { r: r?, g: g?, b: b?, a: f(1.0)? })
}

/// Gives every face the colour of its body, and takes it off the body.
pub fn paint(t: &mut Topology) {
    let bodies: HashMap<_, _> = t.bodies.iter_mut().filter_map(|b| Some((b.id.clone(), b.color.take()?))).collect();
    let regions: HashMap<_, _> = t.regions.iter().filter_map(|r| Some((r.id.clone(), *bodies.get(&r.body)?))).collect();
    let shells: HashMap<_, _> = t.shells.iter().filter_map(|s| Some((s.id.clone(), *regions.get(&s.region)?))).collect();
    for f in &mut t.faces { if let Some(c) = shells.get(&f.shell) { f.color = Some(*c); } }
}

/// Gives single faces of a body colours of their own, by their place in the solid that it was made of. False if it is not certain which ones they are.
pub fn spots(t: &mut Topology, id: &BodyId, b: &Body, own: &[(usize, [u8; 3])]) -> bool {
    let regions: Vec<_> = t.regions.iter().filter(|r| r.body == *id).map(|r| &r.id).collect();
    let shells: Vec<_> = t.shells.iter().filter(|s| regions.contains(&&s.region)).map(|s| &s.id).collect();
    let faces: Vec<FaceId> = t.faces.iter().filter(|f| shells.contains(&&f.shell)).map(|f| f.id.clone()).collect();
    let Some(at) = became(t, &faces.iter().collect::<Vec<_>>(), b) else { return false };
    for (k, c) in own { if let Some(f) = at.iter().position(|a| a == k).and_then(|i| t.faces.iter_mut().find(|f| f.id == faces[i])) { f.color = said(*c); } }
    true
}

/// The material that a SolidWorks part is made of, for [`Looks`] to find it among the records.
pub fn of_part(bytes: &[u8], ir: &mut CadIr) {
    let active = ir.design.scopes.iter().find_map(|s| s.active_configuration.as_ref()).and_then(|a| ir.design.configurations.iter().find(|c| c.id == *a)).and_then(|c| c.name.as_ref()).map(|n| n.as_str().to_string());
    let Some((name, density)) = named(bytes, active.as_deref()) else { return };
    let Ok(id) = PhysicalMaterialId::mint(format!("{OF_PART}0")) else { return };
    ir.model.physical_materials.push(PhysicalMaterial { id, name: Some(name), density: density.and_then(|d| PositiveReal::new(d * 1e-6)), static_friction: None, dynamic_friction: None, restitution: None });
}
/// Its name, and grams in a cubic centimetre.
fn named(bytes: &[u8], active: Option<&str>) -> Option<(String, Option<f64>)> {
    let open = |name: &str| blocks(bytes).filter(|b| b.name() == name).find_map(|b| b.open());
    let keys = open(KEYS)?;
    let keys = String::from_utf8_lossy(&keys);
    let all: Vec<HashMap<&str, String>> = keys.split("<Configuration ").skip(1).filter_map(|s| Some(fields(s.split_once('>')?.0))).collect();
    let c = active.and_then(|a| all.iter().find(|c| c.get("Name").is_some_and(|n| n == a))).or(all.first())?;
    let name = c.get("Material")?.trim().to_string();
    if name.is_empty() { return None; }
    let density = c.get("id").and_then(|i| open(&format!("Contents/Config-{i}"))).and_then(|b| heavy(&b));
    Some((name, density))
}
/// The fields of a tag. A `>` in a value is written as `&gt;` in these files.
fn fields(tag: &str) -> HashMap<&str, String> {
    let (mut out, mut rest) = (HashMap::new(), tag);
    while let Some((k, r)) = rest.split_once("=\"") {
        let Some((v, r)) = r.split_once('"') else { break };
        out.insert(k.trim(), plain(v));
        rest = r;
    }
    out
}
/// Letters that are written with a `&`.
fn plain(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some((a, r)) = rest.split_once('&') {
        out += a;
        let Some((k, after)) = r.split_once(';').filter(|k| k.0.len() < 10) else { out.push('&'); rest = r; continue };
        let c = match k { "lt" => Some('<'), "gt" => Some('>'), "amp" => Some('&'), "quot" => Some('"'), "apos" => Some('\''), k => k.strip_prefix('#').and_then(|n| n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32) };
        if let Some(c) = c { out.push(c); rest = after; } else { out.push('&'); rest = r; }
    }
    out + rest
}
/// How heavy the material of a configuration is. Behind the name of the record stand its head, a text (mostly empty), two bytes and the number, in kg/m³.
fn heavy(b: &[u8]) -> Option<f64> {
    const RECORD: &[u8] = b"moDensityParameter_c";
    const TEXT: [u8; 3] = [0xff, 0xfe, 0xff];
    let at = b.windows(RECORD.len()).position(|w| w == RECORD)? + RECORD.len();
    let text = at + b[at..].windows(3).take(64).position(|w| w == TEXT)? + 3;
    let from = text + 1 + 2 * usize::from(*b.get(text)?).min(254) + 2;
    let d = f64::from_le_bytes(b.get(from..from + 8)?.try_into().ok()?) / 1000.0;
    (0.001..30.0).contains(&d).then_some(d)
}

/// The materials, colours and looks of a file, ready to be looked up.
pub struct Looks<'a> {
    ir: &'a CadIr,
    bodies: HashMap<&'a BodyId, &'a Appearance>,
    faces: HashMap<&'a FaceId, &'a Appearance>,
    /// The faces of every body that has one with a colour or a look.
    own: HashMap<&'a BodyId, Vec<(&'a FaceId, Option<[u8; 3]>)>>,
    by_guid: HashMap<String, &'a Appearance>,
    made: HashMap<&'a BodyId, &'a PhysicalMaterial>,
    /// What the whole part is made of.
    part: Option<&'a PhysicalMaterial>,
}

/// How a look comes here, how far it is off, and what it is in words.
struct Seen { wear: Wear, off: f64, what: String }

const METALS: [Skin; 18] = [Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished, Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural, Skin::Steel, Skin::Oxide, Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome, Skin::Zinc, Skin::Iron];
/// Words in the name of a look that say more than its numbers.
const WORDS: [(&str, Skin); 9] = [("oak", Skin::Oak), ("walnut", Skin::Walnut), ("carbon fib", Skin::Carbon), ("leather", Skin::Leather), ("fabric", Skin::Fabric), ("rubber", Skin::Rubber), ("powder coat", Skin::Powder), ("chrome", Skin::Chrome), ("zinc", Skin::Zinc)];
fn far(a: [u8; 3], b: [u8; 3]) -> f64 { a.iter().zip(&b).map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2)).sum::<f64>().sqrt() / 255.0 }

/// A look of Fusion as one of ours. A plain colour is kept exactly; metal, glass and pictures come as the closest there is.
fn seen(a: &Appearance) -> Option<Seen> {
    let c = lit(a.base_color?);
    let num = |k: &str| a.properties.iter().find(|p| p.0.as_str() == k).map(|p| p.1.get());
    let schema = a.schema.as_deref().unwrap_or_default();
    let name = a.name.as_deref().filter(|n| !n.starts_with("Prism") && *n != "Generic").unwrap_or_default();
    let rough = num("surface_roughness").or_else(|| num("generic_glossiness").map(|g| 1.0 - g)).unwrap_or(0.4);
    let clear = schema.contains("Transparent") || schema.contains("Glazing") || num("generic_transparency").is_some_and(|t| t > 0.3);
    let metal = schema.contains("Metal") && !schema.contains("Paint") || num("generic_is_metal").is_some_and(|m| m > 0.5);
    let low = name.to_lowercase();
    let what = |kind: &str| if name.is_empty() { format!("{kind} in {}", app_doc::pic::hex(c)) } else { format!("\"{name}\"") };
    if let Some((_, skin)) = WORDS.iter().find(|w| low.contains(w.0)) {
        let coat = if skin.tinted() { Coat::close(*skin, c) } else { Coat::from(*skin) };
        return Some(Seen { wear: Wear::Coat(coat), off: far(coat.seen().0, c), what: what("a look") });
    }
    if clear {
        let wear = Wear::clear_in(c, rough);
        return Some(Seen { wear, off: far(wear.rgb(), c), what: what("something clear") });
    }
    if metal {
        let near = METALS.map(|s| { let (own, _, r) = Coat::from(s).seen(); (s, far(own, c), (f64::from(r) - rough).abs()) }).into_iter().min_by(|a, b| (a.1 + 0.3 * a.2).total_cmp(&(b.1 + 0.3 * b.2)))?;
        if near.1 < 0.25 { return Some(Seen { wear: Wear::Coat(near.0.into()), off: near.1.max(0.3 * near.2), what: what("metal") }); }
        return Some(Seen { wear: Wear::Paint(c), off: 1.0, what: what("metal") });
    }
    // (a picture on it, as wood and stone have, is not taken over)
    Some(Seen { wear: Wear::Paint(c), off: if a.textures.is_empty() { 0.0 } else { 1.0 }, what: what(if a.textures.is_empty() { "a colour" } else { "a look with a picture on it" }) })
}


/// Numbers of a Fusion material, how much of ours one of theirs is.
const NUMBERS: [(&str, Amount, f64); 7] = [
    ("structural_Young_modulus", Amount::Stiffness, 1e-3), ("structural_Minimum_yield_stress", Amount::Yields, 1e-3), ("structural_Poisson_ratio", Amount::Poisson, 1.0), ("structural_Thermal_expansion_coefficient", Amount::Grows, 1.0),
    ("thermal_Thermal_conductivity", Amount::Leads, 1.0), ("thermal_Specific_heat", Amount::Stores, 1.0), ("structural_Density", Amount::Density, 1e-3),
];

impl<'a> Looks<'a> {
    pub fn new(ir: &'a CadIr) -> Self {
        let m = &ir.model;
        let all: HashMap<&AppearanceId, &Appearance> = m.appearances.iter().map(|a| (&a.id, a)).collect();
        let (mut bodies, mut faces) = (HashMap::new(), HashMap::new());
        for b in m.appearance_bindings.iter().filter(|b| b.target.path.is_none() && b.target.state.is_none()) {
            let Some(a) = all.get(&b.appearance) else { continue };
            match &b.target.entity { AppearanceTarget::Body(i) => { bodies.insert(i, *a); } AppearanceTarget::Face(i) => { faces.insert(i, *a); } _ => {} }
        }
        let g = &ir.geometry;
        let regions: HashMap<_, _> = g.regions.iter().map(|r| (&r.id, &r.body)).collect();
        let shells: HashMap<_, _> = g.shells.iter().filter_map(|s| Some((&s.id, *regions.get(&s.region)?))).collect();
        let mut own: HashMap<&BodyId, Vec<(&FaceId, Option<[u8; 3]>)>> = HashMap::new();
        for f in &g.faces { if let Some(b) = shells.get(&f.shell) { own.entry(b).or_default().push((&f.id, f.color.map(bytes))); } }
        own.retain(|_, l| l.iter().any(|f| f.1.is_some() || faces.contains_key(f.0)));
        let stuff: HashMap<&PhysicalMaterialId, &PhysicalMaterial> = m.physical_materials.iter().map(|p| (&p.id, p)).collect();
        let made = m.mass_properties.iter().filter(|p| p.target.path.is_none() && p.target.state.is_none()).filter_map(|p| if let PhysicsTarget::Body { body } = &p.target.entity { Some((body, *stuff.get(p.material.as_ref()?)?)) } else { None }).collect();
        let by_guid = m.appearances.iter().filter_map(|a| Some((a.asset_guid.as_ref()?.to_lowercase(), a))).collect();
        Self { ir, bodies, faces, own, by_guid, made, part: m.physical_materials.iter().find(|p| p.id.as_str().starts_with(OF_PART)) }
    }

    /// What a body is made of, and the parts of that material in the file: how it looks, how it bends, how warm it gets.
    fn stuff(&self, id: &BodyId, bound: Option<&Appearance>) -> (Option<Stuff>, Vec<&'a Appearance>) {
        let made = self.made.get(id).copied().or(self.part);
        // its record, whose name all its parts begin with
        let record = made.and_then(|m| self.by_guid.get(&m.id.as_str().rsplit_once('#')?.1.to_lowercase())).copied();
        let token = record.and_then(|r| r.name.as_ref()).or_else(|| bound.and_then(|a| a.physical_token.as_ref()));
        let parts: Vec<&Appearance> = token.map_or(vec![], |t| { let begin = format!("{t}_physmat_aspects"); self.ir.model.appearances.iter().filter(|a| a.name.as_ref().is_some_and(|n| n.starts_with(&begin))).collect() });
        let mut s = Stuff { density: made.and_then(|m| m.density).map(|d| (d.get() * 1e12).round() / 1e6), ..Stuff::default() };
        // (some have only the number that Autodesk gave them)
        s.name = made.and_then(|m| m.name.clone()).filter(|n| !n.starts_with("PrismMaterial-")).unwrap_or_default();
        for (k, what, unit) in NUMBERS {
            let Some(v) = parts.iter().find_map(|a| a.properties.iter().find(|p| p.0.as_str() == k)).map(|p| p.1.get() * unit).filter(|v| *v > 0.0) else { continue };
            if what == Amount::Density { s.density = s.density.or(Some(v)); } else { s.more.push((what, v)); }
        }
        if !parts.is_empty() || record.is_some() { s.metal = Some(record.and_then(|r| r.category.as_deref()).is_some_and(|c| c.contains("Metal")) || parts.iter().any(|a| a.schema.as_ref().is_some_and(|s| s.contains("StructuralMetal")))); }
        // plastic comes in the colour that it has there; a metal looks like the same metal here
        if s.metal == Some(false) { s.look = parts.iter().filter(|a| a.schema.as_ref().is_some_and(|s| s.starts_with("Prism"))).find_map(|a| seen(a)).map(|s| s.wear); }
        ((!s.name.is_empty() || s.density.is_some()).then_some(s), parts)
    }

    /// The look of Fusion that is meant by an old one that stands beside it for older versions.
    fn newer<'b>(&'b self, a: &'b Appearance) -> &'b Appearance { a.asset_guid.as_ref().and_then(|g| self.by_guid.get(&format!("{}_post2015", g.to_lowercase()))).copied().unwrap_or(a) }

    pub fn body(&self, s: &Solid) -> Look {
        let mut l = Look::default();
        let bound = self.bodies.get(&s.id).copied();
        let (stuff, parts) = self.stuff(&s.id, bound);
        l.material = stuff.map(|s| s.material()).filter(|m| m.known());
        // what looks like the material by itself needs no look of its own
        let same = |a: &Appearance| parts.iter().any(|p| p.base_color.is_some() && p.base_color == a.base_color && p.schema == a.schema && p.properties == a.properties);
        let mut take = |a: &Appearance| -> Option<Option<Wear>> {
            let a = self.newer(a);
            if same(a) { return Some(None); }
            let s = seen(a)?;
            if s.off > 0.1 { let here = match s.wear { Wear::Paint(_) => "that colour as paint".into(), Wear::Coat(c) => if c.skin.tinted() { format!("{} {}", c.tint.called(), c.skin.says()) } else { c.skin.says().to_string() } }; if !l.instead.iter().any(|i| i.0 == s.what) { l.instead.push((s.what, here)); } }
            Some(Some(s.wear))
        };
        let own = self.own.get(&s.id);
        let color = self.ir.geometry.bodies.iter().find(|b| b.id == s.id).and_then(|b| b.color).map(bytes);
        let whole = match color { Some(c) => Some(Some(Wear::Paint(c))), None => bound.and_then(&mut take) };
        let each: Vec<Option<Option<Wear>>> = own.map_or(vec![], |l| l.iter().map(|(f, c)| self.faces.get(f).filter(|a| a.physical_token.is_some() || a.schema.as_deref().is_some_and(|s| !s.starts_with("entity"))).and_then(|a| take(a)).or(c.map(|c| Some(Wear::Paint(c))))).collect());
        // some programs give every face a colour and the body none: then what most faces have is that of the body
        let usual = || { let mut n: BTreeMap<String, (usize, Option<Wear>)> = BTreeMap::new(); for w in each.iter().flatten() { n.entry(format!("{w:?}")).or_insert((0, *w)).0 += 1; } n.into_values().max_by_key(|n| n.0).map(|n| n.1) };
        let whole = whole.or_else(|| if each.iter().all(Option::is_some) { usual() } else { None }).flatten();
        l.wear = whole.filter(|w| *w != Wear::Paint(PLAIN));
        let spots: Vec<(usize, Wear)> = each.iter().enumerate().filter_map(|(i, w)| Some((i, (*w)?))).filter(|w| w.1 != whole).filter_map(|(i, w)| Some((i, w.or_else(|| l.material.map(|m| m.look))?))).collect();
        if !spots.is_empty() {
            let order: Vec<&FaceId> = own.map_or(vec![], |l| l.iter().map(|f| f.0).collect());
            if let Some(at) = became(&self.ir.geometry, &order, &s.body) { l.faces = spots.into_iter().map(|(i, w)| (at[i], w)).collect(); } else { l.lost = spots.len(); }
        }
        l
    }
}

/// Which face of a solid each face of the file became. They mostly lie in the same order, else each has to fit on one alone: flat where it is flat
/// there, with every corner on it. Nothing if that is not certain for all of them.
fn became(t: &Topology, faces: &[&FaceId], b: &Body) -> Option<Vec<usize>> {
    let here = b.faces().ok()?;
    if here.len() != faces.len() { return None; }
    let points: HashMap<_, _> = t.points.iter().map(|p| (&p.id, p.position())).collect();
    let corners: HashMap<_, _> = t.vertices.iter().filter_map(|v| Some((&v.id, *points.get(&v.point)?))).collect();
    let edges: HashMap<_, _> = t.edges.iter().map(|e| (&e.id, e)).collect();
    let uses: HashMap<_, _> = t.coedges.iter().map(|c| (&c.id, &c.edge)).collect();
    let mut loops: HashMap<&FaceId, Vec<_>> = HashMap::new();
    for l in &t.loops { loops.entry(&l.face).or_default().push(l); }
    let all: HashMap<_, _> = t.faces.iter().map(|f| (&f.id, f)).collect();
    let flat: HashMap<_, _> = t.surfaces.iter().map(|s| (&s.id, matches!(s.geometry.solved(), Some(cadmpeg_ir::geometry::SolvedSurfaceGeometry::Plane(_))))).collect();
    let near = 1e-3 + 1e-5 * b.reach().size().norm();
    let fits = |f: &FaceId, h: &FaceInfo| {
        if all.get(f).and_then(|f| flat.get(&f.surface)).is_some_and(|f| *f && !matches!(h.kind, FaceKind::Flat { .. })) { return false; }
        loops.get(f).into_iter().flatten().flat_map(|l| l.coedges()).filter_map(|c| edges.get(*uses.get(c)?)?.ends.as_ref()).flat_map(|n| [&n.start, &n.end]).filter_map(|v| corners.get(v)).all(|p| {
            let p = [p.x, p.y, p.z];
            let (lo, hi) = ([h.bounds.min.x, h.bounds.min.y, h.bounds.min.z], [h.bounds.max.x, h.bounds.max.y, h.bounds.max.z]);
            (0..3).all(|k| p[k] > lo[k] - near && p[k] < hi[k] + near)
        })
    };
    if faces.iter().zip(here).all(|(f, h)| fits(f, h)) { return Some((0..here.len()).collect()); }
    // (those that fit on one alone take it away from the others, until nothing changes any more)
    let mut can: Vec<Vec<usize>> = faces.iter().map(|f| (0..here.len()).filter(|k| fits(f, &here[*k])).collect()).collect();
    let mut is: Vec<Option<usize>> = vec![None; faces.len()];
    while let Some(i) = (0..can.len()).find(|i| is[*i].is_none() && can[*i].len() == 1) {
        let k = can[i][0];
        is[i] = Some(k);
        for (n, l) in can.iter_mut().enumerate() { if n != i { l.retain(|q| *q != k); } }
    }
    is.into_iter().collect()
}

/// Which face of one body is a certain face of another that has the same shape. Nothing if none is, or if it could be several.
fn same_face(a: &[FaceInfo], i: usize, b: &[FaceInfo], size: f64) -> Option<usize> {
    let f = a.get(i)?;
    let close = |p: Vec3, q: Vec3| p.dist(q) < 1e-4 * size;
    let mid = |f: &FaceInfo| Vec3::new(f.mid.x, f.mid.y, f.mid.z);
    let is = |g: &FaceInfo| std::mem::discriminant(&f.kind) == std::mem::discriminant(&g.kind) && (f.area - g.area).abs() < 1e-3 * f.area.max(1e-6) && close(mid(f), mid(g)) && (f.bounds.size().norm() - g.bounds.size().norm()).abs() < 1e-3 * size
        && match (&f.kind, &g.kind) { (FaceKind::Flat { normal: p }, FaceKind::Flat { normal: q }) => p.dot(*q) > 0.999, _ => true };
    let mut l = (0..b.len()).filter(|k| is(&b[*k]));
    match (l.next(), l.next()) { (Some(k), None) => Some(k), _ => None }
}

fn list(l: &[String]) -> String { match l { [] => String::new(), [a] => a.clone(), [a @ .., b] => if a.len() > 5 { format!("{} and {} more", a[..5].join(", "), a.len() - 4) } else { format!("{} and {b}", a.join(", ")) } } }

/// Gives the bodies of a part their names, materials, colours and looks, and says what could not be kept. `built` is what the part came to.
pub fn dress(part: &mut Part, bodies: &[(Name, &Solid, Look)], built: &[app_engine::Solid], notes: &mut Vec<String>) {
    // What most bodies are made of is the material of the part, and the others say their own. What the file does not say stays open.
    part.material = UNKNOWN.id.into();
    let of: Vec<&'static Material> = bodies.iter().map(|b| b.2.material.unwrap_or(&UNKNOWN)).collect();
    part.made_of(&of);
    let mut lost = 0;
    let mut other: Vec<(String, String, Vec<String>)> = vec![];
    for (i, (id, s, l)) in bodies.iter().enumerate() {
        let own = l.material.filter(|m| m.id != part.material).map(|m| m.id.to_string()).unwrap_or_default();
        let mut look = BodyLook { name: s.name.clone().unwrap_or_default(), hide: s.hidden, material: own, ..BodyLook::default() };
        look.set_wear(l.wear);
        if look != BodyLook::default() { part.bodies.insert(*id, look); }
        lost += l.lost;
        if !l.faces.is_empty() {
            let there = built.iter().find(|b| b.id == *id);
            let (from, to) = (s.body.faces().ok(), there.and_then(|b| b.body.faces().ok()));
            let size = s.body.reach().size().norm();
            for (k, w) in &l.faces {
                let at = from.zip(to).and_then(|(a, b)| same_face(a, *k, b, size)).and_then(|k| there?.faces.get(k));
                if let Some(f) = at { part.faces.insert(f.clone(), *w); } else { lost += 1; }
            }
        }
        for (what, here) in &l.instead {
            let n = s.name.clone().unwrap_or_else(|| if bodies.len() == 1 { "The body".into() } else { format!("Body {}", i + 1) });
            match other.iter_mut().find(|o| o.0 == *what && o.1 == *here) { Some(o) => if !o.2.contains(&n) { o.2.push(n); }, None => other.push((what.clone(), here.clone(), vec![n])) }
        }
    }
    for (what, here, n) in other { notes.push(format!("{} {} {what} in the file. The closest look here is {here}.", list(&n), if n.len() == 1 { "is" } else { "are" })); }
    if lost > 0 { notes.push(format!("{lost} face{} a look of {} own in the file, but it is not certain which {} here, so {} without.", if lost == 1 { " has" } else { "s have" }, if lost == 1 { "its" } else { "their" }, if lost == 1 { "one it is" } else { "ones they are" }, if lost == 1 { "it stays" } else { "they stay" })); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn long_lists_are_cut() {
        let l = |n: usize| list(&(1..=n).map(|i| i.to_string()).collect::<Vec<_>>());
        assert_eq!((l(1), l(2), l(6)), ("1".into(), "1 and 2".into(), "1, 2, 3, 4, 5 and 6".into()));
        assert_eq!(l(9), "1, 2, 3, 4, 5 and 4 more");
    }

    fn block(name: &str, raw: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(raw).unwrap();
        let z = z.finish().unwrap();
        let mut b = crate::MARK.to_vec();
        for n in [7, 0, z.len() as u32, raw.len() as u32, name.len() as u32] { b.extend(n.to_le_bytes()); }
        b.extend(name.bytes().map(|b| b.rotate_left(4)));
        b.extend(z);
        b
    }
    /// As SolidWorks 2025 writes it, with a text before the number or none.
    fn weight(d: f64, text: &str) -> Vec<u8> {
        let mut b = b"moMaterial_c\xff\xff\x01\x00\x14\x00moDensityParameter_c".to_vec();
        b.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xff, 0xfe, 0xff, text.len() as u8]);
        b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        b.extend([0, 0]);
        b.extend(d.to_le_bytes());
        b.extend(b"\0\xff\xff\x01\x00\x0d\x00uoModelData_c");
        b
    }
    #[test]
    fn a_solidworks_part_says_what_it_is_made_of() {
        let keys = "<?xml version=\"1.0\"?>\n<Keywords id=\"1\" Name=\"A\"><Configuration id=\"0\" Name=\"Default\" Type=\"ConfigurationManager\" Material=\"Plain Carbon Steel\"/><Configuration id=\"2\" Name=\"Light &amp; thin\" Material=\"PA Type 6 &lt;dry&gt; f&#252;r\"/></Keywords>";
        let f = [block(KEYS, keys.as_bytes()), block("Contents/Config-0", &weight(7800.0, "")), block("Contents/Config-2", &weight(1120.0, "abc"))].concat();
        assert_eq!(named(&f, None), Some(("Plain Carbon Steel".into(), Some(7.8))));
        assert_eq!(named(&f, Some("Light & thin")), Some(("PA Type 6 <dry> für".into(), Some(1.12))));
        assert_eq!(named(b"nothing", None), None);
        // nobody chose one: then water stands there, and it counts as nothing
        let none = Stuff { name: "Material <not specified>".into(), density: Some(1.0), ..Stuff::default() };
        assert!(!none.material().known());
    }
    #[test]
    fn colours_of_fusion_are_light() {
        let c = |v: f64| { let f = |v| cadmpeg_ir::scalar::Fraction::new(v).unwrap(); Color { r: f(v), g: f(v), b: f(v), a: f(1.0) } };
        assert_eq!([0.963976232744, 0.701410717534, 0.0998528227341, 0.0].map(|v| lit(c(v))[0]), [251, 218, 89, 0]);
    }
    #[test]
    fn a_look_comes_as_the_closest() {
        let look = |schema: &str, name: &str, c: [f64; 3], rough: f64| {
            let f = |v| cadmpeg_ir::scalar::Fraction::new(v).unwrap();
            let mut a = Appearance::of_color(AppearanceId::mint("f3d:design:appearance#1").unwrap(), schema, Color { r: f(c[0]), g: f(c[1]), b: f(c[2]), a: f(1.0) });
            a.name = Some(name.into());
            a.properties.insert(cadmpeg_core::text::NonBlankString::new("surface_roughness").unwrap(), cadmpeg_ir::scalar::FiniteReal::new(rough).unwrap());
            seen(&a).unwrap()
        };
        // a colour stays what it is
        let red = look("PrismOpaqueSchema", "Paint - Enamel Glossy (Red)", [0.5, 0.01, 0.01], 0.1);
        assert_eq!((red.wear, red.off), (Wear::Paint([188, 25, 25]), 0.0));
        assert_eq!(look("PrismMetalSchema", "Prism-256", [0.62, 0.62, 0.62], 0.26).wear, Wear::Coat(Skin::Steel.into()));
        assert_eq!(look("PrismTransparentSchema", "Prism-1", [0.96, 0.96, 0.95], 0.0).wear, Wear::Coat(Skin::Glass.into()));
        assert_eq!(look("PrismOpaqueSchema", "Oak - Natural", [0.4, 0.3, 0.2], 0.4).wear, Wear::Coat(Skin::Oak.into()));
        // there is no pink metal, so it is painted, and that is said
        let pink = look("PrismMetalSchema", "Anodised pink", [0.8, 0.1, 0.5], 0.2);
        assert!(matches!(pink.wear, Wear::Paint(_)) && pink.off > 0.1 && pink.what == "\"Anodised pink\"");
    }
}
