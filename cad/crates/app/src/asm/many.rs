//! Rows, circles and mirrored copies of components in the window. A pattern is there at once, made as it is most likely meant, and the panel at
//! the right changes it while the stage shows what comes of it. The rules behind it are in `app_doc::many`.
use ecad_say::{Said, say, word};
use super::joining::{What, found, places, taken_name};
use super::nums::{ANum, n};
use super::{Asm, On};
use crate::app::App;
use crate::kit::*;
use crate::num::How;
use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::right::title;
use crate::view::stage::tag;
use app_doc::app_joint::{CompId, Taken};
use app_doc::assembly::{Grip, Of};
use app_doc::many::{Axis, Glass, Holes, Many, Ring, Rows, Same, Way, three, vec};
use app_doc::names::Face;
use app_doc::steps::Pick;
use app_ui::el::{col, icon, row};
use app_ui::geom::{Pt, pt};
use kern_math::{Aabb3, Vec3};
use kern_occt::show::Sits;
use std::collections::{BTreeMap, BTreeSet};

/// What the next click on the stage is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want { /** The part that is repeated, or mirrored. */ Seed { glass: bool }, /** The line of a pattern, its first or its second one. */ Line(u32, u8) }

/// So near a dot has to be clicked, in points.
const NEAR: f32 = 12.0;
const AXES: [(&str, Vec3); 3] = [("X", Vec3::X), ("Y", Vec3::Y), ("Z", Vec3::Z)];

pub fn sign(m: &Many) -> &'static str { match m.way { Way::Rows(_) => "pattern", Way::Ring(_) => "circlepattern", Way::Holes(_) => "hole", Way::Glass(_) => "mirror" } }

impl Asm {
    pub fn many(&self) -> Option<&Many> { if let [On::Many(id)] = self.sel[..] { self.doc.many(id) } else { None } }
    /// The originals and the copies of a pattern.
    pub fn all_of(&self, id: u32) -> Vec<CompId> { self.doc.many(id).map_or(vec![], |m| m.of.iter().map(|c| CompId::new(*c)).chain(m.copies().map(|c| c.1)).collect()) }
    /// The box around some components.
    fn around(&self, l: &[CompId]) -> Aabb3 { l.iter().fold(Aabb3::EMPTY, |b, c| b.union(self.bounds(Some(*c)))) }
    /// What stands around them: the part that holds them, or all others.
    /// The part that holds these: by a joint, or else because they stand on it or in it.
    fn holder(&self, of: &[CompId]) -> CompId {
        let on = self.doc.stands_on(of);
        if on != CompId::GROUND && !of.contains(&on) { return on; }
        let (b, near) = (self.around(of), Vec3::new(0.5, 0.5, 0.5));
        let meets = |o: &Aabb3| (0..3).all(|k| { let f = |v: Vec3| [v.x, v.y, v.z][k]; f(o.min) <= f(b.max + near) && f(o.max) >= f(b.min - near) });
        self.doc.mech.components().iter().filter(|c| c.holder.is_none() && !of.iter().any(|o| self.doc.mech.is_in(*o, c.id)) && self.doc.copy_of(c.id).is_none())
            .map(|c| (c.id, self.bounds(Some(c.id)))).filter(|q| !q.1.is_empty() && meets(&q.1) && q.1.size().norm() > b.size().norm()).max_by(|a, b| a.1.size().norm().total_cmp(&b.1.size().norm())).map_or(on, |q| q.0)
    }
    fn beside(&self, of: &[CompId]) -> Aabb3 {
        let on = self.holder(of);
        if !of.contains(&on) && on != CompId::GROUND { let b = self.bounds(Some(on)); if !b.is_empty() { return b; } }
        self.doc.mech.components().iter().filter(|c| c.holder.is_none() && !of.iter().any(|o| self.doc.mech.is_in(*o, c.id)) && self.doc.copy_of(c.id).is_none_or(|q| !of.contains(&q.2))).fold(Aabb3::EMPTY, |b, c| b.union(self.bounds(Some(c.id))))
    }

