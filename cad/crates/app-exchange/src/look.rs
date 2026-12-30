//! What a body is made of, and its colour. Fusion keeps the numbers of every material in the file, so a material is found by
//! how heavy it is and whether it is a metal, not by a name that is different in every language.
use crate::solid::Solid;
use app_doc::names::Body as Name;
use app_doc::tables::material;
use app_doc::{BodyLook, Part};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::appearance::{Appearance, AppearanceTarget};
use cadmpeg_ir::ids::BodyId;
use cadmpeg_ir::topology::Color;
use std::collections::HashMap;

/// The colour that SolidWorks gives a part when nobody chose one.
const PLAIN: [u8; 3] = [202, 209, 238];
/// Two books, or two kinds of the same steel, rarely agree better about how heavy a material is.
const NEAR: f64 = 0.015;

/// What is known about one body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// One of the materials of the program: the same, or the nearest if there is an `other`.
    pub material: Option<&'static str>,
    /// Grams per cubic centimetre of a material that the program does not have.
    pub other: Option<f64>,
    /// `#rrggbb`, only where it is not simply the colour of the material.
    pub color: Option<String>,
    /// Faces with a colour of their own.
    pub spots: usize,
}

fn bytes(c: Color) -> [u8; 3] { [c.r, c.g, c.b].map(|v| (v.get() * 255.0).round().clamp(0.0, 255.0) as u8) }
fn hex(c: [u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }

/// A colour as the files hold it.
pub fn said(c: [u8; 3]) -> Option<Color> {
    let f = cadmpeg_ir::scalar::Fraction::new;
    let [r, g, b] = c.map(|v| f(f64::from(v) / 255.0));
    Some(Color { r: r?, g: g?, b: b?, a: f(1.0)? })
}

/// Gives every face the colour of its body, and takes it off the body.
pub fn paint(t: &mut cadmpeg_ir::brep::Topology) {
    let bodies: HashMap<_, _> = t.bodies.iter_mut().filter_map(|b| Some((b.id.clone(), b.color.take()?))).collect();
    let regions: HashMap<_, _> = t.regions.iter().filter_map(|r| Some((r.id.clone(), *bodies.get(&r.body)?))).collect();
    let shells: HashMap<_, _> = t.shells.iter().filter_map(|s| Some((s.id.clone(), *regions.get(&s.region)?))).collect();
    for f in &mut t.faces { if let Some(c) = shells.get(&f.shell) { f.color = Some(*c); } }
}

/// The materials and colours of a file, ready to be looked up.
pub struct Looks<'a> { ir: &'a CadIr, of: HashMap<&'a BodyId, &'a Appearance>, faces: HashMap<&'a BodyId, HashMap<[u8; 3], usize>> }

/// The usual ones to choose from by weight. Many alloys weigh the same, so only one stands for each kind.
const USUAL: [&str; 16] = ["al6061", "steel", "inox", "brass", "copper", "ti64", "zamak", "az31", "abs", "pa12", "petg", "pom", "pcm", "pp", "ptfe", "pmma"];
/// The material that is as heavy, among the metals or among the plastics. If none is, the weight comes back too.
fn nearest(d: f64, metal: bool) -> (Option<&'static str>, Option<f64>) {
    let m = USUAL.iter().map(|m| material(m)).filter(|m| m.group.metal() == metal).min_by(|a, b| (a.density - d).abs().total_cmp(&(b.density - d).abs()));
    (m.map(|m| m.id), if m.is_some_and(|m| (m.density - d).abs() < NEAR * m.density) { None } else { Some(d) })
}

impl<'a> Looks<'a> {
    pub fn new(ir: &'a CadIr) -> Self {
        let all: HashMap<_, &Appearance> = ir.model.appearances.iter().map(|a| (&a.id, a)).collect();
        let of = ir.model.appearance_bindings.iter().filter(|b| b.target.path.is_none() && b.target.state.is_none())
            .filter_map(|b| if let AppearanceTarget::Body(i) = &b.target.entity { Some((i, *all.get(&b.appearance)?)) } else { None }).collect();
        let g = &ir.geometry;
        let regions: HashMap<_, _> = g.regions.iter().map(|r| (&r.id, &r.body)).collect();
        let shells: HashMap<_, _> = g.shells.iter().filter_map(|s| Some((&s.id, *regions.get(&s.region)?))).collect();
        let mut faces: HashMap<&BodyId, HashMap<[u8; 3], usize>> = HashMap::new();
        for f in &g.faces { if let (Some(c), Some(b)) = (f.color, shells.get(&f.shell)) { *faces.entry(b).or_default().entry(bytes(c)).or_default() += 1; } }
        Self { ir, of, faces }
    }

    pub fn body(&self, id: &BodyId) -> Look {
        let mut l = Look::default();
        let bound = self.of.get(id);
        // The parts of a material: how it looks, how it bends, how warm it gets. All begin with its name.
        let parts: Vec<&Appearance> = bound.and_then(|a| a.physical_token.as_ref()).map_or(vec![], |t| {
            let begin = format!("{t}_physmat_aspects");
            self.ir.model.appearances.iter().filter(|a| a.name.as_ref().is_some_and(|n| n.starts_with(&begin))).collect()
        });
        let heavy = parts.iter().find_map(|a| ["structural_Density", "thermal_Density"].iter().find_map(|k| a.properties.get(*k))).map(|d| d.get() / 1000.0).filter(|d| *d > 0.0);
        if let Some(d) = heavy {
            let metal = parts.iter().any(|a| a.schema.as_ref().is_some_and(|s| s.contains("Metal")));
            (l.material, l.other) = nearest(d, metal);
        }
        let own: Vec<[u8; 3]> = parts.iter().filter_map(|a| a.base_color).map(bytes).collect();
        let faces = self.faces.get(id);
        let color = self.ir.geometry.bodies.iter().find(|b| b.id == *id).and_then(|b| b.color).or_else(|| bound.and_then(|a| a.base_color)).map(bytes)
            .or_else(|| faces.and_then(|f| f.iter().max_by_key(|(c, n)| (**n, **c)).map(|(c, _)| *c)));
        l.spots = faces.map_or(0, |f| f.iter().filter(|(c, _)| Some(**c) != color).map(|(_, n)| n).sum());
        l.color = color.filter(|c| *c != PLAIN && !(l.material.is_some() && l.other.is_none() && own.contains(c))).map(hex);
        l
    }
}

fn list(l: &[String]) -> String { match l { [] => String::new(), [a] => a.clone(), [a @ .., b] => if a.len() > 5 { format!("{} and {} more", a[..5].join(", "), a.len() - 4) } else { format!("{} and {b}", a.join(", ")) } } }

/// Gives the bodies of a part their names, materials and colours, and says what could not be kept.
pub fn dress(part: &mut Part, bodies: &[(Name, &Solid, Look)], notes: &mut Vec<String>) {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for m in bodies.iter().filter_map(|b| b.2.material) { *count.entry(m).or_default() += 1; }
    // What most bodies are made of is the material of the part. The others say their own.
    if let Some((m, _)) = count.into_iter().max_by_key(|(m, n)| (*n, std::cmp::Reverse(*m))) { part.material = m.into(); }
    let mut other: Vec<(f64, &str, Vec<String>)> = vec![];
    for (i, (id, s, l)) in bodies.iter().enumerate() {
        let look = BodyLook { name: s.name.clone().unwrap_or_default(), hide: s.hidden, material: l.material.filter(|m| *m != part.material).unwrap_or_default().into(), color: l.color.clone().unwrap_or_default(), ..BodyLook::default() };
        if look != BodyLook::default() { part.bodies.insert(*id, look); }
        if let (Some(d), Some(m)) = (l.other, l.material) {
            let n = s.name.clone().unwrap_or_else(|| if bodies.len() == 1 { "The body".into() } else { format!("Body {}", i + 1) });
            match other.iter_mut().find(|o| (o.0 - d).abs() < 1e-6 && o.1 == m) { Some(o) => if !o.2.contains(&n) { o.2.push(n); }, None => other.push((d, m, vec![n])) }
        }
    }
    for (d, m, n) in other {
        let one = n.len() == 1;
        notes.push(format!("{} {} made of a material that is not in the list here ({} g/cm³). {} weight is counted as {}.", list(&n), if one { "is" } else { "are" }, app_doc::sums::number((d * 100.0).round() / 100.0), if one { "Its" } else { "Their" }, material(m).name));
    }
    let spots: usize = bodies.iter().map(|b| b.2.spots).sum();
    if spots > 0 { notes.push(format!("{spots} face{} a colour of {} own. Here a body has one colour.", if spots == 1 { " has" } else { "s have" }, if spots == 1 { "its" } else { "their" })); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_unknown_material_counts_as_the_nearest_of_its_kind() {
        assert_eq!(nearest(7.75, true), (Some("steel"), None));
        assert_eq!(nearest(8.96, true), (Some("copper"), None));
        assert_eq!(nearest(19.3, true), (Some("copper"), Some(19.3)));
        assert_eq!(nearest(2.7, true), (Some("al6061"), None));
        assert_eq!(nearest(1.04, false), (Some("abs"), None));
        assert_eq!(nearest(1.06, false), (Some("abs"), Some(1.06)));
        assert_eq!(nearest(3.0, false), (Some("ptfe"), Some(3.0)));
    }
    #[test]
    fn long_lists_are_cut() {
        let l = |n: usize| list(&(1..=n).map(|i| i.to_string()).collect::<Vec<_>>());
        assert_eq!((l(1), l(2), l(6)), ("1".into(), "1 and 2".into(), "1, 2, 3, 4, 5 and 6".into()));
        assert_eq!(l(9), "1, 2, 3, 4, 5 and 4 more");
    }
}
