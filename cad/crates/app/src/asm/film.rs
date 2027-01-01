//! Pictures and films of an assembly: which bodies stand in them, what they are made of, and how the joints move.
use ecad_say::{Said, say};
use app_ui::tongue::shown;
use super::Asm;
use crate::app::App;
use crate::kit::*;
use crate::picture::{Model, made_of};
use crate::theme::*;
use crate::view::V;
use crate::work::Work;
use app_doc::Body as Name;
use app_doc::app_joint::{CompId, Unit};
use app_doc::pic::Pic;
use app_doc::reel::{Drive, Scene};
use app_picture::motion::Motion;
use app_picture::reel::{Facts, Plan, scenes};
use app_stage::Surface;
use app_ui::el::{Put, Side, To, col, row};
use kern_math::Transform;
use std::sync::Arc;

/// A circuit board with all that is on it is one thing in a picture.
const BOARD: u32 = u32::MAX;
fn name(c: CompId, body: usize) -> Name { Name { step: c.number(), piece: body as u32 } }

impl Work {
    pub(crate) fn models_asm(&self) -> Vec<Model<'_>> {
        let Some(a) = &self.asm else { return vec![] };
        a.pieces.iter().enumerate().map(|(i, p)| {
            let (f, q) = (p.is(), self.scene.items.get(i));
            let (worn, own) = a.worn(p);
            Model { own, skins: f.faces.clone(), shown: &f.shown, name: name(p.comp, p.body), place: q.map_or(Transform::IDENTITY, |q| q.place), hide: f.hide || a.doc.hidden(p.comp) || q.is_some_and(|q| q.veil), stuff: made_of(worn, &f.material) }
        }).collect()
    }
    /// The boards that are parts, as they really look.
    /// `film`: joints move in it.
    pub(crate) fn boards_of(&self, film: bool) -> Vec<(Arc<app_stage::Mesh>, Transform, Surface, Option<Name>)> {
        let Some(a) = &self.asm else { return vec![] };
        self.drawn.iter().filter_map(|(i, r)| Some((a.pieces.get(*i)?.comp, self.scene.items.get(r.clone())?))).flat_map(|(c, l)| l.iter().map(move |q| (q.mesh.clone(), q.place, q.surface, Some(Name { step: c.number(), piece: BOARD }))))
            // a cable whose ends move against each other goes with none of them, and is made of pieces while they do
            .chain(a.cables.shown().filter(|(k, _)| !film || a.cables.runs.get(k).is_none_or(|r| !r.moves())).flat_map(|(k, r)| { let on = a.cables.runs.get(&k).filter(|r| !r.moves()).and_then(|_| a.doc.cables.get(&k)?.stops.first()).map(|s| Name { step: s.on, piece: BOARD }); self.scene.items.get(r).into_iter().flatten().map(move |q| (q.mesh.clone(), q.place, q.surface, on)) })).chain(if film { a.links() } else { vec![] }).collect()
    }
}

