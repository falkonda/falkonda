//! The page that shows two versions of a project against each other: the list of what differs, red and green on the stage, single
//! changes brought over, and the work of two people put together. The stage is its own while it is open.
use ecad_say::{Said, say};
use super::find::{Commit, Found, Look, Piece, Version, commits, earlier, find, of_git, open};
use crate::app::App;
use crate::files::ago;
use crate::theme::T;
use crate::work::Work;
use app_differ::{At, Change, Clash, Winner, compare, merge, take};
use app_doc::assembly::Assembly;
use app_doc::{Item as Thing, Part, Project, What};
use app_stage::mesh::EdgeLine;
use app_stage::{Item, Mesh, Mode, Surface};
use app_ui::el::{Phase, Raw};
use app_ui::geom::{Color, Pt};
use kern_math::Aabb3;
use kern_script::kernel::Cancel;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the open project can be compared with.
#[derive(Clone, Debug, PartialEq)]
pub enum Other { /** The program kept it. */ Kept(u64, PathBuf), Commit(Commit), File(PathBuf) }
impl Other {
    pub fn name(&self) -> Said {
        match self { Other::Kept(when, _) => ago(*when), Other::Commit(c) => if c.say.is_empty() { say!("Commit {}", c.id) } else { Said::name(c.say.clone()) }, Other::File(p) => p.file_name().map_or_else(Said::default, |n| Said::name(n.to_string_lossy().into_owned())) }
    }
    fn open(&self, file: Option<&Path>) -> Result<Version, Said> {
        match self { Other::Kept(_, p) | Other::File(p) => open(p), Other::Commit(c) => of_git(file.ok_or(say!("The project has no file yet"))?, &c.id) }.map(|v| Version { name: self.name(), ..v })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Show { Both, Before, After }

/// What was put together: with which state both began, and what both had changed.
pub struct Joined { pub base: Said, pub theirs: Said, pub clashes: Vec<Clash>, /** Which of them are decided. */ pub done: BTreeSet<usize> }

pub struct Page {
    pub work: u32,
    pub other: Option<Other>, version: Option<Arc<Version>>,
    /// The other one is the newer one.
    pub newer: bool,
    finding: Option<(Vec<(u32, u64)>, Cancel, f64)>, of: Vec<(u32, u64)>, /** Once more, though nothing of the project changed. */ again: bool,
    pub found: Option<Arc<Found>>, pub no: Option<Said>,
    pub pick: Option<usize>, /** Also what only looks different. */ pub all: bool, pub show: Show,
    pub choices: Vec<Other>,
    pub joined: Option<Joined>,
    /** The change under the pointer. */ hot: Option<usize>,
    /// The project before each thing that was done here, for undo.
    back: Vec<Project>,
    on: String, /** What each item of the stage is, for a click: the older or the newer one, and the faces it has. */ parts: Vec<Option<(bool, Vec<(usize, usize)>)>>,
    reach: Option<Aabb3>,
}
impl Page {
    /// The changes that are listed, with their places in the whole list.
    pub fn list(&self) -> Vec<(usize, &Change)> { self.found.as_ref().map_or(vec![], |f| f.changes.iter().enumerate().filter(|(_, c)| self.all || !c.only_looks).collect()) }
    pub fn change(&self) -> Option<&Change> { self.found.as_ref()?.changes.get(self.pick?) }
    pub fn busy(&self) -> bool { self.finding.is_some() }
    /** Since when it is looked for. */ pub fn since(&self) -> Option<f64> { self.finding.as_ref().map(|f| f.2) }
    /// Which part or assembly the stage shows.
    pub fn look(&self) -> Option<&Look> {
        let f = self.found.as_ref()?;
        let item = self.change().map(|c| c.item).filter(|i| *i != 0);
        item.and_then(|i| f.look(i)).or_else(|| f.look(self.work)).or_else(|| f.looks.iter().find(|l| f.new.main() == Some(l.item))).or(f.looks.first())
    }
    pub fn loose(&self) -> bool { self.version.as_ref().is_some_and(|v| v.loose) }
    /// A change that can be made here with a click.
    pub fn can_take(&self, c: &Change) -> bool { !self.loose() && !matches!(c.at, At::Spot(_)) }
    pub fn can_undo(&self) -> bool { !self.back.is_empty() }
}

/// Where both began: of all states that are known, the one from which the two are the fewest changes away.
fn began(file: Option<&Path>, homes: &crate::set::Homes, mine: &Project, theirs: &Project) -> Option<(Said, Project)> {
    let f = file?;
    let mut l: Vec<Other> = earlier(homes, f).into_iter().take(24).map(|(w, p)| Other::Kept(w, p)).collect();
    l.extend(commits(f, 24).into_iter().map(Other::Commit));
    // from a file that has nothing to do with it everything would be a change
    let most = compare(mine, theirs).len() * 2 + 12;
    let far = |o: &Other| { let p = o.open(Some(f)).ok()?.like(mine).project; let n = compare(&p, mine).len() + compare(&p, theirs).len(); (n <= most && p.items.iter().any(|i| theirs.item(i.id).is_some())).then_some((n, o.name(), p)) };
    l.iter().filter_map(far).min_by_key(|x| x.0).map(|(_, n, p)| (n, Arc::unwrap_or_clone(p)))
}

/// Only these faces of a body.
fn some(m: &Mesh, faces: &BTreeSet<usize>) -> Mesh {
    let mut at: BTreeMap<u32, u32> = BTreeMap::new();
    let (mut v, mut tri) = (vec![], vec![]);
    for t in &m.tri {
        if !faces.contains(&(m.v[t[0] as usize][6].to_bits() as usize)) { continue; }
        tri.push(t.map(|i| *at.entry(i).or_insert_with(|| { v.push(m.v[i as usize]); v.len() as u32 - 1 })));
    }
    let edges: Vec<EdgeLine> = m.edges.iter().filter(|e| e.faces.iter().any(|f| faces.contains(&(*f as usize)))).cloned().collect();
    Mesh::new(v, tri, m.faces, edges)
}
/// Brighter than the colours of the window: on the stage light and shadow lie over them.
const RED: Color = Color([0.90, 0.24, 0.20, 1.0]);
const GREEN: Color = Color([0.20, 0.72, 0.36, 1.0]);
const BLUE: Color = Color([0.30, 0.48, 0.96, 1.0]);
fn rgb(c: Color) -> [f32; 3] { [c.0[0], c.0[1], c.0[2]].map(|v| v * v) }

impl App {
    pub fn differs(&self) -> Option<&Page> { self.differ.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn differ_busy(&self) -> bool { self.differs().is_some_and(Page::busy) }
    /// What counts as another state of the project.
    fn states(&self) -> Vec<(u32, u64)> { self.works.iter().map(|w| (w.id, w.no)).collect() }

    pub fn open_differ(&mut self) {
        if self.differs().is_some() { self.close_differ(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_howto();
        self.close_stack();
        self.close_remarks();
        self.close_gears();
        self.close_mach();
        self.close_fasten();
        self.check_escape();
        self.asm_halt();
        let Some(w) = self.work_mut() else { return };
        w.film = None;
        if w.cut.open { w.cut.open = false; w.show_cut(); }
        w.sel.clear();
        let cam = w.flight_end();
        w.lay_bed();
        w.scene.floor = false;
        w.scene.cam = cam;
        let id = w.id;
        let file = self.file.path.clone();
        let choices = self.differ_choices();
        let first = choices.first().cloned();
        self.differ = Some(Page { work: id, other: None, version: None, newer: false, finding: None, of: vec![], again: false, found: None, no: None, pick: None, all: false, show: Show::Both, choices, joined: None, hot: None, back: vec![], on: String::new(), parts: vec![], reach: None });
        (self.left, self.right) = (true, true);
        self.sized();
        if let Some(o) = first { self.differ_with(o); } else { self.differ_tick(); }
        // commits are asked for beside the window: git may take its time
        if let Some(f) = file {
            self.worker.later(move |_| { let l = commits(&f, 30); move |a: &mut App| a.differ_commits(l) });
        }
    }
    /// The states the program kept, without the one that is the same as now.
    fn differ_choices(&self) -> Vec<Other> { self.file.path.as_ref().map_or(vec![], |p| earlier(&self.homes, p).into_iter().map(|(w, p)| Other::Kept(w, p)).collect()) }
    fn differ_commits(&mut self, l: Vec<Commit>) {
        let Some(p) = &mut self.differ else { return };
        let first = l.first().cloned().map(Other::Commit);
        p.choices.extend(l.into_iter().map(Other::Commit));
        let none = p.other.is_none();
        if let (true, Some(o)) = (none, first) { self.differ_with(o); }
        self.dirty = true;
    }
    pub fn close_differ(&mut self) {
        let Some(p) = self.differ.take() else { return };
        if let Some((_, c, _)) = &p.finding { c.cancel(); }
        self.dirty = true;
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.clear_bed(t); }
        if self.asm().is_some() { self.asm_again(true); }
        // what was changed here was not built while the page lay over it
        if self.work().is_some_and(|w| w.asked != w.no) { self.ask(false); }
    }

    // ---- what it is compared with ----
    pub fn differ_with(&mut self, o: Other) {
        let file = self.file.path.clone();
        // a shape that comes back from somebody is the newer one, and so is a file that was written later
        let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let newer = match &o {
            Other::File(p) => p.extension().is_some_and(|e| !e.eq_ignore_ascii_case(crate::files::END)) || file.as_deref().and_then(time).zip(time(p)).is_some_and(|(a, b)| b > a),
            _ => false,
        };
        let Some(p) = &mut self.differ else { return };
        if let Some((_, c, _)) = p.finding.take() { c.cancel(); }
        if let Other::File(_) = &o { p.choices.retain(|c| c != &o); p.choices.insert(0, o.clone()); }
        (p.other, p.version, p.newer, p.found, p.no, p.pick, p.joined, p.again) = (Some(o), None, newer, None, None, None, None, true);
        p.on.clear();
        self.dirty = true;
        self.differ_tick();
    }
    pub fn differ_file(&mut self) { self.ask_version(|a, p| a.differ_with(Other::File(p))); }
    pub fn differ_swap(&mut self) { if let Some(p) = &mut self.differ { (p.newer, p.again, p.pick, p.found) = (!p.newer, true, None, None); } self.dirty = true; self.differ_tick(); }
    pub fn differ_all(&mut self) { if let Some(p) = &mut self.differ { p.all = !p.all; if p.change().is_some_and(|c| c.only_looks) { p.pick = None; } } self.dirty = true; self.differ_tick(); }
    pub fn differ_show(&mut self, s: Show) { if let Some(p) = &mut self.differ { p.show = s; } self.dirty = true; self.differ_tick(); }

    // ---- time ----
    pub fn differ_tick(&mut self) -> bool {
        if self.differs().is_none() { return false; }
        let states = self.states();
        let typing = self.live.as_ref().is_some_and(|l| l.moving);
        let want = self.differ.as_ref().is_some_and(|p| p.other.is_some() && (p.again || p.of != states) && p.finding.as_ref().is_none_or(|f| f.0 != states || p.again));
        if want && !typing { self.differ_find(states); }
        self.differ_stage();
        self.differ_busy()
    }
    fn differ_find(&mut self, states: Vec<(u32, u64)>) {
        let (mine, file, here, clock) = (self.project(), self.file.path.clone(), self.here, self.clock);
        let Some(p) = &mut self.differ else { return };
        let Some(other) = p.other.clone() else { return };
        if let Some((_, c, _)) = p.finding.take() { c.cancel(); }
        let stop = Cancel::default();
        p.finding = Some((states.clone(), stop.clone(), clock));
        (p.again, p.of) = (false, states.clone());
        let (newer, known) = (p.newer, p.version.clone());
        self.worker.later(move |e| {
            let r = (|| -> Result<(Arc<Version>, Found), Said> {
                let v = match known { Some(v) => v, None => Arc::new(other.open(file.as_deref())?.like(&mine)) };
                let now = Version::of(say!("Now"), mine);
                // where the other one is only a shape, it belongs to what is open
                let items = (v.loose).then(|| here.zip(v.main())).flatten().map(|(a, b)| if newer { (a, b) } else { (b, a) });
                let f = if newer { find(e, &now, &v, items, &stop, &|_, _| {}) } else { find(e, &v, &now, items, &stop, &|_, _| {}) }?;
                Ok((v, f))
            })();
            move |a: &mut App| a.differ_found(&states, r)
        });
    }
    fn differ_found(&mut self, states: &[(u32, u64)], r: Result<(Arc<Version>, Found), Said>) {
        let Some(p) = &mut self.differ else { return };
        if p.finding.as_ref().is_none_or(|f| f.0 != states) || p.again { return; }
        p.finding = None;
        self.dirty = true;
        match r {
            Ok((v, f)) => {
                // the same change stays picked, wherever it is in the list now
                let was = p.change().cloned();
                p.pick = was.and_then(|w| f.changes.iter().position(|c| c.kind == w.kind && c.item == w.item && c.at == w.at));
                (p.version, p.found, p.no) = (Some(v), Some(Arc::new(f)), None);
                p.on.clear();
            }
            Err(e) => { (p.found, p.pick, p.no) = (None, None, Some(e)); p.on.clear(); }
        }
        self.differ_stage();
    }

    // ---- the stage ----
    /// Puts both shapes onto the stage: what is the same see-through, what is gone in red, what is new in green.
    fn differ_stage(&mut self) {
        let t: T = self.t;
        let Some(p) = &self.differ else { return };
        let item = p.look().map(|l| l.item);
        let key = format!("{:?} {:?} {:?} {} {}", item, p.pick, p.show, t.dark, p.found.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize));
        if p.on == key { return; }
        let (mut items, mut parts, mut reach, mut spot) = (vec![], vec![], Aabb3::EMPTY, Aabb3::EMPTY);
        if let (Some(f), Some(l)) = (p.found.clone(), p.look()) {
            // where the newer one stands elsewhere, the two are laid over each other
            let lay = l.shapes.as_ref().and_then(|s| s.moved).map(|m| m.inverse());
            let at = |q: &Piece, new: bool| match lay { Some(m) if new => q.place.then(&m), _ => q.place };
            let (a, b) = (&*f.old.project, &*f.new.project);
            let set = |v: &[(usize, usize)]| v.iter().copied().collect::<BTreeSet<_>>();
            let mut shape: [BTreeSet<(usize, usize)>; 2] = Default::default();
            if let Some(s) = &l.shapes { for s in &s.spots { shape[0].extend(&s.old); shape[1].extend(&s.new); } }
            // what was changed without another shape shows in blue
            let mut blue: BTreeSet<(usize, usize)> = BTreeSet::new();
            let (red, green) = match p.change().filter(|c| c.item == l.item) {
                Some(c) if matches!(c.at, At::Spot(usize::MAX)) => (shape[0].clone(), shape[1].clone()),
                Some(c) => {
                    let [o, n] = l.about(c, a, b);
                    let (o, n) = (set(&o), set(&n));
                    let (r, g): (BTreeSet<_>, BTreeSet<_>) = (o.intersection(&shape[0]).copied().collect(), n.intersection(&shape[1]).copied().collect());
                    let none = r.is_empty() && g.is_empty();
                    if none {
                        // what has no face of its own: everything that became different with it
                        if n.is_empty() && o.is_empty() { (shape[0].clone(), shape[1].clone()) } else if n.is_empty() || o.is_empty() { (o, n) } else { blue = n; (r, g) }
                    } else { (r, g) }
                }
                None => (shape[0].clone(), shape[1].clone()),
            };
            let any = !(red.is_empty() && green.is_empty() && blue.is_empty());
            let grey = Surface { color: if t.dark { [0.42, 0.45, 0.50] } else { [0.66, 0.69, 0.73] }, metal: 0.0, rough: 0.9 };
            // the whole of it, see-through so that what was inside shows
            let whole = if p.show == Show::Before { &l.old } else { &l.new };
            for q in whole {
                let i = Item { surface: grey, place: at(q, p.show != Show::Before), alpha: if any { 0.22 } else { 1.0 }, alpha_goal: if any { 0.22 } else { 1.0 }, edge_alpha: if any { 0.5 } else { 1.0 }, ghost: any, cap: false, ..Item::new(q.seen.mesh.clone()) };
                reach = reach.union(i.bounds());
                items.push(i);
                parts.push(None);
            }
            let mut put = |l: &[Piece], f: &BTreeSet<(usize, usize)>, new: bool, c: Color, alpha: f32| {
                let mut by: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
                for (b, i) in f { by.entry(*b).or_default().insert(*i); }
                for (b, faces) in by {
                    let Some(q) = l.get(b) else { continue };
                    let whole = faces.len() == q.seen.mesh.faces;
                    let mesh = if whole { q.seen.mesh.clone() } else { Arc::new(some(&q.seen.mesh, &faces)) };
                    let [r, g, bl] = rgb(c);
                    let i = Item { surface: Surface { color: [r, g, bl], metal: 0.0, rough: 0.7 }, place: at(q, new), alpha, alpha_goal: alpha, cap: false, ink: Some([c.0[0] * 0.7, c.0[1] * 0.7, c.0[2] * 0.7, 1.0]), hidden: 0.35, shadow: false, ..Item::new(mesh) };
                    spot = spot.union(i.bounds());
                    items.push(i);
                    parts.push(Some((new, faces.into_iter().map(|i| (b, i)).collect())));
                }
            };
            if p.show != Show::After { put(&l.old, &red, false, RED, if p.show == Show::Both { 0.62 } else { 1.0 }); }
            if p.show != Show::Before { put(&l.new, &green, true, GREEN, 1.0); put(&l.new, &blue, true, BLUE, 1.0); }
            reach = reach.union(spot);
        } else if let Some(w) = self.work() {
            // until something is known, the part as it is
            for q in w.bed.iter().flat_map(|b| &b.items).filter(|q| q.visible) { reach = reach.union(q.bounds()); parts.push(None); items.push(q.clone()); }
        }
        let (now, ms) = (self.clock, self.flight());
        let picked = self.differ.as_ref().is_some_and(|p| p.pick.is_some());
        let Some(p) = &mut self.differ else { return };
        p.on = key;
        p.parts = parts;
        let other = p.reach.is_none_or(|r| r.min.dist(reach.min) + r.max.dist(reach.max) > 1e-3 * reach.size().norm().max(1.0));
        p.reach = Some(reach);
        let Some(w) = self.work_mut() else { return };
        w.scene.mode = Mode::Normal;
        w.scene.items = items;
        w.scene.tris.clear();
        w.scene.look = if t.dark { app_stage::Look::DARK } else { app_stage::Look::LIGHT };
        let Some(b) = &mut w.bed else { return };
        b.reach = reach;
        b.pad = 1.25;
        w.moved = true;
        if w.room.w <= 0.0 { w.own_view = true; return; }
        if picked && !spot.is_empty() {
            // near enough to see it, and as much around it as is needed to know where it is
            let far = (spot.size().norm() * 1.7).max(reach.size().norm() * 0.22);
            let c = w.flight_end();
            let mut to = w.best(c.yaw, c.pitch, c.fov);
            (to.t, to.h) = (spot.center(), to.h.min(far));
            w.fly(to, now, ms);
            w.own_view = false;
        } else if other || !picked { let c = w.flight_end(); let to = w.best(c.yaw, c.pitch, c.fov); w.fly(to, now, ms); w.own_view = true; }
        self.dirty = true;
    }
    /// The colours of the window have changed.
    pub fn differ_shade(&mut self) { if let Some(p) = &mut self.differ { p.on.clear(); } self.differ_stage(); }

    // ---- choosing ----
    pub fn differ_pick(&mut self, i: Option<usize>) { if let Some(p) = &mut self.differ { p.pick = i; } self.dirty = true; self.differ_stage(); }
    fn differ_hop(&mut self, by: isize) {
        let Some(p) = self.differs() else { return };
        let l: Vec<usize> = p.list().iter().map(|c| c.0).collect();
        if l.is_empty() { return; }
        let at = p.pick.and_then(|k| l.iter().position(|i| *i == k));
        let i = match at { None => if by > 0 { 0 } else { l.len() - 1 }, Some(i) => (i as isize + by).rem_euclid(l.len() as isize) as usize };
        self.differ_pick(Some(l[i]));
        self.reveal = Some(app_ui::el::key(("differ", l[i])));
    }
    pub fn differ_over(&self) -> bool { self.differs().is_some_and(|p| p.hot.is_some()) }
    /// A file that is dropped on the page is compared. True if it was taken.
    pub fn differ_drop(&mut self, p: &Path) -> bool {
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if self.differs().is_none() || !(matches!(end.as_str(), "step" | "stp" | "p21") || end == crate::files::END || crate::foreign::other(&end).is_some()) { return false; }
        self.differ_with(Other::File(p.to_path_buf()));
        true
    }
    /// The change a place on the stage belongs to. The same once more: the next one there.
    fn differ_at(&self, at: Pt) -> Option<usize> {
        let (p, w) = (self.differs()?, self.work()?);
        let (x, y) = (f64::from(at.x - w.room.x), f64::from(at.y - w.room.y));
        let f = w.scene.face(&w.eye(), x, y)?;
        let (new, faces) = p.parts.get(f.item)?.as_ref()?;
        let body = faces.first()?.0;
        let (face, look, found) = ((body, f.face as usize), p.look()?, p.found.as_ref()?);
        let l: Vec<usize> = p.list().into_iter().filter(|(_, c)| c.item == look.item).filter(|(_, c)| look.about(c, &found.old.project, &found.new.project)[usize::from(*new)].contains(&face)).map(|c| c.0).collect();
        match p.pick.and_then(|k| l.iter().position(|i| *i == k)) { Some(i) => l.get((i + 1) % l.len()).copied(), None => l.first().copied() }
    }
    pub fn differ_on_stage(&mut self, r: &Raw) -> bool {
        if self.differs().is_none() { return false; }
        match r {
            Raw::Move(p, _) => { self.at = Some(*p); self.still = true; let hot = self.differ_at(*p); if let Some(q) = &mut self.differ && q.hot != hot { q.hot = hot; self.dirty = true; } true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                self.still = true;
                if d.button == 0 { let i = self.differ_at(d.at); self.differ_pick(i); if let Some(i) = i { self.reveal = Some(app_ui::el::key(("differ", i))); } }
                true
            }
            _ => false,
        }
    }
    pub fn differ_key(&mut self, k: &str) -> Option<bool> {
        self.differs()?;
        match k {
            "W" | "Down" => self.differ_hop(1),
            "Up" => self.differ_hop(-1),
            "B" => self.differ_show(Show::Before),
            "A" => self.differ_show(Show::After),
            "Space" => { let s = match self.differs()?.show { Show::Before => Show::After, _ => Show::Before }; self.differ_show(s); }
            "Enter" => { let i = self.differs()?.pick?; self.differ_take(i); }
            "F6" | "Home" | "0" | "?" | "F1" | "Tab" => return None,
            _ => return Some(false),
        }
        Some(true)
    }
    pub fn differ_escape(&mut self) -> bool {
        let Some(p) = self.differs() else { return false };
        if p.show != Show::Both { self.differ_show(Show::Both); } else if p.pick.is_some() { self.differ_pick(None); } else { self.close_differ(); }
        true
    }

    // ---- changing ----
    /// The project as it should be. Every part keeps its own undo, and the page one for all of it.
    fn differ_put(&mut self, q: Project) {
        let mut ids = vec![];
        for Thing { id, what } in q.items {
            ids.push(id);
            match self.works.iter_mut().find(|w| w.id == id) {
                Some(w) => {
                    let was = w.mark();
                    match (what, &mut w.asm) {
                        (What::Part(p), None) => if w.part != p { w.past.begin(&was); w.part = p; } else { continue },
                        (What::Assembly(d), Some(a)) => if a.doc != d || w.part.name != d.name { w.past.begin(&was); w.part.name.clone_from(&d.name); w.part.pic.clone_from(&d.pic); a.doc = d; } else { continue },
                        // a part that became an assembly is another thing
                        (what, _) => { let n = made(id, what); *w = n; continue; }
                    }
                    w.changed();
                    w.touched = self.clock;
                    let now = w.mark();
                    w.past.end(&now);
                }
                None => self.works.push(made(id, what)),
            }
        }
        // what stands open stays, or the page would stand on nothing
        let here = self.here;
        self.works.retain(|w| ids.contains(&w.id) || Some(w.id) == here);
        self.tabs.retain(|t| ids.contains(t) || Some(*t) == here);
        self.file.last = self.file.last.max(q.last);
        if !q.name.is_empty() && self.file.path.is_none() { self.file.name = q.name; }
        self.file.touch(self.clock);
        self.dirty = true;
        self.differ_tick();
    }
    pub fn differ_undo(&mut self) -> bool {
        let Some(q) = self.differ.as_mut().and_then(|p| p.back.pop()) else { return false };
        if let Some(p) = &mut self.differ { p.joined = None; }
        self.differ_put(q);
        self.tell(say!("It is as it was before"), None);
        true
    }
    fn differ_done(&mut self, before: Project, now: Project, said: Said) {
        if let Some(p) = &mut self.differ { p.back.push(before); }
        self.differ_put(now);
        let n = self.differ.as_ref().map_or(0, |p| p.back.len());
        self.tell_until(said, (say!("Undo"), crate::kit::act(|a| { a.differ_undo(); })), move |a| a.differs().is_none_or(|p| p.back.len() != n));
    }
    /// One thing as the other one has it.
    pub fn differ_take(&mut self, i: usize) {
        let Some((c, v, newer)) = self.differs().and_then(|p| Some((p.found.as_ref()?.changes.get(i)?.clone(), p.version.clone()?, p.newer))) else { return };
        if self.differs().is_some_and(|p| !p.can_take(&c)) { self.tell(say!("Only a shape is there, without the steps that made it"), None); return; }
        self.differ_take_at(&v.project, c.item, &c.at, if newer { say!("{} is as in the other one", c.name) } else { say!("{} is as it was before", c.name) });
    }
    fn differ_take_at(&mut self, other: &Project, item: u32, at: &At, said: Said) -> bool {
        let mine = self.project();
        match take(&mine, other, item, at) {
            Ok((q, also)) => {
                // by what came along one sees more than by the name alone
                let more = also.len().saturating_sub(2);
                let said = Said::join([said].into_iter().chain(also.into_iter().take(2)).chain((more > 0).then(|| say!("{more} more"))), ". ");
                if let Some(p) = &mut self.differ { p.pick = None; }
                self.differ_done(mine, q, said);
                true
            }
            Err(e) => { self.tell(e, None); false }
        }
    }
    /// Both changes in one project. `base`: the file both began with, if the person names it.
    pub fn differ_join(&mut self, base: Option<PathBuf>) {
        let Some(v) = self.differs().and_then(|p| p.version.clone()).filter(|v| !v.loose) else { return };
        let (mine, file, homes) = (self.project(), self.file.path.clone(), self.homes.clone());
        let states = self.states();
        self.worker.later(move |_| {
            let from = match base { Some(b) => open(&b).map(|v| v.like(&mine)).map(|v| Some((v.name.clone(), Arc::unwrap_or_clone(v.project)))), None => Ok(began(file.as_deref(), &homes, &mine, &v.project)) };
            let r = from.map(|f| f.map(|(n, b)| { let m = merge(&b, &mine, &v.project, Winner::Mine); (n, v.name.clone(), m) }));
            move |a: &mut App| {
                if a.states() != states || a.differs().is_none() { return; }
                match r {
                    Err(e) => a.tell(e, None),
                    Ok(None) => a.tell(say!("No earlier version is known that both began with"), Some((say!("Choose the file"), crate::kit::act(|a| a.ask_version(|a, p| a.differ_join(Some(p))))))),
                    Ok(Some((base, theirs, m))) => {
                        let before = a.project();
                        let n = m.clashes.len();
                        if let Some(p) = &mut a.differ { p.pick = None; p.joined = Some(Joined { base, theirs, clashes: m.clashes, done: BTreeSet::new() }); }
                        let said = if before == m.project { say!("All of theirs was in it already") } else if n == 0 { say!("Both are in it now") } else { say!("Both are in it now. {n} thing is to decide|Both are in it now. {n} things are to decide") };
                        a.differ_done(before, m.project, said);
                    }
                }
            }
        });
    }
    /// Something both had changed: theirs instead of yours.
    pub fn differ_decide(&mut self, i: usize) {
        let Some((c, v)) = self.differs().and_then(|p| Some((p.joined.as_ref()?.clashes.get(i)?.clone(), p.version.clone()?))) else { return };
        if self.differ_take_at(&v.project, c.item, &c.at, say!("{}: theirs is in it", c.what)) && let Some(j) = self.differ.as_mut().and_then(|p| p.joined.as_mut()) { j.done.insert(i); }
    }
    pub fn differ_settled(&mut self, i: usize) { if let Some(j) = self.differ.as_mut().and_then(|p| p.joined.as_mut()) { j.done.insert(i); } self.dirty = true; }
}
fn made(id: u32, what: What) -> Work {
    let (p, asm): (Part, Option<Assembly>) = match what { What::Part(p) => (p, None), What::Assembly(d) => (Part { pic: d.pic.clone(), ..Part::new(&d.name) }, Some(d)) };
    let mut w = Work::new(id, p);
    if let Some(d) = asm { w.asm = Some(Box::new(crate::asm::Asm::opened(d))); }
    w
}
