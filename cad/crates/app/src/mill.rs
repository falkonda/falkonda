//! The page that mills a part. The block lies in the vise or on its board as it will on the machine, every step can be looked at and played,
//! and what is shown is the finished G-code, read again and run on a simulated block.
use ecad_say::{Said, say};
use crate::app::App;
use crate::gcode::Text;
use crate::kit::{act, fmt};
use crate::num::Info;
use crate::bench::{Paint, axis, inks, stands, tool_mesh, ways_mesh};
use crate::work::{Work, vec};
use app_doc::materials::{Care, Group, material};
use app_doc::mill::{Cutter, Held, Mill as Asked, Sides, Zero};
use app_doc::names::Body as Name;
use app_doc::steps::Kind as Is;
use app_mill::{AS_DRAWN, Check, Film, Fix, Grade, Hold, Job, Kind, Lay, Machine, NEW, Now, Place, Plan, Roll, Shape, Stuff, Tool, Watch};
use app_stage::{Item, Mesh, Skins};
use app_ui::el::{Phase, Raw};
use kern_math::{Aabb3, Vec3};
use kern_occt::show::{Fine, show};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// So many squares the block has that is looked at.
const CELLS: usize = 45_000;
/// Planning begins when the hand has rested so long, ms.
const REST: f64 = 260.0;

pub type Key = (Name, u64);

/// The part as the planner takes it, with every side that makes sense.
pub struct Form { pub key: Key, points: Vec<[f64; 3]>, tri: Vec<[u32; 3]>, face: Vec<u32>, pub mesh: Arc<Mesh>, lays: Vec<Lay> }
impl Form { pub fn shape(&self) -> Shape<'_> { Shape { points: &self.points, tri: &self.tri, face: &self.face } } }

/// All that the G-code depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask { pub key: Key, pub turn: Place, pub job: Job, /** It stands in the text. */ pub name: String }
pub struct Done { pub ask: Ask, pub work: app_mill::Work, pub film: Film, pub tools: Vec<Tool>, pub ms: f64 }
impl Done {
    pub fn plan(&self) -> &Plan { &self.work.plan }
    pub fn bad(&self) -> bool { self.work.checks.iter().any(|c| c.grade == Grade::Bad) }
    /// Seconds that the tool moves, without what lies between the steps.
    pub fn cutting(&self) -> f64 { self.film.scenes.iter().map(|s| s.to - s.from).sum() }
    /// Which part of the scale a moment is, and back. Changes of the tool have no room on it.
    pub fn share(&self, t: f64) -> f64 { self.film.scenes.iter().map(|s| (t.min(s.to) - s.from).max(0.0)).sum::<f64>() / self.cutting().max(1e-9) }
    pub fn moment(&self, share: f64) -> f64 {
        let mut left = share.clamp(0.0, 1.0) * self.cutting();
        for s in &self.film.scenes { if left <= s.to - s.from { return s.from + left; } left -= s.to - s.from; }
        self.film.secs()
    }
}
/// What has been worked out so far. It stays when the page is closed.
#[derive(Default)]
pub struct Kept { forms: Vec<Arc<Form>>, done: Vec<Arc<Done>> }

struct Todo { ask: Ask, watch: Watch, since: f64 }
#[derive(Clone)]
pub struct Spot { pub check: Check, pub no: usize }
/// The text beside the stage.
pub struct Code { pub file: usize, pub text: Arc<Text>, of: usize, pub top: f64 }

/// What the stage was built for.
#[derive(Clone, PartialEq)]
struct Stood { dark: bool, form: Option<Key>, done: usize, side: usize, place: Place }
#[derive(Default)]
struct Slots { part: usize, skin: usize, ways: usize, tool: usize }

pub struct Page {
    pub work: u32,
    pub form: Option<Arc<Form>>, forming: Option<(Key, Arc<()>)>, /** There is nothing solid that could be milled. */ pub empty: bool,
    job: Option<Todo>, failed: Option<Ask>, pub done: Option<Arc<Done>>, last: Option<Ask>, rest: f64,
    /// The moment that is looked at, and whether it is simply the end.
    pub t: f64, pub end: bool,
    /// It runs, and so many times faster than the machine. 0: as fast as it takes to see all of it in a while.
    pub play: bool, pub pace: f64,
    /// The ways of the tool are drawn.
    pub ways: bool,
    /// The step whose numbers are open, and the one the pointer is on, by their names.
    pub open: Option<String>, pub hot: Option<String>,
    /// The tool whose numbers are open.
    pub tool: Option<String>,
    pub spot: Option<Spot>, pub code: Option<Code>,
    roll: Option<Roll>, stood: Option<Stood>, slots: Slots, reach: Option<Aabb3>,
    /// The moment the block on the stage shows, the step whose ways are drawn, and the tool that stands there.
    shown: Option<(usize, u64)>, drawn: Option<(usize, bool)>, held: Option<usize>, meshes: HashMap<usize, Vec<(Arc<Mesh>, Paint)>>,
}
impl Page {
    pub fn planning(&self) -> Option<(f64, f64)> { self.job.as_ref().map(|j| (f64::from(j.watch.share.load(Relaxed)) / 1000.0, j.since)) }
    /// What shows belongs to what is asked now.
    pub fn exact(&self) -> bool { self.job.is_none() && self.done.as_ref().is_some_and(|d| self.last.as_ref() == Some(&d.ask)) }
    pub fn now(&self) -> Option<Now> { let d = self.done.as_ref()?; d.film.at(if self.end { d.film.secs() } else { self.t }) }
}

pub fn body_of(w: &Work) -> Option<usize> {
    if w.pale { return None; }
    let fits = |s: &crate::worker::Shown| !s.solid.body.sheet && !w.part.look(s.solid.id).hide;
    w.part.mill.body.and_then(|b| w.shown.iter().position(|s| s.solid.id == b && fits(s))).or_else(|| w.shown.iter().position(fits))
}
/// What a material of the part is for a cutter. `None`: no cutter gets through it, or nobody has said what it is.
pub fn stuff_of(id: &str) -> Option<&'static str> {
    let m = material(id);
    Some(match m.group {
        Group::Aluminium => "alu", Group::Steel => "steel", Group::Stainless => "inox", Group::Iron => "iron", Group::Copper => "brass", Group::Titanium => "ti",
        Group::Other => match m.id { "az31" => "magnesium", "zamak" => "brass", _ => return None },
        Group::Printed | Group::Plastic => "plastic", Group::Glass if m.care == Care::Grain => "fibre", Group::Glass => return None, Group::Wood => "wood", Group::Board => "fibre",
    })
}
fn some(v: f64) -> Option<f64> { (v >= 0.0).then_some(v) }
fn more(v: f64) -> Option<f64> { (v > 0.0).then_some(v) }
/// What the planner is told.
pub fn job(q: &Asked, m: &Machine, s: &'static Stuff) -> Job {
    Job {
        most: more(q.spindle), hold: match q.held { Held::Best => None, Held::Vise => Some(Hold::Vise), Held::Plate => Some(Hold::Board) }, both: match q.sides { Sides::Best => None, Sides::One => Some(false), Sides::Both => Some(true) },
        side: some(q.around), above: some(q.above), below: some(q.below), grip: some(q.grip), tabs: (!q.tabs).then_some(false),
        tools: q.tools.iter().filter_map(|t| Some(app_mill::Pick { tool: Tool::read(&t.tool)?, turns: more(t.turns), feed: more(t.feed), deep: more(t.deep) })).collect(), only: q.only && !q.tools.is_empty(),
        more: some(q.leave), ridge: q.ridge.clamp(0.001, 1.0), zero: if q.zero == Zero::Middle { app_mill::Zero::Middle } else { app_mill::Zero::Corner }, table: q.table, hurry: (q.hurry / 100.0).clamp(0.05, 3.0), off: q.off.clone(),
        ..Job::new(m, s)
    }
}
/// Takes a body apart for the planner.
pub fn form(key: Key, body: &kern_occt::Body, mesh: Arc<Mesh>) -> Result<Form, Said> {
    // round faces in pieces of 2 µm, as a cutter sees every one of them
    let s = show(body, Fine { chord: 0.004, turn: 0.12, small: 0.0 }).map_err(|e| e.message)?;
    let mut of: HashMap<[u64; 3], u32> = HashMap::with_capacity(s.at.len());
    let mut points = vec![];
    let to: Vec<u32> = s.at.iter().map(|p| *of.entry([p.x, p.y, p.z].map(|v| (v + 0.0).to_bits())).or_insert_with(|| { points.push([p.x, p.y, p.z]); points.len() as u32 - 1 })).collect();
    let (mut tri, mut face) = (vec![], vec![]);
    for t in &s.tri { let q = t.map(|i| to[i as usize]); if q[0] != q[1] && q[1] != q[2] && q[2] != q[0] { tri.push(q); face.push(s.face[t[0] as usize]); } }
    let lays = app_mill::lays(Shape { points: &points, tri: &tri, face: &face }, None, None);
    if lays.is_empty() { return Err(say!("it has no size")); }
    Ok(Form { key, points, tri, face, mesh, lays })
}
/// Plans, writes, runs, and gets the film ready. `None` when it was stopped.
pub fn make(f: &Form, ask: Ask, watch: &Watch) -> Option<Done> {
    let began = std::time::Instant::now();
    let work = app_mill::make(f.shape(), &ask.turn, &ask.job, &ask.name, watch)?;
    let tools = app_mill::used(&work.plan);
    let film = Film::new(&work.plan, &work.files, &tools, &work.report, CELLS, watch)?;
    Some(Done { ask, work, film, tools, ms: began.elapsed().as_secs_f64() * 1000.0 })
}
/// Only small letters, numbers and lines: every control can read such a name.
fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in app_mill::plain(s).chars() { if c.is_ascii_alphanumeric() { o.push(c.to_ascii_lowercase()); } else if c == '.' && o.ends_with(|c: char| c.is_ascii_digit()) { o.push('.'); } else if !o.ends_with('-') && !o.is_empty() { o.push('-'); } }
    o.trim_end_matches(['-', '.']).to_string()
}

