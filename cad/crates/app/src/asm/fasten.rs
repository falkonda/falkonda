//! What the fasteners of an assembly are up to: which holes are still empty and what belongs in them, whether what is in still fits after
//! something changed, and where two parts lie on each other without any hole yet. All of it only looks, see `crate::fasten` for what is done.
use ecad_say::{Said, say};
use super::Asm;
use super::fitting::{Aim, Axis, Choice, Field, Item, Known, Plan, Seg, Site, Turned};
use super::joining::{What, found, places};
use app_doc::app_joint::{CompId, Kind};
use app_doc::assembly::Of;
use app_doc::norms::{Group, Make, Norm, family};
use app_doc::steps::{Fit, Head};
use app_doc::tables::{SCREWS, Screw};
use app_stage::Ray;
use kern_math::Vec3;
use kern_occt::show::Sits;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Two parts with less air between them lie on each other, in mm.
const TOUCH: f64 = 0.05;
/// So much air ends a hole when nobody pointed at it: behind it begins another one.
const AIR: f64 = 3.0;

/// How somebody likes the screws. What a hole says counts before that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style { pub head: &'static str, pub washer: bool, pub nut: &'static str }
impl Default for Style { fn default() -> Self { Self { head: "iso4762", washer: false, nut: "iso4032" } } }
impl Style { pub fn choice(&self, of: &str) -> Choice { Choice { norm: family(of).map(Norm::new).unwrap_or_default(), len: 0.0, auto: true, washer: self.washer, nut: Some(self.nut) } } }

/// The standard parts of a project by the part that holds them.
pub type Norms = HashMap<u32, Norm>;

/// A hole with nothing in it.
#[derive(Clone, Debug)]
pub struct Empty { pub aim: Aim, pub mouth: Vec3, /** It holds parts together, or takes an insert. The others may be meant for something that is not there yet. */ pub sure: bool, pub plan: Result<Plan, Said> }
/// A screw with its nut, washers and insert.
#[derive(Clone, Debug)]
pub struct Stack { pub screw: CompId, /** Everything that belongs to it, the screw first. */ pub all: Vec<(CompId, Of)>, pub plan: Option<Plan>, /** It is just what the hole asks for. */ pub fits: bool, pub wrong: Option<Wrong> }
/// Why a screw does not fit its hole, with lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrong { Nut, Long(f64), Thread, Little(f64) }
impl Wrong {
    pub fn say(self) -> Said { match self { Wrong::Nut => say!("It does not reach through its nut"), Wrong::Long(v) => say!("It is {} mm too long for its hole", crate::kit::fmt(v, 1)), Wrong::Thread => say!("It does not reach its thread"), Wrong::Little(v) => say!("It holds in only {} mm of thread", crate::kit::fmt(v, 1)) } }
    pub fn say_of(self, name: Said) -> Said { match self { Wrong::Nut => say!("{name} does not reach through its nut"), Wrong::Long(v) => say!("{name} is {} mm too long for its hole", crate::kit::fmt(v, 1)), Wrong::Thread => say!("{name} does not reach its thread"), Wrong::Little(v) => say!("{name} holds in only {} mm of thread", crate::kit::fmt(v, 1)) } }
}
#[derive(Clone, Debug, Default)]
pub struct Found { pub empty: Vec<Empty>, pub stacks: Vec<Stack> }

