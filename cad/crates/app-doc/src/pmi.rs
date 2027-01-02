//! Sizes and tolerances in a STEP file, tied to the faces they are about: what AP242 calls semantic PMI. A machine or a measuring program reads
//! them without a drawing. Lines and letters that a program only drew beside the part are counted, not read.
use crate::stepfile::{Entity, args, entities_of, id, last, list, measured, quoted, read as solids, refs, unit, words, KNOWN};
pub use app_paper::{Is, Told};
use app_paper::{Form, Tolerance};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Which solid of the file and which of its faces, in the order of [`crate::stepfile`].
pub type Face = (usize, usize);

/// What a file says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub told: Vec<Told>,
    /// How many faces each solid of the file has.
    pub counts: Vec<usize>,
    /// So many are there, but not of a face or of a kind that is not known here.
    pub left: usize,
    /// So many notes are only drawn, as lines beside the part.
    pub drawn: usize,
}

const FORMS: [(&str, Form); 15] = [
    ("STRAIGHTNESS_TOLERANCE", Form::Straight), ("FLATNESS_TOLERANCE", Form::Flat), ("ROUNDNESS_TOLERANCE", Form::Round), ("CYLINDRICITY_TOLERANCE", Form::Cylinder), ("LINE_PROFILE_TOLERANCE", Form::Line),
    ("SURFACE_PROFILE_TOLERANCE", Form::Surface), ("ANGULARITY_TOLERANCE", Form::Angle), ("PERPENDICULARITY_TOLERANCE", Form::Square), ("PARALLELISM_TOLERANCE", Form::Parallel), ("POSITION_TOLERANCE", Form::Position),
    ("COAXIALITY_TOLERANCE", Form::Coaxial), ("CONCENTRICITY_TOLERANCE", Form::Coaxial), ("SYMMETRY_TOLERANCE", Form::Symmetric), ("CIRCULAR_RUNOUT_TOLERANCE", Form::Runout), ("TOTAL_RUNOUT_TOLERANCE", Form::FullRunout)];

fn wanted(k: &str) -> bool {
    KNOWN.contains(&k) || k.contains("SHAPE_ASPECT") || k.contains("TOLERANCE") || k.contains("DATUM") || k.contains("DIMENSION") || k.contains("PLANE_ANGLE") || k.starts_with("ANGULAR_")
        || matches!(k, "GEOMETRIC_ITEM_SPECIFIC_USAGE" | "ITEM_IDENTIFIED_REPRESENTATION_USAGE" | "CENTRE_OF_SYMMETRY" | "LIMITS_AND_FITS" | "REPRESENTATION_ITEM" | "TYPE_QUALIFIER" | "DRAUGHTING_CALLOUT" | "GLOBAL_UNIT_ASSIGNED_CONTEXT" | "APPLICATION_CONTEXT" | "APPLICATION_PROTOCOL_DEFINITION")
}
/// Whether it is worth looking.
pub fn has_some(text: &str) -> bool { ["DIMENSIONAL_SIZE", "DIMENSIONAL_LOCATION", "ANGULAR_LOCATION", "_TOLERANCE", "DATUM_FEATURE", "DRAUGHTING_CALLOUT"].iter().any(|k| text.contains(k)) }