    /// All holes that were made together with the one that these sit in, and that one itself.
    fn holes_of(&self, of: &[CompId]) -> Option<Holes> {
        let on = self.doc.stands_on(of);
        if of.contains(&on) { return None; }
        for j in self.doc.mech.joints() {
            let c = if j.a.on == on && of.contains(&j.b.on) { j.a } else if j.b.on == on && of.contains(&j.a.on) { j.b } else { continue };
            let z = c.z.normalized()?;
            for (i, p) in self.pieces.iter().enumerate().filter(|p| p.1.comp == on) {
                let f = p.is();
                for (k, s) in f.shown.seen.faces.iter().enumerate() {
                    let Sits::Cylinder { o, axis, .. } = s.sits else { continue };
                    let (o, axis) = (p.local.point(o), p.local.direction(axis));
                    let off = c.at - o;
                    if !s.hollow || axis.cross(z).norm() > 1e-6 || (off - axis * off.dot(axis)).norm() > 1e-3 { continue; }
                    let Some(name) = f.shown.solid.faces.get(k) else { continue };
                    let h = self.holes(i, *name)?;
                    if !h.at.is_empty() { return Some(h); }
                }
            }
        }
        None
    }
    /// The same from the face of one hole on.
    fn holes(&self, piece: usize, name: Face) -> Option<Holes> {
        let p = self.pieces.get(piece)?;
        let f = p.is();
        let tall = |i: usize| places(f, What::Face(i)).first().map(|q| (p.local.point(q.at), p.local.direction(q.z)));
        let wide = |i: usize| if let Sits::Cylinder { r, .. } = f.shown.seen.faces[i].sits { Some(r).filter(|_| f.shown.seen.faces[i].hollow) } else { None };
        let first = f.shown.solid.faces.iter().position(|q| *q == name)?;
        let (r, (o, z)) = (wide(first)?, tall(first)?);
        let grip = |n: Face| Some(Grip { body: Some(f.shown.solid.id), on: Some(Pick::Face(n)), spot: 0, inner: p.path.clone() });
        let one = |at: Vec3, z: Vec3| Axis { on: p.comp.number(), at: three(at), z: three(z), ..Axis::default() };
        let mut at: BTreeMap<u32, Axis> = BTreeMap::new();
        let mut had = vec![(o, z)];
        for (i, q) in f.shown.solid.faces.iter().enumerate().filter(|q| q.1.step == name.step && *q.1 != name) {
            if wide(i).is_none_or(|w| (w - r).abs() > 1e-4) { continue; }
            let Some((a, u)) = tall(i) else { continue };
            // a hole may have several faces, and one that goes through two walls is one hole
            if had.iter().any(|(b, v)| u.cross(*v).norm() < 1e-6 && { let d = a - *b; (d - u * d.dot(u)).norm() < 1e-3 }) { continue; }
            had.push((a, u));
            // its name says which one it is, also when others are added or go
            at.insert((q.number() as u32).max(1), one(a, u));
        }
        Some(Holes { a: Axis { of: p.comp.number(), grip: grip(name), say: "the holes".into(), ..one(o, z) }, at })
    }
    /// Holes in which one of these is already, however it came there.
    fn taken(&self, of: &[CompId], h: &Holes) -> Vec<u32> {
        let (Some(c), m) = (of.first(), Many { way: Way::Holes(h.clone()), of: of.iter().map(|c| c.number()).collect(), ..Many::default() }) else { return vec![] };
        let like = self.doc.comp(*c).of;
        let own = self.doc.mech.world(*c).at;
        let others: Vec<Vec3> = self.doc.mech.components().iter().filter(|q| !of.contains(&q.id) && self.doc.comp(q.id).of == like && like != Of::Group).map(|q| self.doc.mech.world(q.id).at).collect();
        self.doc.moves(&m).into_iter().filter(|(_, t)| others.iter().any(|o| o.dist(t.point(own)) < 0.05)).map(|q| q.0).collect()
    }

    /// How these are most likely meant to be repeated, and which places stay empty.
    fn guess_way(&self, of: &[CompId]) -> (Way, Vec<u32>) {
        if let Some(h) = self.holes_of(of) { let out = self.taken(of, &h); if out.len() < h.at.len() { return (Way::Holes(h), out); } }
        if let Some(a) = self.round_beside(of) { return (Way::Ring(Ring { a, ..Ring::default() }), vec![]); }
        (Way::Rows(self.guess_rows(of)), vec![])
    }
    /// The axis of something round that these stand on, off its middle.
    fn round_beside(&self, of: &[CompId]) -> Option<Axis> {
        let on = self.holder(of);
        if of.contains(&on) || on == CompId::GROUND { return None; }
        let (mid, size) = (self.around(of).center(), self.bounds(Some(on)).size());
        let to = self.doc.mech.world(on).transform();
        let mut best: Option<(f64, Vec3, Vec3)> = None;
        for p in self.pieces.iter().filter(|p| p.comp == on) {
            for s in &p.is().shown.seen.faces { if let Sits::Cylinder { o, axis, r } = s.sits && !s.hollow && best.is_none_or(|b| r > b.0) { best = Some((r, p.local.point(o), p.local.direction(axis))); } }
        }
        let (r, o, z) = best?;
        let (o, z) = (to.point(o), to.direction(z));
        let d = mid - o;
        let off = (d - z * d.dot(z)).norm();
        // round all over, not only a round corner of something long
        let wide = [size.x, size.y, size.z].into_iter().fold(0.0, f64::max);
        (off > 0.15 * r && r > 0.3 * wide && r <= 0.75 * wide).then(|| Axis { say: "a round part".into(), ..Axis::new(o, z) })
    }
    fn guess_rows(&self, of: &[CompId]) -> Rows {
        let (own, rest) = (self.around(of), self.beside(of));
        let (s, mid) = (own.size(), own.center());
        // where there is the most room
        let ways = [(Vec3::X, s.x, rest.max.x - mid.x, mid.x - rest.min.x, rest.size().x), (Vec3::Y, s.y, rest.max.y - mid.y, mid.y - rest.min.y, rest.size().y)];
        let (z, size, up, down, _) = if rest.is_empty() { ways[0] } else { ways[usize::from(ways[1].4 > ways[0].4 * 1.01)] };
        let step = |v: f64| { let k = if v < 10.0 { 1.0 } else { 5.0 }; (v / k).ceil() * k };
        let gap = step(size * 1.25);
        let other = |z: Vec3| if z.x > 0.5 { (Vec3::Y, step(s.y * 1.25)) } else { (Vec3::X, step(s.x * 1.25)) };
        let (b, gap2) = other(z);
        Rows { a: Axis { say: String::new(), ..Axis::new(mid, z) }, n: 3, gap: if !rest.is_empty() && down > up { -gap } else { gap }, b: Axis::new(mid, b), m: 1, gap2 }
    }
    /// The plane through the middle of what they stand on, across the way in which they are furthest from it.
    fn guess_glass(&self, of: &[CompId]) -> Glass {
        let (own, rest) = (self.around(of), self.beside(of));
        if rest.is_empty() { return Glass { a: Axis { say: "beside it".into(), ..Axis::new(own.center() + Vec3::X * (own.size().x * 0.5 + 5.0), Vec3::X) }, ..Glass::default() }; }
        let (d, h) = (own.center() - rest.center(), rest.size() * 0.5);
        let far = [d.x.abs() / h.x.max(1e-6), d.y.abs() / h.y.max(1e-6), d.z.abs() / h.z.max(1e-6) * 0.7];
        let k = (0..3).max_by(|a, b| far[*a].total_cmp(&far[*b]).then(b.cmp(a))).unwrap_or(0);
        Glass { a: self.main_plane(of, AXES[k].1), ..Glass::default() }
    }
    /// The middle of what they stand on. Where that runs through them, the side of them that looks away from it: a copy never begins inside its original.
    fn main_plane(&self, of: &[CompId], z: Vec3) -> Axis {
        let (own, rest) = (self.around(of), self.beside(of));
        let (mid, half) = (own.center(), (own.size() * 0.5).dot(Vec3::new(z.x.abs(), z.y.abs(), z.z.abs())));
        let at = if rest.is_empty() { mid } else { rest.center() };
        let d = (mid - at).dot(z);
        if d.abs() > half - 1e-6 { return Axis::new(at, z); }
        Axis::new(mid + z * if d < -1e-6 { -half } else { half }, z)
    }
    /// A line of a pattern along one of the main directions.
    fn main_line(&self, m: &Many, slot: u8, z: Vec3) -> Axis {
        let of: Vec<CompId> = m.of.iter().map(|c| CompId::new(*c)).collect();
        let at = match m.way { Way::Glass(_) => return self.main_plane(&of, z), Way::Ring(_) => { let b = self.beside(&of); if b.is_empty() { Vec3::ZERO } else { b.center() } } _ => { let _ = slot; self.around(&of).center() } };
        Axis::new(at, z)
    }

