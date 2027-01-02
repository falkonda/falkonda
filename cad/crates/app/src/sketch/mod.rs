//! Drawing on a plane. A mode of its own: the view looks straight at the plane, the strip holds other tools, and
//! Escape never throws anything away.
//!
//! The drawing lives in its step of the document. What is on the screen is a copy of it: a tool can try something out
//! there, and it becomes part of the document only when it is kept.
pub mod alter;
pub mod bring;
pub mod comb;
pub mod curves;
pub mod draw;
pub mod edges;
pub mod flat;
pub mod hand;
pub mod many;
pub mod moving;
pub mod panel;
pub mod reach;
pub mod rules;
pub mod sizes;
pub mod text;
pub mod tool;
pub mod view;
pub mod ways;

use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::{Act, Mood, act, fmt};
use crate::work::{Sel, Work};
use app_doc::app_sketch::{ConId, Constraint, EntityId, Names, Point2, PointId, Regions, Sketch, State};
use app_doc::steps::{Does, On, Put, Region as Mark, Step};
use app_stage::{Cam, Mode};
use app_ui::geom::{Pt, Rect, rect};
use flat::{Flat, bounds};
use kern_math::{Aabb3, Frame, Vec2, Vec3};
use rules::{Fight, Offer, Rule};
use sizes::{Item, is_size};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

