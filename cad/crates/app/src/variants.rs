//! One part in several sizes. The table under the part says what each of them comes to: every row is built with its own
//! numbers, one after the other and only while nothing else has to be done, so that the hand never waits for it.
use ecad_say::{Said, say};
use crate::app::{App, Named};
use crate::fault::guard;
use crate::kit::*;
use crate::work::{Work, coat, mass_of, open_of};
use crate::worker::{Shown, looks};
use app_doc::sizes::{Col, Took, csv, tabs};
use std::path::Path;
use app_doc::tables::material;
use app_doc::assembly::Of;
use app_doc::{At, Part, Values};
use app_engine::{Built, Engine, Is, Order};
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
    /// Steps that are not there because one they stand on is switched off, each with that one.
    pub left: Vec<(Said, Said)>,
    shown: Vec<Shown>,
}

/// The table, and the other sizes on the stage.
#[derive(Default)]
pub struct Table {
    pub open: bool,
    /// A drawing that is open has the list of sizes on it.
    pub drawn: bool,
    /// All of them stand beside the one in use.
    pub all: bool,
    /// The first column that shows, where there is no room for all of them.
    pub from: usize,
    /// The values each row is worked out with.
    pub vals: Vec<Values>,
    pub cols: Vec<Col>,
    /// What each row is made of.
    keys: Vec<String>,
    /// How far the list is scrolled, and the row that has to come into sight.
    pub at: f32,
    pub to: Option<usize>,
    /// The part when the rows were looked at last, and since when nothing changed that all of them share.
    was: Option<Part>,
    good: u64,
    /// What the rows came to, by what they are made of.
    made: HashMap<String, Arc<Size>>,
    busy: Vec<(u64, String, Cancel)>,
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
    /// What a row came to, and whether that is up to date.
    pub fn size_of(&self, i: usize) -> Option<(&Arc<Size>, bool)> { self.table.made.get(self.table.keys.get(i)?).map(|s| (s, s.no >= self.table.good)) }
    /// Whether anything asks what the rows come to: the table, or a drawing with the list of sizes.
    fn wants_rows(&self) -> bool { !self.part.variants.is_empty() && (self.table.open || self.table.drawn) }
    /// Something outside of the part changed: no row is right any more.
    pub fn rows_forget(&mut self) { self.table.was = None; self.table.good = self.no + 1; }
    /// The values of the rows belong to the state of the document.
    pub fn rows_changed(&mut self) {
        if !self.wants_rows() { (self.table.vals, self.table.cols, self.table.keys, self.table.was) = (vec![], self.part.cols(), vec![], None); return; }
        let (p, cols) = (&self.part, self.part.cols());
        let one = |i: usize| cols.iter().map(|c| match c { Col::Num(n) => p.text(&At::Row(i, n.clone())).unwrap_or_default() + "\n", Col::Step(s) => if p.off_in(i, *s) { "off\n" } else { "on\n" }.into(), Col::Material => p.stuff_in(i).to_string() + "\n" }).collect();
        let keys: Vec<String> = (0..p.variants.len()).map(one).collect();
        // one row that says the same as before shows whether the rest of the part is the same too: then only the rows that changed are worked out
        let bare = |p: &Part, i: usize| p.row(i).map(|mut q| { q.variants.clear(); q.variant = None; q });
        let like = self.table.was.as_ref().is_some_and(|w| [0, p.variants.len() - 1].iter().any(|i| self.table.keys.get(*i) == Some(&keys[*i]) && bare(w, *i) == bare(p, *i)));
        if !like { self.table.good = self.no; }
        self.table.was = Some(p.clone());
        (self.table.vals, self.table.keys) = (p.sizes_worked(), keys);
        self.table.cols = cols;
    }
    fn next_row(&self) -> Option<usize> {
        let free = |i: &usize| !self.table.busy.iter().any(|b| b.0 == self.no && self.table.keys.get(*i) == Some(&b.1));
        // first what shows nothing yet
        (0..self.part.variants.len()).find(|i| self.size_of(*i).is_none() && free(i)).or_else(|| (0..self.part.variants.len()).find(|i| self.size_of(*i).is_some_and(|s| !s.1) && free(i)))
    }
    /// All rows are worked out.
    pub fn rows_ready(&self) -> bool { !self.wants_rows() || self.table.busy.is_empty() && self.next_row().is_none() }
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
            let (Some(s), Some(part)) = (self.size_of(*i).map(|s| s.0.clone()), self.part.row(*i)) else { continue };
            for b in s.shown.iter().filter(|b| !self.part.look(b.solid.id).hide) {
                let mut item = Item::new(b.seen.mesh.clone());
                (item.place, item.surface, item.cap) = (Transform::translation(*by), coat(&part, b.solid.id), !b.solid.body.sheet);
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
fn comes_to(engine: &Engine, part: &Part, no: u64, stop: &Cancel) -> Option<Size> { size_from(engine, part, &engine.build(part, &Order { cancel: stop.clone(), ..Order::default() })?, no, stop) }
/// What a part that is built came to.
pub fn size_from(engine: &Engine, part: &Part, built: &Built, no: u64, stop: &Cancel) -> Option<Size> {
    let shown = looks(engine, built, stop)?;
    let name = |id: u32| part.step(id).map_or_else(Said::default, |s| Said::name(s.name.clone()));
    let bad = built.trouble(part);
    let left = built.steps.iter().filter(|s| matches!(s.is, Is::Waits(_))).filter_map(|s| Some((name(s.id), name(built.left_out(s.id)?)))).collect();
    let bounds = shown.iter().filter(|s| !part.look(s.solid.id).hide).fold(Aabb3::EMPTY, |b, s| b.union(s.seen.mesh.bounds));
    Some(Size { no, mass: mass_of(part, &shown).map(|m| m.1).filter(|g| *g > 0.0 && open_of(part, &shown) == 0), bounds, bad, left, shown })
}

impl App {
    pub fn show_table(&mut self, on: bool) {
        self.dirty = true;
        if !on { self.all_sizes(false); }
        let Some(w) = self.work_mut() else { return };
        w.table.open = on;
        if !on { for b in &w.table.busy { b.2.cancel(); } }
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
        self.row_in_view(at);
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
            entry(Some("up"), say!("Move up"), act(move |a| a.alter(|p| p.move_variant(i, i.saturating_sub(1))))).off(i == 0),
            entry(Some("down"), say!("Move down"), act(move |a| a.alter(|p| p.move_variant(i, i + 2)))).off(i + 1 >= w.part.variants.len()),
            divider(),
            entry(Some("trash"), say!("Delete"), act(move |a| a.delete_size(i))),
        ];
        self.open_menu(to, Side::BelowEnd, l);
    }

    /// Works out the rows that are not up to date, a few side by side.
    pub fn table_tick(&mut self) {
        let (clock, t, building) = (self.clock, self.t, self.worker.building());
        let Some(w) = self.work_mut() else { return };
        if w.table.stands != w.wants_beside() && w.film.is_none() { w.dress(t); w.paint(t, true); self.dirty = true; return; }
        for b in &w.table.busy { if b.0 != w.no { b.2.cancel(); } }
        if building || !w.table_due(clock) { return; }
        // the window and whatever else goes on keep a core for themselves
        let many = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 8));
        let mut jobs = vec![];
        while w.table.busy.len() < many && let Some((i, part)) = w.next_row().and_then(|i| Some((i, w.part.row(i)?))) {
            let (what, stop) = (w.table.keys[i].clone(), Cancel::default());
            w.table.busy.push((w.no, what.clone(), stop.clone()));
            jobs.push((w.id, w.no, what, stop, part));
        }
        for (id, no, what, stop, part) in jobs {
            self.worker.later(move |engine| {
                let r = guard(say!("while a variant was built"), || comes_to(engine, &part, no, &stop));
                move |a: &mut App| match r {
                    Ok(s) => a.size_made(id, no, what, s),
                    Err(p) => { a.size_made(id, no, what, Some(Size { no, mass: None, bounds: Aabb3::EMPTY, bad: Some((say!("This size"), say!("it could not be built"))), left: vec![], shown: vec![] })); a.stumbled(p); }
                }
            });
        }
    }
    /// When the table has something to do, if nothing else happens until then.
    pub fn table_wake(&self) -> Option<f64> { self.work().filter(|w| w.wants_rows() && w.table.busy.is_empty() && !self.worker.building() && w.have == w.no && w.next_row().is_some()).map(|w| (w.touched + REST + 1.0).max(self.clock + 10.0)) }
    /// Rows are being worked out, or are done and not taken in yet.
    pub fn table_busy(&self) -> bool { self.work().is_some_and(|w| w.wants_rows() && !w.table.busy.is_empty()) }
    fn size_made(&mut self, id: u32, no: u64, what: String, s: Option<Size>) {
        let t = self.t;
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        w.table.busy.retain(|b| b.0 != no || b.1 != what);
        let Some(s) = s else { return };
        w.table.made.insert(what, Arc::new(s));
        // what no row says any more is forgotten; the engine still has the shapes for a while
        let Table { made, keys, .. } = &mut w.table;
        if !keys.is_empty() && made.len() > keys.len() { let now: std::collections::HashSet<&String> = keys.iter().collect(); made.retain(|k, _| now.contains(k)); }
        if w.wants_beside() { w.dress(t); w.paint(t, true); if w.own_view { w.fit(false); } }
        self.dirty = true;
    }
}
impl Work { fn table_due(&self, clock: f64) -> bool { self.wants_rows() && self.have == self.no && !self.quick && clock - self.touched >= REST && self.film.is_none() } }

