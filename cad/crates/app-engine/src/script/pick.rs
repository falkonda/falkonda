//! Says which edges or faces are meant in the words of the script language: the shortest that fit exactly these.
use super::num;
use crate::Solid;
use kern_math::Vec3;
use kern_script::kernel::{EdgeKind, FaceKind, KResult};
use kern_script::select::{Ids, Sel, Topo, What, Word, pick};

/// Some of the edges or faces.
#[derive(Clone, PartialEq, Eq)]
pub struct Set(Vec<u64>);
impl Set {
    fn new(n: usize) -> Self { Self(vec![0; n.div_ceil(64)]) }
    pub fn of(n: usize, l: impl IntoIterator<Item = usize>) -> Self { let mut s = Self::new(n); for i in l { s.0[i / 64] |= 1 << (i % 64); } s }
    fn has(&self, i: usize) -> bool { self.0[i / 64] >> (i % 64) & 1 == 1 }
    fn and(&self, o: &Self) -> Self { Self(self.0.iter().zip(&o.0).map(|(a, b)| a & b).collect()) }
    fn or(&self, o: &Self) -> Self { Self(self.0.iter().zip(&o.0).map(|(a, b)| a | b).collect()) }
    pub fn less(&self, o: &Self) -> Self { Self(self.0.iter().zip(&o.0).map(|(a, b)| a & !b).collect()) }
    fn count(&self) -> u32 { self.0.iter().map(|w| w.count_ones()).sum() }
    fn none(&self) -> bool { self.0.iter().all(|w| *w == 0) }
    fn list(&self) -> impl Iterator<Item = usize> + '_ { (0..self.0.len() * 64).filter(|i| self.has(*i)) }
}

/// Something that can be said: its words narrow each other.
#[derive(Clone)]
struct Term { words: Vec<String>, sel: Vec<Sel<Ids>>, fits: Set, family: u8, by: Vec<u32> }
impl Term {
    fn long(&self) -> usize { self.words.iter().map(|w| w.len() + 1).sum() }
    fn with(&self, o: &Self) -> Self {
        let by = self.by.iter().chain(&o.by).copied().collect();
        Self { words: self.words.iter().chain(&o.words).cloned().collect(), sel: self.sel.iter().chain(&o.sel).cloned().collect(), fits: self.fits.and(&o.fits), family: 9, by }
    }
}

/// A step that a script can speak of: by the variable with its shape, or by a name in quotes.
pub struct Called { pub step: u32, pub word: String, /** What its faces are marked with, also on copies, sorted. */ pub marks: Vec<u32> }
/// Words, and the steps they speak of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// As they stand in a call, with commas.
    pub text: String,
    /// As one expression.
    pub expr: String,
    pub of: Vec<u32>,
}

/// The edges or the faces of a few bodies, and everything that can be said about them.
pub struct Look { topo: Topo, what: What, n: usize, plain: Vec<Term>, more: Vec<Term>, named: Vec<Term> }

const SIDES: [(&str, usize, bool); 6] = [("top", 2, true), ("bottom", 2, false), ("left", 0, false), ("right", 0, true), ("front", 1, false), ("back", 1, true)];
const DIRS: [(&str, Vec3); 3] = [("X", Vec3::X), ("Y", Vec3::Y), ("Z", Vec3::Z)];

