//! A standard part finds its place by itself. Somebody points at a hole, and everything that lies on its axis is looked at: how wide the
//! holes are, where they become narrower, where a thread begins and where the material ends. From that comes which size fits, how long it
//! has to be, and whether it needs a nut.
use ecad_say::{Said, say};
use super::joining::{What, places};
use super::{Asm, Piece};
use crate::work::Work;
use app_doc::app_joint::CompId;
use app_doc::norms::{Family, Long, Make, Norm, family};
use app_doc::steps::{Fit, Num};
use app_doc::tables::{Screw, screw};
use app_stage::Ray;
use app_stage::near::Near;
use app_ui::geom::Pt;
use kern_math::{Aabb3, Transform, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// Parts that do not quite touch each other still belong together, in mm.
const TOUCH: f64 = 0.05;

/// What was chosen in the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice { pub norm: Norm, pub len: f64, /** Size and length come from the hole. */ pub auto: bool, pub washer: bool, /** The family of the nut, where it goes right through. */ pub nut: Option<&'static str> }

/// The end of a round face: its place there looks out of the material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End { pub piece: usize, pub face: usize, pub spot: u32 }
/// One part that goes in: held at an end, and so far above it. A negative number lies inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub norm: Norm, pub end: End, pub lift: f64 }
impl Plan { pub fn say(&self) -> Said { if self.with.is_empty() { self.main.clone() } else { say!("{}, with {}", self.main, self.with) } } }
/// What a click would do.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan { /** The family of what was asked for. */ pub of: &'static str, pub items: Vec<Item>, /** Which items lie in which others, or in which components: a thread in its thread. */ pub meant: Vec<(usize, In)>, /** What goes in, and what comes along with it. */ pub main: Said, pub with: Said, /** How far its size is from the hole. */ pub(super) off: f64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum In { Item(usize), Comp(CompId) }

/// A line in space. It looks towards whoever pointed at it.
#[derive(Clone, Copy, Debug)]
pub struct Axis { pub o: Vec3, pub z: Vec3 }
/// A hole or a shaft that was pointed at.
#[derive(Clone, Copy, Debug)]
pub struct Aim { pub piece: usize, pub face: usize, pub axis: Axis }

/// A round face on the axis: from where to where, and how wide it is there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turned { pub piece: usize, pub face: usize, pub comp: CompId, pub hollow: bool, pub cone: bool, pub lo: f64, pub hi: f64, pub dlo: f64, pub dhi: f64, pub top: u32, pub foot: u32 }
impl Turned {
    fn up(&self) -> End { End { piece: self.piece, face: self.face, spot: self.top } }
    fn down(&self) -> End { End { piece: self.piece, face: self.face, spot: self.foot } }
}
/// A stretch of the hole in which one face is the narrowest.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seg { pub hi: f64, pub lo: f64, pub d: f64, pub of: Turned }

fn turned_d(s: &Sits, at: f64) -> f64 { match *s { Sits::Cylinder { r, .. } => 2.0 * r, Sits::Cone { half, .. } => 2.0 * at.abs() * half.tan(), _ => 0.0 } }

/// What holes were made for, by part and step: only a file of another program leaves that to be guessed from their size.
pub type Known = HashMap<(u32, u32), (Fit, &'static str)>;

/// A round face where it stands.
#[derive(Clone, Copy)]
pub struct Round { pub piece: usize, pub face: usize, pub comp: CompId, pub hollow: bool, pub o: Vec3, pub z: Vec3 }
/// What stands in an assembly, looked at as holes, shafts and material. Some components can be left out, as if they were not there.
#[derive(Clone)]
pub struct Field<'a> { pub a: &'a Asm, known: &'a Known, pub rounds: Rc<Vec<Round>>, lines: Rc<Lines>, pub(super) boxes: Rc<Vec<(usize, Aabb3, Transform)>>, near: Rc<Near>, skip: BTreeSet<CompId>, /** A hole ends where this much air follows. */ gap: f64 }

/// The axes of all round faces, so that those on one line are found among tens of thousands without asking each.
struct Lines { /** Those that run the same way: that way, two directions across it, and who goes through which square millimetre. */ ways: Vec<(Vec3, [Vec3; 2], HashMap<(i64, i64), Vec<u32>>)>, /** Those of ever other ways. */ rest: Vec<u32>, mid: Vec3, span: f64 }
const WAYS: usize = 64;
/// Axes that cross less than this run the same way.
const ALONG: f64 = 2e-4;
impl Lines {
    fn new(l: &[Round]) -> Self {
        let b = Aabb3::from_points(l.iter().map(|q| q.o));
        let mid = if b.is_empty() { Vec3::ZERO } else { b.center() };
        let mut s = Self { ways: vec![], rest: vec![], mid, span: l.iter().map(|q| (q.o - mid).norm()).fold(0.0, f64::max) };
        for (i, q) in l.iter().enumerate() {
            let k = s.ways.iter().position(|w| w.0.cross(q.z).norm() < 1e-7);
            let k = match k {
                Some(k) => k,
                None if s.ways.len() < WAYS => { let n = q.z.normalized().unwrap_or(Vec3::Z); let u = n.cross(if n.x.abs() < 0.7 { Vec3::X } else { Vec3::Y }).normalized().unwrap_or(Vec3::Y); s.ways.push((n, [u, n.cross(u)], HashMap::new())); s.ways.len() - 1 }
                None => { s.rest.push(i as u32); continue; }
            };
            let (d, w) = (q.o - mid, &mut s.ways[k]);
            w.2.entry((d.dot(w.1[0]).floor() as i64, d.dot(w.1[1]).floor() as i64)).or_default().push(i as u32);
        }
        s
    }
    /// All that may lie on an axis, and some that do not, in the order in which they came.
    fn near(&self, x: &Axis) -> Vec<u32> {
        let (mut out, d) = (self.rest.clone(), x.o - self.mid);
        for (n, [u, v], cells) in &self.ways {
            let tilt = n.cross(x.z).norm();
            if tilt > ALONG * 1.01 { continue; }
            // what is far along a tilted axis lies farther beside it
            let r = TOUCH * 1.01 + (tilt + 1e-6) * (self.span + d.norm()) * 1.01;
            let (a, b) = (d.dot(*u), d.dot(*v));
            let (from, to) = (((a - r).floor() as i64, (b - r).floor() as i64), ((a + r).floor() as i64, (b + r).floor() as i64));
            if ((to.0 - from.0 + 1) as usize).saturating_mul((to.1 - from.1 + 1) as usize) > cells.len() { for (k, l) in cells { if k.0 >= from.0 && k.0 <= to.0 && k.1 >= from.1 && k.1 <= to.1 { out.extend(l); } } }
            else { for i in from.0..=to.0 { for j in from.1..=to.1 { if let Some(l) = cells.get(&(i, j)) { out.extend(l); } } } }
        }
        out.sort_unstable();
        out
    }
}

impl Asm {
    pub fn stands(&self, p: &Piece) -> Transform { p.local.then(&self.doc.mech.world(p.comp).transform()) }
    fn seen(&self) -> impl Iterator<Item = (usize, &Piece)> { self.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide && !self.doc.hidden(p.comp)) }
    pub fn field<'a>(&'a self, known: &'a Known) -> Field<'a> {
        let (mut rounds, mut boxes) = (vec![], vec![]);
        for (piece, p) in self.seen() {
            let t = self.stands(p);
            let b = p.is().shown.seen.mesh.bounds;
            if !b.is_empty() { boxes.push((piece, Aabb3::from_points(app_stage::corners(b).map(|p| t.point(p))), t.inverse())); }
            for (face, s) in p.is().shown.seen.faces.iter().enumerate() {
                let (o, z) = match s.sits { Sits::Cylinder { o, axis, .. } => (o, axis), Sits::Cone { tip, axis, .. } => (tip, axis), _ => continue };
                rounds.push(Round { piece, face, comp: p.comp, hollow: s.hollow, o: t.point(o), z: t.vector(z) });
            }
        }
        let (lines, near) = (Lines::new(&rounds), Near::new(boxes.iter().map(|b: &(usize, Aabb3, Transform)| b.1).collect()));
        Field { a: self, known, rounds: Rc::new(rounds), lines: Rc::new(lines), boxes: Rc::new(boxes), near: Rc::new(near), skip: BTreeSet::new(), gap: f64::INFINITY }
    }
}
impl Field<'_> {
    /// What the hole of a face was made for.
    pub(super) fn made_for(&self, piece: usize, face: usize) -> Option<&(Fit, &'static str)> { let p = self.a.pieces.get(piece)?; self.known.get(&(p.which.0, p.is().shown.solid.faces.get(face)?.step)) }
    /// The same without these.
    pub fn without(&self, skip: BTreeSet<CompId>) -> Self { Self { skip, ..self.clone() } }
    /// The same, but what lies behind so much air is another hole.
    pub fn up_to(&self, gap: f64) -> Self { Self { gap, ..self.clone() } }
    /// Everything round on an axis.
    pub(super) fn on_axis(&self, x: &Axis) -> Vec<Turned> {
        let mut out = vec![];
        for i in self.lines.near(x) {
                let q = &self.rounds[i as usize];
                let off = q.o - x.o;
                if q.z.cross(x.z).norm() > ALONG || (off - x.z * off.dot(x.z)).norm() > TOUCH || self.skip.contains(&q.comp) { continue; }
                let (piece, face, p) = (q.piece, q.face, &self.a.pieces[q.piece]);
                let (t, s) = (self.a.stands(p), &p.is().shown.seen.faces[face]);
                let tip = if let Sits::Cone { tip, .. } = s.sits { Some(tip) } else { None };
                let l = places(p.is(), What::Face(face));
                let [_, a, b] = l[..] else { continue };
                let h = |q: Vec3| (t.point(q) - x.o).dot(x.z);
                let wide = |q: Vec3| turned_d(&s.sits, tip.map_or(0.0, |tip| (q - tip).norm()));
                let (a, b) = ((h(a.at), wide(a.at), a.n), (h(b.at), wide(b.at), b.n));
                let (hi, lo) = if a.0 > b.0 { (a, b) } else { (b, a) };
                out.push(Turned { piece, face, comp: p.comp, hollow: s.hollow, cone: tip.is_some(), lo: lo.0, hi: hi.0, dlo: lo.1, dhi: hi.1, top: hi.2, foot: lo.2 });
        }
        out
    }
    /// Whether there is material at a point.
    pub(super) fn filled(&self, at: Vec3) -> bool {
        self.near.at(at, |k| { let (i, _, back) = &self.boxes[k]; !self.skip.contains(&self.a.pieces[*i].comp) && self.a.pieces[*i].is().skin.inside(back.point(at)) })
    }

    /// The hole through all parts that lie on each other, from the side that was pointed from down to its end.
    pub(super) fn hole(&self, aim: &Aim) -> Vec<Seg> {
        let all: Vec<Turned> = self.on_axis(&aim.axis).into_iter().filter(|r| r.hollow && r.hi - r.lo > 1e-6).collect();
        let Some(own) = all.iter().find(|r| r.piece == aim.piece && r.face == aim.face) else { return vec![] };
        // up to where nothing lies on it any more
        let mut top = own.hi;
        while let Some(r) = all.iter().find(|r| r.hi > top + TOUCH && r.lo <= top + TOUCH) { top = r.hi; }
        let mut cuts: Vec<f64> = all.iter().flat_map(|r| [r.lo, r.hi]).filter(|h| *h <= top + 1e-9).collect();
        cuts.sort_by(|a, b| b.total_cmp(a));
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mut out: Vec<Seg> = vec![];
        for c in cuts.windows(2) {
            let (hi, lo) = (c[0], c[1]);
            let mid = (hi + lo) / 2.0;
            let at = |r: &Turned| { let k = ((mid - r.lo) / (r.hi - r.lo)).clamp(0.0, 1.0); r.dlo + (r.dhi - r.dlo) * k };
            let Some(r) = all.iter().filter(|r| r.lo < mid && r.hi > mid).min_by(|a, b| at(a).total_cmp(&at(b))) else {
                // a gap between two parts is no end, as long as it is empty
                if hi - lo > self.gap || self.filled(aim.axis.o + aim.axis.z * mid) { break; }
                continue;
            };
            match out.last_mut() { Some(s) if s.of.piece == r.piece && s.of.face == r.face && (s.lo - hi).abs() < 1e-6 => s.lo = lo, _ => out.push(Seg { hi, lo, d: at(r), of: *r }) }
        }
        out
    }
}
impl Asm {
    /// Where what was pointed at has company of its own kind: other holes of the same width that begin at the same height in the same component.
    pub fn holes_like(&self, aim: &Aim) -> Vec<Aim> {
        let of = |piece: usize, face: usize| -> Option<(f64, f64, f64, Vec3, Vec3)> {
            let p = self.pieces.get(piece)?;
            let Sits::Cylinder { o, axis, r } = p.is().shown.seen.faces.get(face)?.sits else { return None };
            let l = places(p.is(), What::Face(face));
            let ([_, a, b], t) = (&l[..], self.stands(p)) else { return None };
            let (a, b, z) = (t.point(a.at), t.point(b.at), aim.axis.z);
            (t.vector(axis).cross(z).norm() < 2e-4).then(|| { let (h, k) = (a.dot(z), b.dot(z)); (r, h.max(k), h.min(k), t.point(o), z) })
        };
        let Some(own) = of(aim.piece, aim.face) else { return vec![] };
        let comp = self.pieces[aim.piece].comp;
        let mut out: Vec<Aim> = vec![];
        for (piece, p) in self.seen().filter(|(_, p)| p.comp == comp) {
            for (face, s) in p.is().shown.seen.faces.iter().enumerate() {
                if !s.hollow { continue; }
                let Some(q) = of(piece, face) else { continue };
                if (q.0 - own.0).abs() > 1e-3 || (q.1 - own.1).abs() > 1e-3 || (q.2 - own.2).abs() > 1e-3 { continue; }
                let far = |a: Vec3, b: Vec3| { let d = a - b; (d - own.4 * d.dot(own.4)).norm() };
                if far(q.3, own.3) < 0.01 || out.iter().any(|o| far(o.axis.o, q.3) < 0.01) { continue; }
                out.push(Aim { piece, face, axis: Axis { o: q.3, z: own.4 } });
            }
        }
        out
    }

    /// The first round wall of a hole that was pointed at, in the same component.
    pub fn wall_of(&self, aim: &Aim) -> Option<(usize, usize)> { let c = self.pieces.get(aim.piece)?.comp; if self.pieces[aim.piece].is().shown.seen.faces.get(aim.face).is_some_and(|s| matches!(s.sits, Sits::Cylinder { .. })) { return Some((aim.piece, aim.face)); } self.field(&Known::new()).hole(aim).iter().find(|s| !s.of.cone && s.of.comp == c).map(|s| (s.of.piece, s.of.face)) }
    /// Where a hole opens towards whoever looks.
    pub fn mouth(&self, aim: &Aim) -> Option<Vec3> { let p = self.pieces.get(aim.piece)?; let t = self.stands(p); places(p.is(), What::Face(aim.face)).iter().skip(1).map(|q| t.point(q.at)).max_by(|a, b| a.dot(aim.axis.z).total_cmp(&b.dot(aim.axis.z))) }

}
impl Field<'_> {
    /// What goes into a hole or onto a shaft, or why nothing does.
    pub fn fit(&self, aim: &Aim, c: &Choice) -> Result<Plan, Said> {
        let f = c.norm.family().ok_or(say!("There is no such part"))?;
        let site = Site { a: self, aim: *aim, rounds: self.on_axis(&aim.axis), segs: self.hole(aim) };
        // who made the hole for a screw said for which. A nut or a washer goes by that too.
        let winds = f.make(f.usual).is_some_and(|m| m.thread().is_some() || matches!(m, Make::Washer { .. }));
        let told = if winds { site.known() } else { None };
        if let Some((_, s)) = &told && let Some(p) = app_doc::tables::pipe(s) { return Err(no_screw(p)); }
        if !c.auto { return site.place(f, &c.norm.size, c); }
        if let Some((_, s)) = &told && let Some(q) = screw(s) {
            if let Some(s) = f.size_of(q) { return site.place(f, s, c); }
            // a hole in inches takes what does the same in inches, and the other way round
            if f.is_inch() != q.is_inch() {
                let Some(g) = f.twin() else { return Err(say!("This hole is for {}, and there is no {} of that size", an(s), f.name.to_lowercase())) };
                let s = g.size_of(q).ok_or_else(|| say!("There is no {} for {}", g.name.to_lowercase(), an(s)))?;
                return site.place(g, s, c);
            }
        }
        // the size that comes nearest. What is wrong with that one is said, not with the others.
        let nearest = |f: &'static Family| {
            let mut best: Option<(f64, &'static str)> = None;
            for s in f.sizes() {
                let Some(off) = f.make(s).and_then(|m| site.off(&m)) else { continue };
                if best.is_none_or(|b| off < b.0 - 1e-9) { best = Some((off, s)); }
            }
            best
        };
        let best = nearest(f);
        // Nobody said what the hole is for, as in a file of another program. In inches it is only if it has just the width of a size
        // there and of none here: the two lie close together, and a hole that is a little off is no sign.
        if winds && told.is_none() && best.is_none_or(|b| b.0 > PLAINLY_NOT) && let Some(g) = f.twin() && let Some((off, s)) = nearest(g) && off < JUST_SO { return site.place(g, s, c); }
        best.map_or_else(|| Err(site.none(f)), |b| site.place(f, b.1, c))
    }
}