    /// Lines that were taken from a face or an edge go with it when its part changes. New holes get a copy too.
    pub fn regrip_manys(&mut self) -> bool {
        let mut new = vec![];
        for m in &self.doc.manys {
            if let Way::Holes(h) = &m.way {
                let Some(name) = h.a.grip.as_ref().and_then(|g| if let Some(Pick::Face(f)) = &g.on { Some(*f) } else { None }) else { continue };
                let way = h.a.grip.as_ref().map_or(&[][..], |g| &g.inner);
                let Some(now) = self.pieces.iter().enumerate().filter(|p| p.1.comp.number() == h.a.of && p.1.path == way).find_map(|p| self.holes(p.0, name)) else { continue };
                // it is told from the part itself, wherever the pattern looks at it from
                let on = CompId::new(h.a.on);
                let to = Holes { a: now.a.seen(&self.doc, on), at: now.at.into_iter().map(|(k, a)| (k, a.seen(&self.doc, on))).collect() };
                if !same_line(&to.a, &h.a) || to.at.len() != h.at.len() || !to.at.iter().zip(&h.at).all(|(a, b)| a.0 == b.0 && same_line(a.1, b.1)) { new.push((m.id, Way::Holes(to))); }
                continue;
            }
            let mut way = m.way.clone();
            let mut any = false;
            for x in way.lines() {
                let (Some(g), Some(was)) = (x.grip.clone(), x.seat) else { continue };
                let Some(p) = self.pieces.iter().find(|p| p.comp.number() == x.of && p.path == g.inner) else { continue };
                let Some(q) = found(&p.form, &g).and_then(|(b, w)| places(&p.form[b], w).into_iter().find(|q| q.n == g.spot)) else { continue };
                let (at, z) = (p.local.point(q.at), p.local.direction(q.z));
                let now = [at.x, at.y, at.z, z.x, z.y, z.z];
                if now.iter().zip(&was).all(|(a, b)| (a - b).abs() < 1e-9) { continue; }
                *x = Axis { on: x.of, at: three(at), z: three(z), seat: Some(now), ..x.clone() }.seen(&self.doc, CompId::new(x.on));
                any = true;
            }
            if any { new.push((m.id, way)); }
        }
        let any = !new.is_empty();
        for (id, w) in new { if let Some(m) = self.doc.many_mut(id) { m.way = w; } }
        any
    }
}
fn same_line(a: &Axis, b: &Axis) -> bool { a.on == b.on && a.at.iter().chain(&a.z).zip(b.at.iter().chain(&b.z)).all(|(a, b)| (a - b).abs() < 1e-9) }

