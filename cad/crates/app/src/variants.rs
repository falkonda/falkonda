//! One part in several sizes. The table under the part says what each of them comes to: every row is built with its own
//! numbers, one after the other and only while nothing else has to be done, so that the hand never waits for it.
use ecad_say::{Said, say};
use crate::app::{App, Named};
use crate::fault::guard;
use crate::kit::*;
use crate::work::{Work, coat, mass_of, open_of};
use crate::worker::{Shown, whole};
use app_doc::{At, Part, Values};
use app_engine::{Engine, Is};
use app_stage::Item;
use app_ui::el::{Side, To};
use app_ui::geom::Pt;
use kern_math::{Aabb3, Transform, Vec3};
use kern_script::kernel::Cancel;
use std::collections::HashMap;
use std::sync::Arc;

/// What a row came to.
pub struct Size {
    /// The state of the document it was made of.
    no: u64,
    /// In grams.
    pub mass: Option<f64>,
    pub bounds: Aabb3,
    /// What does not work, and why.
    pub bad: Option<(Said, Said)>,
    shown: Vec<Shown>,
}

/// The table, and the other sizes on the stage.
#[derive(Default)]
pub struct Table {
    pub open: bool,
    /// All of them stand beside the one in use.
    pub all: bool,
    /// The first parameter that shows, where there is no room for all of them.
    pub from: usize,
    /// The values each row is worked out with.
    pub vals: Vec<Values>,
    /// What the rows came to, by the numbers they are made of.
    made: HashMap<String, Arc<Size>>,
    busy: Option<(u64, Cancel)>,
    /// The rows that the things on the stage belong to which come after the bodies of the part.
    pub items: Vec<usize>,
    /// Which rows stand there, and where.
    pub beside: Vec<(usize, Vec3)>,
    /// Whether they were wanted when the stage was set last.
    stands: bool,
    /// So far everything moves when another row comes into use, so that the picture stays as it is.
    glide: Option<Vec3>,
    /// The row the pointer is over, in the table or on the stage.
    pub hot: Option<usize>,
}

/// So long after a change the rows wait: the hand may go on.
const REST: f64 = 160.0;

impl Work {
    /// What a row is made of.
    fn numbers_of(&self, i: usize) -> String { self.part.params.iter().map(|p| self.part.text(&At::Row(i, p.id.clone())).unwrap_or_default() + "\n").collect() }
    /// What a row came to, and whether that is up to date.
    pub fn size_of(&self, i: usize) -> Option<(&Arc<Size>, bool)> { self.table.made.get(&self.numbers_of(i)).map(|s| (s, s.no == self.no)) }
    /// The values of the rows belong to the state of the document.
    pub fn rows_changed(&mut self) { self.table.vals = if self.table.open { (0..self.part.variants.len()).filter_map(|i| self.part.row(i)).map(|p| p.values()).collect() } else { vec![] }; }
    fn next_row(&self) -> Option<usize> { (0..self.part.variants.len()).find(|i| self.size_of(*i).is_none_or(|s| !s.1)) }
    /// Whether the other sizes belong on the stage right now.
    fn wants_beside(&self) -> bool { self.table.open && self.table.all && !self.drawing() && self.tool.is_none() && self.film.is_none() && !self.pale }

