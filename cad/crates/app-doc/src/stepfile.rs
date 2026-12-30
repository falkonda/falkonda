//! What a STEP file says about its solids besides their shape: how the parts are called and which colour they have. The kernel reads
//! the shapes; this walks through the same tree in the same order, so the first name belongs to the first solid. It also writes colours
//! into a file, for the kernel writes none.
use std::collections::{BTreeMap, HashMap, HashSet};

/// The name and the colour of one solid, as far as the file gives them. `faces` are those that look different, by their place among all
/// `count` of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said { pub name: String, pub color: Option<[u8; 3]>, pub faces: Vec<(usize, [u8; 3])>, pub count: usize }

/// Only these matter here. The thousands of points and curves are passed over.
const KNOWN: [&str; 27] = ["CLOSED_SHELL", "OPEN_SHELL", "ORIENTED_CLOSED_SHELL","PRODUCT", "PRODUCT_DEFINITION", "PRODUCT_DEFINITION_FORMATION", "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE", "PRODUCT_DEFINITION_SHAPE", "SHAPE_DEFINITION_REPRESENTATION",
    "ADVANCED_BREP_SHAPE_REPRESENTATION", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "FACETED_BREP_SHAPE_REPRESENTATION", "TESSELLATED_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION", "MAPPED_ITEM", "REPRESENTATION_MAP",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE", "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION", "REPRESENTATION_RELATIONSHIP", "SHAPE_REPRESENTATION_RELATIONSHIP", "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION",
    "MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "TESSELLATED_SOLID", "SHELL_BASED_SURFACE_MODEL", "STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"];
/// On the way from a solid to its colour.
const PAINT: [&str; 9] = ["PRESENTATION_STYLE_ASSIGNMENT", "SURFACE_STYLE_USAGE", "SURFACE_SIDE_STYLE", "SURFACE_STYLE_FILL_AREA", "FILL_AREA_STYLE", "FILL_AREA_STYLE_COLOUR", "COLOUR_RGB", "SURFACE_STYLE_RENDERING", "SURFACE_STYLE_RENDERING_WITH_PROPERTIES"];

/// One line of the file: every kind it is, with what stands between its brackets.
type Entity<'a> = Vec<(&'a str, &'a str)>;

/// Splits at commas that are in no brackets and in no text.
fn args(s: &str) -> Vec<&str> {
    let (mut out, mut deep, mut quoted, mut from) = (vec![], 0i32, false, 0);
    for (i, c) in s.bytes().enumerate() {
        match c { b'\'' => quoted = !quoted, _ if quoted => {} b'(' => deep += 1, b')' => deep -= 1, b',' if deep == 0 => { out.push(s[from..i].trim()); from = i + 1; } _ => {} }
    }
    out.push(s[from..].trim());
    out
}
fn id(s: &str) -> Option<u64> { s.trim().strip_prefix('#')?.trim().parse().ok() }
fn list(s: &str) -> Vec<&str> { s.trim().strip_prefix('(').and_then(|s| s.strip_suffix(')')).map_or(vec![], args) }
/// Every `#12` in it that is not part of a text.
fn refs(s: &str) -> Vec<u64> {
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
fn words(s: &str) -> String {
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

fn entities(t: &str) -> BTreeMap<u64, Entity<'_>> {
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
        if kinds.iter().any(|k| KNOWN.contains(&k.0) || PAINT.contains(&k.0)) { out.insert(no, kinds); }
    }
    out
}

/// The solids of the file one after the other. Nothing at all if the file is not understood.
pub fn solids(text: &str) -> Vec<Said> { read(&entities(text)).into_iter().map(|f| f.said).collect() }

/// A solid in the file: what is said of it, its number, that of the shape it is in, and those of its faces.
struct Found { said: Said, id: u64, within: u64, faces: Vec<u64> }
fn read(all: &BTreeMap<u64, Entity<'_>>) -> Vec<Found> {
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
        let f = nth(&part(d, "PRODUCT_DEFINITION")?, 2)?;
        let p = part(f, "PRODUCT_DEFINITION_FORMATION").or_else(|| part(f, "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE"))?;
        let q = part(nth(&p, 2)?, "PRODUCT")?;
        [q.get(1), q.first()].into_iter().flatten().map(|s| words(s)).find(|s| !s.is_empty())
    };

    // what is in what, in the order in which the kernel looks at it
    let mut items: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut inner: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut child: HashSet<u64> = HashSet::new();
    let mut put = |to: u64, c: u64, inner: &mut HashMap<u64, Vec<u64>>| { inner.entry(to).or_default().push(c); child.insert(c); };
    for i in all.keys() {
        let Some(a) = ["ADVANCED_BREP_SHAPE_REPRESENTATION", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "FACETED_BREP_SHAPE_REPRESENTATION", "TESSELLATED_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION"].into_iter().find_map(|k| part(*i, k)) else { continue };
        let l: Vec<u64> = a.get(1).map_or(vec![], |s| list(s)).into_iter().filter_map(id).collect();
        for m in &l { if let Some(m) = part(*m, "MAPPED_ITEM") && let Some(r) = nth(&m, 1).and_then(|m| part(m, "REPRESENTATION_MAP")).and_then(|r| nth(&r, 1)) { put(*i, r, &mut inner); } }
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
        if let Some((p, c)) = two(r, turn) { used.insert(r); put(p, c, &mut inner); }
    }
    for i in all.keys().filter(|i| !used.contains(i)) { if let Some((p, c)) = two(*i, None) { put(p, c, &mut inner); } }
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
        put(p, c, &mut inner);
    }

    let mut color: HashMap<u64, [u8; 3]> = HashMap::new();
    for e in all.values() {
        let Some(a) = e.iter().find(|k| k.0 == "STYLED_ITEM").or_else(|| e.iter().find(|k| k.0 == "OVER_RIDING_STYLED_ITEM")).map(|k| args(k.1)) else { continue };
        let (Some(styles), Some(on)) = (a.get(1), nth(&a, 2)) else { continue };
        let (mut row, mut seen) = (refs(styles), HashSet::new());
        while let Some(i) = row.pop() {
            if !seen.insert(i) || seen.len() > 200 { continue; }
            if let Some(c) = part(i, "COLOUR_RGB") { let v: Vec<f64> = c.iter().skip(1).filter_map(|v| v.parse().ok()).collect(); if let [r, g, b] = v[..] { color.insert(on, [r, g, b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)); } break; }
            if let Some(e) = all.get(&i) { for k in e.iter().filter(|k| PAINT.contains(&k.0)) { row.extend(refs(k.1)); } }
        }
    }

    struct Walk<'a> { items: &'a BTreeMap<u64, Vec<u64>>, inner: &'a HashMap<u64, Vec<u64>>, on: HashSet<u64>, out: Vec<(u64, u64)>, is: &'a dyn Fn(u64) -> bool }
    impl Walk<'_> {
        fn go(&mut self, r: u64) {
            if self.out.len() > 200_000 || !self.on.insert(r) { return; }
            for i in self.items.get(&r).into_iter().flatten() { if (self.is)(*i) { self.out.push((r, *i)); } }
            for c in self.inner.get(&r).into_iter().flatten() { self.go(*c); }
            self.on.remove(&r);
        }
    }
    let mut roots: Vec<u64> = items.keys().copied().filter(|i| !child.contains(i)).collect();
    if roots.is_empty() { roots = items.keys().copied().collect(); }
    let mut w = Walk { items: &items, inner: &inner, on: HashSet::new(), out: vec![], is: &is_solid };
    for r in roots { w.go(r); }
    let found = w.out;
    let mut many: HashMap<u64, usize> = HashMap::new();
    for (r, i) in &found { if items[r].iter().filter(|q| is_solid(**q)).count() > 1 { *many.entry(*i).or_default() += 1; } }
    let shell = |i: u64| part(i, "CLOSED_SHELL").or_else(|| part(i, "OPEN_SHELL")).and_then(|a| Some(refs(a.get(1)?))).unwrap_or_default();
    // the outer skin first, then those of the hollows
    let faces_of = |i: u64| -> Vec<u64> {
        let Some(a) = part(i, "MANIFOLD_SOLID_BREP").filter(|a| a.len() > 1).or_else(|| part(i, "BREP_WITH_VOIDS")) else { return vec![] };
        a.iter().skip(1).flat_map(|s| refs(s)).flat_map(|s| part(s, "ORIENTED_CLOSED_SHELL").map_or_else(|| shell(s), |o| o.get(2).and_then(|s| id(s)).map_or(vec![], shell))).collect()
    };
    found.into_iter().map(|(r, i)| {
        let faces = faces_of(i);
        let own_of: Vec<Option<[u8; 3]>> = faces.iter().map(|f| color.get(f).copied()).collect();
        // some programs colour every face and not the solid: then the colour that most faces have is that of the solid
        let mut times: BTreeMap<[u8; 3], usize> = BTreeMap::new();
        if own_of.iter().all(Option::is_some) { for c in own_of.iter().flatten() { *times.entry(*c).or_default() += 1; } }
        let whole_color = times.into_iter().max_by_key(|t| t.1).map(|t| t.0).or_else(|| color.get(&i).copied());
        let spots = own_of.iter().enumerate().filter_map(|(k, c)| Some((k, (*c)?))).filter(|c| Some(c.1) != whole_color).collect();
        let whole = owner.get(&r).or_else(|| owner.get(same.get(&r)?)).and_then(|d| called(*d)).unwrap_or_default();
        // several solids in one part: each may have a name of its own
        let own = all[&i].iter().filter_map(|k| args(k.1).first().map(|s| words(s))).find(|s| !s.is_empty() && !matches!(s.to_ascii_lowercase().as_str(), "none" | "null" | "solid" | "brep")).unwrap_or_default();
        let said = Said { name: if whole.is_empty() || many.contains_key(&i) && !own.is_empty() { own } else { whole }, color: whole_color, faces: spots, count: faces.len() };
        Found { said, id: i, within: r, faces }
    }).collect()
}