/// Everything a look needs, away from the window.
pub struct Look { pub a: Asm, pub known: Known, pub norms: Norms, pub style: Style, pub own: Vec<(Vec3, &'static str)> }
impl Look { pub fn run(&self) -> Found { let f = self.a.field(&self.known); Found { empty: f.empty(&self.norms, &self.style, &self.own), stacks: f.stacks(&self.norms) } } }

impl Asm { pub fn norm_in<'n>(&self, c: CompId, l: &'n Norms) -> Option<&'n Norm> { if let Of::Part(p) = self.doc.of(c) { l.get(p) } else { None } } }

impl Field<'_> {
    // ---- empty holes ----
    /// Whether round faces go all around the axis there. The end of a slot and the inside of a corner do not.
    fn closed(&self, r: &Turned, all: &[Turned]) -> bool {
        let mut seen = [false; 36];
        for q in all.iter().filter(|q| q.hollow && q.comp == r.comp && !q.cone && (q.dhi - r.dhi).abs() < 1e-3 && q.lo < r.hi - 1e-6 && q.hi > r.lo + 1e-6) {
            let s = &self.a.pieces[q.piece].is().shown.seen;
            let Sits::Cylinder { o, axis, .. } = s.faces[q.face].sits else { continue };
            let x = axis.any_perp().unwrap_or(Vec3::X);
            let y = axis.cross(x);
            for t in s.mesh.triangles_of(q.face as u32) {
                let a = t.map(|p| { let d = p - o; d.dot(y).atan2(d.dot(x)).to_degrees() });
                // from the first corner to the others, on the short way
                let by = |b: f64| (b - a[0] + 540.0).rem_euclid(360.0) - 180.0;
                let (lo, hi) = (by(a[1]).min(by(a[2])).min(0.0), by(a[1]).max(by(a[2])).max(0.0));
                for (i, s) in seen.iter_mut().enumerate() { let m = (i as f64 * 10.0 + 5.0 - (a[0] + lo)).rem_euclid(360.0); if m <= hi - lo { *s = true; } }
            }
        }
        seen.iter().filter(|s| **s).count() >= 35
    }
    /// All holes with nothing in them, and what belongs there. `own` are kinds that were chosen by hand, by the place where the hole opens.
    pub fn empty(&self, norms: &Norms, style: &Style, own: &[(Vec3, &'static str)]) -> Vec<Empty> {
        let f = self.up_to(AIR);
        let is_norm = |c: CompId| self.a.norm_in(c, norms).is_some();
        let (mut seen, mut out) = (HashSet::new(), vec![]);
        for r in self.rounds.iter().filter(|r| r.hollow) {
            if seen.contains(&(r.piece, r.face)) || is_norm(r.comp) { continue; }
            let x = Axis { o: r.o, z: up(r.z) };
            let all = f.on_axis(&x);
            // on one line there may be several holes one behind the other. The longest comes first, so that it is not told in pieces.
            let mut runs: Vec<(Aim, Vec<Seg>)> = vec![];
            for q in all.iter().filter(|q| q.hollow && !is_norm(q.comp)) {
                seen.insert((q.piece, q.face));
                // a cone alone is no hole for a screw, but one with a pipe thread tells what it is for
                if q.cone && !f.piped(q) { continue; }
                let aim = Aim { piece: q.piece, face: q.face, axis: x };
                let s = f.hole(&aim);
                if !s.is_empty() { runs.push((aim, s)); }
            }
            let ends = |s: &[Seg]| (s[0].hi, s[s.len() - 1].lo);
            runs.sort_by(|a, b| { let l = |s: &[Seg]| { let (h, l) = ends(s); h - l }; l(&b.1).total_cmp(&l(&a.1)) });
            let mut done: Vec<(f64, f64)> = vec![];
            for (aim, s) in runs {
                let (hi, lo) = ends(&s);
                if done.iter().any(|d| lo < d.0 - 1e-6 && hi > d.1 + 1e-6) { continue; }
                done.push((hi, lo));
                if all.iter().any(|q| !q.hollow && q.hi.min(hi) - q.lo.max(lo) > 0.3) || !s.iter().filter(|s| !s.of.cone).all(|s| self.closed(&s.of, &all)) { continue; }
                out.extend(f.proposal(&aim, style, own, &is_norm));
            }
        }
        out
    }
    /// What goes into a hole that nobody pointed at: from which side, and which kind.
    fn proposal(&self, aim: &Aim, style: &Style, own: &[(Vec3, &'static str)], is_norm: &dyn Fn(CompId) -> bool) -> Option<Empty> {
        let mut best: Option<(f64, Aim, Vec<Seg>)> = None;
        for z in [aim.axis.z, -aim.axis.z] {
            let aim = Aim { axis: Axis { z, ..aim.axis }, ..*aim };
            let segs = self.hole(&aim);
            let mut round: Vec<&Seg> = segs.iter().filter(|s| !s.of.cone).collect();
            if round.is_empty() { round = segs.iter().filter(|s| self.piped(&s.of)).collect(); }
            let (Some(first), Some(last)) = (round.first(), round.last()) else { continue };
            // it has to be open there, with room for the way in
            let least = round.iter().map(|s| s.d).fold(f64::INFINITY, f64::min);
            let top = segs[0].hi;
            if [0.2, (1.2 * least).max(3.0)].iter().any(|h| self.filled(aim.axis.o + z * (top + h))) { continue; }
            let wide = |s: &Seg, d: f64| s.of.cone && s.of.dlo.max(s.of.dhi) > 1.6 * d;
            let mut n = if first.d > last.d + 0.05 { 2.0 } else if last.d > first.d + 0.05 { -2.0 } else { 0.0 };
            if wide(&segs[0], least) { n += 3.0; }
            if wide(&segs[segs.len() - 1], least) { n -= 3.0; }
            // from above, where nothing else tells
            n += 0.4 * z.z + 0.2 * z.x - 0.1 * z.y;
            if best.as_ref().is_none_or(|b| n > b.0) { best = Some((n, aim, segs)); }
        }
        let (_, aim, segs) = best?;
        let mouth = aim.axis.o + aim.axis.z * segs[0].hi;
        let parts = segs.iter().map(|s| s.of.comp).filter(|c| !is_norm(*c)).collect::<BTreeSet<_>>().len();
        let by_hand = own.iter().find(|o| o.0.dist(mouth) < 0.01).map(|o| o.1);
        let (plan, known) = self.choose(&aim, style, by_hand, Some(parts));
        let least = segs.iter().filter(|s| !s.of.cone).map(|s| s.d).fold(f64::INFINITY, f64::min);
        // what no screw goes into is some other hole, and so are the many small ones of a circuit board
        if !known && by_hand.is_none() && (plan.is_err() || parts < 2 && least < 2.0) { return None; }
        let sure = parts > 1 || plan.as_ref().is_ok_and(|p| ["insert", "ball"].contains(&p.of));
        Some(Empty { aim, mouth, sure, plan })
    }
    /// Whether a face belongs to a hole with a pipe thread.
    fn piped(&self, r: &Turned) -> bool { self.made_for(r.piece, r.face).is_some_and(|k| app_doc::tables::pipe(k.1).is_some()) }
    /// The plan for a hole by what it looks like, and whether somebody said what the hole is for.
    pub fn choose(&self, aim: &Aim, style: &Style, by_hand: Option<&'static str>, parts: Option<usize>) -> (Result<Plan, Said>, bool) {
        let site = Site { a: self, aim: *aim, rounds: self.on_axis(&aim.axis), segs: self.hole(aim) };
        let known = site.known().is_some();
        if let Some(f) = by_hand { return (self.fit(aim, &style.choice(f)), known); }
        if !known {
            // a seat that is just as wide and as deep as a bearing
            for s in site.segs.iter().filter(|s| !s.of.cone) {
                let Ok(p) = self.fit(&Aim { piece: s.of.piece, face: s.of.face, ..*aim }, &style.choice("ball")) else { continue };
                if let Some(Make::Ball { b, w, .. }) = p.items[0].norm.make() && (s.of.hi - s.of.lo - b).abs() < 0.25 && (s.d - w).abs() < 0.1 { return (Ok(p), false); }
            }
        }
        let cone = site.segs.first().zip(site.neck(0)).is_some_and(|(s, n)| s.of.cone && s.of.dlo.max(s.of.dhi) > 1.6 * n.d);
        let plan = self.fit(aim, &style.choice(if cone { "iso10642" } else { style.head }));
        // with nothing on it yet a hole for an insert gets that alone
        if parts == Some(1) && plan.as_ref().is_ok_and(|p| p.items.iter().any(|i| i.norm.of == "insert")) { return (self.fit(aim, &style.choice("insert")), known); }
        (plan, known)
    }

    // ---- what is in already ----
    /// Every screw that is held in a hole, with what belongs to it.
    pub fn stacks(&self, norms: &Norms) -> Vec<Stack> {
        let mech = &self.a.doc.mech;
        // all standard parts with their place
        let all: Vec<(CompId, &Norm, Make, Vec3, Vec3)> = mech.components().iter().filter(|c| !self.a.doc.hidden(c.id)).filter_map(|c| { let n = self.a.norm_in(c.id, norms)?; let t = mech.world(c.id).transform(); Some((c.id, n, n.make()?, t.point(Vec3::ZERO), t.vector(Vec3::Z))) }).collect();
        let mut out = vec![];
        for (c, n, m, at, z) in &all {
            if !n.family().is_some_and(|f| f.group == Group::Screws) || matches!(m, Make::Set { .. } | Make::Rod { .. }) { continue; }
            let Some((q, _)) = m.thread() else { continue };
            let Some(end) = self.host(*c) else { continue };
            let t = self.a.stands(&self.a.pieces[end.0]);
            let form = self.a.pieces[end.0].is();
            let o = match form.shown.seen.faces[end.1].sits { Sits::Cylinder { o, .. } => o, Sits::Cone { tip, .. } => tip, _ => continue };
            let aim = Aim { piece: end.0, face: end.1, axis: Axis { o: t.point(o), z: *z } };
            let high = |p: Vec3| (p - aim.axis.o).dot(*z);
            let on = |p: Vec3, d: Vec3| { let v = p - aim.axis.o; d.cross(*z).norm() < 1e-3 && (v - *z * v.dot(*z)).norm() < TOUCH };
            if !on(*at, *z) { continue; }
            let (t0, len) = (high(*at), n.len.0.parse::<f64>().unwrap_or(0.0));
            let tip = t0 - len;
            // up to where the hole ends, also when the screw is too short by now. Two in one line, from both sides, each have their own.
            let two = all.iter().any(|q| q.0 != *c && q.1.family().is_some_and(|f| f.group == Group::Screws) && { let v = q.3 - aim.axis.o; q.4.cross(*z).norm() < 1e-3 && (v - *z * v.dot(*z)).norm() < TOUCH });
            let low = if two { tip } else { self.without([*c].into()).hole(&aim).last().map_or(tip, |s| s.lo.min(tip)) };
            let with: Vec<&(CompId, &Norm, Make, Vec3, Vec3)> = all.iter().filter(|q| q.0 != *c && matches!(q.2, Make::Washer { .. } | Make::Nut { .. } | Make::Lock { .. } | Make::Square { .. } | Make::Insert { .. }) && on(q.3, q.4) && (low - 4.0..=t0 + 0.05).contains(&high(q.3))).collect();
            let mine: BTreeSet<CompId> = with.iter().map(|q| q.0).chain([*c]).collect();
            let f = self.without(mine);
            let nut = with.iter().find(|q| matches!(q.2, Make::Nut { .. } | Make::Lock { .. } | Make::Square { .. }));
            let ask = Choice { norm: (*n).clone(), len, auto: true, washer: with.iter().any(|q| matches!(q.2, Make::Washer { .. })), nut: nut.and_then(|q| Some(q.1.family()?.id)) };
            let have: Vec<(&Norm, f64)> = with.iter().map(|q| (q.1, high(q.3))).chain([(*n, t0)]).collect();
            let same = |p: &Plan| p.items.len() == have.len() && p.items.iter().all(|i| self.height(i, &aim.axis).is_some_and(|h| have.iter().any(|q| q.0.of == i.norm.of && q.0.size == i.norm.size && (i.norm.of == "insert" || matches!(q.0.make(), Some(Make::Washer { .. } | Make::Nut { .. } | Make::Lock { .. } | Make::Square { .. })) || q.0.len == i.norm.len) && (q.1 - h).abs() < 0.06)));
            let plans: Vec<Plan> = [f.up_to(AIR), f.clone()].iter().filter_map(|f| f.fit(&aim, &ask).ok()).collect();
            let fits = plans.iter().any(same);
            let plan = plans.iter().find(|p| same(p)).or(plans.first()).cloned();
            let mut wrong = None;
            if !fits {
                let site = Site { a: &f, aim, rounds: vec![], segs: f.hole(&aim) };
                let w = site.way(0, t0, q, 0.0);
                let brass = with.iter().find_map(|p| if let Make::Insert { h, .. } = p.2 { Some((high(p.3), high(p.3) - h)) } else { None });
                let thread = brass.or_else(|| w.grips.as_ref().map(|g| (g.0, g.1)));
                if let Some(p) = nut { let h = match p.2 { Make::Nut { h, .. } | Make::Lock { h, .. } | Make::Square { h, .. } => h, _ => 0.0 }; if tip > high(p.3) - h + 0.05 { wrong = Some(Wrong::Nut); } }
                else if w.blind && tip < w.end - 0.1 { wrong = Some(Wrong::Long(w.end - tip)); }
                else if let Some((hi, lo)) = thread {
                    let have = hi.min(t0) - tip.max(lo);
                    if have <= 0.0 { wrong = Some(Wrong::Thread); } else if have < (0.8 * q.d).min(0.9 * (hi - lo)) { wrong = Some(Wrong::Little(have)); }
                }
            }
            let of = |c: CompId| (c, self.a.doc.of(c).clone());
            out.push(Stack { screw: *c, all: [*c].into_iter().chain(with.iter().map(|q| q.0)).map(of).collect(), plan, fits, wrong });
        }
        out
    }
    /// The round face that a standard part is held at.
    fn host(&self, c: CompId) -> Option<(usize, usize)> {
        self.a.doc.mech.joints_of(c).filter(|j| j.b.on == c && j.kind == Kind::Rigid).find_map(|j| {
            let g = &self.a.doc.grips.get(&j.id.number())?[0];
            let p = self.a.pieces.iter().find(|p| p.comp == j.a.on)?;
            let (body, What::Face(face)) = found(&p.form, g)? else { return None };
            Some((self.a.pieces.iter().position(|p| p.comp == j.a.on && p.body == body)?, face))
        })
    }
    fn height(&self, i: &Item, x: &Axis) -> Option<f64> {
        let p = self.a.pieces.get(i.end.piece)?;
        let q = places(p.is(), What::Face(i.end.face)).into_iter().find(|q| q.n == i.end.spot)?;
        let t = self.a.stands(p);
        Some((t.point(q.at) + t.vector(q.z) * i.lift - x.o).dot(x.z))
    }

    // ---- where there is no hole yet ----
    /// What a line goes through on its way against `z`, the first thing first. Heights are counted from `o`.
    fn layers(&self, o: Vec3, z: Vec3) -> Vec<Layer> {
        let mut out = vec![];
        for (i, b, back) in self.boxes.iter() {
            let high = app_stage::corners(*b).map(|p| (p - o).dot(z)).into_iter().fold(f64::NEG_INFINITY, f64::max) + 1.0;
            let (mut from, d) = (back.point(o + z * high), back.vector(-z));
            let (mesh, mut at, mut open) = (&self.a.pieces[*i].is().shown.seen.mesh, high, None);
            for _ in 0..64 {
                let Some(h) = mesh.ray(Ray { o: from, d }, None) else { break };
                at -= h.t;
                if h.normal.dot(d) < 0.0 { open = Some((at, h.face as usize)); } else if let Some((hi, face)) = open.take() && hi - at > 1e-4 { out.push(Layer { piece: *i, hi, lo: at, face }); }
                from = h.p + d * 1e-4;
                at -= 1e-4;
            }
        }
        out.sort_by(|a, b| b.hi.total_cmp(&a.hi));
        out
    }
    /// What it takes to screw parts together at a place of a flat face where there is no hole: one hole in each, and the screw.
    pub fn bores(&self, at: Vec3, piece: usize, face: usize, style: &Style, ask: &Ask, no: &dyn Fn(usize) -> Option<Said>) -> Result<Vec<Bore>, Said> {
        let p = &self.a.pieces[piece];
        let Sits::Plane { n, .. } = p.is().shown.seen.faces.get(face).ok_or(say!("Point at a flat face"))?.sits else { return Err(say!("Point at a flat face")) };
        let t = self.a.stands(p);
        let z = t.vector(n);
        // the middle of where the two lie on each other, along the longest side
        let under = |o: Vec3| { let l = self.layers(o, z); let i = l.iter().position(|l| l.piece == piece && l.hi.abs() < TOUCH)?; l.iter().skip(i + 1).find(|q| (q.hi - l[i].lo).abs() < TOUCH && self.a.pieces[q.piece].comp != p.comp).copied() };
        let below = under(at).ok_or(say!("Nothing lies on the other side. Click where two parts touch."))?;
        let x = places(p.is(), What::Face(face)).first().map_or(Vec3::X, |q| t.vector(q.x));
        let y = z.cross(x);
        let span = |piece: usize, face: usize| { let q = &self.a.pieces[piece]; let t = self.a.stands(q); let mut b = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY]; for p in q.is().shown.seen.mesh.triangles_of(face as u32).flatten() { let p = t.point(p); let (u, v) = (p.dot(x), p.dot(y)); b = [b[0].min(u), b[1].max(u), b[2].min(v), b[3].max(v)]; } b };
        let (a, b) = (span(piece, face), span(below.piece, below.face));
        let mid = ((a[0].max(b[0]) + a[1].min(b[1])) / 2.0, (a[2].max(b[2]) + a[3].min(b[3])) / 2.0);
        let (mut u, mut v) = (at.dot(x) - mid.0, at.dot(y) - mid.1);
        if !ask.free {
            // to the middle where it is near, and otherwise to half millimetres from there
            for w in [&mut u, &mut v] { *w = if w.abs() < 1.5 { 0.0 } else { (*w * 2.0).round() / 2.0 }; }
        }
        let put = |u: f64, v: f64| x * (mid.0 + u) + y * (mid.1 + v) + z * at.dot(z);
        let first = put(u, v);
        let mut one = Err(Said::default());
        let thick = self.layers(first, z).iter().find(|l| l.piece == piece && l.hi.abs() < TOUCH).map_or(3.0, |l| l.hi - l.lo);
        // as thick as the plate, within what is usual
        for q in SCREWS.iter().rev().filter(|q| match ask.size { Some(s) => q.name == s, None => (3.0..=8.0).contains(&q.d) && q.d <= thick.clamp(3.0, 8.0) + 1e-6 }) {
            let r = self.bore(first, z, piece, q, style, ask, no);
            let ok = r.is_ok();
            // the first refusal is that of the size one would take
            if ok || one.as_ref().is_err_and(Said::is_empty) { one = r; }
            if ok { break; }
        }
        let one = one?;
        let mut l = vec![one];
        let more: &[(f64, f64)] = match ask.many { 2 => &[(-1.0, -1.0)], 4 => &[(-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)], _ => &[] };
        for (i, k) in more {
            let o = put(u * i, v * k);
            if l.iter().any(|b| b.o.dist(o) < 2.5 * l[0].q.d) { continue; }
            if let Ok(b) = self.bore(o, z, piece, l[0].q, style, ask, no) { l.push(b); }
        }
        Ok(l)
    }
    fn bore(&self, o: Vec3, z: Vec3, piece: usize, q: &'static Screw, style: &Style, ask: &Ask, no: &dyn Fn(usize) -> Option<Said>) -> Result<Bore, Said> {
        let all = self.layers(o, z);
        let comp = |i: usize| self.a.pieces[i].comp;
        let part = |i: usize| self.a.pieces[i].which.0;
        let from = all.iter().position(|l| l.piece == piece && l.hi.abs() < TOUCH).ok_or(say!("Something is in the way there"))?;
        if from > 0 && all[from - 1].lo < 3.0 * q.d { return Err(say!("Something is in the way there")); }
        let mut l = vec![all[from]];
        for q in &all[from + 1..] { let last = l[l.len() - 1]; if (q.hi - last.lo).abs() < TOUCH && comp(q.piece) != comp(last.piece) { l.push(*q); } }
        if l.len() < 2 { return Err(say!("Nothing lies on the other side. Click where two parts touch.")); }
        for l in &l { if let Some(e) = no(l.piece) { return Err(e); } }
        let deep = |l: &Layer| l.hi - l.lo;
        let twice = (0..l.len()).any(|i| (0..i).any(|k| part(l[i].piece) == part(l[k].piece)));
        // where the screw holds: the first part under the upper one that is thick enough for it
        let least = |h: Hold| match h { Hold::Insert => q.insert.map_or(f64::INFINITY, |i| i.1 + 1.8), Hold::Thread => 0.6 * q.d, _ => q.d };
        let holds = if ask.hold == Hold::Nut || twice && ask.hold == Hold::Auto { None } else { (1..l.len()).find(|i| deep(&l[*i]) >= least(ask.hold) - 1e-6) };
        if twice && matches!(ask.hold, Hold::Thread | Hold::Insert) { return Err(say!("Both are the same part, so each gets the same holes. Use a nut.")); }
        if holds.is_none() { match ask.hold { Hold::Insert => return Err(say!("Too thin for an insert {}", q.name)), Hold::Thread => return Err(say!("Too thin for a thread {}", q.name)), _ => {} } }
        if let Some(i) = holds { l.truncate(i + 1); }
        let f = family(if style.head == "iso10642" || ask.sunk && style.head != "iso4762" { "iso10642" } else { style.head }).ok_or(say!("There is no such part"))?;
        let m = f.make(q.name).ok_or_else(|| say!("There is no {} {}", Said::known(f.name).inside(), q.name))?;
        let (head, wide, sink) = match m { Make::Sunk { .. } => (Head::Cone, q.cone, (q.cone - q.clear) / 2.0), Make::Cap { .. } if ask.sunk => (Head::Sunk, q.sunk.0, q.sunk.1), Make::Cap { .. } => (Head::None, q.head.0, 0.0), Make::Button { w, .. } => (Head::None, w, 0.0), Make::Hex { s, .. } => (Head::None, s * 1.155, 0.0), _ => return Err(say!("There is no such part")) };
        if sink > deep(&l[0]) - (0.25 * q.d).max(0.6) { return Err(say!("Too thin to sink the head of an {}", q.name)); }
        // enough material all around
        let ring = |r: f64| (0..8).map(move |i| { let a = f64::from(i) * std::f64::consts::FRAC_PI_4; let x = z.any_perp().unwrap_or(Vec3::X); o + (x * a.cos() + z.cross(x) * a.sin()) * r });
        let edge = || say!("Too near to an edge for an {}", q.name);
        for p in ring(wide.max(q.clear) / 2.0 + 0.3) { if !self.layers(p, z).first().is_some_and(|k| k.piece == piece && k.hi.abs() < TOUCH) { let l = self.layers(p, z); return Err(if l.first().is_some_and(|k| k.hi > TOUCH) && l.iter().any(|k| k.piece == piece && k.hi.abs() < TOUCH) && l[0].lo > 3.0 * q.d { continue } else { edge() }); } }
        for p in ring(q.clear / 2.0 + 0.3 * q.d) { let k = self.layers(p, z); if !l.iter().enumerate().all(|(i, w)| k.iter().any(|k| k.piece == w.piece && (k.hi - w.hi).abs() < TOUCH && ((k.lo - w.lo).abs() < TOUCH || holds == Some(i) && w.hi - k.lo > least(ask.hold)))) { return Err(edge()); } }
        let last = l[l.len() - 1];
        let nut = if holds.is_none() { family(style.nut).filter(|f| f.make(q.name).is_some()).or(family("iso4032")) } else { None };
        if let Some(f) = nut {
            let (s, h) = match f.make(q.name) { Some(Make::Nut { s, h, .. } | Make::Lock { s, h, .. } | Make::Square { s, h, .. }) => (s, h), _ => (q.nut.0, q.nut.1) };
            for p in ring(s * 0.58) { let k = self.layers(p, z); if !k.iter().any(|k| k.piece == last.piece && (k.lo - last.lo).abs() < TOUCH) || k.iter().any(|k| k.hi < last.lo - TOUCH && k.hi > last.lo - h - 3.0 * q.pitch) { return Err(say!("No room for a nut {} on the other side", q.name)); } }
        }
        let cuts: Vec<Cut> = l.iter().enumerate().map(|(i, w)| {
            let more = all.iter().any(|k| k.lo < w.lo - TOUCH && part(k.piece) == part(w.piece) && comp(k.piece) == comp(w.piece));
            let whole = more.then_some(deep(w));
            let (fit, h) = match (holds == Some(i), ask.hold) {
                (false, _) => (Fit::Clear, whole),
                (true, Hold::Insert) => (Fit::Insert, q.insert.map(|i| i.1 + 1.0)),
                (true, _) => { let h = ((1.5 * q.d + 3.0 * q.pitch) * 2.0).ceil() / 2.0; (Fit::Thread, if deep(w) > h + 0.3 * q.tap + 0.8 { Some(h) } else { whole }) }
            };
            Cut { piece: w.piece, face: w.face, fit, head: if i == 0 { head.clone() } else { Head::None }, h, at: o + z * w.hi }
        }).collect();
        // about so long: what is put in later is measured again in the holes
        let through = l.iter().take(holds.unwrap_or(l.len())).map(deep).sum::<f64>() - if matches!(m, Make::Cap { .. }) { sink } else { 0.0 };
        let need = through + match holds { Some(i) => deep(&l[i]).min(1.5 * q.d), None => q.nut.1 + 2.0 * q.pitch };
        let len = f.length_from(q.name, need).unwrap_or(need);
        let norm = |f: &app_doc::norms::Family, len: f64| Norm { size: q.name.into(), len: len.into(), ..Norm::new(f) };
        let mut show = vec![(norm(f, len), o - z * if matches!(m, Make::Cap { .. }) { sink } else { 0.0 }, z)];
        if let Some(f) = nut { show.push((norm(f, 0.0), o + z * last.lo, -z)); }
        let (name, size) = (Said::known(f.name), q.name);
        let say = match (holds, ask.hold) { (None, _) => nut.map_or_else(|| say!("{name} {size} with a nut"), |f| say!("{name} {size} with a {nut}", nut = Said::known(f.name).inside())), (_, Hold::Insert) => say!("{name} {size} into an insert"), _ => say!("{name} {size} into a thread") };
        Ok(Bore { cuts, o, z, q, show, say })
    }
}

/// Which way a line looks when nobody stands anywhere: up, or else to the right.
fn up(z: Vec3) -> Vec3 { let k = z.z * 100.0 + z.x * 10.0 + z.y; if k < 0.0 { -z } else { z } }

#[derive(Clone, Copy, Debug)]
struct Layer { piece: usize, hi: f64, lo: f64, /** The face at its upper end. */ face: usize }

/// What holds the screw where it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Hold { #[default] Auto, Thread, Insert, Nut }
/// How to drill where there is no hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask { /** None: as the plate is thick. */ pub size: Option<&'static str>, pub hold: Hold, pub sunk: bool, /** One, two across from each other, or four. */ pub many: u8, /** Just where the pointer is. */ pub free: bool }
impl Default for Ask { fn default() -> Self { Self { size: None, hold: Hold::Auto, sunk: false, many: 1, free: false } } }
/// A hole in one part, at a flat face of it.
#[derive(Clone, Debug)]
pub struct Cut { pub piece: usize, pub face: usize, pub fit: Fit, pub head: Head, pub h: Option<f64>, pub at: Vec3 }
/// Holes on one line through all parts there, and what goes in.
#[derive(Clone, Debug)]
pub struct Bore { pub cuts: Vec<Cut>, pub o: Vec3, pub z: Vec3, pub q: &'static Screw, pub show: Vec<(Norm, Vec3, Vec3)>, pub say: Said }

/// What is known of the fasteners of an assembly. It is looked at again beside the window after every change.
#[derive(Default)]
pub struct Fast {
    pub empty: Vec<Empty>, pub stacks: Vec<Stack>,
    /// Everything has been looked at since the last change.
    pub done: bool,
    pub want: bool, pub busy: bool,
    /// A part got another shape since the last look: what was right before follows it.
    pub shaped: bool,
    /// Screws that were just what their holes asked for, with all that belongs to them.
    pub right: HashMap<CompId, Vec<(CompId, Of)>>,
    /// Lines on which holes were drilled just now: the screws go in as soon as the parts are built.
    pub then: Vec<Axis>,
}
impl Fast { pub fn again(&mut self) { (self.want, self.done) = (true, false); } }