/// Something to draw with.
#[derive(Debug)]
pub struct Pencil { pub id: &'static str, pub icon: &'static str, pub name: Said, pub key: &'static str, pub say: Said, /** What other programs call it. */ pub also: Said }
impl Pencil { pub fn key(&self) -> String { crate::keys::of(self.key, self.name.english()) } }
const fn p(id: &'static str, icon: &'static str, name: Said, key: &'static str, say: Said, also: Said) -> Pencil { Pencil { id, icon, name, key, say, also } }
pub const DRAW: &[Pencil] = &[
    p("line", "line", say!("Line"), "L", say!("Lines in a row. A makes the next one a smooth arc."), say!("polyline, tangent arc")),
    p("arc", "arc", say!("Arc"), "A", say!("Two ends, then how far it bulges"), say!("3-point arc")),
    p("circle", "circle", say!("Circle"), "C", say!("Centre and size"), say!("hole, bore")),
    p("rect", "rect", say!("Rectangle"), "R", say!("Corner to corner, or from the middle"), say!("square, box")),
    p("slot", "slot", say!("Slot"), "", say!("A long hole: its two ends, then its width"), say!("centre to centre slot, oblong")),
    p("polygon", "polygon", say!("Polygon"), "", say!("Equal sides, for nuts and knobs"), say!("hexagon, hex")),
    p("ellipse", "ellipse", say!("Ellipse"), "", say!("Centre, half its length, half its width. A part of one too."), say!("elliptical arc, oval, partial ellipse")),
    p("spline", "spline", say!("Spline"), "B", say!("A smooth curve through points, or pulled by them. A click on the first point closes it."), say!("free curve, bezier, NURBS, control point spline, fit point spline")),
    p("conic", "conic", say!("Conic"), "", say!("A curve that leans into a corner: ellipse, parabola or hyperbola"), say!("conic curve, parabola, hyperbola, rho")),
    p("text", "text3d", say!("Text"), "", say!("Words on a point, or along a line, a circle or a curve. Their letters are closed shapes."), say!("sketch text, text on path, lettering, engraving, label, font")),
    p("round", "round", say!("Fillet"), "F", say!("Rounds corners"), say!("sketch round")),
    p("chamfer", "chamfer", say!("Chamfer"), "", say!("Cuts corners off straight, by one size, two, or a size and an angle"), say!("sketch chamfer, bevel, cut corner")),
    p("trim", "trim", say!("Trim"), "T", say!("Cuts a line off where it crosses others"), say!("break, power trim")),
    p("extend", "extend", say!("Extend"), "", say!("Lets a line, an arc or a curve go on to the next one, or two lines meet in a corner"), say!("trim to corner, lengthen, join, extend entities")),
    p("split", "split", say!("Split"), "", say!("Cuts a line in two without a gap"), say!("break, split entities, divide")),
    p("offset", "offset", say!("Offset"), "O", say!("A copy at the same distance all around"), say!("offset curve, offset entities")),
    p("move", "move", say!("Move"), "M", say!("Moves, turns or scales what is picked, or a copy of it, with all that holds it together"), say!("copy, rotate, scale, translate, move entities, copy entities, rotate entities, scale entities")),
    p("repeat", "pattern", say!("Pattern"), "", say!("Repeats what is picked in rows or in a circle. The copies follow the original."), say!("linear sketch pattern, circular sketch pattern, array")),
    p("mirror", "mirror", say!("Mirror"), "", say!("A copy that follows the original"), say!("symmetry, mirror entities")),
    p("edges", "takeover", say!("Project"), "P", say!("Brings edges, faces and other sketches into this one. They follow when those change."), say!("part edges, project geometry, convert entities, use edges, include geometry, intersect, intersection curve, section of a body, cut edges")),
    p("bring", "import", say!("Import"), "", say!("Puts a drawing from a DXF, DWG or SVG file into this one, with exact arcs and curves"), say!("insert DXF, import DWG, AutoCAD, import SVG, vector drawing, laser cutting")),
    p("size", "size", say!("Dimension"), "D", say!("Lengths, distances, diameters and angles"), say!("size, smart dimension, sketch dimension")),
    p("helper", "helper", say!("Construction line"), "X", say!("Dashed lines that guide others and never become part of a shape. Turns picked lines into construction lines and back."), say!("helper line, construction geometry, centerline, centre line")),
];
pub fn pencil(id: &str) -> &'static Pencil { DRAW.iter().find(|p| p.id == id).unwrap_or(&DRAW[0]) }
/// What a tool waits for while nothing is drawn yet: it changes or measures what is there.
pub fn waits(id: &str, s: &Session) -> Option<Said> {
    (s.empty() && matches!(id, "round" | "chamfer" | "trim" | "extend" | "split" | "offset" | "move" | "repeat" | "mirror" | "size")).then_some(say!("Draw something first"))
}

fn ties_of(s: &Step) -> Vec<(u32, app_doc::steps::Source)> { if let Does::Sketch(k) = &s.does { k.ties.clone() } else { vec![] } }

/// Something on the drawing that can be picked or pointed at.
#[derive(Clone, Debug)]
pub enum Thing { Ent(EntityId), Point(PointId), /** A pattern, by its number. */ Repeat(u32), /** A rule or a size. */ Con(ConId), /** All rules of one kind, from the list. */ Cons(Vec<ConId>), /** A closed shape, known by the lines around it. */ Shape(Mark), /** All letters of a text. */ Text(u32) }
impl PartialEq for Thing {
    fn eq(&self, o: &Self) -> bool { match (self, o) { (Self::Ent(a), Self::Ent(b)) => a == b, (Self::Point(a), Self::Point(b)) => a == b, (Self::Con(a), Self::Con(b)) => a == b, (Self::Cons(a), Self::Cons(b)) => a == b, (Self::Shape(a), Self::Shape(b)) => a.lines == b.lines, (Self::Text(a), Self::Text(b)) | (Self::Repeat(a), Self::Repeat(b)) => a == b, _ => false } }
}
impl Thing {
    pub fn con(&self) -> Option<ConId> { if let Self::Con(c) = self { Some(*c) } else { None } }
    pub fn ent(&self) -> Option<EntityId> { if let Self::Ent(e) = self { Some(*e) } else { None } }
    pub fn text(&self) -> Option<u32> { if let Self::Text(id) = self { Some(*id) } else { None } }
    /// Something that can become solid.
    pub fn solid(&self) -> bool { matches!(self, Self::Shape(_) | Self::Text(_) | Self::Repeat(_)) }
    pub fn shape(&self) -> Option<&Mark> { if let Self::Shape(m) = self { Some(m) } else { None } }
}

/// What is worked out from a drawing.
pub struct Know { pub state: State, pub regions: Regions, /** How each closed shape is remembered. */ pub keys: Vec<Mark>, pub names: Names, /** The letters of the texts. */ pub texts: text::Written, /** The drawing with the copies of its patterns. */ pub full: Sketch, /** Patterns that do not work, and why. */ pub wrong: Vec<(u32, Said)> }
impl Know {
    fn of(sk: &Sketch, w: &text::Wants, r: &many::Works) -> Self { let texts = text::written(sk, w); let (full, wrong) = many::filled(sk, r); let regions = many::regions(&full, &texts, r); Self { state: sk.state(), keys: keys(&regions), regions, names: sk.names(), texts, full, wrong } }
    /// Which closed shape this is now, also after lines around it came or went.
    pub fn shape(&self, m: &Mark) -> Option<usize> {
        self.keys.iter().position(|k| k.lines == m.lines && (k.at[0] - m.at[0]).abs() + (k.at[1] - m.at[1]).abs() < 1e-3).or_else(|| self.keys.iter().position(|k| k.lines == m.lines)).or_else(|| {
            let r = app_engine::shape::again(&self.regions, std::slice::from_ref(m))?;
            let k = app_engine::shape::remember(r.first()?);
            self.keys.iter().position(|q| q.lines == k.lines)
        })
    }
}
fn keys(r: &Regions) -> Vec<Mark> { r.list.iter().map(app_engine::shape::remember).collect() }

/// A few words beside the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Word { pub text: Said, pub mood: Tone }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone { Plain, Bad, Warn }
impl From<Tone> for Mood { fn from(t: Tone) -> Self { match t { Tone::Plain => Self::Plain, Tone::Bad => Self::Bad, Tone::Warn => Self::Warn } } }

/// A number that was typed and does not work. It stands below its size until something else happens.
#[derive(Clone, Debug)]
pub struct Slip { /** None for a number that no size holds yet. */ pub con: Option<ConId>, pub say: Said, pub why: Said, pub best: Option<f64>, pub until: f64 }
/// A size that is getting its name, in a small box beside the thing that opened it.
#[derive(Clone, Debug)]
pub struct Baptism { pub con: ConId, pub at: u64, pub now: String, pub why: Option<Said> }

pub enum Tool { Draw(draw::Drawer), Alter(alter::Changer) }
impl Tool {
    pub fn id(&self) -> &'static str { match self { Self::Draw(d) => d.id(), Self::Alter(c) => c.id() } }
    pub fn draws(&self) -> bool { matches!(self, Self::Draw(_)) }
    /// The size that waits for its number.
    pub fn got(&self) -> Option<ConId> { if let Self::Alter(c) = self { c.got } else { None } }
    /// It works with what is picked, so picking goes on.
    pub fn picks(&self) -> bool { matches!(self, Self::Alter(c) if c.picks()) }
}

/// Where the sizes stand.
#[derive(Default)]
pub struct Places {
    pub put: HashMap<ConId, Put>, would: Option<Put>,
    /// The size that comes next stands here.
    next: Option<Put>,
    /// What this was worked out for: which sizes there are, how large everything was, how many closed shapes.
    of: Vec<ConId>, u: f64, shapes: usize,
    /// They go to where they belong now in a short while.
    from: Option<(HashMap<ConId, Put>, f64)>,
}

pub struct Session {
    pub step: u32,
    /// The step as it was read. Another one in the document means that something else has changed it.
    of: Arc<Step>,
    /// What is on the screen: the drawing of the document, or what a tool tries out.
    pub sk: Sketch,
    /// Sizes the hand has put somewhere, those of the document and those of what is tried out.
    pub puts: Vec<Put>,
    /// Lines that were projected.
    pub ties: Vec<(u32, app_doc::steps::Source)>,
    /// Its texts, and what their words and numbers come to.
    pub texts: Vec<app_doc::steps::Lettering>, wants: text::Wants,
    /// Its patterns, and what their numbers come to.
    pub repeats: Vec<app_doc::steps::Repeat>, works: many::Works,
    pub frame: Frame,
    /// Counts every change of what is on the screen.
    pub rev: u64,
    pub know: Know,
    /// The view, the planes and the look from before.
    back: Cam, planes: Vec<On>, look: (Mode, bool),
    /// It was begun just now, so leaving it empty leaves nothing behind.
    made: bool,
    /// How much there was to undo when it was opened, and how much was undone since.
    floor: usize, undone: usize,
    pub sel: Vec<Thing>, pub hot: Option<Thing>,
    /// Where the last thing was picked, and where the pointer is.
    pub at: Option<Point2>, pub mouse: Option<Pt>,
    pub tool: Option<Tool>,
    /// New lines are helper lines. All rules show.
    pub help: bool, pub marks: bool,
    /// Picked curves show how much they bend.
    pub comb: bool,
    /// Rules that came just now show for a moment.
    pub fresh: (Vec<ConId>, f64),
    /// A size lights up for a moment.
    flash: Option<f64>,
    pub fight: Option<Fight>, pub slip: Option<Slip>, pub word: Option<Word>,
    /// What a rule under the pointer would make of it.
    pub ghost: Option<Sketch>,
    pub naming: Option<Baptism>,
    pub ways: ways::Ways,
    pub hand: hand::Hand,
    pub places: Places, pub items: Vec<Item>, pub would: Option<Item>,
    pub offers: Vec<Offer>, offers_of: (u64, Vec<Thing>),
    /// Which kind of rule is open in the list.
    pub open_rule: Option<Rule>,
    /// The view has arrived, so sizes can stand where they belong.
    pub seen: bool,
    /// The view is still the one the app chose.
    own_view: bool,
    told: bool,
    /// The closed shapes as triangles, and the state of the drawing they were made for.
    mesh: RefCell<(u64, Vec<Vec<[Vec2; 3]>>)>,
    /// On which side of what is picked the small menu stood last. It stays there while it can.
    spot: Cell<usize>,
}

/// How long a new rule shows, how long it takes to come, and how long a number shows that does not work.
const FRESH: f64 = 2400.0;
const POP: f64 = 220.0;
const SLIP: f64 = 9000.0;

impl Session {
    /// The face it lies on, if it lies on one.
    pub fn on_face(&self) -> Option<app_doc::Face> { if let Does::Sketch(k) = &self.of.does && let app_doc::steps::On::Face(f) = &k.on { Some(*f) } else { None } }
    pub fn con(&self, id: ConId) -> Option<&Constraint> { self.sk.constraint(id) }
    /// The drawing as the document has it.
    pub fn base(&self) -> &Sketch { self.of.sketch().unwrap_or(&self.sk) }
    /// Sizes the hand has put somewhere.
    pub fn doc_puts(&self) -> &[Put] { if let Does::Sketch(k) = &self.of.does { &k.puts } else { &[] } }
    pub fn put_of(&self, id: ConId) -> Put { self.puts.iter().find(|p| p.size == id.number()).or_else(|| self.places.put.get(&id)).cloned().unwrap_or_default() }
    /// The step is another one in the document now.
    fn reread(&mut self, of: Arc<Step>) { self.of = of; self.puts = self.doc_puts().to_vec(); self.ties = ties_of(&self.of); self.texts = text::texts_of(&self.of).to_vec(); self.repeats = many::repeats_of(&self.of).to_vec(); }
    /// Whether a line was projected and follows something.
    /// Both parts of something that was cut in two follow what the whole one did.
    pub fn tie_halves(&mut self, two: &[[EntityId; 2]]) { for [a, b] in two { if let Some(t) = self.ties.iter().find(|t| t.0 == a.number()) { let t = (b.number(), t.1.clone()); self.ties.push(t); } } }
    pub fn is_tied(&self, id: EntityId) -> bool { self.ties.iter().any(|t| t.0 == id.number()) }
    /// What is drawn right now: moved along a way while one is shown.
    pub fn posed(&self) -> Option<&Sketch> { self.ways.posed() }
    pub fn wants(&self) -> &text::Wants { &self.wants }
    pub fn works(&self) -> &many::Works { &self.works }
    pub fn holding(&self) -> bool { !matches!(self.hand, hand::Hand::Free) }
    /// Whether there is a line that is part of the drawing.
    pub fn lines(&self) -> bool { self.sk.entities().iter().any(|e| !e.help && !matches!(e.what, app_doc::app_sketch::Entity::Dot { .. })) }
    pub fn empty(&self) -> bool { self.sk.entities().is_empty() }
    /// Everything picked can become solid.
    pub fn solids(&self) -> bool { !self.sel.is_empty() && self.sel.iter().all(Thing::solid) }
    pub fn size_item(&self, id: ConId) -> Option<&Item> { self.items.iter().find(|i| i.id == Some(id)) }
    /// How wide the drawing is, to tell a small gap from a missing line.
    pub fn extent(&self) -> f64 { bounds(&self.sk).map_or(1.0, |b| (b[2] - b[0]).max(b[3] - b[1]).max(1.0)) }
    pub fn is_picked(&self, q: &Thing) -> bool { self.sel.contains(q) }

    pub fn say(&mut self, text: impl Into<Said>, mood: Tone) { let text = text.into(); self.word = (!text.is_empty()).then_some(Word { text, mood }); }

    /// The drawing on the screen is another one now. What was worked out from it is worked out again; while the hand
    /// still moves only what has to follow.
    pub fn learn(&mut self, whole: bool) {
        self.rev += 1;
        if whole { self.know = Know::of(&self.sk, &self.wants, &self.works); self.keep_picks(); } else { self.know.texts = text::written(&self.sk, &self.wants); (self.know.full, self.know.wrong) = many::filled(&self.sk, &self.works); self.know.regions = many::regions(&self.know.full, &self.know.texts, &self.works); self.know.keys = keys(&self.know.regions); }
    }
    pub fn show(&mut self, sk: Sketch) { self.sk = sk; self.learn(true); }
    fn there(&self, q: &Thing) -> bool {
        match q {
            Thing::Ent(e) => e.axis().is_some() || self.sk.drawn(*e).is_some(), Thing::Con(c) => self.con(*c).is_some(), Thing::Cons(l) => l.iter().any(|c| self.con(*c).is_some()), Thing::Shape(m) => self.know.shape(m).is_some(), Thing::Text(id) => self.text(*id).is_some(), Thing::Repeat(id) => self.repeat(*id).is_some(),
            Thing::Point(p) => *p == PointId::ORIGIN || self.sk.entities().iter().any(|e| e.what.points().any(|q| q == *p)),
        }
    }
    /// Lets go of what is not there any more.
    fn keep_picks(&mut self) {
        let mut sel = std::mem::take(&mut self.sel);
        sel.retain(|q| self.there(q));
        for q in &mut sel { if let Thing::Shape(m) = q && let Some(i) = self.know.shape(m) { *m = self.know.keys[i].clone(); } }
        self.sel = sel;
        if self.hot.as_ref().is_some_and(|q| !self.there(q)) { self.hot = None; }
        if self.sel.is_empty() { self.at = None; }
    }
    pub fn mark_fresh(&mut self, ids: Vec<ConId>, now: f64) { if !ids.is_empty() { self.fresh = (ids, now + FRESH); } }

    /// Puts the sizes where they belong. Only when something came or went, or the view is much closer or farther.
    fn lay(&mut self, flat: &Flat, free: Rect, now: f64, calm: bool) {
        let would = self.ways.would(&self.sk);
        let of: Vec<ConId> = sizes::sizes(&self.sk).map(|c| c.id).collect();
        if let Some(p) = self.places.next.take() && let Some(id) = of.iter().find(|id| !self.places.put.contains_key(id)) { self.places.put.insert(*id, Put { size: id.number(), ..p }); }
        let rest = !self.holding() && self.posed().is_none();
        let first = self.places.u == 0.0;
        let zoomed = flat.straight && (flat.u / self.places.u.max(1e-12)).ln().abs() > 0.32;
        let shapes = self.know.regions.list.len();
        let closed = rest && !first && shapes != self.places.shapes && self.tool.as_ref().is_none_or(|t| t.got().is_none());
        if !first && of == self.places.of && !(rest && zoomed) && !closed {
            // only the size that a sentence would add
            if would.is_some() != self.places.would.is_some() {
                self.places.would = would.as_ref().and_then(|w| sizes::layout(&sizes::Ask { sk: &self.sk, regions: &self.know.regions, own: &self.puts, old: Some(&self.places.put), keep: true, would: Some(w), flat, free }).1);
            }
            return;
        }
        // a size that stands well stays where it is: nobody wants to look for a number again after every line
        let (put, thought) = sizes::layout(&sizes::Ask { sk: &self.sk, regions: &self.know.regions, own: &self.puts, old: Some(&self.places.put), keep: false, would: would.as_ref(), flat, free });
        let was = std::mem::take(&mut self.places);
        let from = (closed && !calm && was.put.iter().any(|(id, p)| put.get(id).is_some_and(|q| q != p))).then_some((was.put, now));
        self.places = Places { put, would: thought, next: None, of, u: flat.u, shapes, from };
    }
    /// Where a size stands at this moment.
    fn placed(&self, id: ConId, now: f64) -> Put {
        let to = self.put_of(id);
        let Some((from, since)) = &self.places.from else { return to };
        let t = ((now - since) / 200.0).clamp(0.0, 1.0);
        from.get(&id).filter(|_| self.puts.iter().all(|p| p.size != id.number())).map_or(to.clone(), |f| sizes::between(f, &to, 1.0 - (1.0 - t).powi(3)))
    }
    fn itemize(&mut self, flat: &Flat, now: f64) {
        if !self.seen { (self.items, self.would) = (vec![], None); return; }
        let posed = self.posed();
        let text = |c: &Constraint, at: &Sketch| { let s = sizes::words(&c.kind, sizes::value(at, c, posed.is_some())); if c.driven { format!("({s})") } else { s } };
        let items = sizes::sizes(&self.sk).filter_map(|c| { let mut i = sizes::item(c, &self.sk, posed, &self.placed(c.id, now), text(c, posed.unwrap_or(&self.sk)), flat)?; i.id = Some(c.id); Some(i) }).collect();
        let would = self.ways.would(&self.sk).and_then(|c| {
            let q = posed.unwrap_or(&self.sk);
            let v = q.measure(&c.kind).filter(|v| v.is_finite())?;
            sizes::item(&c, &self.sk, posed, self.places.would.as_ref()?, format!("{}{}{}", sizes::sign(&c.kind), if posed.is_some() { format!("{v:.1}") } else { fmt(v, 3) }, if sizes::is_angle(&c.kind) { "°" } else { "" }), flat)
        });
        (self.items, self.would) = (items, would);
    }
}

impl Work {
    pub fn flat_of(&self, id: u32) -> Option<Frame> { let s = self.part.step(id)?; if let Does::Sketch(k) = &s.does { self.built.as_ref().and_then(|b| b.flats.get(&id)).map(|f| f.frame).or_else(|| self.frame(&k.on)) } else { None } }

    /// Straight at the plane, with the drawing and a good part of what is behind it in view.
    fn sketch_cam(&self, s: &Session, from: Cam) -> Cam {
        let f = &s.frame;
        // the part, in the numbers of the drawing
        let mut part = self.bounds();
        // on a face of a part beside this one, that part is what is drawn on
        if let Some(q) = s.on_face() && let Some((i, ..)) = self.find_near(&q) && let Some(i) = self.scene.items.get(i) { part = part.union(i.bounds()); }
        let m = (!part.is_empty()).then(|| {
            let (a, b) = (part.min, part.max);
            let mut q = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for i in 0..8 { let p = f.to_local(Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z })); q = [q[0].min(p.x), q[1].min(p.y), q[2].max(p.x), q[3].max(p.y)]; }
            q
        });
        let own = match (bounds(&s.sk), s.coming().and_then(bounds)) { (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]), (a, b) => a.or(b) };
        // an empty drawing shows the picture that will be drawn over
        let own = own.or_else(|| self.images_on(f).into_iter().flat_map(|q| q.1).fold(None, |b: Option<[f64; 4]>, p| Some(b.map_or([p.x, p.y, p.x, p.y], |b| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]))));
        let b = match (own, m) {
            (None, None) => [-20.0, -15.0, 100.0, 65.0],
            (Some(b), None) => b,
            (None, Some(q)) => q,
            (Some(b), Some(q)) if (b[2] - b[0]) * 3.0 < q[2] - q[0] => { let w = ((b[2] - b[0]) * 1.1).max((b[3] - b[1]) * 1.8).max((q[2] - q[0]) * 0.2); let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0); [x - w, y - w * 0.6, x + w, y + w * 0.6] }
            (Some(b), Some(q)) => [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[2]), b[3].max(q[3])],
        };
        let l = (b[2] - b[0]).max(b[3] - b[1]).max(1.0) * 0.06;
        let b = [b[0] - l, b[1] - l, b[2] + l, b[3] + l];
        let at = |x: f64, y: f64| f.to_world(Vec3::new(x, y, 0.0));
        let near = Aabb3::from_points([at(b[0], b[1]), at(b[2], b[1]), at(b[2], b[3]), at(b[0], b[3])]);
        // around the drawing there has to be room for its sizes
        let n = sizes::sizes(&s.sk).count();
        let (w, h) = ((self.room.w as f64).max(80.0), (self.room.h as f64).max(80.0));
        let (x, y) = ((b[2] - b[0]) / w, (b[3] - b[1]) / h);
        let (mx, my) = (if n > 0 { 80f64 } else { 30.0 }.min(w * 0.2), if n > 0 { 62f64 } else { 30.0 }.min(h * 0.2));
        let pad = if n > 0 { 1.34f64 } else { 1.12 }.max((x * w / (w - 2.0 * mx)).max(y * h / (h - 2.0 * my)) / x.max(y).max(1e-12));
        let (yaw, pitch) = from.facing(f.z());
        Cam { yaw, pitch, fov: app_stage::cam::FLAT, roll: 0.0, ..from }.fit(near, w, h, [0.0; 4], pad)
    }
}