impl App {
    /// The page, if it is open for the part that shows.
    pub fn mills(&self) -> Option<&Page> { self.mill.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn mill_doc(&self) -> Option<&Asked> { Some(&self.work()?.part.mill) }
    pub fn machine(&self) -> &'static Machine { let own = self.mill_doc().map_or("", |p| &p.machine); app_mill::machine(if own.is_empty() { &self.set.mill } else { own }) }
    /// What the body is made of, for a cutter, if that is known.
    pub fn mill_made_of(&self) -> Option<&'static str> { let (w, f) = (self.work()?, self.mills()?.form.as_ref()?); stuff_of(w.part.material_of(f.key.0)) }
    pub fn mill_stuff(&self) -> &'static Stuff { let own = self.mill_doc().map_or("", |p| &p.stuff); app_mill::stuff(if own.is_empty() { self.mill_made_of().unwrap_or("alu") } else { own }) }
    /// All sides that make sense, the best first.
    pub fn mill_lays(&self) -> Vec<Lay> {
        let (Some(f), Some(d)) = (self.mills().and_then(|p| p.form.as_ref()), self.mill_doc()) else { return vec![] };
        let j = job(d, self.machine(), self.mill_stuff());
        let mut l = f.lays.clone();
        app_mill::rank(&mut l, j.hold, j.both);
        l
    }
    pub fn mill_turn(&self) -> Option<Place> {
        if let Some(m) = self.mill_doc()?.laid() { return Some([m[0], m[1], m[2], 0.0, m[3], m[4], m[5], 0.0, m[6], m[7], m[8], 0.0]); }
        Some(self.mill_lays().first()?.turn)
    }
    fn mill_ask(&self) -> Option<Ask> {
        let f = self.mills()?.form.as_ref()?;
        Some(Ask { key: f.key, turn: self.mill_turn()?, job: job(self.mill_doc()?, self.machine(), self.mill_stuff()), name: self.work()?.part.called() })
    }

    pub fn open_mill(&mut self) {
        if self.mills().is_some() { self.close_mill(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        if self.work().is_some_and(|w| w.asm.is_some()) { self.tell(say!("Open one of its parts first: this mills one part at a time"), None); return; }
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_flat();
        self.close_make();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        self.close_print();
        self.close_nest();
        self.close_differ();
        self.close_mill();
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        w.film = None;
        if w.cut.open { w.cut.open = false; w.show_cut(); }
        w.sel.clear();
        w.lay_bed();
        self.mill = Some(Page {
            work: w.id, form: None, forming: None, empty: false, job: None, failed: None, done: None, last: None, rest: clock - REST, t: 0.0, end: true, play: false, pace: 0.0, ways: true, open: None, hot: None, tool: None, spot: None, code: None,
            roll: None, stood: None, slots: Slots::default(), reach: None, shown: None, drawn: None, held: None, meshes: HashMap::new(),
        });
        (self.left, self.right) = (true, true);
        self.sized();
        self.mill_tick(0.0);
        self.mill_view(true);
    }
    pub fn close_mill(&mut self) {
        let Some(p) = self.mill.take() else { return };
        if let Some(j) = &p.job { j.watch.stop.store(true, Relaxed); }
        self.dirty = true;
        let n = self.milled.done.len();
        if n > 1 { self.milled.done.drain(..n - 1); }
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.clear_bed(t); }
    }
    pub fn mill_shade(&mut self) { self.mill_show(); }

    // ---- changing ----
    pub fn mill_change(&mut self, f: impl FnOnce(&mut Asked)) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        w.past.begin(&w.mark());
        f(&mut w.part.mill);
        if let Some(p) = &mut self.mill { (p.rest, p.spot) = (clock, None); }
        self.dirty = true;
    }
    pub fn mill_put(&mut self, f: impl FnOnce(&mut Asked)) { self.mill_change(f); self.settle(); }
    pub fn mill_on(&mut self, id: &'static str) { self.mill_put(|p| p.machine = id.into()); self.set.mill = id.into(); self.keep_settings(); }
    /// Lays another side up.
    pub fn mill_take(&mut self, turn: Place) { self.mill_put(|p| { p.lay = [0, 1, 2, 4, 5, 6, 8, 9, 10].map(|i| turn[i]).to_vec(); p.off.clear(); }); }
    pub fn mill_fix(&mut self, f: Fix) {
        match f {
            Fix::Machine(id) => self.mill_on(id),
            Fix::Hold(h) => self.mill_put(|p| p.held = if h == Hold::Vise { Held::Vise } else { Held::Plate }),
            Fix::Both => self.mill_put(|p| p.sides = Sides::Both),
            Fix::Turn => if let Some(t) = self.mill_turn() { self.mill_take(app_mill::quarter(&t, 1)); },
            Fix::Side(v) => self.mill_put(|p| p.around = v),
            Fix::Hurry(v) => self.mill_put(|p| p.hurry = v * 100.0),
            Fix::Tabs => self.mill_put(|p| p.tabs = true),
            Fix::AnyTool => self.mill_put(|p| p.only = false),
            Fix::AllSteps => self.mill_put(|p| p.off.clear()),
        }
    }
    /// A step is left out, or done again.
    pub fn mill_step_on(&mut self, id: &str) { let id = id.to_string(); self.mill_put(|p| if let Some(i) = p.off.iter().position(|q| *q == id) { p.off.remove(i); } else { p.off.push(id); }); }
    pub fn mill_reset(&mut self) { self.mill_put(|p| { let (m, s, l, b) = (std::mem::take(&mut p.machine), std::mem::take(&mut p.stuff), std::mem::take(&mut p.lay), p.body); *p = Asked { machine: m, stuff: s, lay: l, body: b, ..Default::default() }; }); if let Some(p) = &mut self.mill { p.tool = None; } self.tell(say!("The settings are as at the start"), Some((say!("Undo"), act(|a| a.undo())))); }
    /// One's own numbers for a tool, if there are any. A proposed one is told by its kind and size.
    pub fn mill_own(&self, id: &str) -> Option<usize> { let t = Tool::read(id)?; self.mill_doc()?.tools.iter().position(|q| Tool::read(&q.tool).is_some_and(|q| q.kind == t.kind && (q.d - t.d).abs() < 1e-6)) }
    pub fn mill_tool_add(&mut self, t: Tool) {
        let id = t.id();
        if self.mill_own(&id).is_none() { let q = id.clone(); self.mill_put(|p| p.tools.push(Cutter { tool: q, ..Default::default() })); }
        if let Some(p) = &mut self.mill { p.tool = Some(id); }
    }
    pub fn mill_tool_drop(&mut self, id: &str) { let Some(i) = self.mill_own(id) else { return }; self.mill_put(|p| { p.tools.remove(i); if p.tools.is_empty() { p.only = false; } }); if let Some(p) = &mut self.mill { p.tool = None; } }
    pub fn mill_tool_open(&mut self, id: &str) { if let Some(p) = &mut self.mill { p.tool = if p.tool.as_deref() == Some(id) { None } else { Some(id.into()) }; } self.dirty = true; }

    // ---- looking ----
    pub fn mill_go(&mut self, t: f64) {
        let Some(p) = &mut self.mill else { return };
        let Some(d) = &p.done else { return };
        let all = d.film.secs();
        (p.t, p.end, p.play) = (t.clamp(0.0, all), t >= all - 1e-9, false);
        self.mill_show();
        self.mill_code_here();
        self.dirty = true;
    }
    pub fn mill_play(&mut self) {
        let Some(p) = &mut self.mill else { return };
        self.dirty = true;
        if p.play { p.play = false; return; }
        if p.done.as_ref().is_none_or(|d| d.film.ways.is_empty()) { return; }
        if p.end { (p.t, p.end) = (0.0, false); }
        (p.play, p.spot) = (true, None);
    }
    /// How many times faster than the machine it plays.
    pub fn mill_pace(&self) -> f64 { let Some(p) = self.mills() else { return 1.0 }; if p.pace > 0.0 { p.pace } else { p.done.as_ref().map_or(1.0, |d| (d.cutting() / 45.0).max(1.0)) } }
    /// The scene of a step: which one, if it is done at all.
    pub fn mill_scene(&self, id: &str) -> Option<usize> { let d = self.mills()?.done.as_ref()?; d.film.scenes.iter().position(|s| d.plan().sides[s.side].ops[s.op].id == id) }
    /// Opens the numbers of a step and shows how it leaves the block.
    pub fn mill_step(&mut self, id: &str) {
        let k = self.mill_scene(id);
        let Some(p) = &mut self.mill else { return };
        self.dirty = true;
        if p.open.as_deref() == Some(id) { p.open = None; return; }
        p.open = Some(id.into());
        p.spot = None;
        if let Some(t) = k.and_then(|k| Some(p.done.as_ref()?.film.scenes.get(k)?.to)) { self.mill_go(t); }
    }
    pub fn mill_hover(&mut self, id: Option<String>) { if let Some(p) = &mut self.mill && p.hot != id { p.hot = id; self.mill_show(); self.dirty = true; } }
    pub fn mill_ways(&mut self) { if let Some(p) = &mut self.mill { p.ways = !p.ways; } self.mill_show(); self.dirty = true; }
    /// The step before or after this moment.
    fn mill_hop(&mut self, on: bool) {
        let Some(p) = self.mills() else { return };
        let Some(d) = &p.done else { return };
        let (t, all) = (if p.end { d.film.secs() } else { p.t }, &d.film.scenes);
        let to = if on { all.iter().map(|s| s.to).find(|e| *e > t + 1e-6) } else { Some(all.iter().map(|s| s.to).rev().find(|e| *e < t - 1e-6).unwrap_or(0.0)) };
        if let Some(t) = to { self.mill_go(t); }
    }
    /// So many moves of the tool on or back.
    fn mill_moves(&mut self, by: i64) {
        let Some(p) = self.mills() else { return };
        let (Some(d), Some(n)) = (&p.done, p.now()) else { return };
        let ends = &d.film.ends;
        // at the end of a move that one is done
        let done = n.way as i64 + i64::from(n.part >= 1.0 - 1e-9);
        let to = (done + by).clamp(0, ends.len() as i64);
        let t = if to == 0 { 0.0 } else { ends[to as usize - 1] };
        self.mill_go(t);
    }
    /// Flies to a place that a check is about. Asked again it goes on to the next one.
    pub fn mill_look(&mut self, c: &Check) {
        let (now, ms) = (self.clock, self.flight() * 1.25);
        let Some(p) = &mut self.mill else { return };
        let Some(d) = p.done.clone().filter(|_| !c.at.is_empty()) else { return };
        let no = p.spot.as_ref().filter(|s| s.check == *c).map_or(0, |s| (s.no + 1) % c.at.len());
        let at = vec(c.at[no]);
        // as it is when that side is done
        let t = d.film.scenes.iter().rfind(|s| s.side == c.side).map_or(d.film.secs(), |s| s.to);
        (p.t, p.end, p.play, p.open) = (t, t >= d.film.secs() - 1e-9, false, None);
        p.spot = Some(Spot { check: c.clone(), no });
        self.mill_show();
        let Some(w) = self.work_mut() else { return };
        let s = &d.plan().sides[c.side.min(d.plan().sides.len() - 1)];
        let cam = w.flight_end();
        let mut to = cam;
        (to.t, to.h) = (at, cam.h.min((s.part.size.iter().copied().fold(0.0, f64::max) * 0.45).clamp(12.0, 200.0)));
        to.pitch = to.pitch.max(0.7);
        w.fly(to, now, ms);
        w.own_view = false;
        self.dirty = true;
    }
    pub fn mill_view(&mut self, at_once: bool) {
        let (now, ms) = (self.clock, if at_once { 0.0 } else { self.flight() });
        let Some(w) = self.work_mut() else { return };
        if w.bed.is_none() { return; }
        let to = w.best(-62f64.to_radians(), 38f64.to_radians(), app_stage::cam::DEEP);
        w.fly(to, now, ms);
        w.own_view = true;
        self.dirty = true;
    }

    // ---- the pointer and the keys ----
    pub fn mill_on_stage(&mut self, r: &Raw) -> bool {
        if self.mills().is_none() { return false; }
        match r {
            Raw::Move(p, _) => { self.at = Some(*p); self.still = true; true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => { self.grab = None; self.still = true; true }
            _ => false,
        }
    }
    pub fn mill_key(&mut self, k: &str) -> Option<bool> {
        self.mills()?;
        let (up, far) = match k.strip_prefix("Shift ") { Some(k) => (k, true), None => (k, false) };
        match up {
            "Space" => self.mill_play(),
            "Up" | "Down" if !far => self.mill_hop(up == "Down"),
            "Left" | "Right" => self.mill_moves(if far { 25 } else { 1 } * if up == "Right" { 1 } else { -1 }),
            "W" if !far => self.mill_ways(),
            "G" if !far => self.mill_code(),
            "F6" | "Home" | "0" | "?" | "F1" | "Tab" if !far => return None,
            _ => return Some(false),
        }
        Some(true)
    }
    pub fn mill_escape(&mut self) -> bool {
        let Some(p) = &mut self.mill else { return false };
        self.dirty = true;
        if p.play { p.play = false; }
        else if p.spot.take().is_some() || p.open.take().is_some() || p.tool.take().is_some() { }
        else if p.code.is_some() { p.code = None; }
        else { self.close_mill(); }
        true
    }

    // ---- the text ----
    pub fn mill_code(&mut self) {
        self.dirty = true;
        let Some(p) = &mut self.mill else { return };
        if p.code.take().is_some() { return; }
        self.left = true;
        self.sized();
        let file = self.mills().and_then(|p| { let d = p.done.as_ref()?; Some(d.film.ways.get(if p.end { 0 } else { p.now()?.way })?.file) }).unwrap_or(0);
        self.mill_code_file(file);
        self.mill_code_here();
    }
    pub fn mill_code_file(&mut self, file: usize) {
        self.dirty = true;
        let Some(p) = &mut self.mill else { return };
        let Some(f) = p.done.as_ref().and_then(|d| d.work.files.get(file)) else { return };
        p.code = Some(Code { file, text: Arc::new(Text::new(f.text.clone())), of: p.done.as_ref().map_or(0, |d| Arc::as_ptr(d) as usize), top: 0.0 });
    }
    /// The line that runs at this moment: which file, and where in it.
    pub fn mill_line(&self) -> Option<(usize, usize)> { let p = self.mills()?; if p.end { return None; } let w = p.done.as_ref()?.film.ways.get(p.now()?.way)?; Some((w.file, w.line)) }
    /// The line that runs comes into view.
    pub fn mill_code_here(&mut self) {
        let (rows, line) = (self.code_rows() - 2.0, self.mill_line());
        let Some(c) = self.mills().and_then(|p| p.code.as_ref()) else { return };
        let Some((file, line)) = line else { return };
        if c.file != file { self.mill_code_file(file); }
        let Some(c) = self.mill.as_mut().and_then(|p| p.code.as_mut()) else { return };
        let l = line as f64;
        if l < c.top + 1.0 || l > c.top + rows - 2.0 { c.top = (l - rows / 3.0).floor().clamp(0.0, (c.text.len() as f64 - rows).max(0.0)); }
    }
    pub fn mill_code_scroll(&mut self, by: f64) {
        let rows = self.code_rows() - 2.0;
        if let Some(c) = self.mill.as_mut().and_then(|p| p.code.as_mut()) { c.top = (c.top + by).clamp(0.0, (c.text.len() as f64 - rows).max(0.0)); self.dirty = true; }
    }
    pub fn mill_code_go(&mut self, line: usize) { let Some(t) = self.mills().and_then(|p| p.done.as_ref()?.film.when(p.code.as_ref()?.file, line)) else { return }; self.mill_go(t); }

    // ---- files ----
    pub fn mill_name(&self) -> String { format!("{}.{}", slug(&format!("{} {}", self.work().map_or("part".into(), |w| w.part.called()), self.machine().short)), self.machine().control.end()) }
    pub fn mill_save(&mut self) {
        if !self.mills().is_some_and(|p| p.exact() && p.done.as_ref().is_some_and(|d| !d.work.files.is_empty())) { self.tell(say!("Wait until it is planned"), None); return; }
        let name = self.mill_name();
        crate::dialog::save(self, say!("Save the G-code"), Said::from(&name), (say!("G-code"), self.machine().control.end()), |a, p| a.mill_save_to(&p));
    }
    /// Every file that belongs to it, named after the first: the G-code, and what to do in which order.
    pub fn mill_files(&self, p: &Path) -> Vec<(PathBuf, String)> {
        let Some(d) = self.mills().and_then(|p| p.done.clone()).filter(|d| !d.work.files.is_empty()) else { return vec![] };
        let end = p.extension().map_or(self.machine().control.end().into(), |e| e.to_string_lossy().into_owned());
        let stem = p.file_stem().map_or("part".into(), |s| s.to_string_lossy().into_owned());
        let many = d.work.files.len() > 1;
        let mut files = d.work.files.clone();
        for f in &mut files { f.name = if many { format!("{stem}-{}", slug(f.name.strip_prefix(d.ask.name.as_str()).unwrap_or(&f.name))) } else { stem.clone() }; }
        let sheet = app_mill::sheet(d.plan(), &files, &d.work.checks, &d.ask.name).replace(&format!(".{}", d.plan().control().end()), &format!(".{end}"));
        let mut l: Vec<(PathBuf, String)> = files.into_iter().map(|f| (p.with_file_name(format!("{}.{end}", f.name)), f.text)).collect();
        l.push((p.with_file_name(format!("{stem}-setup.txt")), sheet));
        l
    }
    pub fn mill_save_to(&mut self, p: &Path) {
        let l = self.mill_files(p);
        let Some(first) = l.first().map(|f| f.0.clone()) else { return };
        self.dirty = true;
        self.worker.later(move |_| {
            // files of an earlier plan with other tools would be mistaken for these
            let old = strangers(&l);
            let mut r = Ok(());
            for (p, t) in &l { r = app_doc::file::replace(p, t.as_bytes()); if r.is_err() { break; } }
            let n = l.len() - 1;
            move |a: &mut App| match r {
                Err(e) => a.tell(&say!("The G-code could not be written: {e}"), None),
                Ok(()) => {
                    let q = first.clone();
                    let place = first.parent().map_or(String::new(), crate::files::short);
                    let s = if old > 0 { say!("Saved in {place}. Careful: {n} file of an earlier plan lies there too. Only run those named in the setup sheet|Saved in {place}. Careful: {n} files of an earlier plan lie there too. Only run those named in the setup sheet", n = old) } else { say!("{} and the setup sheet are in {place}. Read the sheet first", say!("{n} G-code file|{n} G-code files")) };
                    a.tell(&s, Some((say!("Show it"), act(move |a| a.show_file(&q)))));
                }
            }
        });
    }

    // ---- numbers ----
    pub fn mill_info(&self, k: &str) -> Option<Info> {
        let q = self.mill_doc()?;
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        // what is not chosen shows what is taken
        let p = self.mills().and_then(|p| p.done.as_ref()).map(|d| d.plan());
        let of = |v: f64, auto: f64| if v >= 0.0 { v } else { auto };
        let g = p.map_or([3.0, 1.0, 7.0], |p| p.margins);
        if let Some(k) = k.strip_prefix("mill t ") {
            let id = self.mills()?.tool.as_ref()?;
            let t = Tool::read(id)?;
            let own = self.mill_own(id).and_then(|i| q.tools.get(i));
            let run = app_mill::run(&t, self.mill_stuff(), self.machine(), q.hurry / 100.0, more(q.spindle));
            let real = p.and_then(|p| p.sides.iter().flat_map(|s| &s.ops).find(|o| o.tool.kind == t.kind && (o.tool.d - t.d).abs() < 1e-6)).map_or(run, |o| o.run);
            return match k {
                "d" => i(t.d, Is::Length, 0.1, 50.0, say!("Diameter")), "flute" => i(t.flute, Is::Length, 0.2, 300.0, say!("Length of its edges")), "teeth" => i(f64::from(t.teeth), Is::Count, 1.0, 12.0, say!("Flutes")),
                "turns" => i(own.filter(|o| o.turns > 0.0).map_or(real.turns.round(), |o| o.turns), Is::Count, 1.0, 60_000.0, say!("Turns a minute")),
                "feed" => i(own.filter(|o| o.feed > 0.0).map_or(real.feed.round(), |o| o.feed), Is::Count, 1.0, 30_000.0, say!("Feed")),
                "deep" => i(own.filter(|o| o.deep > 0.0).map_or(real.deep, |o| o.deep), Is::Length, app_mill::least_deep(&t), 100.0, say!("Depth of a cut")),
                _ => None,
            };
        }
        match k {
            "mill around" => i(of(q.around, g[0]), Is::Length, 0.0, 200.0, say!("Around the part")), "mill above" => i(of(q.above, g[1]), Is::Length, 0.0, 100.0, say!("Above the part")), "mill below" => i(of(q.below, g[2]), Is::Length, 0.0, 200.0, say!("Below the part")),
            "mill grip" => i(of(q.grip, p.map_or(5.0, |p| p.grip)), Is::Length, 1.0, 100.0, say!("Held by the jaws")),
            "mill leave" => i(of(q.leave, if self.machine().stiff < 0.3 { 0.15 } else { 0.2 }), Is::Length, 0.0, 3.0, say!("Stock to leave")), "mill ridge" => i(q.ridge, Is::Length, 0.001, 0.5, say!("Scallop height")),
            "mill hurry" => i(q.hurry, Is::Percent, 5.0, 300.0, say!("Feeds")), "mill spindle" => i(if q.spindle > 0.0 { q.spindle } else { self.machine().turns[1] }, Is::Count, 1.0, 60_000.0, say!("Fastest turns a minute")),
            _ => None,
        }
    }
    pub fn mill_number_step(&self, k: &str) -> Option<f64> { match k { "mill leave" => Some(0.05), "mill ridge" => Some(0.005), "mill hurry" => Some(5.0), "mill spindle" | "mill t turns" => Some(100.0), "mill t feed" => Some(10.0), "mill t deep" => Some(0.1), _ => None } }
    pub fn mill_number(&mut self, k: &str, v: f64) {
        if let Some(k) = k.strip_prefix("mill t ") {
            let Some(id) = self.mills().and_then(|p| p.tool.clone()) else { return };
            let Some(mut t) = Tool::read(&id) else { return };
            let at = self.mill_own(&id);
            let mut now = id.clone();
            match k {
                "d" => { let was = Tool::new(t.kind, t.d); let usual = (t.flute, t.teeth) == (was.flute, was.teeth); t.d = v; if usual { t = Tool::new(t.kind, v); } now = t.id(); }
                "flute" => { t.flute = v; now = t.id(); }
                "teeth" => { t.teeth = v.round().max(1.0) as u32; now = t.id(); }
                _ => {}
            }
            self.mill_change(|p| {
                let i = at.unwrap_or_else(|| { p.tools.push(Cutter { tool: now.clone(), ..Default::default() }); p.tools.len() - 1 });
                let q = &mut p.tools[i];
                match k { "turns" => q.turns = v.round(), "feed" => q.feed = v.round(), "deep" => q.deep = v, _ => q.tool = now.clone() }
            });
            if let Some(p) = &mut self.mill { p.tool = Some(now); }
            return;
        }
        self.mill_change(|p| match k { "mill around" => p.around = v, "mill above" => p.above = v, "mill below" => p.below = v, "mill grip" => p.grip = v, "mill leave" => p.leave = v, "mill ridge" => p.ridge = v, "mill hurry" => p.hurry = v, "mill spindle" => p.spindle = v.round(), _ => {} });
    }

    // ---- the work ----
    pub fn mill_tick(&mut self, ms: f64) -> bool {
        if self.mills().is_none() { return false; }
        let hand = self.live.as_ref().is_some_and(|l| l.moving) || self.work().is_some_and(|w| w.past.is_open());
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick) && !self.worker.building();
        if ready { self.mill_form(); }
        self.mill_work(hand);
        if self.mills().is_some_and(|p| p.job.is_some()) { self.dirty = true; }
        let mut busy = false;
        let pace = self.mill_pace();
        if let Some(p) = &mut self.mill && p.play && let Some(d) = &p.done {
            p.t += ms / 1000.0 * pace;
            // nobody has to wait for another tool here
            if let Some(w) = d.film.scenes.windows(2).find(|w| p.t > w[0].to && p.t < w[1].from) { p.t = w[1].from; }
            if p.t >= d.film.secs() { (p.t, p.end, p.play) = (d.film.secs(), true, false); }
            busy = true;
        }
        self.mill_show();
        if busy { self.mill_code_here(); }
        busy
    }
    fn mill_form(&mut self) {
        let (Some(p), Some(w)) = (&mut self.mill, self.works.iter().find(|w| Some(w.id) == self.here)) else { return };
        let Some(i) = body_of(w) else {
            if !p.empty { self.dirty = true; if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); } (p.empty, p.form, p.done, p.forming, p.spot, p.code, p.play) = (true, None, None, None, None, None, false); }
            return;
        };
        p.empty = false;
        let (id, mesh) = (w.shown[i].solid.id, w.shown[i].seen.mesh.clone());
        let key = (id, mesh.id);
        if p.form.as_ref().is_some_and(|f| f.key == key) { p.forming = None; return; }
        if p.form.is_some() { (p.form, p.done, p.spot, p.last, p.code, p.play) = (None, None, None, None, None, false); self.dirty = true; }
        if let Some(f) = self.milled.forms.iter().find(|f| f.key == key) { p.form = Some(f.clone()); p.forming = None; self.dirty = true; return; }
        if p.forming.as_ref().is_some_and(|f| f.0 == key) { return; }
        let still = Arc::new(());
        p.forming = Some((key, still.clone()));
        let (body, work) = (w.shown[i].solid.body.clone(), w.id);
        self.worker.quiet(move || {
            let r = form(key, &body, mesh);
            move |a: &mut App| {
                drop(still);
                match r {
                    Ok(f) => { a.milled.forms.push(Arc::new(f)); if a.milled.forms.len() > 4 { a.milled.forms.remove(0); } }
                    Err(e) => { a.tell(&say!("This body cannot be milled: {e}"), None); if let Some(p) = a.mill.as_mut().filter(|p| p.work == work) { p.empty = true; } }
                }
                a.dirty = true;
            }
        });
    }
    fn mill_work(&mut self, hand: bool) {
        let clock = self.clock;
        let Some(ask) = self.mill_ask() else { return };
        let Some(p) = &mut self.mill else { return };
        if p.last.as_ref() != Some(&ask) { if p.last.is_some() { p.rest = clock; } p.last = Some(ask.clone()); self.dirty = true; }
        let Some(f) = p.form.clone() else { return };
        // who broke off never gives an answer
        if p.job.as_ref().is_some_and(|j| Arc::strong_count(&j.watch.stop) == 1) { p.failed = p.job.take().map(|j| j.ask); self.dirty = true; }
        if p.done.as_ref().is_none_or(|d| d.ask != ask) && let Some(d) = self.milled.done.iter().find(|d| d.ask == ask).cloned() { p.put(d); self.dirty = true; }
        if p.done.as_ref().is_some_and(|d| d.ask == ask) { if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); } return; }
        if p.failed.as_ref() == Some(&ask) || p.job.as_ref().is_some_and(|j| j.ask == ask) { return; }
        // the old plan is no use any more, but the new one waits until the hand rests
        if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); }
        if hand || p.done.is_some() && clock < p.rest + REST { return; }
        let watch = Watch::default();
        p.job = Some(Todo { ask: ask.clone(), watch: watch.clone(), since: clock });
        let work = p.work;
        self.dirty = true;
        self.worker.quiet(move || {
            let d = make(&f, ask, &watch);
            move |a: &mut App| {
                let Some(d) = d.map(Arc::new) else { return };
                a.dirty = true;
                a.milled.done.push(d.clone());
                if a.milled.done.len() > 3 { a.milled.done.remove(0); }
                let Some(p) = a.mill.as_mut().filter(|p| p.work == work && p.job.as_ref().is_some_and(|j| Arc::ptr_eq(&j.watch.stop, &watch.stop))) else { return };
                p.job = None;
                p.put(d);
                a.mill_show();
            }
        });
    }
    pub fn mill_wake(&self) -> Option<f64> {
        let p = self.mills()?;
        if p.job.is_some() || p.forming.is_some() { return Some(self.clock + 60.0); }
        (!p.exact() && self.clock < p.rest + REST).then_some(p.rest + REST + 1.0)
    }
    pub fn mill_busy(&self) -> bool { self.mills().is_some_and(|p| !p.empty && (p.form.is_none() || p.job.is_some() || !p.exact() && (p.failed.is_none() || p.failed != p.last))) }

    // ---- the stage ----
    fn mill_show(&mut self) {
        if self.mills().is_none() { return; }
        let (t, clock, ms) = (self.t, self.clock, self.flight());
        let here = self.here;
        let turn = self.mill_turn();
        let hot = self.mills().and_then(|p| p.hot.clone()).and_then(|id| self.mill_scene(&id));
        let machine = self.machine();
        let stuff = self.mill_stuff();
        let (Some(p), Some(w)) = (&mut self.mill, self.works.iter_mut().find(|w| Some(w.id) == here)) else { return };
        let q = inks(t.dark);
        // while another plan is made for another side the part alone turns there at once
        let done = p.done.clone().filter(|d| p.last.as_ref().is_none_or(|l| l.key == d.ask.key && l.turn == d.ask.turn));
        let now = done.as_ref().and_then(|_| p.now());
        let side = now.map_or(done.as_ref().map_or(0, |d| d.plan().sides.len() - 1), |n| n.side);
        let place = match (&done, &p.form, turn) {
            (Some(d), ..) => d.plan().sides[side].place,
            (None, Some(f), Some(m)) => { let (lo, _) = app_mill::reach(f.shape(), &m); let mut m = m; for k in 0..3 { m[4 * k + 3] -= lo[k]; } m }
            _ => AS_DRAWN,
        };
        let stood = Stood { dark: t.dark, form: p.form.as_ref().map(|f| f.key), done: done.as_ref().map_or(0, |d| Arc::as_ptr(d) as usize), side, place };
        if p.stood.as_ref() != Some(&stood) {
            let s = done.as_ref().map(|d| &d.plan().sides[side]);
            let mut l = stands(s, q);
            p.slots.part = l.len();
            if let Some(f) = &p.form { l.push(Item { place: crate::print::transform(&place), surface: q.part(stuff), cut: false, cap: false, shadow: true, ..Item::new(f.mesh.clone()) }); }
            p.slots.skin = l.len();
            l.push(Item { visible: false, ..q.raw.item(Arc::new(Mesh::bare(vec![], vec![], 2, vec![]))) });
            p.slots.ways = l.len();
            for c in [q.way, q.air] { l.push(Item { visible: false, show_edges: true, ink: Some(c), width: 1.25, edge_alpha: 1.0, ..q.raw.item(Arc::new(Mesh::bare(vec![], vec![], 1, vec![]))) }); }
            p.slots.tool = l.len();
            let mut reach = l.iter().filter(|i| i.visible && !i.ghost).fold(Aabb3::EMPTY, |b, i| b.union(i.bounds()));
            if let Some(s) = s { reach = Aabb3 { min: Vec3::new(s.lo[0] - 14.0, s.lo[1] - 22.0, s.lo[2] - 12.0), max: Vec3::new(s.hi[0] + 14.0, s.hi[1] + 22.0, s.hi[2] + 6.0) }; }
            w.scene.items = l;
            w.scene.look = if t.dark { app_stage::Look::DARK } else { app_stage::Look::LIGHT };
            if let Some(b) = &mut w.bed { b.words = vec![]; }
            (p.stood, p.shown, p.drawn, p.held) = (Some(stood), None, None, None);
            let first = p.reach.is_none();
            if p.reach.is_none_or(|r| r.min.dist(reach.min) + r.max.dist(reach.max) > 0.5) && !reach.is_empty() {
                p.reach = Some(reach);
                if let Some(b) = &mut w.bed { (b.reach, b.pad, b.free, b.low) = (reach, 1.06, 44.0, 84.0); }
                if w.own_view && w.room.w > 0.0 { let c = w.flight_end(); let to = w.best(c.yaw, c.pitch, c.fov); w.fly(to, clock, if first { 0.0 } else { ms }); }
            }
            w.moved = true;
        }
        let Some((d, n)) = done.as_ref().zip(now) else { return };
        // ---- the block at this moment ----
        let shown = (n.way, n.part.to_bits());
        if p.shown != Some(shown) {
            d.film.roll(&mut p.roll, &n);
            if let Some(r) = &p.roll {
                let s = d.film.skin(r);
                let v = s.v.iter().map(|(p, n, f)| [p[0], p[1], p[2], n[0], n[1], n[2], f32::from_bits(*f)]).collect();
                if let Some(i) = w.scene.items.get_mut(p.slots.skin) {
                    i.visible = !s.tri.is_empty();
                    i.set_mesh(Arc::new(Mesh::bare(v, s.tri, 2, vec![])));
                    i.skins = Skins::new(vec![Some(q.raw.surface()), Some(q.cut.surface())]);
                }
            }
            p.shown = Some(shown);
            w.moved = true;
        }
        // ---- the ways of one step ----
        let open = p.open.as_deref().and_then(|id| d.film.scenes.iter().position(|s| d.plan().sides[s.side].ops[s.op].id == id));
        // a step of the other side has its ways on the other side
        let draw = hot.or(if p.end { open } else { Some(n.scene) }).filter(|k| d.film.scenes.get(*k).is_some_and(|s| s.side == side)).filter(|_| p.ways || hot.is_some()).map(|k| (k, true));
        if p.drawn != draw {
            let l = draw.map_or([vec![], vec![]], |(k, _)| d.film.lines(k, 60_000));
            for (j, l) in l.into_iter().enumerate() { if let Some(i) = w.scene.items.get_mut(p.slots.ways + j) { i.visible = !l.is_empty(); i.set_mesh(Arc::new(ways_mesh(l))); } }
            p.drawn = draw;
            w.moved = true;
        }
        // ---- the tool ----
        let held = (!p.end).then_some(n.tool);
        if p.held != held {
            w.scene.items.truncate(p.slots.tool);
            if let Some(t) = held && let Some(tool) = d.tools.get(t) { let l = p.meshes.entry(t).or_insert_with(|| tool_mesh(tool, machine, q)); w.scene.items.extend(l.iter().map(|(m, c)| c.item(m.clone()))); }
            p.held = held;
            w.moved = true;
        }
        let at = kern_math::Transform::translation(vec(n.at));
        for i in w.scene.items.iter_mut().skip(p.slots.tool) { if i.place != at { i.place = at; w.moved = true; } }
    }
    /// Where the machine counts from on the side that shows, and the ends of its three axes.
    pub fn mill_axes(&self) -> Option<[Vec3; 4]> { let p = self.mills()?; let d = p.done.as_ref()?; let s = d.plan().sides.get(p.now().map_or(0, |n| n.side))?; Some(axis(s)) }
}
impl Page {
    /// Shows a new plan. Who looked at a step sees the same one.
    fn put(&mut self, d: Arc<Done>) {
        let was = if self.end { None } else { self.done.as_ref().zip(self.now()).and_then(|(o, n)| { let s = o.film.scenes.get(n.scene)?; Some((o.plan().sides[s.side].ops[s.op].id.clone(), ((self.t - s.from) / (s.to - s.from).max(1e-9)).clamp(0.0, 1.0))) }) };
        match was.and_then(|(id, k)| d.film.scenes.iter().find(|s| d.plan().sides[s.side].ops[s.op].id == id).map(|s| s.from + (s.to - s.from) * k)) { Some(t) => self.t = t, None => (self.end, self.play, self.t) = (true, false, d.film.secs()) }
        (self.roll, self.shown, self.spot) = (None, None, None);
        self.meshes.clear();
        // the text that is open is that of the new plan
        if let Some(c) = &mut self.code && c.of != Arc::as_ptr(&d) as usize { match d.work.files.get(c.file).or(d.work.files.first()) { Some(f) => { c.text = Arc::new(Text::new(f.text.clone())); c.of = Arc::as_ptr(&d) as usize; c.file = c.file.min(d.work.files.len() - 1); c.top = c.top.min(c.text.len().saturating_sub(1) as f64); } None => self.code = None } }
        self.done = Some(d);
    }
}
/// How many files of an earlier save lie beside these, under names that look as if they belonged to them.
fn strangers(l: &[(PathBuf, String)]) -> usize {
    let (Some(sheet), Some(first)) = (l.last(), l.first()) else { return 0 };
    let Some(stem) = sheet.0.file_name().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix("setup.txt")) else { return 0 };
    let Some(all) = sheet.0.parent().and_then(|p| std::fs::read_dir(if p.as_os_str().is_empty() { Path::new(".") } else { p }).ok()) else { return 0 };
    let of = |s: &str| s.strip_prefix(stem).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) || r.starts_with("side-"));
    all.flatten().filter(|e| { let p = e.path(); p.extension() == first.0.extension() && p.file_name().and_then(|n| n.to_str()).is_some_and(of) && !l.iter().any(|q| q.0.file_name() == p.file_name()) }).count()
}