/// The colours of a solid that goes out, in the order of the solids: its own, those of single faces, and how many faces it has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint { pub color: Option<[u8; 3]>, pub faces: Vec<(usize, [u8; 3])>, pub count: usize }

/// The file with colours in it. Where it is not clear which solid or face is meant, they stay without.
pub fn paint(text: &str, looks: &[Paint]) -> String {
    use std::fmt::Write;
    let all = entities(text);
    let found = read(&all);
    let end = text.rfind("ENDSEC;");
    let (Some(end), true, true) = (end, found.len() == looks.len(), looks.iter().any(|l| l.color.is_some() || !l.faces.is_empty())) else { return text.into() };
    // numbers go on behind the largest one
    let (b, mut last, mut i) = (text.as_bytes(), 0u64, 0);
    while i < b.len() { if b[i] == b'#' { let mut n = 0u64; while i + 1 < b.len() && b[i + 1].is_ascii_digit() { i += 1; n = n.saturating_mul(10).saturating_add(u64::from(b[i] - b'0')); } last = last.max(n.min(1 << 40)); } i += 1; }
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
        assert_eq!(solids(TWO), [Said { name: "Cover; big".into(), ..Said::default() }, Said { name: "Tür".into(), color: Some([255, 128, 0]), ..Said::default() }]);
    }

    /// What goes out comes back: the colour of a solid and those of its faces, also of one with a hollow.
    #[test]
    fn colours_go_out() {
        let t = TWO.replace("ENDSEC;\nEND-ISO", "#94=CLOSED_SHELL('',(#101,#102,#103));\n#95=CLOSED_SHELL('',(#104,#105));\nENDSEC;\nEND-ISO");
        let red = [200, 55, 45];
        let l = [Paint { color: Some(red), faces: vec![(1, [1, 2, 3])], count: 3 }, Paint { color: None, faces: vec![(0, red)], count: 2 }];
        let p = paint(&t, &l);
        let s = solids(&p);
        assert_eq!((s[0].color, &s[0].faces, s[0].count), (Some(red), &l[0].faces, 3));
        assert_eq!((s[1].color, &s[1].faces, s[1].count), (Some([255, 128, 0]), &l[1].faces, 2));
        assert_eq!(p.matches("COLOUR_RGB").count(), 3, "each colour once, and the one from before");
        assert!(p.ends_with("ENDSEC;\nEND-ISO-10303-21;\n") && p.starts_with(&t[..t.len() - 30]));
        // another number of faces or solids: better none than on a wrong one
        assert!(solids(&paint(&t, &[Paint { count: 4, ..l[0].clone() }, l[1].clone()]))[0].faces.is_empty());
        assert_eq!(paint(&t, &l[..1]), t);
        // every face has one and the solid has none: most of them count
        let q = paint(&t, &[Paint { color: None, faces: vec![(0, red), (1, red), (2, [9, 9, 9])], count: 3 }, Paint::default()]);
        assert_eq!((solids(&q)[0].color, &solids(&q)[0].faces), (Some(red), &vec![(2, [9, 9, 9])]));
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

    #[test]
    fn nonsense_is_no_name() { for t in ["", "DATA;", "DATA;#1=PRODUCT(", "DATA;#1=(A(#2)B(;#3=SHAPE_REPRESENTATION('',(#3),#3);ENDSEC;"] { assert!(solids(t).is_empty(), "{t}"); } }
}
