//! The appearance of a face, a body or a component: chosen here once, and the same on the stage, in a picture and in a file for others.
//! What is said of a face counts before what is said of its body, and that before what is said of the component.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::picture::{Sheet, full_name, surfaces};
use crate::view::right::{COLORS, frame, title};
use crate::work::{Sel, Work, swatch_of};
use app_doc::app_joint::CompId;
use app_doc::assembly::Of;
use app_doc::pic::Wear;
use app_doc::tables::{Material, material};
use app_doc::{Body as Name, Face, Part};
use app_engine::Solid;
use app_stage::{Item, Mode, Skins, Surface};
use app_ui::el::{Put, row};
use app_ui::geom::Color;
use std::sync::Arc;

/// What an appearance goes on.
#[derive(Clone, Debug, PartialEq)]
pub enum On { Faces(Vec<Face>), Bodies(Vec<Name>), Comps(Vec<CompId>), /** Single bodies of components. */ In(Vec<(CompId, Name)>) }

// ---- on the stage ----

/// How an appearance shows on the stage. It has no room around it that a metal could mirror, so a metal keeps more of its own colour there.
pub fn on_stage(w: Wear, under: Surface) -> Surface {
    let light = |c: [u8; 3], k: f32| c.map(|v| f32::from(v) / 255.0 * k);
    match w {
        Wear::Paint(c) => Surface { color: light(c, 1.0), metal: 0.0, rough: under.rough.max(0.45) },
        Wear::Coat(c) => { let (rgb, metal, rough) = c.seen(); Surface { color: light(rgb, 1.0 - 0.13 * metal), metal: metal * 0.62, rough: rough.max(0.06) } }
    }
}
/// The faces of a body that have an appearance of their own, by their numbers.
pub fn faces_of(p: &Part, s: &Solid) -> Vec<(u32, Wear)> { if p.faces.is_empty() { vec![] } else { s.faces.iter().enumerate().filter_map(|(i, f)| Some((i as u32, *p.faces.get(f)?))).collect() } }
/// The same for the stage.
pub fn skins(l: &[(u32, Wear)], under: Surface) -> Option<Arc<Skins>> {
    let mut of = vec![None; l.iter().map(|f| f.0 as usize + 1).max()?];
    for (f, w) in l { of[*f as usize] = Some(on_stage(*w, under)); }
    Skins::new(of)
}
/// One looks through what is clear, but not where it is cut open: there the cut has to show.
pub fn see_through(i: &mut Item, w: Wear, cut: bool) { if matches!(i.mode, Mode::Normal | Mode::Glass) { i.mode = if !cut && w.clear() { Mode::Glass } else { Mode::Normal }; } }

impl Work {
    /// Puts right which bodies one looks through.
    pub fn clear_ones(&mut self) {
        let cut = self.cut.open;
        let l: Vec<Wear> = match &self.asm { Some(a) => a.pieces.iter().map(|p| a.seen_as(p)).collect(), None => self.shown.iter().map(|s| crate::work::shows(&self.part, s.solid.id)).collect() };
        for (i, w) in self.scene.items.iter_mut().zip(l) { see_through(i, w, cut); }
    }
}

// ---- choosing it ----