/// All that the page says, as text.
pub fn report(a: &App) -> Result<String, Said> {
    use std::fmt::Write;
    let (p, w) = (a.mills().ok_or(say!("the page for milling is not open"))?, a.work().ok_or(say!("no part is open"))?);
    if p.empty { return Err(say!("the part has no solid that could be milled")); }
    let d = p.done.as_ref().filter(|_| p.exact()).ok_or(say!("this part cannot be planned"))?;
    let (pl, m) = (d.plan(), a.machine());
    let mut s = format!("{}, {}, {}\n", w.part.called(), m.name, pl.job.stuff.name);
    let size = |i: usize| { let q = &pl.sides[i]; [0, 1, 2].map(|k| fmt(q.hi[k] - q.lo[k], 1)).join(" x ") };
    let _ = writeln!(s, "  {} {} mm, {}, {}", if pl.hold == Hold::Board { "plate" } else { "block" }, size(0), if pl.sides.len() > 1 { "both sides" } else { "one side" }, app_mill::hours(pl.secs()).english());
    for (i, q) in pl.sides.iter().enumerate() { for o in q.ops.iter().filter(|o| o.on) { let _ = writeln!(s, "  side {}: {}, {}, {}", i + 1, o.step.name().english(), o.tool.name().english(), lasts(o.secs).english()); } }
    for c in &d.work.checks { let _ = writeln!(s, "  {} {}{}", match c.grade { Grade::Bad => "x", Grade::Warn => "!", Grade::Good => "+" }, c.say.english(), c.fix.as_ref().map_or(String::new(), |f| format!(" ({})", f.say().english()))); }
    let _ = writeln!(s, "  {NEW}");
    Ok(s.trim_end().into())
}
/// Seconds where they matter.
pub fn lasts(s: f64) -> Said { if s < 99.5 { Said::measure(format!("{} s", fmt(s, 0))) } else { app_mill::hours(s) } }
/// The kinds of tools with what they are for, in the order they are used.
pub fn use_of(k: Kind) -> Said { match k { Kind::Flat => say!("Clears material, floors and upright walls"), Kind::Ball => say!("Curved faces"), Kind::Point => say!("Breaks edges and marks holes"), Kind::Drill => say!("Holes of its own size") } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_for_every_control() { assert_eq!(["My Pärt (2)", " side 1 2 End mill 6.5 mm", "a/b..", "…"].map(slug), ["my-part-2", "side-1-2-end-mill-6.5-mm", "a-b", ""]); }
    #[test]
    fn every_material_is_told() {
        for m in app_doc::materials::MATERIALS { if let Some(s) = stuff_of(m.id) { assert_eq!(app_mill::stuff(s).id, s, "{}", m.id); } else { assert!(matches!(m.group, Group::Glass | Group::Other), "{}", m.id); } }
    }
}