    /// Where the other sizes stand: in one line with the one in use, with the same gap between all of them.
    fn line_up(&self) -> Vec<(usize, Vec3)> {
        let Some(now) = self.part.variant else { return vec![] };
        let own = self.bounds();
        if own.is_empty() { return vec![]; }
        let of = |i: usize| if i == now { Some(own) } else { self.size_of(i).map(|s| s.0.bounds).filter(|b| !b.is_empty()) };
        let all: Vec<Aabb3> = (0..self.part.variants.len()).filter_map(of).collect();
        let most = all.iter().fold(Vec3::ZERO, |m, b| m.max(b.size()));
        // the longer sides lie side by side
        let along = if most.x >= most.y { Vec3::Y } else { Vec3::X };
        let ends = |b: &Aabb3| (b.min.dot(along), b.max.dot(along));
        let gap = (most.x.max(most.y) * 0.08).max(3.0);
        let mut out = vec![];
        // those above in the table stand behind it, those below in front
        let mut end = ends(&own).1 + gap;
        for i in (0..now).rev() { if let Some(b) = of(i) { let (lo, hi) = ends(&b); out.push((i, along * (end - lo))); end += hi - lo + gap; } }
        let mut end = ends(&own).0 - gap;
        for i in now + 1..self.part.variants.len() { if let Some(b) = of(i) { let (lo, hi) = ends(&b); out.push((i, along * (end - hi))); end -= hi - lo + gap; } }
        out
    }
    /// Puts the other sizes on the stage, behind the bodies of the part.
    pub fn put_beside(&mut self) {
        (self.table.items, self.table.beside) = (vec![], vec![]);
        self.table.stands = self.wants_beside();
        if let Some(by) = self.table.glide.take() { self.scene.cam.t = self.scene.cam.t - by; if let Some(f) = &mut self.flight { f.shift(-by); } }
        if !self.table.stands { return; }
        let at = self.line_up();
        for (i, by) in &at {
            let Some(s) = self.size_of(*i).map(|s| s.0.clone()) else { continue };
            for b in s.shown.iter().filter(|b| !self.part.look(b.solid.id).hide) {
                let mut item = Item::new(b.seen.mesh.clone());
                (item.place, item.surface, item.cap) = (Transform::translation(*by), coat(&self.part, b.solid.id), !b.solid.body.sheet);
                self.scene.items.push(item);
                self.table.items.push(*i);
            }
        }
        self.table.beside = at;
    }
    /// The other size under a place of the window.
    pub fn size_under(&self, p: Pt) -> Option<usize> {
        if self.table.items.is_empty() || !self.wants_beside() { return None; }
        let (x, y) = self.local(p);
        let k = self.scene.touch(&self.eye(), x, y)?.item;
        self.table.items.get(k.checked_sub(self.shown.len())?).copied()
    }
    /// The other sizes, each with the box it fills where it stands.
    pub fn boxes_beside(&self) -> impl Iterator<Item = (usize, Aabb3)> + '_ { self.table.beside.iter().filter_map(|(i, by)| self.size_of(*i).map(|s| (*i, Aabb3 { min: s.0.bounds.min + *by, max: s.0.bounds.max + *by }))) }
}

/// Builds a part and looks at what comes out. Nothing when it was stopped.
fn comes_to(engine: &Engine, part: &Part, no: u64, stop: &Cancel) -> Option<Size> {
    let (built, shown) = whole(engine, part, stop)?;
    let name = |id: u32| part.step(id).map_or_else(String::new, |s| s.name.clone());
    let bad = part.values().bad.into_iter().next().map(|(a, b)| (Said::name(a), b)).or_else(|| built.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some((Said::from(name(s.id)), f.why.clone())) } else { None }));
    let bounds = shown.iter().filter(|s| !part.look(s.solid.id).hide).fold(Aabb3::EMPTY, |b, s| b.union(s.seen.mesh.bounds));
    Some(Size { no, mass: mass_of(part, &shown).map(|m| m.1).filter(|g| *g > 0.0 && open_of(part, &shown) == 0), bounds, bad, shown })
}