impl App {
    /// What is picked and can have an appearance. A part with one body has it for all of it.
    pub fn wears(&self) -> Option<On> {
        let w = self.work()?;
        if let Some(a) = &w.asm {
            // a group stands for all that is in it
            let all = a.doc.mech.all_in(a.comps());
            let l: Vec<CompId> = a.pieces.iter().map(|p| p.comp).filter(|c| all.contains(c)).collect();
            let mut out: Vec<CompId> = vec![];
            for c in l { if !out.contains(&c) { out.push(c); } }
            return (!out.is_empty()).then_some(On::Comps(out));
        }
        if w.sel.is_empty() { return if let [s] = &w.shown[..] { Some(On::Bodies(vec![s.solid.id])) } else { None }; }
        let faces: Option<Vec<Face>> = w.sel.iter().map(|p| if let Sel::Face(f) = &p.what { Some(*f) } else { None }).collect();
        let bodies = || w.sel.iter().map(|p| if let Sel::Body(b) = &p.what { Some(*b) } else { None }).collect::<Option<Vec<Name>>>();
        faces.map(On::Faces).or_else(|| bodies().map(On::Bodies))
    }
    /// What is said of it now, where all of it is the same.
    pub fn worn(&self, on: &On) -> Option<Wear> {
        let w = self.work()?;
        let mut l: Vec<Option<Wear>> = match (on, &w.asm) {
            (On::Faces(l), _) => l.iter().map(|f| w.part.faces.get(f).copied()).collect(),
            (On::Bodies(l), _) => l.iter().map(|b| w.part.look(*b).wear()).collect(),
            (On::Comps(l), Some(a)) => l.iter().map(|c| a.doc.comp(*c).wear()).collect(),
            (On::In(l), Some(a)) => l.iter().map(|(c, b)| a.doc.comp(*c).bodies.get(b).copied()).collect(),
            _ => return None,
        };
        l.dedup();
        if let [one] = l[..] { one } else { None }
    }
    /// Changes the design. What was once chosen for a picture alone makes room, so that the picture shows the same.
    pub fn wear_on(&mut self, on: &On, to: Option<Wear>) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        w.past.begin(&w.mark());
        if let Some(a) = &w.asm {
            // a component of several bodies leaves those alone that have something of their own, unless nothing would be left
            let keeps = |c: CompId| { let own: Vec<bool> = a.pieces.iter().filter(|p| p.comp == c).map(|p| a.own(p)).collect(); own.contains(&true) && own.contains(&false) };
            let list: Vec<(u32, Option<Name>, bool)> = match on { On::Comps(l) => l.iter().map(|c| (c.number(), None, keeps(*c))).collect(), On::In(l) => l.iter().map(|(c, b)| (c.number(), (a.pieces.iter().filter(|p| p.comp == *c).count() > 1).then_some(*b), false)).collect(), _ => return };
            let there: Vec<(u32, u32)> = a.pieces.iter().filter(|p| list.iter().any(|l| l.0 == p.comp.number() && l.1.is_none_or(|b| b == p.is().shown.solid.id))).map(|p| (p.comp.number(), p.body as u32)).collect();
            w.part.pic.bodies.retain(|b, _| !there.contains(&(b.step, b.piece)));
            self.asm_edit(|d| {
                for (c, body, keep) in &list {
                    let Some(q) = d.comps.get_mut(c) else { continue };
                    match (body, to) {
                        (Some(b), Some(w)) => { q.bodies.insert(*b, w); }
                        (Some(b), None) => { q.bodies.remove(b); }
                        (None, _) => { q.set_wear(to); q.keep = to.is_some() && *keep; q.bodies.clear(); }
                    }
                }
                Ok(())
            });
        } else {
            self.alter(|p| match on {
                On::Faces(l) => for f in l { p.set_face(*f, to); p.pic.faces.remove(f); },
                On::Bodies(l) => for b in l { p.set_wear(*b, to); p.pic.bodies.remove(b); },
                _ => {}
            });
            if let Some(w) = self.work_mut() { w.dress(t); w.paint(t, true); }
        }
        self.dirty = true;
    }
    /// The appearance of what is picked.
    pub fn wear(&mut self, to: Option<Wear>) { if let Some(on) = self.wears() { self.wear_on(&on, to); } }

    /// The sheet with all of them, for what is picked.
    pub fn open_wear(&mut self) {
        (self.menu, self.ring) = (None, None);
        self.dirty = true;
        if self.page().is_some() { return; }
        self.close_stock();
        if self.wears().is_none() { self.tell(if self.asm().is_some() { say!("Pick a component first, then choose its appearance") } else { say!("Pick a face or a body first, then choose its appearance") }, None); return; }
        (self.wearing, self.right) = (self.here, true);
        self.bare(true);
        self.sized();
    }
    pub fn close_wear(&mut self) -> bool { self.dirty = true; let on = self.wearing.is_some(); if on { self.bare(false); self.wearing = None; } on }
    fn bare(&mut self, on: bool) { let (t, id) = (self.t, self.wearing); if let Some(w) = self.works.iter_mut().find(|w| Some(w.id) == id) { w.bare = on; w.paint(t, false); } }
    /// The sheet goes when there is nothing any more that it could be about.
    pub fn wear_tick(&mut self) {
        if self.wearing.is_none() { return; }
        let other = self.work().is_none_or(|w| Some(w.id) != self.wearing || w.drawing() || w.tool.is_some() || w.asm.as_ref().is_some_and(|a| a.joining.is_some()));
        if other || self.page().is_some() || self.paper().is_some() || self.test().is_some() || self.laid().is_some() || self.prints().is_some() || self.mills().is_some() || self.differs().is_some() || self.wears().is_none() { self.close_wear(); }
    }
}

// ---- in the window ----

pub fn dot(w: Wear) -> Color { let [r, g, b] = w.rgb().map(|v| f32::from(v) / 255.0); Color([r, g, b, 1.0]) }
pub fn name(w: Wear) -> Said { match w { Wear::Coat(c) => full_name(c), Wear::Paint(c) => { let h = app_doc::pic::hex(c); COLORS.iter().find(|k| k.1 == h).map_or_else(|| Said::name(h.to_uppercase()), |k| k.0.clone()) } } }
/// The line that says what it looks like and opens the sheet.
pub fn line_of(t: T, now: Option<Wear>, plain: impl Into<Said>, under: Option<Color>) -> El {
    row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Appearance"), body(), t.ink2)).kid(select(t, "wear", now.map(dot).or(under), now.map_or_else(|| plain.into(), name), 30.0, |a, _| a.open_wear()).max_w(172.0))
}
/// The same for what is picked.
pub fn line_now(v: &V<'_>) -> Option<El> {
    let (w, on) = (v.a.work()?, v.a.wears()?);
    let under = match &on { On::Bodies(l) => l.first().map(|b| swatch_of(&w.part, *b)), On::Faces(l) => l.first().and_then(|f| w.find_face(f)).map(|(b, _)| swatch_of(&w.part, w.shown[b].solid.id)), _ => None };
    Some(line_of(v.t, v.a.worn(&on), plain(&on), under))
}
fn plain(on: &On) -> Said { match on { On::Faces(_) => say!("Like its body"), On::Bodies(_) => say!("As the material"), On::Comps(_) | On::In(_) => say!("As its part") } }

