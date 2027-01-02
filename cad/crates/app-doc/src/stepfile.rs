//! What a STEP file says about its solids besides their shape: how the parts are called and which colour they have. The kernel reads
//! the shapes; this walks through the same tree in the same order, so the first name belongs to the first solid. It also writes colours
//! into a file, for the kernel writes none.
use crate::meant::Stuff;
use crate::pic::Wear;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The name and the colour of one solid, as far as the file gives them. `faces` are those that look different, by their place among all
/// `count` of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said { pub name: String, pub color: Option<Wear>, pub faces: Vec<(usize, Wear)>, pub count: usize, /** What it is made of. */ pub stuff: Option<Stuff> }

/// Only these matter here. The thousands of points and curves are passed over.
pub(crate) const KNOWN: [&str; 45] = [
    "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS", "CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM", "PROPERTY_DEFINITION", "PROPERTY_DEFINITION_REPRESENTATION", "MATERIAL_DESIGNATION", "REPRESENTATION", "DESCRIPTIVE_REPRESENTATION_ITEM", "MEASURE_REPRESENTATION_ITEM",
    "MEASURE_WITH_UNIT", "LENGTH_MEASURE_WITH_UNIT", "MASS_MEASURE_WITH_UNIT", "DERIVED_UNIT", "DERIVED_UNIT_ELEMENT", "LENGTH_UNIT", "MASS_UNIT", "SI_UNIT", "CONVERSION_BASED_UNIT", "CHARACTERIZED_OBJECT",
    "CLOSED_SHELL", "OPEN_SHELL", "ORIENTED_CLOSED_SHELL","PRODUCT", "PRODUCT_DEFINITION", "PRODUCT_DEFINITION_FORMATION", "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE", "PRODUCT_DEFINITION_SHAPE", "SHAPE_DEFINITION_REPRESENTATION",
    "ADVANCED_BREP_SHAPE_REPRESENTATION", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "FACETED_BREP_SHAPE_REPRESENTATION", "TESSELLATED_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION", "MAPPED_ITEM", "REPRESENTATION_MAP",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE", "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION", "REPRESENTATION_RELATIONSHIP", "SHAPE_REPRESENTATION_RELATIONSHIP", "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION",
    "MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "TESSELLATED_SOLID", "SHELL_BASED_SURFACE_MODEL", "STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"];
/// On the way from a solid to its colour.
const PAINT: [&str; 12] = ["SURFACE_STYLE_TRANSPARENT", "PRESENTATION_STYLE_BY_CONTEXT", "DRAUGHTING_PRE_DEFINED_COLOUR", "PRESENTATION_STYLE_ASSIGNMENT", "SURFACE_STYLE_USAGE", "SURFACE_SIDE_STYLE", "SURFACE_STYLE_FILL_AREA", "FILL_AREA_STYLE", "FILL_AREA_STYLE_COLOUR", "COLOUR_RGB", "SURFACE_STYLE_RENDERING", "SURFACE_STYLE_RENDERING_WITH_PROPERTIES"];

/// One line of the file: every kind it is, with what stands between its brackets.
pub(crate) type Entity<'a> = Vec<(&'a str, &'a str)>;

/// Splits at commas that are in no brackets and in no text.
pub(crate) fn args(s: &str) -> Vec<&str> {
    let (mut out, mut deep, mut quoted, mut from) = (vec![], 0i32, false, 0);
    for (i, c) in s.bytes().enumerate() {
        match c { b'\'' => quoted = !quoted, _ if quoted => {} b'(' => deep += 1, b')' => deep -= 1, b',' if deep == 0 => { out.push(s[from..i].trim()); from = i + 1; } _ => {} }
    }
    out.push(s[from..].trim());
    out
}
pub(crate) fn id(s: &str) -> Option<u64> { s.trim().strip_prefix('#')?.trim().parse().ok() }
pub(crate) fn list(s: &str) -> Vec<&str> { s.trim().strip_prefix('(').and_then(|s| s.strip_suffix(')')).map_or(vec![], args) }
/// Every `#12` in it that is not part of a text.
pub(crate) fn refs(s: &str) -> Vec<u64> {
    let (mut out, mut quoted) = (vec![], false);
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\'' => quoted = !quoted,
            b'#' if !quoted => { let a = i + 1; while i + 1 < b.len() && b[i + 1].is_ascii_digit() { i += 1; } if let Ok(n) = s[a..=i].parse() { out.push(n); } }
            _ => {}
        }
        i += 1;
    }
    out
}
/// A text of the file as people write it: `''` is one quote, and `\X2\00FC\X0\` a letter.
pub(crate) fn words(s: &str) -> String {
    let s = s.trim();
    let Some(s) = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) else { return String::new() };
    let s = s.replace("''", "'");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let hex = |t: &str, n: usize| -> String { let v: Vec<u32> = (0..t.len() / n).filter_map(|k| u32::from_str_radix(t.get(k * n..(k + 1) * n)?, 16).ok()).collect(); if n == 4 { char::decode_utf16(v.iter().map(|c| *c as u16)).map(|c| c.unwrap_or('\u{fffd}')).collect() } else { v.into_iter().filter_map(char::from_u32).collect() } };
        let wide = [("\\X2\\", 4), ("\\X4\\", 8)].into_iter().find_map(|(k, n)| { let t = rest.strip_prefix(k)?; let e = t.find("\\X0\\")?; Some((hex(&t[..e], n), &t[e + 4..])) });
        if let Some((t, r)) = wide { out.push_str(&t); rest = r; }
        else if let Some(t) = rest.strip_prefix("\\X\\") && t.is_char_boundary(2.min(t.len())) && t.len() >= 2 { out.push_str(&hex(&t[..2], 2)); rest = &t[2..]; }
        else if let Some(t) = rest.strip_prefix("\\S\\") && let Some(c) = t.chars().next() { out.push(char::from_u32(c as u32 + 128).unwrap_or(c)); rest = &t[c.len_utf8()..]; }
        else { let n = if rest.starts_with("\\\\") { 2 } else { 1 }; out.push('\\'); rest = &rest[n..]; }
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn entities(t: &str) -> BTreeMap<u64, Entity<'_>> { entities_of(t, &|k| KNOWN.contains(&k) || PAINT.contains(&k)) }
/// Those of which `wanted` knows one of the kinds.
pub(crate) fn entities_of<'a>(t: &'a str, wanted: &dyn Fn(&str) -> bool) -> BTreeMap<u64, Entity<'a>> {
    let mut out = BTreeMap::new();
    let Some(from) = t.find("DATA;") else { return out };
    let b = t.as_bytes();
    let mut at = from + 5;
    while at < b.len() {
        // to the end of this line of the file, which may well be several lines of text
        let (mut end, mut quoted) = (at, false);
        while end < b.len() && (quoted || b[end] != b';') { if b[end] == b'\'' { quoted = !quoted; } end += 1; }
        let s = t[at..end].trim();
        at = end + 1;
        if s.starts_with("ENDSEC") { break; }
        let Some((no, what)) = s.split_once('=') else { continue };
        let Some(no) = id(no) else { continue };
        let what = what.trim();
        let kinds: Entity<'_> = if let Some(inner) = what.strip_prefix('(').and_then(|w| w.strip_suffix(')')) {
            // several kinds at once, one after the other
            let (mut l, mut rest) = (vec![], inner.trim());
            while let Some(i) = rest.find('(') {
                let (mut deep, mut quoted, mut e) = (0, false, i);
                for (k, c) in rest.bytes().enumerate().skip(i) { match c { b'\'' => quoted = !quoted, _ if quoted => {} b'(' => deep += 1, b')' => { deep -= 1; if deep == 0 { e = k; break; } } _ => {} } }
                if e == i { break; }
                l.push((rest[..i].trim(), &rest[i + 1..e]));
                rest = rest[e + 1..].trim();
            }
            l
        } else { what.split_once('(').and_then(|(k, a)| Some((k.trim(), a.trim_end().strip_suffix(')')?))).into_iter().collect() };
        if kinds.iter().any(|k| wanted(k.0)) { out.insert(no, kinds); }
    }
    out
}