impl App {
    pub fn show_table(&mut self, on: bool) {
        self.dirty = true;
        if !on { self.all_sizes(false); }
        let Some(w) = self.work_mut() else { return };
        w.table.open = on;
        if !on && let Some((_, stop)) = &w.table.busy { stop.cancel(); }
        w.rows_changed();
        self.sized();
    }
    /// All sizes side by side, or only the one in use.
    pub fn all_sizes(&mut self, on: bool) {
        if self.work().is_none_or(|w| w.table.all == on) { return; }
        if on { self.pick_at(None, false); }
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        w.table.all = on;
        w.dress(t);
        w.paint(t, true);
        self.see_all();
        self.dirty = true;
    }
    /// Another row is the part.
    pub fn use_variant(&mut self, i: usize) {
        if self.work().is_none_or(|w| w.part.variant == Some(i)) { return; }
        self.alter(|p| p.set_variant(i));
        // where it stands already it stays, and the others move around it
        if let Some(w) = self.work_mut() { w.table.glide = w.table.beside.iter().find(|b| b.0 == i).map(|b| b.1); w.table.hot = None; }
    }
    /// A further row with the numbers of another one, or of the part as it is. Its name is typed right away.
    pub fn add_size(&mut self, like: Option<usize>) {
        let mut at = 0;
        self.alter(|p| at = p.add_variant(like));
        self.show_table(true);
        self.reveal = Some(app_ui::el::key(("size", at)));
        self.rename(Named::Variant(at));
    }
    pub fn size_menu_of(&mut self, i: usize, to: To) {
        let Some(w) = self.work() else { return };
        let on = w.part.variant == Some(i);
        let l = vec![
            entry(Some("part"), say!("Use it"), act(move |a| a.use_variant(i))).off(on),
            entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Variant(i)))),
            entry(Some("copy"), say!("Copy as a new variant"), act(move |a| a.add_size(Some(i)))),
            divider(),
            entry(Some("trash"), say!("Delete"), act(move |a| a.alter(|p| p.remove_variant(i)))),
        ];
        self.open_menu(to, Side::BelowEnd, l);
    }

    /// Works out the next row that is not up to date.
    pub fn table_tick(&mut self) {
        let (clock, t, building) = (self.clock, self.t, self.worker.building());
        let Some(w) = self.work_mut() else { return };
        if w.table.stands != w.wants_beside() && w.film.is_none() { w.dress(t); w.paint(t, true); self.dirty = true; return; }
        if let Some((no, stop)) = &w.table.busy { if *no != w.no { stop.cancel(); } return; }
        if building || !w.table_due(clock) { return; }
        let Some((i, part)) = w.next_row().and_then(|i| Some((i, w.part.row(i)?))) else { return };
        let (id, no, what, stop) = (w.id, w.no, w.numbers_of(i), Cancel::default());
        w.table.busy = Some((no, stop.clone()));
        self.worker.later(move |engine| {
            let r = guard(say!("while a variant was built"), || comes_to(engine, &part, no, &stop));
            move |a: &mut App| match r {
                Ok(s) => a.size_made(id, what, s),
                Err(p) => { a.size_made(id, what, Some(Size { no, mass: None, bounds: Aabb3::EMPTY, bad: Some((say!("This size"), say!("it could not be built"))), shown: vec![] })); a.stumbled(p); }
            }
        });
    }
    /// When the table has something to do, if nothing else happens until then.
    pub fn table_wake(&self) -> Option<f64> { self.work().filter(|w| w.table.open && w.table.busy.is_none() && !self.worker.building() && w.have == w.no && w.next_row().is_some()).map(|w| (w.touched + REST + 1.0).max(self.clock + 10.0)) }
    fn size_made(&mut self, id: u32, what: String, s: Option<Size>) {
        let t = self.t;
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        w.table.busy = None;
        let Some(s) = s else { return };
        w.table.made.insert(what, Arc::new(s));
        // what no row says any more is forgotten; the engine still has the shapes for a while
        let rows: Vec<String> = (0..w.part.variants.len()).map(|i| w.numbers_of(i)).collect();
        w.table.made.retain(|k, _| rows.contains(k));
        if w.wants_beside() { w.dress(t); w.paint(t, true); if w.own_view { w.fit(false); } }
        self.dirty = true;
    }
}
impl Work { fn table_due(&self, clock: f64) -> bool { self.table.open && self.have == self.no && !self.quick && clock - self.touched >= REST && self.film.is_none() } }