/// Everything a face, a body or a component can look like.
pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let (w, on) = (a.work()?, a.wears()?);
    a.wearing.filter(|h| *h == w.id)?;
    let now = a.worn(&on);
    let mut e = section(t, true);
    let (called, say) = match &on {
        On::Faces(l) => {
            if let [f] = l[..] && w.shown.len() > 1 && let Some((b, _)) = w.find_face(&f) {
                let b = w.shown[b].solid.id;
                e = e.kid(seg(t, "wear-whole", true, vec![(None, say!("This face"), true, nothing()), (None, say!("Whole body"), false, act(move |a| a.pick(Sel::Body(b), false)))]).margin(0.0, 0.0, 10.0, 0.0));
            }
            (if let [f] = &l[..] { crate::about::face_name(w, f).large() } else { say!("{n} face|{n} faces", n = l.len()) }, say!("Click other faces to go on with them"))
        }
        On::Bodies(l) => (if let [b] = l[..] { if w.shown.len() == 1 { Said::name(w.part.name.clone()) } else { w.body_name(b) } } else { say!("{n} body|{n} bodies", n = l.len()) }, if w.sel.is_empty() { say!("Click a face to give it its own") } else { say!("Its faces can have their own") }),
        On::Comps(l) => (match (&w.asm.as_ref()?.sel[..], &l[..]) { ([crate::asm::On::Comp(c)], _) | (_, [c]) => a.asm()?.name(*c), _ => say!("{n} component|{n} components", n = l.len()) }, say!("Its part itself stays as it is")),
        On::In(_) => return None,
    };
    // what stays different, and how to change that
    if let On::Bodies(l) = &on {
        let own: Vec<Face> = w.shown.iter().filter(|s| l.contains(&s.solid.id)).flat_map(|s| s.solid.faces.iter().filter(|f| w.part.faces.contains_key(f)).copied()).collect();
        let n = own.len();
        if n > 0 { e = e.kid(differs(t, say!("{n} face has its own|{n} faces have their own"), say!("Clear"), act(move |a| a.wear_on(&On::Faces(own.clone()), None)))); }
    }
    if let (On::Comps(l), Some(q)) = (&on, &w.asm) && let [c] = l[..] && now.is_some() {
        let n = q.pieces.iter().filter(|p| p.comp == c && q.own(p)).count();
        let keep = q.doc.comp(c).keep;
        let set = move |on: bool| act(move |a: &mut App| { a.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&c.number()) { q.keep = on; } Ok(()) }); });
        if n > 0 && matches!(q.doc.comp(c).of, Of::Part(_) | Of::Assembly(_)) { e = e.kid(if keep { differs(t, say!("{n} body keeps its own|{n} bodies keep their own"), say!("Replace"), set(false)) } else { differs(t, say!("It covers their own"), say!("Bring back"), set(true)) }); }
    }
    // of one material: what it really gets comes first
    let mut of: Vec<&'static Material> = match (&on, &w.asm) {
        (On::Faces(l), _) => l.iter().filter_map(|f| w.find_face(f)).map(|(b, _)| material(w.part.material_of(w.shown[b].solid.id))).collect(),
        (On::Bodies(l), _) => l.iter().map(|b| material(w.part.material_of(*b))).collect(),
        (On::Comps(l), Some(q)) => q.pieces.iter().filter(|p| l.contains(&p.comp)).map(|p| material(&p.is().material)).collect(),
        _ => vec![],
    };
    of.dedup_by_key(|m| m.id);
    let fits = if let [m] = of[..] { Some(m).filter(|m| m.known()) } else { None };
    let e = e.kid(surfaces(v, now, &Sheet { plain: plain(&on), paints: true, fits, set: App::wear }));
    Some(frame(t, "wear", vec![title(t, None, &called, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.close_wear(); })).grow(1.0)))))
}
fn differs(t: T, say: impl ecad_say::Say, does: impl ecad_say::Say, go: Act) -> El { row().min_h(30.0).gap(8.0).justify(Put::Between).margin(0.0, 0.0, 4.0, 0.0).kid(line(say, size(14.0), t.ink3)).kid(link(t, does, go)) }