impl Asm {
    /// The body with this name in a picture.
    pub fn one_of(&self, n: &Name) -> Option<&super::Piece> { self.pieces.iter().find(|p| name(p.comp, p.body) == *n) }
    /// All bodies that show the same thing as this one, itself too.
    fn alike(&self, i: usize) -> Vec<Name> {
        let Some(p) = self.pieces.get(i) else { return vec![] };
        self.pieces.iter().filter(|q| (q.which, q.body) == (p.which, p.body)).map(|q| name(q.comp, q.body)).collect()
    }
    /// Its poses one after the other and back to the first, or for a single joint with two ends once there and back.
    pub fn shows(&self) -> (Vec<Drive>, f64) {
        let stays = |j: u32, k: u32| self.doc.mech.joint(app_doc::app_joint::JointId::new(j)).is_none_or(|q| !q.on || q.values().get(k as usize).is_none_or(|v| v.drive.is_some()));
        let mut out = vec![];
        let mut at = 0.0;
        let now = self.doc.pose("").at;
        let mut go = |to: &std::collections::BTreeMap<(u32, u32), f64>, was: &std::collections::BTreeMap<(u32, u32), f64>, secs: f64| {
            let l: Vec<Drive> = to.iter().filter(|(k, v)| !stays(k.0, k.1) && !self.follows(k.0, k.1) && was.get(k).is_none_or(|w| (*w - **v).abs() > 1e-6)).map(|((j, k), v)| Drive { joint: *j, value: *k, to: *v, from: at, until: at + secs }).collect();
            if !l.is_empty() { out.extend(l); at += secs; }
        };
        let p = &self.doc.poses;
        if p.len() > 1 {
            let mut was = &now;
            for q in p.iter().chain([&p[0]]) { go(&q.at, was, q.secs.max(0.3)); was = &q.at; }
        } else {
            // only where there is no doubt about what is meant
            let free: Vec<_> = self.doc.mech.joints().iter().filter(|j| j.on).flat_map(|j| j.values().iter().zip(j.kind.values()).enumerate().filter(|(_, (v, _))| v.drive.is_none()).map(move |(k, (v, u))| ((j.id.number(), k as u32), *v, u.0))).filter(|q| !self.follows(q.0.0, q.0.1)).collect();
            let [(k, v, unit)] = free[..] else { return (vec![], 0.0) };
            let to = match (v.lo, v.hi, unit) { (Some(l), Some(h), _) => if h - v.now >= v.now - l { h } else { l }, (None, None, Unit::Degrees) => v.now + 360.0, _ => return (vec![], 0.0) };
            let there = [(k, to)].into();
            go(&there, &now, 2.0);
            if v.lo.is_some() { go(&[(k, v.now)].into(), &there, 2.0); }
        }
        (out, at)
    }
    /// Another joint leads this number.
    fn follows(&self, j: u32, k: u32) -> bool { self.doc.mech.links().iter().any(|l| l.on && (l.to.joint.number(), u32::from(l.to.k)) == (j, k)) }
    /// What it takes to go to a pose in one scene.
    fn to_pose(&self, i: usize) -> Vec<Drive> {
        let Some(p) = self.doc.poses.get(i) else { return vec![] };
        let l = self.doc.mech.joints();
        p.at.iter().filter(|((j, k), _)| !self.follows(*j, *k) && l.iter().any(|q| q.id.number() == *j && q.on && q.values().get(*k as usize).is_some_and(|v| v.drive.is_none()))).map(|((j, k), v)| Drive { joint: *j, value: *k, to: *v, ..Drive::default() }).collect()
    }
}

impl App {
    /// The film or the picture of what is open, with its joints moving.
    pub fn plan_for(&self, pic: &Pic, facts: &Facts, size: (u32, u32)) -> Option<Plan> {
        let p = self.page()?;
        let Some((w, a)) = self.work().and_then(|w| Some((w, w.asm.as_ref()?))) else { return Some(Plan::new(&p.things, pic, facts, size)) };
        let all = scenes(pic, facts);
        if all.iter().all(|s| s.drives.is_empty()) { return Some(Plan::new(&p.things, pic, facts, size)); }
        let who: Vec<(Name, CompId)> = a.pieces.iter().map(|p| (name(p.comp, p.body), p.comp)).chain(w.drawn.iter().filter_map(|(i, _)| a.pieces.get(*i)).map(|p| (Name { step: p.comp.number(), piece: BOARD }, p.comp))).collect();
        Some(Plan::moving(&p.things, pic, facts, size, Arc::new(Motion::with(&a.doc.mech, &who, &all, &|stands| a.links_at(stands)))))
    }
    /// A click on the picture picks a body, the same one once more lets go of it.
    pub fn pic_pick_comp(&mut self, at: app_ui::geom::Pt) {
        let hit = self.work().and_then(|w| w.comp_under(at)).map(|(_, _, i)| i);
        let Some(a) = self.asm_mut() else { return };
        a.shot = if a.shot == hit { None } else { hit };
        self.right = true;
        self.dirty = true;
        self.sized();
    }
    /// The bodies whose surface is chosen now: the one that is picked, or all that are the same part.
    pub fn pic_these(&self) -> Option<Vec<Name>> {
        let (a, p) = (self.asm()?, self.page()?);
        let i = a.shot.filter(|i| *i < a.pieces.len())?;
        Some(if p.whole { vec![name(a.pieces[i].comp, a.pieces[i].body)] } else { a.alike(i) })
    }
    pub fn pic_let_go(&mut self) -> bool { self.dirty = true; self.asm_mut().is_some_and(|a| a.shot.take().is_some()) }
    fn scene_moves(&mut self, l: Vec<Drive>, long: Option<f64>) { self.reel_set(|s| { s.drives = l; if let Some(l) = long { s.long = l; } }); }
}