struct File<'a> { all: BTreeMap<u64, Entity<'a>>, /** The faces that belong to a piece of the shape itself. */ on: HashMap<u64, Vec<u64>>, /** The pieces that it is made of. */ of: HashMap<u64, Vec<u64>>, /** The other way round. */ up: HashMap<u64, Vec<u64>>, faces: HashMap<u64, Face> }
impl<'a> File<'a> {
    fn get(&self, i: u64, k: &str) -> Option<Vec<&'a str>> { self.all.get(&i)?.iter().find(|q| q.0 == k).map(|q| args(q.1)) }
    fn is(&self, i: u64, k: &str) -> bool { self.all.get(&i).is_some_and(|e| e.iter().any(|q| q.0 == k)) }
    /// A number with its unit, in mm or degrees.
    fn number(&self, i: u64) -> Option<f64> {
        let (n, u) = measured(&self.all, i)?;
        if !self.is(u, "PLANE_ANGLE_UNIT") { return unit(&self.all, u, 0).map(|k| n * k.0); }
        if self.is(u, "SI_UNIT") { return Some(n.to_degrees()); }
        // a degree is so many radians
        let (k, _) = measured(&self.all, id(self.get(u, "CONVERSION_BASED_UNIT")?.get(1)?)?)?;
        Some((n * k).to_degrees())
    }
    /// The faces of a piece of the shape, and of all it is made of.
    fn of(&self, i: u64) -> Vec<Face> {
        let (mut row, mut seen, mut out) = (vec![i], BTreeSet::new(), vec![]);
        while let Some(i) = row.pop() {
            if seen.len() > 10_000 || !seen.insert(i) { continue; }
            for f in self.on.get(&i).into_iter().flatten().filter_map(|f| self.faces.get(f)) { if !out.contains(f) { out.push(*f); } }
            row.extend(self.of.get(&i).into_iter().flatten().rev().filter(|c| !self.is(**c, "DATUM")));
            // a size can stand where a piece of the shape is meant
            if let Some(s) = self.sized(i) { row.push(s); }
        }
        out
    }
    /// What a size is of.
    fn sized(&self, i: u64) -> Option<u64> {
        if let Some(a) = self.get(i, "DIMENSIONAL_SIZE_WITH_DATUM_FEATURE") { return a.get(4).and_then(|s| id(s)).filter(|s| *s != i); }
        ["DIMENSIONAL_SIZE", "ANGULAR_SIZE", "DIMENSIONAL_SIZE_WITH_PATH"].iter().find_map(|k| id(self.get(i, k)?.first()?))
    }
    fn letters(&self, r: u64, deep: u32, out: &mut Vec<char>) {
        if deep > 6 { return; }
        if let Some(a) = self.get(r, "DATUM") { out.extend(a.last().and_then(|s| words(s).chars().find(|c| c.is_alphabetic()))); return; }
        let Some(e) = self.all.get(&r) else { return };
        for (k, a) in e {
            let a = args(a);
            let at = match *k { "DATUM_SYSTEM" | "DATUM_REFERENCE_COMPARTMENT" | "DATUM_REFERENCE_ELEMENT" => 4, "GENERAL_DATUM_REFERENCE" => 0, "DATUM_REFERENCE" | "REFERENCED_MODIFIED_DATUM" => 1, _ => continue };
            for i in a.get(at).map_or(vec![], |s| refs(s)) { self.letters(i, deep + 1, out); }
        }
    }
}