/// A place that is looked at.
pub(super) struct Site<'a> { pub a: &'a Field<'a>, pub aim: Aim, pub rounds: Vec<Turned>, pub segs: Vec<Seg> }
/// Where a shank goes after its head: where a thread takes it, and where the hole ends.
pub(super) struct Way { pub grips: Option<(f64, f64, Vec<CompId>)>, pub end: f64, pub blind: bool, /** Where a nut would sit. */ foot: Option<(End, f64, f64)>, last: Option<Seg> }

/// The size with the word before it as it is spoken: an M5, a 1/4-20 UNC.
pub(super) fn an(size: &str) -> String { format!("{} {size}", if size.starts_with('M') { "an" } else { "a" }) }
fn up(s: String) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }
fn no_screw(p: &app_doc::tables::Pipe) -> Said { say!("{} is a pipe thread. No screw goes in, it takes a pipe fitting.", p.name) }

/// How wide a head or a nut is that has to lie on something.
fn rests(m: &Make) -> Option<f64> { Some(match *m { Make::Cap { q, .. } => q.head.0, Make::Button { w, .. } => w, Make::Hex { s, .. } | Make::Nut { s, .. } | Make::Lock { s, .. } | Make::Square { s, .. } | Make::Spacer { s, .. } => s, Make::Washer { w, .. } => w, _ => return None }) }
/// The holes a screw goes through, tight and usual, and the one for its thread.
fn holes(q: &Screw) -> [f64; 3] { [family("iso7089").and_then(|f| f.make(q.name)).map_or(q.clear, |m| if let Make::Washer { d, .. } = m { d } else { q.clear }), q.clear, q.tap] }
fn near(d: f64, l: &[f64]) -> f64 { l.iter().map(|w| (w - d).abs()).fold(f64::INFINITY, f64::min) }
/// A hole this close to the width that belongs to a size was made for it, and one this far off was not (mm).
const JUST_SO: f64 = 0.03;
const PLAINLY_NOT: f64 = 0.06;
/// So far a hole may be from what a size wants.
fn slack(d: f64) -> f64 { 0.05 * d + 0.12 }