impl Look {
    /// `passing` are the marks of steps that only change faces of others.
    pub fn new(bodies: &[&Solid], what: What, called: &[Called], passing: &[u32]) -> KResult<Self> {
        let topo = topo(bodies)?;
        let n = if what == What::Faces { topo.faces.len() } else { topo.edges.len() };
        let mut l = Self { topo, what, n, plain: vec![], more: vec![], named: vec![] };
        let mut words: Vec<(String, Sel<Ids>, u8)> = SIDES.iter().map(|s| (s.0.to_string(), Sel::Side(s.1, s.2), 1)).collect();
        for (w, s) in [("convex", Word::Convex), ("concave", Word::Concave)] { words.push((w.into(), Sel::Word(s), 3)); }
        if what == What::Faces {
            for (w, d) in DIRS { words.push((format!("facing({w})"), Sel::Facing(d), 2)); words.push((format!("facing(-{w})"), Sel::Facing(-d), 2)); }
            for (w, s) in [("flat", Word::Flat), ("round", Word::Round), ("cone", Word::Cone), ("sphere", Word::Sphere), ("torus", Word::Torus)] { words.push((w.into(), Sel::Word(s), 5)); }
        } else {
            for (w, d) in DIRS { words.push((w.into(), Sel::Along(d), 2)); }
            for (w, s) in [("outer", Word::Outer), ("inner", Word::Inner)] { words.push((w.into(), Sel::Word(s), 4)); }
            for (w, s) in [("line", Word::Line), ("circle", Word::Circle), ("curve", Word::Curve)] { words.push((w.into(), Sel::Word(s), 5)); }
        }
        l.plain = words.into_iter().filter_map(|(w, s, f)| l.term(w, s, f)).collect();
        for c in called {
            let Some(t) = l.term(c.word.clone(), Sel::Feature(Ids { of: c.marks.clone().into(), passing: passing.into() }), 6) else { continue };
            let t = Term { by: vec![c.step], ..t };
            let sides = l.sided(&t);
            l.more.extend(sides);
            l.more.push(t.clone());
            l.named.push(t);
        }
        Ok(l)
    }
    fn term(&self, word: String, sel: Sel<Ids>, family: u8) -> Option<Term> { let v = pick(&sel, &self.topo, self.what).ok()?; Some(Term { words: vec![word], sel: vec![sel], fits: Set::of(self.n, v), family, by: vec![] }) }
    /// A side of a shape is meant as the outermost place of that shape, not of the whole body.
    fn sided(&self, own: &Term) -> Vec<Term> {
        let mut v = vec![];
        for (i, a) in SIDES.iter().enumerate() {
            for b in std::iter::once(None).chain(SIDES[i + 1..].iter().map(Some)) {
                let side = match b { None => Sel::Side(a.1, a.2), Some(b) => Sel::Or(vec![Sel::Side(a.1, a.2), Sel::Side(b.1, b.2)]) };
                let sel: Vec<_> = own.sel.iter().cloned().chain([side]).collect();
                let Ok(l) = pick(&Sel::And(sel.clone()), &self.topo, self.what) else { continue };
                v.push(Term { words: own.words.iter().cloned().chain([a.0.to_string()]).chain(b.map(|b| b.0.to_string())).collect(), sel, fits: Set::of(self.n, l), family: 1, by: own.by.clone() });
            }
        }
        v
    }
    /// Several steps at once, where together they have all that is wanted and none of them is idle.
    fn joint(&self, want: &Set) -> Vec<Term> {
        let mut of: Vec<(&Term, Set)> = self.named.iter().map(|t| (t, t.fits.and(want))).filter(|t| !t.1.none()).collect();
        of.sort_by_key(|t| t.1.count());
        of.truncate(9);
        let mut out = vec![];
        for bits in 0u32..1 << of.len() {
            if !(2..=4).contains(&bits.count_ones()) { continue; }
            let l: Vec<&(&Term, Set)> = of.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1).map(|p| p.1).collect();
            let all = |skip: usize| l.iter().enumerate().filter(|(i, _)| *i != skip).fold(Set::new(self.n), |s, (_, t)| s.or(&t.1));
            if !want.less(&all(usize::MAX)).none() || (0..l.len()).any(|i| want.less(&all(i)).none()) { continue; }
            let sel = Sel::Or(l.iter().map(|t| t.0.sel[0].clone()).collect());
            let t = Term { words: l.iter().map(|t| t.0.words[0].clone()).collect(), fits: l.iter().fold(Set::new(self.n), |s, t| s.or(&t.0.fits)), sel: vec![sel], family: 6, by: l.iter().flat_map(|t| t.0.by.clone()).collect() };
            out.extend(self.sided(&t));
            out.push(t);
        }
        out
    }

    fn mid(&self, i: usize) -> Vec3 { if self.what == What::Faces { self.topo.faces[i].mid } else { self.topo.edges[i].mid } }

    /// A size or a level that all of these have.
    fn sizes(&self, want: &Set) -> Vec<Term> {
        let radius = |i: usize| if self.what == What::Faces { match self.topo.faces[i].kind { FaceKind::Cylinder { r, .. } | FaceKind::Sphere { r } | FaceKind::Torus { minor: r, .. } => Some(r), _ => None } } else if let EdgeKind::Circle { r, .. } = self.topo.edges[i].kind { Some(r) } else { None };
        let mut v = vec![];
        let r: Option<Vec<f64>> = want.list().map(radius).collect();
        if let Some(r) = r.filter(|r| r.iter().all(|x| (x - r[0]).abs() < 1e-6)) { let r = short(r[0]); v.extend(self.term(format!("r={}", num(r)), Sel::R(r, r), 0)); }
        for (k, w) in ["x", "y", "z"].into_iter().enumerate() {
            let at = |i: usize| { let b = if self.what == What::Faces { &self.topo.faces[i].bounds } else { &self.topo.edges[i].bounds }; let (a, c) = ([b.min.x, b.min.y, b.min.z][k], [b.max.x, b.max.y, b.max.z][k]); (c - a < 1e-6).then_some(a) };
            let l: Option<Vec<f64>> = want.list().map(at).collect();
            if let Some(l) = l.filter(|l| l.iter().all(|x| (x - l[0]).abs() < 1e-6)) { let z = short(l[0]); v.extend(self.term(format!("{w}={}", num(z)), Sel::Within(k, z, z), 0)); }
        }
        v
    }

    /// Everything that is worth a try, the simple things first.
    fn terms(&self, want: &Set) -> Vec<Term> {
        let all: Vec<Term> = self.plain.iter().cloned().chain(self.sizes(want)).collect();
        let mut v = all.clone();
        let sides: Vec<&Term> = self.plain.iter().filter(|t| t.family == 1).collect();
        // two sides next to each other mean both of them
        let both: Vec<Term> = sides.iter().enumerate().flat_map(|(i, a)| sides[i + 1..].iter().map(move |b| Term { words: vec![a.words[0].clone(), b.words[0].clone()], sel: vec![Sel::Or(vec![a.sel[0].clone(), b.sel[0].clone()])], fits: a.fits.or(&b.fits), family: 1, by: vec![] })).collect();
        let pairs = |l: &[Term]| -> Vec<Term> { l.iter().enumerate().flat_map(|(i, a)| all[..].iter().skip(if l.len() == all.len() { i + 1 } else { 0 }).filter(move |b| a.family != b.family || a.family == 0 && a.words != b.words).map(move |b| a.with(b))).collect() };
        let two = pairs(&all);
        for t in &two { for o in all.iter().filter(|o| o.family == 0 || o.family == 5) { if !t.words.contains(&o.words[0]) && !t.sel.iter().any(|s| std::mem::discriminant(s) == std::mem::discriminant(&o.sel[0]) && o.family == 5) { v.push(t.with(o)); } } }
        v.extend(pairs(&both));
        v.extend(both);
        v.extend(two);
        let more: Vec<Term> = self.more.iter().cloned().chain(self.joint(want)).collect();
        v.extend(pairs(&more));
        v.extend(more);
        v.retain(|t| !t.fits.none());
        v.sort_by_key(Term::long);
        v
    }

    /// One of them by its middle, in round numbers as far as nothing else comes into question.
    fn near(&self, i: usize) -> Option<Term> {
        let m = self.mid(i);
        let one = Set::of(self.n, [i]);
        for digits in 0..=6 {
            let k = 10f64.powi(digits);
            let r = |v: f64| (v * k).round() / k + 0.0;
            let p = Vec3::new(r(m.x), r(m.y), r(m.z));
            let word = format!("near({},{},{})", num(p.x), num(p.y), num(p.z));
            let next = (0..self.n).filter(|j| *j != i).map(|j| self.mid(j).dist(p)).fold(f64::INFINITY, f64::min);
            if p.dist(m) < 0.3 * next { return Some(Term { words: vec![word], sel: vec![Sel::Near(p)], fits: one, family: 7, by: vec![] }); }
            // others have the same middle: something else has to tell them apart
            if digits < 3 { continue; }
            for t in self.plain.iter().cloned().chain(self.sizes(&one)).filter(|t| t.fits.has(i)) {
                let sel = Sel::And(vec![Sel::Near(p), t.sel[0].clone()]);
                if pick(&sel, &self.topo, self.what).is_ok_and(|v| v == [i]) { return Some(Term { words: vec![word, t.words[0].clone()], sel: vec![Sel::Near(p), t.sel[0].clone()], fits: one, family: 7, by: vec![] }); }
            }
        }
        // faces around the same middle, such as a disc and the ring about it, differ in how large they are
        if self.what != What::Faces { return None; }
        let (a, areas) = (self.topo.faces[i].area, |j: usize| self.topo.faces[j].area);
        let near = |j: usize| self.mid(j).dist(m) < 0.05;
        for alone in [true, false] {
            let gap = (0..self.n).filter(|j| *j != i && (alone || near(*j))).map(|j| (areas(j) - a).abs()).fold(a, f64::min);
            if gap < 1e-4 * a { continue; }
            let k = 10f64.powi(1 - gap.log10().floor() as i32);
            let (lo, hi) = (((a - 0.4 * gap) * k).floor() / k, ((a + 0.4 * gap) * k).ceil() / k);
            let (word, size) = (format!("area=[{},{}]", num(lo), num(hi)), Sel::Area(lo, hi));
            let r = |v: f64| (v * 1e3).round() / 1e3 + 0.0;
            let p = Vec3::new(r(m.x), r(m.y), r(m.z));
            let (words, sel) = if alone { (vec![word], vec![size]) } else { (vec![format!("near({},{},{})", num(p.x), num(p.y), num(p.z)), word], vec![Sel::Near(p), size]) };
            if pick(&Sel::And(sel.clone()), &self.topo, self.what).is_ok_and(|v| v == [i]) { return Some(Term { words, sel, fits: one, family: 7, by: vec![] }); }
        }
        None
    }

    /// The words for these, which may also fit others as long as none of `never` is among them. `None` if there are no words for it.
    pub fn say(&self, want: &Set, never: &Set) -> Option<Words> {
        if want.none() { return None; }
        if never.none() && want.count() as usize == self.n { return Some(Words { text: "all".into(), expr: "all".into(), of: vec![] }); }
        let terms = self.terms(want);
        let good = |t: &Term| want.less(&t.fits).none() && t.fits.and(never).none();
        let sel = |t: &Term| if t.sel.len() == 1 { t.sel[0].clone() } else { Sel::And(t.sel.clone()) };
        // words of one kind stand for each other, those of different kinds narrow
        let one = |t: &Term| {
            let mut w = t.words.iter();
            let mut part = |s: &Sel<Ids>| { let n = if let Sel::Or(v) = s { v.len() } else { 1 }; let l: Vec<&str> = w.by_ref().take(n).map(String::as_str).collect(); if n > 1 { format!("({})", l.join(" or ")) } else { l.concat() } };
            t.sel.iter().map(&mut part).collect::<Vec<_>>().join(" and ")
        };
        let say = |row: &[&Term]| -> Option<Words> {
            let v = pick(&if let [t] = row { sel(t) } else { Sel::Or(row.iter().map(|t| sel(t)).collect()) }, &self.topo, self.what).ok()?;
            let s = Set::of(self.n, v);
            if !want.less(&s).none() || !s.and(never).none() { return None; }
            let mut expr = row.iter().map(|t| one(t)).collect::<Vec<_>>().join(" or ");
            // at the beginning of a call a size would be taken for one of its own
            if expr.as_bytes().get(1) == Some(&b'=') { expr.insert_str(0, "all and "); }
            let text = if row.len() == 1 || row.iter().all(|t| t.family == 7 && t.words.len() == 1) { row.iter().map(|t| t.words.join(",")).collect::<Vec<_>>().join(",") } else { expr.clone() };
            Some(Words { text, expr, of: row.iter().flat_map(|t| t.by.clone()).collect() })
        };
        if let Some(s) = terms.iter().filter(|t| good(t)).find_map(|t| say(&[t])) { return Some(s); }
        // several things one after the other, what covers most of them first
        let (mut left, mut row): (Set, Vec<Term>) = (want.clone(), vec![]);
        while row.len() < 4 {
            let Some(t) = terms.iter().filter(|t| t.fits.and(never).none()).map(|t| (t.fits.and(&left).count(), t)).filter(|t| t.0 > 1).max_by(|a, b| a.0.cmp(&b.0).then(b.1.long().cmp(&a.1.long()))) else { break };
            left = left.less(&t.1.fits);
            row.push(t.1.clone());
        }
        for i in left.list() { row.push(self.near(i)?); }
        say(&row.iter().collect::<Vec<_>>())
    }
    /// The words for just these.
    pub fn exactly(&self, want: impl IntoIterator<Item = usize>) -> Option<Words> { let w = Set::of(self.n, want); let rest = self.all().less(&w); self.say(&w, &rest) }
    pub fn all(&self) -> Set { Set::of(self.n, 0..self.n) }
    pub fn set(&self, l: impl IntoIterator<Item = usize>) -> Set { Set::of(self.n, l) }
}

/// The faces and edges of a few bodies, counted through.
pub fn topo(bodies: &[&Solid]) -> KResult<Topo> {
    let mut t = Topo { faces: vec![], edges: vec![], parts: vec![] };
    for b in bodies {
        let at = t.faces.len();
        t.parts.push((at, t.edges.len()));
        t.faces.extend(b.body.faces()?.iter().cloned());
        t.edges.extend(b.body.edges()?.iter().cloned().map(|mut e| { e.faces = e.faces.map(|f| f + at); e }));
    }
    Ok(t)
}

/// Without the last bits of rounding, where the number is a short one.
fn short(v: f64) -> f64 { let r = (v * 1e6).round() / 1e6 + 0.0; if (r - v).abs() < 1e-9 { r } else { v } }