/// All that a file says.
pub fn read(text: &str) -> Found {
    if !has_some(text) { return Found::default(); }
    let all = entities_of(text, &wanted);
    let mut faces = HashMap::new();
    let bodies = solids(&all);
    let counts = bodies.iter().map(|b| b.faces.len()).collect();
    for (s, f) in bodies.iter().enumerate() { for (k, i) in f.faces.iter().enumerate() { faces.entry(*i).or_insert((s, k)); } }
    let mut f = File { all, on: HashMap::new(), of: HashMap::new(), up: HashMap::new(), faces };
    let (mut on, mut of, mut up): (HashMap<u64, Vec<u64>>, HashMap<u64, Vec<u64>>, HashMap<u64, Vec<u64>>) = Default::default();
    for e in f.all.values() {
        for (k, a) in e {
            let a = args(a);
            match *k {
                "GEOMETRIC_ITEM_SPECIFIC_USAGE" | "ITEM_IDENTIFIED_REPRESENTATION_USAGE" => if let (Some(d), Some(l)) = (a.get(2).and_then(|s| id(s)), a.get(4)) { on.entry(d).or_default().extend(refs(l)); },
                "SHAPE_ASPECT_RELATIONSHIP" | "SHAPE_ASPECT_DERIVING_RELATIONSHIP" | "SHAPE_ASPECT_ASSOCIATIVITY" | "FEATURE_FOR_DATUM_TARGET_RELATIONSHIP" => if let (Some(x), Some(y)) = (a.get(2).and_then(|s| id(s)), a.get(3).and_then(|s| id(s))) { of.entry(x).or_default().push(y); up.entry(y).or_default().push(x); },
                _ => {}
            }
        }
    }
    (f.on, f.of, f.up) = (on, of, up);

    // the numbers of the sizes
    #[derive(Default)]
    struct Said { value: Option<f64>, high: Option<f64>, low: Option<f64>, exact: bool, info: bool, limits: Option<Tolerance> }
    let mut said: HashMap<u64, Said> = HashMap::new();
    let mut round: BTreeSet<u64> = BTreeSet::new();
    for i in f.all.keys() {
        if let Some(a) = f.get(*i, "DIMENSIONAL_CHARACTERISTIC_REPRESENTATION") && let (Some(d), Some(r)) = (a.first().and_then(|s| id(s)), a.get(1).and_then(|s| id(s))) {
            let s = said.entry(d).or_default();
            for q in f.get(r, "SHAPE_DIMENSION_REPRESENTATION").and_then(|a| Some(refs(a.get(1)?))).unwrap_or_default() {
                if let Some(a) = f.get(q, "DESCRIPTIVE_REPRESENTATION_ITEM") {
                    let w = a.iter().map(|s| words(s).to_lowercase()).collect::<Vec<_>>().join(" ");
                    s.exact |= w.contains("theoretical") || w.contains("basic");
                    s.info |= w.contains("auxiliary") || w.contains("reference");
                    continue;
                }
                let Some(v) = f.number(q) else { continue };
                let name = f.get(q, "REPRESENTATION_ITEM").or_else(|| f.get(q, "MEASURE_REPRESENTATION_ITEM")).and_then(|a| a.first().map(|s| words(s).to_lowercase())).unwrap_or_default();
                if name.contains("upper") { s.high = Some(v); } else if name.contains("lower") { s.low = Some(v); } else { s.value = s.value.or(Some(v)); }
            }
        }
        if let Some(a) = f.get(*i, "PLUS_MINUS_TOLERANCE") && let (Some(r), Some(d)) = (a.first().and_then(|s| id(s)), a.get(1).and_then(|s| id(s))) {
            said.entry(d).or_default().limits = if let Some(v) = f.get(r, "TOLERANCE_VALUE") {
                let n = |k: usize| v.get(k).and_then(|s| id(s)).and_then(|i| f.number(i));
                n(0).zip(n(1)).map(|(lo, up)| if (lo + up).abs() < 1e-9 && up > 0.0 { Tolerance::Both(neat(up)) } else { Tolerance::Limits { up: neat(up), lo: neat(lo) } })
            } else { f.get(r, "LIMITS_AND_FITS").map(|v| Tolerance::Fit { code: format!("{}{}", words(v.first().unwrap_or(&"")), words(v.get(2).unwrap_or(&"")).trim_start_matches("IT")), limits: false }) };
        }
        if let Some(a) = f.get(*i, "TOLERANCE_ZONE") && let Some(l) = a.get(4) && a.get(5).and_then(|s| id(s)).and_then(|z| f.get(z, "TOLERANCE_ZONE_FORM")).is_some_and(|z| { let z = words(z.first().unwrap_or(&"")).to_lowercase(); z.contains("cylindrical") || z.contains("spherical") }) { round.extend(refs(l)); }
    }

    let mut out = Found { counts, ..Found::default() };
    let mut datums: BTreeMap<char, Vec<Face>> = BTreeMap::new();
    for i in f.all.keys() {
        // a datum with the face it lies on
        if let Some(a) = f.get(*i, "DATUM") && let Some(c) = a.last().and_then(|s| words(s).chars().find(|c| c.is_alphabetic())) {
            let l = datums.entry(c).or_default();
            for u in f.up.get(i).into_iter().flatten() { for q in f.of(*u) { if !l.contains(&q) { l.push(q); } } }
            continue;
        }
        // a frame
        if let Some((k, form)) = FORMS.iter().find(|k| f.is(*i, k.0)) {
            let Some(a) = f.get(*i, "GEOMETRIC_TOLERANCE").or_else(|| f.get(*i, k)) else { out.left += 1; continue };
            let mut to = vec![];
            for r in f.get(*i, "GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE").and_then(|a| a.first().map(|s| refs(s))).or_else(|| a.get(4).map(|s| refs(s))).unwrap_or_default() { f.letters(r, 0, &mut to); }
            let most = f.all[i].iter().any(|k| k.0 == "MODIFIED_GEOMETRIC_TOLERANCE" && k.1.contains("MAXIMUM_MATERIAL")) || f.get(*i, "GEOMETRIC_TOLERANCE_WITH_MODIFIERS").is_some_and(|a| a.iter().any(|s| s.contains("MAXIMUM_MATERIAL")));
            let on = a.get(3).and_then(|s| id(s)).map_or(vec![], |t| f.of(t));
            let value = a.get(2).and_then(|s| id(s)).and_then(|v| f.number(v)).map(neat);
            if on.is_empty() || value.is_none() { out.left += 1; continue; }
            out.told.push(Told { is: Is::Frame { form: *form, round: round.contains(i), most, to }, value, tolerance: Tolerance::None, a: on, b: vec![] });
            continue;
        }
        // a size
        let far = ["DIMENSIONAL_LOCATION", "DIRECTED_DIMENSIONAL_LOCATION", "DIMENSIONAL_LOCATION_WITH_PATH", "ANGULAR_LOCATION"].iter().find_map(|k| f.get(*i, k).filter(|a| a.len() > 3));
        let (is, a, b) = if let Some(l) = far {
            let get = |k: usize| l.get(k).and_then(|s| id(s)).map_or(vec![], |s| f.of(s));
            (if f.is(*i, "ANGULAR_LOCATION") { Is::Angle } else { Is::Distance }, get(2), get(3))
        } else if let Some(s) = f.sized(*i) {
            let name = f.get(*i, "DIMENSIONAL_SIZE_WITH_DATUM_FEATURE").and_then(|a| a.get(5).copied()).or_else(|| ["DIMENSIONAL_SIZE", "ANGULAR_SIZE", "DIMENSIONAL_SIZE_WITH_PATH"].iter().find_map(|k| f.get(*i, k)).and_then(|a| a.get(1).copied()));
            let name = words(name.unwrap_or("")).to_lowercase();
            let on = f.of(s);
            if f.is(*i, "ANGULAR_SIZE") { split(Is::Angle, on) } else if name.contains("diameter") { (Is::Diameter, on, vec![]) } else if name.contains("radius") { (Is::Radius, on, vec![]) } else { split(Is::Distance, on) }
        } else { continue };
        if a.is_empty() || b.is_empty() && is == Is::Distance { out.left += 1; continue; }
        let s = said.remove(i).unwrap_or_default();
        let tolerance = match (s.exact, s.info, s.limits, s.high, s.low) {
            (true, ..) => Tolerance::Exact,
            (_, true, ..) => Tolerance::Info,
            (_, _, Some(l), ..) => l,
            (_, _, _, Some(h), Some(l)) => match s.value { Some(v) => Tolerance::Range { up: neat(h - v), lo: neat(l - v) }, None => Tolerance::Range { up: neat((h - l) / 2.0), lo: neat((l - h) / 2.0) } },
            _ => Tolerance::None,
        };
        let value = s.value.or_else(|| s.high.zip(s.low).map(|(h, l)| f64::midpoint(h, l))).map(neat);
        out.told.push(Told { is, value, tolerance, a, b });
    }
    for (c, l) in datums.into_iter().rev() { if l.is_empty() { out.left += 1; } else { out.told.insert(0, Told { is: Is::Datum(c), value: None, tolerance: Tolerance::None, a: l, b: vec![] }); } }
    if out.told.is_empty() { out.drawn = f.all.values().filter(|e| e.iter().any(|k| k.0 == "DRAUGHTING_CALLOUT")).count(); }
    out
}
/// The size of one thing with two sides, such as a slot.
fn split(is: Is, mut on: Vec<Face>) -> (Is, Vec<Face>, Vec<Face>) { let b = if on.len() > 1 { on.split_off(on.len() / 2) } else { vec![] }; (is, on, b) }
/// Inches make long numbers: without the noise at their end.
fn neat(v: f64) -> f64 { let v = (v * 1e9).round() / 1e9; if v == 0.0 { 0.0 } else { v } }