/// Puts beside the rows of a table what each of them came to.
pub fn results<'a>(l: &mut [Vec<String>], of: impl Fn(usize) -> Option<&'a Size>) {
    l[0].extend(["Mass (g)", "Size X", "Size Y", "Size Z", "Problem"].map(String::from));
    for (i, r) in l.iter_mut().skip(1).enumerate() {
        let Some(s) = of(i) else { continue };
        r.push(s.mass.map_or(String::new(), |g| fmt(g, 3)));
        let d = s.bounds.size();
        r.extend([d.x, d.y, d.z].map(|v| if s.bounds.is_empty() { String::new() } else { fmt(v, 3) }));
        r.push(s.bad.as_ref().map_or(String::new(), |b| ecad_say::plain!("{}: {}", b.0.english(), b.1.english())));
    }
}

/// How high a row of the table is.
pub const ROW: f32 = 38.0;
/// What a list of the sizes is called on a drawing.
pub const SIZES: &str = "Sizes";

/// The table, what comes out of it, and the other way: from a spreadsheet, a file or the clipboard.
impl App {
    /// A row has to come into sight, also one that is not made yet because the table is long.
    pub fn row_in_view(&mut self, i: usize) { if let Some(w) = self.work_mut() { w.table.to = Some(i); } self.dirty = true; }
    fn col_now(&self, c: &Col) -> usize { self.work().and_then(|w| w.table.cols.iter().position(|q| q == c)).unwrap_or(0) }
    /// The table shows, and in it a column.
    fn show_col(&mut self, c: &Col) { self.show_table(true); let k = self.col_now(c); if let Some(w) = self.work_mut() { w.table.from = k; } }