/// The solids of the file one after the other. Nothing at all if the file is not understood.
pub fn solids(text: &str) -> Vec<Said> { read(&entities(text)).into_iter().map(|f| f.said).collect() }

/// The eight colours that have a name instead of numbers.
fn named(s: &str) -> Option<[u8; 3]> {
    Some(match s.to_ascii_lowercase().as_str() { "red" => [255, 0, 0], "green" => [0, 255, 0], "blue" => [0, 0, 255], "yellow" => [255, 255, 0], "magenta" => [255, 0, 255], "cyan" => [0, 255, 255], "black" => [0, 0, 0], "white" => [255, 255, 255], _ => return None })
}

/// How many kilograms and millimetres a unit stands for, multiplied, and to which powers it has them.
pub(crate) fn unit(all: &BTreeMap<u64, Entity<'_>>, i: u64, deep: u32) -> Option<(f64, f64, f64)> {
    let e = all.get(&i).filter(|_| deep < 6)?;
    let get = |k: &str| e.iter().find(|q| q.0 == k).map(|q| args(q.1));
    if let Some(a) = get("DERIVED_UNIT") {
        let mut u = (1.0, 0.0, 0.0);
        for k in refs(a.first()?) {
            let b = all.get(&k)?.iter().find(|q| q.0 == "DERIVED_UNIT_ELEMENT").map(|q| args(q.1))?;
            let (v, p) = (unit(all, id(b.first()?)?, deep + 1)?, b.get(1)?.parse::<f64>().ok()?);
            u = (u.0 * v.0.powf(p), u.1 + v.1 * p, u.2 + v.2 * p);
        }
        return Some(u);
    }
    let (mass, length) = (get("MASS_UNIT").is_some(), get("LENGTH_UNIT").is_some());
    if mass == length { return None; }
    let of = |k: f64| (k, f64::from(u8::from(mass)), f64::from(u8::from(length)));
    if let Some(a) = get("SI_UNIT") {
        let big = match a.first()?.trim_matches('.') { "MEGA" => 1e6, "KILO" => 1e3, "HECTO" => 1e2, "DECA" => 10.0, "DECI" => 0.1, "CENTI" => 0.01, "MILLI" => 1e-3, "MICRO" => 1e-6, "$" => 1.0, _ => return None };
        return match a.get(1)?.trim_matches('.') { "GRAM" if mass => Some(of(big / 1e3)), "METRE" if length => Some(of(big * 1e3)), _ => None };
    }
    // an inch, a pound: so many of another one
    let (n, u) = measured(all, id(get("CONVERSION_BASED_UNIT")?.get(1)?)?)?;
    let v = unit(all, u, deep + 1)?;
    ((v.1, v.2) == (of(1.0).1, of(1.0).2)).then(|| of(n * v.0))
}
/// A number and its unit.
pub(crate) fn measured(all: &BTreeMap<u64, Entity<'_>>, i: u64) -> Option<(f64, u64)> {
    all.get(&i)?.iter().filter(|k| k.0.contains("MEASURE")).find_map(|k| {
        let a = args(k.1);
        let n = a.iter().find_map(|s| s.strip_suffix(')')?.split_once('(')?.1.trim().parse::<f64>().ok())?;
        Some((n, a.iter().rev().find_map(|s| id(s))?))
    })
}
/// How many grams in a cubic centimetre one of a unit is, if it is a weight in a volume. Autodesk Inventor writes gram times cubic
/// centimetre where it means gram in a cubic centimetre: a density can't be anything else, so that is taken as it is meant.
fn per_volume((k, mass, length): (f64, f64, f64)) -> Option<f64> {
    if mass != 1.0 || length.abs() != 3.0 { return None; }
    if length < 0.0 { return Some(k * 1e6); }
    // the length went in with the wrong sign, and the only one that this is known of is the centimetre
    ((k / 1e-3 / 1e3 - 1.0).abs() < 1e-9).then_some(1.0)
}
/// A name that a program made up, like "Solid12".
fn made_up(s: &str) -> bool {
    let s = s.to_lowercase();
    let word = s.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, ' ' | '_' | '-' | '.' | '(' | ')'));
    matches!(word, "" | "none" | "null" | "solid" | "body" | "brep" | "manifold_solid_brep" | "volumenkörper" | "körper" | "solide" | "corps" | "sólido" | "solido" | "corpo" | "cuerpo" | "partbody" | "shape")
}
/// What the file says the parts are made of, by the number of the part.
fn stuffs(all: &BTreeMap<u64, Entity<'_>>, shown: &HashMap<u64, u64>) -> HashMap<u64, Stuff> {
    let mut out: HashMap<u64, Stuff> = HashMap::new();
    let mut of: HashMap<u64, u64> = HashMap::new();
    for (i, e) in all {
        for (k, a) in e {
            let a = match *k { "PROPERTY_DEFINITION" | "MATERIAL_DESIGNATION" => args(a), _ => continue };
            if *k == "MATERIAL_DESIGNATION" { for d in a.get(1).map_or(vec![], |s| refs(s)) { out.entry(shown.get(&d).copied().unwrap_or(d)).or_default().name = words(a[0]); } continue; }
            let is = |n: usize| a.get(n).is_some_and(|s| { let s = words(s).to_lowercase(); s.contains("material") || s.contains("density") });
            if let (true, Some(d)) = (is(0) || is(1), a.get(2).and_then(|s| id(s))) { of.insert(*i, shown.get(&d).copied().unwrap_or(d)); }
        }
    }
    if of.is_empty() { return out; }
    for e in all.values() {
        let Some(a) = e.iter().find(|k| k.0 == "PROPERTY_DEFINITION_REPRESENTATION").map(|k| args(k.1)) else { continue };
        let (Some(d), Some(r)) = (a.first().and_then(|s| id(s)).and_then(|p| of.get(&p)), a.get(1).and_then(|s| id(s))) else { continue };
        let Some(l) = all.get(&r).and_then(|e| e.iter().find(|k| k.0 == "REPRESENTATION")).and_then(|k| Some(refs(args(k.1).get(1)?))) else { continue };
        for i in l {
            let Some(e) = all.get(&i) else { continue };
            if let Some(k) = e.iter().find(|k| k.0 == "DESCRIPTIVE_REPRESENTATION_ITEM") {
                let a = args(k.1);
                if let Some(n) = a.iter().rev().map(|s| words(s)).find(|s| !s.is_empty()) { out.entry(*d).or_default().name = n; }
            } else if let Some((n, u)) = measured(all, i) && let Some(k) = unit(all, u, 0).and_then(per_volume) && n * k > 0.0 {
                out.entry(*d).or_default().density = Some(n * k);
            }
        }
    }
    out
}