impl App {
    /// The tools of the bar: what is picked is repeated, or the next click says what.
    pub fn repeat_start(&mut self, glass: bool) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        self.asm_halt();
        let Some(a) = self.asm() else { self.tell(say!("Copies of a whole part belong into an assembly"), Some((say!("New assembly"), act(|a| { let with = a.work().filter(|w| w.asm.is_none() && !w.shown.is_empty()).map(|w| w.id); a.new_assembly(with); })))); return };
        if a.want == Some(Want::Seed { glass }) { self.asm_escape(); return; }
        if a.pieces.is_empty() { self.tell(say!("Insert a part first"), None); return; }
        let ids = a.comps();
        self.close_norms();
        self.close_fasten();
        self.note_used(if glass { "mirror" } else { "pattern" });
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.apart, a.apart_to, a.explode, a.cables.making) = (None, false, 0.0, 0.0, false, None); }
        if ids.is_empty() { if let Some(a) = self.asm_mut() { a.sel.clear(); a.want = Some(Want::Seed { glass }); } self.dirty = true; return; }
        self.repeat(&ids, glass);
    }
    pub fn repeat(&mut self, ids: &[CompId], glass: bool) {
        if !self.shapes_ready() { self.tell(say!("The parts are still being built"), None); return; }
        let with = self.goes_with(ids);
        let ids = &[ids, &with[..]].concat();
        let Some(a) = self.asm_mut() else { return };
        a.want = None;
        let of = a.doc.heads(ids);
        let (way, out) = if glass { (Way::Glass(a.guess_glass(&of)), vec![]) } else { a.guess_way(&of) };
        let say = match &way { Way::Holes(_) => Some(say!("{} in each of the holes that were made together", if of.len() == 1 { say!("One") } else { say!("The same") })), _ => None };
        let Some(id) = self.asm_edit(|d| { let id = d.repeat(&of, way); if let Some(m) = d.many_mut(id) { m.out = out; } Ok(id) }) else { return };
        self.right = true;
        self.sized();
        self.asm_pick(Some(On::Many(id)), false);
        let names: Vec<Said> = with.iter().filter_map(|c| Some(self.asm()?.name(*c))).collect();
        if !names.is_empty() { self.tell(&match &names[..] { [one] => say!("With {one}, which sits on the same screw"), _ => say!("With these, which sit on the same screw: {}", Said::join(names, ", ")) }, None); }
        else if let Some(s) = say { self.tell(&s, None); }
        if let Some(w) = self.work_mut() && w.own_view { w.fit(false); }
    }
    /// Washers and nuts that sit on the same screw as the one that is picked, on the same axis.
    fn goes_with(&self, ids: &[CompId]) -> Vec<CompId> {
        use app_doc::norms::Group;
        let ([c], Some(a)) = (ids, self.asm()) else { return vec![] };
        let kind = |c: CompId| self.norm_of(c).and_then(|n| n.family()).map(|f| f.group);
        if kind(*c) != Some(Group::Screws) { return vec![]; }
        let own = a.doc.mech.world(*c);
        let (z, b) = (own.dir(Vec3::Z), a.bounds(Some(*c)));
        let near = b.size().norm() * 0.75;
        a.doc.mech.components().iter().map(|q| q.id).filter(|q| q != c && matches!(kind(*q), Some(Group::Nuts | Group::Washers)) && a.doc.copy_of(*q).is_none() && {
            let w = a.doc.mech.world(*q);
            let d = w.at - own.at;
            w.dir(Vec3::Z).cross(z).norm() < 1e-6 && (d - z * d.dot(z)).norm() < 1e-3 && a.bounds(Some(*q)).center().dist(b.center()) < near
        }).collect()
    }
    pub fn many_edit(&mut self, id: u32, f: impl FnOnce(&mut Many)) { self.asm_glide(|d| { f(d.many_mut(id).ok_or(say!("This pattern is not there any more"))?); Ok(()) }); }
    /// Another way to repeat the same. The numbers that both have stay.
    fn many_way(&mut self, id: u32, to: u8) {
        let Some(a) = self.asm() else { return };
        let Some(m) = a.doc.many(id) else { return };
        let of: Vec<CompId> = m.of.iter().map(|c| CompId::new(*c)).collect();
        let n = m.way.count().clamp(2, 100) as u32;
        let (way, out) = match to {
            0 => (Way::Rows(Rows { n, ..a.guess_rows(&of) }), vec![]),
            1 => (Way::Ring(Ring { a: a.round_beside(&of).unwrap_or_else(|| a.main_line(&Many { way: Way::Ring(Ring::default()), ..m.clone() }, 0, Vec3::Z)), n: n.max(3), ..Ring::default() }), vec![]),
            _ => match a.holes_of(&of) { Some(h) => { let out = a.taken(&of, &h); (Way::Holes(h), out) } None => { self.tell(say!("It sits in no hole that was made together with others. Join it to one first"), None); return; } },
        };
        // it is called after what it is, as long as nobody gave it a name
        let (was, own) = (m.name.clone(), a.doc.many_name(&of, &m.way));
        let base = |s: &str| s.split(" (").next().unwrap_or_default().to_string();
        let name = if base(&was) == base(&own) { a.doc.many_name(&of, &way) } else { was };
        self.many_edit(id, |m| (m.way, m.out, m.name) = (way, out, name));
    }
    fn many_line(&mut self, id: u32, slot: u8, z: Vec3) {
        let Some(a) = self.asm() else { return };
        let Some(m) = a.doc.many(id) else { return };
        let line = a.main_line(m, slot, z);
        self.many_put(id, slot, line);
    }
    fn many_put(&mut self, id: u32, slot: u8, line: Axis) {
        self.asm_glide(|d| {
            let on = CompId::new(d.many(id).ok_or(say!("This pattern is not there any more"))?.way.axis().on);
            let line = line.seen(d, on);
            if let Some(x) = d.many_mut(id).and_then(|m| m.way.lines().into_iter().nth(slot as usize)) { *x = line; }
            Ok(())
        });
    }
    /// The next click says along or around what.
    fn many_aim(&mut self, id: u32, slot: u8) { if let Some(a) = self.asm_mut() { let w = Some(Want::Line(id, slot)); a.want = if a.want == w { None } else { w }; } self.dirty = true; }

    /// The place of a pattern under the pointer: which one, and whether it is empty.
    pub fn dot_under(&self, p: Pt) -> Option<(u32, bool)> {
        let w = self.work()?;
        let a = w.asm.as_ref()?;
        if a.want.is_some() || a.apart > 0.0 || a.play.is_some() { return None; }
        let m = a.many()?;
        dots(a, m).into_iter().map(|(no, at)| (no, w.seen_at(at))).filter(|q| (q.1 - p).x.hypot((q.1 - p).y) < NEAR).min_by(|x, y| { let f = |q: Pt| (q - p).x.hypot((q - p).y); f(x.1).total_cmp(&f(y.1)) }).map(|q| (q.0, m.out.contains(&q.0)))
    }
    pub fn many_hover(&mut self, p: Pt) -> bool {
        let Some(a) = self.asm() else { return false };
        if a.want.is_none() && self.dot_under(p).is_none() { if a.many().is_some() { self.dirty = true; } return false; }
        if matches!(a.want, Some(Want::Seed { .. })) { return false; }
        let t = self.t;
        let hot = self.place_under(p).map(|q| q.0);
        if let Some(w) = self.work_mut() { if let Some(a) = &mut w.asm { a.hot = None; a.line = hot.filter(|_| a.want.is_some()); } w.paint_asm(t, false); w.moved = true; }
        self.dirty = true;
        true
    }
    pub fn many_click(&mut self, p: Pt) -> bool {
        let Some(a) = self.asm() else { return false };
        match a.want {
            None => { let Some((no, _)) = self.dot_under(p) else { return false }; let Some(id) = a.many().map(|m| m.id) else { return false }; self.asm_edit(|d| { d.leave_out(id, no); Ok(()) }); true }
            Some(Want::Seed { glass }) => {
                let Some((c, ..)) = self.work().and_then(|w| w.comp_under(p)) else { return true };
                let c = a.shown_as(c);
                self.repeat(&[c], glass);
                true
            }
            Some(Want::Line(id, slot)) => {
                let Some((h, _)) = self.place_under(p) else { return true };
                let Some(m) = a.doc.many(id) else { return true };
                let flat = matches!(h.at.from, Taken::Flat);
                if matches!(m.way, Way::Glass(_)) && !flat { self.tell(say!("A mirror is a plane: click a flat face"), None); return true; }
                if h.at.from == Taken::Point { self.tell(say!("A corner has no direction. Click an edge, a hole or a face"), None); return true; }
                let (at, z) = (h.at.at, h.at.z);
                let line = Axis { on: h.at.on.number(), at: three(at), z: three(z), of: h.at.on.number(), seat: h.grip.on.is_some().then_some([at.x, at.y, at.z, z.x, z.y, z.z]), grip: Some(h.grip).filter(|g| g.on.is_some()), say: format!("{} of {}", taken_name(&h.at.from).english(), a.name(h.at.on).english()) };
                if let Some(a) = self.asm_mut() { (a.want, a.line) = (None, None); }
                self.many_put(id, slot, line);
                true
            }
        }
    }
    /// The same part instead of a mirrored one, turned over at one of its own middle planes, or a real mirrored one again.
    fn many_same(&mut self, id: u32, c: CompId, how: Option<usize>) {
        let Some(a) = self.asm() else { return };
        let to = how.map(|k| { let w = a.doc.mech.world(c); let mid = w.inverse().point(a.bounds(Some(c)).center()); Same { at: three(mid), z: three(AXES[k % 3].1) } });
        self.many_edit(id, |m| if let Way::Glass(g) = &mut m.way { match to { Some(s) => { g.same.insert(c.number(), s); } None => { g.same.remove(&c.number()); } } });
    }
    fn many_end(&mut self, id: u32, keep: bool) {
        let Some((name, n)) = self.asm().and_then(|a| a.doc.many(id)).map(|m| (m.name.clone(), m.copies().count())) else { return };
        if self.asm_edit(|d| { d.end_many(id, keep); Ok(()) }).is_none() { return; }
        self.tell_done(&if keep { say!("{name} is gone, its copy stands by itself|{name} is gone, its {n} copies stand by themselves", n = n) } else { say!("Deleted: {name}, with {}", say!("{n} copy|{n} copies", n = n)) });
    }
    pub fn many_delete(&mut self, id: u32) { self.many_end(id, false); }
    pub fn many_menu(&mut self, id: u32) {
        self.asm_pick(Some(On::Many(id)), false);
        let l = vec![entry(Some("text"), say!("Rename"), act(move |a| { a.left = true; a.sized(); a.rename(crate::app::Named::Many(id)); })).key("F2"), divider(),
            entry(Some("copy"), say!("Keep the copies without it"), act(move |a| a.many_end(id, true))).hint(say!("Each is a part of its own then")), entry(Some("trash"), say!("Delete"), act(move |a| a.many_end(id, false))).key("Del").hint(say!("With all copies, the original stays"))];
        let at = self.pointer;
        self.menu_at(at, l);
    }
    pub fn copy_free(&mut self, c: CompId) { let name = self.asm().map_or(Said::default(), |a| a.name(c)); if self.asm_edit(|d| { d.let_go(c); Ok(()) }).is_some() { self.tell_done(&say!("{name} stands by itself now")); } }
}