    /// What a column can be: a number, a size in a sketch, a step that is there or not, the material.
    pub fn col_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let (free, steps) = (w.part.sizes_free().len(), w.part.steps.iter().filter(|s| !w.part.switched(s.id)).count());
        let l = vec![
            entry(Some("params"), say!("A new number"), act(|a| { a.left = true; a.sized(); a.new_param(None); })).hint(say!("With a name, to use in any size")),
            entry(Some("size"), say!("A size in a sketch"), act(move |a| a.sketch_cols(k))).hint(if free == 0 { say!("Give it a name there first") } else { say!("One that has a name") }).off(free == 0),
            entry(Some("eye"), say!("A step, in it or not"), act(move |a| a.step_cols(k))).hint(say!("A hole or a rib that only some sizes have")).off(steps == 0),
            entry(Some("material"), say!("Material"), act(|a| { a.alter(|p| p.stuff_by_row()); a.show_col(&Col::Material); })).off(w.part.stuffs()),
        ];
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn sketch_cols(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let l = w.part.sizes_free().into_iter().map(|n| { let m = n.clone(); entry(Some("size"), n, act(move |a| a.size_by_row(m.clone()))) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn step_cols(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let l = w.part.steps.iter().filter(|s| !w.part.switched(s.id)).map(|s| { let id = s.id; entry(Some(s.icon()), s.name.clone(), act(move |a| a.step_by_row(id))) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    /// There is a table to put a column in: the first row is the part as it is.
    fn has_rows(p: &mut Part) { if p.variants.is_empty() { p.add_variant(None); } }
    pub fn size_by_row(&mut self, name: String) { let c = Col::Num(name.clone()); self.alter(|p| { Self::has_rows(p); p.size_by_row(&name); }); self.show_col(&c); }
    pub fn step_by_row(&mut self, id: u32) { self.alter(|p| { Self::has_rows(p); p.switch_by_row(id); }); self.show_col(&Col::Step(id)); }
    /// What can be done with a whole column.
    pub fn head_menu(&mut self, c: Col, k: u64) {
        let Some(w) = self.work() else { return };
        let now = w.part.variant.unwrap_or(0);
        let differs = match &c { Col::Num(n) => w.part.differs(n), _ => true };
        let like = w.part.variants.get(now).map_or(Said::default(), |q| say!("As in {}", q.name));
        let mut l = vec![];
        if let Col::Num(n) = &c && w.part.params.iter().any(|p| p.id == *n) { let n = n.clone(); l.push(entry(Some("text"), say!("Rename"), act(move |a| { a.left = true; a.sized(); a.rename(Named::Param(n.clone())); }))); }
        if let Col::Step(id) = c { l.push(entry(Some("onit"), say!("Show the step"), act(move |a| a.pick(crate::work::Sel::Step(id), false)))); }
        l.push(entry(Some("equal"), say!("The same in every variant"), act(move |a| if let Err(e) = a.edit(|p| p.col_alike(now, &c)) { a.tell(e, None); })).hint(like).off(!differs));
        self.open_menu(To::Key(k), Side::Below, l);
    }
    /// What a size is made of.
    pub fn row_stuff_menu(&mut self, i: usize, k: u64) {
        let Some(w) = self.work() else { return };
        let now = w.part.stuff_in(i).to_string();
        let mut ids: Vec<String> = vec![];
        for m in w.part.variants.iter().map(|q| q.material.as_str()).chain([&w.part.material[..], "al6061", "steel", "stainless", "brass", "pla", "petg", "abs", "pom"]) { if !m.is_empty() && !ids.iter().any(|q| q == m) && material(m).known() { ids.push(m.into()); } }
        let mut l: Vec<Entry> = ids.into_iter().map(|id| { let m = material(&id); entry(None, m.name, act(move |a| a.alter(|p| p.set_stuff(i, &id)))).swatch(crate::work::swatch(m.id)).on(m.id == now) }).collect();
        l.push(divider());
        l.push(entry(Some("search"), say!("All materials"), act(move |a| { a.use_variant(i); a.open_stock(vec![]); })));
        self.open_menu(To::Key(k), Side::Below, l);
    }

    /// The ways between the table and a spreadsheet.
    pub fn spread_menu(&mut self, k: u64) {
        let none = self.work().is_none_or(|w| w.part.variants.is_empty());
        let l = vec![
            entry(Some("insert"), say!("Paste a table"), act(|a| { a.paste = true; a.dirty = true; })).hint(say!("Copied in Excel, LibreOffice or Google Sheets")).key("Ctrl V"),
            entry(Some("folder"), say!("Open a CSV file"), act(|a| crate::dialog::sizes(a, |a, p| a.read_sizes(&p)))),
            divider(),
            entry(Some("copy"), say!("Copy the table"), act(App::copy_table)).hint(say!("With mass and size of each")).key("Ctrl C").off(none),
            entry(Some("export"), say!("Save as CSV"), act(App::save_sizes)).off(none),
        ];
        self.open_menu(To::Key(k), Side::Below, l);
    }
    /// The table as a spreadsheet wants it, with what every size comes to.
    pub fn sizes_as_cells(&self) -> Vec<Vec<String>> {
        let Some(w) = self.work() else { return vec![] };
        let mut l = w.part.sizes_told();
        if w.table.keys.is_empty() { return l; }
        results(&mut l, |i| w.size_of(i).filter(|s| s.1).map(|s| &**s.0));
        l
    }
    pub fn copy_table(&mut self) {
        if self.work().is_none_or(|w| w.part.variants.is_empty()) { return; }
        self.clip = Some(tabs(&self.sizes_as_cells()));
        self.tell_done(say!("The table is copied. Paste it into a spreadsheet, change it there, and paste it back here"));
    }
    fn save_sizes(&mut self) {
        let Some(w) = self.work() else { return };
        let name = ecad_say::plain!("{} sizes.csv", crate::files::safe(&w.part.name));
        crate::dialog::save(self, say!("Save the table"), Said::name(name), (say!("Table"), "csv"), |a, p| { let r = a.write_sizes(&p); a.exported(&p, r); });
    }
    pub fn write_sizes(&self, p: &Path) -> Result<(), Said> { app_doc::file::replace(p, csv(&self.sizes_as_cells()).as_bytes()) }
    /// A file with a table.
    pub fn read_sizes(&mut self, p: &Path) {
        let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        match std::fs::read(p).map_err(|e| Said::name(e.to_string())).and_then(|b| app_doc::sizes::letters(&b)) { Ok(t) => self.take_sizes(&t), Err(e) => self.tell(say!("{name} could not be read: {e}"), None) }
    }
    /// Cells from the clipboard: into the table from the number that is open on, or as a whole table.
    pub fn paste_sizes(&mut self, t: &str) {
        let at = self.typing.as_ref().and_then(|q| if let crate::num::N::Doc(At::Row(i, n)) = &q.n { Some((*i, Col::Num(n.clone()))) } else { None });
        let Some((i, c)) = at else {
            if t.trim().contains(['\t', '\n', ',', ';']) { self.take_sizes(t); } else { self.tell(say!("There is no table in the clipboard. Copy the cells in the spreadsheet first"), None); }
            return;
        };
        self.stop_typing();
        let r = self.edit(|p| p.put_cells(i, &c, t));
        self.table_took(r);
    }
    pub fn take_sizes(&mut self, t: &str) { if self.work().is_none_or(|w| w.asm.is_some()) { self.tell(say!("A table of sizes belongs to a part. Open one first"), None); return; } let r = self.edit(|p| p.take_sizes(t)); self.table_took(r); }
    fn table_took(&mut self, r: Result<Took, Said>) {
        let t = match r { Ok(t) => t, Err(e) => { self.tell(e, None); return; } };
        if self.work().is_some_and(|w| !w.table.open) { self.show_table(true); }
        let mut s = match (t.new, t.changed) { (n, 0) => say!("{n} size came in|{n} sizes came in"), (0, c) => say!("{n} row taken over|{n} rows taken over", n = c), (n, c) => say!("{n} new size came in|{n} new sizes came in").then(say!("{n} row taken over|{n} rows taken over", n = c), ", ") };
        if !t.made.is_empty() { let l = Said::join(t.made.iter().map(|n| Said::name(n.clone())), ", "); s = s.then(if t.made.len() == 1 { say!("Nothing uses {l} yet: type its name where a size of the part is") } else { say!("Nothing uses {l} yet: type their names where the sizes of the part are") }, ". "); }
        if !t.left.is_empty() { s = s.then(say!("Left out: {}", Said::join(t.left.iter().map(|n| Said::name(n.clone())), ", ")), ". "); }
        self.tell_done(s);
    }

    /// Which assembly has this size in it, also in a variant that does not show.
    fn size_in_use(&self, i: usize) -> Option<(u32, String)> {
        let w = self.work()?;
        let no = w.part.no_of(i);
        self.works.iter().find_map(|q| {
            // a part can take edges and faces of it too
            let Some(d) = q.asm.as_ref().map(|a| &a.doc) else { return q.part.besides().any(|b| b.1.of == w.id && b.1.row == Some(no)).then(|| (q.id, q.part.name.clone())) };
            let of = |c: &u32| d.comps.get(c).is_some_and(|c| c.of == Of::Part(w.id));
            (d.comps.iter().any(|(k, c)| c.row == Some(no) && of(k)) || d.setups.iter().any(|s| s.rows.iter().any(|(k, r)| *r == no && of(k)))).then(|| (q.id, q.part.name.clone()))
        })
    }
    pub fn delete_size(&mut self, i: usize) {
        if let Some((id, name)) = self.size_in_use(i) { self.tell(say!("{name} has this size in it. Choose another one there first"), Some((say!("Open it"), act(move |a| a.go(Some(id)))))); return; }
        self.alter(|p| p.remove_variant(i));
    }
}
impl Work {
    /// The sizes as a list for a drawing: what the columns say, and what each size weighs as soon as that is known of all.
    pub fn sizes_list(&self) -> Option<app_paper::List> {
        use app_paper::Value as V;
        let p = &self.part;
        if self.asm.is_some() || p.variants.is_empty() { return None; }
        // what is the same in all sizes stands at the part itself
        let cols: Vec<Col> = p.cols().into_iter().filter(|c| if let Col::Num(n) = c { p.differs(n) } else { true }).collect();
        let (all, known) = (p.sizes_worked(), self.table.drawn && self.rows_ready());
        let angle = |n: &str| matches!(p.named(n), Some(At::Step(id, k)) if p.step(id).and_then(|s| s.sketch()?.constraint(app_doc::app_sketch::ConId::new(k.1))).is_some_and(|c| matches!(c.kind, app_doc::app_sketch::ConKind::Angle(..))));
        let mut head = vec!["Size".to_string()];
        head.extend(cols.iter().map(|c| p.col_name(c)));
        if known { head.push("Mass".into()); }
        let rows = p.variants.iter().enumerate().map(|(i, q)| {
            let mut r = vec![V::Text(q.name.clone())];
            r.extend(cols.iter().map(|c| match c {
                Col::Num(n) => { let v = all[i].get(n).unwrap_or(0.0); if angle(n) { V::Angle(v) } else { V::Length(v) } }
                Col::Step(s) => V::Text(if p.off_in(i, *s) { "–" } else { "Yes" }.into()),
                Col::Material => V::Text(material(p.stuff_in(i)).name.into()),
            }));
            if known { let s = self.size_of(i); r.push(match s.map(|s| (s.0.mass, s.0.bad.is_some())) { Some((Some(g), false)) => V::Mass(g), _ => V::Text("–".into()) }); }
            r
        }).collect();
        Some(app_paper::List { name: SIZES.into(), head, rows })
    }
}

impl App {
    /// The table of sizes has the keys: nothing lies over it, and no other text is typed.
    pub fn takes_table(&self) -> bool {
        self.work().is_some_and(|w| w.table.open && w.asm.is_none() && !w.drawing() && w.tool.is_none()) && self.sheet.is_none() && self.menu.is_none() && self.find.is_none() && self.naming.is_none() && !self.as_script() && self.stock.is_none()
            && self.typing.as_ref().is_none_or(|q| matches!(&q.n, crate::num::N::Doc(At::Row(..))))
    }
}