const AP242: &str = "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 3 1 4 }";

/// The file with sizes and tolerances in it, as AP242, and how many it took. Those of a face that is not there are left out.
pub fn write(text: &str, l: &[Told]) -> (String, usize) {
    use std::fmt::Write;
    let nothing = || (text.to_string(), 0);
    let all = entities_of(text, &wanted);
    let found = solids(&all);
    let get = |i: u64, k: &str| all.get(&i)?.iter().find(|q| q.0 == k).map(|q| args(q.1));
    let Some(end) = text.rfind("ENDSEC;") else { return nothing() };
    let shapes: HashMap<u64, u64> = all.keys().filter_map(|i| Some((id(get(*i, "PRODUCT_DEFINITION_SHAPE")?.get(2)?)?, *i))).collect();
    let room = |r: u64| -> Option<u64> { all.get(&r)?.iter().find(|k| k.0.ends_with("SHAPE_REPRESENTATION")).and_then(|k| args(k.1).get(2).and_then(|s| id(s))) };
    // where a face is: its number, the shape and the part it is in, and the room its numbers are in
    let place = |q: &Face| -> Option<(u64, u64, u64, u64)> { let f = found.get(q.0)?; Some((*f.faces.get(q.1)?, f.within, *shapes.get(&f.part?)?, room(f.within)?)) };

    let mut last = last(text);
    let mut out = String::new();
    let mut add = |s: String| { last += 1; let _ = writeln!(out, "#{last}={s};"); last };
    let mm = add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let radian = add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let k = add(format!("PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE({:?}),#{radian})", 1f64.to_radians()));
    let e = add("DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.)".into());
    let degree = add(format!("(CONVERSION_BASED_UNIT('DEGREE',#{k})NAMED_UNIT(#{e})PLANE_ANGLE_UNIT())"));

    // a piece of the shape for each set of faces, made once
    let mut pieces: HashMap<Vec<Face>, u64> = HashMap::new();
    let mut piece = |l: &[Face], add: &mut dyn FnMut(String) -> u64| -> Option<(u64, u64, u64)> {
        let at: Vec<(u64, u64, u64, u64)> = l.iter().filter_map(&place).collect();
        let first = *at.first()?;
        // all of one part
        if at.len() != l.len() || at.iter().any(|a| a.2 != first.2) { return None; }
        if let Some(i) = pieces.get(l) { return Some((*i, first.2, first.3)); }
        let one = |a: &(u64, u64, u64, u64), add: &mut dyn FnMut(String) -> u64| { let s = add(format!("SHAPE_ASPECT('','',#{},.T.)", a.2)); add(format!("GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#{s},#{},#{})", a.1, a.0)); s };
        let i = if let [a] = &at[..] { one(a, add) } else {
            let l: Vec<u64> = at.iter().map(|a| one(a, add)).collect();
            let c = add(format!("COMPOSITE_GROUP_SHAPE_ASPECT('','',#{},.T.)", first.2));
            for s in l { add(format!("SHAPE_ASPECT_RELATIONSHIP('','',#{c},#{s})")); }
            c
        };
        pieces.insert(l.to_vec(), i);
        Some((i, first.2, first.3))
    };
    let real = |v: f64| format!("{:?}", neat(v));
    let length = |v: f64| format!("LENGTH_MEASURE({})", real(v));
    let mut done = 0;
    // the datums first, for the frames name them
    let mut datums: HashMap<char, u64> = HashMap::new();
    for t in l {
        let Is::Datum(c) = &t.is else { continue };
        let Some((s, part, _)) = piece(&t.a, &mut add) else { continue };
        if datums.contains_key(c) { continue; }
        let f = add(format!("DATUM_FEATURE('{c}','',#{part},.T.)"));
        for q in &t.a { if let Some(p) = place(q) { add(format!("GEOMETRIC_ITEM_SPECIFIC_USAGE('','',#{f},#{},#{})", p.1, p.0)); } }
        let _ = s;
        let d = add(format!("DATUM('','',#{part},.F.,'{c}')"));
        add(format!("SHAPE_ASPECT_RELATIONSHIP('','',#{f},#{d})"));
        datums.insert(*c, d);
        done += 1;
    }
    for t in l {
        match &t.is {
            Is::Datum(_) => {}
            Is::Frame { form, round, most, to } => {
                let (Some((s, part, _)), Some(v)) = (piece(&t.a, &mut add), t.value) else { continue };
                let on: Vec<u64> = to.iter().filter_map(|c| datums.get(c).copied()).collect();
                // without its datums it would say something else
                if on.len() != to.len() || form.needs_datum() && on.is_empty() && *form != Form::Position { continue; }
                let m = add(format!("LENGTH_MEASURE_WITH_UNIT({},#{mm})", length(v)));
                let name = FORMS.iter().find(|k| k.1 == *form).map_or("", |k| k.0);
                let system = (!on.is_empty()).then(|| {
                    let l: Vec<String> = on.iter().map(|d| format!("#{}", add(format!("DATUM_REFERENCE_COMPARTMENT('','',#{part},.F.,#{d},$)")))).collect();
                    add(format!("DATUM_SYSTEM('','',#{part},.F.,({}))", l.join(",")))
                });
                // (kinds that stand together come in the order of the alphabet)
                let mut kinds = vec![format!("GEOMETRIC_TOLERANCE('','',#{m},#{s})")];
                if let Some(d) = system { kinds.push(format!("GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE((#{d}))")); }
                if *most { kinds.push("GEOMETRIC_TOLERANCE_WITH_MODIFIERS((.MAXIMUM_MATERIAL_REQUIREMENT.))".into()); }
                let i = add(if kinds.len() == 1 { format!("{name}('','',#{m},#{s})") } else { kinds.push(format!("{name}()")); kinds.sort(); format!("({})", kinds.concat()) });
                if *round { let z = add("TOLERANCE_ZONE_FORM('cylindrical or circular')".into()); add(format!("TOLERANCE_ZONE('','',#{part},.F.,(#{i}),#{z})")); }
                done += 1;
            }
            is => {
                let Some((s, _, room)) = piece(&t.a, &mut add) else { continue };
                let angle = *is == Is::Angle;
                let d = match is {
                    Is::Diameter => add(format!("DIMENSIONAL_SIZE(#{s},'diameter')")),
                    Is::Radius => add(format!("DIMENSIONAL_SIZE(#{s},'radius')")),
                    _ if t.b.is_empty() && angle => add(format!("ANGULAR_SIZE(#{s},'',.EQUAL.)")),
                    _ => { let Some((b, ..)) = piece(&t.b, &mut add) else { continue }; add(if angle { format!("ANGULAR_LOCATION('angle','',#{s},#{b},.EQUAL.)") } else { format!("DIMENSIONAL_LOCATION('linear distance','',#{s},#{b})") }) }
                };
                let kind = if angle { ("PLANE_ANGLE_MEASURE", degree) } else { ("LENGTH_MEASURE", mm) };
                let number = |v: f64, name: &str| format!("({}MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT({}({}),#{}){}REPRESENTATION_ITEM('{}'))", if angle { "" } else { "LENGTH_MEASURE_WITH_UNIT()" }, kind.0, real(v), kind.1, if angle { "PLANE_ANGLE_MEASURE_WITH_UNIT()" } else { "" }, quoted(name));
                let mut items = vec![];
                if let Some(v) = t.value { items.push(add(number(v, "nominal value"))); }
                if let (Tolerance::Range { up, lo }, Some(v)) = (&t.tolerance, t.value) { items.push(add(number(v + up, "upper limit"))); items.push(add(number(v + lo, "lower limit"))); }
                match t.tolerance { Tolerance::Exact => items.push(add("DESCRIPTIVE_REPRESENTATION_ITEM('dimensional note','theoretical')".into())), Tolerance::Info => items.push(add("DESCRIPTIVE_REPRESENTATION_ITEM('dimensional note','auxiliary')".into())), _ => {} }
                if !items.is_empty() {
                    let r = add(format!("SHAPE_DIMENSION_REPRESENTATION('',({}),#{room})", items.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")));
                    add(format!("DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#{d},#{r})"));
                }
                let limits = match &t.tolerance { Tolerance::Both(v) => Some((v.abs(), -v.abs())), Tolerance::Limits { up, lo } => Some((up.max(*lo), up.min(*lo))), _ => None };
                if let Some((up, lo)) = limits {
                    let m = |v: f64| format!("{}_WITH_UNIT({}({}),#{})", kind.0, kind.0, real(v), kind.1);
                    let (lo, up) = (add(m(lo)), add(m(up)));
                    let v = add(format!("TOLERANCE_VALUE(#{lo},#{up})"));
                    add(format!("PLUS_MINUS_TOLERANCE(#{v},#{d})"));
                }
                if let Tolerance::Fit { code, .. } = &t.tolerance {
                    let cut = code.find(|c: char| c.is_ascii_digit()).unwrap_or(code.len());
                    let (letter, grade) = code.split_at(cut);
                    let v = add(format!("LIMITS_AND_FITS('{}','{}','{}','')", quoted(letter), if letter.starts_with(char::is_uppercase) { "hole" } else { "shaft" }, quoted(grade)));
                    add(format!("PLUS_MINUS_TOLERANCE(#{v},#{d})"));
                }
                done += 1;
            }
        }
    }
    if done == 0 { return nothing(); }
    let whole = format!("{}{out}{}", &text[..end], &text[end..]);
    (renamed(whole), done)
}
/// Says in the head of the file that it is AP242: older kinds have no sizes.
fn renamed(t: String) -> String {
    let swap = |t: &str, from: &str, f: &dyn Fn(&str) -> String| -> Option<String> {
        let a = t.find(from)?;
        let b = a + t[a..].find(';')?;
        Some(format!("{}{}{}", &t[..a], f(&t[a..b]), &t[b..]))
    };
    let mut t = t;
    if let Some(n) = swap(&t, "FILE_SCHEMA", &|_| format!("FILE_SCHEMA(('{AP242}'))")) { t = n; }
    if let Some(n) = swap(&t, "APPLICATION_PROTOCOL_DEFINITION", &|s| format!("APPLICATION_PROTOCOL_DEFINITION('international standard','ap242_managed_model_based_3d_engineering',2014,{})", list(&s[s.find('(').unwrap_or(0)..]).last().copied().unwrap_or("$").trim())) { t = n; }
    if let Some(n) = swap(&t, "APPLICATION_CONTEXT(", &|_| "APPLICATION_CONTEXT('managed model based 3d engineering')".into()) { t = n; }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two boxes in a file as the kernel writes them, only with what is looked at.
    fn file() -> String {
        let mut s = String::from("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n#1=APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#2);\n#2=APPLICATION_CONTEXT('core data');\n");
        for k in 0..2 {
            let b = 100 * (k + 1);
            s += &format!("#{}=SHAPE_DEFINITION_REPRESENTATION(#{},#{});\n#{}=PRODUCT_DEFINITION_SHAPE('','',#{});\n#{}=PRODUCT_DEFINITION('design','',#{},#2);\n#{}=PRODUCT_DEFINITION_FORMATION('','',#{});\n#{}=PRODUCT('P{k}','P{k}','',());\n", b, b + 1, b + 10, b + 1, b + 2, b + 2, b + 3, b + 3, b + 4, b + 4);
            s += &format!("#{}=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{}),#90);\n#{}=MANIFOLD_SOLID_BREP('',#{});\n#{}=CLOSED_SHELL('',({}));\n", b + 10, b + 11, b + 11, b + 12, b + 12, (20..26).map(|i| format!("#{}", b + i)).collect::<Vec<_>>().join(","));
        }
        s + "ENDSEC;\nEND-ISO-10303-21;\n"
    }
    fn told(is: Is, value: f64, tolerance: Tolerance, a: &[Face], b: &[Face]) -> Told { Told { is, value: (value != 0.0).then_some(value), tolerance, a: a.to_vec(), b: b.to_vec() } }
    fn all() -> Vec<Told> {
        vec![
            told(Is::Datum('A'), 0.0, Tolerance::None, &[(0, 0)], &[]),
            told(Is::Datum('B'), 0.0, Tolerance::None, &[(0, 1), (0, 2)], &[]),
            told(Is::Diameter, 12.0, Tolerance::Fit { code: "H7".into(), limits: false }, &[(0, 3)], &[]),
            told(Is::Radius, 2.5, Tolerance::Both(0.1), &[(1, 3)], &[]),
            told(Is::Distance, 40.0, Tolerance::Limits { up: 0.2, lo: -0.05 }, &[(0, 0)], &[(0, 5)]),
            told(Is::Distance, 41.0, Tolerance::Range { up: 0.2, lo: -0.1 }, &[(0, 1)], &[(0, 4)]),
            told(Is::Distance, 7.0, Tolerance::Exact, &[(1, 0)], &[(1, 5)]),
            told(Is::Angle, 30.0, Tolerance::Both(0.5), &[(0, 0)], &[(0, 1)]),
            told(Is::Angle, 60.0, Tolerance::Info, &[(1, 4)], &[]),
            told(Is::Frame { form: Form::Flat, round: false, most: false, to: vec![] }, 0.05, Tolerance::None, &[(0, 0)], &[]),
            told(Is::Frame { form: Form::Position, round: true, most: true, to: vec!['A', 'B'] }, 0.1, Tolerance::None, &[(0, 3)], &[]),
        ]
    }
    #[test]
    fn what_is_written_is_read_again() {
        let (t, n) = write(&file(), &all());
        assert_eq!(n, all().len());
        let r = read(&t);
        assert_eq!((r.left, r.told.len()), (0, n), "{r:#?}");
        for q in all() { assert!(r.told.contains(&q), "{q:?} is not in {:#?}", r.told); }
        assert!(t.contains("FILE_SCHEMA(('AP242_MANAGED") && t.contains("2014,#2)") && t.contains("#2=APPLICATION_CONTEXT('managed model based 3d engineering');"), "{t}");
    }
    #[test]
    fn what_is_not_there_is_left_out() {
        let l = [told(Is::Diameter, 1.0, Tolerance::None, &[(0, 9)], &[]), told(Is::Distance, 1.0, Tolerance::None, &[(0, 1)], &[(1, 1)]), told(Is::Frame { form: Form::Parallel, round: false, most: false, to: vec!['C'] }, 0.1, Tolerance::None, &[(0, 0)], &[])];
        let (t, n) = write(&file(), &l[..1]);
        assert_eq!((n, t == file()), (0, true));
        assert_eq!(write(&file(), &l[2..]).1, 0);
        // two parts, each with its own shape: a size between them is fine
        assert_eq!(write(&file(), &l[1..2]).1, 1);
        assert_eq!(read(&file()), Found::default());
    }
    #[test]
    fn inches_and_radians() {
        let (t, _) = write(&file(), &[told(Is::Diameter, 12.7, Tolerance::None, &[(0, 3)], &[]), told(Is::Angle, 90.0, Tolerance::None, &[(0, 0)], &[(0, 1)])]);
        let t = t.replace("LENGTH_MEASURE(12.7),#", "LENGTH_MEASURE(0.5),#7");
        let u = t.split("LENGTH_MEASURE(0.5),#").nth(1).unwrap().split(')').next().unwrap().to_string();
        let t = t.replace("ENDSEC;\nEND-ISO", &format!("#{u}=(CONVERSION_BASED_UNIT('INCH',#990001)LENGTH_UNIT()NAMED_UNIT(#1));\n#990001=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#990002);\n#990002=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\nENDSEC;\nEND-ISO"));
        let r = read(&t);
        assert_eq!(r.told.iter().map(|t| t.value).collect::<Vec<_>>(), [Some(12.7), Some(90.0)]);
    }
}