/// Which body it is, and whether all like it get the same.
pub fn body(v: &V<'_>) -> Option<(Said, Said, Option<El>)> {
    let (a, t) = (v.a, v.t);
    let (q, p) = (a.asm()?, a.page()?);
    let i = q.shot.filter(|i| *i < q.pieces.len())?;
    let n = q.alike(i).len();
    let f = q.pieces[i].is();
    let name = if f.name.is_empty() { q.name(q.pieces[i].comp) } else { f.name.clone() };
    let one = p.whole;
    let say = if n < 2 { say!("The surface goes on this part") } else if one { say!("Only this one of {n}") } else { say!("All {n} of them") };
    let pick = (n > 1).then(|| seg(t, "alike", true, [(say!("All alike"), false), (say!("Only this one"), true)].into_iter().map(|(n, k)| (None, n, one == k, act(move |a: &mut App| if let Some(p) = &mut a.page { p.whole = k; }))).collect()));
    Some((name, say, pick))
}

/// What the joints do in the scene that shows.
pub fn joints(v: &V<'_>, s: &Scene, i: usize) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let q = a.asm()?;
    if q.doc.mech.joints().iter().all(|j| j.kind.free() == 0) { return None; }
    let (all, long) = q.shows();
    let of = |i: usize| q.to_pose(i);
    let same = |a: &[Drive], b: &[Drive]| a.len() == b.len() && !a.is_empty() && a.iter().zip(b).all(|(a, b)| (a.joint, a.value, a.to) == (b.joint, b.value, b.to));
    let now = if s.drives.is_empty() { say!("Stand still") } else if let Some(p) = (0..q.doc.poses.len()).find(|i| same(&s.drives, &of(*i))) { say!("Go to {}", super::pose_name(&q.doc.poses[p].name)) } else if same(&s.drives, &all) { say!("Show how it moves") } else { say!("Move") };
    let mut e = col().kid(label(t, say!("The joints"))).kid(select(t, "scene-joints", None, &now, 34.0, move |a, k| {
        let Some(q) = a.asm() else { return };
        let (all, long) = q.shows();
        let mut l = vec![entry(None, say!("Stand still"), act(|a| a.scene_moves(vec![], None)))];
        for (i, p) in q.doc.poses.iter().enumerate() { let d = q.to_pose(i); if !d.is_empty() { l.push(entry(None, say!("Go to {}", super::pose_name(&p.name)), act(move |a| a.scene_moves(d.clone(), None)))); } }
        if !all.is_empty() { l.push(entry(None, say!("Show how it moves"), act(move |a| a.scene_moves(all.clone(), Some(long)))).hint(if q.doc.poses.len() > 1 { say!("All poses, and back") } else { say!("There and back") })); }
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }));
    if q.doc.poses.is_empty() { e = e.kid(para(if long > 0.0 { say!("More movements: keep poses in the assembly, and they are here too.") } else { say!("Keep poses in the assembly first, then a scene can go from one to the next.") }, small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    if let Some((_, why)) = a.page().and_then(|p| p.reel.plan.as_ref()).and_then(|p| p.trouble()).filter(|p| p.0 == i) { e = e.kid(row().align(Put::Start).margin(6.0, 0.0, 0.0, 0.0).kid(note(t, Mood::Warn, say!("It stands still here.").then(why.clone(), " "), vec![]))); }
    Some(e)
}
impl App {
    /// Nothing is on its way, pulled apart or covered: as it stands in a picture.
    pub fn asm_settle(&mut self) {
        self.asm_halt();
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        (a.glide, a.explode, a.apart, a.apart_to, a.joining, a.pull, a.list, a.shot) = (None, false, 0.0, 0.0, None, None, false, None);
        a.sel.clear();
        w.stand();
    }
}
impl App {
    /// What a film says about an assembly by itself.
    pub fn facts_asm(&self) -> Option<Facts> {
        let (w, a) = (self.work()?, self.asm()?);
        let s = a.bounds(None).size();
        let grams_all = a.mass(None).1;
        let (goes, goes_for) = a.shows();
        Some(Facts { name: w.part.name.clone(), size: if a.pieces.is_empty() { String::new() } else { shown(&say!("{} × {} × {} mm", fmt(s.x, 1), fmt(s.y, 1), fmt(s.z, 1))) }, made: if grams_all > 0.0 && a.open(None) == 0 { shown(&grams(grams_all)) } else { String::new() }, bodies: self.asm_lines().iter().map(|l| l.count).sum(), goes, goes_for })
    }
}
/// The lines around the body that is picked, where they show in the window.
pub fn rim(w: &Work) -> Vec<Vec<app_ui::geom::Pt>> {
    let Some((a, i)) = w.asm.as_ref().and_then(|a| Some((a, a.shot?))) else { return vec![] };
    let (Some(p), Some(q)) = (a.pieces.get(i), w.scene.items.get(i)) else { return vec![] };
    p.is().shown.seen.mesh.edges.iter().filter(|e| e.sharp).map(|e| e.pts.iter().map(|p| w.seen_at(q.place.point(*p))).collect()).collect()
}
