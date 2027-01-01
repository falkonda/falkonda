//! The page that gets a part ready for a 3D printer. The part stands on the real plate and is sliced beside the window: every strand can be
//! looked at, the best side is found by slicing all of them, and what will go wrong is said together with a way out.
use ecad_say::{Said, say, word};
use crate::app::App;
use crate::kit::{Entry, act, entry, fmt};
use crate::num::Info;
use crate::plate::{GREY, Group, inks, names, nozzle, plate, props, rod, room, skins};
use crate::work::{Work, vec};
use app_doc::names::Body as Name;
use app_doc::print::{Inside, Print as Asked};
use app_doc::steps::{Chamfer, Does, Kind as Is, Pick};
use app_print::{AS_DRAWN, Also, Check, Filament, Fix, Note, Pattern, Place, Print, Printer, Settings, Shape, Side, Watch, Weave, around, checks, laid, slice, weave, weigh};
use app_stage::{Cam, Cut, Item, Mesh, Surface};
use app_ui::el::{Phase, Raw};
use app_ui::geom::Pt;
use kern_math::{Aabb3, Frame, Transform, Vec3};
use kern_occt::show::{Fine, Sits, show};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Strands may take this much room on the graphics card, in bytes. What nobody can see is left out first.
const ROOM: usize = 220 << 20;
/// A shape that is sliced faster than this many ms follows the hand.
const QUICK: f64 = 250.0;
/// Between the parts that stand side by side, mm.
const APART: f64 = 24.0;

/// Which body of the part, and which build of it.
pub type Key = (Name, u64);