impl Site<'_> {
    fn none(&self, f: &Family) -> Said {
        let d = self.own().map_or(0.0, |r| r.dlo.min(r.dhi));
        let hollow = self.own().is_some_and(|r| r.hollow);
        match f.make(f.usual) {
            Some(Make::Ring { inner, .. }) => match self.own() { Some(r) if r.hollow == inner => say!("There is no ring for this. It needs a groove, so point at the floor of one."), _ if inner => say!("This ring sits in a bore. The other one is for shafts."), _ => say!("This ring sits in the groove of a shaft. The other one is for bores.") },
            Some(Make::Ball { .. } | Make::Linear { .. }) => if hollow { say!("No bearing of the list fits a hole of ⌀{}", crate::kit::fmt(d, 2)) } else { say!("No bearing of the list fits a shaft of ⌀{}", crate::kit::fmt(d, 2)) },
            _ if !hollow => say!("Point at a hole"),
            _ => say!("No size fits a hole of ⌀{}", crate::kit::fmt(d, 2)),
        }
    }
    /// What the hole was made for. The thread counts before what only lets it through.
    pub(super) fn known(&self) -> Option<(Fit, &'static str)> {
        let rank = |f: &Fit| match f { Fit::Thread => 0, Fit::Insert => 1, _ => 2 };
        self.segs.iter().filter_map(|s| self.a.made_for(s.of.piece, s.of.face).cloned()).min_by_key(|k| rank(&k.0))
    }
    fn own(&self) -> Option<&Turned> { self.rounds.iter().find(|r| r.piece == self.aim.piece && r.face == self.aim.face) }
    /// The first stretch that is narrower than this: what is so wide lies on it.
    pub(super) fn floor(&self, w: f64) -> Option<usize> { self.segs.iter().position(|s| (if s.of.cone { s.of.dlo.min(s.of.dhi) } else { s.d }) < w - 1e-6) }
    /// The stretch a screw is measured by: the first one after its head that is no cone.
    pub(super) fn neck(&self, from: usize) -> Option<&Seg> { self.segs[from..].iter().find(|s| !s.of.cone) }

    /// How far a size is from what is there. None if it does not go in at all.
    fn off(&self, m: &Make) -> Option<f64> {
        let round = |want: f64, hollow: bool| self.own().filter(|r| r.hollow == hollow && !r.cone).map(|r| (r.dhi - want).abs()).filter(|o| *o <= 0.02 + 0.004 * want);
        match *m {
            Make::Ball { d, w, .. } | Make::Linear { d, w, .. } => {
                let wide = match *m { Make::Ball { b, .. } => b, Make::Linear { l, .. } => l, _ => 0.0 };
                let r = self.own()?;
                // of all that are so wide, the one that is as thick as its place is deep
                Some(round(w, true).or_else(|| round(d, false))? + 1e-3 * (r.hi - r.lo - wide).abs().min(100.0) + if r.hi - r.lo < wide - 0.1 { 1e-3 } else { 0.0 })
            }
            Make::Ring { inner, g, .. } => round(g, inner),
            Make::Pin { d, .. } => { let s = self.neck(0)?; Some((s.d - d).abs()).filter(|o| *o <= 0.04 * d + 0.03) }
            Make::Insert { q, .. } => { let s = self.neck(0)?; Some((s.d - q.insert?.0).abs()).filter(|o| *o <= 0.12 * q.d).map(|o| o + 1e-3 / q.d) }
            _ => {
                let (q, _) = m.thread().or_else(|| match *m { Make::Washer { w, .. } => app_doc::tables::SCREWS.iter().chain(&app_doc::tables::INCHES).find(|s| (s.washer.0 - w).abs() < 1e-6 || family("iso7093").and_then(|f| f.make(s.name)) == Some(*m)).map(|s| (s, true)), _ => None })?;
                let from = match *m { Make::Sunk { sharp, .. } => self.floor(sharp)?, _ => rests(m).map_or(Some(0), |w| self.floor(w))? };
                let s = self.neck(from)?;
                let own = near(s.d, &holes(q)).min((s.d - q.d).abs() + 0.02);
                // a hole that ends and is as wide as the brass for this thread is made for that
                let brass = !matches!(m, Make::Set { .. } | Make::Rod { .. }) && m.thread().is_some_and(|t| !t.1) && q.insert.is_some_and(|i| (i.0 - s.d).abs() < 0.02) && self.way(from, self.segs[from].hi, q, 0.0).blind;
                // M2.5 and M3 share a hole: the larger one is what people have
                if brass { return Some(1e-3 / q.d); }
                if own > slack(q.d) { return None; }
                // a thread further down tells two sizes apart that both go through
                let further: f64 = self.segs[from..].iter().filter(|k| !k.of.cone && k.d < q.d * 0.97 && k.d > q.d * 0.6).map(|k| (k.d - q.tap).abs()).fold(0.0, f64::max);
                Some(own + further)
            }
        }
    }

    pub(super) fn way(&self, from: usize, t0: f64, q: &Screw, nut: f64) -> Way {
        let mut w = Way { grips: None, end: t0, blind: false, foot: None, last: None };
        let mut closed = false;
        let mut to = t0;
        for s in &self.segs[from..] {
            if s.of.cone { if s.of.dlo.min(s.of.dhi) < 0.5 * q.d { closed = true; break; } to = s.lo; continue; }
            if s.d < 0.88 * q.tap { closed = true; break; }
            if s.d < 0.97 * q.d { match &mut w.grips { Some(g) if (g.1 - s.hi).abs() < TOUCH => { g.1 = s.lo; g.2.push(s.of.comp); } Some(_) => {} None => w.grips = Some((s.hi, s.lo, vec![s.of.comp])) } }
            to = s.lo;
            w.last = Some(*s);
            if s.d < nut { w.foot = Some((s.of.down(), s.lo, s.of.lo)); }
        }
        w.end = to;
        w.blind = closed || self.a.filled(self.aim.axis.o + self.aim.axis.z * (to - 0.35 * q.d - 0.02)) || self.a.filled(self.aim.axis.o + self.aim.axis.z * (to - 0.03));
        w
    }
    /// Something is in the hole already.
    fn taken(&self, from: f64, to: f64) -> Option<Said> { self.rounds.iter().find(|r| !r.hollow && r.hi.min(from) - r.lo.max(to) > 0.3).map(|r| say!("{} is in this hole already", self.a.a.name(self.a.a.top(r.comp)))) }

    pub(super) fn place(&self, f: &'static Family, size: &str, c: &Choice) -> Result<Plan, Said> {
        let m = f.make(size).ok_or(say!("There is no such size"))?;
        let own = *self.own().ok_or(say!("Point at a hole"))?;
        let norm = |f: &Family, size: &str, len: f64| Norm { of: f.id.into(), size: size.into(), len: Num::from(len), real: c.norm.real && f.winds(), open: c.norm.open && f.is_ball(), ..Norm::default() };
        let off = self.off(&m);
        let one = |n: Norm, end: End, lift: f64, len: f64, meant: Vec<(usize, In)>| { let main = n.short(Some(len)); Ok(Plan { of: f.id, items: vec![Item { norm: n, end, lift }], meant, main, with: Said::default(), off: off.unwrap_or(0.0) }) };
        match m {
            Make::Ball { b: wide, .. } | Make::Linear { l: wide, .. } => {
                if off.is_none() { return Err(self.none(f)); }
                // against a shoulder where there is one, and otherwise flush with the end
                let side = self.aim.axis.z.any_perp().unwrap_or(Vec3::X) * (own.dlo / 2.0 + if own.hollow { -0.3 } else { 0.3 });
                let wall = self.a.filled(self.aim.axis.o + side + self.aim.axis.z * (own.lo - 0.05));
                let t = if wall { own.lo } else { own.hi - wide };
                one(norm(f, size, c.len), own.up(), t - own.hi, c.len, vec![])
            }
            Make::Ring { h, .. } => { if off.is_none() { return Err(self.none(f)); } one(norm(f, size, c.len), own.up(), (own.lo + own.hi - h) / 2.0 - own.hi, c.len, vec![]) }
            Make::Pin { d, .. } => {
                let i = self.segs.iter().position(|s| !s.of.cone).ok_or_else(|| self.none(f))?;
                let s = self.segs[i];
                if s.d < d - 0.05 { return Err(say!("A pin of ⌀{size} does not go into ⌀{}", crate::kit::fmt(s.d, 2))); }
                let end = self.segs[i..].iter().take_while(|k| !k.of.cone && (k.d - s.d).abs() < 0.05).last().map_or(s.lo, |k| k.lo);
                if let Some(t) = self.taken(s.hi, end) { return Err(t); }
                let len = if c.auto { let l = f.lengths(size); l.iter().rev().find(|l| **l <= s.hi - end + 1e-6).or(l.first()).copied().unwrap_or(c.len) } else { c.len };
                one(norm(f, size, len), s.of.up(), s.hi - s.of.hi, len, vec![])
            }
            Make::Insert { .. } => {
                let s = *self.neck(0).ok_or_else(|| self.none(f))?;
                if let Some(t) = self.taken(s.hi, s.lo) { return Err(t); }
                one(norm(f, size, c.len), s.of.up(), s.hi - s.of.hi, c.len, vec![(0, In::Comp(s.of.comp))])
            }
            Make::Washer { .. } | Make::Nut { .. } | Make::Lock { .. } | Make::Square { .. } | Make::Spacer { .. } => {
                let s = self.floor(rests(&m).unwrap_or(0.0)).map(|i| self.segs[i]).ok_or_else(|| self.none(f))?;
                // around a screw that sticks out of its hole it goes onto that
                let meant = self.rounds.iter().filter(|r| !r.hollow && r.hi > s.hi + 0.1 && r.lo < s.hi).map(|r| (0, In::Comp(r.comp))).collect();
                let len = if c.auto && f.long() == Long::Steps { f.usual_length(size) } else { c.len };
                one(norm(f, size, len), s.of.up(), s.hi - s.of.hi, len, if m.thread().is_some() { meant } else { vec![] })
            }
            _ => self.screw(f, size, &m, c, off.unwrap_or(0.0), &norm),
        }
    }

    fn screw(&self, f: &'static Family, size: &str, m: &Make, c: &Choice, off: f64, norm: &dyn Fn(&Family, &str, f64) -> Norm) -> Result<Plan, Said> {
        let Some((q, false)) = m.thread() else { return Err(say!("{} does not go into a hole. Put it in, then join it.", Said::known(f.name))) };
        let mm = |v: f64| crate::kit::fmt(v, 2);
        let set = matches!(m, Make::Set { .. } | Make::Rod { .. });
        let from = match *m { Make::Sunk { sharp, .. } => self.floor(sharp), _ => rests(m).map_or(Some(0), |w| self.floor(w)) }.ok_or_else(|| say!("The head of {} falls through this hole", an(size)))?;
        let neck = *self.neck(from).ok_or_else(|| self.none(f))?;
        if neck.d < 0.88 * q.tap { return Err(say!("{} does not go into a hole of ⌀{}", up(an(size)), mm(neck.d))); }
        if off == 0.0 && c.auto && self.off(m).is_none() { return Err(self.none(f)); }
        // a washer lies on something flat, not in a cone
        let washer = family(if q.is_inch() { "b18.21.1" } else { "iso7089" }).filter(|_| c.washer && !set && !matches!(m, Make::Sunk { .. })).and_then(|f| Some((f, f.make(f.size_of(q)?)?))).and_then(|(f, w)| if let Make::Washer { h, .. } = w { Some((f, h)) } else { None });
        let seat = match *m { Make::Sunk { sharp, .. } => neck.hi + q.cone_deep(sharp, neck.d), _ => self.segs[from].hi };
        let base = if matches!(m, Make::Sunk { .. }) { neck } else { self.segs[from] };
        let thick = washer.map_or(0.0, |w| w.1);
        let t0 = seat + thick;
        let nut = c.nut.filter(|_| !set).and_then(|n| { let f = family(n)?; let f = if f.is_inch() == q.is_inch() { f } else { f.twin()? }; f.make(size).map(|m| (f, m)) }).or_else(|| c.nut.filter(|_| !set).and_then(|_| { let f = family(if q.is_inch() { "b18.2.2" } else { "iso4032" })?; Some((f, f.make(size)?)) }));
        let (across, high) = nut.map_or((q.nut.0, 0.0), |n| match n.1 { Make::Nut { s, h, .. } | Make::Lock { s, h, .. } | Make::Square { s, h, .. } => (s, h), _ => (q.nut.0, q.nut.1) });
        let w = self.way(from, seat, q, across);
        if let Some(t) = self.taken(seat, w.end) { return Err(t); }
        // where a hole is made for a brass insert, that comes along
        let brass = w.last.filter(|s| w.blind && w.grips.is_none() && !set && q.insert.is_some_and(|i| (i.0 - s.d).abs() < 0.12)).and_then(|s| { let g = family("insert")?; if let Make::Insert { h, .. } = g.make(size)? { (s.hi - s.lo >= h).then_some((g, h, s)) } else { None } });
        let grips = w.grips.clone().or_else(|| brass.map(|b| (b.2.hi, b.2.hi - b.1, vec![])));
        let through = grips.is_none() && !w.blind;
        let nut = nut.filter(|_| through).zip(w.foot);
        let need = match (&grips, &nut) {
            (Some(g), _) => { let room = g.0 - g.1; t0 - g.0 + if room <= 1.5 * q.d && !w.blind { room + 2.0 * q.pitch } else { room.min(1.5 * q.d) } }
            (None, Some((_, n))) => t0 - n.1 + thick + high + 2.0 * q.pitch,
            (None, None) => if w.blind { t0 - w.end } else { t0 - w.end + q.d },
        };
        let most = if w.blind { t0 - w.end } else { f64::INFINITY };
        let len = match f.long() {
            _ if !c.auto => c.len,
            Long::Steps if set => { let l = f.lengths(size); let room = grips.as_ref().map_or(t0 - w.end, |g| t0 - g.1); l.iter().rev().find(|l| **l <= room.min(2.0 * q.d.max(3.0)) + 1e-6).or(l.first()).copied().unwrap_or(c.len) }
            Long::Steps => match f.length_from(size, need) {
                Some(l) if l <= most + 1e-6 => l,
                _ => { let least = if grips.is_some() { need - 0.6 * q.d } else { 0.0 }; f.lengths(size).into_iter().rev().find(|l| *l <= most + 1e-6 && *l >= least - 1e-6).ok_or_else(|| if w.blind { say!("This hole is too short for {}. It ends after {} mm.", an(size), mm(most)) } else { say!("No {size} is long enough. It would need {} mm.", mm(need)) })? }
            },
            _ => (t0 - w.end + 4.0 * q.d).round(),
        };
        let lift = |t: f64, s: &Seg| t - s.of.hi;
        let t0 = if matches!(m, Make::Rod { .. }) { t0 + ((len - (t0 - w.end)) / 2.0).max(0.0) } else { t0 };
        let mut p = Plan { of: f.id, items: vec![Item { norm: norm(f, size, len), end: base.of.up(), lift: lift(t0, &base) }], meant: vec![], main: norm(f, size, len).short(Some(len)), with: Said::default(), off };
        if let Some(g) = &w.grips { for comp in &g.2 { if !p.meant.contains(&(0, In::Comp(*comp))) { p.meant.push((0, In::Comp(*comp))); } } }
        let mut with = vec![];
        let flat = washer.and_then(|w| w.0.size_of(q)).unwrap_or(size);
        if let Some((f, _)) = washer { p.items.push(Item { norm: norm(f, flat, 0.0), end: base.of.up(), lift: lift(seat, &base) }); with.push(if nut.is_some() { say!("washers") } else { say!("washer") }); }
        if let Some(((g, _), (end, t, lo))) = nut {
            if let Some((f, _)) = washer { p.items.push(Item { norm: norm(f, flat, 0.0), end, lift: lo - t }); }
            p.meant.push((0, In::Item(p.items.len())));
            p.items.push(Item { norm: norm(g, size, 0.0), end, lift: lo - t + thick });
            with.push(Said::known(g.name).inside());
        }
        if let Some((g, _, s)) = brass { p.meant.extend([(0, In::Item(p.items.len())), (p.items.len(), In::Comp(s.of.comp))]); p.items.push(Item { norm: norm(g, size, 0.0), end: s.of.up(), lift: s.hi - s.of.hi }); with.push(say!("melt-in insert")); }
        p.with = with.into_iter().reduce(|a, b| say!("{a} and {b}")).unwrap_or_default();
        Ok(p)
    }
}