/// A solid in the file: what is said of it, its number, those of the shape and the part it is in, and those of its faces.
pub(crate) struct Found { pub said: Said, pub id: u64, pub within: u64, pub part: Option<u64>, pub faces: Vec<u64> }
pub(crate) fn read(all: &BTreeMap<u64, Entity<'_>>) -> Vec<Found> {
    let part = |i: u64, k: &str| all.get(&i).and_then(|e| e.iter().find(|q| q.0 == k)).map(|q| args(q.1));
    let nth = |a: &[&str], n: usize| a.get(n).and_then(|s| id(s));
    let is_solid = |i: u64| all.get(&i).is_some_and(|e| e.iter().any(|q| matches!(q.0, "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "TESSELLATED_SOLID")));
    let is_shape = |i: u64| is_solid(i) || part(i, "SHELL_BASED_SURFACE_MODEL").is_some();

    // which part a shape belongs to
    let mut shown: HashMap<u64, u64> = HashMap::new();
    for i in all.keys() { if let Some(a) = part(*i, "PRODUCT_DEFINITION_SHAPE") && let Some(d) = nth(&a, 2) { shown.insert(*i, d); } }
    let mut owner: HashMap<u64, u64> = HashMap::new();
    for i in all.keys() { if let Some(a) = part(*i, "SHAPE_DEFINITION_REPRESENTATION") && let (Some(p), Some(r)) = (nth(&a, 0), nth(&a, 1)) && let Some(d) = shown.get(&p) { owner.insert(r, *d); } }
    let called = |d: u64| -> Option<String> {
        let f = nth(&part(d, "PRODUCT_DEFINITION").or_else(|| part(d, "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS"))?, 2)?;
        let p = part(f, "PRODUCT_DEFINITION_FORMATION").or_else(|| part(f, "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE"))?;
        let q = part(nth(&p, 2)?, "PRODUCT")?;
        [q.get(1), q.first()].into_iter().flatten().map(|s| words(s)).find(|s| !s.is_empty())
    };

    // what is in what, in the order in which the kernel looks at it
    let mut items: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    // (and what puts it there, for a colour may count only for one of several copies)
    type Inner = HashMap<u64, Vec<(u64, [u64; 2])>>;
    let mut inner: Inner = HashMap::new();
    let mut child: HashSet<u64> = HashSet::new();
    let mut put = |to: u64, c: u64, by: [u64; 2], inner: &mut Inner| { inner.entry(to).or_default().push((c, by)); child.insert(c); };
    for i in all.keys() {
        let Some(a) = ["ADVANCED_BREP_SHAPE_REPRESENTATION", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "FACETED_BREP_SHAPE_REPRESENTATION", "TESSELLATED_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION"].into_iter().find_map(|k| part(*i, k)) else { continue };
        let l: Vec<u64> = a.get(1).map_or(vec![], |s| list(s)).into_iter().filter_map(id).collect();
        for n in &l { if let Some(m) = part(*n, "MAPPED_ITEM") && let Some(r) = nth(&m, 1).and_then(|m| part(m, "REPRESENTATION_MAP")).and_then(|r| nth(&r, 1)) { put(*i, r, [*n, *n], &mut inner); } }
        items.insert(*i, l);
    }
    let mut used: HashSet<u64> = HashSet::new();
    let two = |r: u64, turn: Option<(u64, u64)>| -> Option<(u64, u64)> {
        let a = part(r, "REPRESENTATION_RELATIONSHIP")?;
        part(r, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")?;
        let (x, y) = (nth(&a, 2)?, nth(&a, 3)?);
        Some(if turn.is_some_and(|(p, c)| owner.get(&x) == Some(&p) && owner.get(&y) == Some(&c)) { (x, y) } else { (y, x) })
    };
    for i in all.keys() {
        let Some(a) = part(*i, "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") else { continue };
        let Some(r) = nth(&a, 0) else { continue };
        let turn = nth(&a, 1).and_then(|p| shown.get(&p)).and_then(|n| part(*n, "NEXT_ASSEMBLY_USAGE_OCCURRENCE")).and_then(|n| Some((nth(&n, 3)?, nth(&n, 4)?)));
        if turn.is_some_and(|(p, c)| !all.contains_key(&p) || !all.contains_key(&c)) { used.insert(r); continue; }
        if let Some((p, c)) = two(r, turn) { used.insert(r); put(p, c, [r, *i], &mut inner); }
    }
    for i in all.keys().filter(|i| !used.contains(i)) { if let Some((p, c)) = two(*i, None) { put(p, c, [*i, *i], &mut inner); } }
    // an empty shape that points at the one with the solids in it
    let mut same: HashMap<u64, u64> = HashMap::new();
    for i in all.keys().filter(|i| !used.contains(i) && part(**i, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION").is_none()) {
        if part(*i, "SHAPE_REPRESENTATION_RELATIONSHIP").is_none() { continue; }
        let Some(a) = part(*i, "REPRESENTATION_RELATIONSHIP").or_else(|| part(*i, "SHAPE_REPRESENTATION_RELATIONSHIP")) else { continue };
        let (Some(x), Some(y)) = (nth(&a, 2), nth(&a, 3)) else { continue };
        let (Some(p), Some(q)) = (items.get(&x), items.get(&y)) else { continue };
        let has = |l: &[u64]| l.iter().any(|i| is_shape(*i));
        let (p, c) = if has(p) && !has(q) { (y, x) } else { (x, y) };
        same.insert(c, p);
        put(p, c, [*i, *i], &mut inner);
    }

    // the colours of things, and those that only count within certain others: in an assembly one copy of a part may be red
    let mut color: HashMap<u64, Wear> = HashMap::new();
    let mut tied: HashMap<u64, Vec<(Vec<u64>, Wear)>> = HashMap::new();
    for e in all.values() {
        let get = |k: &str| e.iter().find(|q| q.0 == k).map(|q| args(q.1));
        let Some(a) = get("STYLED_ITEM").filter(|a| a.len() > 2).or_else(|| get("OVER_RIDING_STYLED_ITEM")).or_else(|| get("CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM")) else { continue };
        let (Some(styles), Some(on)) = (a.get(1), nth(&a, 2)) else { continue };
        let mut within = get("CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM").and_then(|a| Some(refs(a.last()?))).unwrap_or_default();
        let (mut row, mut seen, mut is, mut clear) = (refs(styles), HashSet::new(), None::<[u8; 3]>, false);
        while let Some(i) = row.pop() {
            if !seen.insert(i) || seen.len() > 200 { continue; }
            if let Some(c) = part(i, "COLOUR_RGB") { let v: Vec<f64> = c.iter().skip(1).filter_map(|v| v.parse().ok()).collect(); if let [r, g, b] = v[..] { is.get_or_insert([r, g, b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)); } continue; }
            if let Some(c) = part(i, "SURFACE_STYLE_TRANSPARENT") { clear |= c.first().and_then(|v| v.parse::<f64>().ok()).is_some_and(|v| v > 0.3); continue; }
            if let Some(c) = part(i, "DRAUGHTING_PRE_DEFINED_COLOUR") { is = is.or(c.first().and_then(|s| named(&words(s)))); continue; }
            if let Some(a) = part(i, "PRESENTATION_STYLE_BY_CONTEXT") { row.extend(a.first().map_or(vec![], |s| refs(s))); within.extend(nth(&a, 1)); continue; }
            if let Some(e) = all.get(&i) { for k in e.iter().filter(|k| PAINT.contains(&k.0)) { row.extend(refs(k.1)); } }
        }
        let Some(c) = is.map(|c| if clear { Wear::clear_in(c, 0.0) } else { Wear::Paint(c) }) else { continue };
        if within.is_empty() { color.insert(on, c); } else { tied.entry(on).or_default().push((within, c)); }
    }

    /// `path` is the way down to where it stands: every shape, and what put it there.
    struct Walk<'a> { items: &'a BTreeMap<u64, Vec<u64>>, inner: &'a Inner, on: HashSet<u64>, path: Vec<u64>, out: Vec<(u64, u64, Vec<u64>)>, is: &'a dyn Fn(u64) -> bool }
    impl Walk<'_> {
        fn go(&mut self, r: u64) {
            if self.out.len() > 200_000 || !self.on.insert(r) { return; }
            self.path.push(r);
            for i in self.items.get(&r).into_iter().flatten() { if (self.is)(*i) { self.out.push((r, *i, self.path.clone())); } }
            for (c, by) in self.inner.get(&r).into_iter().flatten() { self.path.extend(by); self.go(*c); self.path.truncate(self.path.len() - 2); }
            self.path.pop();
            self.on.remove(&r);
        }
    }
    let mut roots: Vec<u64> = items.keys().copied().filter(|i| !child.contains(i)).collect();
    if roots.is_empty() { roots = items.keys().copied().collect(); }
    let mut w = Walk { items: &items, inner: &inner, on: HashSet::new(), path: vec![], out: vec![], is: &is_solid };
    for r in roots { w.go(r); }
    let found = w.out;

    let stuff = stuffs(all, &shown);
    let shell = |i: u64| part(i, "CLOSED_SHELL").or_else(|| part(i, "OPEN_SHELL")).and_then(|a| Some(refs(a.get(1)?))).unwrap_or_default();
    // the outer skin first, then those of the hollows, each with the shell it is in
    let faces_of = |i: u64| -> Vec<(u64, u64)> {
        let Some(a) = part(i, "MANIFOLD_SOLID_BREP").filter(|a| a.len() > 1).or_else(|| part(i, "BREP_WITH_VOIDS")) else { return vec![] };
        a.iter().skip(1).flat_map(|s| refs(s)).map(|s| part(s, "ORIENTED_CLOSED_SHELL").and_then(|o| nth(&o, 2)).unwrap_or(s)).flat_map(|s| shell(s).into_iter().map(move |f| (f, s))).collect()
    };
    // which one of the solids of its part it is
    let nth_of = |r: u64, i: u64| { let l: Vec<u64> = items[&r].iter().copied().filter(|q| is_solid(*q)).collect(); (l.len() > 1).then(|| l.iter().position(|q| *q == i).map_or(1, |k| k + 1)) };
    let mut known: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
    found.into_iter().map(|(r, i, path)| {
        let faces = known.entry(i).or_insert_with(|| faces_of(i));
        // what counts for this copy alone goes before what counts for all of them
        let here = |x: u64| tied.get(&x)?.iter().find(|t| t.0.iter().all(|c| path.contains(c) || *c == i)).map(|t| t.1);
        let on = |x: u64| here(x).or_else(|| color.get(&x).copied());
        let own_of: Vec<Option<Wear>> = faces.iter().map(|(f, s)| on(*f).or_else(|| on(*s))).collect();
        // some programs colour every face and not the solid: then the colour that most faces have is that of the solid
        let mut times: BTreeMap<Wear, usize> = BTreeMap::new();
        if own_of.iter().all(Option::is_some) { for c in own_of.iter().flatten() { *times.entry(*c).or_default() += 1; } }
        // a copy may have a colour as a whole, the outermost first; a solid without one looks like the shape it is in
        let copy = path.iter().find_map(|p| here(*p).or_else(|| color.get(p).copied().filter(|_| !items.contains_key(p)))).or_else(|| here(i));
        let usual = times.into_iter().max_by_key(|t| t.1).map(|t| t.0).or_else(|| on(i)).or_else(|| path.iter().rev().find_map(|p| color.get(p).copied()));
        let whole_color = copy.or(usual);
        // (a face in the usual colour goes along when a copy has another one)
        let spots = own_of.iter().enumerate().filter_map(|(k, c)| Some((k, (*c)?))).filter(|c| Some(c.1) != usual && Some(c.1) != whole_color).collect();
        let of = owner.get(&r).or_else(|| owner.get(same.get(&r)?)).copied();
        let whole = of.and_then(called).unwrap_or_default();
        let stuff = if stuff.is_empty() { None } else { of.and_then(|d| stuff.get(&d)).or_else(|| path.iter().rev().filter_map(|p| owner.get(p)).find_map(|d| stuff.get(d))).cloned() };
        // several solids in one part: each may have a name of its own
        let own = all[&i].iter().filter_map(|k| args(k.1).first().map(|s| words(s))).find(|s| !s.is_empty()).unwrap_or_default();
        let name = match nth_of(r, i) {
            _ if whole.is_empty() => if made_up(&own) && !own.contains(|c: char| c.is_ascii_digit()) { String::new() } else { own },
            Some(_) if !made_up(&own) => own,
            Some(n) => format!("{whole} ({n})"),
            None => whole,
        };
        let said = Said { name, color: whole_color, faces: spots, count: faces.len(), stuff };
        Found { said, id: i, within: r, part: of, faces: faces.iter().map(|f| f.0).collect() }
    }).collect()
}

/// The colours of a solid that goes out, in the order of the solids: its own, those of single faces, and how many faces it has. And
/// what it is made of, as a name and the grams in a cubic centimetre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint { pub color: Option<[u8; 3]>, pub faces: Vec<(usize, [u8; 3])>, pub count: usize, pub stuff: Option<(String, f64)> }
/// Text as a file holds it, the other way round than `string`.
pub(crate) fn quoted(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for c in s.chars() { match c { '\'' => out += "''", '\\' => out += "\\\\", ' '..='~' => out.push(c), c if (c as u32) < 0x20 => {} c if (c as u32) < 0x1_0000 => { let _ = write!(out, "\\X2\\{:04X}\\X0\\", c as u32); } c => { let _ = write!(out, "\\X4\\{:08X}\\X0\\", c as u32); } } }
    out
}

/// The largest number of an entity in the file: new ones go on behind it.
pub(crate) fn last(text: &str) -> u64 {
    let (b, mut last, mut i) = (text.as_bytes(), 0u64, 0);
    while i < b.len() { if b[i] == b'#' { let mut n = 0u64; while i + 1 < b.len() && b[i + 1].is_ascii_digit() { i += 1; n = n.saturating_mul(10).saturating_add(u64::from(b[i] - b'0')); } last = last.max(n.min(1 << 40)); } i += 1; }
    last
}

/// The file with colours and materials in it. Where it is not clear which solid or face is meant, they stay without.
pub fn paint(text: &str, looks: &[Paint]) -> String {
    use std::fmt::Write;
    let all = entities(text);
    let found = read(&all);
    let end = text.rfind("ENDSEC;");
    let (Some(end), true, true) = (end, found.len() == looks.len(), looks.iter().any(|l| l.color.is_some() || !l.faces.is_empty() || l.stuff.is_some())) else { return text.into() };
    let mut last = last(text);
    let mut out = String::new();
    let mut add = |s: &str| { last += 1; let _ = writeln!(out, "#{last}={s};"); last };
    let mut styles: HashMap<[u8; 3], u64> = HashMap::new();
    let mut within: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (f, l) in found.iter().zip(looks) {
        let mut style = |c: [u8; 3], add: &mut dyn FnMut(&str) -> u64| *styles.entry(c).or_insert_with(|| {
            let [r, g, b] = c.map(|v| format!("{:?}", (f64::from(v) / 255.0 * 1e6).round() / 1e6));
            let c = add(&format!("COLOUR_RGB('',{r},{g},{b})"));
            let c = add(&format!("FILL_AREA_STYLE_COLOUR('',#{c})"));
            let c = add(&format!("FILL_AREA_STYLE('',(#{c}))"));
            let c = add(&format!("SURFACE_STYLE_FILL_AREA(#{c})"));
            let c = add(&format!("SURFACE_SIDE_STYLE('',(#{c}))"));
            let c = add(&format!("SURFACE_STYLE_USAGE(.BOTH.,#{c})"));
            add(&format!("PRESENTATION_STYLE_ASSIGNMENT((#{c}))"))
        });
        let whole = l.color.map(|c| { let s = style(c, &mut add); add(&format!("STYLED_ITEM('color',(#{s}),#{})", f.id)) });
        within.entry(f.within).or_default().extend(whole);
        if f.faces.len() != l.count { continue; }
        for (k, c) in &l.faces {
            let Some(face) = f.faces.get(*k) else { continue };
            let s = style(*c, &mut add);
            let n = match whole { Some(w) => add(&format!("OVER_RIDING_STYLED_ITEM('overriding color',(#{s}),#{face},#{w})")), None => add(&format!("STYLED_ITEM('color',(#{s}),#{face})")) };
            within.entry(f.within).or_default().push(n);
        }
    }
    // a material belongs to a part of the file, so all solids in that have to be of the same
    let mut made: BTreeMap<u64, (u64, Option<&(String, f64)>)> = BTreeMap::new();
    for (f, l) in found.iter().zip(looks) { if let Some(p) = f.part { made.entry(p).and_modify(|m| if m.1 != l.stuff.as_ref() { m.1 = None; }).or_insert((f.within, l.stuff.as_ref())); } }
    if made.values().any(|m| m.1.is_some()) {
        let kg = add("(MASS_UNIT()NAMED_UNIT(*)SI_UNIT(.KILO.,.GRAM.))");
        let metre = add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))");
        let (kg, metre) = (add(&format!("DERIVED_UNIT_ELEMENT(#{kg},1.)")), add(&format!("DERIVED_UNIT_ELEMENT(#{metre},-3.)")));
        let unit = add(&format!("DERIVED_UNIT((#{kg},#{metre}))"));
        for (part, r, (name, density)) in made.iter().filter_map(|(p, m)| Some((p, &m.0, m.1?))) {
            let room = all.get(r).and_then(|e| e.iter().find(|k| k.0.ends_with("SHAPE_REPRESENTATION"))).and_then(|k| args(k.1).get(2).and_then(|s| id(s)));
            let Some(room) = room else { continue };
            let name = quoted(name);
            for (what, item) in [("material name", format!("DESCRIPTIVE_REPRESENTATION_ITEM('{name}','{name}')")), ("density", format!("MEASURE_REPRESENTATION_ITEM('density measure',POSITIVE_RATIO_MEASURE({:?}),#{unit})", (density * 1e6).round() / 1e3))] {
                let i = add(&item);
                let i = add(&format!("REPRESENTATION('{what}',(#{i}),#{room})"));
                let q = add(&format!("PROPERTY_DEFINITION('material property','{what}',#{part})"));
                add(&format!("PROPERTY_DEFINITION_REPRESENTATION(#{q},#{i})"));
            }
        }
    }
    for (r, l) in within.iter().filter(|w| !w.1.is_empty()) {
        let Some(room) = all.get(r).and_then(|e| e.iter().find(|k| k.0.ends_with("SHAPE_REPRESENTATION"))).and_then(|k| args(k.1).get(2).and_then(|s| id(s))) else { return text.into() };
        add(&format!("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{room})", l.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")));
    }
    format!("{}{out}{}", &text[..end], &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=PRODUCT('p1','Cover; big','',(#90));\n#2=PRODUCT_DEFINITION_FORMATION('','',#1);\n#3=PRODUCT_DEFINITION('design','',#2,#91);\n#4=PRODUCT_DEFINITION_SHAPE('','',#3);\n#5=SHAPE_DEFINITION_REPRESENTATION(#4,#6);\n#6=SHAPE_REPRESENTATION('',(#92),#93);\n#7=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#92,#8),#93);\n#8=MANIFOLD_SOLID_BREP('',#94);\n#9=SHAPE_REPRESENTATION_RELATIONSHIP('','',#6,#7);\n\
        #11=PRODUCT('T\\X2\\00FC\\X0\\r','T\\X2\\00FC\\X0\\r','',(#90));\n#12=PRODUCT_DEFINITION_FORMATION('','',#11);\n#13=PRODUCT_DEFINITION('design','',#12,#91);\n#14=PRODUCT_DEFINITION_SHAPE('','',#13);\n#15=SHAPE_DEFINITION_REPRESENTATION(#14,#17);\n#17=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#18),#93);\n#18=MANIFOLD_SOLID_BREP('Solid',#95);\n\
        #20=STYLED_ITEM('color',(#21),#18);\n#21=PRESENTATION_STYLE_ASSIGNMENT((#22));\n#22=SURFACE_STYLE_USAGE(.BOTH.,#23);\n#23=SURFACE_SIDE_STYLE('',(#24));\n#24=SURFACE_STYLE_FILL_AREA(#25);\n#25=FILL_AREA_STYLE('',(#26));\n#26=FILL_AREA_STYLE_COLOUR('',#27);\n#27=COLOUR_RGB('',1.,0.5,0.);\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn names_and_colours() {
        assert_eq!(solids(TWO), [Said { name: "Cover; big".into(), ..Said::default() }, Said { name: "Tür".into(), color: Some(Wear::Paint([255, 128, 0])), ..Said::default() }]);
    }

    fn painted(p: &Paint) -> Vec<(usize, Wear)> { p.faces.iter().map(|(k, c)| (*k, Wear::Paint(*c))).collect() }
    /// A window stays one: a colour that says how much one looks through it.
    #[test]
    fn glass_is_clear() {
        use crate::pic::{Coat, Skin, Tint};
        let with = |c: &str, much: &str| solids(&TWO.replace("#23=SURFACE_SIDE_STYLE('',(#24));", &format!("#23=SURFACE_SIDE_STYLE('',(#24,#30));\n#30=SURFACE_STYLE_RENDERING_WITH_PROPERTIES(.NORMAL_SHADING.,#27,(#31));\n#31=SURFACE_STYLE_TRANSPARENT({much});")).replace("1.,0.5,0.", c))[1].color;
        assert_eq!(with("1.,1.,1.", "0.8"), Some(Wear::Coat(Skin::Glass.into())));
        assert_eq!(with("0.1,0.3,0.9", "0.5"), Some(Wear::Coat(Coat { skin: Skin::Clear, tint: Tint::Blue })));
        assert_eq!(with("1.,0.5,0.", "0."), Some(Wear::Paint([255, 128, 0])));
    }
    /// What goes out comes back: the colour of a solid and those of its faces, also of one with a hollow.
    #[test]
    fn colours_go_out() {
        let t = TWO.replace("ENDSEC;\nEND-ISO", "#94=CLOSED_SHELL('',(#101,#102,#103));\n#95=CLOSED_SHELL('',(#104,#105));\nENDSEC;\nEND-ISO");
        let red = [200, 55, 45];
        let l = [Paint { color: Some(red), faces: vec![(1, [1, 2, 3])], count: 3, stuff: Some(("Stahl für 'C'".into(), 7.843)) }, Paint { color: None, faces: vec![(0, red)], count: 2, stuff: None }];
        let p = paint(&t, &l);
        let s = solids(&p);
        assert_eq!((s[0].color, &s[0].faces, s[0].count), (Some(Wear::Paint(red)), &painted(&l[0]), 3));
        assert_eq!((s[1].color, &s[1].faces, s[1].count), (Some(Wear::Paint([255, 128, 0])), &painted(&l[1]), 2));
        assert_eq!((s[0].stuff.clone().map(|s| (s.name, s.density)), &s[1].stuff), (Some(("Stahl für 'C'".into(), Some(7.843))), &None));
        assert_eq!(p.matches("COLOUR_RGB").count(), 3, "each colour once, and the one from before");
        assert!(p.ends_with("ENDSEC;\nEND-ISO-10303-21;\n") && p.starts_with(&t[..t.len() - 30]));
        // another number of faces or solids: better none than on a wrong one
        assert!(solids(&paint(&t, &[Paint { count: 4, ..l[0].clone() }, l[1].clone()]))[0].faces.is_empty());
        assert_eq!(paint(&t, &l[..1]), t);
        // every face has one and the solid has none: most of them count
        let q = paint(&t, &[Paint { color: None, faces: vec![(0, red), (1, red), (2, [9, 9, 9])], count: 3, stuff: None }, Paint::default()]);
        assert_eq!((solids(&q)[0].color, &solids(&q)[0].faces), (Some(Wear::Paint(red)), &vec![(2, Wear::Paint([9, 9, 9]))]));
        let hollow = t.replace("#8=MANIFOLD_SOLID_BREP('',#94)", "#8=BREP_WITH_VOIDS('',#94,(#96));\n#96=ORIENTED_CLOSED_SHELL('',*,#95,.F.)");
        assert_eq!(solids(&hollow)[0].count, 5);
    }

    /// One part that stands in an assembly twice comes out twice.
    #[test]
    fn a_part_used_twice() {
        let mut t = TWO.replace("ENDSEC;\nEND-ISO", "#40=PRODUCT('top','Top','',());\n#41=PRODUCT_DEFINITION_FORMATION('','',#40);\n#42=PRODUCT_DEFINITION('','',#41,#91);\n#43=PRODUCT_DEFINITION_SHAPE('','',#42);\n#44=SHAPE_DEFINITION_REPRESENTATION(#43,#45);\n#45=SHAPE_REPRESENTATION('',(#92),#93);\n@ENDSEC;\nEND-ISO");
        let mut use_ = String::new();
        for k in [50, 60] { use_ += &format!("#{}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#42,#13,$);\n#{}=PRODUCT_DEFINITION_SHAPE('','',#{k});\n#{}=(REPRESENTATION_RELATIONSHIP('','',#17,#45)REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#99)SHAPE_REPRESENTATION_RELATIONSHIP());\n#{}=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{});\n", k, k + 1, k + 2, k + 3, k + 2, k + 1); }
        t = t.replace('@', &use_);
        let l: Vec<String> = solids(&t).into_iter().map(|s| s.name).collect();
        assert_eq!(l, ["Cover; big", "Tür", "Tür"]);
    }

    /// Two copies of one part, and one of them is red in the assembly only. Programs say that in two ways.
    #[test]
    fn one_copy_has_another_colour() {
        let two = "#40=PRODUCT('top','Top','',());\n#41=PRODUCT_DEFINITION_FORMATION('','',#40);\n#42=PRODUCT_DEFINITION('','',#41,#91);\n#43=PRODUCT_DEFINITION_SHAPE('','',#42);\n#44=SHAPE_DEFINITION_REPRESENTATION(#43,#45);\n#45=SHAPE_REPRESENTATION('',(#92),#93);\n\
            #50=NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#42,#13,$);\n#51=PRODUCT_DEFINITION_SHAPE('','',#50);\n#52=(REPRESENTATION_RELATIONSHIP('','',#17,#45)REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#99)SHAPE_REPRESENTATION_RELATIONSHIP());\n#53=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#52,#51);\n\
            #60=NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#42,#13,$);\n#61=PRODUCT_DEFINITION_SHAPE('','',#60);\n#62=(REPRESENTATION_RELATIONSHIP('','',#17,#45)REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#98)SHAPE_REPRESENTATION_RELATIONSHIP());\n#63=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#62,#61);\n\
            #70=SURFACE_STYLE_USAGE(.BOTH.,#71);\n#71=SURFACE_SIDE_STYLE('',(#72));\n#72=SURFACE_STYLE_FILL_AREA(#73);\n#73=FILL_AREA_STYLE('',(#74));\n#74=FILL_AREA_STYLE_COLOUR('',#75);\n#75=DRAUGHTING_PRE_DEFINED_COLOUR('red');\n#76=PRESENTATION_STYLE_ASSIGNMENT((#70));\n#77=PRESENTATION_STYLE_BY_CONTEXT((#70),#63);\n@ENDSEC;\nEND-ISO";
        for how in ["#80=CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM('',(#76),#18,#20,(#62));\n", "#80=OVER_RIDING_STYLED_ITEM('',(#77),#18,#20);\n", "#80=(CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM((#63))OVER_RIDING_STYLED_ITEM(#20)REPRESENTATION_ITEM('')STYLED_ITEM('',(#76),#18));\n"] {
            let l: Vec<_> = solids(&TWO.replace("ENDSEC;\nEND-ISO", &two.replace('@', how))).into_iter().map(|s| s.color.map(Wear::rgb)).collect();
            assert_eq!(l, [None, Some([255, 128, 0]), Some([255, 0, 0])], "{how}");
        }
    }

    /// Several solids in one part: a real name of their own, or that of the part and a number.
    #[test]
    fn solids_of_one_part() {
        let t = TWO.replace("(#18),#93)", "(#18,#30,#31),#93)").replace("ENDSEC;\nEND-ISO", "#30=MANIFOLD_SOLID_BREP('Solid12',#95);\n#31=MANIFOLD_SOLID_BREP('Hinge',#95);\nENDSEC;\nEND-ISO");
        assert_eq!(solids(&t).into_iter().map(|s| s.name).collect::<Vec<_>>(), ["Cover; big", "Tür (1)", "Tür (2)", "Hinge"]);
    }

    /// Material and weight, in the units that the file has, and nothing where it says nothing.
    #[test]
    fn what_parts_are_made_of() {
        let more = "#201=PROPERTY_DEFINITION('material property','material name',#3);\n#202=PROPERTY_DEFINITION_REPRESENTATION(#201,#203);\n#203=REPRESENTATION('material name',(#204),#93);\n#204=DESCRIPTIVE_REPRESENTATION_ITEM('SAE 1020','SAE 1020');\n\
            #205=PROPERTY_DEFINITION('material property','density of part',#4);\n#206=PROPERTY_DEFINITION_REPRESENTATION(#205,#207);\n#207=REPRESENTATION('density of part',(#208),#93);\n@\
            #210=DERIVED_UNIT((#211,#212));\n#211=DERIVED_UNIT_ELEMENT(#213,1.);\n#212=DERIVED_UNIT_ELEMENT(#214,-3.);\nENDSEC;\nEND-ISO";
        let si = "#213=(MASS_UNIT()NAMED_UNIT(*)SI_UNIT(.KILO.,.GRAM.));\n#214=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));\n";
        let inch = "#213=(CONVERSION_BASED_UNIT('POUND',#215)MASS_UNIT()NAMED_UNIT(#99));\n#215=MASS_MEASURE_WITH_UNIT(MASS_MEASURE(453.59237),#216);\n#216=(MASS_UNIT()NAMED_UNIT(*)SI_UNIT($,.GRAM.));\n#214=(CONVERSION_BASED_UNIT('INCH',#217)LENGTH_UNIT()NAMED_UNIT(#99));\n#217=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#218);\n#218=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n";
        // as Inventor writes it, with the wrong sign
        let odd = "#213=(MASS_UNIT()NAMED_UNIT(*)SI_UNIT($,.GRAM.));\n#214=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.));\n";
        let l = solids(&TWO.replace("ENDSEC;\nEND-ISO", &more.replace(",-3.)", ",3.)").replace('@', &format!("#208=MEASURE_REPRESENTATION_ITEM('density measure',POSITIVE_RATIO_MEASURE(7.84),#210);\n{odd}"))));
        assert!((l[0].stuff.as_ref().unwrap().density.unwrap() - 7.84).abs() < 1e-9);
        for (units, n) in [(si, "#208=MEASURE_REPRESENTATION_ITEM('density measure',POSITIVE_RATIO_MEASURE(7850.),#210);\n"), (inch, "#208=(MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT(NUMERIC_MEASURE(0.283600),#210)REPRESENTATION_ITEM('density'));\n")] {
            let l = solids(&TWO.replace("ENDSEC;\nEND-ISO", &more.replace('@', &format!("{n}{units}"))));
            let s = l[0].stuff.as_ref().unwrap();
            assert!(s.name == "SAE 1020" && (s.density.unwrap() - 7.85).abs() < 1e-3, "{s:?}");
            assert_eq!(l[1].stuff, None);
        }
    }

    #[test]
    fn nonsense_is_no_name() { for t in ["", "DATA;", "DATA;#1=PRODUCT(", "DATA;#1=(A(#2)B(;#3=SHAPE_REPRESENTATION('',(#3),#3);ENDSEC;"] { assert!(solids(t).is_empty(), "{t}"); } }
}