/// Where the dots stand that switch single copies: in the middle of each.
fn dots(a: &Asm, m: &Many) -> Vec<(u32, Vec3)> {
    let of: Vec<CompId> = m.of.iter().map(|c| CompId::new(*c)).collect();
    let mid = a.around(&of).center();
    a.doc.moves(m).into_iter().take(400).map(|(no, t)| (no, t.point(mid))).collect()
}

pub fn overlay(v: &mut V<'_>, plate: &mut Plate) -> bool {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return false };
    let Some(q) = &w.asm else { return false };
    if let Some(Want::Line(..)) = q.want && let Some(h) = &q.line && let Some(f) = q.doc.mech.connector_frame(&h.at) {
        let far = w.scene.bounds().size().norm().max(1.0) * 0.08;
        plate.line(vec![w.seen_at(f.origin() - f.z() * far), w.seen_at(f.origin() + f.z() * far)], 2.0, t.orange, false);
        plate.inks.push(Ink::Dot(w.seen_at(f.origin()), 5.0, t.orange));
        tag(v, plate, a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0), taken_name(&h.at.from).large());
    }
    let Some(m) = q.many() else { return false };
    if q.apart > 0.0 || q.play.is_some() { return true; }
    let size = w.scene.bounds().size().norm().max(1.0);
    let of: Vec<CompId> = m.of.iter().map(|c| CompId::new(*c)).collect();
    let mid = q.around(&of).center();
    let all = dots(q, m);
    let (o, z) = m.way.axis().world(&q.doc);
    match &m.way {
        Way::Ring(_) => {
            let c = o + z * (mid - o).dot(z);
            plate.line(vec![w.seen_at(c - z * size * 0.12), w.seen_at(c + z * size * 0.12)], 1.5, t.teal, true);
            let r = mid - c;
            let y = z.cross(r);
            plate.line((0..=60).map(|i| { let k = f64::from(i) / 60.0 * std::f64::consts::TAU; w.seen_at(c + r * k.cos() + y * k.sin()) }).collect(), 1.25, t.teal, true);
        }
        Way::Rows(r) => for (x, gap, n) in [(&r.a, r.gap, r.n), (&r.b, r.gap2, r.m)] { if n > 1 { let z = x.world(&q.doc).1; plate.line(vec![w.seen_at(mid), w.seen_at(mid + z * gap * f64::from(n - 1))], 1.5, t.teal, true); } },
        Way::Glass(_) => {
            // the plane, as large as what stands beside it
            let x = z.any_perp().unwrap_or(Vec3::X);
            let (y, k, c) = (z.cross(x), size * 0.22, mid - z * (mid - o).dot(z));
            plate.line([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().map(|(i, j)| w.seen_at(c + x * (k * i) + y * (k * j))).collect(), 1.5, t.teal, true);
        }
        Way::Holes(_) => {}
    }
    let under = a.at.and_then(|p| a.dot_under(p)).map(|q| q.0);
    plate.inks.push(Ink::Dot(w.seen_at(mid), 4.0, t.ink2));
    for (no, at) in &all {
        let (p, out, hot) = (w.seen_at(*at), m.out.contains(no), under == Some(*no));
        let c = if hot { t.orange } else if out { t.ink3 } else { t.blue };
        if out { plate.line((0..=16).map(|i| { let k = i as f32 / 16.0 * std::f32::consts::TAU; p + pt(5.5 * k.cos(), 5.5 * k.sin()) }).collect(), 2.0, c, false); } else { plate.inks.push(Ink::Dot(p, if hot { 7.0 } else { 5.5 }, c)); }
        if hot { tag(v, plate, p + pt(16.0, 18.0), if out { say!("Put one here again") } else { say!("Leave this one out") }); }
    }
    true
}