/// Whether a click with this family looks for a hole or a shaft.
pub fn seeks(f: &Family) -> bool { !matches!(f.make(f.usual), None | Some(Make::Key { .. } | Make::Slots { .. } | Make::Box { .. } | Make::Round { .. } | Make::Flat { .. } | Make::Angle { .. } | Make::Beam { .. })) }
/// The size of a family that goes with a hole of this width, for a part that stands alone.
pub fn size_for(f: &Family, d: f64) -> Option<&'static str> {
    let off = |m: Make| match m {
        Make::Ball { w, .. } | Make::Linear { w, .. } => Some((w - d).abs()).filter(|o| *o < 0.1), Make::Ring { inner: true, g, .. } => Some((g - d).abs()).filter(|o| *o < 0.1), Make::Pin { d: w, .. } => Some((w - d).abs()).filter(|o| *o < 0.1),
        Make::Insert { q, .. } => Some((q.insert?.0 - d).abs()).filter(|o| *o < 0.12 * q.d),
        m => { let (q, _) = m.thread()?; Some(near(d, &holes(q)).min((d - q.d).abs() + 0.02)).filter(|o| *o <= slack(q.d)) }
    };
    f.sizes().into_iter().filter_map(|s| Some((s, off(f.make(s)?)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// The cylinders that show where it would be: from, to, how wide, along the way out of the end it is held at.
pub fn ghost(n: &Norm) -> Vec<(f64, f64, f64)> {
    let l = n.len.0.parse().unwrap_or(0.0);
    let Some(m) = n.make() else { return vec![] };
    match m {
        Make::Cap { q, .. } => vec![(0.0, q.head.1, q.head.0), (-l, 0.0, q.d)], Make::Button { q, w, k, .. } => vec![(0.0, k, w), (-l, 0.0, q.d)], Make::Hex { q, s, k } => vec![(0.0, k, s), (-l, 0.0, q.d)],
        Make::Sunk { q, w, .. } => vec![(-(w - q.d) / 2.0, 0.0, w), (-l, -(w - q.d) / 2.0, q.d)], Make::Set { q, .. } | Make::Rod { q } => vec![(-l, 0.0, q.d)], Make::Pin { d, .. } => vec![(-l, 0.0, d)],
        Make::Nut { s, h, .. } | Make::Lock { s, h, .. } | Make::Square { s, h, .. } => vec![(0.0, h, s)], Make::Insert { w, h, .. } => vec![(-h, 0.0, w)], Make::Spacer { s, .. } => vec![(0.0, l, s)], Make::Washer { w, h, .. } => vec![(0.0, h, w)],
        Make::Ring { g, h, .. } => vec![(0.0, h, g)], Make::Ball { d, w, b } => vec![(0.0, b, w), (0.0, b, d)], Make::Linear { d, w, l } => vec![(0.0, l, w), (0.0, l, d)],
        _ => vec![],
    }
}

impl Work {
    /// The hole or the shaft that somebody points at. Near a hole in a flat face is enough.
    pub fn aim(&self, p: Pt) -> Option<Aim> {
        let a = self.asm.as_ref()?;
        let ((x, y), eye) = (self.local(p), self.eye());
        let r: Ray = eye.ray(x, y);
        let round = |piece: usize, i: usize| { let s = a.pieces.get(piece)?.is().shown.seen.faces.get(i)?; matches!(s.sits, Sits::Cylinder { .. } | Sits::Cone { .. }).then_some((piece, i, s.hollow)) };
        // the round face beside an edge, a hole before a shaft
        let beside = |piece: usize, e: usize| { let f = a.pieces.get(piece)?.is(); let l = f.shown.solid.body.edges().ok()?; let e = l.get(e)?; if !matches!(e.kind, EdgeKind::Circle { .. }) { return None; } let mut l: Vec<_> = e.faces.iter().filter_map(|i| round(piece, *i)).collect(); l.sort_by_key(|s| !s.2); l.first().copied() };
        let hit = self.scene.edge(&eye, x, y, 8.0, false).and_then(|e| beside(e.item, e.edge)).or_else(|| {
            let h = self.scene.face(&eye, x, y)?;
            if let Some(r) = round(h.item, h.face as usize) { return Some(r); }
            // on a flat face the nearest hole in it, as far as its own width away
            let q = a.pieces.get(h.item)?;
            let t = a.stands(q);
            let near = q.is().shown.solid.body.edges().ok()?.iter().enumerate().filter(|(_, e)| e.faces.contains(&(h.face as usize))).filter_map(|(i, e)| if let EdgeKind::Circle { center, r, .. } = e.kind { let d = t.point(center).dist(h.p); beside(h.item, i).filter(|b| b.2 && d < r * 2.2 + eye.pixel(h.p) * 12.0).map(|b| (d - r, b)) } else { None }).min_by(|a, b| a.0.total_cmp(&b.0));
            near.map(|n| n.1)
        })?;
        let q = &a.pieces[hit.0];
        let (o, axis) = match q.is().shown.seen.faces[hit.1].sits { Sits::Cylinder { o, axis, .. } => (o, axis), Sits::Cone { tip, axis, .. } => (tip, axis), _ => return None };
        let t = a.stands(q);
        let z = t.vector(axis).normalized()?;
        Some(Aim { piece: hit.0, face: hit.1, axis: Axis { o: t.point(o), z: if z.dot(r.d) > 0.0 { -z } else { z } } })
    }
}