impl App {
    pub fn session(&self) -> Option<&Session> { self.work()?.sketch.as_ref() }
    pub fn session_mut(&mut self) -> Option<&mut Session> { self.work_mut()?.sketch.as_mut() }
    /// The plane as the window shows it now.
    pub fn flat(&self) -> Option<Flat> { let w = self.work()?; Some(Flat::new(w, w.sketch.as_ref()?.frame)) }
    fn quiet(&self, ms: f64) -> f64 { if self.calm() { 0.0 } else { ms } }

    // ---- in and out ----
    /// A drawing tool, wherever it was asked for. Outside a drawing it goes to the sketch or the plane that is picked,
    /// or waits for the one that is picked next.
    pub fn draw_with(&mut self, id: &'static str) {
        if self.session().is_none() {
            if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()).filter(|t| t.id == "sketch" && t.then != Some(id)) { t.then = Some(id); self.dirty = true; return; }
            self.start("sketch");
            if self.session().is_none() { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.then = Some(id); } return; }
        }
        if id == "helper" { self.flip_helper(); } else { self.pencil(Some(id)); }
    }
    /// The plane or the sketch the tool has waited for.
    pub fn draw_on(&mut self, on: On) { let then = self.waited(); self.new_sketch(on); self.go_on(then); }
    pub fn draw_in(&mut self, id: u32) { let then = self.waited(); self.open_sketch(id); self.go_on(then); }
    fn waited(&mut self) -> Option<&'static str> { let then = self.tool().and_then(|t| t.then); self.leave_tool(true); then }
    fn go_on(&mut self, then: Option<&'static str>) { if let Some(id) = then && self.session().is_some() { self.draw_with(id); } }
    pub fn new_sketch(&mut self, on: On) {
        let r = self.edit(|p| Ok(p.add(Does::Sketch(app_doc::steps::Sketch { on, ..Default::default() }))));
        if let Ok(id) = r { self.enter_sketch(id, true); }
    }
    pub fn open_sketch(&mut self, id: u32) { self.enter_sketch(id, false); }
    fn enter_sketch(&mut self, id: u32, made: bool) {
        self.leave_open();
        if self.work().is_some_and(|w| w.holds()) { self.leave_tool(true); }
        let (now, ms, t) = (self.clock, self.quiet(460.0), self.t);
        let Some(w) = self.work_mut() else { return };
        let Some(of) = w.part.step(id).cloned() else { return };
        let Some(sk) = of.sketch().cloned() else { return };
        // a plane that is gone cannot be drawn on, but the drawing can still be seen
        let frame = w.flat_of(id).unwrap_or(Frame::WORLD);
        w.sel.clear();
        (w.hot, w.hot_plane, w.hot_step) = (None, None, None);
        let wants = text::wants(&w.part, &w.vals, &of);
        let works = many::works(&w.vals, &of);
        let s = Session {
            step: id, know: Know::of(&sk, &wants, &works), wants, works, texts: text::texts_of(&of).to_vec(), repeats: many::repeats_of(&of).to_vec(), sk, puts: if let Does::Sketch(k) = &of.does { k.puts.clone() } else { vec![] }, ties: ties_of(&of), of, frame, rev: 1, back: w.flight_end(), planes: std::mem::take(&mut w.planes), look: (w.scene.mode, w.scene.floor), naming: None, made, floor: w.past.depth(), undone: 0, sel: vec![], hot: None, at: None, mouse: None, tool: None, help: false, marks: false, comb: false, fresh: (vec![], 0.0), flash: None, fight: None, slip: None, word: None, ghost: None,
            ways: Default::default(), hand: Default::default(), places: Default::default(), items: vec![], would: None, offers: vec![], offers_of: (0, vec![]), open_rule: None, seen: false, own_view: true, told: false, mesh: Default::default(), spot: Cell::new(0),
        };
        let to = w.sketch_cam(&s, w.scene.cam);
        w.sketch = Some(s);
        w.own_view = false;
        // the finished part stands behind the drawing like glass
        (w.scene.mode, w.scene.floor) = (Mode::Glass, false);
        w.dress(t);
        w.fly(to, now, ms);
        w.paint(t, false);
        w.hand = w.part.users(id).first().copied().unwrap_or(0);
        (self.menu, self.ring, self.live, self.typing) = (None, None, None, None);
        self.ask(false);
        self.dirty = true;
    }
    /// Back to the part. What a tool still tries out is kept or dropped.
    pub fn leave_sketch(&mut self, keep: bool) {
        if self.session().is_none() { return; }
        if keep { self.put_down(); }
        self.words_done();
        self.live = None;
        self.typing = None;
        let (now, ms, t) = (self.clock, self.quiet(420.0), self.t);
        let Some(w) = self.work_mut() else { return };
        let Some(s) = w.sketch.take() else { return };
        let id = s.step;
        // the first sketch of a part takes the place of the planes that helped to begin
        if w.part.steps.iter().filter(|s| w.part.beside(s.id).is_none()).count() != 1 || !keep { w.planes = s.planes; }
        (w.scene.mode, w.scene.floor) = s.look;
        w.dress(t);
        w.hand = 0;
        w.moved = true;
        let bare = w.part.step(id).and_then(|q| q.sketch()).is_none_or(|k| k.entities().is_empty()) && w.part.users(id).is_empty();
        // an empty sketch is of no use to anyone
        let gone = if !bare { false } else if s.made && w.past.depth() <= s.floor && let Some(old) = w.past.forget() { w.part = old.part; w.changed(); true } else { let r = self.edit(|p| { p.remove(&[id]); Ok(()) }); r.is_ok() };
        let Some(w) = self.work_mut() else { return };
        w.sel.clear();
        let mut to = s.back;
        if w.shown.is_empty() && !gone && w.within.is_none() { to = w.best(to.yaw, to.pitch, to.fov); }
        // someone who came from a view straight down sees the new shape better from the side
        if to.pitch.abs() > 1.56 && !w.shown.is_empty() { to = w.best((-62f64).to_radians(), 38f64.to_radians(), app_stage::cam::DEEP); }
        w.fly(to, now, ms);
        // between other parts one comes back to where one looked from
        w.own_view = w.within.is_none();
        self.ask(false);
        if !gone { self.pick(Sel::Step(id), false); }
        self.dirty = true;
    }
    /// Everything in view again, straight from the front.
    pub fn sketch_fit(&mut self, ms: f64) {
        let (now, ms) = (self.clock, self.quiet(ms));
        let Some(w) = self.work_mut() else { return };
        let Some(s) = &w.sketch else { return };
        let to = w.sketch_cam(s, w.scene.cam);
        w.fly(to, now, ms);
        if let Some(s) = &mut w.sketch { s.own_view = true; }
        self.dirty = true;
    }
    /// The window or a panel changed its size.
    pub fn sketch_sized(&mut self) {
        let Some(w) = self.work_mut() else { return };
        let Some(s) = w.sketch.as_ref().filter(|s| s.own_view) else { return };
        let to = w.sketch_cam(s, w.scene.cam);
        w.scene.cam = to;
        w.flight = None;
        w.moved = true;
    }
    /// Someone moved the view by hand.
    pub fn sketch_view_moved(&mut self) { if let Some(s) = self.session_mut() { s.own_view = false; } }
    fn in_view(&self) -> bool {
        let (Some(f), Some(b)) = (self.flat(), self.session().and_then(|s| bounds(&s.sk))) else { return true };
        let r = f.room.grow(-4.0);
        [(0, 1), (2, 1), (2, 3), (0, 3)].iter().all(|(i, j)| { let p = f.px(Point2::new(b[*i], b[*j])); p.x > r.x && p.x < r.right() && p.y > r.y && p.y < r.bottom() })
    }

    // ---- keeping the document and the screen the same ----

    /// Called before every view: reads the document again if something else has changed it, and gets everything ready
    /// that the view shows.
    pub fn sketch_ready(&mut self) {
        let (now, calm) = (self.clock, self.calm());
        let sliding = self.live.as_ref().is_some_and(|l| l.moving);
        let Some(w) = self.work_mut() else { return };
        let Some(s) = &w.sketch else { return };
        let Some(step) = w.part.step(s.step).cloned() else { self.leave_sketch(false); return };
        let moved = !Arc::ptr_eq(&step, &s.of);
        let (wants, works) = (text::wants(&w.part, &w.vals, &step), many::works(&w.vals, &step));
        let frame = w.flat_of(s.step);
        let flying = w.flight.is_some();
        let Some(s) = &mut w.sketch else { return };
        if let Some(f) = frame { s.frame = f; }
        if moved {
            let same = s.of.sketch() == step.sketch();
            let trial = s.sk != *s.base();
            s.reread(step);
            if !same || trial && s.tool.as_ref().is_none_or(|t| t.got().is_none()) {
                if let Some(Tool::Alter(c)) = &mut s.tool { c.drop_trial(); }
                let sk = s.base().clone();
                s.sk = sk;
                (s.wants, s.works) = (wants, works);
                s.learn(!s.holding() && !sliding);
            } else if s.reword(wants, works) { s.learn(!s.holding() && !sliding); }
        } else if s.reword(wants, works) { s.learn(!s.holding() && !sliding); }
        if !s.seen && !flying { s.seen = true; }
        self.sync_fields();
        let Some(flat) = self.flat() else { return };
        let free = self.free_room();
        let resting = self.work().is_some_and(|w| w.flight.is_none());
        let Some(s) = self.session_mut() else { return };
        if s.seen && resting { s.lay(&flat, free, now, calm); }
        if let Some((_, since)) = s.places.from && now - since >= 200.0 { s.places.from = None; }
        s.itemize(&flat, now);
        // rules that make sense for what is picked, each tried out on a copy
        let key = (s.rev, s.sel.clone());
        if s.sel.is_empty() { (s.offers, s.offers_of) = (vec![], (0, vec![])); }
        else if s.offers_of != key && !s.holding() && !sliding {
            let at = s.at.or_else(|| s.sel.last().and_then(|q| hand::centre(s, q))).unwrap_or(Point2::ZERO);
            s.offers = rules::offers(&s.sk, &s.know.names, &s.sel, at);
            s.offers_of = key;
        }
        self.look_for_ways();
        if std::mem::take(&mut self.fit_soon) { self.sketch_fit(320.0); }
    }
    /// The part of the stage that nothing covers for good.
    pub fn free_room(&self) -> Rect { let r = self.stage(); rect(r.x, r.y, r.w, r.h) }

    /// The drawing becomes this. While a hand still moves, `done` is false and all of it stays one step back.
    pub fn commit(&mut self, sk: Sketch, done: bool) {
        let saw = done && self.in_view();
        if done && self.say.as_ref().is_some_and(|q| q.act.is_some()) { self.say = None; }
        let Some(s) = self.session_mut() else { return };
        let id = s.step;
        s.ghost = None;
        s.ways.stop();
        if done { s.undone = 0; }
        let (new, puts, ties, texts, mut repeats) = (sk.clone(), s.puts.clone(), s.ties.clone(), s.texts.clone(), s.repeats.clone());
        let lost = texts.iter().filter(|t| new.entity(EntityId::new(t.on)).is_none()).count();
        let r = self.change(!done, move |p| {
            let Some(Does::Sketch(k)) = p.step_mut(id).map(|q| &mut q.does) else { return Err(say!("This sketch is not there any more")) };
            k.puts = puts;
            k.puts.retain(|q| new.constraint(ConId::new(q.size)).is_some());
            k.ties = ties;
            k.ties.retain(|t| new.entity(EntityId::new(t.0)).is_some());
            k.texts = texts;
            k.texts.retain(|t| new.entity(EntityId::new(t.on)).is_some());
            many::trimmed(&mut repeats, &new);
            k.repeats = repeats;
            k.draw.0 = new;
            Ok(())
        });
        if done { self.settle(); }
        if let Err(e) = r { self.tell(&e, None); return; }
        let Some(w) = self.work_mut() else { return };
        let Some(of) = w.part.step(id).cloned() else { return };
        let (wants, works) = (text::wants(&w.part, &w.vals, &of), many::works(&w.vals, &of));
        let Some(s) = &mut w.sketch else { return };
        s.reread(of);
        (s.wants, s.works) = (wants, works);
        s.sk = sk;
        s.learn(done);
        self.dirty = true;
        if saw && !self.in_view() { self.sketch_fit(320.0); }
        if done && lost > 0 { self.tell(if lost == 1 { say!("The text that stood there is gone too") } else { say!("The texts that stood there are gone too") }, Self::undo_act()); }
    }
    /// A change of the step that is not the drawing itself: where a size stands.
    pub fn put_size(&mut self, put: Put, done: bool) {
        let Some(id) = self.session().map(|s| s.step) else { return };
        let _ = self.change(!done, |p| {
            let Some(Does::Sketch(k)) = p.step_mut(id).map(|q| &mut q.does) else { return Err(say!("This sketch is not there any more")) };
            if let Some(o) = k.puts.iter_mut().find(|q| q.size == put.size) { *o = put; } else { k.puts.push(put); }
            Ok(())
        });
        if done { self.settle(); }
        let Some(w) = self.work_mut() else { return };
        if let (Some(of), Some(s)) = (w.part.step(id).cloned(), &mut w.sketch) { s.reread(of); }
        self.dirty = true;
    }
    /// New rules show for a moment where they hold.
    pub fn show_fresh(&mut self, ids: Vec<ConId>) { let now = self.clock; if let Some(s) = self.session_mut() { let l: Vec<ConId> = ids.into_iter().filter(|id| s.con(*id).is_some_and(|c| rules::is_rule(&s.sk, c))).collect(); s.mark_fresh(l, now); } }
    pub fn undo_act() -> Option<(Said, Act)> { Some((say!("Undo"), act(|a| a.undo()))) }

    // ---- time ----
    /// True while something in the sketch still moves.
    pub fn sketch_tick(&mut self) -> bool {
        let now = self.clock;
        let calm = self.calm();
        let flying = self.work().is_some_and(|w| w.flight.is_some());
        let Some(s) = self.session_mut() else { return false };
        let mut again = false;
        if !s.fresh.0.is_empty() && now >= s.fresh.1 { s.fresh.0.clear(); again = true; }
        if s.flash.is_some_and(|f| now >= f) { (s.flash, s.hot) = (None, None); again = true; }
        if s.slip.as_ref().is_some_and(|q| now >= q.until) { s.slip = None; again = true; }
        let mut busy = s.places.from.is_some() || !s.seen && !flying || !calm && !s.fresh.0.is_empty() && now < s.fresh.1 - FRESH + POP;
        if s.ways.go_on(&s.sk, now, calm) { busy = true; }
        if busy || again { self.dirty = true; }
        busy
    }
    pub fn sketch_wake(&self) -> Option<f64> {
        let s = self.session()?;
        [(!s.fresh.0.is_empty()).then_some(s.fresh.1), s.flash, s.slip.as_ref().map(|q| q.until)].into_iter().flatten().reduce(f64::min)
    }

    // ---- undo: step by step inside the sketch, never past the point where it was opened ----
    pub fn sketch_can_undo(&self) -> bool { self.work().is_some_and(|w| w.sketch.as_ref().is_some_and(|s| w.past.depth() > s.floor || match &s.tool { Some(Tool::Draw(d)) => d.begun(), Some(Tool::Alter(c)) => c.waits(), None => false })) }
    pub fn sketch_can_redo(&self) -> bool { self.work().is_some_and(|w| w.past.can_redo() && w.sketch.as_ref().is_some_and(|s| s.undone > 0)) }
    pub fn sketch_undo(&mut self, back: bool) {
        self.typing = None;
        self.dirty = true;
        self.words_done();
        if back && self.tool_undo() { return; }
        let ok = if back { self.work().is_some_and(|w| w.sketch.as_ref().is_some_and(|s| w.past.depth() > s.floor)) } else { self.sketch_can_redo() };
        if !ok { self.tell(if back { say!("This is how it was when you opened the sketch") } else { say!("Nothing to do again") }, None); return; }
        if self.say.as_ref().is_some_and(|q| q.act.is_some()) { self.say = None; }
        self.go_back(back);
        if let Some(s) = self.session_mut() {
            s.undone = if back { s.undone + 1 } else { s.undone - 1 };
            (s.fight, s.slip, s.ghost) = (None, None, None);
            s.fresh.0.clear();
            s.ways.stop();
        }
        self.sketch_ready();
        self.tool_undone(back);
    }

    /// Lets go of one thing after another, but never of the sketch itself.
    pub fn sketch_escape(&mut self) {
        self.dirty = true;
        let Some(s) = self.session_mut() else { return };
        if s.fight.take().is_some() | s.slip.take().is_some() { return; }
        if matches!(s.hand, hand::Hand::Window { .. }) { return; }
        if s.tool.is_some() { if !self.tool_escape() { self.pencil(None); } return; }
        if !s.sel.is_empty() { self.pick_thing(None, false, None); return; }
        if !s.told { s.told = true; self.tell_until(say!("You are still in the sketch. Enter finishes it."), (say!("Done"), act(|a| a.leave_sketch(true))), |a| a.session().is_none()); }
    }

    // ---- keys ----
    pub fn sketch_key(&mut self, k: &str) -> bool {
        if self.session().is_none() { return false; }
        if self.sketch_tool_key(k) { return true; }
        let c = k.chars().next().filter(|_| k.chars().count() == 1);
        // a digit goes straight into the number that is meant
        if c.is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '(' | '=' | '-')) { self.sketch_type(match c { Some('=') => None, Some(',') => Some('.'), c => c }); return true; }
        let (has, id) = self.session().map_or((false, None), |s| (s.tool.is_some(), s.tool.as_ref().map(|t| t.id())));
        match k {
            "Enter" => {
                if has { self.tool_enter(); return true; }
                if self.session().is_some_and(Session::solids) { self.pull_up(); return true; }
                self.leave_sketch(true);
            }
            "Del" | "Backspace" => if has { self.sketch_undo(true); } else if self.session().is_some_and(|s| !s.sel.is_empty()) { self.wipe(None); },
            "X" => self.flip_helper(),
            "E" => self.pull_up(),
            "L" | "A" | "C" | "R" | "B" | "F" | "T" | "O" | "D" | "P" | "M" => {
                let to = match k { "L" => "line", "A" => "arc", "C" => "circle", "R" => "rect", "B" => "spline", "F" => "round", "T" => "trim", "O" => "offset", "P" => "edges", "M" => "move", _ => "size" };
                let idle = self.session().and_then(|s| s.tool.as_ref()).is_some_and(|t| if let Tool::Draw(d) = t { !d.begun() } else { true });
                // the same key again puts it down, except for lines, where it is pressed out of habit
                if id == Some(to) { if idle && to != "line" { self.pencil(None); } } else { self.pencil(Some(to)); }
            }
            "V" => if let Some(s) = self.session_mut() { s.marks = !s.marks; },
            "H" | "Q" | "W" | "I" | "Shift M" | "Shift F" | "Shift S" | "Shift A" => self.tell(say!("This belongs to the part. Enter finishes the sketch."), Some((say!("Done"), act(|a| a.leave_sketch(true))))),
            "N" | "F6" | "Home" => self.sketch_fit(320.0),
            _ => return false,
        }
        true
    }
    /// A digit or an open number for what is picked, or for the tool in the hand.
    fn sketch_type(&mut self, c: Option<char>) {
        if self.session().is_some_and(|s| s.tool.is_some()) { self.tool_type(c); return; }
        let Some(s) = self.session() else { return };
        let [one] = &s.sel[..] else { return };
        let own = match one { Thing::Con(id) => s.con(*id).filter(|c| is_size(c)).map(|c| c.id), Thing::Ent(e) => rules::size_of(&s.sk, *e).map(|c| c.id), _ => None };
        match own { Some(id) => self.type_size(id, c), None => if let Thing::Ent(e) = one && s.sk.entity(*e).is_some_and(|e| e.is_curve() && e.beside().is_none()) { self.type_curve(c); } else if let Thing::Ent(e) = one && rules::as_size(&s.sk, *e).is_some() { self.type_own(ecad_say::code("sk loose"), "bar", c); } }
    }

    // ---- from the drawing to the solid ----
    /// Leaves the sketch and pulls up what is picked, or everything that is closed.
    pub fn pull_up(&mut self) {
        if self.session().is_some_and(|s| s.tool.is_some()) { self.pencil(None); }
        let Some(s) = self.session() else { return };
        let id = s.step;
        if s.know.regions.list.is_empty() {
            let g = s.know.regions.gaps.len();
            if s.empty() { self.tell(say!("Draw a closed shape first"), None); }
            else if g > 0 {
                let far = s.know.regions.gaps[0].width > 0.12 * s.extent();
                let end = s.know.regions.gaps[0].end;
                let text = if g > 1 { say!("The outline is still open in {g} places") } else { say!("The outline is still open") };
                self.tell(&text, (g == 1).then(|| (if far { say!("Close with a line") } else { say!("Join the ends") }, act(|a| a.close_gap(0)))));
                if let Some(s) = self.session_mut() { s.hot = Some(Thing::Point(end)); }
            } else { self.tell(say!("Only closed shapes can become solid"), Some((say!("Make a wall"), act(|a| a.wall_up())))); }
            return;
        }
        let picked: Vec<Mark> = s.sel.iter().flat_map(|q| match q { Thing::Repeat(id) => s.repeat_marks(*id), Thing::Text(id) => s.text_mark(*id).into_iter().collect(), q => q.shape().cloned().into_iter().collect() }).collect();
        self.leave_sketch(true);
        let Some(w) = self.work_mut() else { return };
        w.sel = if picked.is_empty() { vec![crate::work::Picked { what: Sel::Step(id), at: None }] } else { picked.into_iter().map(|m| crate::work::Picked { what: Sel::Shape(id, m), at: None }).collect() };
        self.start("extrude");
    }
    /// Leaves the sketch and gives its lines a wall.
    pub fn wall_up(&mut self) {
        if self.session().is_some_and(|s| s.tool.is_some()) { self.pencil(None); }
        let Some(id) = self.session().map(|s| s.step) else { return };
        self.leave_sketch(true);
        let Some(w) = self.work_mut() else { return };
        w.sel = vec![crate::work::Picked { what: Sel::Step(id), at: None }];
        self.start("extrude");
    }
    /// Joins an open place, or draws the line that is missing.
    pub fn close_gap(&mut self, i: usize) {
        use app_doc::app_sketch::ConKind;
        let Some(s) = self.session() else { return };
        let Some(g) = s.know.regions.gaps.get(i).cloned() else { return };
        let far = g.width > 0.12 * s.extent();
        let mut t = s.sk.clone();
        let r = match g.other {
            Some(q) if far => t.line(g.end, q).map(|_| None),
            Some(q) => match t.add(ConKind::Together(g.end, q)) { Ok(a) => Ok(Some(a.id())), Err(_) => { t = s.sk.clone(); t.line(g.end, q).map(|_| None) } },
            None => match g.ents.iter().copied().find(|e| s.sk.entity(*e).is_some_and(|e| e.points().all(|p| p != g.end))) { Some(e) => t.add(ConKind::On(g.end, e)).map(|a| Some(a.id())), None => Err(app_doc::app_sketch::Refusal { why: say!("Pull the end where it belongs").into(), ..Default::default() }) },
        };
        match r {
            Err(e) => self.tell(&e.why, None),
            Ok(id) => {
                if let Some(s) = self.session_mut() { s.hot = None; }
                self.commit(t, true);
                self.show_fresh(id.into_iter().collect());
                self.tell(if id.is_none() { say!("Closed with a line") } else { say!("Joined") }, Self::undo_act());
            }
        }
    }
    /// What the drawing stands on, for the head of the panels.
    pub fn sketch_host(&self) -> Said {
        let Some(w) = self.work() else { return Said::default() };
        let Some(Does::Sketch(k)) = w.sketch.as_ref().and_then(|s| w.part.step(s.step)).map(|s| &s.does) else { return Said::default() };
        match &k.on {
            On::Top => say!("On the top plane"), On::Front => say!("On the front plane"), On::Right => say!("On the right plane"),
            On::Plane(id) => w.part.step(*id).map_or(say!("On a plane that is gone"), |s| say!("On {}", s.name)),
            On::Face(f) if f.is_beside() => w.beside_name(f.step).map_or(say!("On a face that is gone"), |n| say!("On a face of {n}")),
            On::Face(f) => { let of = w.part.step(f.step).map(|s| s.name.clone()); let up = w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].out); match (up, of) { (Some(n), Some(s)) if n.z > 0.999 => say!("On the top of {s}"), (Some(n), Some(s)) if n.z < -0.999 => say!("On the underside of {s}"), (_, Some(s)) => say!("On a face of {s}"), _ => say!("On a face that is gone") } }
        }
    }
}