pub fn panel(v: &mut V<'_>, a: &Asm, id: u32) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(m) = a.doc.many(id) else { return (vec![], None) };
    let first = m.of.first().map_or(CompId::GROUND, |c| CompId::new(*c));
    let what = if m.of.len() == 1 { a.name(first) } else { say!("{n} component|{n} components", n = m.of.len()) };
    let here = m.copies().map(|c| c.0).collect::<BTreeSet<_>>().len() + 1;
    let glass = matches!(m.way, Way::Glass(_));
    let mut l = vec![title(t, Some(sign(m)), &m.name, Some(row().gap(5.0).kid(app_ui::el::text(if glass { say!("Mirrors") } else { say!("{here} ×") }, body()).ink(t.ink2)).kid(link(t, &what, act(move |a| a.asm_pick(Some(On::Comp(first)), false))).shrink(1.0))))];
    let num = |q: ANum| app.num(n(q), "panel", How::Plain);
    let want = |slot: u8| a.want == Some(Want::Line(id, slot));
    // a line: one of the main directions, or what was clicked
    let line_of = |x: &Axis, slot: u8, key: &'static str, name: &str| -> El {
        let z = x.world(&a.doc).1;
        let own = x.grip.is_some() || !x.say.is_empty();
        let mut list: Vec<_> = AXES.iter().map(|(s, d)| { let d = *d; (None, if glass { match *s { "X" => say!("Left right"), "Y" => say!("Front back"), _ => say!("Top down") } } else { Said::same(s) }, !own && !want(slot) && z.cross(d).norm() < 1e-6, act(move |a: &mut App| a.many_line(id, slot, d))) }).collect();
        if !glass { list.push((Some("axis"), say!("Pick"), own || want(slot), act(move |a: &mut App| a.many_aim(id, slot)))); }
        let mut e = col().kid(label(t, name)).kid(if glass { seg_words(t, key, list) } else { seg(t, key, true, list) });
        if glass { e = e.kid(btn(t, Some("plane"), if want(slot) { say!("Now click a flat face") } else { say!("Pick a face") }, Look::Plain, act(move |a| a.many_aim(id, slot))).margin(6.0, 0.0, 0.0, 0.0)); }
        if want(slot) { e = e.kid(para(if glass { say!("The copies are mirrored at the face that you click.") } else { say!("Click an edge, a hole, a round or a flat face on the stage.") }, small(), t.blue_ink).margin(4.0, 0.0, 0.0, 0.0)); }
        else if own { e = e.kid(para(Said::known(x.say.clone()).large(), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
        e
    };
    let mut e = section(t, true);
    if !glass {
        let is = |k: u8| matches!((&m.way, k), (Way::Rows(_), 0) | (Way::Ring(_), 1) | (Way::Holes(_), 2));
        let one = |k: u8, ic: &'static str, s: Said| (Some(ic), s, is(k), act(move |a: &mut App| a.many_way(id, k)));
        e = e.kid(seg(t, "many-way", true, vec![one(0, "pattern", say!("Row")), one(1, "circlepattern", say!("Circle")), one(2, "hole", say!("Holes"))]).margin(0.0, 0.0, 8.0, 0.0));
    }
    match &m.way {
        Way::Rows(r) => {
            e = e.kid(kv(t, say!("How many"), num(ANum::ManyN(id)))).kid(kv(t, say!("From one to the next"), row().gap(4.0).kid(ib_small(t, "flip", false, act(move |a| a.many_edit(id, |m| if let Way::Rows(r) = &mut m.way { r.gap = -r.gap; }))).id("many-flip").tip(say!("The other way"), "", "")).kid(num(ANum::ManyGap(id)))))
                .kid(line_of(&r.a, 0, "many-line", word!("Along")));
            l.push(e);
            let two = r.m > 1;
            e = section(t, false).kid(switch(t, say!("Rows side by side"), two, act(move |a| a.many_edit(id, |m| if let Way::Rows(r) = &mut m.way { r.m = if two { 1 } else { 2 }; }))).id("many-two"));
            if two { e = e.kid(kv(t, say!("How many rows"), num(ANum::ManyM(id)))).kid(kv(t, say!("From row to row"), row().gap(4.0).kid(ib_small(t, "flip", false, act(move |a| a.many_edit(id, |m| if let Way::Rows(r) = &mut m.way { r.gap2 = -r.gap2; }))).id("many-flip2").tip(say!("The other way"), "", "")).kid(num(ANum::ManyGap2(id))))).kid(line_of(&r.b, 1, "many-line2", word!("Along"))); }
        }
        Way::Ring(r) => {
            let turns = r.level.is_none();
            e = e.kid(kv(t, say!("How many"), num(ANum::ManyN(id)))).kid(kv(t, say!("Over"), num(ANum::ManyAngle(id))).tip(say!("Over"), "", say!("From the first to the last. 360° is once around"))).kid(line_of(&r.a, 0, "many-line", word!("Around")))
                .kid(switch(t, say!("They turn with the circle"), turns, act(move |a| { let mid = a.asm().map(|q| q.doc.mech.world(first).inverse().point(q.bounds(Some(first)).center())); a.many_edit(id, |m| if let Way::Ring(r) = &mut m.way { r.level = if turns { mid.map(three) } else { None }; }); })).id("many-turn").margin(6.0, 0.0, 0.0, 0.0));
        }
        Way::Holes(h) => e = e.kid(para(say!("One in each of {} that were made together in {}. When the part gets more of them, more come here.", say!("{n} hole|{n} holes", n = h.at.len() + 1), a.name(CompId::new(h.a.of))), body(), t.ink2).margin(10.0, 0.0, 0.0, 0.0)),
        Way::Glass(g) => {
            e = e.kid(line_of(&g.a, 0, "many-line", word!("Mirrored")));
            l.push(e);
            e = section(t, false).kid(head(t, say!("What stands there")));
            for (i, c) in m.of.iter().map(|c| CompId::new(*c)).enumerate().take(40) { e = e.kid(hand(v, a, id, c, g, i)); }
        }
    }
    l.push(e);
    let free = a.doc.mech.joints().iter().any(|j| j.on && j.kind.free() > 0 && a.doc.joint_of(j.id).is_some_and(|q| q.0 == id));
    let mut e = section(t, false);
    if free { let step = m.step; e = e.kid(switch(t, say!("All move together"), step, act(move |a| a.many_edit(id, |m| m.step = !step))).id("many-step").tip(say!("All move together"), "", say!("The joints of every copy do what those of the original do. Without it each moves by itself"))); }
    if !glass {
        let n = m.places().iter().filter(|p| m.out.contains(&p.0)).count();
        e = e.kid(if n == 0 { para(say!("Click a dot on the stage to leave that one out."), small(), t.ink3) } else { check(t, Mood::Plain, say!("{n} place is left empty|{n} places are left empty", n = n), Some(link(t, say!("Fill all"), act(move |a| a.many_edit(id, |m| m.out.clear()))))) });
    }
    if free || !glass { l.push(e); }
    let foot = row().gap(8.0).kid(btn(t, None, say!("Dissolve"), Look::Plain, act(move |a| a.many_end(id, true))).even().tip(say!("Dissolve"), "", say!("The pattern goes, and each copy is a part of its own"))).kid(btn(t, Some("trash"), say!("Delete"), Look::Plain, act(move |a| a.many_end(id, false))).even());
    (l, Some(foot))
}

/// What becomes of one component in the mirror, and why.
fn hand(v: &V<'_>, a: &Asm, id: u32, c: CompId, g: &Glass, i: usize) -> El {
    let t = v.t;
    let own = a.doc.comp(c);
    let (of, same) = (own.of.clone(), g.same.get(&c.number()));
    let shape = if let Of::Part(p) = of { v.a.shapes.done.get(&(p, own.row, !own.flip)) } else { None };
    let part = if let Of::Part(p) = of { v.a.works.iter().find(|w| w.id == p) } else { None };
    let turned = shape.is_some_and(|s| s.turn(own.only).is_some());
    let (say, real) = match (&of, part) {
        _ if same.is_some() => (say!("The same part, turned over"), false),
        (Of::Group, _) => (say!("Each part in it for itself"), false),
        (Of::Assembly(_), _) => (say!("Each part in it for itself"), true),
        (_, Some(w)) if w.part.is_norm().is_some() => (say!("The same standard part"), false),
        (_, Some(w)) if w.part.circuits().next().is_some() => (say!("The same board: nobody makes a mirrored one"), false),
        _ if own.flip => (say!("Mirrored twice, so the part itself"), false),
        _ if turned => (say!("The same part: it is its own mirror image"), false),
        _ if shape.is_none() => (say!("It is being mirrored"), false),
        _ => (say!("Mirrored. It is a part of its own to make"), true),
    };
    let mut e = col().pads(4.0, 0.0, 6.0, 0.0).kid(row().gap(8.0).min_h(26.0).kid(icon(if let Of::Part(p) | Of::Assembly(p) = of { v.a.sign_of(p) } else { "group" }, 18.0).ink(t.ink2)).kid(line(a.name(c), mid(), t.ink).grow(1.0))).kid(para(say, small(), t.ink3).margin(0.0, 0.0, 0.0, 26.0));
    if real || same.is_some() {
        let k = same.map(|s| AXES.iter().position(|x| x.1.dist(vec(s.z)) < 1e-9).unwrap_or(0));
        let mut r = row().gap(12.0).margin(2.0, 0.0, 0.0, 26.0).kid(link(t, if same.is_some() { say!("Mirror it for real") } else { say!("Use the same part") }, act(move |a| a.many_same(id, c, if k.is_some() { None } else { Some(0) }))).id(("many-same", i)));
        if let Some(k) = k { r = r.kid(link(t, say!("Turn it"), act(move |a| a.many_same(id, c, Some(k + 1)))).id(("many-turned", i))); }
        e = e.kid(r);
    }
    e
}

/// What the panel of a component says when it is a copy, or has copies.
pub fn about(t: T, a: &Asm, c: CompId) -> Option<El> {
    if let Some((id, no, of)) = a.doc.copy_of(c) {
        let m = a.doc.many(id)?;
        let (head_of, name) = (m.of.contains(&of.number()), m.name.clone());
        let mut e = section(t, true).kid(row().wrap().gap(5.0).kid(app_ui::el::text(say!("A copy of"), body()).ink(t.ink2)).kid(link(t, &a.name(of), act(move |a| a.asm_pick(Some(On::Comp(of)), false)))).kid(app_ui::el::text("in", body()).ink(t.ink2)).kid(link(t, &name, act(move |a| a.asm_pick(Some(On::Many(id)), false)))));
        if head_of { e = e.kid(row().gap(6.0).margin(8.0, 0.0, 0.0, 0.0).kid(btn(t, None, say!("Leave it out"), Look::Plain, act(move |a| { a.asm_edit(|d| { d.leave_out(id, no); Ok(()) }); a.asm_pick(Some(On::Many(id)), false); })).even()).kid(btn(t, None, say!("On its own"), Look::Plain, act(move |a| a.copy_free(c))).even().tip(say!("On its own"), "", say!("It leaves the pattern and becomes a part like any other")))); }
        return Some(e);
    }
    let l: Vec<(u32, String, &'static str)> = a.doc.repeats(c).map(|m| (m.id, m.name.clone(), sign(m))).collect();
    if l.is_empty() { return None; }
    Some(section(t, true).kid(label(t, say!("Repeated in"))).kid(row().wrap().gap(4.0).kids(l.into_iter().map(|(id, n, ic)| chip(t, Some(ic), &n, act(move |a| a.asm_pick(Some(On::Many(id)), false)))))))
}
/// Nothing was picked yet when the tool was taken.
pub fn asks(v: &V<'_>, glass: bool) -> El {
    let t = v.t;
    crate::view::right::frame(t, ("many-asks", glass), vec![title(t, Some(if glass { "mirror" } else { "pattern" }), if glass { say!("Mirror") } else { say!("Pattern") }, Some(para(if glass { say!("Click the part that you want on the other side too") } else { say!("Click the part that you want more of") }, body(), t.ink2))),
        section(t, true).kid(para(if glass { say!("For more than one, leave this, pick them with Shift + click, and take the tool again. Their joints come along.") } else { say!("In a row, around a circle, or one in each hole. For more than one, leave this, pick them with Shift + click, and take the tool again. Their joints come along.") }, small(), t.ink3))],
        Some(row().kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| { a.asm_escape(); })).grow(1.0))))
}
impl Asm {
    /// The pattern whose row in the list stands for a copy, as long as its copies do not show there.
    pub fn row_of(&self, c: CompId) -> Option<u32> { self.doc.copy_of(c).filter(|q| !self.open_many.contains(&q.0) || !self.doc.many(q.0).is_some_and(|m| m.of.contains(&q.2.number()))).map(|q| q.0) }
}
/// What stands above the stage while a click is waited for.
pub fn asked(a: &Asm, w: Want) -> &'static str {
    match w {
        Want::Seed { glass: true } => word!("Click the part to mirror"), Want::Seed { .. } => word!("Click the part that you want more of"),
        Want::Line(id, _) => match a.doc.many(id).map(|m| &m.way) { Some(Way::Glass(_)) => word!("Click the flat face to mirror at"), Some(Way::Ring(_)) => word!("Click what they go around: a hole, a round face or an edge"), _ => word!("Click an edge or a face that shows the way") },
    }
}