/// The part as the slicer takes it.
pub struct Form { pub key: Key, points: Vec<[f32; 3]>, tri: Vec<[u32; 3]>, pub mesh: Arc<Mesh>, /** The curved faces: places on each, and which way it looks there. */ curved: Vec<Vec<(Vec3, Vec3)>>, /** The best side as far as it can be told at once. */ guess: Place }
impl Form { pub fn shape(&self) -> Shape<'_> { Shape { points: &self.points, tri: &self.tri } } }

/// All that a print depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask { pub key: Key, pub turn: Place, pub deg: f64, pub set: Settings }

/// A finished print, with all that the page shows of it.
pub struct Done {
    pub ask: Ask, pub print: Print, pub weave: Weave, pub meshes: Vec<Arc<Mesh>>, /** How long it took. */ pub ms: f64,
    /// Seconds for every group, the same for each layer, and the slowest layer.
    pub groups: [f64; 6], pub shares: Vec<[f32; 6]>, pub slowest: f64,
    pub checks: Vec<Check>, pub tip: Option<Said>,
}

/// A side that was tried: with which settings, where it lies, and what would hold it up.
#[derive(Clone)]
pub struct Tried { pub side: Side, set: Settings, pub place: Place, pub lo: [f64; 3], pub hi: [f64; 3], props: Option<Arc<Mesh>> }
/// All sides of one shape.
pub struct Sides { pub key: Key, pub turns: Vec<Place>, pub all: Vec<Tried>, /** The one that is taken as long as nobody chooses. */ pub auto: Place }
impl Sides { pub fn ready(&self) -> bool { self.all.len() >= self.turns.len() } }

/// What has been worked out so far. It stays when the page is closed.
#[derive(Default)]
pub struct Kept { pub forms: Vec<Arc<Form>>, pub done: Vec<Arc<Done>>, pub sides: Vec<Sides> }

struct Job { ask: Ask, watch: Watch, since: f64 }
pub struct Compare { pub sel: Place, pub hot: Option<usize>, cam: Cam, own: bool, /** The sides in the order they stand, from the back, and where on the plate. */ pub row: Vec<(Side, Place, [f64; 3], [f64; 3])> }
/// A check that is being shown: which, and which of its places.
#[derive(Clone)]
pub struct Spot { pub check: Check, pub no: usize }

/// What the stage was built for. Something else needs new things there.
#[derive(Clone, PartialEq)]
struct Stood { printer: &'static str, dark: bool, form: Option<Key>, place: Place, done: usize, plain: bool, lit: Option<Group>, row: Option<Vec<(Place, f64)>>, strand: Option<(usize, usize)>, /** So thick is the picked strand at least, mm: it is seen from afar as well. */ bold: f64, over: (Option<Place>, Option<usize>) }

pub struct Page {
    pub work: u32,
    pub form: Option<Arc<Form>>, forming: Option<(Key, Arc<()>)>,
    /// There is nothing solid that could be printed.
    pub empty: bool,
    job: Option<Job>, failed: Option<Ask>, pub done: Option<Arc<Done>>,
    /// The side that is being tried.
    trying: Option<(Place, Watch)>,
    /// Since when nothing was changed, and whether anything was.
    rest: f64, last: Option<Ask>, touched: bool,
    /// The layer that is looked at, how much of it is laid, and whether it is simply the last one.
    pub at: usize, pub part: f64, pub all: bool,
    /// It grows by itself: ms for a layer.
    pub play: Option<f64>,
    /// The plain part instead of its strands.
    pub plain: bool,
    pub lit: Option<Group>, pub lock: Option<Group>,
    pub compare: Option<Compare>, pub ring: bool, pub strand: Option<(usize, usize)>, pub spot: Option<Spot>,
    pub code: Option<crate::gcode::Code>, pub send: Option<crate::send::Sending>,
    /// Where the part lies for what was asked last.
    lies: Option<(Ask, Place)>,
    stood: Option<Stood>, slots: Slots, reach: Option<Aabb3>,
    /// The middle of the part on the plate, and how far the ring stands from it.
    foot: Option<(f64, f64, f64)>,
    /// The ring is being pulled: from where, and how far it is turned.
    turning: Option<(f64, f64)>, near: bool,
    /// Where the grip of the scale is while it goes in fine steps.
    pub slide: Option<f64>,
}
/// The ring that turns the part.
pub struct Ring { pub mid: Vec3, pub r: f64, pub deg: f64 }
impl Ring { pub fn at(&self, deg: f64) -> Vec3 { let (s, c) = deg.to_radians().sin_cos(); self.mid + Vec3::new(c, s, 0.0) * self.r } }
#[derive(Default)]
struct Slots { body: usize, strands: std::ops::Range<usize>, nozzle: usize, tip: Option<Arc<Mesh>> }

impl Page {
    /// The pointer is over something that a click takes.
    pub fn points(&self) -> bool { self.near || self.compare.as_ref().is_some_and(|c| c.hot.is_some()) }
    pub fn layers(&self) -> usize { self.done.as_ref().map_or(0, |d| d.print.layers.len()) }
    pub fn slicing(&self) -> Option<(f64, f64)> { self.job.as_ref().map(|j| (f64::from(j.watch.share.load(Relaxed)) / 1000.0, j.since)) }
    /// The numbers belong to what is asked now.
    pub fn exact(&self) -> bool { self.job.is_none() && self.done.as_ref().is_some_and(|d| self.last.as_ref() == Some(&d.ask)) }
}

pub fn transform(p: &Place) -> Transform {
    let col = |k: usize| Vec3::new(p[k], p[4 + k], p[8 + k]);
    Frame::new(col(3), col(2), col(0)).map_or(Transform::IDENTITY, |f| Transform::from_frame(&f))
}
fn turned(m: [f64; 9]) -> Place { [m[0], m[1], m[2], 0.0, m[3], m[4], m[5], 0.0, m[6], m[7], m[8], 0.0] }
/// Half a turn further it lies on the same lines.
pub fn half(deg: f64) -> f64 { let d = deg.rem_euclid(180.0); if d > 179.99 { 0.0 } else { d } }

/// The body that is printed: the one that was chosen, or the first that is solid and shows.
pub fn body_of(w: &Work) -> Option<usize> {
    if w.pale { return None; }
    let fits = |s: &crate::worker::Shown| !s.solid.body.sheet && !w.part.look(s.solid.id).hide;
    w.part.print.body.and_then(|b| w.shown.iter().position(|s| s.solid.id == b && fits(s))).or_else(|| w.shown.iter().position(fits))
}
/// What the slicer is told. Nothing that is only money is in it, so that a new price changes nothing.
pub fn settings(q: &Asked, p: &Printer, f: &Filament) -> Settings {
    Settings {
        layer: q.layer, first: (q.layer + 0.05).clamp(0.2, 0.28), width: q.width, walls: q.walls as usize, top: q.top as usize, bottom: q.bottom as usize, infill: q.infill / 100.0,
        pattern: match q.inside { Inside::Gyroid => Pattern::Gyroid, Inside::Lines => Pattern::Lines, Inside::Triangles => Pattern::Triangles },
        support: q.support, angle: q.angle, brim: q.brim, hole: if q.holes { widen(q, p) } else { 0.0 }, price: 0.0, ..Settings::default()
    }.on(p, f).sound()
}
/// How much wider holes are made on this printer.
pub fn widen(q: &Asked, p: &Printer) -> f64 { if q.grow < 0.0 { p.hole } else { q.grow } }

/// Takes a body apart for the slicer, finer than it is shown.
pub fn form(key: Key, body: &kern_occt::Body, mesh: Arc<Mesh>, set: &Settings, z: f64) -> Result<Form, Said> {
    let s = show(body, Fine { chord: 0.02, turn: 0.25, small: 0.0 }).map_err(|e| e.message)?;
    let mut curved: Vec<Vec<(Vec3, Vec3)>> = vec![vec![]; s.faces.len()];
    for (i, f) in s.face.iter().enumerate() { if s.faces.get(*f as usize).is_some_and(|f| !matches!(f.sits, Sits::Plane { .. })) { curved[*f as usize].push((s.at[i], s.out[i])); } }
    curved.retain(|l| !l.is_empty());
    let (at, tri) = crate::export::join(&s.at, &s.tri);
    let points: Vec<[f32; 3]> = at.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
    let guess = app_print::guess(Shape { points: &points, tri: &tri }, set, z);
    Ok(Form { key, points, tri, mesh, curved, guess })
}
/// A lying round edge touches the plate: it begins almost flat there.
fn round_below(f: &Form, at: &Place) -> bool {
    let m = transform(at);
    f.curved.iter().any(|l| {
        // it leaves the plate flat and gets steep; one that looks up as well is a whole shaft or a ball that lies there
        let (mut flat, mut steep) = (false, false);
        for (p, out) in l {
            let (z, up) = (m.point(*p).z, m.direction(*out).z);
            if z > 12.0 || up > 0.3 { return false; }
            flat |= z < 0.02 && up < -0.95;
            steep |= z > 0.02 && up > -0.5;
        }
        flat && steep
    })
}
/// Slices, and gets everything ready that the page shows. None when it was stopped.
pub fn make(f: &Form, ask: Ask, p: &'static Printer, of: &'static Filament, watch: &Watch, see: bool) -> Option<Done> {
    let began = std::time::Instant::now();
    let place = laid(f.shape(), &ask.turn, ask.deg, &ask.set);
    let print = slice(f.shape(), Some(&place), &ask.set, watch)?;
    let ms = began.elapsed().as_secs_f64() * 1000.0;
    let mut w = weave(&print, if see { ROOM } else { 0 }, watch)?;
    let meshes = w.braids.iter_mut().map(|b| Arc::new(Mesh::bare(std::mem::take(&mut b.v), std::mem::take(&mut b.tri), app_print::FIRST as usize + 1, vec![]))).collect();
    let mut groups = [0.0; 6];
    let shares: Vec<[f32; 6]> = print.layers.iter().enumerate().map(|(i, l)| {
        let mut s = [0.0f64; 6];
        for q in &l.steps { s[Group::of(q.run.kind, i == 0) as usize] += q.run.time * l.slow; }
        s[Group::Moves as usize] = (l.time - s.iter().sum::<f64>()).max(0.0);
        for (a, b) in groups.iter_mut().zip(s) { *a += b; }
        s.map(|v| v as f32)
    }).collect();
    let slowest = print.layers.iter().skip(usize::from(print.layers.len() > 1)).map(|l| l.time).fold(0.0, f64::max);
    let full = print.notes.iter().any(|n| matches!(n, Note::TooTall | Note::TooLong { .. } | Note::Corner { .. }));
    let also = Also { round: round_below(f, &place), roomier: full.then(|| app_print::roomier(f.shape(), &ask.turn, p, &ask.set)).flatten() };
    let checks = checks(&print, p, of, &also);
    let tip = app_print::tip(&print);
    Some(Done { ask, print, weave: w, meshes, ms, groups, shares, slowest, checks, tip })
}

// ---- the page ----

impl App {
    /// The page, if it is open for the part that shows.
    pub fn prints(&self) -> Option<&Page> { self.print.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn print_doc(&self) -> Option<&Asked> { Some(&self.work()?.part.print) }
    pub fn printer(&self) -> &'static Printer { let own = self.print_doc().map_or("", |p| &p.printer); app_print::printer(if own.is_empty() { &self.set.printer } else { own }) }
    pub fn filament(&self) -> &'static Filament { let own = self.print_doc().map_or("", |p| &p.filament); app_print::filament(if own.is_empty() { &self.set.filament } else { own }) }
    pub fn print_sides(&self) -> Option<&Sides> { let k = self.prints()?.form.as_ref()?.key; self.sliced.sides.iter().find(|s| s.key == k) }
    /// The side that is down now.
    pub fn print_turn(&self) -> Option<Place> { self.print_doc()?.laid().map(turned).or_else(|| Some(self.print_sides()?.auto)) }
    fn print_ask(&self) -> Option<Ask> {
        let (d, f) = (self.print_doc()?, self.prints()?.form.as_ref()?);
        Some(Ask { key: f.key, turn: self.print_turn()?, deg: d.turn, set: settings(d, self.printer(), self.filament()) })
    }
    /// All sides that were tried, the best first. The one that is down has the numbers of the print itself.
    pub fn print_ranked(&self) -> Vec<Side> {
        let (Some(s), Some(p)) = (self.print_sides(), self.prints()) else { return vec![] };
        let mut l: Vec<Side> = s.all.iter().map(|t| t.side.clone()).collect();
        app_print::rank(&mut l);
        if let Some(d) = p.done.as_ref().filter(|d| d.ask.key == s.key && p.exact()) && let Some(q) = l.iter_mut().find(|q| q.is(&d.ask.turn)) {
            (q.time, q.touch, q.grams, q.support) = (d.print.time, d.print.touch, d.print.grams(), d.print.set.grams(d.print.sum(app_print::Kind::Support).vol));
        }
        l
    }

    pub fn open_print(&mut self) {
        if self.prints().is_some() { self.close_print(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        if self.work().is_some_and(|w| w.asm.is_some()) { self.tell(say!("Open one of its parts first: this prints one part at a time"), None); return; }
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
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        w.film = None;
        if w.cut.open { w.cut.open = false; w.show_cut(); }
        w.sel.clear();
        w.lay_bed();
        self.print = Some(Page {
            work: w.id, form: None, forming: None, empty: false, job: None, failed: None, done: None, trying: None, rest: clock, last: None, touched: false, at: 0, part: 1.0, all: true, play: None, plain: false, lit: None, lock: None,
            compare: None, ring: false, strand: None, spot: None, code: None, send: None, lies: None, stood: None, slots: Slots::default(), reach: None, foot: None, turning: None, near: false, slide: None,
        });
        (self.left, self.right) = (true, true);
        self.sized();
        self.print_tick(0.0);
        self.print_view(true);
    }
    /// Is held by the work as long as it runs.
    #[cfg(test)]
    pub fn print_stop(&self) -> Option<std::sync::Weak<std::sync::atomic::AtomicBool>> { self.print.as_ref()?.job.as_ref().map(|j| Arc::downgrade(&j.watch.stop)) }
    pub fn close_print(&mut self) {
        let Some(p) = self.print.take() else { return };
        if let Some(j) = &p.job { j.watch.stop.store(true, Relaxed); }
        if let Some(t) = &p.trying { t.1.stop.store(true, Relaxed); }
        if let Some(b) = p.send.as_ref().and_then(|s| s.busy.as_ref()) { b.0.stop.store(true, Relaxed); }
        self.dirty = true;
        // the last one stays, for whoever comes back
        let n = self.sliced.done.len();
        if n > 1 { self.sliced.done.drain(..n - 1); }
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.clear_bed(t); }
    }
    /// The colours have changed.
    pub fn print_shade(&mut self) { self.print_show(); }

    // ---- changing ----
    /// A change that belongs to the gesture that goes on, until `settle`. The shape of the part stays, so nothing is built.
    pub fn print_change(&mut self, f: impl FnOnce(&mut Asked)) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        w.past.begin(&w.mark());
        f(&mut w.part.print);
        if let Some(p) = &mut self.print { (p.touched, p.rest, p.spot) = (true, clock, None); }
        self.dirty = true;
    }
    pub fn print_put(&mut self, f: impl FnOnce(&mut Asked)) { self.print_change(f); self.settle(); }
    pub fn print_on(&mut self, id: &'static str) { self.print_put(|p| p.printer = id.into()); self.set.printer = id.into(); self.keep_settings(); self.print_tick(0.0); self.print_view(false); }
    pub fn print_of(&mut self, id: &'static str) { self.print_put(|p| p.filament = id.into()); self.set.filament = id.into(); self.keep_settings(); }
    /// Lays another side down.
    pub fn print_take(&mut self, turn: Place) {
        self.print_compare(false);
        self.print_put(|p| { p.lay = [0, 1, 2, 4, 5, 6, 8, 9, 10].map(|i| turn[i]).to_vec(); p.turn = 0.0; });
        self.print_tick(0.0);
        self.print_view(false);
    }
    pub fn print_fix(&mut self, f: Fix) {
        match f {
            Fix::Brim(v) => self.print_put(|p| p.brim = v),
            Fix::Support => self.print_put(|p| p.support = true),
            Fix::Turn(d) => self.print_put(|p| p.turn = half(p.turn + d)),
            Fix::Width(v) => self.print_put(|p| p.width = v),
            Fix::Holes => self.print_put(|p| p.holes = true),
            Fix::Printer(id, d) => { self.print_change(|p| p.turn = half(d)); self.print_on(id); }
            Fix::Chamfer => self.print_chamfer(),
        }
    }
    /// The rounded edge at the bottom becomes a straight one. The part itself changes, so it is told.
    fn print_chamfer(&mut self) {
        let (Some(turn), Some(p), Some(w)) = (self.print_turn(), self.prints(), self.work()) else { return };
        let Some(f) = &p.form else { return };
        let m = transform(&laid(f.shape(), &turn, 0.0, &Settings::default()));
        let low = |q: &Pick| match q { Pick::Edge(e) => m.point(vec(e.near)).z < 0.05, _ => false };
        let step = w.part.steps.iter().rev().find_map(|s| if let Does::Round(r) = &s.does { (!s.off && (r.at.iter().any(low) || r.at.len() == 1 && round_below(f, &laid(f.shape(), &turn, 0.0, &Settings::default())))).then_some((s.id, r.clone())) } else { None });
        let Some((id, r)) = step else { self.tell(say!("This fillet was not made here. Change the part where it comes from"), None); return };
        let some: Vec<Pick> = r.at.iter().filter(|q| low(q)).cloned().collect();
        let all = some.is_empty() || some.len() == r.at.len();
        let done = self.edit(|p| {
            let new = Does::Chamfer(Chamfer { at: if all { r.at.clone() } else { some.clone() }, r: r.r.clone(), ..Default::default() });
            if all { let s = p.step_mut(id).ok_or(say!("The step is gone"))?; s.does = new; for was in ["Fillet", "Round"] { if s.name.starts_with(was) { s.name = s.name.replacen(was, "Chamfer", 1); } } }
            else {
                if let Some(s) = p.step_mut(id) && let Does::Round(q) = &mut s.does { q.at.retain(|k| !some.contains(k)); }
                let (i, now) = (p.index(id).map_or(p.steps.len(), |i| i + 1), p.now);
                p.now = i;
                p.add(new);
                p.now = now + usize::from(now >= i);
            }
            Ok(())
        });
        match done { Ok(()) => self.tell_done(say!("The part has a chamfer there now")), Err(e) => self.tell(&e, None) }
    }

    // ---- looking ----
    pub fn print_go(&mut self, layer: f64, part: f64) {
        let Some(p) = &mut self.print else { return };
        let n = p.layers();
        if n == 0 { return; }
        p.play = None;
        p.at = (layer.round().max(0.0) as usize).min(n - 1);
        p.part = part.clamp(0.0, 1.0);
        p.all = p.at + 1 == n && p.part >= 1.0;
        if p.strand.is_some_and(|s| s.0 > p.at) { p.strand = None; }
        self.print_show();
        self.dirty = true;
    }
    pub fn print_play(&mut self) {
        self.print_compare(false);
        let Some(p) = &mut self.print else { return };
        self.dirty = true;
        if p.play.take().is_some() { return; }
        let n = p.layers();
        if n == 0 { return; }
        (p.plain, p.ring, p.strand, p.spot, p.all) = (false, false, None, None, false);
        if p.at + 1 >= n && p.part >= 1.0 { (p.at, p.part) = (0, 0.0); } else if p.part >= 1.0 { p.at += 1; p.part = 0.0; }
        p.play = Some((15000.0 / n as f64).clamp(45.0, 420.0));
    }
    pub fn print_plain(&mut self) { self.print_compare(false); if let Some(p) = &mut self.print { p.plain = !p.plain; (p.play, p.strand) = (None, None); } self.print_show(); self.dirty = true; }
    pub fn print_ring(&mut self) { self.print_compare(false); if let Some(p) = &mut self.print { p.ring = !p.ring; (p.play, p.strand, p.spot) = (None, None, None); } self.dirty = true; }
    pub fn print_light(&mut self, g: Option<Group>) { if let Some(p) = &mut self.print && p.lit != g.or(p.lock) { p.lit = g.or(p.lock); self.print_show(); self.dirty = true; } }
    pub fn print_lock(&mut self, g: Group) { if let Some(p) = &mut self.print { p.lock = if p.lock == Some(g) { None } else { Some(g) }; p.lit = p.lock; } self.print_show(); self.dirty = true; }
    pub fn print_strand(&mut self, s: Option<(usize, usize)>) { if let Some(p) = &mut self.print { p.strand = s; } if s.is_some() { self.right = true; self.sized(); } self.print_show(); self.dirty = true; }
    /// The sides next to each other on the plate, or the print again.
    pub fn print_compare(&mut self, on: bool) {
        let (turn, clock, ms) = (self.print_turn(), self.clock, self.flight());
        let id = self.here;
        let (Some(p), Some(w)) = (&mut self.print, self.works.iter_mut().find(|w| Some(w.id) == id)) else { return };
        if on == p.compare.is_some() { return; }
        if !on {
            if let Some(c) = p.compare.take() { w.fly(c.cam, clock, ms); w.own_view = c.own; }
            self.print_show();
            self.dirty = true;
            return;
        }
        let (Some(turn), true) = (turn, p.form.is_some()) else { return };
        (p.play, p.ring, p.strand, p.spot, p.code) = (None, false, None, None, None);
        p.compare = Some(Compare { sel: turn, hot: None, cam: w.flight_end(), own: w.own_view, row: vec![] });
        p.send = None;
        self.right = true;
        self.sized();
        self.print_show();
        self.print_view(false);
        self.dirty = true;
    }
    pub fn print_choose(&mut self, turn: Place) { if let Some(c) = self.print.as_mut().and_then(|p| p.compare.as_mut()) { c.sel = turn; } self.print_show(); self.dirty = true; }
    /// Flies to a place that a check is about. Asked again it goes on to the next one.
    pub fn print_look(&mut self, c: &Check) {
        self.print_compare(false);
        let (now, ms) = (self.clock, self.flight() * 1.25);
        let id = self.here;
        let (Some(p), Some(w)) = (&mut self.print, self.works.iter_mut().find(|w| Some(w.id) == id)) else { return };
        if c.at.is_empty() { return; }
        let no = p.spot.as_ref().filter(|s| s.check == *c).map_or(0, |s| (s.no + 1) % c.at.len());
        let at = vec(c.at[no]);
        (p.spot, p.ring, p.strand, p.play) = (Some(Spot { check: c.clone(), no }), false, None, None);
        if let Some(d) = &p.done {
            let l = &d.print.layers;
            if !p.plain && !l.is_empty() {
                // what is at the bottom is seen once a little of it stands
                p.at = (l.iter().position(|l| l.z >= at.z - 1e-6).unwrap_or(l.len() - 1) + if at.z < 1.0 { 3 } else { 0 }).min(l.len() - 1);
                (p.part, p.all) = (1.0, p.at + 1 == l.len());
            }
            let (lo, hi) = (vec(d.print.lo), vec(d.print.hi));
            let mid = (lo + hi) * 0.5;
            let cam = w.flight_end();
            let mut to = cam;
            (to.t, to.h) = (at, cam.h.min(26.0));
            if at.z < hi.z * 0.6 { (to.yaw, to.pitch) = ((at.y - mid.y).atan2(at.x - mid.x), 0.32); }
            w.fly(to, now, ms);
            w.own_view = false;
        }
        self.print_show();
        self.dirty = true;
    }
    /// The view that shows the print, or all sides next to each other.
    pub fn print_view(&mut self, at_once: bool) {
        let (now, ms) = (self.clock, if at_once { 0.0 } else { self.flight() });
        let many = self.prints().is_some_and(|p| p.compare.is_some());
        let Some(w) = self.work_mut() else { return };
        if w.bed.is_none() { return; }
        let to = w.best(-70f64.to_radians(), if many { 48f64 } else { 40.0 }.to_radians(), app_stage::cam::DEEP);
        w.fly(to, now, ms);
        w.own_view = true;
        self.dirty = true;
    }

    // ---- the pointer and the keys ----
    /// True if nothing else may happen with it.
    pub fn print_on_stage(&mut self, r: &Raw) -> bool {
        if self.prints().is_none() { return false; }
        if self.print_turning(r) { return true; }
        match r {
            Raw::Move(p, _) => { self.at = Some(*p); self.still = true; self.print_hover(*p); true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                if d.button != 0 { self.still = true; return true; }
                self.print_click(d.at, d.double);
                true
            }
            _ => false,
        }
    }
    /// Where the pointer is around the ring, in degrees, and whether it is on it.
    fn print_around(&self, at: Pt) -> Option<(f64, bool)> {
        let (p, w) = (self.prints().filter(|p| p.ring)?, self.work()?);
        let g = p.ring_now(self.print_doc()?.turn)?;
        let (x, y) = w.local(at);
        let ray = w.eye().ray(x, y);
        if ray.d.z.abs() < 1e-9 { return None; }
        let q = ray.o + ray.d * ((g.mid.z - ray.o.z) / ray.d.z) - g.mid;
        let deg = q.y.atan2(q.x).to_degrees();
        let on = |d: f64, most: f32| (w.seen_at(g.at(d)) - at).len() < most;
        Some((deg, on(deg, 12.0) || on(g.deg - 32.0, 18.0)))
    }
    fn print_turning(&mut self, r: &Raw) -> bool {
        match r {
            Raw::Down(d) if d.button == 0 => {
                let Some((deg, true)) = self.print_around(d.at) else { return false };
                let now = self.print_doc().map_or(0.0, |p| p.turn);
                if let Some(p) = &mut self.print { p.turning = Some((deg - now, now)); }
                true
            }
            Raw::Drag(d) => {
                let Some((from, was)) = self.prints().and_then(|p| p.turning) else { return false };
                let Some((deg, _)) = self.print_around(d.at) else { return true };
                // in steps of 5 degrees, with Alt of one
                let step = if d.mods.alt { 1.0 } else { 5.0 };
                let to = ((deg - from) / step).round() * step;
                if let Some(p) = &mut self.print { p.turning = Some((from, to)); }
                if half(to) != half(was) || self.print_doc().is_some_and(|p| p.turn != half(to)) { self.print_change(|p| p.turn = half(to)); }
                self.dirty = true;
                true
            }
            Raw::Up(d) => {
                let Some(p) = &mut self.print else { return false };
                if p.turning.take().is_none() { return false; }
                if d.phase == Phase::Stop { if let Some(w) = self.work_mut() && w.past.is_open() { let s = w.past.cancel(); if let Some(s) = s { w.part = s.part; } } } else { self.settle(); }
                self.dirty = true;
                true
            }
            _ => false,
        }
    }
    /// The side under the pointer.
    fn print_under(&self, at: Pt) -> Option<usize> {
        let (w, p) = (self.work()?, self.prints()?);
        let c = p.compare.as_ref()?;
        let (x, y) = w.local(at);
        let i = w.scene.face(&w.eye(), x, y)?.item.checked_sub(p.slots.body)?;
        (i < c.row.len()).then_some(i)
    }
    fn print_hover(&mut self, at: Pt) {
        let near = self.print_around(at).is_some_and(|q| q.1);
        if let Some(p) = &mut self.print && p.near != near { p.near = near; self.dirty = true; }
        if self.prints().is_none_or(|p| p.compare.is_none()) || self.work().is_none_or(|w| w.flight.is_some()) { return; }
        let hot = self.print_under(at);
        if let Some(c) = self.print.as_mut().and_then(|p| p.compare.as_mut()) && c.hot != hot { c.hot = hot; self.still = false; self.print_show(); self.dirty = true; }
    }
    fn print_click(&mut self, at: Pt, twice: bool) {
        self.dirty = true;
        let Some(p) = self.prints() else { return };
        if let Some(c) = &p.compare {
            let Some(turn) = self.print_under(at).and_then(|i| c.row.get(i)).map(|r| r.0.turn) else { return };
            if twice { self.print_take(turn); } else { self.print_choose(turn); }
            return;
        }
        let Some(d) = p.done.clone() else { return };
        if self.print_bare() { if p.plain && !d.print.layers.is_empty() { self.tell(say!("Show the layers to pick a strand"), Some((say!("Show them"), act(|a| if a.prints().is_some_and(|p| p.plain) { a.print_plain(); })))); } return; }
        let s = self.print_strand_at(&d.print, at);
        self.print_strand(s);
    }
    /// The strand at this place: first of the layer that is open above, then of the outside.
    fn print_strand_at(&self, r: &Print, at: Pt) -> Option<(usize, usize)> {
        let (w, p) = (self.work()?, self.prints()?);
        let (x, y) = w.local(at);
        let eye = w.eye();
        let ray = eye.ray(x, y);
        let near = |i: usize, x: f64, y: f64, most: f64| {
            let mut best = (most, None);
            for (n, s) in r.layers[i].steps.iter().enumerate() {
                let q = &s.run.p;
                let ends = if s.run.closed { q.len() } else { q.len().saturating_sub(1) };
                for j in 0..ends {
                    let (a, b) = (q[j].map(f64::from), q[(j + 1) % q.len()].map(f64::from));
                    let u = [b[0] - a[0], b[1] - a[1]];
                    let l = u[0] * u[0] + u[1] * u[1];
                    let t = if l > 0.0 { (((x - a[0]) * u[0] + (y - a[1]) * u[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
                    let far = (a[0] + u[0] * t - x).hypot(a[1] + u[1] * t - y);
                    if far < best.0 { best = (far, Some(n)); }
                }
            }
            best.1.map(|n| (i, n))
        };
        let top = r.layers.get(p.at)?.z;
        if ray.d.z < -1e-6 && ray.o.z > top { let q = ray.o + ray.d * ((top - ray.o.z) / ray.d.z); if let Some(s) = near(p.at, q.x, q.y, 0.5) { return Some(s); } }
        let hit = w.scene.touch(&eye, x, y).filter(|h| h.item == p.slots.body)?.p;
        let i = r.layers.iter().position(|l| l.z >= hit.z - 1e-4)?.min(p.at);
        near(i, hit.x, hit.y, 2.5)
    }
    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn print_key(&mut self, k: &str) -> Option<bool> {
        let p = self.prints()?;
        let (many, at, part) = (p.compare.is_some(), p.at as f64, p.part);
        let (up, far) = match k.strip_prefix("Shift ") { Some(k) => (k, true), None => (k, false) };
        match (up, many) {
            ("Space", _) => self.print_play(),
            ("Up" | "Down", false) => { let s = if far { 10.0 } else { 1.0 }; self.print_go(at + if up == "Up" { s } else { -s }, 1.0); }
            ("Left" | "Right", false) => {
                let f = part + if far { 0.1 } else { 0.01 } * if up == "Right" { 1.0 } else { -1.0 };
                let last = p.layers().saturating_sub(1) as f64;
                if f > 1.0 + 1e-9 { if at < last { self.print_go(at + 1.0, 0.001); } } else if f <= 1e-9 { if at > 0.0 { self.print_go(at - 1.0, 1.0); } } else { self.print_go(at, f); }
            }
            ("Left" | "Right", true) => {
                let l = self.print_few();
                let Some(c) = &p.compare else { return Some(true) };
                let i = l.iter().position(|s| s.is(&c.sel)).unwrap_or(0);
                if let Some(s) = l.get((i + if up == "Right" { 1 } else { l.len().max(1) - 1 }) % l.len().max(1)) { let t = s.turn; self.print_choose(t); }
            }
            ("Enter", true) => self.print_agree(),
            ("O", _) if !far => self.print_compare(!many),
            ("R", _) if !far => self.print_ring(),
            ("L", _) if !far => self.print_plain(),
            ("G", _) if !far => self.print_code(),
            ("F6" | "Home" | "0" | "?" | "F1" | "Tab", _) if !far => return None,
            _ => return Some(false),
        }
        Some(true)
    }
    /// The side that is chosen among those next to each other goes down.
    pub fn print_agree(&mut self) {
        let sel = self.prints().and_then(|p| p.compare.as_ref()).map(|c| c.sel);
        let now = self.print_turn();
        match (sel, now) { (Some(s), Some(n)) if s[8..11].iter().zip(&n[8..11]).map(|(a, b)| a * b).sum::<f64>() < 0.9995 => self.print_take(s), _ => self.print_compare(false) }
    }
    /// Lets go of one thing after another, at last of the page.
    pub fn print_escape(&mut self) -> bool {
        let Some(p) = &mut self.print else { return false };
        self.dirty = true;
        if p.compare.is_some() { self.print_compare(false); }
        else if p.send.is_some() { self.send_close(); }
        else if p.ring { p.ring = false; }
        else if p.strand.take().is_some() || p.spot.take().is_some() || p.play.take().is_some() || p.lock.take().is_some() { p.lit = p.lock; self.print_show(); }
        else if p.code.is_some() { self.print_code(); }
        else { self.close_print(); }
        true
    }
    /// The best few sides, with the one that is down.
    pub fn print_few(&self) -> Vec<Side> {
        let (l, Some(turn)) = (self.print_ranked(), self.print_turn()) else { return vec![] };
        app_print::few(&l, 3, &turn).into_iter().map(|i| l[i].clone()).collect()
    }

    // ---- numbers ----
    pub fn print_info(&self, k: &str) -> Option<Info> {
        let q = self.print_doc()?;
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        match k {
            "print layer" => i(q.layer, Is::Length, 0.06, 0.36, say!("Layer height")), "print width" => i(q.width, Is::Length, 0.32, 0.8, say!("Line width")),
            "print walls" => i(f64::from(q.walls), Is::Count, 1.0, 12.0, say!("Walls")), "print infill" => i(q.infill, Is::Percent, 0.0, 100.0, say!("Infill")),
            "print top" => i(f64::from(q.top), Is::Count, 0.0, 20.0, say!("Closed layers on top")), "print bottom" => i(f64::from(q.bottom), Is::Count, 0.0, 20.0, say!("Closed layers below")),
            "print angle" => i(q.angle, Is::Angle, 10.0, 80.0, say!("Support from this lean")), "print brim" => i(q.brim, Is::Length, 0.0, 20.0, say!("Brim")),
            "print grow" => i(widen(q, self.printer()), Is::Length, 0.0, 1.0, say!("Holes wider by")), "print turn" => i(q.turn, Is::Angle, -180.0, 180.0, say!("Turned by")),
            "print price" => i(self.price(), Is::Length, 0.0, 99999.0, say!("Price per kilogram")),
            "print at" => { let p = self.prints()?; i(p.at as f64 + 1.0, Is::Count, 1.0, p.layers().max(1) as f64, say!("Layer")) }
            _ => None,
        }
    }
    /// One division of the scale of such a number.
    pub fn print_step(&self, k: &str) -> Option<f64> { match k { "print layer" => Some(0.02), "print width" => Some(0.01), "print angle" | "print turn" => Some(5.0), "print brim" => Some(1.0), "print grow" => Some(0.05), "print price" => Some(if self.money() == Money::Inr { 10.0 } else { 1.0 }), _ => None } }
    pub fn print_number(&mut self, k: &str, v: f64) {
        match k {
            "print at" => { self.print_go(v - 1.0, 1.0); return; }
            "print price" => { let q = format!("{} {}", self.money().id(), self.filament().id); if let Some(p) = self.set.prices.iter_mut().find(|p| p.0 == q) { p.1 = v; } else { self.set.prices.push((q, v)); } self.keep_settings(); self.dirty = true; return; }
            _ => {}
        }
        let n = v.round().max(0.0) as u32;
        self.print_change(|p| match k {
            "print layer" => p.layer = v, "print width" => p.width = v, "print walls" => p.walls = n.max(1), "print infill" => p.infill = v, "print top" => p.top = n, "print bottom" => p.bottom = n,
            "print angle" => p.angle = v, "print brim" => p.brim = v, "print grow" => p.grow = v, "print turn" => p.turn = half(v), _ => {}
        });
    }
    pub fn money(&self) -> Money { Money::ALL.into_iter().find(|m| m.id() == self.set.money).unwrap_or_else(Money::here) }
    /// What a kilogram of the filament costs.
    pub fn price(&self) -> f64 { let (m, f) = (self.money(), self.filament()); let q = format!("{} {}", m.id(), f.id); self.set.prices.iter().find(|p| p.0 == q).map_or(f.price[m as usize], |p| p.1) }
    pub fn money_menu(&mut self, k: u64) {
        let now = self.money();
        let l: Vec<Entry> = Money::ALL.into_iter().map(|m| entry(None, m.name(), act(move |a| { a.set.money = m.id().into(); a.keep_settings(); a.dirty = true; })).value(m.sign()).on(m == now)).collect();
        self.open_menu(app_ui::el::To::Key(k), app_ui::el::Side::BelowEnd, l);
    }

    pub fn now(&self) -> jiff::Zoned { jiff::Zoned::now() }

    // ---- the work ----
    /// Orders what is not known yet, and puts what is known on the stage. True while something moves.
    pub fn print_tick(&mut self, ms: f64) -> bool {
        if self.prints().is_none() { return false; }
        let hand = self.live.as_ref().is_some_and(|l| l.moving) || self.work().is_some_and(|w| w.past.is_open());
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick) && !self.worker.building();
        if ready { self.print_form(); }
        self.print_work(hand);
        // the share that is done goes on
        if self.prints().is_some_and(|p| p.job.is_some() || p.trying.is_some() || p.send.as_ref().is_some_and(|s| s.busy.is_some())) { self.dirty = true; }
        let mut busy = false;
        let calm = self.calm();
        if let Some(p) = &mut self.print && let Some(long) = p.play {
            let last = p.layers().saturating_sub(1);
            p.part += ms / long;
            while p.part >= 1.0 { if p.at >= last { (p.part, p.all, p.play) = (1.0, true, None); break; } p.at += 1; p.part -= 1.0; }
            // nothing glides where that is not wanted: layer by layer
            if calm && p.play.is_some() { p.part = p.part.max(0.001); }
            busy = true;
        }
        self.print_show();
        busy
    }
    /// The shape of the body, once for every build of it.
    fn print_form(&mut self) {
        let (set, z) = { let Some(d) = self.print_doc() else { return }; (settings(d, self.printer(), self.filament()), self.filament().z) };
        let (Some(p), Some(w)) = (&mut self.print, self.works.iter().find(|w| Some(w.id) == self.here)) else { return };
        let Some(i) = body_of(w) else {
            if !p.empty { self.dirty = true; if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); } (p.empty, p.form, p.done, p.forming, p.compare, p.strand, p.spot, p.ring) = (true, None, None, None, None, None, None, false); }
            return;
        };
        p.empty = false;
        let (id, mesh) = (w.shown[i].solid.id, w.shown[i].seen.mesh.clone());
        let key = (id, mesh.id);
        if p.form.as_ref().is_some_and(|f| f.key == key) { p.forming = None; return; }
        if p.form.is_some() { (p.form, p.done, p.strand, p.spot, p.last) = (None, None, None, None, None); if p.compare.as_ref().is_some_and(|c| !c.row.is_empty()) { p.compare = None; } self.dirty = true; }
        if let Some(f) = self.sliced.forms.iter().find(|f| f.key == key) { p.form = Some(f.clone()); (p.forming, p.rest) = (None, self.clock); self.dirty = true; return; }
        // a job that broke is not begun again and again
        if p.forming.as_ref().is_some_and(|f| f.0 == key) { return; }
        let still = Arc::new(());
        p.forming = Some((key, still.clone()));
        let (body, work) = (w.shown[i].solid.body.clone(), w.id);
        self.worker.quiet(move || {
            let r = form(key, &body, mesh, &set, z);
            move |a: &mut App| {
                drop(still);
                let r = match r { Ok(f) => Arc::new(f), Err(e) => { a.tell(&say!("This body cannot be printed: {e}"), None); if let Some(p) = a.print.as_mut().filter(|p| p.work == work) { p.empty = true; } return; } };
                a.sliced.sides.retain(|s| s.key != key);
                a.sliced.sides.push(Sides { key, turns: app_print::turns(r.shape()), all: vec![], auto: r.guess });
                if a.sliced.sides.len() > 8 { a.sliced.sides.remove(0); }
                a.sliced.forms.push(r);
                if a.sliced.forms.len() > 4 { a.sliced.forms.remove(0); }
                a.dirty = true;
            }
        });
    }
    fn print_work(&mut self, hand: bool) {
        let clock = self.clock;
        let Some(ask) = self.print_ask() else { return };
        let (printer, filament) = (self.printer(), self.filament());
        let Some(p) = &mut self.print else { return };
        if p.last.as_ref() != Some(&ask) { (p.last, p.rest) = (Some(ask.clone()), clock); self.dirty = true; }
        let Some(f) = p.form.clone() else { return };
        // who broke off never gives an answer
        if p.job.as_ref().is_some_and(|j| Arc::strong_count(&j.watch.stop) == 1) { p.failed = p.job.take().map(|j| j.ask); self.dirty = true; }
        if p.done.as_ref().is_none_or(|d| d.ask != ask) && let Some(d) = self.sliced.done.iter().find(|d| d.ask == ask).cloned() { p.put(d); self.dirty = true; }
        if p.done.as_ref().is_some_and(|d| d.ask == ask) { if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); } }
        else if p.failed.as_ref() != Some(&ask) && p.job.as_ref().is_none_or(|j| j.ask != ask) {
            let quick = p.done.as_ref().is_some_and(|d| d.ms < QUICK);
            // while the hand moves only what is quick follows it, one after the other
            if hand && (!quick || p.job.is_some()) { return; }
            if let Some(j) = p.job.take() { j.watch.stop.store(true, Relaxed); }
            if let Some(t) = p.trying.take() { t.1.stop.store(true, Relaxed); }
            let watch = Watch::default();
            p.job = Some(Job { ask: ask.clone(), watch: watch.clone(), since: clock });
            let work = p.work;
            self.dirty = true;
            self.worker.quiet(move || {
                let d = make(&f, ask, printer, filament, &watch, true);
                move |a: &mut App| a.print_got(work, &watch, d)
            });
            return;
        }
        if p.job.is_none() && !hand && p.play.is_none() { self.print_try(&f, &ask); }
    }
    fn print_got(&mut self, work: u32, watch: &Watch, d: Option<Done>) {
        let Some(d) = d.map(Arc::new) else { return };
        self.dirty = true;
        self.sliced.done.push(d.clone());
        if self.sliced.done.len() > 3 { self.sliced.done.remove(0); }
        let clock = self.clock;
        let Some(p) = self.print.as_mut().filter(|p| p.work == work && p.job.as_ref().is_some_and(|j| Arc::ptr_eq(&j.watch.stop, &watch.stop))) else { return };
        p.job = None;
        p.rest = clock;
        p.put(d);
        if p.code.is_some() { self.print_write(); }
    }
    /// Slices one side after the other while nothing else is to do: first all of them, later those that show with the new settings.
    fn print_try(&mut self, f: &Arc<Form>, ask: &Ask) {
        let clock = self.clock;
        let few = self.print_few();
        let z = self.filament().z;
        let Some(p) = &mut self.print else { return };
        if p.trying.as_ref().is_some_and(|t| Arc::strong_count(&t.1.stop) > 1) { return; }
        let Some(s) = self.sliced.sides.iter_mut().find(|s| s.key == f.key) else { return };
        // a side whose slicing broke off is left out
        if let Some((turn, _)) = p.trying.take() { s.turns.retain(|t| *t != turn); }
        let next = s.turns.iter().find(|t| !s.all.iter().any(|q| q.side.turn == **t)).copied().or_else(|| {
            let old = |t: &Place| s.all.iter().any(|q| q.side.turn == *t && q.set != ask.set);
            (clock - p.rest > 1500.0 || p.compare.is_some()).then(|| few.iter().map(|q| q.turn).find(old)).flatten()
        });
        let Some(turn) = next else { return };
        let watch = Watch::default();
        p.trying = Some((turn, watch.clone()));
        let (f, set, key) = (f.clone(), ask.set.clone(), f.key);
        self.dirty = true;
        self.worker.quiet(move || {
            let r = weigh(f.shape(), &turn, &set, z, &watch).map(|side| {
                let place = laid(f.shape(), &turn, 0.0, &set);
                let (lo, hi) = around(f.shape(), &place);
                let m = transform(&place);
                let pts: Vec<Vec3> = f.points.iter().map(|p| m.point(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))).collect();
                Tried { side, props: props(&pts, &f.tri, set.angle).map(Arc::new), set, place, lo, hi }
            });
            move |a: &mut App| a.print_tried(key, &watch, r)
        });
    }
    fn print_tried(&mut self, key: Key, watch: &Watch, r: Option<Tried>) {
        if let Some(p) = &mut self.print && p.trying.as_ref().is_some_and(|t| Arc::ptr_eq(&t.1.stop, &watch.stop)) { p.trying = None; }
        let Some(r) = r else { return };
        self.dirty = true;
        let Some(s) = self.sliced.sides.iter_mut().find(|s| s.key == key) else { return };
        let was = s.ready();
        s.all.retain(|q| q.side.turn != r.side.turn);
        s.all.push(r);
        if was || !s.ready() || self.print_sides().is_none_or(|s| s.key != key) { return; }
        // now it is known which side is the best one. As long as nobody has chosen anything it goes down.
        let l = self.print_ranked();
        let (Some(best), Some(now)) = (l.first(), self.print_turn()) else { return };
        let idle = self.print_doc().is_some_and(|d| d.lay.is_empty()) && self.prints().is_some_and(|p| !p.touched && p.all && p.play.is_none() && p.compare.is_none() && !p.ring && p.strand.is_none() && p.spot.is_none() && p.code.is_none());
        if best.is(&now) || !idle { return; }
        let (turn, why) = (best.turn, app_print::why(&l));
        if let Some(s) = self.sliced.sides.iter_mut().find(|s| s.key == key) { s.auto = turn; }
        self.tell(&say!("Laid on a better side. {why}"), Some((say!("Put it back"), act(move |a| a.print_take(now)))));
    }
    /// The next look while something is worked out, so that the bar goes on, and when the sides are due again.
    pub fn print_wake(&self) -> Option<f64> {
        let p = self.prints()?;
        if p.job.is_some() || p.trying.is_some() || p.forming.is_some() || p.send.as_ref().is_some_and(|s| s.busy.is_some()) { return Some(self.clock + 60.0); }
        (self.clock < p.rest + 1500.0).then_some(p.rest + 1501.0)
    }
    /// Whether anything is still to come, the other sides included.
    pub fn print_busy(&self) -> bool { self.prints().is_some_and(|p| !p.empty && (p.form.is_none() || p.job.is_some() || p.failed.is_none() && !p.exact() || p.trying.is_some() || p.send.as_ref().is_some_and(|s| s.busy.is_some()) || self.print_sides().is_some_and(|s| !s.ready()) || p.code.as_ref().is_some_and(crate::gcode::Code::busy))) }

    // ---- the stage ----
    /// The plain part stands there: it is wanted so, or its strands belong to something else.
    pub fn print_bare(&self) -> bool {
        let Some(p) = self.prints() else { return false };
        // while it is turned or laid on another side it goes along at once, its strands come after it
        p.plain || p.done.as_ref().is_none_or(|d| d.print.layers.is_empty() || p.last.as_ref().is_some_and(|l| l.key != d.ask.key || l.turn != d.ask.turn || l.deg != d.ask.deg || l.set.plate != d.ask.set.plate))
    }
    /// Where the sides stand next to each other: the tallest at the back, so that none hides another.
    fn print_row(&self) -> Option<Vec<(Side, Place, [f64; 3], [f64; 3])>> {
        self.prints()?.compare.as_ref()?;
        let (all, plate) = (&self.print_sides()?.all, self.printer().plate);
        let mut l: Vec<(Side, &Tried)> = self.print_few().into_iter().filter_map(|s| { let t = all.iter().find(|t| t.side.turn == s.turn)?; Some((s, t)) }).collect();
        l.sort_by(|a, b| b.0.high.total_cmp(&a.0.high));
        let deep = |t: &Tried| t.hi[1] - t.lo[1];
        let mut y = plate[1] / 2.0 + (l.iter().map(|q| deep(q.1)).sum::<f64>() + APART * (l.len() as f64 - 1.0)) / 2.0;
        Some(l.into_iter().map(|(s, t)| {
            let by = [plate[0] / 2.0 - (t.lo[0] + t.hi[0]) / 2.0, y - t.hi[1]];
            y -= deep(t) + APART;
            let mut m = t.place;
            (m[3], m[7]) = (m[3] + by[0], m[7] + by[1]);
            (s, m, [t.lo[0] + by[0], t.lo[1] + by[1], t.lo[2]], [t.hi[0] + by[0], t.hi[1] + by[1], t.hi[2]])
        }).collect())
    }
    /// Puts on the stage what belongs there now. Only what is different is made anew.
    fn print_show(&mut self) {
        if self.prints().is_none() { return; }
        let (t, printer, bare, row) = (self.t, self.printer(), self.print_bare(), self.print_row());
        let ask = self.print_ask();
        let mut held: Vec<(Place, Option<Arc<Mesh>>, Place)> = vec![];
        if let (Some(r), Some(s)) = (&row, self.print_sides()) { for q in r { if let Some(t) = s.all.iter().find(|t| t.side.turn == q.0.turn) { held.push((q.1, t.props.clone(), t.place)); } } }
        let (now, ms) = (self.clock, self.flight());
        let (Some(p), Some(w)) = (&mut self.print, self.works.iter_mut().find(|w| Some(w.id) == self.here)) else { return };
        let done = p.done.clone();
        let place = if bare { match (&ask, &p.form) {
            (Some(a), Some(f)) => {
                // looking at every corner in every frame would be too slow
                if p.lies.as_ref().is_none_or(|l| l.0 != *a) { p.lies = Some((a.clone(), laid(f.shape(), &a.turn, a.deg, &a.set))); }
                p.lies.as_ref().map_or(AS_DRAWN, |l| l.1)
            }
            _ => AS_DRAWN,
        } } else { done.as_ref().map_or(AS_DRAWN, |d| d.print.place) };
        let bold = p.strand.filter(|_| !bare).and_then(|(i, n)| { let y = done.as_ref()?.print.layers.get(i)?; let q = y.steps.get(n)?.run.p[0]; let v = 3.0 * w.eye().pixel(vec([q[0].into(), q[1].into(), y.z])); Some(1.3f64.powf((v.max(1e-3).ln() / 1.3f64.ln()).round())) }).unwrap_or(0.0);
        let stood = Stood {
            printer: printer.id, dark: t.dark, form: p.form.as_ref().map(|f| f.key), place, done: done.as_ref().map_or(0, |d| Arc::as_ptr(d) as usize), plain: bare, lit: p.lit, row: row.as_ref().map(|r| r.iter().map(|q| (q.0.turn, q.1[7])).collect()),
            strand: p.strand.filter(|_| !bare), bold, over: p.compare.as_ref().map_or((None, None), |c| (Some(c.sel), c.hot)),
        };
        if p.stood.as_ref() != Some(&stood) {
            let q = inks(t.dark);
            let mut l = plate(printer, q);
            p.slots.body = l.len();
            if let Some(r) = &row {
                for (i, (s, m, ..)) in r.iter().enumerate() {
                    let Some(f) = &p.form else { break };
                    let on = r.len() > 1 && s.is(&p.compare.as_ref().map_or(AS_DRAWN, |c| c.sel));
                    let hot = p.compare.as_ref().is_some_and(|c| c.hot == Some(i));
                    let b = t.blue.0;
                    l.push(Item { place: transform(m), surface: GREY, tint: [b[0], b[1], b[2], if on { 0.42 } else if hot { 0.16 } else { 0.0 }], cut: false, shadow: false, ..Item::new(f.mesh.clone()) });
                }
                for (m, k, was) in &held { if let Some(k) = k { l.push(Item { place: Transform::translation(Vec3::new(m[3] - was[3], m[7] - was[7], 0.0)), ..crate::plate::looks(k.clone(), q.hold, 0.0, 0.8) }); } }
                p.slots.strands = 0..0;
            } else if let Some(f) = &p.form {
                l.push(Item { place: transform(&place), surface: GREY, veil: !bare, cap: false, cut: true, shadow: false, ..Item::new(f.mesh.clone()) });
                let from = l.len();
                if let Some(d) = &done {
                    let skins = skins(q, p.lit);
                    l.extend(d.meshes.iter().map(|m| Item { skins: skins.clone(), visible: !bare, ..crate::plate::looks(m.clone(), q.wall, 0.0, 0.46) }));
                }
                p.slots.strands = from..l.len();
                if let (Some((i, n)), Some(d), false) = (p.strand, &done, bare) && let Some(y) = d.print.layers.get(i) && let Some(s) = y.steps.get(n) { l.push(crate::plate::looks(Arc::new(rod(&s.run, y.z - s.run.h / 2.0, bold)), t.blue, 0.0, 0.4)); }
            } else { p.slots.strands = 0..0; }
            p.slots.nozzle = l.len();
            let tip = p.slots.tip.get_or_insert_with(|| Arc::new(nozzle())).clone();
            l.push(Item { surface: Surface { color: [0.80, 0.62, 0.30], metal: 0.85, rough: 0.32 }, visible: false, ..crate::plate::looks(tip, t.blue, 0.0, 0.3) });
            w.scene.items = l;
            w.scene.look = if t.dark { app_stage::Look::DARK } else { app_stage::Look::LIGHT };
            if let Some(b) = &mut w.bed { b.words = names(printer, q).v; }
            if let (Some(c), Some(r)) = (&mut p.compare, row) { c.row = r; }
            p.stood = Some(stood);
            // what the view has to show
            let all = room(printer);
            let many = p.compare.as_ref().map(|c| c.row.iter().fold(all, |b, r| b.include(vec(r.2)).include(vec(r.3))));
            let reach = many.unwrap_or_else(|| p.form.as_ref().zip(ask.as_ref()).map_or(all.include(Vec3::new(0.0, 0.0, 20.0)), |(f, a)| {
                // it stays the same while the part is turned on the plate
                let (lo, hi) = around(f.shape(), &laid(f.shape(), &a.turn, 0.0, &a.set));
                p.foot = Some(((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, ((hi[0] - lo[0]).hypot(hi[1] - lo[1]) / 2.0 + 9.0).min(400.0)));
                let near = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] * 0.8) * 0.95 + 6.0;
                let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
                if near < printer.plate[0].min(printer.plate[1]) / 2.0 { Aabb3 { min: Vec3::new(m[0] - near, m[1] - near, -3.0), max: Vec3::new(m[0] + near, m[1] + near, hi[2]) } } else { all.include(vec(lo)).include(vec(hi)) }
            }));
            let first = p.reach.is_none();
            if p.reach.is_none_or(|r| r.min.dist(reach.min) + r.max.dist(reach.max) > 0.5) {
                p.reach = Some(reach);
                let wide = w.room.w / w.room.h.max(1.0) > 1.25;
                if let Some(b) = &mut w.bed { (b.reach, b.pad, b.free) = (reach, 1.12, if p.compare.is_none() { 108.0 } else if wide { 60.0 } else { 236.0 }); }
                if w.own_view && w.room.w > 0.0 { let c = w.flight_end(); let to = w.best(c.yaw, c.pitch, c.fov); w.fly(to, now, if first { 0.0 } else { ms }); }
            }
            w.moved = true;
        }
        // how far it has grown
        let layer = done.as_ref().filter(|_| p.compare.is_none()).and_then(|d| d.print.layers.get(p.at));
        let mid = p.play.is_some() || p.part < 1.0;
        let tip = layer.filter(|_| mid && !bare).and_then(|l| l.tip(p.part));
        let cut = layer.filter(|_| p.last.as_ref().is_some_and(|a| a.key == done.as_ref().map_or(a.key, |d| d.ask.key))).filter(|_| !(bare && (p.all || p.at + 1 >= p.layers()))).map(|l| Cut { n: Vec3::Z, d: l.z + 1e-4 });
        if w.scene.cut != cut { w.scene.cut = cut; w.moved = true; }
        if !bare && let Some(d) = &done {
            let parts = d.weave.upto(p.at, tip.as_ref());
            for (i, l) in w.scene.items[p.slots.strands.clone()].iter_mut().zip(parts) { if i.parts.as_ref() != Some(&l) { i.parts = Some(l); w.moved = true; } }
        }
        if let Some(n) = w.scene.items.get_mut(p.slots.nozzle) {
            let to = tip.as_ref().zip(layer).map(|(q, l)| Transform::translation(Vec3::new(q.at[0], q.at[1], l.z)));
            if n.visible != to.is_some() || to.is_some_and(|t| t != n.place) { n.visible = to.is_some(); if let Some(t) = to { n.place = t; } w.moved = true; }
        }
    }
}
impl Page {
    /// The ring around the part on the plate, and how far it is turned.
    pub fn ring_now(&self, deg: f64) -> Option<Ring> { let (x, y, r) = self.foot?; Some(Ring { mid: Vec3::new(x, y, 0.2), r, deg: self.turning.map_or(deg, |t| t.1) }) }
    /// Shows a new print. Who looked at a layer sees the one at the same height.
    fn put(&mut self, d: Arc<Done>) {
        let z = self.done.as_ref().and_then(|o| o.print.layers.get(self.at)).map(|l| l.z);
        let l = &d.print.layers;
        self.at = if self.all { l.len().saturating_sub(1) } else { z.and_then(|z| l.iter().position(|l| l.z >= z - 1e-6)).unwrap_or(l.len().saturating_sub(1)) };
        if l.is_empty() { self.play = None; }
        if self.all { self.part = 1.0; }
        (self.strand, self.done) = (None, Some(d));
    }
}

/// All that the page says, as text.
pub fn report(a: &App) -> Result<String, Said> {
    use std::fmt::Write;
    let (p, w) = (a.prints().ok_or(say!("the page for the printer is not open"))?, a.work().ok_or(say!("no part is open"))?);
    if p.empty { return Err(say!("the part has no solid that could be printed")); }
    let d = p.done.as_ref().filter(|_| p.exact()).ok_or(say!("this part cannot be sliced"))?;
    let (r, m, f) = (&d.print, a.printer(), a.filament());
    let all = a.print_ranked();
    let mut s = format!("{}, {}, {}\n", w.part.name, m.name, f.name);
    if let Some(q) = all.iter().find(|q| q.is(&d.ask.turn)) { let _ = writeln!(s, "  {}{}", q.name, if d.ask.deg != 0.0 { format!(", turned by {}°", fmt(d.ask.deg, 1)) } else { String::new() }); }
    if !r.layers.is_empty() { let _ = writeln!(s, "  {}, {} g, {} m, {}, {}", app_print::hours(r.time).english(), fmt(r.grams(), 1), fmt(r.metres(), 2), a.money().say(r.grams() / 1000.0 * a.price()), say!("{n} layer|{n} layers", n = r.layers.len()).english()); }
    for c in &d.checks { let _ = writeln!(s, "  {} {}{}", match c.grade { app_print::Grade::Bad => "x", app_print::Grade::Warn => "!", app_print::Grade::Good => "+" }, c.say.english(), c.fix.as_ref().map_or(String::new(), |f| format!(" ({})", f.say().english()))); }
    if let Some(t) = &d.tip { let _ = writeln!(s, "  {}", t.english()); }
    if all.len() > 1 { for q in &all { let _ = writeln!(s, "  side: {}, {}, {} g support{}", q.name, app_print::hours(q.time).english(), fmt(q.support, 1), if q.fits { "" } else { ", does not fit" }); } }
    Ok(s.trim_end().into())
}

/// What prices are given in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Money { Inr, Eur, Usd, Gbp }
impl Money {
    pub const ALL: [Money; 4] = [Money::Inr, Money::Eur, Money::Usd, Money::Gbp];
    pub fn id(self) -> &'static str { match self { Money::Inr => "INR", Money::Eur => "EUR", Money::Usd => "USD", Money::Gbp => "GBP" } }
    pub fn name(self) -> Said { match self { Money::Inr => say!("Rupee"), Money::Eur => say!("Euro"), Money::Usd => say!("Dollar"), Money::Gbp => say!("Pound") } }
    pub fn sign(self) -> &'static str { match self { Money::Inr => "₹", Money::Eur => "€", Money::Usd => "$", Money::Gbp => "£" } }
    /// That of the place whose time the computer shows.
    fn here() -> Self { static HERE: std::sync::OnceLock<Money> = std::sync::OnceLock::new(); *HERE.get_or_init(|| Self::at(jiff::tz::TimeZone::system().iana_name().unwrap_or(""))) }
    fn at(zone: &str) -> Self { match zone { "Asia/Kolkata" | "Asia/Calcutta" => Money::Inr, "Europe/London" => Money::Gbp, z if z.starts_with("America/") || z.starts_with("US/") => Money::Usd, _ => Money::Eur } }
    pub fn say(self, v: f64) -> String { format!("{}{}", self.sign(), if v >= 100.0 || self == Money::Inr { fmt(v, 0) } else { format!("{v:.2}") }) }
}

const DAYS: [&str; 7] = [word!("Monday"), word!("Tuesday"), word!("Wednesday"), word!("Thursday"), word!("Friday"), word!("Saturday"), word!("Sunday")];
const MONTHS: [&str; 12] = [word!("January"), word!("February"), word!("March"), word!("April"), word!("May"), word!("June"), word!("July"), word!("August"), word!("September"), word!("October"), word!("November"), word!("December")];
/// When it is done if it is started now, in words.
pub fn done_at(now: &jiff::Zoned, s: f64) -> Said {
    let Ok(d) = now.checked_add(jiff::SignedDuration::from_secs_f64(s.clamp(0.0, 1e8))) else { return Said::default() };
    let days = now.date().until(d.date()).map_or(0, |s| s.get_days());
    let time = d.strftime("%H:%M");
    match days { 0 => say!("at {time}"), 1 => say!("tomorrow at {time}"), n if n < 7 => say!("on {day} at {time}", day = Said::known(DAYS[d.weekday().to_monday_zero_offset() as usize])), _ => say!("on {day} {month}", day = d.day(), month = Said::known(MONTHS[d.month() as usize - 1])) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_hour_it_is_done() {
        let now: jiff::Zoned = "2026-12-30T21:10[Asia/Kolkata]".parse().unwrap();
        assert_eq!([3600.0, 4.0 * 3600.0, 40.0 * 3600.0].map(|s| done_at(&now, s)), ["at 22:10", "tomorrow at 01:10", "on Friday at 13:10"]);
    }
    #[test]
    fn money_of_a_place() {
        assert_eq!(["Asia/Kolkata", "Europe/Berlin", "America/New_York", "Europe/London", ""].map(Money::at), [Money::Inr, Money::Eur, Money::Usd, Money::Gbp, Money::Eur]);
        assert_eq!((Money::Inr.say(12.4), Money::Eur.say(0.5), Money::Usd.say(123.4)), ("₹12".into(), "€0.50".into(), "$123".into()));
    }
    #[test]
    fn half_a_turn_is_none() { assert_eq!([0.0, 45.0, 180.0, 200.0, -30.0].map(half), [0.0, 45.0, 0.0, 20.0, 150.0]); }
}
