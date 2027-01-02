//! Tools. One that makes something adds its step at once and changes it live inside one gesture of undo, so the same
//! card serves a new step and an old one. A click goes to the field that waits for it, or to the first other field
//! that can use it.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::table;
use crate::num::{Info, N};
use crate::theme::T;
use crate::work::{Picked, Sel, Under, Work, vec};
use crate::words::line_key;
use crate::worker::Shown;
use app_doc::app_sketch::{EntityId, Point2};
use app_doc::names::{Body as Name, Side};
use app_doc::metal::{Flange, Fold, Form, Hem, Plate, Rule, Stamp};
use app_doc::steps::*;
use app_doc::{At, Edge, Face};
use app_engine::shape::{mark, usual_marks};

use crate::cutting::Cutting;
use app_stage::{EdgeLine, Ray};
use app_ui::el::{Drag, Mods};
use app_ui::geom::{Color, Pt};
use kern_math::{Frame, Vec2, Vec3};
use kern_script::kernel::EdgeKind;
use std::sync::Arc;

/// Where a tool puts what is clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Slot { Shapes, Drawing, Line, Way, Through, Edges, Open, Faces, Rounds, Fixed, What, Dir, Dir2, About, To, With, Bodies, By, From, On, Until, Spots, Write, Second, Stops, /** Lines a sheet is bent along. */ Folds, /** Points that a plane, an axis or another point goes by. */ Points, /** A round face that a plane touches. */ Touch }

/// Letters as triangles in space.
pub type Ink = Arc<Vec<[Vec3; 3]>>;

/// A shape that is being drawn straight on a face.
#[derive(Clone, Debug)]
pub struct Drawn { pub on: On, pub frame: Frame, pub a: Vec2, pub b: Vec2 }

#[derive(Clone, Debug)]
pub struct Tool {
    pub id: &'static str,
    /// Which one it is since the start: the card of a new one begins at its top.
    pub turn: u32,
    /// The step it writes into. None for tools that only look, and before the first click of some.
    pub step: Option<u32>,
    /// The step was there before.
    pub edit: bool,
    pub slot: Option<Slot>,
    /// Where the click in hand hit, or where the point that is pulled was, for what depends on the place.
    pub hit: Option<Vec3>,
    /// What is measured between.
    pub ends: Vec<Picked>,
    /// The pencil that comes into the hand once there is something to draw on.
    pub then: Option<&'static str>,
    /// What a drag on a face draws, and what it has drawn so far.
    pub shape: Outline,
    pub drawn: Option<Drawn>,
    /// The hole or the text in hand, and where the next one would come.
    pub spot: Option<usize>,
    pub ghost: Option<(On, Vec2)>,
    /// Where a click takes a curve next, in space.
    pub next: Option<Vec3>,
    /// The point that was chosen before the press.
    pub was: Option<usize>,
    /// Lines that show what the pointer lines up with.
    pub guides: Vec<Vec<Vec3>>,
    /// Where a text was taken, seen from its place.
    pub hand: Vec2,
    /// All of its sizes show, not only those that matter most.
    pub more: bool,
    /// Where the view was before the tool turned it, and where to.
    pub from: Option<(app_stage::Cam, app_stage::Cam)>,
    /// Letters that are not in the part yet, as ink on their face: those of the text in hand at a state of the document, and those at the pointer.
    pub ink: Option<(u64, Ink)>,
    pub ghost_ink: Option<Ink>,
    /// What the tool for base pictures holds.
    pub base: crate::base::Hand,
}
impl Tool {
    fn new(id: &'static str) -> Self { static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); Self { id, turn: TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed), step: None, edit: false, slot: None, hit: None, ends: vec![], then: None, shape: Outline::Rect, drawn: None, spot: None, ghost: None, next: None, was: None, guides: vec![], hand: Vec2::ZERO, more: false, from: None, ink: None, ghost_ink: None, base: Default::default() } }
    /// Drops what hangs at the pointer. True if there was something.
    pub fn let_go(&mut self) -> bool { let was = self.ghost.is_some() || self.next.is_some() || !self.guides.is_empty(); (self.ghost, self.ghost_ink, self.next) = (None, None, None); self.guides.clear(); was }
    /// Whether it can use edges, and those between smooth faces as well.
    pub fn takes_edges(&self) -> (bool, bool) { (matches!(self.id, "round" | "chamfer" | "flange" | "hem" | "measure" | "revolve" | "sweep" | "pattern" | "move" | "flex" | "plane" | "axis" | "point" | "pull" | "section" | "extend" | "patch" | "ruled" | "bridge" | "snapfit" | "blendsurface" | "boundary" | "matchedge" | "untrim") || self.id == "loft" && matches!(self.slot, Some(Slot::From | Slot::By)), matches!(self.id, "measure" | "patch" | "ruled" | "bridge" | "blendsurface" | "boundary" | "matchedge")) }
    /// The colour of what the pointer is over.
    pub fn dot(&self, t: T) -> Option<Color> { Some(ink_of(t, self.slot)) }
    /// What it works on, with the colours for it.
    pub fn paint(&self, w: &Work, t: T) -> Vec<(Sel, Color, f32, f32)> {
        let mut v: Vec<(Sel, Color, f32, f32)> = self.ends.iter().enumerate().map(|(i, p)| (p.what.clone(), if i == 0 { t.blue } else { t.orange }, 0.42, 1.0)).collect();
        let Some(s) = self.step.and_then(|id| w.part.step(id)) else { return v };
        let mut face = |f: &Face, c: Color| v.push((Sel::Face(*f), c, 0.34, 0.9));
        match &s.does {
            Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => for p in at { if let Pick::Face(f) = p { face(f, t.blue); } },
            Does::Draft(d) => { for f in &d.faces { face(f, t.blue); } if let On::Face(f) = &d.from { face(f, t.orange); } }
            Does::Erase(Erase { faces }) | Does::Sheet(Sheet { faces, .. }) | Does::Push(Push { faces, .. }) => for f in faces { face(f, t.blue); },
            Does::Swap(Swap { faces, by }) | Does::Score(Score { faces, by, .. }) => { for f in faces { face(f, t.blue); } if let Some(On::Face(f)) = by { face(f, t.orange); } }
            Does::Meet(d) => for (p, c) in [(&d.a, t.blue), (&d.b, t.orange)] { for f in &p.faces { face(f, c); } if let Some(On::Face(f)) = &p.by { face(f, c); } }
            Does::Thread(d) => for f in &d.on { face(f, t.blue); },
            Does::Project(d) => for f in &d.onto { face(f, t.blue); },
            Does::Plastic(d) => if let On::Face(f) = &d.on && !d.on_edges() { face(f, t.blue); },
            Does::Split(d) if d.of == 0 => if let (On::Face(f), None) = (&d.by, &d.with) { face(f, t.orange); },
            Does::Mirror(d) => if let On::Face(f) = &d.about { face(f, t.orange); },
            Does::Plane(d) => { if crate::helpers::slots(&s.does).contains(&Slot::From) && let On::Face(f) = &d.from { face(f, if d.how == Lies::Touch { t.orange } else { t.blue }); } if d.how == Lies::Midway && let Some(On::Face(f)) = &d.to { face(f, t.orange); } if d.how == Lies::Touch && let Some(f) = &d.touch { face(f, t.blue); } }
            Does::Axle(d) => { if d.how == Rod::Along && let Some(Axis::Face(f)) = &d.of { face(f, t.blue); } if matches!(d.how, Rod::Cross | Rod::Square) && let Some(On::Face(f)) = &d.a { face(f, t.blue); } if d.how == Rod::Cross && let Some(On::Face(f)) = &d.b { face(f, t.orange); } }
            Does::Point(d) => if d.how == Mark::Cross { if let Some(Axis::Face(f)) = &d.of { face(f, t.orange); } if let Some(On::Face(f)) = &d.on { face(f, t.blue); } },
            Does::Ruled(d) => if let Some(Axis::Face(f)) = &d.dir { face(f, t.orange); },
            _ => {}
        }
        // everything this step made shines a little, orange where it cut
        // a case is all there is, so it keeps its own colour
        // the parts of a divided face are what was picked, as one of them alone keeps its name
        let divided = matches!(s.does, Does::Score(_));
        if !matches!(s.does, Does::Case(_) | Does::Mould(_)) { v.push((Sel::Step(s.id), if s.cuts() { t.orange } else { t.blue }, if divided { 0.34 } else { 0.2 }, if divided { 0.9 } else { 0.6 })); }
        if let Does::Split(Split { with: Some(b), .. }) | Does::Score(Score { with: Some(b), .. }) = &s.does { v.push((Sel::Body(*b), t.orange, 0.3, 0.9)); }
        if let Does::Meet(d) = &s.does { for (p, c) in [(&d.a, t.blue), (&d.b, t.orange)] { if let Some(b) = p.with { v.push((Sel::Body(b), c, 0.3, 0.9)); } } }
        for b in match &s.does { Does::Move(Move { bodies, .. }) | Does::Flex(app_doc::steps::Flex { bodies, .. }) | Does::Extend(Extend { bodies, .. }) | Does::Patch(Patch { bodies, .. }) | Does::Ruled(Ruled { bodies, .. }) | Does::Untrim(Untrim { bodies, .. }) => &bodies[..], _ => &[] } { v.push((Sel::Body(*b), t.blue, 0.24, 0.7)); }
        v
    }
}

/// Blue for what a tool works on, orange for what it goes by.
pub fn ink_of(t: T, s: Option<Slot>) -> Color { match s { Some(Slot::Line | Slot::Way | Slot::Fixed | Slot::Dir | Slot::About | Slot::With | Slot::By | Slot::Until | Slot::Second) => t.orange, Some(Slot::Dir2) => t.teal, _ => t.blue } }


/// Settings of a tool that are the same again the next time.
#[derive(Clone, Debug)]
pub struct Last { /** What was asked of the last set of gears. */ pub gears: Option<app_doc::sets::GearSet>, /** How plastic parts are made, and each of their tools as it was left. */ pub way: app_doc::plastic::Way, pub plastic: Vec<app_doc::plastic::Plastic>, pub r: f64, /** Rounds are smooth ones. */ pub smooth: bool, pub bevel: f64, pub wall: f64, pub rib: f64, pub hole: Hole, /** Threads are cut for real. */ pub real: bool, /** Whether the last sketch was projected as lines, let in or raised, and how far. */ pub project: Project, /** How the last text was written, with the words that were typed before there is a place for them. */ pub letters: Letters, /** What the last sheet was made of, and how it was bent. */ pub rule: Rule, pub flange: Flange, pub hem: Hem, pub stamp: Stamp, /** What the sheet of standard parts began with last. */ pub norms: crate::norms::Last, /** How screws were wanted last. */ pub fasten: crate::fasten::Last, /** The profile of the last frame, and how it was cut. */ pub frame: app_doc::frames::Frame, /** The last cabinet, the last box, the last joint and the last band. */ pub cabinet: app_doc::wood::Cabinet, pub chest: app_doc::wood::Chest, pub bond: app_doc::wood::Bond, pub band: f64, /** How long the bars are that one buys, and what the saw takes away. */ pub stock: f64, pub saw: f64, /** How thick cables, hoses and pipes were chosen last. */ pub cable: Vec<(app_doc::cables::Sort, f64)> }
impl Default for Last { fn default() -> Self { Self { gears: None, way: app_doc::plastic::Way::Printed, plastic: vec![], cable: vec![], frame: Default::default(), cabinet: Default::default(), chest: Default::default(), bond: Default::default(), band: 1.0, stock: 6000.0, saw: 3.0, fasten: Default::default(), norms: crate::norms::Last::default(), r: 1.5, smooth: false, bevel: 1.0, wall: 2.0, rib: 2.0, hole: Hole::default(), real: false, project: Project::default(), rule: Rule::default(), flange: Flange::default(), hem: Hem::default(), stamp: Stamp::default(), letters: Letters::default() } } }

/// The fields of a step that take something from the stage.
pub fn slots(d: &Does) -> Vec<Slot> {
    use Slot::*;
    let mut v = match d {
        Does::Extrude(_) | Does::Rib(_) => vec![Shapes], Does::Revolve(_) => vec![Shapes, Line], Does::Sweep(e) => if e.wire.is_some() { vec![Way] } else { vec![Shapes, Way] }, Does::Curve(c) => if c.has_stops() { vec![Stops, On] } else { vec![On] }, Does::Loft(_) => vec![Through, From, By], Does::Span(_) => vec![From, By, Through], Does::Net(_) => vec![Through, With], Does::Match(_) => vec![Edges, By], Does::Untrim(_) => vec![Edges], Does::Patch(_) => vec![Edges, Through], Does::Project(_) => vec![Drawing, Faces],
        Does::Simple(_) | Does::Solid(_) | Does::Norm(_) | Does::Gear(_) | Does::Shaft(_) | Does::Spring(_) => vec![On], Does::Clay(_) => vec![], Does::Hole(h) => if h.of != 0 { vec![Drawing] } else { vec![Spots, Drawing] }, Does::Letters(_) => vec![Write],
        Does::Round(_) | Does::Chamfer(_) | Does::Extend(_) => vec![Edges], Does::Ruled(e) => if e.dir.is_some() { vec![Edges, Dir] } else { vec![Edges] }, Does::Shell(_) => vec![Open], Does::Draft(_) => vec![Faces, Fixed], Does::Erase(_) | Does::Push(_) => vec![Faces], Does::Swap(_) | Does::Score(_) => vec![Faces, By], Does::Meet(_) | Does::Bridge(_) => vec![From, By], Does::Sheet(_) => vec![Faces, Shapes], Does::Thicken(_) | Does::Sew(_) | Does::Meshed(_) => vec![Bodies], Does::Thread(_) => vec![Rounds],
        Does::Pattern(p) => if matches!(p.how, Array::Ring(_)) { vec![What, Dir] } else { vec![What, Dir, Dir2] },
        Does::Mould(_) => vec![Bodies], Does::Mirror(_) => vec![What, About], Does::Combine(_) => vec![To, With], Does::Split(_) => vec![Bodies, By], Does::Move(_) | Does::Flex(_) => vec![Bodies, Dir], Does::Plane(_) | Does::Axle(_) | Does::Point(_) => crate::helpers::slots(d), Does::Image(_) => vec![On],
        Does::Plate(q) => match q.form { Form::Rect => vec![On], Form::Drawn => vec![Shapes], Form::Path => vec![Drawing] }, Does::Flange(_) | Does::Hem(_) => vec![Edges], Does::Fold(_) => vec![Folds],
        Does::Convert(_) => vec![Fixed, Edges], Does::Stamp(q) => if q.of != 0 { vec![Drawing] } else { vec![Spots, Drawing] }, Does::Morph(_) => vec![From, By],
        Does::Plastic(q) => if q.on_edges() { vec![Edges] } else if q.at_spots() { vec![Spots] } else { vec![On] },
        Does::Frame(_) => vec![Drawing], Does::Cap(_) | Does::Gusset(_) | Does::Banding(_) => vec![Faces], Does::Cabinet(_) | Does::Chest(_) => vec![On], Does::Joinery(_) => vec![Bodies],
        Does::Sketch(_) | Does::File(_) | Does::Case(_) | Does::Circuit(_) | Does::Beside(_) => vec![],
    };
    if let Does::Extrude(Extrude { to: app_doc::steps::To::Face(_), .. }) | Does::Simple(Simple { to: app_doc::steps::To::Face(_), .. }) = d { v.push(Until); }
    v
}

/// Nothing has been picked yet that it could work on.
pub fn blank(d: &Does) -> bool {
    match d {
        Does::Extrude(e) => e.of == 0, Does::Revolve(e) => e.of == 0, Does::Curve(c) => c.has_stops() && c.stops.len() < 2 || c.how == Bow::Net && c.rods.is_empty(), Does::Frame(f) => f.of.is_empty() && f.edges.is_empty(), Does::Cap(c) => c.ends.is_empty(), Does::Gusset(g) => g.at.is_empty(), Does::Joinery(j) => j.bodies.len() < 2, Does::Banding(b) => b.faces.is_empty(), Does::Sweep(e) => e.of == 0 && e.wire.is_none() || e.along == 0 && e.edges.is_empty(), Does::Loft(e) => e.through.len() + usize::from(!e.a.is_empty()) + usize::from(!e.b.is_empty()) < 2, Does::Span(e) => e.a.is_empty() || e.b.is_empty(), Does::Net(e) => e.a.len() < 2 && e.b.len() < 2, Does::Match(e) => e.edges.is_empty() || e.to.is_empty(), Does::Untrim(e) => e.edges.is_empty() && e.bodies.is_empty(), Does::Project(e) => e.of == 0, Does::Rib(e) => e.of == 0,
        Does::Hole(h) => h.of == 0 && h.spots.is_empty(), Does::Plane(_) | Does::Axle(_) | Does::Point(_) => crate::helpers::blank(d), Does::Letters(l) => l.words.trim().is_empty(), Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => at.is_empty(), Does::Draft(d) => d.faces.is_empty(), Does::Erase(d) => d.faces.is_empty(), Does::Push(d) => d.faces.is_empty(), Does::Swap(d) => d.faces.is_empty() || d.by.is_none(), Does::Meet(d) => d.a.is_empty() || d.b.is_empty(), Does::Bridge(d) => d.a.is_empty() || d.b.is_empty(), Does::Score(d) => d.faces.is_empty() || d.of == 0 && d.by.is_none() && d.with.is_none(), Does::Thread(d) => d.on.is_empty(),
        Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. }) => what.is_empty() && bodies.is_empty(),
        Does::Combine(c) => c.to.is_empty() || c.with.is_empty(), Does::Move(m) => m.bodies.is_empty(), Does::Flex(m) => m.bodies.is_empty(), Does::Sheet(q) => q.of == 0 && q.faces.is_empty(), Does::Thicken(q) => q.bodies.is_empty(), Does::Meshed(q) => q.bodies.is_empty(), Does::Sew(q) => q.bodies.len() < 2, Does::Extend(Extend { edges, bodies, .. }) | Does::Patch(Patch { edges, bodies, .. }) | Does::Ruled(Ruled { edges, bodies, .. }) => edges.is_empty() && bodies.is_empty(),
        Does::Plate(q) => q.form != Form::Rect && q.of == 0, Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. }) => edges.is_empty(), Does::Fold(q) => q.of == 0, Does::Convert(q) => q.face.is_none(), Does::Stamp(q) => q.of == 0 && q.spots.is_empty(), Does::Morph(q) => q.from == 0 || q.to == 0, Does::Plastic(q) => if q.on_edges() { q.seats.is_empty() } else if q.at_spots() { q.spots.is_empty() } else { !matches!(q.on, On::Face(_)) }, _ => false,
    }
}

impl Work {
    /// The step of the open tool, while it still waits for its first picks. That is no fault yet: the card says what comes next.
    pub fn unfilled(&self) -> Option<u32> { self.tool.as_ref()?.step.filter(|id| self.part.step(*id).is_some_and(|s| blank(&s.does))) }
    /// The surfaces among the bodies.
    pub fn skins(&self) -> Vec<Name> { self.shown.iter().filter(|s| s.solid.body.sheet && s.solid.body.mesh().is_none()).map(|s| s.solid.id).collect() }
    /// What the bar goes by. Bodies count by the steps, so that a large file has its tools while it is still being read.
    fn look_over(&self) -> table::Has {
        let now = || self.part.steps.iter().take(self.part.now).filter(|s| !s.off);
        let drawn = |d: &Does| matches!(d, Does::Sketch(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_));
        table::Has { drawn: now().any(|s| drawn(&s.does)), body: now().any(|s| !s.does.helps() && !matches!(s.does, Does::Circuit(_))), bodies: self.shown.len() > 1, frame: now().any(|s| matches!(s.does, Does::Frame(_)) || crate::bars::is_net(&s.does)), surface: self.shown.iter().any(|s| s.solid.body.sheet && s.solid.body.mesh().is_none()), metal: self.metal(), flat: self.metal() || self.shown.iter().any(|s| !s.solid.body.sheet && s.solid.body.mesh().is_none() && crate::nest::looks_flat(&s.seen.mesh)), mesh: self.shown.iter().any(|s| s.solid.body.mesh().is_some()), only: !self.shown.is_empty() && self.shown.iter().all(|s| s.solid.body.mesh().is_some()), wood: now().any(|s| crate::wood::is_wood(&s.does)) || !self.planks().is_empty(), hollow: self.shown.iter().any(|s| !s.solid.body.sheet && crate::plastic::looks_hollow(&s.seen)) }
    }
    /// Before a view is made. With a tool in the hand the bar stays as it was: nothing moves away under the pointer.
    pub fn bar_ready(&mut self) { if self.tool.is_none() { self.has = self.look_over(); } }
    /// Something solid stood there before the step in hand.
    pub fn solid_before(&self) -> bool { self.before.iter().any(|s| !s.solid.body.sheet) }
    /// How many steps do not work.
    /// A step does not fit and there is no shape of now: only the last one that worked, shown pale, or none at all.
    pub fn stuck(&self) -> bool { self.asm.is_none() && self.have == self.no && !self.quick && (self.pale || self.shown.is_empty() && self.failed() > 0) }
    pub fn failed(&self) -> usize { let wait = self.unfilled(); self.built.as_ref().map_or(0, |b| b.steps.iter().filter(|s| matches!(s.is, app_engine::Is::Fails(_) | app_engine::Is::Waits(_)) && Some(s.id) != wait && b.left_out(s.id).is_none()).count()) }
}

/// The tool that changes a step of this kind.
pub fn tool_of(d: &Does) -> &'static str {
    match d {
        Does::Sketch(_) => "sketch", Does::Extrude(_) => "extrude", Does::Revolve(_) => "revolve", Does::Sweep(_) => "sweep", Does::Loft(_) => "loft", Does::Project(_) => "project", Does::Rib(_) => "rib",
        Does::Simple(s) => if s.shape == Outline::Circle { "cylinder" } else { "block" }, Does::Solid(s) => match s.shape { Round3::Ball => "ball", Round3::Cone => "cone", Round3::Ring => "ring" },
        Does::Hole(_) => "hole", Does::Clay(_) => "form", Does::Letters(_) => "text3d", Does::Round(_) => "round", Does::Chamfer(_) => "chamfer", Does::Shell(_) => "shell", Does::Draft(_) => "draft", Does::Erase(_) => "erase", Does::Swap(_) => "swap", Does::Score(_) => "score", Does::Push(_) => "push", Does::Thread(_) => "thread", Does::Pattern(_) => "pattern", Does::Mirror(_) => "mirror",
        Does::Shaft(_) => "shaft", Does::Spring(_) => "spring",
        Does::Sheet(_) => "sheet", Does::Thicken(_) => "thicken", Does::Sew(_) => "sew", Does::Extend(_) => "extend", Does::Patch(_) => "patch", Does::Span(_) => "blendsurface", Does::Net(_) => "boundary", Does::Match(_) => "matchedge", Does::Untrim(_) => "untrim", Does::Ruled(_) => "ruled", Does::Combine(_) => "combine", Does::Split(_) => "split", Does::Move(_) => "move", Does::Flex(_) => "flex", Does::Plane(_) => "plane", Does::Axle(_) => "axis", Does::Point(_) => "point", Does::Curve(c) => if c.how == Bow::Net { "net" } else { "curve" }, Does::Meet(_) => "meet", Does::Bridge(_) => "bridge", Does::File(_) => "file", Does::Meshed(q) => match q.act { app_doc::steps::Netting::Make => "tomesh", app_doc::steps::Netting::Mend => "mend", app_doc::steps::Netting::Fewer => "fewer", app_doc::steps::Netting::Calm => "calm", app_doc::steps::Netting::Solid => "unmesh" }, Does::Image(_) => "image", Does::Case(_) => "case", Does::Circuit(_) => "circuit", Does::Norm(_) => "norm", Does::Gear(_) => "gear", Does::Mould(_) => "mould",
        Does::Plate(_) => "plate", Does::Flange(_) => "flange", Does::Hem(_) => "hem", Does::Fold(_) => "fold", Does::Convert(_) => "tosheet", Does::Stamp(_) => "stamp", Does::Morph(_) => "loftedbend", Does::Beside(_) => "sketch",
        Does::Frame(_) => "frame", Does::Cap(_) => "endcap", Does::Gusset(_) => "gusset",
        Does::Cabinet(_) => "cabinet", Does::Chest(_) => "chest", Does::Joinery(_) => "joinery", Does::Banding(_) => "edgeband",
Does::Plastic(q) => crate::plastic::tool_of(&q.what),
    }
}

/// Sends a pull to the other side of its sketch. Where it added it cuts then, and the other way round.
fn turn(p: &mut app_doc::Part, id: u32, down: bool, solid: bool) {
    let Some(s) = p.step_mut(id) else { return };
    let was = s.usual_name();
    if s.does.down() == down { return; }
    let (Does::Extrude(Extrude { flip, result, .. }) | Does::Simple(Simple { flip, result, .. })) = &mut s.does else { return };
    // a cut goes the other way than what is added, so changing one into the other is the turn
    match result { Blend::Join if solid => *result = Blend::Cut, Blend::Cut if solid => *result = Blend::Join, _ => *flip = !*flip }
    p.name_anew(id, was);
}

/// Only what adds or takes away a shape can be repeated on its own.
pub fn repeatable(d: &Does) -> bool { matches!(d, Does::Extrude(_) | Does::Revolve(_) | Does::Sweep(_) | Does::Loft(_) | Does::Simple(_) | Does::Solid(_) | Does::Hole(_) | Does::Letters(_) | Does::Rib(_)) || matches!(d, Does::Project(p) if p.how != Print::Lines) }

fn flip<X: PartialEq>(v: &mut Vec<X>, x: X) { if let Some(i) = v.iter().position(|y| *y == x) { v.remove(i); } else { v.push(x); } }
pub fn whole(v: f64) -> Num { Num::from(app_doc::sums::round4(v)) }

impl Work {
    /// A tool writes into the document, so its gesture is still open.
    pub fn holds(&self) -> bool { self.tool.as_ref().is_some_and(|t| t.step.is_some()) }
    /// The view looks straight at a sketch: dragging moves it.
    pub fn locked(&self) -> bool { self.sketch.is_some() && self.scene.cam.fov < app_stage::DEEP * 0.5 }

    pub fn is_flat(&self, f: &Face) -> bool { self.frame(&On::Face(*f)).is_some() }
    pub fn body_of(&self, s: &Sel) -> Option<Name> { let b = match s { Sel::Face(f) => self.find_face(f)?.0, Sel::Edge(e) => self.find_edge(e)?.0, Sel::Body(b) => return Some(*b), _ => return None }; Some(self.shown[b].solid.id) }
    /// How wide a bore or a shaft is, and whether it is a bore.
    pub fn round_of(&self, f: &Face) -> Option<(f64, bool)> { let (b, i) = self.find_face(f)?; let g = &self.shown[b].seen.faces[i]; if let kern_occt::show::Sits::Cylinder { r, .. } = g.sits { Some((2.0 * r, g.hollow)) } else { None } }
    pub fn on_of(&self, s: &Sel) -> Option<On> { match s { Sel::Plane(o) => Some(o.clone()), Sel::Face(f) if self.is_flat(f) => Some(On::Face(*f)), Sel::Step(id) if matches!(self.part.step(*id)?.does, Does::Plane(_)) => Some(On::Plane(*id)), Sel::Step(id) => self.image(*id).map(|q| q.on.clone()), _ => None } }
    pub fn axis_of(&self, s: &Sel) -> Option<Axis> {
        match s {
            Sel::Step(id) if matches!(self.part.step(*id)?.does, Does::Axle(_)) => Some(Axis::Step(*id)),
            Sel::Face(f) => Some(Axis::Face(*f)), Sel::Line(k, l) => Some(Axis::Line((*k, *l))),
            Sel::Edge(e) => { let (b, i) = self.find_edge(e)?; let k = self.shown[b].solid.body.edges().ok()?.get(i)?.kind; matches!(k, EdgeKind::Line { .. } | EdgeKind::Circle { .. }).then_some(Axis::Edge(*e)) }
            _ => None,
        }
    }
    /// The thread that goes on a round face by itself, if any does.
    pub fn thread_of(&self, f: &Face) -> Option<&'static str> { let (b, i) = self.find_face(f)?; app_engine::thread::usual(&self.part, &self.shown[b].solid, i) }
    /// The step that something shows, if it can be repeated on its own.
    fn repeats(&self, s: &Sel) -> Option<u32> { let id = self.made_by(s)?; repeatable(&self.part.step(id)?.does).then_some(id) }

    /// Nothing was made of this yet. A sketch that was only projected into another is still free, and so is what a bridge begins at.
    pub fn unused(&self, id: u32) -> bool { self.part.users(id).iter().all(|u| self.part.step(*u).is_some_and(|s| s.sketch().is_some() || matches!(&s.does, Does::Bridge(b) if !b.whole))) }

    /// Sketches that no step has used yet, the newest first. `closed` wants shapes in them, otherwise open lines.
    pub fn free_sketches(&self, closed: bool) -> Vec<u32> {
        let Some(b) = &self.built else { return vec![] };
        self.part.steps.iter().take(self.part.now).rev().filter(|s| s.sketch().is_some() && self.unused(s.id)).filter(|s| b.flats.get(&s.id).is_some_and(|f| f.plan.regions.list.is_empty() != closed && !f.plan.lines.is_empty())).map(|s| s.id).collect()
    }
    /// The lines of a sketch that a wall follows.
    pub fn lines_of(&self, of: u32, shapes: &[Region], lines: &[u32]) -> Vec<(u32, app_doc::app_sketch::Piece)> {
        let Some(f) = self.built.as_ref().and_then(|b| b.flats.get(&of)) else { return vec![] };
        let own = f.plan.lines.iter().any(|l| !app_engine::lettering::is_letter(l.0));
        f.plan.lines.iter().filter(|l| lines.is_empty() && shapes.is_empty() && !(own && app_engine::lettering::is_letter(l.0)) || lines.contains(&l.0) || shapes.iter().any(|r| r.lines.contains(&l.0) || app_engine::lettering::text_of(l.0).is_some_and(|t| r.lines == [app_engine::lettering::whole(t)]))).cloned().collect()
    }
    /// The sketches that show on the stage: those that nothing was made of yet, and those that matter right now.
    pub fn sketches(&self) -> Vec<u32> {
        let Some(b) = &self.built else { return vec![] };
        let mut v: Vec<u32> = b.flats.keys().copied().filter(|id| self.unused(*id)).collect();
        let mut add = |id: u32| if b.flats.contains_key(&id) && !v.contains(&id) { v.push(id); };
        for p in &self.sel { if let Sel::Step(id) = p.what { add(id); } }
        if let Some(id) = self.hot_step { add(id); }
        if let Some(s) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)) { for r in s.refs() { if let Ref::Step(id) = r { add(*id); } } }
        v
    }
    /// Curves in space that show on the stage, like the sketches.
    pub fn bows(&self) -> Vec<(u32, &kern_script::kernel::Path)> {
        let picked = |id: u32| self.hot_step == Some(id) || self.sel.iter().any(|p| matches!(p.what, Sel::Step(i) if i == id));
        self.built.iter().flat_map(|b| &b.steps).filter_map(|d| Some((d.id, d.did.way.as_ref()?))).filter(|d| self.unused(d.0) || picked(d.0)).collect()
    }

    /// Where the pointer meets a flat place, in its own coordinates.
    pub fn on_flat(&self, p: Pt, f: &Frame) -> Option<(Vec2, f64)> {
        let (x, y) = self.local(p);
        let r: Ray = self.eye().ray(x, y);
        let k = r.d.dot(f.z());
        if k.abs() < 1e-4 { return None; }
        let t = (f.origin() - r.o).dot(f.z()) / k;
        let q = f.to_local(r.o + r.d * t);
        (t > 0.0).then_some((Vec2::new(q.x, q.y), t))
    }
    fn shape_under(&self, p: Pt, of: &[u32]) -> Option<Under> {
        let b = self.built.as_ref()?;
        of.iter().filter_map(|id| {
            let f = b.flats.get(id)?;
            let (q, t) = self.on_flat(p, &f.frame)?;
            let i = f.plan.regions.at(Point2::new(q.x, q.y))?;
            Some((t, Under { what: Sel::Shape(*id, mark(&f.plan.regions, i)), at: f.frame.to_world(Vec3::new(q.x, q.y, 0.0)), body: 0, face: None, edge: None }))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// A line of a sketch near the pointer. The axes and the helper lines count as well, unless only real ones are asked for.
    pub fn line_under(&self, p: Pt, of: &[u32], real: bool) -> Option<Under> {
        let b = self.built.as_ref()?;
        let mut best: Option<(f32, Under)> = None;
        for id in of {
            let Some(f) = b.flats.get(id) else { continue };
            for (n, l) in if real { &f.plan.lines } else { &f.plan.every } {
                let long = *n == EntityId::X.number() || *n == EntityId::Y.number();
                let pts: Vec<Point2> = if long { let r = self.reach(); let (a, d) = l.at(0.0); vec![a - d * r, a + d * r] } else { l.trace(0.0, 1.0) };
                let pts: Vec<Vec3> = pts.iter().map(|q| f.frame.to_world(Vec3::new(q.x, q.y, 0.0))).collect();
                let Some((off, at)) = self.near_line(p, &pts) else { continue };
                if off < 8.0 && best.as_ref().is_none_or(|b| off < b.0) { best = Some((off, Under { what: Sel::Line(*id, *n), at, body: 0, face: None, edge: None })); }
            }
        }
        best.map(|b| b.1)
    }
    /// The lines that a step has projected onto the part.
    pub fn trails(&self, id: u32) -> Option<&[app_engine::Trail]> { self.built.as_ref()?.trails.get(&id).map(|l| &l[..]) }
    /// A step whose projected lines are near the pointer.
    pub fn trail_under(&self, p: Pt, not: Option<u32>) -> Option<Under> {
        let all = self.built.as_ref()?.trails.iter().filter(|t| Some(*t.0) != not).flat_map(|(id, l)| l.iter().map(move |l| (*id, &l.1)));
        all.filter_map(|(id, l)| Some((id, self.near_line(p, l)?))).filter(|h| h.1.0 < 8.0).min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(id, (_, at))| Under { what: Sel::Step(id), at, body: 0, face: None, edge: None })
    }
    /// Half the size of what is on the stage, for axes and planes.
    pub fn reach(&self) -> f64 { let s = self.whole().size(); (s.x.max(s.y).max(s.z) * 0.6).max(50.0) }
    /// How far the pointer is from a row of points, in pixels.
    pub fn near_line(&self, p: Pt, pts: &[Vec3]) -> Option<(f32, Vec3)> {
        pts.windows(2).map(|w| {
            let (a, b) = (self.seen_at(w[0]), self.seen_at(w[1]));
            let d = b - a;
            let t = ((p - a).dot(d) / d.dot(d).max(1e-6)).clamp(0.0, 1.0);
            ((p - a.lerp(b, t)).len(), w[0].lerp(w[1], t as f64))
        }).min_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// The planes of the list that show, with their size.
    /// Half the side of the sheet a plane is shown as. It never floods what is small.
    pub fn plane_half(&self) -> f64 { let s = self.whole().size(); let s = s.x.max(s.y).max(s.z); (s * 0.34).max(50f64.min(s * 0.7)) }
    pub fn plane_under(&self, p: Pt) -> Option<On> {
        let h = self.plane_half();
        let all: Vec<On> = if self.wants_plane() { [On::Top, On::Front, On::Right].into_iter().chain(self.built.iter().flat_map(|b| b.planes.keys().map(|k| On::Plane(*k)))).collect() } else { self.planes.clone() };
        all.into_iter().filter_map(|o| { let f = self.frame(&o)?; let (q, t) = self.on_flat(p, &f)?; let c = self.plane_middle(&o, &f); ((q.x - c.x).abs() <= h && (q.y - c.y).abs() <= h).then_some((t, o)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// Planes that a step made stand around the part, the three others around the middle of the space.
    pub fn plane_middle(&self, o: &On, f: &Frame) -> Vec2 { if matches!(o, On::Plane(_)) { let c = f.to_local(self.whole().center()); if c.x.is_finite() { return Vec2::new(c.x, c.y); } } Vec2::ZERO }
    /// The open tool wants a flat place, so the planes show by themselves. A face mostly gives way to another face, so they stay out of the way then; the list on the left has them.
    pub fn wants_plane(&self) -> bool { self.tool.as_ref().is_some_and(|t| !t.step.and_then(|id| self.part.step(id)).is_some_and(|s| matches!(&s.does, Does::Split(q) if q.with.is_some() || q.of != 0) || matches!(&s.does, Does::Score(q) if q.with.is_some() || q.of != 0) || matches!(&s.does, Does::Meet(q) if !q.a.is_empty() && !q.b.is_empty())) && (t.id == "sketch" || !matches!(t.id, "swap" | "bridge" | "lip" | "feet" | "loft" | "tosheet" | "loftedbend" | "blendsurface" | "boundary" | "matchedge") && matches!(t.slot, Some(Slot::About | Slot::By | Slot::From | Slot::On | Slot::Fixed)) || t.id == "ruled" && t.slot == Some(Slot::Dir) || t.id == "extrude" && t.step.is_none() && self.shown.is_empty() || t.id == "text3d" && self.writes_free())) }

    /// What the pointer finds for the open tool.
    pub fn under_tool(&self, p: Pt, t: &Tool) -> Option<Under> {
        let does = t.step.and_then(|id| self.part.step(id)).map(|s| &s.does);
        let own = match does { Some(Does::Extrude(e)) => e.of, Some(Does::Revolve(e)) => e.of, Some(Does::Sweep(e)) => e.of, Some(Does::Project(e)) => e.of, Some(Does::Rib(e)) => e.of, Some(Does::Sheet(e)) => e.of, Some(Does::Plate(e)) => e.of, Some(Does::Fold(e)) => e.of, Some(Does::Score(e)) => e.of, _ => 0 };
        let thin = does.is_some_and(is_thin);
        // points and axes with steps of their own stand before everything else, where one of them will do
        if t.slot == Some(Slot::Points) { return self.point_under(p); }
        // the lines of the solid that is a sheet now lie beside what is left of it
        if let Some(Does::Convert(q)) = does && t.slot == Some(Slot::Edges) && let Some(i) = self.crease_near(q, p) {
            let c = self.creases(q).swap_remove(i);
            return Some(Under { what: match c.pick { Pick::Edge(e) => Sel::Edge(e), Pick::Face(f) => Sel::Face(f) }, at: (c.line[0] + c.line[1]) * 0.5, body: 0, face: None, edge: None });
        }
        if matches!(t.slot, Some(Slot::Line | Slot::Dir | Slot::Dir2)) && let Some(u) = self.axle_under(p) { return Some(u); }
        if matches!(t.id, "hole" | "stamp") { return self.dot_under(p, does.and_then(crate::forming::places).as_ref()).or_else(|| { let of = self.dotted(); self.line_under(p, &of, true).or_else(|| self.shape_under(p, &of)).map(|mut u| { if let Sel::Shape(id, _) | Sel::Line(id, _) = u.what { u.what = Sel::Step(id); } u }) }); }
        let mut near: Vec<u32> = self.free_sketches(true);
        // a wall and an axis need nothing closed
        if own != 0 && !near.contains(&own) { near.push(own); }
        match t.slot {
            Some(Slot::Shapes) | None if matches!(t.id, "extrude" | "revolve" | "sweep" | "rib") => {
                // a wall follows lines, and a sketch with nothing closed in it can only become one
                let mut of: Vec<u32> = if t.id == "sweep" && !thin { vec![] } else { self.free_sketches(false) };
                if thin { of.extend(&near); }
                if thin && let Some(u) = self.line_under(p, &of, true) { return Some(u); }
                if let Some(u) = self.shape_under(p, &near).or_else(|| self.line_under(p, &of, true)) { return Some(u); }
            }
            Some(Slot::Shapes) if matches!(t.id, "sheet" | "plate") => if let Some(u) = self.shape_under(p, &near) { return Some(u); },
            Some(Slot::Drawing) => { let mut open = self.free_sketches(false); if own != 0 { open.push(own); } if let Some(u) = self.shape_under(p, &near).or_else(|| self.line_under(p, &open, false)) { return Some(u); } }
            Some(Slot::Folds) => { let mut open = self.free_sketches(false); open.extend(&near); if own != 0 && !open.contains(&own) { open.push(own); } return self.line_under(p, &open, false); }
            // a line lies on the face it is meant for, so it comes first
            Some(Slot::By) if t.id == "score" => { let mut open = self.free_sketches(false); open.extend(&near); if own != 0 && !open.contains(&own) { open.push(own); } if let Some(u) = self.line_under(p, &open, false) { return Some(u); } }
            Some(Slot::From | Slot::By) if t.id == "loftedbend" => { let mut open = self.free_sketches(false); if let Some(Does::Morph(m)) = does { for k in [m.from, m.to] { if k != 0 && !open.contains(&k) { open.push(k); } } } return self.line_under(p, &open, false); }
            Some(Slot::From | Slot::By) if t.id == "meet" => {
                let mut open = self.free_sketches(false);
                open.extend(&near);
                if let Some(Does::Meet(m)) = does { for k in [m.a.of, m.b.of] { if k != 0 && !open.contains(&k) { open.push(k); } } }
                if let Some(u) = self.line_under(p, &open, false) { return Some(u); }
            }
            Some(Slot::From | Slot::By) if t.id == "bridge" => {
                let mut open = self.free_sketches(false);
                open.extend(&near);
                if let Some(Does::Bridge(q)) = does { for k in [q.a.of, q.b.of] { if k != 0 && !open.contains(&k) { open.push(k); } } }
                let fits = |u: &Under| self.tip_of(&u.what).is_some();
                return self.line_under(p, &open, true).filter(fits).or_else(|| self.trail_under(p, t.step).filter(fits)).or_else(|| self.under(p, true, true).filter(fits));
            }
            _ if crate::smooth::takes_lines(t) => if let Some(u) = self.rail_under(p, t.step) { return Some(u); },
            Some(Slot::Stops) => return None,
            _ if matches!(t.id, "frame" | "endcap" | "gusset") => return self.under_frame(p, t),
            Some(Slot::Through) => {
                let of: Vec<u32> = self.free_sketches(true).into_iter().chain(if let Some(Does::Loft(l)) = does { l.through.clone() } else { vec![] }).collect();
                // a surface runs through lines as well
                let line = || self.line_under(p, &of.iter().copied().chain(self.free_sketches(false)).collect::<Vec<_>>(), true).filter(|_| thin);
                if let Some(mut u) = self.shape_under(p, &of).or_else(line) { if let Sel::Shape(id, _) | Sel::Line(id, _) = u.what { u.what = Sel::Step(id); } return Some(u); }
            }
            Some(Slot::Line) => { if matches!(t.id, "plane" | "axis" | "point") { near.extend(self.free_sketches(false)); } if let Some(u) = self.line_under(p, &near, false) { return Some(u); } }
            Some(Slot::Way) => { let mut open = self.free_sketches(false); if let Some(Does::Sweep(e)) = does && e.along != 0 { open.push(e.along); } if let Some(u) = self.line_under(p, &open, false).or_else(|| self.trail_under(p, t.step)) { return Some(u); } }
            _ => {}
        }
        let (edges, smooth) = t.takes_edges();
        // a flat place or an end may belong to a part beside this one
        let near = t.id == "sketch" || matches!(t.slot, Some(Slot::On | Slot::Until | Slot::From | Slot::About)) && !matches!(t.id, "meet" | "bridge" | "loft" | "blendsurface" | "boundary" | "matchedge" | "untrim" | "trim") || t.slot == Some(Slot::By) && matches!(t.id, "plane" | "axis");
        if let Some(u) = if near { self.under_any(p, edges, smooth) } else { self.under(p, edges, smooth) } { return Some(u); }
        self.plane_under(p).filter(|_| self.wants_plane()).map(|o| Under { what: Sel::Plane(o), at: Vec3::ZERO, body: 0, face: None, edge: None })
    }

    /// The curves to choose from where two things meet, for the open tool, and which of them is taken.
    pub fn meetings(&self) -> Option<(&[Vec<Vec3>], usize)> {
        let id = self.tool.as_ref()?.step?;
        let Does::Meet(m) = &self.part.step(id)?.does else { return None };
        let l = &self.built.as_ref()?.step(id)?.did.choice[..];
        (!l.is_empty()).then(|| (l, (m.which as usize).min(l.len() - 1)))
    }
    /// Another one of them at the pointer.
    pub fn meeting_near(&self, p: Pt) -> Option<usize> {
        let (l, now) = self.meetings()?;
        let (i, d) = l.iter().enumerate().filter_map(|(i, l)| Some((i, self.near_line(p, l)?.0))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        (d < 6.0 && i != now).then_some(i)
    }
    /// Puts something into one side of a curve where two things meet. The first line brings its whole sketch, the next ones choose among
    /// its lines, and more faces join those that are there.
    fn party(&self, e: &mut Party, other: &Party, s: &Sel) -> Option<()> {
        if let Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id) = s && self.part.step(*id)?.sketch().is_some() {
            if other.of == *id { return None; }
            if e.of != *id { *e = Party { of: *id, ..Default::default() }; } else if let Sel::Line(_, l) = s { flip(&mut e.lines, *l); } else { return None; }
        } else if let Some(b) = self.body_of(s).filter(|b| self.skins().contains(b)) {
            if other.with == Some(b) { return None; }
            *e = Party { with: Some(b), ..Default::default() };
        } else if let Sel::Face(f) = s {
            if other.faces.contains(f) { return None; }
            if e.faces.is_empty() { *e = Party::default(); }
            flip(&mut e.faces, *f);
        } else {
            let on = self.on_of(s)?;
            if other.by.as_ref() == Some(&on) { return None; }
            *e = Party { by: Some(on), ..Default::default() };
        }
        Some(())
    }
    /// Puts something into a field, or takes it out again. `None` if the field has no use for it.
    fn put(&self, own: u32, d: &Does, slot: Slot, s: &Sel) -> Option<Does> {
        let mut d = d.clone();
        let mine = |f: &Face| f.step == own;
        if matches!(d, Does::Frame(_) | Does::Cap(_) | Does::Gusset(_)) { self.put_frame(own, &mut d, s)?; return Some(d); }
        if crate::wood::is_wood(&d) { self.put_wood(&mut d, s)?; return Some(d); }
        // a click on what the step made takes out the edge it was made from
        if let (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) = (slot, &mut d) {
            let gone = match s { Sel::Face(f) if mine(f) => Some(*f), Sel::Edge(e) => [e.a, e.b].into_iter().find(mine), _ => None };
            if let Some(f) = gone { let Side::Edge(n) = f.side else { return None }; let i = at.iter().position(|p| matches!(p, Pick::Edge(e) if { let mut l = [&e.a, &e.b]; l.sort(); app_engine::mark(&l) == n }))?; at.remove(i); return Some(d); }
        }
        // the same for a side: a click on it lets its edge go
        if let (Slot::Edges, Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. })) = (slot, &mut d) {
            let own = match s { Sel::Face(f) if mine(f) => Some(vec(f.near)), Sel::Edge(e) if mine(&e.a) && mine(&e.b) => Some(vec(e.near)), _ => None };
            if let Some(p) = own { let i = (0..edges.len()).min_by(|a, b| vec(edges[*a].near).dist(p).total_cmp(&vec(edges[*b].near).dist(p)))?; edges.remove(i); return Some(d); }
            let new = match s { Sel::Edge(e) => vec![*e], Sel::Face(f) => self.sides(f), _ => vec![] };
            if new.is_empty() { return None; }
            let have = |e: &Edge, l: &[Edge]| l.iter().position(|q| q == e || vec(q.near).dist(vec(e.near)) < 1e-3);
            if new.iter().all(|e| have(e, edges).is_some()) { edges.retain(|q| have(q, &new).is_none()); } else { for e in new { if have(&e, edges).is_none() { edges.push(e); } } }
            return Some(d);
        }
        match &mut d { Does::Convert(q) => return self.put_convert(own, q, slot, s).map(|()| d), Does::Morph(q) => return crate::forming::put_morph(self, q, slot, s).map(|()| d), _ => {} }
        if match s { Sel::Face(f) => mine(f), Sel::Edge(e) => (mine(&e.a) || mine(&e.b)) && !matches!(d, Does::Patch(_) | Does::Ruled(_) | Does::Span(_) | Does::Net(_) | Does::Match(_) | Does::Loft(_)), Sel::Body(b) => b.step == own, Sel::Step(id) => *id == own, _ => false } { return None; }
        // the step may have moved a face, so its place only counts where several have the same name
        let lone = |f: &Face| self.before.iter().flat_map(|s| s.solid.faces.iter()).filter(|q| *q == f).count() == 1;
        let faces = |v: &mut Vec<Face>, f: &Face| if let Some(i) = v.iter().position(|q| q == f && (vec(q.near).dist(vec(f.near)) < 1e-3 || lone(f))) { v.remove(i); } else { v.push(*f); };
        if matches!(d, Does::Plane(_) | Does::Axle(_) | Does::Point(_)) { return self.put_helper(&mut d, slot, s).map(|()| d); }
        match (slot, &mut d) {
            (Slot::Drawing, d @ (Does::Hole(_) | Does::Stamp(_))) => { let mut h = crate::forming::places(d)?; self.put_dots(&mut h, s)?; crate::forming::place(d, h); }
            (Slot::Shapes, Does::Extrude(Extrude { of, shapes, lines, thin, result, .. }) | Does::Revolve(Revolve { of, shapes, lines, thin, result, .. })) if thin.is_some() || *result == Blend::Skin || matches!(s, Sel::Line(..)) => {
                let id = match s { Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => *id, _ => return None };
                let skin = *result == Blend::Skin;
                if *of != id || thin.is_none() && !skin { (*of, *shapes, *lines) = (id, vec![], vec![]); if !skin { thin.get_or_insert(2.0.into()); } return Some(d); }
                let hit = match s { Sel::Line(_, n) => vec![*n], Sel::Shape(_, r) => self.lines_of(id, std::slice::from_ref(r), &[]).iter().map(|l| l.0).collect(), _ => return None };
                // an empty list stands for all of them
                if lines.is_empty() { *lines = self.lines_of(id, shapes, &[]).iter().map(|l| l.0).collect(); }
                shapes.clear();
                if hit.iter().all(|n| lines.contains(n)) { lines.retain(|n| !hit.contains(n)); } else { for n in hit { if !lines.contains(&n) { lines.push(n); } } }
                if lines.is_empty() { return None; }
            }
            // all lines of a sketch go along together
            (Slot::Shapes, Does::Sweep(e)) if e.result == Blend::Skin => { let id = match s { Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => *id, _ => return None }; if id == e.of { return None; } (e.of, e.shapes) = (id, vec![]); self.lay(e); }
            (Slot::Shapes, Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. }) | Does::Sheet(Sheet { of, shapes, .. }) | Does::Plate(Plate { of, shapes, .. })) => {
                let (id, r) = match s { Sel::Shape(id, r) => (*id, Some(r)), Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => (*id, None), _ => return None };
                if *of != id { *of = id; *shapes = r.cloned().into_iter().collect(); return Some(d); }
                let r = r?;
                // an empty list stands for all of them
                if shapes.is_empty() { *shapes = usual_marks(&self.built.as_ref()?.flats.get(&id)?.plan.regions); }
                if let Some(i) = shapes.iter().position(|q| q.lines == r.lines) { if shapes.len() == 1 { return None; } shapes.remove(i); } else { shapes.push(r.clone()); }
            }
            // the first line takes its sketch, the next ones choose among its lines
            (Slot::Drawing, Does::Plate(Plate { of, lines, .. })) | (Slot::Folds, Does::Fold(Fold { of, lines, .. })) => match s {
                Sel::Line(id, l) if self.part.step(*id)?.sketch().is_some() => { if *of != *id { (*of, *lines) = (*id, if slot == Slot::Folds { vec![*l] } else { vec![] }); } else { flip(lines, *l); } }
                Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => { *of = *id; lines.clear(); }
                _ => return None,
            },
            (Slot::Shapes, Does::Rib(e)) => {
                let id = match s { Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => *id, _ => return None };
                if e.of != id { *e = self.rib_for(id, e.clone()); return Some(d); }
                let hit = match s { Sel::Line(_, n) => vec![*n], Sel::Shape(_, r) => self.lines_of(id, std::slice::from_ref(r), &[]).iter().map(|l| l.0).collect(), _ => return None };
                if e.lines.is_empty() { e.lines = self.lines_of(id, &[], &[]).iter().map(|l| l.0).collect(); }
                if hit.iter().all(|n| e.lines.contains(n)) { e.lines.retain(|n| !hit.contains(n)); } else { for n in hit { if !e.lines.contains(&n) { e.lines.push(n); } } }
                if e.lines.is_empty() { return None; }
            }
            (Slot::Drawing, Does::Project(e)) => {
                let (id, r) = match s { Sel::Shape(id, r) => (*id, Some(r)), Sel::Step(id) | Sel::Line(id, _) if self.part.step(*id)?.sketch().is_some() => (*id, None), _ => return None };
                // the first click takes all of it, the next ones choose among its shapes
                if e.of != id { (e.of, e.shapes) = (id, vec![]); return Some(d); }
                let r = r?;
                if e.shapes.is_empty() { e.shapes = usual_marks(&self.built.as_ref()?.flats.get(&id)?.plan.regions); }
                if let Some(i) = e.shapes.iter().position(|q| q.lines == r.lines) { if e.shapes.len() == 1 { return None; } e.shapes.remove(i); } else { e.shapes.push(r.clone()); }
            }
            (Slot::Line, Does::Revolve(e)) => e.axis = self.axis_of(s)?,
            (Slot::Way, Does::Sweep(e)) => match s {
                Sel::Line(id, _) | Sel::Step(id) if (self.part.step(*id)?.sketch().is_some() || self.trails(*id).is_some()) && *id != e.of => { e.along = *id; e.lines.clear(); e.edges.clear(); }
                Sel::Edge(q) => { e.along = 0; flip(&mut e.edges, *q); }
                _ => return None,
            },
            (Slot::Through, Does::Loft(e)) => { let id = match s { Sel::Step(id) | Sel::Shape(id, _) => *id, _ => return None }; self.part.step(id)?.sketch()?; flip(&mut e.through, id); }
            (Slot::Edges, Does::Round(Round { at, ends, .. }) | Does::Chamfer(Chamfer { at, ends, .. })) => match s {
                Sel::Edge(e) => { let i = at.iter().position(|p| matches!(p, Pick::Edge(q) if if *ends { q == e } else { self.same(&Sel::Edge(*q), s) })); if let Some(i) = i { at.remove(i); } else { at.push(Pick::Edge(*e)); } }
                Sel::Face(f) => { let i = at.iter().position(|p| matches!(p, Pick::Face(q) if q == f)); if let Some(i) = i { at.remove(i); } else { at.push(Pick::Face(*f)); } }
                _ => return None,
            },
            (Slot::From | Slot::By, Does::Loft(_)) if !matches!(s, Sel::Edge(_)) => return None,
            // a second click on the first line starts over there
            (Slot::From, Does::Span(Span { a: r, .. }) | Does::Loft(Loft { a: r, .. })) | (Slot::By, Does::Span(Span { b: r, .. }) | Does::Loft(Loft { b: r, .. }) | Does::Match(Match { to: r, .. })) => self.put_rail(r, s)?,
            (Slot::Through, Does::Span(q)) => {
                let new = self.rail_of(s, false)?;
                if let Some(i) = q.along.iter().position(|r| if new.of != 0 { r.of == new.of } else { new.edges.iter().any(|e| r.edges.contains(e)) }) { q.along.remove(i); } else { q.along.push(Rail { how: Joint::Touch, ..new }); }
            }
            (Slot::Through | Slot::With, Does::Net(q)) => { let new = self.rail_of(s, false)?; self.put_net(q, slot, new); }
            (Slot::Through, Does::Patch(q)) => { let of = self.rail_of(s, false).filter(|r| r.of != 0)?.of; flip(&mut q.through, of); }
            (Slot::Edges, Does::Match(q)) => {
                let (n, i) = self.edge_was(match s { Sel::Edge(e) => e, _ => return None })?;
                if !self.before[n].is_rim(i) { return None; }
                let mut r = Rail { edges: std::mem::take(&mut q.edges), ..Default::default() };
                self.put_rail(&mut r, s)?;
                q.edges = r.edges;
            }
            (Slot::Edges, Does::Untrim(q)) => match s {
                Sel::Edge(e) => {
                    let (n, i) = self.edge_was(e)?;
                    if !self.before[n].is_rim(i) { return None; }
                    let hit = opening(&self.before, n, i);
                    let b = self.before[n].solid.id;
                    q.bodies.retain(|x| *x != b);
                    if hit.iter().all(|e| q.edges.contains(e)) { q.edges.retain(|e| !hit.contains(e)); } else { for e in hit { if !q.edges.contains(&e) { q.edges.push(e); } } }
                }
                s => { let b = self.body_of(s)?; if !self.before.iter().any(|x| x.solid.id == b && x.solid.body.sheet) { return None; } flip(&mut q.bodies, b); let of: Vec<Edge> = q.edges.iter().filter(|e| self.was(e).is_some_and(|(i, _)| self.before[i].solid.id == b)).copied().collect(); q.edges.retain(|e| !of.contains(e)); }
            },
            // an edge alone, or with its surface all of them
            (Slot::Edges, Does::Extend(q)) => match s {
                Sel::Edge(e) => {
                    let hit = self.rim_was(e, q)?;
                    if let Some(b) = self.body_of(s) && q.bodies.contains(&b) { q.bodies.retain(|x| *x != b); }
                    if hit.iter().all(|e| q.edges.contains(e)) { q.edges.retain(|e| !hit.contains(e)); } else { for e in hit { if !q.edges.contains(&e) { q.edges.push(e); } } }
                }
                s => { let b = self.body_of(s)?; if !q.bodies.contains(&b) && !self.skins().contains(&b) { return None; } flip(&mut q.bodies, b); let of: Vec<Edge> = q.edges.iter().filter(|e| self.rim_of(e).is_some_and(|(i, _)| self.before[i].solid.id == b)).copied().collect(); q.edges.retain(|e| !of.contains(e)); }
            },
            // one edge brings its whole opening along, a surface all of its openings
            (Slot::Edges, Does::Patch(q)) => match s {
                Sel::Edge(e) => {
                    let (n, i) = self.edge_was(e)?;
                    let (b, hit) = (self.before[n].solid.id, opening(&self.before, n, i));
                    if q.bodies.contains(&b) { q.bodies.retain(|x| *x != b); }
                    if hit.iter().all(|e| q.edges.contains(e)) { q.edges.retain(|e| !hit.contains(e)); } else { for e in hit { if !q.edges.contains(&e) { q.edges.push(e); } } }
                }
                s => { let b = self.body_of(s)?; if !self.before.iter().any(|x| x.solid.id == b && x.solid.body.sheet) { return None; } flip(&mut q.bodies, b); let of: Vec<Edge> = q.edges.iter().filter(|e| self.was(e).is_some_and(|(i, _)| self.before[i].solid.id == b)).copied().collect(); q.edges.retain(|e| !of.contains(e)); }
            },
            // one edge brings those along that run on smoothly, a face of a solid all around it, a surface its open edges
            (Slot::Edges, Does::Ruled(q)) => {
                let on = |b: Name, q: &Ruled| -> Vec<Edge> { q.edges.iter().filter(|e| self.was(e).is_some_and(|(i, _)| self.before[i].solid.id == b)).copied().collect() };
                let b = self.body_of(s)?;
                let mut hit = match s {
                    Sel::Edge(e) => { let (n, i) = self.edge_was(e)?; running(&self.before[n], i) }
                    Sel::Face(f) if !self.before.iter().any(|x| x.solid.id == b && x.solid.body.sheet) => { let (x, k) = self.face_was(f)?; let l = x.solid.body.edges().ok()?.iter().enumerate().filter(|(_, e)| e.faces.contains(&k) && e.faces[0] != e.faces[1]).map(|e| e.0).collect::<Vec<_>>(); named(x, l) }
                    _ => { if !self.before.iter().any(|x| x.solid.id == b && x.solid.body.sheet) { return None; } flip(&mut q.bodies, b); let of = on(b, q); q.edges.retain(|e| !of.contains(e)); return Some(d); }
                };
                if hit.is_empty() { return None; }
                if let Some(e) = hit.first().and_then(|e| self.was(e)) { let b = self.before[e.0].solid.id; q.bodies.retain(|x| *x != b); }
                if hit.iter().all(|e| q.edges.contains(e)) { q.edges.retain(|e| !hit.contains(e)); } else { hit.retain(|e| !q.edges.contains(e)); q.edges.extend(hit); }
            }
            // a plane as well, for the way it looks
            (Slot::Dir, Does::Ruled(e)) => { e.dir = Some(match s { Sel::Plane(On::Top) => Axis::Z, Sel::Plane(On::Front) => Axis::Y, Sel::Plane(On::Right) => Axis::X, s => self.axis_of(s)? }); }
            (Slot::Open, Does::Shell(e)) => faces(&mut e.open, if let Sel::Face(f) = s { f } else { return None }),
            (Slot::Faces, Does::Project(e)) => faces(&mut e.onto, if let Sel::Face(f) = s { f } else { return None }),
            (Slot::Faces, Does::Draft(Draft { faces: l, .. }) | Does::Erase(Erase { faces: l }) | Does::Swap(Swap { faces: l, .. }) | Does::Score(Score { faces: l, .. }) | Does::Push(Push { faces: l, .. }) | Does::Sheet(Sheet { faces: l, .. })) => faces(l, if let Sel::Face(f) = s { f } else { return None }),
            // a curved face will do as well
            (Slot::By, Does::Swap(e)) => e.by = Some(match s { Sel::Face(f) if e.faces.contains(f) => return None, Sel::Face(f) => On::Face(*f), s => self.on_of(s)? }),
            // the first line brings its whole sketch, the next ones choose among its lines
            (Slot::By, Does::Score(e)) => {
                let drawn = match s { Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => Some(*id), _ => None };
                if let Some(id) = drawn {
                    if e.of != id { (e.of, e.lines) = (id, vec![]); } else if let Sel::Line(_, l) = s { flip(&mut e.lines, *l); } else { return None; }
                    (e.by, e.with) = (None, None);
                    return Some(d);
                }
                if let Some(b) = self.body_of(s).filter(|b| self.skins().contains(b) && !e.faces.iter().any(|f| self.body_of(&Sel::Face(*f)) == Some(*b))) { (e.with, e.by) = (Some(b), None); }
                else { e.by = Some(match s { Sel::Face(f) if e.faces.contains(f) => return None, Sel::Face(f) => On::Face(*f), s => self.on_of(s)? }); e.with = None; }
                (e.of, e.lines) = (0, vec![]);
            }
            (Slot::From, Does::Meet(e)) => self.party(&mut e.a, &e.b, s)?,
            (Slot::By, Does::Meet(e)) => self.party(&mut e.b, &e.a, s)?,
            (Slot::From, Does::Bridge(e)) => e.a = self.tip_at(s, self.tool.as_ref().and_then(|t| t.hit), &e.a, &e.b)?,
            (Slot::By, Does::Bridge(e)) => e.b = self.tip_at(s, self.tool.as_ref().and_then(|t| t.hit), &e.b, &e.a)?,
            (Slot::Fixed, Does::Draft(e)) => e.from = self.on_of(s)?,
            (Slot::Rounds, Does::Thread(e)) => {
                let Sel::Face(f) = s else { return None };
                let usual = self.thread_of(f);
                if usual.is_none() && !e.on.contains(f) { return None; }
                // the first one says which screw goes with it
                if e.on.is_empty() { e.size = usual?.into(); }
                faces(&mut e.on, f);
            }
            (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => match s {
                Sel::Body(b) => flip(bodies, *b),
                s => { let id = self.repeats(s)?; if self.part.index(id) >= self.part.index(own) { return None; } flip(what, id); }
            },
            (Slot::Dir, Does::Pattern(p)) => { let a = self.axis_of(s)?; match &mut p.how { Array::Ring(r) => r.axis = a, Array::Grid(g) => g.a = a } }
            (Slot::Dir2, Does::Pattern(Pattern { how: Array::Grid(g), .. })) => { g.b = self.axis_of(s)?; if g.m.0 == "1" { g.m = Num::from(2.0); } }
            (Slot::Dir, Does::Move(e)) => e.axis = self.axis_of(s)?,
            (Slot::Dir, Does::Flex(e)) => e.axis = match s { Sel::Plane(On::Top) => Axis::Z, Sel::Plane(On::Front) => Axis::Y, Sel::Plane(On::Right) => Axis::X, s => self.axis_of(s)? },

            (Slot::About, Does::Mirror(e)) => e.about = self.on_of(s)?,
            (Slot::To, Does::Combine(e)) => { let b = self.body_of(s)?; if e.with.contains(&b) { return None; } flip(&mut e.to, b); }
            (Slot::With, Does::Combine(e)) => { let b = self.body_of(s)?; if e.to.contains(&b) { return None; } flip(&mut e.with, b); }
            (Slot::Bodies, Does::Mould(e)) => { let b = self.body_of(s)?; if self.skins().contains(&b) || self.mould_of(b.step).is_some() { return None; } e.of = if e.of == Some(b) { None } else { Some(b) }; }
            (Slot::Bodies, Does::Split(e)) => { let b = self.body_of(s)?; if e.with == Some(b) { return None; } flip(&mut e.bodies, b); }
            (Slot::Bodies, Does::Meshed(q)) => { let b = self.body_of(s)?; let make = q.act == app_doc::steps::Netting::Make; if !q.bodies.contains(&b) && self.before.iter().any(|x| x.solid.id == b && x.solid.body.mesh().is_some() == make) { return None; } flip(&mut q.bodies, b); }
            (Slot::Bodies, Does::Move(Move { bodies, .. }) | Does::Flex(app_doc::steps::Flex { bodies, .. })) => flip(bodies, self.body_of(s)?),
            (Slot::Bodies, Does::Thicken(Thicken { bodies, .. }) | Does::Sew(Sew { bodies, .. })) => { let b = self.body_of(s)?; if !bodies.contains(&b) && !self.skins().contains(&b) { return None; } flip(bodies, b); }
            // a surface cuts as far as it goes, a flat face like a plane, and a curved one with its curve
            (Slot::By, Does::Split(e)) => {
                if let Some(k) = self.rail_of(s, false).map(|r| r.of).filter(|k| *k != 0) { (e.of, e.with) = (k, None); return Some(d); }
                e.of = 0;
                if let Some(b) = self.body_of(s).filter(|b| self.skins().contains(b)) { if self.before.len() < 2 { return None; } e.with = Some(b); e.bodies.retain(|x| *x != b); }
                else { e.by = match s { Sel::Face(f) => On::Face(*f), s => self.on_of(s)? }; e.with = None; }
            }

            (Slot::On, Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Image(Image { on, .. }) | Does::Norm(app_doc::norms::Norm { on, .. }) | Does::Gear(app_doc::gears::Gear { on, .. }) | Does::Shaft(app_doc::machine::Bar { on, .. }) | Does::Spring(app_doc::machine::Coil { on, .. }) | Does::Curve(Curve { on, .. }) | Does::Plate(Plate { on, .. })) => *on = self.on_of(s)?,
            (Slot::Write, Does::Letters(e)) => { let on = self.writes_on(s)?; let m = self.middle_on(&on, &self.sheet_of(&on)?); (e.on, e.x, e.y) = (on, whole(m.x.round()), whole(m.y.round())); }
            (Slot::Until, Does::Extrude(Extrude { to, .. }) | Does::Simple(Simple { to, .. })) => *to = To::Face(if let Sel::Face(f) = s { *f } else { return None }),
            _ => return None,
        }
        Some(d)
    }

    /// Whole millimetres, unless something is near to line up with. Gives the place and the lines that show it.
    pub fn snap(&self, on: &On, f: &Frame, p: Vec2, free: bool, not: Option<usize>) -> (Vec2, Vec<Vec<Vec3>>) {
        if free { return (Vec2::new((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0), vec![]); }
        let eye = self.eye();
        let near = eye.pixel(f.to_world(Vec3::new(p.x, p.y, 0.0))) * 9.0;
        let mut marks: Vec<Vec2> = vec![Vec2::ZERO];
        // of the part without the step in hand, so that nothing lines up with itself
        if let On::Face(g) = on && let Some((s, i)) = self.face_was(g) {
            let body = &s.solid.body;
            for e in body.edges().unwrap_or_default() {
                if let EdgeKind::Circle { center, axis, .. } = e.kind && axis.cross(f.z()).norm() < 1e-6 { let q = f.to_local(center); if q.z.abs() < 60.0 { marks.push(Vec2::new(q.x, q.y)); } }
            }
            if let Some(q) = body.faces().ok().and_then(|l| l.get(i).cloned()) { let c = f.to_local(q.bounds.center()); marks.push(Vec2::new(c.x, c.y)); }
        }
        if let Some(Does::Plastic(q)) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)).map(|s| &s.does) { for (i, s) in q.spots.iter().enumerate() { if Some(i) != not && let (Ok(x), Ok(y)) = (self.vals.num(&s.x), self.vals.num(&s.y)) { marks.push(Vec2::new(x, y)); } } }
        if let Some(h) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)).and_then(|s| crate::forming::places(&s.does)) && h.of == 0 { for (i, s) in h.spots.iter().enumerate() { if Some(i) != not && let (Ok(x), Ok(y)) = (self.vals.num(&s.x), self.vals.num(&s.y)) { marks.push(Vec2::new(x, y)); } } }
        let line = |a: Vec2, b: Vec2| vec![f.to_world(Vec3::new(a.x, a.y, 0.0)), f.to_world(Vec3::new(b.x, b.y, 0.0))];
        // straight onto the middle of something
        if let Some(m) = marks.iter().skip(1).filter(|m| m.dist(p) < near).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p))) { return (*m, vec![]); }
        let (mut q, mut g) = (Vec2::new(p.x.round(), p.y.round()), vec![]);
        let by = |k: fn(&Vec2) -> f64| marks.iter().filter(|m| (k(m) - k(&p)).abs() < near).min_by(|a, b| (k(a) - k(&p)).abs().total_cmp(&(k(b) - k(&p)).abs())).copied();
        let (x, y) = (by(|v| v.x), by(|v| v.y));
        if let Some(m) = x { q.x = m.x; }
        if let Some(m) = y { q.y = m.y; }
        if let Some(m) = x { g.push(line(m, q)); }
        if let Some(m) = y { g.push(line(m, q)); }
        (q, g)
    }

    /// Where a spot of a hole step is in space.
    pub fn spot_at(&self, h: &Hole, i: usize) -> Option<Vec3> { let f = self.frame(&h.on)?; let s = h.spots.get(i)?; Some(f.to_world(Vec3::new(self.vals.num(&s.x).ok()?, self.vals.num(&s.y).ok()?, 0.0))) }
}

impl App {
    pub fn tool(&self) -> Option<&Tool> { self.work()?.tool.as_ref() }
    /// The step the open tool writes into.
    pub fn tool_step(&self) -> Option<&Step> { let w = self.work()?; w.part.step(w.tool.as_ref()?.step?).map(|s| &**s) }

    // ---- beginning ----
    pub fn start(&mut self, id: &'static str) {
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        self.dirty = true;
        self.keep_typed();
        if id == "case" { self.board_dialog(); return; }
        if id == "norm" { self.open_norms(); return; }
        if let Some(w) = crate::asm::machines::What::tool(id) { self.open_mach(w); return; }
        if id == "gear" { self.start_gears(); return; }
        if matches!(id, "zebra" | "reflect" | "bends" | "joins") {
            if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
            if self.work().is_none_or(|w| w.shown.is_empty() && w.asm.is_none()) { self.tell(say!("There is nothing to look at yet"), None); return; }
            if self.asm().is_some() && matches!(id, "bends" | "joins") { self.tell(say!("This looks at one part. Pick one, then Edit in place opens it here between the others."), None); return; }
            self.note_used(id);
            self.look_over_by(id);
            return;
        }
        if id == "nest" { self.open_nest(); return; }
        if id == "differ" { self.note_used(id); self.open_differ(); return; }
        if id == "remark" { if !self.close_remarks() { self.open_remarks(); } return; }
        if self.asm().is_some() && id != "section" { self.tell(say!("This tool changes a part. Pick one, then Edit in place opens it here between the others."), None); return; }
        if self.here.is_none() { self.new_part(); }
        self.close_picture();
        self.close_paper();
        if id != "flat" { self.close_flat(); }
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        if id == "flatten" { self.note_used(id); self.open_cloth(); return; }
        if id == "make" { self.note_used(id); self.open_make(); return; }
        if id != "section" { self.close_trial(); self.close_make(); }
        self.leave_open();
        if let Some(t) = self.tool() { let same = t.id == id && !t.edit; self.leave_tool(!same); if same { return; } }
        self.note_used(id);
        // in a sheet thinner than a screw head only the pocket for the head would be left
        if id == "hole" && self.last.hole.head == Head::Sunk && self.work().and_then(|w| w.built.as_ref()).is_some_and(|b| b.metals.values().any(|m| app_doc::tables::screw(&self.last.hole.screw).is_none_or(|s| s.sunk.1 >= m.t))) { self.last.hole.head = Head::None; }
        let Some(w) = self.work() else { return };
        // on a part beside this one something can be drawn or put, and nothing else
        let near = |s: &Sel| matches!(s, Sel::Face(f) if f.is_beside());
        let mut sel: Vec<Picked> = w.sel.clone();
        if matches!(id, "sketch" | "block" | "cylinder" | "cone" | "ball" | "ring" | "plane" | "plate" | "curve") { if let Some(why) = sel.iter().find_map(|p| w.refused(&p.what)) { self.tell(&why, None); return; } } else { sel.retain(|p| !near(&p.what)); }
        let solid = !w.shown.is_empty() || w.asm.as_ref().is_some_and(|a| !a.pieces.is_empty());
        let is = |k: &[&str]| k.contains(&id);
        if id == "loftedbend" && self.work().is_some_and(|w| w.free_sketches(false).len() < 2 && w.sel.len() < 2) { self.tell(say!("Draw two sketches first, one above the other, each with an open line"), Some((say!("Sketch"), act(|a| a.start("sketch"))))); return; }
        if !solid && is(&["project", "rib", "hole", "thread", "round", "chamfer", "shell", "draft", "erase", "swap", "score", "push", "thicken", "sew", "extend", "patch", "ruled", "matchedge", "trim", "untrim", "pattern", "mirror", "combine", "split", "move", "flex", "mould", "pull", "measure", "section", "flange", "hem", "fold", "flat", "tosheet", "stamp", "boss", "snapfit", "lip", "livinghinge", "vent", "feet", "tomesh", "mend", "fewer", "calm", "unmesh"]) {
            if table::of_metal(id) { self.tell(say!("Begin with a sheet"), Some((say!("Make one"), act(|a| a.start("plate"))))); return; }
            let free = w.free_sketches(true).first().and_then(|i| w.part.step(*i)).map(|s| (s.id, s.name.clone()));
            match free { Some((k, n)) => self.tell(&say!("Pull up {n} first, there is nothing solid yet"), Some((say!("Pull it up"), act(move |a| { a.pick(Sel::Step(k), false); a.start("extrude"); })))), None => self.tell(say!("Begin with a sketch, a block or a cylinder"), None) }
            return;
        }
        let last = self.last.clone();
        let Some(w) = self.work() else { return };
        let one = sel.first().filter(|_| sel.len() == 1);
        let on = one.and_then(|p| w.on_of(&p.what));
        if is(&["thicken", "sew", "extend", "matchedge", "trim", "untrim"]) && w.skins().is_empty() { self.tell(say!("There is no surface yet. Extrude, Revolve, Sweep and Loft make one, and Surface copies faces"), Some((say!("Surface"), act(|a| a.start("sheet"))))); return; }
        let at = |o: &On| -> (Num, Num) { let q = one.and_then(|p| p.at).and_then(|p| w.frame(o).map(|f| f.to_local(p))).map_or(Vec2::ZERO, |q| Vec2::new(q.x.round(), q.y.round())); (whole(q.x), whole(q.y)) };
        let bodies: Vec<Name> = { let mut v = vec![]; for p in &sel { if let Sel::Body(b) = &p.what { v.push(*b); } } v };
        let what: Vec<u32> = { let mut v: Vec<u32> = sel.iter().filter_map(|p| w.repeats(&p.what)).collect(); v.dedup(); v };
        let picks: Vec<Pick> = sel.iter().filter_map(|p| match &p.what { Sel::Edge(e) => Some(Pick::Edge(*e)), Sel::Face(f) => Some(Pick::Face(*f)), _ => None }).collect();
        let faces: Vec<Face> = sel.iter().filter_map(|p| if let Sel::Face(f) = &p.what { Some(*f) } else { None }).collect();
        // the sketch that is picked, or the newest one that nothing was made of yet
        let picked = sel.iter().find_map(|p| match &p.what { Sel::Step(k) | Sel::Shape(k, _) if w.part.step(*k).is_some_and(|s| s.sketch().is_some()) => Some(*k), _ => None });
        let shapes: Vec<Region> = sel.iter().filter_map(|p| if let Sel::Shape(_, r) = &p.what { Some(r.clone()) } else { None }).collect();
        let of = picked.or_else(|| w.free_sketches(true).first().copied());
        // where nothing is closed the lines become a wall
        let open = |k: u32| w.built.as_ref().and_then(|b| b.flats.get(&k)).is_some_and(|f| f.plan.regions.list.is_empty() && !f.plan.lines.is_empty());
        let of = if is(&["extrude", "revolve"]) { of.or_else(|| w.free_sketches(false).first().copied().filter(|_| !solid)) } else { of };
        let thin = of.filter(|k| shapes.is_empty() && open(*k)).map(|_| Num::from(last.wall));
        let join = if solid { Blend::Join } else { Blend::New };
        if let Some(what) = crate::plastic::kind_of(id) { let at = one.and_then(|p| p.at); self.begin_plastic(id, what, on, at); return; }
        let does = match id {
            "image" => { if let Some(k) = sel.iter().find_map(|p| if let Sel::Step(k) = p.what { w.image(k).map(|_| k) } else { None }) { self.edit_step(k); } else { self.image_dialog(); } return; }
            // always a new one: a sketch that is there opens with a double click or Enter
            "sketch" => { match on { Some(o) => self.new_sketch(o), None => self.look_only(id, None) } return; }
            "form" => {
                if let Some(k) = sel.iter().find_map(|p| if let Sel::Step(k) = p.what { w.part.step(k).filter(|s| matches!(s.does, Does::Clay(_))).map(|_| k) } else { None }) { self.open_form(k); return; }
                let o = on.unwrap_or(On::Top);
                let q = one.and_then(|p| p.at).and_then(|p| w.frame(&o).map(|f| f.to_local(p))).map_or(kern_math::Vec3::ZERO, |q| kern_math::Vec3::new(q.x.round(), q.y.round(), 0.0));
                self.new_form(o, q);
                return;
            }
            "measure" => { let ends = sel.iter().filter(|p| matches!(p.what, Sel::Face(_) | Sel::Edge(_))).take(2).cloned().collect::<Vec<_>>(); self.look_only(id, None); if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.slot = (!ends.is_empty()).then_some(Slot::Second); t.ends = ends; } return; }
            "section" => { self.shut_lid(); self.look_only(id, None); self.open_cut(); return; }
            "pull" => { if let Some((n, k)) = self.big() { self.type_into(n, k, None); } else { self.pick_at(None, false); self.look_only(id, Some(Slot::Faces)); } return; }
            "flat" => { self.open_flat(None); return; }
            "net" => { self.begin_net(false); return; }
            "frame" => { self.begin_frame(); return; }
            "cutlist" => { self.open_cuts(); return; }
            "cabinet" | "chest" | "joinery" | "edgeband" => match crate::wood::begin(self, id, &bodies, &faces) {
                Ok(mut d) => { if let Does::Cabinet(app_doc::wood::Cabinet { on: o, x, y, .. }) | Does::Chest(app_doc::wood::Chest { on: o, x, y, .. }) = &mut d && let Some(q) = on { (*x, *y) = at(&q); *o = q; } d }
                Err(why) => { self.tell(why, Some((say!("Make a cabinet"), act(|a| a.start("cabinet"))))); return; }
            },
            "endcap" | "gusset" => {
                if w.built.as_ref().is_none_or(|b| b.bars.is_empty()) { self.tell(say!("There is no frame yet"), Some((say!("Make one"), act(|a| a.start("frame"))))); return; }
                // every open end is closed, unless bars are picked
                if id == "endcap" { Does::Cap(app_doc::frames::Cap { ends: w.ends_to_close(), ..Default::default() }) } else { Does::Gusset(Default::default()) }
            }
            "plate" => {
                let (closed, open) = (w.free_sketches(true), w.free_sketches(false));
                let base = Plate { rule: last.rule, ..Default::default() };
                let line = |of: u32| Plate { form: Form::Path, of, ..base.clone() };
                Does::Plate(match (picked, on) {
                    (Some(of), _) if open.contains(&of) => line(of),
                    (Some(of), _) => Plate { form: Form::Drawn, of, shapes, ..base },
                    (None, Some(on)) => { let (x, y) = at(&on); Plate { on, x, y, ..base } }
                    _ => match (closed.first(), open.first()) { (Some(of), _) => Plate { form: Form::Drawn, of: *of, ..base }, (_, Some(of)) => line(*of), _ => base },
                })
            }
            "flange" | "hem" => {
                let mut edges: Vec<Edge> = vec![];
                for p in &sel { let l = match &p.what { Sel::Edge(e) => vec![*e], Sel::Face(f) => w.sides(f), _ => vec![] }; for e in l { if !edges.contains(&e) { edges.push(e); } } }
                if id == "hem" { Does::Hem(Hem { edges, ..last.hem }) } else { Does::Flange(Flange { edges, ..last.flange }) }
            }
            "fold" => {
                let lines: Vec<(u32, u32)> = sel.iter().filter_map(|p| if let Sel::Line(k, l) = &p.what { Some((*k, *l)) } else { None }).collect();
                let of = lines.first().map(|l| l.0).or(picked).or_else(|| w.free_sketches(false).first().copied());
                let Some(of) = of else {
                    let face = on.clone();
                    self.tell(say!("Draw a line across the sheet first. It is bent along that line"), Some((say!("Draw it"), act(move |a| if let Some(o) = face.clone() { a.new_sketch(o); } else { a.start("sketch"); }))));
                    return;
                };
                Does::Fold(Fold { of, lines: lines.iter().filter(|l| l.0 == of).map(|l| l.1).collect(), ..Default::default() })
            }
            "tosheet" => Does::Convert(w.convert_start(faces.first().copied(), last.rule)),
            "loftedbend" => Does::Morph(crate::forming::morph_start(w, sel.iter().filter_map(|p| match &p.what { Sel::Step(k) | Sel::Shape(k, _) | Sel::Line(k, _) if w.part.step(*k).is_some_and(|s| s.sketch().is_some()) => Some(*k), _ => None }).fold(vec![], |mut v, k| { if !v.contains(&k) { v.push(k); } v }), last.rule)),
            "stamp" if let Some(of) = sel.iter().find_map(|p| match &p.what { Sel::Step(k) | Sel::Shape(k, _) | Sel::Line(k, _) => Some(*k), _ => None }).filter(|k| w.dotted().contains(k)).or_else(|| w.only_dots().filter(|_| sel.is_empty())) => Does::Stamp(Stamp { of, ..last.stamp }),
            "stamp" => match on { Some(o) => { let (x, y) = at(&o); Does::Stamp(Stamp { on: o, spots: vec![Spot { x, y }], ..last.stamp }) } None => { self.pick_at(None, false); self.look_only(id, Some(Slot::Spots)); return; } },
            "extrude" => match (on.filter(|_| picked.is_none()), of) { (None, Some(of)) => Does::Extrude(Extrude { of, shapes, thin, result: join, ..Default::default() }), (o, _) => { self.look_only(id, Some(Slot::Shapes)); if o.is_none() && !solid { self.tell(say!("Press on a plane and drag to draw a shape"), None); } return; } },
            "revolve" => { let of = of.unwrap_or(0); Does::Revolve(Revolve { of, shapes, thin, axis: w.axis_in(of), result: join, ..Default::default() }) }
            "sweep" => {
                // the closed one is the shape and the open one the way, whichever of them is picked
                let (closed, open) = (w.free_sketches(true), w.free_sketches(false));
                let one = |l: &[u32]| picked.filter(|k| l.contains(k)).or(l.first().copied());
                let of = if shapes.is_empty() { one(&closed).or(picked.filter(|k| !open.contains(k))) } else { of };
                // a curve in space is a way as well; without a shape it becomes a wire
                let bows = w.free_curves();
                let bow = sel.iter().find_map(|p| if let Sel::Step(k) = &p.what { bows.contains(k).then_some(*k) } else { None });
                let along = bow.or_else(|| picked.filter(|k| open.contains(k))).or_else(|| open.first().into_iter().chain(bows.first()).copied().max_by_key(|k| w.part.index(*k))).unwrap_or(0);
                let wire = (of.is_none() && bows.contains(&along)).then(|| w.wire_for(along));
                // of two open ones the first is led along the other, and leaves a surface
                let line = if of.is_none() && wire.is_none() { open.iter().rev().copied().find(|k| *k != along) } else { None };
                let mut e = Sweep { of: of.or(line).unwrap_or(0), shapes, along, wire, result: if line.is_some() { Blend::Skin } else { join }, ..Default::default() };
                w.lay(&mut e);
                Does::Sweep(e)
            }
            "project" => {
                let of = of.or_else(|| w.free_sketches(false).first().copied()).unwrap_or(0);
                Does::Project(Project { of, shapes, onto: faces, ..last.project })
            }
            "rib" => {
                let of = picked.or_else(|| w.free_sketches(false).first().copied()).or_else(|| w.free_sketches(true).first().copied());
                let e = Rib { t: Num::from(last.rib), ..Default::default() };
                Does::Rib(match of { Some(k) => w.rib_for(k, e), None => { self.tell(say!("Draw a line where the rib should be, it runs on to the part by itself"), Some((say!("Sketch"), act(|a| a.start("sketch"))))); return; } })
            }
            "loft" => {
                let (mut through, mut open) = (w.free_sketches(true), w.free_sketches(false));
                // with nothing closed to go through it becomes a surface through the lines
                let skin = through.is_empty() && open.len() > 1;
                if skin { through = std::mem::take(&mut open); }
                through.reverse();
                Does::Loft(Loft { through, result: if skin { Blend::Skin } else { join }, ..Default::default() })
            }
            "sheet" => {
                let of = if faces.is_empty() { picked.or_else(|| w.free_sketches(true).first().copied().filter(|_| !solid)).filter(|k| !open(*k)).unwrap_or(0) } else { 0 };
                if of == 0 && !solid { self.tell(say!("Draw a closed shape first, or begin with something that has faces"), Some((say!("Sketch"), act(|a| a.start("sketch"))))); return; }
                Does::Sheet(Sheet { of, shapes, faces, ..Default::default() })
            }
            "blendsurface" | "boundary" | "matchedge" | "untrim" | "trim" => { let Some(d) = w.smooth_start(id, &sel) else { return }; d }
            "extend" => {
                let mut e = Extend::default();
                for p in &sel { match &p.what { Sel::Edge(q) => e.edges.extend(w.rims_at(q)), s => if let Some(b) = w.body_of(s) && w.skins().contains(&b) && !e.bodies.contains(&b) { e.bodies.push(b); } } }
                if e.edges.is_empty() && e.bodies.is_empty() && w.skins().len() == 1 { e.bodies = w.skins(); }
                Does::Extend(e)
            }
            "patch" => {
                let mut e = Patch::default();
                for p in &sel { match &p.what { Sel::Edge(q) => if let Some((n, i)) = w.find_edge(q) { for q in opening(&w.shown, n, i) { if !e.edges.contains(&q) { e.edges.push(q); } } }, s => if let Some(b) = w.body_of(s) && w.skins().contains(&b) && !e.bodies.contains(&b) { e.bodies.push(b); } } }
                Does::Patch(e)
            }
            "ruled" => {
                let mut e = Ruled::default();
                for p in &sel {
                    match &p.what {
                        Sel::Edge(q) => if let Some((n, i)) = w.find_edge(q) { for q in running(&w.shown[n], i) { if !e.edges.contains(&q) { e.edges.push(q); } } },
                        s => if let Some(b) = w.body_of(s) { if w.skins().contains(&b) { if !e.bodies.contains(&b) { e.bodies.push(b); } } else if let Sel::Face(f) = s && let Some((n, k)) = w.find_face(f) { let x = &w.shown[n]; let l = x.solid.body.edges().map_or(vec![], |l| l.iter().enumerate().filter(|(_, e)| e.faces.contains(&k) && e.faces[0] != e.faces[1]).map(|e| e.0).collect()); for q in named(x, l) { if !e.edges.contains(&q) { e.edges.push(q); } } } },
                    }
                }
                Does::Ruled(e)
            }
            "tomesh" | "mend" | "fewer" | "calm" | "unmesh" => {
                let mut v: Vec<Name> = vec![];
                for p in &sel { if let Some(b) = w.body_of(&p.what) && !v.contains(&b) { v.push(b); } }
                let Some(q) = crate::nets::begin(w, id, &v) else { if id == "tomesh" { self.tell(say!("Everything here is a mesh already"), None); } else { self.tell(say!("There is no mesh here. Open a file such as STL as a mesh, or make one of a solid"), Some((say!("Convert to mesh"), act(|a| a.start("tomesh"))))); } return; };
                Does::Meshed(q)
            }
            "thicken" | "sew" => {
                let all = w.skins();
                let mut v: Vec<Name> = vec![];
                for p in &sel { if let Some(b) = w.body_of(&p.what) && all.contains(&b) && !v.contains(&b) { v.push(b); } }
                if id == "thicken" { Does::Thicken(Thicken { bodies: if v.is_empty() && all.len() == 1 { all } else { v }, t: Num::from(last.wall), ..Default::default() }) } else { Does::Sew(Sew { bodies: if v.len() < 2 { all } else { v }, ..Default::default() }) }
            }
            "block" | "cylinder" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); let big = !solid; let shape = if id == "block" { Outline::Rect } else { Outline::Circle }; let q = |a: f64, b: f64| Num::from(if big { a } else { b }); Does::Simple(Simple { on, x, y, shape, w: q(60.0, 20.0), l: q(40.0, 12.0), d: q(40.0, 14.0), h: if big { Num::from(if id == "block" { 20.0 } else { 30.0 }) } else { Num::from(10.0) }, result: join, ..Default::default() }) }
            "cone" | "ball" | "ring" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); let shape = match id { "cone" => Round3::Cone, "ball" => Round3::Ball, _ => Round3::Ring }; let d2 = Num::from(match id { "cone" => 10.0, "ring" => 6.0, _ => 0.0 }); Does::Solid(Solid { on, x, y, shape, d: Num::from(if id == "ring" { 40.0 } else { 30.0 }), d2, result: join, ..Default::default() }) }
            // places that are drawn come before the face they were drawn on
            "hole" if let Some(of) = sel.iter().find_map(|p| match &p.what { Sel::Step(k) | Sel::Shape(k, _) | Sel::Line(k, _) => Some(*k), _ => None }).filter(|k| w.dotted().contains(k)).or_else(|| w.only_dots().filter(|_| sel.is_empty())) => Does::Hole(w.hole_from(of, last.hole)),
            "hole" => match on { Some(o) => { let (x, y) = at(&o); Does::Hole(Hole { on: o, spots: vec![Spot { x, y }], ..last.hole }) } None => { self.pick_at(None, false); self.look_only(id, Some(Slot::Spots)); return; } },
            "text3d" => { let one = one.cloned(); self.begin_text(one); return; }
            "round" => Does::Round(Round { at: picks, r: Num::from(last.r), smooth: last.smooth, ..Default::default() }),
            "chamfer" => Does::Chamfer(Chamfer { at: picks, r: Num::from(last.bevel), ..Default::default() }),
            "shell" => Does::Shell(Shell { open: faces, t: Num::from(last.wall) }),
            "thread" => { let on: Vec<Face> = faces.into_iter().filter(|f| w.thread_of(f).is_some()).collect(); let size = on.first().and_then(|f| w.thread_of(f)).unwrap_or_default().into(); Does::Thread(Thread { on, size, real: last.real, ..Default::default() }) }
            "draft" => Does::Draft(Draft { faces, ..Default::default() }),
            "erase" => Does::Erase(Erase { faces }),
            "swap" => Does::Swap(Swap { faces, by: None }),
            "score" => {
                let lines: Vec<(u32, u32)> = sel.iter().filter_map(|p| if let Sel::Line(k, l) = &p.what { Some((*k, *l)) } else { None }).collect();
                // the sketch that is picked, or one that is drawn on a face and was not used yet
                let on = |k: &u32| match &w.part.step(*k)?.does { Does::Sketch(Sketch { on: On::Face(f), .. }) if w.find_face(f).is_some() => Some(*f), _ => None };
                let of = lines.first().map(|l| l.0).or(picked).or_else(|| { let mut l = w.free_sketches(false); l.extend(w.free_sketches(true)); l.into_iter().filter(|k| on(k).is_some_and(|f| faces.is_empty() || faces.contains(&f))).max_by_key(|k| w.part.index(*k)) }).unwrap_or(0);
                let mut faces = faces;
                if faces.is_empty() { faces.extend(on(&of)); }
                Does::Score(Score { faces, of, lines: lines.iter().filter(|l| l.0 == of).map(|l| l.1).collect(), ..Default::default() })
            }
            "meet" => {
                // each sketch, plane and surface is one side, and so are the faces of one body, unless they are all there is
                let mut all: Vec<(Option<Name>, Party)> = vec![];
                for p in &sel {
                    let of = w.body_of(&p.what).filter(|b| !w.skins().contains(b));
                    if let Some((_, q)) = all.iter_mut().find(|q| of.is_some() && q.0 == of) { w.party(q, &Party::default(), &p.what); continue; }
                    let mut q = Party::default();
                    if w.party(&mut q, &Party::default(), &p.what).is_some() && !all.iter().any(|x| x.1 == q || q.of != 0 && x.1.of == q.of) { all.push((of, q)); }
                }
                if let [(_, Party { faces, .. })] = &mut all[..] && faces.len() == 2 { let b = faces.split_off(1); all.push((None, Party { faces: b, ..Default::default() })); }
                // two new sketches that look different ways are meant for each other
                if all.is_empty() {
                    let mut l = w.free_sketches(false);
                    l.extend(w.free_sketches(true));
                    l.sort_by_key(|k| std::cmp::Reverse(w.part.index(*k)));
                    let z = |k: u32| w.built.as_ref().and_then(|b| b.flats.get(&k)).map(|f| f.frame.z());
                    if let [b, a, ..] = l[..] && z(a).zip(z(b)).is_some_and(|(x, y)| x.cross(y).norm() > 0.1) { all.extend([a, b].map(|of| (None, Party { of, ..Default::default() }))); }
                }
                let mut all = all.into_iter().map(|q| q.1);
                Does::Meet(Meet { a: all.next().unwrap_or_default(), b: all.next().unwrap_or_default(), which: 0 })
            }
            "bridge" => {
                let mut q = Bridge::default();
                for p in &sel {
                    if q.a.is_empty() { if let Some(t) = w.tip_at(&p.what, p.at, &q.a, &q.b) { q.a = t; } }
                    else if q.b.is_empty() && let Some(t) = w.tip_at(&p.what, p.at, &q.b, &q.a) { q.b = t; }
                }
                Does::Bridge(q)
            }
            "push" => Does::Push(Push { faces, ..Default::default() }),
            "pattern" => Does::Pattern(Pattern { what, bodies, ..Default::default() }),
            "mirror" => Does::Mirror(Mirror { what, bodies, ..Default::default() }),
            "combine" => { let all = w.bodies(); let v = if bodies.len() > 1 { bodies } else if all.len() == 2 { all } else { bodies }; Does::Combine(Combine { to: v.first().copied().into_iter().collect(), with: v.into_iter().skip(1).collect(), ..Default::default() }) }
            // a surface among what is picked cuts the rest
            "split" => { // who has just made a plane wants to cut with it
                let fresh = w.part.steps.iter().take(w.part.now).rfind(|s| !s.off).filter(|s| matches!(s.does, Does::Plane(_))).map(|s| On::Plane(s.id));
                let with = sel.iter().filter_map(|p| w.body_of(&p.what)).find(|b| w.skins().contains(b) && w.shown.len() > 1); Does::Split(Split { bodies: bodies.into_iter().filter(|b| Some(*b) != with).collect(), by: on.filter(|_| with.is_none()).or(fresh).unwrap_or(On::Right), with, ..Default::default() }) }
            "flex" => { let Some(q) = w.flex_for(bodies) else { return }; Does::Flex(q) }
            "move" => { let all = w.bodies(); Does::Move(Move { bodies: if bodies.is_empty() && all.len() == 1 { all } else { bodies }, ..Default::default() }) }
            "curve" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); Does::Curve(Curve { on, x, y, ..Default::default() }) }
            "mould" => { let of = bodies.first().copied().or_else(|| sel.iter().find_map(|p| w.body_of(&p.what))).or_else(|| self.make_body()); self.start_mould(app_doc::mould::Mould { of, ..Default::default() }); return; }
            "plane" => Does::Plane(w.plane_for(&sel)),
            "axis" => Does::Axle(w.axle_for(&sel)),
            "point" => Does::Point(w.point_for(&sel)),
            _ => return,
        };
        let slot = if matches!(&does, Does::Sheet(q) if q.of != 0) { Some(Slot::Shapes) } else if id == "trim" && matches!(&does, Does::Split(q) if q.bodies.is_empty()) { Some(Slot::Bodies) } else { next_slot(&does, None) };
        self.open_step(id, does, slot);
    }
    /// A tool that changes nothing in the document, at least not yet.
    pub fn look_only(&mut self, id: &'static str, slot: Option<Slot>) {
        let t = self.t;
        self.right = true;
        let Some(w) = self.work_mut() else { return };
        w.tool = Some(Tool { slot, ..Tool::new(id) });
        w.sel.clear();
        w.hot = None;
        w.paint(t, false);
        self.sized();
    }
    pub fn open_step(&mut self, id: &'static str, does: Does, slot: Option<Slot>) {
        let t = self.t;
        self.right = true;
        let Some(w) = self.work_mut() else { return };
        let was = w.tool.take();
        let now = w.mark();
        w.past.begin(&now);
        let n = w.part.add(does);
        w.tool = Some(Tool { step: Some(n), slot, shape: was.map_or(Outline::Rect, |x| x.shape), ..Tool::new(id) });
        w.hand = n;
        w.sel.clear();
        w.hot = None;
        w.changed();
        w.paint(t, false);
        self.sized();
        self.ask(false);
    }
    /// Opens a step again, with everything it was made with.
    pub fn edit_step(&mut self, id: u32) {
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        let Some(s) = self.work().and_then(|w| w.part.step(id)).cloned() else { return };
        let t = self.t;
        match &s.does {
            Does::Sketch(_) => { self.open_sketch(id); return; }
            Does::Clay(_) => { self.open_form(id); return; }
            Does::File(_) | Does::Circuit(_) => { self.pick(Sel::Step(id), false); return; }
            Does::Beside(_) => { self.go_beside(id); return; }
            _ => {}
        }
        self.right = true;
        let Some(w) = self.work_mut() else { return };
        let now = w.mark();
        w.past.begin(&now);
        w.tool = Some(Tool { step: Some(id), edit: true, slot: slots(&s.does).first().copied().filter(|_| !matches!(s.does, Does::Image(_))), ..Tool::new(tool_of(&s.does)) });
        w.hand = id;
        w.sel.clear();
        w.hot = None;
        w.paint(t, false);
        self.sized();
        self.ask(false);
    }

    // ---- ending ----
    /// The step can be kept as it is.
    pub fn tool_ready(&self) -> bool {
        let Some(w) = self.work() else { return false };
        let Some(t) = &w.tool else { return false };
        let Some(id) = t.step else { return !matches!(t.id, "extrude" | "boss" | "livinghinge" | "vent" | "feet" | "hole" | "stamp" | "sketch" | "pull" | "text3d") };
        let Some(s) = w.part.step(id) else { return false };
        !blank(&s.does) && (t.edit || !w.built.as_ref().and_then(|b| b.step(id)).is_some_and(|d| matches!(d.is, app_engine::Is::Fails(_))) || w.have != w.no)
    }
    /// A number that is being typed and that the part shows already stays, as a step back of its own. With a tool open it belongs to that.
    fn keep_typed(&mut self) { if self.typing.as_ref().is_some_and(|t| t.was.is_some()) && !self.work().is_some_and(|w| w.holds()) { self.typed(true, false, None); } }
    pub fn leave_tool(&mut self, keep: bool) {
        self.keep_typed();
        (self.live, self.typing, self.held) = (None, None, None);
        self.dirty = true;
        let (t, clock, flight) = (self.t, self.clock, self.flight());
        let mut last = self.last.clone();
        let Some(w) = self.work_mut() else { return };
        let Some(tool) = w.tool.take() else { return };
        // the view goes back, unless somebody has turned it since
        if let Some((was, to)) = &tool.from && w.flight_end() == *to { w.fly(*was, clock, flight); }
        w.hand = 0;
        w.hot = None;
        // the card goes, and with it the line that was pointed at
        w.point = None;
        w.before.clear();
        // the settings stay for the next text, its words do not
        if tool.id == "text3d" { last.letters.words.clear(); }
        let mut touched = false;
        if let Some(id) = tool.step {
            let good = w.part.step(id).is_some_and(|s| tool.edit || !blank(&s.does));
            if keep && good {
                if let Some(s) = w.part.step(id) {
                    let v = |n: &Num| w.vals.num(n).unwrap_or(0.0);
                    // what was made from all shapes there are now keeps to them: a line drawn later adds nothing by itself
                    let all = match &s.does { d if is_thin(d) => None, Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. }) if shapes.is_empty() => w.built.as_ref().and_then(|b| b.flats.get(of)).map(|f| usual_marks(&f.plan.regions)), _ => None };
                    match &s.does { Does::Round(r) if r.vary.is_none() => (last.r, last.smooth) = (v(&r.r), r.smooth), Does::Chamfer(r) => last.bevel = v(&r.r), Does::Shell(r) => last.wall = v(&r.t), Does::Thicken(r) => last.wall = v(&r.t), Does::Rib(r) => last.rib = v(&r.t), Does::Extrude(Extrude { thin: Some(t), .. }) | Does::Revolve(Revolve { thin: Some(t), .. }) => last.wall = v(t),
                        Does::Plate(q) => { let n = |x: &Num| Num::from(v(x)); last.rule = Rule { t: n(&q.rule.t), r: n(&q.rule.r), k: n(&q.rule.k), slot: q.rule.slot.as_ref().map(n), gap: n(&q.rule.gap), relief: q.rule.relief.clone() }; }
                        Does::Convert(q) => { let n = |x: &Num| Num::from(v(x)); last.rule = Rule { t: n(&q.rule.t), r: n(&q.rule.r), k: n(&q.rule.k), slot: q.rule.slot.as_ref().map(n), gap: n(&q.rule.gap), relief: q.rule.relief.clone() }; }
                        Does::Stamp(q) => { let n = |x: &Num| Num::from(v(x)); last.stamp = Stamp { press: q.press.clone(), l: n(&q.l), w: n(&q.w), h: n(&q.h), d: n(&q.d), r: q.r.as_ref().map(n), turn: n(&q.turn), flip: q.flip, ..Default::default() }; }
                        Does::Flange(q) => last.flange = Flange { h: Num::from(v(&q.h)), seat: q.seat.clone(), corner: q.corner.clone(), ..Default::default() },
                        Does::Hem(q) => last.hem = Hem { curl: q.curl.clone(), l: Num::from(v(&q.l)), d: Num::from(v(&q.d)), ..Default::default() },
                        Does::Plastic(q) => { last.way = q.way.clone(); last.plastic.retain(|k| k.what != q.what); last.plastic.push(app_doc::plastic::Plastic { on: On::Top, spots: vec![], seats: vec![], with: None, sizes: vec![], ..q.clone() }); }
                        Does::Frame(q) => last.frame = crate::bars::kept(q), d if crate::wood::is_wood(d) => crate::wood::keep(&mut last, d, &v),
                        Does::Thread(q) => last.real = q.real, Does::Project(q) => last.project = Project { how: q.how.clone(), h: Num::from(v(&q.h)), ..Default::default() }, Does::Hole(h) => last.hole = Hole { spots: vec![], on: On::Top, of: 0, dots: vec![], flip: false, ..h.clone() },
                        Does::Letters(l) => last.letters = Letters { on: On::Top, words: String::new(), x: Num::from(0.0), y: Num::from(0.0), turn: Num::from(0.0), tall: Num::from(v(&l.tall)), h: Num::from(v(&l.h)), result: if l.result == Blend::New { last.letters.result.clone() } else { l.result.clone() }, ..l.clone() },
                        _ => {}
                    }
                    // a copy that was opened and stayed like the others is one of them
                if let Some(Does::Pattern(p)) = w.part.step_mut(id).map(|s| &mut s.does) && p.other.iter().any(crate::helpers::same_again) { p.other.retain(|o| !crate::helpers::same_again(o)); }
                if let Some(l) = all.filter(|l| !l.is_empty()) && let Some(s) = w.part.step_mut(id) && let Does::Extrude(Extrude { shapes, .. }) | Does::Revolve(Revolve { shapes, .. }) | Does::Sweep(Sweep { shapes, .. }) = &mut s.does { *shapes = l; }
                    // an empty line that was asked for and not used
                    if tool.id == "text3d" && let Some(l) = w.part.step_mut(id).and_then(|s| s.words_mut()) && l.ends_with(char::is_whitespace) { l.truncate(l.trim_end().len()); }
                }
                let now = w.mark();
                touched = w.past.end(&now);
            } else if let Some(s) = w.past.cancel() { (w.part, w.sel) = (s.part, s.sel); }
            w.changed();
        } else if tool.id == "section" && !keep { w.cut.open = false; w.show_cut(); }
        w.paint(t, false);
        self.last = last;
        if touched { self.file.touch(clock); }
        if tool.step.is_some() { self.ask(false); }
    }

    // ---- what is clicked ----
    pub fn tool_click(&mut self, p: Pt, m: Mods) -> bool {
        if self.tool().is_some_and(|t| t.id == "gusset") && self.gusset_click(p) { return true; }
        if self.tool().is_some_and(|t| t.id == "joinery") && self.joint_click(p) { return true; }
        let Some(w) = self.work() else { return false };
        if w.drawing() { return true; }
        let Some(t) = &w.tool else { return false };
        match t.id { "frame" => return self.frame_click(p), "section" => return false, "image" if t.slot.is_none() => { self.image_click(p); return true; } "hole" | "stamp" if t.slot != Some(Slot::Drawing) => { self.drill(p, m); return true; } id if crate::plastic::kind_of(id).is_some() => { self.plastic_click(p, m); return true; } "pattern" if let Some(i) = w.copy_near(p) => { let now = t.spot == Some(i); self.copy_pick((!now).then_some(i)); return true; } "text3d" => { self.write_at(p, m); return true; } "norm" => { self.norm_click(p, m.alt); return true; } "meet" => if let Some(i) = self.work().and_then(|w| w.meeting_near(p)) { self.alter_tool(|d| if let Does::Meet(q) = d { q.which = i as u32; }); return true; }, "curve" | "net" if t.slot == Some(Slot::Stops) => { self.stop_click(p, m); return true; } "measure" => { self.measure_click(p); return true; } _ => {} }
        let Some(u) = w.under_tool(p, t) else { return true };
        if let Some(why) = w.refused(&u.what) { self.tell(&why, None); return true; }
        match (t.id, &u.what, t.step) {
            ("sketch", s, _) => match (w.on_of(s), s) { (Some(o), _) => self.draw_on(o), (_, Sel::Step(k)) => { let k = *k; self.draw_in(k); } _ => self.tell(say!("A sketch needs a flat face or a plane"), None) },
            ("pull", s, _) => { let what = s.clone(); if let Sel::Face(f) = &what && crate::about::drive(w, f).is_some() { self.leave_tool(true); self.pick_at(Some(Picked { what, at: Some(u.at) }), false); } else {
                let offset = matches!(what, Sel::Face(_)).then(|| { let p = Picked { what, at: Some(u.at) }; (say!("Offset face"), act(move |a: &mut App| { a.leave_tool(true); a.pick_at(Some(p.clone()), false); a.start("push"); })) });
                self.tell(say!("No single number moves this face. Offset it instead, or pick the step to change it."), offset);
            } }
            (_, Sel::Shape(of, r), None) => { let (of, r, solid) = (*of, r.clone(), !w.shown.is_empty()); let all = w.built.as_ref().and_then(|b| b.flats.get(&of)).is_some_and(|f| usual_marks(&f.plan.regions).len() == 1); let does = Does::Extrude(Extrude { of, shapes: if all { vec![] } else { vec![r] }, result: if solid { Blend::Join } else { Blend::New }, ..Default::default() }); self.open_step("extrude", does, Some(Slot::Shapes)); }
            ("extrude", Sel::Line(of, _), None) => { let of = *of; let result = if w.shown.is_empty() { Blend::New } else { Blend::Join }; let does = Does::Extrude(Extrude { of, thin: Some(Num::from(self.last.wall)), result, ..Default::default() }); self.open_step("extrude", does, Some(Slot::Shapes)); }
            (_, s, Some(_)) => {
                let (s, at) = (s.clone(), u.at);
                if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.hit = Some(at); }
                self.give(&s);
                if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.hit = None; }
            }
            _ => {}
        }
        true
    }
    /// Hands something to the open tool.
    pub fn give(&mut self, s: &Sel) {
        let Some(w) = self.work() else { return };
        let (Some(t), Some(q)) = (&w.tool, self.tool_step()) else { return };
        let (own, all) = (q.id, slots(&q.does));
        let hit = t.slot.into_iter().chain(all.iter().copied().filter(|x| Some(*x) != t.slot)).find_map(|slot| w.put(own, &q.does, slot, s).map(|d| (slot, d)));
        let Some((slot, does)) = hit else { let say = waits(w, t); self.tell(say, None); return };
        let next = next_slot(&does, Some(slot));
        self.set_does(does);
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.slot = next.filter(|_| t.id != "image"); }
    }
    /// Writes a changed step of the open tool.
    pub fn set_does(&mut self, mut does: Does) {
        let Some(id) = self.tool().and_then(|t| t.step) else { return };
        // a shape that does not lie on its way is put there, once a new way or shape is chosen
        if let (Does::Sweep(e), Some(w)) = (&mut does, self.work()) && let Some(Does::Sweep(o)) = w.part.step(id).map(|s| &s.does) && (o.of, o.along, &o.edges) != (e.of, e.along, &e.edges) { w.lay(e); }
        self.change(false, move |p| { if let Some(s) = p.step_mut(id) { let was = s.usual_name(); s.does = does; p.name_anew(id, was); } Ok(()) }).ok();
        let t = self.t;
        if let Some(w) = self.work_mut() { w.paint(t, false); }
    }
    /// Whether the shape is filled or only its lines get a wall.
    pub fn fill(&mut self, how: Filled) {
        let (wall, solid) = (self.last.wall, self.work().is_some_and(Work::solid_before));
        let shape = |w: &Work, of: u32| w.built.as_ref().and_then(|b| b.flats.get(&of)).is_none_or(|f| !f.plan.regions.list.is_empty());
        if how == Filled::Solid && let Some(w) = self.work() && let Some(s) = self.tool_step() {
            let thin = matches!(s.does, Does::Extrude(_) | Does::Revolve(_));
            let open = match &s.does { Does::Loft(e) => e.through.iter().any(|k| !shape(w, *k)), d => crate::about::sketch_of(d).is_some_and(|k| !shape(w, k)) };
            if open { self.tell(if thin { say!("Its sketch has no closed shape, so it can only be a wall or a surface") } else { say!("It has no closed shape, so it can only be a surface") }, None); return; }
        }
        self.alter_tool(|d| {
            if let Does::Extrude(Extrude { thin, lines, .. }) | Does::Revolve(Revolve { thin, lines, .. }) = d {
                if how == Filled::Wall { thin.get_or_insert(Num::from(wall)); } else { *thin = None; }
                if how == Filled::Solid { lines.clear(); }
            }
            if let Some(r) = d.blend_mut() { if how == Filled::Skin { *r = Blend::Skin; } else if *r == Blend::Skin { *r = if solid { Blend::Join } else { Blend::New }; } }
        });
        if let Some(k) = self.tool_step().and_then(|s| slots(&s.does).first().copied()) { self.set_slot(k); }
    }
    /// Changes the step of the open tool in place.
    pub fn alter_tool(&mut self, f: impl FnOnce(&mut Does)) { let Some(mut d) = self.tool_step().map(|s| s.does.clone()) else { return }; f(&mut d); self.set_does(d); }
    pub fn set_slot(&mut self, s: Slot) { let t = self.t; if let Some(w) = self.work_mut() { if let Some(x) = &mut w.tool { x.slot = Some(s); } w.hot = None; w.paint(t, false); } }
    pub fn clear_slot(&mut self, s: Slot) {
        self.alter_tool(|d| match (s, d) {
            (Slot::Shapes, Does::Extrude(Extrude { shapes, lines, .. }) | Does::Revolve(Revolve { shapes, lines, .. })) => { shapes.clear(); lines.clear(); }
            (Slot::Shapes, Does::Rib(e)) => e.lines.clear(), (Slot::Bodies, Does::Mould(q)) => q.of = None,
            (Slot::Shapes, Does::Sweep(Sweep { shapes, .. })) => shapes.clear(), (Slot::Shapes, Does::Sheet(q)) => { q.of = 0; q.shapes.clear(); }
            (Slot::Way, Does::Sweep(e)) => { e.along = 0; e.edges.clear(); }
            (Slot::From, Does::Meet(e)) => e.a = Party::default(), (Slot::By, Does::Meet(e)) => e.b = Party::default(),
            (Slot::From, Does::Bridge(e)) => e.a = Tip::default(), (Slot::By, Does::Bridge(e)) => e.b = Tip::default(),
            (Slot::Through, Does::Loft(e)) => e.through.clear(), (Slot::Through, Does::Span(e)) => e.along.clear(), (Slot::Through, Does::Net(e)) => e.a.clear(), (Slot::With, Does::Net(e)) => e.b.clear(), (Slot::Through, Does::Patch(e)) => e.through.clear(),
            (Slot::From, Does::Span(Span { a: r, .. }) | Does::Loft(Loft { a: r, .. })) | (Slot::By, Does::Span(Span { b: r, .. }) | Does::Loft(Loft { b: r, .. }) | Does::Match(Match { to: r, .. })) => { r.edges.clear(); r.of = 0; }
            (Slot::Edges, Does::Match(e)) => e.edges.clear(), (Slot::Edges, Does::Untrim(e)) => { e.edges.clear(); e.bodies.clear(); }
            (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) => at.clear(),
            (Slot::Edges, Does::Extend(Extend { edges, bodies, .. }) | Does::Patch(Patch { edges, bodies, .. }) | Does::Ruled(Ruled { edges, bodies, .. })) => { edges.clear(); bodies.clear(); }
            (Slot::Open, Does::Shell(e)) => e.open.clear(), (Slot::Faces, Does::Draft(Draft { faces, .. }) | Does::Erase(Erase { faces }) | Does::Swap(Swap { faces, .. }) | Does::Score(Score { faces, .. }) | Does::Push(Push { faces, .. }) | Does::Sheet(Sheet { faces, .. })) => faces.clear(), (Slot::By, Does::Score(e)) => { (e.of, e.by, e.with) = (0, None, None); e.lines.clear(); } (Slot::Faces, Does::Project(e)) => e.onto.clear(), (Slot::Drawing, Does::Project(e)) => e.shapes.clear(), (Slot::Rounds, Does::Thread(e)) => e.on.clear(),
            (Slot::Edges, Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. })) => edges.clear(), (Slot::Folds | Slot::Drawing, Does::Fold(Fold { lines, .. }) | Does::Plate(Plate { lines, .. })) => lines.clear(), (Slot::Shapes, Does::Plate(e)) => e.shapes.clear(),
            (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => { what.clear(); bodies.clear(); }
            (Slot::To, Does::Combine(e)) => e.to.clear(), (Slot::With, Does::Combine(e)) => e.with.clear(),
            (Slot::Bodies, Does::Split(Split { bodies, .. }) | Does::Move(Move { bodies, .. }) | Does::Flex(app_doc::steps::Flex { bodies, .. }) | Does::Thicken(Thicken { bodies, .. }) | Does::Sew(Sew { bodies, .. }) | Does::Meshed(app_doc::steps::Meshed { bodies, .. })) => bodies.clear(),
            (Slot::Points, Does::Plane(Plane { at, .. }) | Does::Axle(Axle { at, .. }) | Does::Point(Point { at, .. })) => at.clear(), (Slot::Drawing, Does::Hole(h)) => h.dots.clear(),
            (Slot::Spots, Does::Hole(Hole { spots, .. }) | Does::Stamp(Stamp { spots, .. })) => spots.clear(), (_, Does::Plastic(e)) => { e.spots.clear(); e.seats.clear(); } (Slot::Drawing, Does::Stamp(q)) => q.dots.clear(), (Slot::Edges, Does::Convert(q)) => q.bends.clear(), (Slot::Stops, Does::Curve(e)) => { e.stops.clear(); e.rods.clear(); }
            (_, Does::Frame(e)) => { e.of.clear(); e.skip.clear(); e.edges.clear(); } (_, Does::Cap(e)) => e.ends.clear(), (_, Does::Gusset(e)) => e.at.clear(), (_, Does::Joinery(e)) => { e.bodies.clear(); e.odd.clear(); } (_, Does::Banding(e)) => e.faces.clear(),
            _ => {}
        });
        self.set_slot(s);
    }

    pub fn tool_key(&mut self, k: &str) -> bool {
        if self.work().is_some_and(|w| w.sketch.is_some()) { return self.sketch_key(k); }
        if self.shaping().is_some() { return self.form_key(k); }
        let Some(t) = self.tool() else { return false };
        let (id, slot, spot) = (t.id, t.slot, t.spot);
        match k {
            "Enter" if id == "image" => { self.image_done(true); true }
            "Enter" => { if self.tool_ready() { self.tool_done(); } else if id == "text3d" && self.tool_step().is_none_or(|s| blank(&s.does)) { let typed = self.tool_step().is_none() && !self.last.letters.words.trim().is_empty(); if !typed { self.focus = Some(line_key(0)); } self.tell(if typed { wants(slot) } else { say!("Type the words first") }, None); } else if let Some(s) = self.tool_step() && blank(&s.does) { let say = self.work().and_then(|w| Some(waits(w, w.tool.as_ref()?))).unwrap_or(wants(slot)); self.tell(say, None); } else if self.tool_step().is_some() { self.tell(say!("It does not work like this yet. The card says why."), None); } true }
            "Del" | "Backspace" if id == "text3d" => true,
            "Del" | "Backspace" if id == "net" => { self.net_drop(); true }
            "Del" | "Backspace" if id == "frame" => { if let Some(k) = spot { self.bar_out(k as u32); } true }
            "Del" | "Backspace" if id == "pattern" && spot.is_some() => { self.copy_out(); true }
            "Del" | "Backspace" => { if let Some(i) = spot { self.alter_tool(|d| match d { Does::Hole(Hole { spots, .. }) | Does::Stamp(Stamp { spots, .. }) if i < spots.len() => { spots.remove(i); } Does::Plastic(q) if i < q.seats.len() => { q.seats.remove(i); } Does::Plastic(q) if i < q.spots.len() => { q.spots.remove(i); } Does::Curve(c) if i < c.stops.len() => { c.stops.remove(i); } Does::Round(Round { vary: Some(v), .. }) if i < v.by.len() => { v.by.remove(i); } _ => {} }); if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } } else if let Some(s) = slot { self.clear_slot(s); } true }
            // where the tool has a number, digits are typed into it
            "1" | "2" | "3" if id == "sketch" || id != "bridge" && matches!(slot, Some(Slot::About | Slot::By | Slot::From)) && self.tool_step().is_some_and(|s| s.main().is_none()) => {
                let o = match k { "1" => On::Top, "2" => On::Front, _ => On::Right };
                if id == "sketch" { self.draw_on(o); } else { self.give(&Sel::Plane(o)); }
                true
            }
            _ => false,
        }
    }

    // ---- the pointer over the stage while a tool is open ----
    pub fn tool_hover(&mut self, p: Pt, m: Mods) -> bool {
        let t = self.t;
        let last = self.tool().filter(|t| t.id == "text3d").map(|_| self.last.letters.clone());
        let Some(w) = self.work_mut() else { return false };
        if w.sketch.is_some() { return self.sketch_hover(p, m); }
        if w.form.is_some() { self.form_hover(p); return true; }
        if let Some(last) = last { w.hover_text(p, m, &last); return true; }
        let Some(tool) = w.tool.take() else { return false };
        let mut tool = tool;
        if tool.id == "pattern" {
            w.tool = Some(tool);
            let near = w.copy_near(p);
            let Some(k) = w.tool.take() else { return false };
            tool = k;
            if tool.was != near { tool.was = near; w.moved = true; }
            if near.is_some() { w.tool = Some(tool); if w.hot.take().is_some() { w.paint(t, false); } return true; }
        }
        if matches!(tool.id, "hole" | "stamp") && tool.slot != Some(Slot::Drawing) {
            (tool.ghost, tool.guides) = (None, vec![]);
            let near = w.spot_near(p, tool.step);
            tool.spot = tool.spot.filter(|_| false).or(near);
            if near.is_none() && let Some(u) = w.under(p, false, false) && let Sel::Face(f) = &u.what && let Some(fr) = w.frame(&On::Face(*f)) {
                let q = fr.to_local(u.at);
                w.tool = Some(tool);
                let (q, g) = w.snap(&On::Face(*f), &fr, Vec2::new(q.x, q.y), m.alt, None);
                if let Some(x) = &mut w.tool { x.ghost = Some((On::Face(*f), q)); x.guides = g; }
            } else { w.tool = Some(tool); }
            w.moved = true;
            return true;
        }
        if crate::plastic::kind_of(tool.id).is_some_and(|k| !matches!(k, app_doc::plastic::What::Lip | app_doc::plastic::What::Foot)) { w.tool = Some(tool); self.plastic_hover(p, m); return true; }
        if crate::bars::draws(tool.id) && tool.slot == Some(Slot::Stops) {
            let near = w.stop_near(p, tool.step);
            w.tool = Some(tool);
            let next = if near.is_none() { w.stop_at(p, m.alt, None) } else { None };
            if let Some(x) = &mut w.tool { (x.next, x.guides) = next.map_or((None, vec![]), |n| (Some(n.at), n.guide.map(Vec::from).into_iter().collect())); }
            w.moved = true;
            return true;
        }
        if tool.id == "section" { w.tool = Some(tool); return false; }
        if tool.id == "image" && tool.slot.is_none() { let on = tool.base.setting; w.tool = Some(tool); return on; }
        let now = w.under_tool(p, &tool);
        w.tool = Some(tool);
        let same = match (&w.hot, &now) { (None, None) => true, (Some(a), Some(b)) => a.body == b.body && a.face == b.face && a.edge == b.edge && w.same(&a.what, &b.what), _ => false };
        let live = w.tool.as_ref().is_some_and(|t| t.id == "measure");
        w.hot_plane = now.as_ref().and_then(|u| if let Sel::Plane(o) = &u.what { Some(o.clone()) } else { None });
        w.hot = now;
        if !same { w.paint(t, false); }
        !same || live
    }
    /// True if the tool wants the press for itself.
    pub fn tool_down(&mut self, d: &Drag) -> bool {
        let Some(w) = self.work_mut() else { return false };
        if w.sketch.is_some() { return self.sketch_down(d); }
        if w.form.is_some() { return self.form_down(d); }
        let Some(t) = &w.tool else { return false };
        match (t.id, t.step) {
            ("extrude", None) => {
                if w.shape_under(d.at, &w.free_sketches(true)).is_some() { return false; }
                let on = w.under(d.at, false, false).and_then(|u| w.on_of(&u.what)).or_else(|| if w.shown.is_empty() { w.plane_under(d.at) } else { None });
                let Some(on) = on else { return false };
                let Some(f) = w.frame(&on) else { return false };
                let Some((q, _)) = w.on_flat(d.at, &f) else { return false };
                let (a, _) = w.snap(&on, &f, q, d.mods.alt, None);
                if let Some(t) = &mut w.tool { t.drawn = Some(Drawn { on, frame: f, a, b: a }); }
                true
            }
            ("hole" | "stamp", Some(id)) => { let i = w.spot_near(d.at, Some(id)); if let Some(t) = &mut w.tool { t.spot = i; } i.is_some() }
            ("image", Some(_)) => t.slot.is_none() && self.image_down(d),
            (id, Some(_)) if crate::plastic::kind_of(id).is_some() => self.plastic_down(d.at),
            ("curve" | "net", Some(id)) => { let i = w.stop_near(d.at, Some(id)); let had = i.and_then(|i| if let Some(Does::Curve(c)) = w.part.step(id).map(|s| &s.does) { w.stops(c).get(i).copied() } else { None }); if i.is_some() && let Some(t) = &mut w.tool { (t.was, t.spot, t.next, t.hit) = (t.spot, i, None, had); } i.is_some() }
            ("text3d", Some(_)) => { let h = w.text_hold(d.at); if let Some(t) = &mut w.tool { t.spot = h.map(|_| 0); if let Some(h) = h { t.hand = h; } } h.is_some() }
            _ => false,
        }
    }
    pub fn tool_drag(&mut self, d: &Drag) {
        let Some(w) = self.work_mut() else { return };
        if w.sketch.is_some() { self.sketch_drag(d); return; }
        if w.form.is_some() { self.form_drag(d); return; }
        let Some(t) = &w.tool else { return };
        if t.id == "image" { self.image_drag(d); return; }
        if crate::plastic::kind_of(t.id).is_some() { if d.moved { self.plastic_drag(d.at, d.mods.alt); } return; }
        if let Some(q) = t.drawn.clone() {
            let Some((p, _)) = w.on_flat(d.at, &q.frame) else { return };
            let (b, _) = w.snap(&q.on, &q.frame, p, d.mods.alt, None);
            if let Some(t) = &mut w.tool { t.drawn = Some(Drawn { b, ..q }); }
            return;
        }
        let (Some(i), Some(id)) = (t.spot, t.step) else { return };
        if t.id == "text3d" {
            let Some((x, y)) = w.drag_text(d, id) else { return };
            self.change(true, |p| { if let Some(Does::Letters(l)) = p.step_mut(id).map(|s| &mut s.does) { (l.x, l.y) = (whole(x), whole(y)); } Ok(()) }).ok();
            return;
        }
        if crate::bars::draws(t.id) {
            let t_net = t.id == "net";
            if !d.moved { return; }
            let Some(q) = w.stop_at(d.at, d.mods.alt, Some(i)) else { return };
            if let Some(t) = &mut w.tool { t.guides = q.guide.map(Vec::from).into_iter().collect(); }
            if t_net { self.net_drag(id, i, q); return; }
            self.change(true, |p| { if let Some(Does::Curve(c)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = c.stops.get_mut(i) { q.put(s); } Ok(()) }).ok();
            return;
        }
        let Some(h) = w.part.step(id).and_then(|s| crate::forming::places(&s.does)) else { return };
        let Some(f) = w.frame(&h.on) else { return };
        let Some((p, _)) = w.on_flat(d.at, &f) else { return };
        let (q, g) = w.snap(&h.on.clone(), &f, p, d.mods.alt, Some(i));
        if let Some(t) = &mut w.tool { t.guides = g; }
        self.change(true, |p| { if let Some(Does::Hole(Hole { spots, .. }) | Does::Stamp(Stamp { spots, .. })) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = spots.get_mut(i) { *s = Spot { x: whole(q.x), y: whole(q.y) }; } Ok(()) }).ok();
    }
    pub fn tool_up(&mut self, d: &Drag) {
        self.dirty = true;
        let Some(w) = self.work_mut() else { return };
        if w.sketch.is_some() { self.sketch_up(d); return; }
        if w.form.is_some() { self.form_up(d); return; }
        // a click on a point of a curve
        if !d.moved && w.tool.as_ref().is_some_and(|t| crate::bars::draws(t.id)) { self.stop_click(d.at, d.mods); return; }
        let solid = !w.shown.is_empty();
        if w.tool.as_ref().is_some_and(|t| t.id == "image") { self.image_up(d); return; }
        let Some(t) = &mut w.tool else { return };
        t.guides.clear();
        t.hit = None;
        let Some(q) = t.drawn.take() else { self.settle(); return };
        let (c, s) = ((q.a + q.b) * 0.5, Vec2::new((q.b.x - q.a.x).abs(), (q.b.y - q.a.y).abs()));
        let shape = t.shape.clone();
        let mut e = Simple { on: q.on, shape: shape.clone(), result: if solid { Blend::Join } else { Blend::New }, x: whole(q.a.x), y: whole(q.a.y), ..Default::default() };
        // a click without a drag puts one of the usual size there
        let drawn = s.x.max(s.y) >= 0.5;
        match shape {
            Outline::Circle => if drawn { e.d = whole(2.0 * q.a.dist(q.b)); },
            Outline::Rect => if drawn { (e.x, e.y, e.w, e.l) = (whole(c.x), whole(c.y), whole(s.x.max(0.5)), whole(s.y.max(0.5))); },
            Outline::Slot => if drawn { let (l, k) = (s.x.max(s.y).max(1.0), s.x.min(s.y).max(0.5)); (e.x, e.y, e.l, e.d) = (whole(c.x), whole(c.y), whole(l.max(k + 0.5)), whole(k)); },
        }
        self.open_step("extrude", Does::Simple(e), None);
    }

    /// What was being drawn on a face is dropped.
    pub fn tool_stop_draw(&mut self) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.drawn = None; t.guides.clear(); } if self.tool().is_some_and(|t| t.id == "image") { self.image_drop(); } self.settle(); }

    fn drill(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(t) = &w.tool else { return };
        if let Some(i) = w.spot_near(p, t.step) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); } return; }
        let Some(u) = w.under(p, false, false) else { return };
        let Sel::Face(f) = &u.what else { return };
        let on = On::Face(*f);
        let Some(fr) = w.frame(&on) else { self.tell(if t.id == "stamp" { say!("A form needs a flat face of a sheet") } else { say!("A hole needs a flat face") }, None); return };
        let q = fr.to_local(u.at);
        let (q, _) = w.snap(&on, &fr, Vec2::new(q.x, q.y), m.alt, None);
        let spot = Spot { x: whole(q.x), y: whole(q.y) };
        let (stamp, press) = (t.id == "stamp", self.last.stamp.press.clone());
        let thick = w.thick_at(f);
        let same = self.tool_step().and_then(|s| crate::forming::places(&s.does)).is_some_and(|h| h.spots.is_empty() || h.on == on || w.frame(&h.on).is_some_and(|g| g.origin().dist(fr.origin()) < 1e-6 && g.z().dist(fr.z()) < 1e-9));
        // what does not fit goes to the other face, and no broken step is left behind
        let broken = t.step.is_some_and(|id| w.built.as_ref().is_some_and(|b| b.steps.iter().any(|s| s.id == id && matches!(s.is, app_engine::Is::Fails(_)))));
        if t.step.is_some() && same { self.alter_tool(|d| crate::forming::with_places(d, |h| { if h.spots.is_empty() { h.on = on; } h.spots.push(spot); })); }
        else if broken { self.alter_tool(|d| crate::forming::with_places(d, |h| { h.on = on; h.spots = vec![spot]; })); }
        else {
            // another face gets a step of its own, with the same settings
            if t.step.is_some() { self.leave_tool(true); }
            if stamp {
                let mut q = self.last.stamp.clone();
                // the first one gets sizes that suit the sheet
                if q == (Stamp { press, ..Stamp::default() }) && let Some(t) = thick { crate::forming::usual(&mut q, t); }
                self.open_step("stamp", Does::Stamp(Stamp { on, spots: vec![spot], ..q }), Some(Slot::Spots));
            } else {
                let hole = Hole { on, spots: vec![spot], ..self.last.hole.clone() };
                self.open_step("hole", Does::Hole(hole), Some(Slot::Spots));
            }
        }
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.ghost = None; t.guides.clear(); }
    }

    // ---- the view cut open ----
    fn open_cut(&mut self) {
        let Some(w) = self.work_mut() else { return };
        if !w.cut.open { w.lay_cut(1); }
        w.show_cut();
    }
    /// Another direction for the cut, through the middle again.
    pub fn cut_across(&mut self, axis: usize) { let Some(w) = self.work_mut() else { return }; w.lay_cut(axis); w.show_cut(); self.dirty = true; }
    /// Takes the other half away and goes round to that side, so the cut face stays in view.
    pub fn cut_other_side(&mut self) {
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        w.cut.flip = !w.cut.flip;
        w.show_cut();
        let (cam, d) = (w.flight_end(), w.cut.cut().n);
        let from = Vec3::new(cam.pitch.cos() * cam.yaw.cos(), cam.pitch.cos() * cam.yaw.sin(), cam.pitch.sin());
        if from.dot(d) < 0.0 {
            let to = from - d * (2.0 * from.dot(d));
            let to = w.best(to.y.atan2(to.x), to.z.clamp(-1.0, 1.0).asin(), cam.fov);
            w.fly(to, now, ms);
        }
        self.dirty = true;
    }
    pub fn set_cut(&mut self, f: impl FnOnce(&mut Cutting, kern_math::Aabb3)) { let Some(w) = self.work_mut() else { return }; let b = w.bounds(); f(&mut w.cut, b); w.show_cut(); self.dirty = true; }
    pub fn own_info(&self, k: &str) -> Option<Info> {
        if k.starts_with("pic ") { return self.pic_info(k); }
        if k.starts_with("form ") { return self.form_info(k); }
        if k.starts_with("paper ") { return self.paper_info(k); }
        if k.starts_with("mat ") { return self.stock_info(k); }
        if k.starts_with("base ") { return self.image_info(k); }
        if k.starts_with("norm ") { return self.norms_info(k); }
        if k.starts_with("gear ") { return self.gears_info(k); }
        if k.starts_with("cut ") { return self.cuts_info(k); }
        if k.starts_with("flat ") { return self.flat_info(k); }
        if k.starts_with("print ") { return self.print_info(k); }
        if k.starts_with("cloth ") { return self.cloth_info(k); }
        if k.starts_with("mill ") { return self.mill_info(k); }
        if k.starts_with("nest ") { return self.nest_info(k); }
        if k.starts_with("bar ") { return self.bar_info(k); }
        let w = self.work()?;
        let b = w.bounds();
        let l = &self.last.letters;
        let long = |n: &Num, min: f64, name: Said| Some(Info { value: w.vals.num(n).unwrap_or(0.0), sign: "", kind: Kind::Length, min, max: 10000.0, sum: None, drives: None, name: name.into() });
        match k {
            "tall" => long(&l.tall, 0.1, say!("Letter height")),
            "deep" => long(&l.h, 0.0, if l.result == Blend::Cut { say!("Depth") } else { say!("Height") }),
            // the hole that the next click makes
            "hole d" | "hole seat" | "hole deep" | "hole h" | "hole taper" => {
                let h = &self.last.hole;
                let (k, n) = match k { "hole d" => ("d", &h.d), "hole seat" => ("seat", &h.seat), "hole deep" => ("deep", &h.deep), "hole taper" => ("taper", h.taper.as_ref()?), _ => ("h", h.h.as_ref()?) };
                let (name, sign, kind) = app_doc::Step { does: Does::Hole(h.clone()), ..Default::default() }.about(Key::new(k));
                Some(Info { value: w.vals.num(n).unwrap_or(0.0), sign, kind, min: if k == "taper" { 0.01 } else { 0.0 }, max: if k == "taper" { 150.0 } else { 10000.0 }, sum: None, drives: None, name: name.into() })
            }
            "cut" => { let (lo, hi) = [(b.min.x, b.max.x), (b.min.y, b.max.y), (b.min.z, b.max.z)][w.cut.axis]; Some(Info { value: w.cut.at, sign: "", kind: Kind::Length, min: lo.floor(), max: hi.ceil(), sum: None, drives: None, name: say!("Position") }) }
            _ => None,
        }
    }
    pub fn own_set(&mut self, k: &str, v: f64) {
        if k.starts_with("bar ") { self.bar_set(k, v); return; }
        if k.starts_with("pic ") { self.pic_number(k, v); return; }
        if k.starts_with("form ") { self.form_number(k, v); return; }
        if k.starts_with("paper ") { self.paper_number(k, v); return; }
        if k.starts_with("mat ") { self.stock_number(k, v); return; }
        if k.starts_with("base ") { self.image_number(k, v); return; }
        if k.starts_with("norm ") { self.norms_number(k, v); return; }
        if k.starts_with("gear ") { self.gears_number(k, v); return; }
        if k.starts_with("cut ") { self.cuts_number(k, v); return; }
        if k.starts_with("flat ") { self.flat_number(k, v); return; }
        if k.starts_with("print ") { self.print_number(k, v); return; }
        if k.starts_with("cloth ") { self.cloth_number(k, v); return; }
        if k.starts_with("mill ") { self.mill_number(k, v); return; }
        if k.starts_with("nest ") { self.nest_number(k, v); return; }
        match k { "cut" => self.set_cut(|c, _| c.at = v), "tall" => self.write(|l| l.tall = whole(v)), "deep" => self.write(|l| l.h = whole(v)),
            "hole d" => self.last.hole.d = whole(v), "hole seat" => self.last.hole.seat = whole(v), "hole deep" => self.last.hole.deep = whole(v), "hole h" => self.last.hole.h = Some(whole(v)), "hole taper" => self.last.hole.taper = Some(whole(v)), _ => {}
        }
        self.dirty = true;
    }

    /// After a complete build came back: whether what would help really does is tried out next to the window.
    pub fn after_build(&mut self) {
        self.read_images();
        let Some(w) = self.work_mut() else { return };
        if w.cut.open { w.show_cut(); }
        if w.quick { return; }
        let (no, id) = (w.no, w.id);
        // a part that is seen for the first time shows how it was made
        if std::mem::take(&mut self.debut) && !self.calm() { self.play(2600.0); }
        let Some(w) = self.work_mut() else { return };
        if w.mends_of == no { return; }
        w.mends_of = no;
        w.mends.clear();
        let Some(b) = w.built.clone() else { return };
        let bad: Vec<(u32, Vec<app_engine::Fix>)> = b.steps.iter().filter_map(|s| match &s.is { app_engine::Is::Fails(f) if !f.fixes.is_empty() => Some((s.id, f.fixes.clone())), _ => None }).collect();
        if bad.is_empty() { return; }
        let (part, upto) = (w.part.clone(), w.upto());
        self.worker.later(move |engine| {
            let how = app_engine::Order { upto, ..Default::default() };
            let good: Vec<(u32, Vec<app_engine::Fix>)> = bad.into_iter().map(|(id, l)| (id, l.into_iter().filter(|f| engine.helps(&part, id, f, &how)).collect())).collect();
            move |a: &mut App| if let Some(w) = a.works.iter_mut().find(|w| w.id == id && w.no == no) { w.mends = good.into_iter().collect(); }
        });
    }
    pub fn mend(&mut self, f: &app_engine::Fix) {
        let f = f.clone();
        let r = if self.work().is_some_and(|w| w.holds()) { self.change(false, |p| f.apply(p)) } else { self.edit(|p| f.apply(p)) };
        if let Err(e) = r { self.tell(&e, None); }
    }
}

impl Work {
    /// While a step is changed, those after it wait. Behind an open sketch the finished part shows.
    pub fn upto(&self) -> Option<usize> { if let Some(s) = &self.form { return self.part.index(s.step); } let id = self.tool.as_ref().and_then(|t| t.step)?; self.part.index(id).map(|i| i + 1) }

    /// A hole of the open step near the pointer.
    fn spot_near(&self, p: Pt, step: Option<u32>) -> Option<usize> {
        let h = &crate::forming::places(&self.part.step(step?)?.does)?;
        if h.of != 0 { return None; }
        (0..h.spots.len()).filter_map(|i| { let q = self.seen_at(self.spot_at(h, i)?); let d = (q - p).len(); (d < 11.0).then_some((d, i)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// The line a new turned shape goes around: a helper line of the sketch if it has one, else its upright axis.
    /// A rib from this sketch, grown to the side where the part is. Lines that branch or close grow away from the sketch.
    fn rib_for(&self, of: u32, e: Rib) -> Rib {
        use app_doc::app_sketch::rib::beside;
        let lines = self.lines_of(of, &[], &[]);
        let Some(f) = self.built.as_ref().and_then(|b| b.flats.get(&of)).map(|f| f.frame) else { return Rib { of, ..e } };
        let up = |p: app_doc::app_sketch::Point2, z: f64| f.to_world(Vec3::new(p.x, p.y, z));
        let step = self.tool.as_ref().and_then(|t| t.step);
        let part: Vec<_> = if step.is_some() && !self.before.is_empty() { &self.before } else { &self.shown }.iter().map(|s| &s.seen.mesh).collect();
        let hits = |l: Vec<(Vec3, Vec3)>| l.iter().filter(|(o, d)| part.iter().any(|m| m.ray(Ray { o: *o, d: *d }, None).is_some())).count();
        let on = beside(&lines, true, 0.0);
        let sides = [true, false].map(|left| hits(on.iter().zip(beside(&lines, left, 1.0)).map(|(a, b)| (up(*a, 0.0), up(b, 0.0) - up(*a, 0.0))).collect()));
        let ends = [-1.0, 1.0].map(|z| hits(on.iter().map(|p| (up(*p, z * 1e-3), f.z() * z)).collect()));
        let row = app_engine::shape::rows(&lines);
        // each line of one open row begins where the last one ends
        let open = row.as_ref().is_some_and(|r| !r.is_empty() && r.windows(2).all(|w| w[0].1.end().dist(w[1].1.start()) < 1e-6) && r[0].1.start().dist(r[r.len() - 1].1.end()) > 1e-6);
        let along = open && (sides[0] != sides[1] || ends[0].max(ends[1]) < on.len() / 2);
        // the engine lets each row run the way that `rows` turns it
        let left = row.map_or(sides, |r| { let on = beside(&r, true, 0.0); [true, false].map(|left| hits(on.iter().zip(beside(&r, left, 1.0)).map(|(a, b)| (up(*a, 0.0), up(b, 0.0) - up(*a, 0.0))).collect())) });
        Rib { of, lines: vec![], grows: if along { Grows::Along } else { Grows::Down }, flip: if along { left[1] > left[0] } else { ends[1] > ends[0] }, ..e }
    }
    fn axis_in(&self, of: u32) -> Axis {
        let l = self.part.step(of).and_then(|s| s.sketch()).and_then(|k| k.entities().iter().find(|e| e.help && k.piece(e.id).is_some_and(|p| p.is_line())).map(|e| e.id.number()));
        Axis::Line((of, l.unwrap_or(EntityId::Y.number())))
    }
}

/// Whether a step follows lines and not shapes.
pub fn is_thin(d: &Does) -> bool { matches!(d, Does::Rib(_)) || filled(d) != Filled::Solid }
/// What becomes of what is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filled { Solid, /** It gets a wall along its lines. */ Wall, /** Its lines leave a surface without thickness. */ Skin }
pub fn filled(d: &Does) -> Filled {
    match d {
        Does::Extrude(Extrude { result: Blend::Skin, .. }) | Does::Revolve(Revolve { result: Blend::Skin, .. }) | Does::Sweep(Sweep { result: Blend::Skin, .. }) | Does::Loft(Loft { result: Blend::Skin, .. }) => Filled::Skin,
        Does::Extrude(Extrude { thin: Some(_), .. }) | Does::Revolve(Revolve { thin: Some(_), .. }) => Filled::Wall,
        _ => Filled::Solid,
    }
}
/// The lines that a step follows in the sketch `id`.
pub fn follows(d: &Does, id: u32) -> Option<(&[Region], &[u32])> {
    let (of, shapes, lines): (u32, &[Region], &[u32]) = match d {
        Does::Meet(e) => { let p = if e.a.of == id { &e.a } else { &e.b }; (p.of, &[], &p.lines) }
        Does::Rib(e) => (e.of, &[], &e.lines),
        Does::Score(e) => (e.of, &[], &e.lines),
        Does::Extrude(Extrude { of, shapes, lines, .. }) | Does::Revolve(Revolve { of, shapes, lines, .. }) if is_thin(d) => (*of, shapes, lines),
        Does::Sweep(e) if e.result == Blend::Skin && e.wire.is_none() => (e.of, &e.shapes, &[]),
        _ => return None,
    };
    (of != 0 && of == id).then_some((shapes, lines))
}

/// The field that waits next: one that is still empty comes first.
pub fn next_slot(d: &Does, now: Option<Slot>) -> Option<Slot> {
    let empty = |s: &Slot| match (s, d) {
        (s, Does::Plane(p)) if p.how == Lies::Square => p.at.is_empty() && *s == (if now.is_none() { Slot::Line } else { Slot::Points }),
        (s, Does::Plane(_) | Does::Axle(_) | Does::Point(_)) => crate::helpers::lacks(*s, d),
        (Slot::Shapes | Slot::Drawing, Does::Plate(e)) => e.of == 0, (Slot::Folds, Does::Fold(e)) => e.of == 0, (Slot::Fixed, Does::Convert(e)) => e.face.is_none(), (Slot::From, Does::Morph(e)) => e.from == 0, (Slot::By, Does::Morph(e)) => e.to == 0, (Slot::Edges, Does::Convert(e)) => e.face.is_some(),
        (Slot::Shapes, Does::Extrude(e)) => e.of == 0, (Slot::Shapes, Does::Rib(e)) => e.of == 0, (Slot::Shapes, Does::Revolve(e)) => e.of == 0, (Slot::Shapes, Does::Sweep(e)) => e.of == 0 && e.wire.is_none(), (Slot::Stops, Does::Curve(_)) => now == Some(Slot::On), (Slot::Way, Does::Sweep(e)) => e.along == 0 && e.edges.is_empty(),
        (Slot::Drawing, Does::Project(e)) => e.of == 0, (Slot::Through, Does::Loft(_)) => blank(d), (Slot::Through, Does::Net(_)) => blank(d), (Slot::From, Does::Span(e)) => e.a.is_empty(), (Slot::By, Does::Span(e)) => e.b.is_empty(), (Slot::Edges, Does::Match(e)) => e.edges.is_empty(), (Slot::By, Does::Match(e)) => e.to.is_empty(), (Slot::To, Does::Combine(e)) => e.to.is_empty(), (Slot::With, Does::Combine(e)) => e.with.is_empty(), (Slot::Faces, Does::Swap(e)) => e.faces.is_empty(), (Slot::By, Does::Swap(e)) => e.by.is_none(), (Slot::From, Does::Meet(e)) => e.a.is_empty(), (Slot::By, Does::Meet(e)) => e.b.is_empty(), (Slot::From, Does::Bridge(e)) => e.a.is_empty(), (Slot::By, Does::Bridge(e)) => e.b.is_empty(), (Slot::Faces, Does::Score(e)) => e.faces.is_empty(), (Slot::By, Does::Score(e)) => e.of == 0 && e.by.is_none() && e.with.is_none(), _ => false,
    };
    let all = slots(d);
    all.iter().copied().find(empty).or(now).or(match d { Does::Revolve(_) => Some(Slot::Line), Does::Combine(_) => Some(Slot::With), Does::Split(_) => Some(Slot::By), _ => all.first().copied() })
}

/// What the open tool waits for. A wall takes lines where a solid takes shapes.
pub fn waits(w: &Work, t: &Tool) -> Said { asks(w, t, t.slot) }
/// What a field of the open tool asks for, in the words of that tool.
pub fn asks(w: &Work, t: &Tool, s: Option<Slot>) -> Said { if let Some(say) = crate::bars::asks(t.id, s).or_else(|| crate::wood::asks(t.id)) { Said::known(say) } else if let Some(x) = crate::smooth::asks(t.id, s).or_else(|| crate::forming::asks(t.id, s)) { Said::known(x) } else if t.id == "hole" && s == Some(Slot::Drawing) { if t.step.and_then(|id| w.part.step(id)).is_some_and(|s| matches!(&s.does, Does::Hole(h) if h.of != 0)) { say!("Click a point to leave it out or to take it back") } else { say!("Click a sketch with points in it") } } else if t.id == "plane" && s == Some(Slot::Line) { say!("Click an edge or a line, where the plane should cross it") } else if matches!((t.id, s), ("plane", Some(Slot::By)) | ("axis", Some(Slot::From | Slot::By)) | ("point", Some(Slot::From))) { say!("Click a plane or a flat face") } else if s == Some(Slot::Shapes) && t.id == "rib" { say!("Click the lines that become ribs") } else if t.id == "erase" { say!("Click the faces that should go") }  else if let Some(k) = crate::plastic::kind_of(t.id) { crate::plastic::asks(&k) } else if t.id == "bridge" { say!("Click a line, an edge or a curve near its end") } else if t.id == "push" { say!("Click the faces that should move") } else if t.id == "thicken" { say!("Click the surfaces that get a thickness") } else if t.id == "tomesh" { say!("Click the bodies that become meshes") } else if matches!(t.id, "mend" | "fewer" | "calm" | "unmesh") { say!("Click a mesh") } else if t.id == "sew" { say!("Click the surfaces that meet") } else if t.id == "patch" { say!("Click an edge of the opening, or a surface for all of its openings") } else if t.id == "ruled" && s != Some(Slot::Dir) { say!("Click edges, a face for all around it, or a surface") } else if t.id == "ruled" { say!("Click a flat face, a plane or a straight edge") } else if t.id == "extend" { say!("Click open edges, or a surface for all of its edges") } else if t.id == "sheet" && s == Some(Slot::Faces) { say!("Click the faces to copy") } else if matches!(s, Some(Slot::Shapes | Slot::Through)) && t.step.and_then(|id| w.part.step(id)).is_some_and(|s| filled(&s.does) == Filled::Skin) { if s == Some(Slot::Through) { say!("Click the lines, one after the other") } else { say!("Click the lines that leave a surface") } } else if t.id == "swap" { if s == Some(Slot::By) { say!("Click the new face or a plane") } else { say!("Click the face that should give way") } } else if t.id == "meet" { if s == Some(Slot::By) { say!("Click what it meets: a line of a sketch, a face or a plane") } else { say!("Click a line of a sketch, a face or a plane") } } else if t.id == "score" { if s == Some(Slot::By) { say!("Click a line of a sketch, a plane, a face or a surface") } else { say!("Click the faces to divide") } } else if s == Some(Slot::Shapes) && t.step.and_then(|id| w.part.step(id)).is_some_and(|s| is_thin(&s.does)) { say!("Click the lines that get a wall") } else { wants(s) } }
/// What a field waits for.
pub fn wants(s: Option<Slot>) -> Said {
    match s {
        Some(Slot::Points) => say!("Click a corner, a round edge for its middle, or a point"), Some(Slot::Touch) => say!("Click a round face"), Some(Slot::Folds) => say!("Click the line to bend along"), Some(Slot::Drawing) => say!("Click a sketch"), Some(Slot::Shapes) => say!("Click a closed shape of a sketch"), Some(Slot::Line) => say!("Click a line, an edge or a round face"), Some(Slot::Way) => say!("Click the line or the edge to go along"), Some(Slot::Through) => say!("Click the sketches, one after the other"),
        Some(Slot::Edges) => say!("Click edges, or a face for all of its edges"), Some(Slot::Open) => say!("Click the faces that should be open"), Some(Slot::Faces) => say!("Click the faces"), Some(Slot::Rounds) => say!("Click a bore or a shaft"), Some(Slot::Fixed) => say!("Click the plane or the flat face that stays as it is"),
        Some(Slot::What) => say!("Click a shape, a hole or a body to repeat"), Some(Slot::Dir | Slot::Dir2) => say!("Click an edge or a round face"), Some(Slot::About) => say!("Click a plane or a flat face"),
        Some(Slot::To) => say!("Click the body to keep"), Some(Slot::With) => say!("Click what to join or take away"), Some(Slot::Bodies) => say!("Click a body"), Some(Slot::By) => say!("Click a plane, a face or a surface to cut with"), Some(Slot::From) => say!("Click a plane or a flat face to begin at"),
        Some(Slot::On) => say!("Click a plane or a flat face to stand on"), Some(Slot::Until) => say!("Click the face it goes up to"), Some(Slot::Spots) => say!("Click where the hole should be"), Some(Slot::Stops) => say!("Click where the curve goes"), Some(Slot::Write) => say!("Click a flat or a round face to write on"), Some(Slot::Second) => say!("Point at the second one"), None => say!("Click a face or an edge"),
    }
}

/// An arrow on the stage that changes a number.
#[derive(Clone, Debug)]
pub struct Grip { pub n: N, /** Where the arrow stands now. */ pub at: Vec3, pub dir: Vec3, /** How much the number changes for one millimetre. */ pub gain: f64, pub cut: bool, /** Below zero it turns round: up joins, down cuts. */ pub turns: bool, /** Where its scale begins. */ pub zero: Option<Vec3>, pub place: u64 }

pub fn grip(n: N, at: Vec3, dir: Vec3, gain: f64, zero: Option<Vec3>) -> Grip { let place = crate::num::place("grip", &n); Grip { n, at, dir, gain, cut: false, turns: false, zero, place } }

pub fn grips(a: &App) -> Vec<Grip> {
    let Some(w) = a.work() else { return vec![] };
    if w.drawing() || w.flight.is_some() { return vec![]; }
    let val = |id: u32, k: &'static str| { let n = crate::num::doc(id, Key::new(k)); a.info(&n).map(|i| (n, i.value)) };
    if let Some(t) = &w.tool {
        if t.id == "section" && w.cut.open && !w.bounds().is_empty() { return vec![grip(N::Own("cut"), w.cut_frame().1, w.cut.dir(), 1.0, None)]; }
        let Some(id) = t.step else { return vec![] };
        let Some(s) = w.part.step(id) else { return vec![] };
        let one = |g: Option<Grip>| g.into_iter().collect::<Vec<_>>();
        // a height grows out of its shape, and turns into a cut when it is pushed the other way
        let down = s.does.down();
        let high = |f: Frame, c: Vec2, to: &To| -> Option<Grip> {
            if !matches!(to, To::Far | To::Both | To::Two(_)) { return None; }
            let (n, h) = val(id, "h")?;
            let (base, dir) = (f.to_world(Vec3::new(c.x, c.y, 0.0)), if down { -f.z() } else { f.z() });
            let far = if matches!(to, To::Both) { 0.5 } else { 1.0 };
            Some(Grip { cut: s.cuts(), turns: !t.edit, ..grip(n, base + dir * (h * far), dir, 1.0 / far, Some(base)) })
        };
        return match &s.does {
            Does::Extrude(e) => one(w.built.as_ref().and_then(|b| b.flats.get(&e.of)).and_then(|f| {
                let p = if is_thin(&s.does) { w.lines_of(e.of, &e.shapes, &e.lines).first()?.1.at(0.5).0 } else { app_engine::shape::chosen(&f.plan.regions, &e.shapes).unwrap_or_default().first()?.point_inside() };
                let off = w.vals.num(&e.start).unwrap_or(0.0) * if down { -1.0 } else { 1.0 };
                high(f.frame.with_origin(f.frame.origin() + f.frame.z() * off), Vec2::new(p.x, p.y), &e.to)
            })),
            Does::Simple(e) => one(w.frame(&e.on).and_then(|f| high(f, Vec2::new(w.vals.num(&e.x).ok()?, w.vals.num(&e.y).ok()?), &e.to))),
            Does::Solid(e) if e.shape == Round3::Cone => one(w.frame(&e.on).and_then(|f| { let (n, h) = val(id, "h")?; let v = |x: &Num| w.vals.num(x).unwrap_or(0.0); let b = f.to_world(Vec3::new(v(&e.x), v(&e.y), v(&e.z))); Some(grip(n, b + f.z() * h, f.z(), 1.0, Some(b))) })),
            // one arrow for each radius, and for the picked place one along the edge
            Does::Round(q @ Round { vary: Some(v), .. }) => {
                let l = w.runs(&q.at);
                let Some(c) = l.last() else { return vec![] };
                let info = |k: Key| { let n = crate::num::doc(id, k); a.info(&n).map(|i| (n, i.value)) };
                let mut out = vec![];
                let mut wide = |k: Key, x: f64| if let (Some((n, r)), Some(s)) = (info(k), c.at(x)) { out.push(grip(n, s.at + s.out * r, s.out, 1.0, Some(s.at))); };
                wide(Key::new("r"), 0.0);
                if !c.closed { wide(Key::new("r2"), 1.0); }
                let places: Vec<f64> = v.by.iter().map(|b| (w.vals.num(&b.at).unwrap_or(50.0) / 100.0).clamp(0.0, 1.0)).collect();
                for (i, x) in places.iter().enumerate() { wide(Key("wide", i as u32), *x); }
                if let Some(i) = t.spot.or((v.by.len() == 1).then_some(0)) && let Some((n, _)) = info(Key("at", i as u32)) && let Some(s) = places.get(i).and_then(|x| c.at(*x)) { out.push(grip(n, s.at, s.along, 100.0 / c.len.max(1e-6), None)); }
                out
            }
            Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => one(at.iter().rev().find_map(|p| if let Pick::Edge(e) = p { Some(*e) } else { None }).and_then(|e| {
                let (p, d) = w.outward(&e)?;
                let (n, r) = val(id, "r")?;
                Some(grip(n, p + d * r, d, 1.0, Some(p)))
            })),
            Does::Shell(e) => one(e.open.last().and_then(|f| w.face_before(f)).and_then(|(p, d)| { let (n, v) = val(id, "t")?; Some(grip(n, p - d * v, -d, 1.0, Some(p))) })),
            // the end of a side, the one that is seen best
            Does::Flange(_) => one({ let eye = w.eye().at; w.shown.iter().flat_map(|s| s.solid.faces.iter().zip(&s.seen.faces)).filter(|(f, _)| f.step == id && f.side == Side::Wall(3)).max_by(|a, b| (b.1.spot.dist(eye)).total_cmp(&a.1.spot.dist(eye))).and_then(|(_, q)| { let (n, h) = val(id, "h")?; Some(grip(n, q.spot, q.out, 1.0, Some(q.spot - q.out * h))) }) }),
            Does::Hole(h) if h.h.is_some() => one(w.drilled(h).and_then(|(f, l)| { let p = *l.get(t.spot.unwrap_or(0).min(l.len().saturating_sub(1)))?; let (n, v) = val(id, "h")?; Some(Grip { cut: true, ..grip(n, p - f.z() * v, -f.z(), 1.0, Some(p)) }) })),
            // the letters grow and shrink about their middle
            Does::Letters(_) => one(w.writing_of(id).and_then(|(_, q)| { let (lo, hi) = q.size()?; let (n, _) = val(id, "tall")?; let y = app_engine::letters::base(q.rows, 0, q.tall) + q.tall; let f = q.place(Vec2::new((lo.x + hi.x) * 0.5, y))?; Some(grip(n, f.origin(), f.y(), q.tall / y, None)) })),
            Does::Point(e) if e.how == Mark::Off => {
                let Some(now) = w.built.as_ref().and_then(|b| b.dots.get(&id)).copied() else { return vec![] };
                [("x", Vec3::X), ("y", Vec3::Y), ("z", Vec3::Z)].into_iter().filter_map(|(k, d)| { let (n, _) = val(id, k)?; Some(grip(n, now, d, 1.0, None)) }).collect()
            }
            Does::Plane(e) if e.how == Lies::Off => one(w.frame(&e.from).and_then(|f| { let c = w.plane_middle(&On::Plane(id), &f); let b = f.to_world(Vec3::new(c.x, c.y, 0.0)); let (n, v) = val(id, "d")?; Some(grip(n, b + f.z() * v, f.z(), 1.0, Some(b))) })),
            Does::Extend(e) => one(e.edges.last().and_then(|e| w.rim_of(e)).or_else(|| w.rims(e).first().copied()).and_then(|(b, i)| { let (p, d) = w.before[b].beyond(i)?; let (n, v) = val(id, "d")?; Some(grip(n, p + d * v, d, 1.0, Some(p))) })),
            Does::Ruled(e) => one(e.edges.last().and_then(|e| w.was(e)).or_else(|| w.before.iter().position(|b| e.bodies.contains(&b.solid.id)).and_then(|n| Some((n, (0..w.before[n].seen.mesh.edges.len()).find(|i| w.before[n].is_rim(*i))?)))).and_then(|(b, i)| { let (n, v) = val(id, "d")?; let (p, d) = w.ruling(id, &w.before[b], i, v)?; Some(grip(n, p + d * v, d, 1.0, Some(p))) })),
            Does::Sheet(e) => one(e.faces.last().and_then(|f| w.face_before(f)).or_else(|| { let f = w.built.as_ref()?.flats.get(&e.of)?; let p = app_engine::shape::chosen(&f.plan.regions, &e.shapes)?.first()?.point_inside(); Some((f.frame.to_world(Vec3::new(p.x, p.y, 0.0)), f.frame.z())) }).and_then(|(p, d)| { let (n, v) = val(id, "d")?; Some(grip(n, p + d * v, d, 1.0, Some(p))) })),
            Does::Push(e) => one(e.faces.last().and_then(|f| w.face_before(f)).and_then(|(p, d)| { let (n, v) = val(id, "d")?; Some(Grip { cut: v < 0.0, ..grip(n, p + d * v, d, 1.0, Some(p)) }) })),
            Does::Curve(e) => w.curve_grips(id, e, t.spot).into_iter().filter_map(|(k, at, dir, gain, zero)| { let n = N::Doc(app_doc::At::Step(id, k)); a.info(&n)?; Some(grip(n, at, dir, gain, zero)) }).collect(),
            Does::Flex(q) => crate::flexing::grips(w, id, q, |k| val(id, k)),
            Does::Move(e) => {
                let Some(c) = w.before.iter().filter(|s| e.bodies.contains(&s.solid.id)).map(|s| s.seen.mesh.bounds.center()).next() else { return vec![] };
                let v = |x: &Num| w.vals.num(x).unwrap_or(0.0);
                let now = c + Vec3::new(v(&e.x), v(&e.y), v(&e.z));
                [("x", Vec3::X), ("y", Vec3::Y), ("z", Vec3::Z)].into_iter().filter_map(|(k, d)| { let (n, _) = val(id, k)?; Some(grip(n, now, d, 1.0, None)) }).collect()
            }
            _ => vec![],
        };
    }
    let Some(Picked { what, at }) = w.one() else { return vec![] };
    let Sel::Face(f) = what else { return vec![] };
    let Some((p, d, q)) = crate::about::arrow(w, f, *at) else { return vec![] };
    let cut = w.part.step(f.step).is_some_and(|s| s.cuts());
    let v = a.info(&q.n).map_or(0.0, |i| i.value);
    vec![Grip { cut, ..grip(q.n, p, d, q.gain, (q.gain.abs() == 1.0).then(|| p - d * (v / q.gain))) }]
}

impl Work {
    /// A face by its name in some bodies: the one that is nearest to where it was.
    fn face_in<'a>(l: &'a [Shown], f: &Face) -> Option<(&'a Shown, usize)> { l.iter().flat_map(|s| s.solid.faces.iter().enumerate().filter(|(_, g)| *g == f).map(move |(i, g)| (s, i, vec(g.near).dist(vec(f.near))))).min_by(|a, b| a.2.total_cmp(&b.2)).map(|x| (x.0, x.1)) }
    /// A face as it was before the step in hand, which may have cut into it.
    pub fn face_was(&self, f: &Face) -> Option<(&Shown, usize)> { Self::face_in(&self.before, f).or_else(|| Self::face_in(&self.shown, f)) }
    /// The middle of a face as it was before the step in hand, and its direction.
    pub fn face_before(&self, f: &Face) -> Option<(Vec3, Vec3)> { let (s, i) = Self::face_in(&self.before, f)?; let q = &s.seen.faces[i]; Some((q.spot, q.out)) }
    /// The middle of an edge as it was before the step in hand, and the way out of the material there.
    fn outward(&self, e: &Edge) -> Option<(Vec3, Vec3)> {
        for s in &self.before {
            let Ok(all) = s.solid.body.edges() else { continue };
            for (i, q) in all.iter().enumerate() {
                let (Some(a), Some(b)) = (s.solid.faces.get(q.faces[0]), s.solid.faces.get(q.faces[1])) else { continue };
                if !(*a == e.a && *b == e.b || *a == e.b && *b == e.a) || q.mid.dist(vec(e.near)) > 2.0 { continue; }
                let line = &s.seen.mesh.edges.get(i)?.pts;
                let p = line.get(line.len() / 2).copied().map_or(q.mid, |m| if line.len() > 2 { m } else { (line[0] + line[line.len() - 1]) * 0.5 });
                let n = |k: usize| self.normal_at(s, q.faces[k], p);
                let d = (n(0) + n(1)).normalized().unwrap_or(Vec3::Z);
                return Some((p, d));
            }
        }
        None
    }
    fn normal_at(&self, s: &crate::worker::Shown, face: usize, p: Vec3) -> Vec3 {
        use kern_occt::show::Sits;
        let f = &s.seen.faces[face];
        match f.sits { Sits::Plane { n, .. } => n, Sits::Cylinder { o, axis, .. } => { let q = p - o; let u = (q - axis * q.dot(axis)).normalized().unwrap_or(f.out); if f.hollow { -u } else { u } } _ => f.out }
    }
    /// The lines of the picked edges as they were before the step in hand.
    pub fn picked_lines(&self) -> Vec<Vec<Vec3>> {
        let Some(s) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)) else { return vec![] };
        if let Does::Extend(q) = &s.does { return self.rims(q).into_iter().filter_map(|(b, j)| self.before[b].seen.mesh.edges.get(j).map(|e| e.pts.clone())).collect(); }
        if let Some(l) = self.rail_lines(&s.does) { return l; }
        if let Does::Patch(Patch { edges, bodies, .. }) | Does::Ruled(Ruled { edges, bodies, .. }) = &s.does {
            let mut v: Vec<(usize, usize)> = edges.iter().filter_map(|e| self.was(e)).collect();
            for (n, b) in self.before.iter().enumerate() { if bodies.contains(&b.solid.id) { v.extend((0..b.seen.mesh.edges.len()).filter(|i| b.is_rim(*i)).map(|i| (n, i))); } }
            return v.into_iter().filter_map(|(b, j)| self.before[b].seen.mesh.edges.get(j).map(|e| e.pts.clone())).collect();
        }
        if let Does::Round(Round { at, ends: true, smooth: false, vary: None, .. }) | Does::Chamfer(Chamfer { at, ends: true, .. }) = &s.does { return self.chosen_edges(at, false).into_iter().filter_map(|(b, j)| self.before[b].seen.mesh.edges.get(j).map(|e| e.pts.clone())).collect(); }
        let at: Vec<Pick> = match &s.does { Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => at.clone(), Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. }) => edges.iter().map(|e| Pick::Edge(*e)).collect(), _ => return vec![] };
        self.picked_edges(&at).into_iter().filter_map(|(b, j)| self.before[b].seen.mesh.edges.get(j).map(|e| e.pts.clone())).collect()
    }
    /// Whether a strip stands on edges between two faces, and whether on open ones of a surface.
    pub fn stands_on(&self, q: &Ruled) -> (bool, bool) {
        let v: Vec<bool> = q.edges.iter().filter_map(|e| self.was(e)).map(|(b, i)| self.before[b].is_rim(i)).collect();
        (v.contains(&false), v.contains(&true) || !q.bodies.is_empty())
    }
    /// The middle of an edge that a strip stands on, and the way the strip goes there: to the point of its far side that is as far off as it is long.
    fn ruling(&self, id: u32, of: &Shown, i: usize, d: f64) -> Option<(Vec3, Vec3)> {
        let line = &of.seen.mesh.edges.get(i)?.pts;
        let m = if line.len() == 2 { (line[0] + line[1]) * 0.5 } else { line[line.len() / 2] };
        let near = |l: &[Vec3]| l.windows(2).map(|w| { let v = w[1] - w[0]; w[0] + v * ((m - w[0]).dot(v) / v.dot(v).max(1e-12)).clamp(0.0, 1.0) }).min_by(|a, b| a.dist(m).total_cmp(&b.dist(m)));
        let far = |own: bool| self.shown.iter().flat_map(|s| {
            let edges = s.solid.body.edges().unwrap_or_default();
            s.seen.mesh.edges.iter().enumerate().filter(move |(i, _)| if own { edges.get(*i).is_some_and(|e| s.solid.faces.get(e.faces[0]).is_some_and(|f| f.step == id) || s.solid.faces.get(e.faces[1]).is_some_and(|f| f.step == id)) } else { s.is_rim(*i) }).map(|e| &e.1.pts)
        }).filter_map(|l| near(l)).min_by(|a, b| (a.dist(m) - d).abs().total_cmp(&(b.dist(m) - d).abs())).filter(|p| (p.dist(m) - d).abs() < 0.2 * d);
        // A strip that goes straight on from its surface is one face with it, and has none of its own.
        let p = far(true).or_else(|| far(false))?;
        Some((m, (p - m).normalized()?))
    }
    /// An edge that a step names, as it was before the step in hand.
    pub fn was(&self, e: &Edge) -> Option<(usize, usize)> {
        self.nearest(e.near, self.before.iter().enumerate().flat_map(|(b, s)| {
            let names = &s.solid.faces;
            s.solid.body.edges().unwrap_or_default().iter().enumerate().filter(move |(_, q)| { let (Some(a), Some(b)) = (names.get(q.faces[0]), names.get(q.faces[1])) else { return false }; (*a == e.a && *b == e.b) || (*a == e.b && *b == e.a) }).map(move |(i, q)| ((b, i), q.mid))
        }))
    }
    /// The same for an edge as it is now: a patch leaves it where it was, but gives it a second face. An open one goes before one of a solid at the same place.
    pub fn edge_was(&self, e: &Edge) -> Option<(usize, usize)> {
        let (b, i) = self.find_edge(e)?;
        let m = self.shown[b].solid.body.edges().ok()?.get(i)?.mid;
        let near = |open: bool| self.before.iter().enumerate().flat_map(|(n, s)| s.solid.body.edges().unwrap_or_default().iter().enumerate().filter(|(i, _)| s.is_rim(*i) == open).map(|(i, q)| ((n, i), q.mid.dist(m))).collect::<Vec<_>>()).filter(|x| x.1 < 0.01).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        near(true).or_else(|| near(false))
    }
    /// The open edges that a surface goes on beyond, as they were before the step in hand.
    fn rims(&self, q: &Extend) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = q.edges.iter().filter_map(|e| self.rim_of(e)).collect();
        for (n, b) in self.before.iter().enumerate() { if q.bodies.contains(&b.solid.id) { out.extend((0..b.seen.mesh.edges.len()).filter(|i| b.is_rim(*i)).map(|i| (n, i))); } }
        out.sort();
        out.dedup();
        out
    }
    /// An open edge as it was before the step in hand: its body and its number there.
    fn rim_of(&self, e: &Edge) -> Option<(usize, usize)> {
        let near = |b: &Shown, i: usize| b.solid.body.edges().ok().and_then(|l| l.get(i).map(|q| q.mid.dist(vec(e.near))));
        self.before.iter().enumerate().flat_map(|(n, b)| b.rims_on(&e.a).into_iter().filter_map(move |i| Some(((n, i), near(b, i)?)))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    }
    /// The open edges that run on from this one without a corner, with itself.
    fn rims_at(&self, e: &Edge) -> Vec<Edge> {
        let Some((b, i)) = self.find_edge(e).filter(|(b, i)| self.shown[*b].is_rim(*i)) else { return vec![] };
        self.chain(b, i).into_iter().filter(|j| self.shown[b].is_rim(*j)).filter_map(|j| self.edge_name(b, j)).collect()
    }
    /// The same for a click while the surface already goes on: the open edges as they were before, by the place where each one is now.
    fn rim_was(&self, e: &Edge, q: &Extend) -> Option<Vec<Edge>> {
        let (b, i) = self.find_edge(e)?;
        if !self.shown[b].is_rim(i) { return None; }
        let d = self.vals.num(&q.d).unwrap_or(0.0);
        let moved = self.rims(q);
        let m = vec(e.near);
        let (n, j, _) = self.before.iter().enumerate().flat_map(|(n, s)| s.rims_on(&e.a).into_iter().filter_map(|j| { let mid = s.solid.body.edges().ok()?.get(j)?.mid; let to = if moved.contains(&(n, j)) { s.beyond(j).map_or(mid, |x| mid + x.1 * d) } else { mid }; Some((n, j, to.dist(m))) }).collect::<Vec<_>>()).min_by(|a, b| a.2.total_cmp(&b.2))?;
        let s = &self.before[n];
        let k = *s.chains.get(j)?;
        Some((0..s.chains.len()).filter(|x| s.chains[*x] == k && s.is_rim(*x)).filter_map(|x| match app_engine::pick_edge(&s.solid, x) { Some(Pick::Edge(e)) => Some(e), _ => None }).collect())
    }
    /// The edges that picks stand for, as bodies and edges there were before the step in hand.
    pub fn picked_edges(&self, at: &[Pick]) -> Vec<(usize, usize)> { self.chosen_edges(at, true) }
    /// The same, with those that go on smoothly from them or without.
    pub fn chosen_edges(&self, at: &[Pick], on: bool) -> Vec<(usize, usize)> {
        let mut out = vec![];
        for (n, b) in self.before.iter().enumerate() {
            let Ok(all) = b.solid.body.edges() else { continue };
            let names = &b.solid.faces;
            let mut hit: Vec<bool> = vec![false; all.len()];
            for p in at {
                match p {
                    Pick::Edge(e) => { let i = all.iter().enumerate().filter(|(_, q)| match (names.get(q.faces[0]), names.get(q.faces[1])) { (Some(a), Some(b)) => *a == e.a && *b == e.b || *a == e.b && *b == e.a, _ => false }).min_by(|a, b| a.1.mid.dist(vec(e.near)).total_cmp(&b.1.mid.dist(vec(e.near)))).map(|x| x.0); if let Some(i) = i { let k = b.chains[i]; for (j, c) in b.chains.iter().enumerate() { hit[j] |= if on { *c == k } else { i == j }; } } }
                    Pick::Face(f) => for (j, q) in all.iter().enumerate() { hit[j] |= q.faces.iter().any(|i| names.get(*i) == Some(f)); },
                }
            }
            out.extend(hit.iter().enumerate().filter(|h| *h.1).map(|(j, _)| (n, j)));
        }
        out
    }
}

fn named(s: &Shown, l: Vec<usize>) -> Vec<Edge> { l.into_iter().filter_map(|x| match app_engine::pick_edge(&s.solid, x) { Some(Pick::Edge(e)) => Some(e), _ => None }).collect() }
/// This edge and those that run on from it without a corner: only open ones with an open one.
pub fn running(s: &Shown, i: usize) -> Vec<Edge> { named(s, s.chains.get(i).map_or(vec![], |k| (0..s.chains.len()).filter(|x| s.chains[*x] == *k && s.is_rim(*x) == s.is_rim(i)).collect())) }

/// The edges that go into a patch with this one: all of its opening, or only those that run on from it without a corner, where the opening
/// goes on along another surface or lies in a solid.
pub fn opening(of: &[Shown], body: usize, i: usize) -> Vec<Edge> {
    let s = &of[body];
    let ends = |s: &Shown, i: usize| s.seen.mesh.edges.get(i).and_then(|e| Some([*e.pts.first()?, *e.pts.last()?]));
    let meet = |a: [Vec3; 2], b: [Vec3; 2]| a.iter().any(|p| b.iter().any(|q| p.dist(*q) < 1e-3));
    let mut all = vec![i];
    if s.is_rim(i) {
        let rims: Vec<(usize, [Vec3; 2])> = (0..s.seen.mesh.edges.len()).filter(|x| s.is_rim(*x)).filter_map(|x| Some((x, ends(s, x)?))).collect();
        let mut k = 0;
        while k < all.len() { if let Some(e) = ends(s, all[k]) { for (x, q) in &rims { if !all.contains(x) && meet(e, *q) { all.push(*x); } } } k += 1; }
    }
    let shared = of.iter().enumerate().filter(|(n, o)| *n != body && o.solid.body.sheet).any(|(_, o)| (0..o.seen.mesh.edges.len()).filter(|x| o.is_rim(*x)).filter_map(|x| ends(o, x)).any(|q| all.iter().filter_map(|x| ends(s, *x)).any(|e| meet(e, q))));
    if !s.is_rim(i) || shared { running(s, i) } else { named(s, all) }
}

impl Shown {
    /// Whether this is an open edge of a surface.
    pub fn is_rim(&self, i: usize) -> bool { self.solid.body.sheet && self.solid.body.edges().is_ok_and(|l| l.get(i).is_some_and(|e| e.faces[0] == e.faces[1])) }
    fn rims_on(&self, f: &Face) -> Vec<usize> { let Ok(l) = self.solid.body.edges() else { return vec![] }; l.iter().enumerate().filter(|(i, e)| self.solid.faces.get(e.faces[0]) == Some(f) && self.is_rim(*i)).map(|x| x.0).collect() }
    /// The middle of an open edge, and the way on from there along the surface.
    fn beyond(&self, i: usize) -> Option<(Vec3, Vec3)> {
        let m = &self.seen.mesh;
        let EdgeLine { pts: line, faces, .. } = m.edges.get(i)?;
        let k = (line.len() / 2).max(1);
        let (a, b) = (*line.get(k - 1)?, *line.get(k)?);
        // triangles are kept in less detail than lines
        let is = |x: Vec3, y: Vec3| x.dist(y) < 1e-6 * (10.0 + y.norm());
        let c = m.triangles_of(faces[0]).find_map(|t| (0..3).find(|k| is(t[*k], a) && is(t[(k + 1) % 3], b) || is(t[*k], b) && is(t[(k + 1) % 3], a)).map(|k| t[(k + 2) % 3]))?;
        let (along, mid) = ((b - a).normalized()?, if line.len() % 2 == 0 { (a + b) * 0.5 } else { b });
        let out = a - c;
        Some((mid, (out - along * out.dot(along)).normalized()?))
    }
}

/// An arrow in the hand.
#[derive(Clone, Debug)]
pub struct Held { pub grip: Grip, pub place: u64, from: Pt, first: f64, way: Pt, mm: f64, flat: bool, /** The step went to the other side when the hand took it. */ back: bool, was: app_doc::Part, pub value: f64 }
impl Held { /** The number when the hand took the arrow. */ pub fn first(&self) -> f64 { self.first } }

impl App {
    pub fn pull(&mut self, g: Grip, d: Drag) {
        use app_ui::el::Phase;
        match d.phase {
            Phase::Start => {
                self.stop_typing();
                let Some(i) = self.info(&g.n) else { return };
                let Some(w) = self.work() else { return };
                let eye = w.eye();
                let k = eye.pixel(g.at) * 46.0;
                let (a, b) = (w.seen_at(g.at), w.seen_at(g.at + g.dir * k));
                let v = b - a;
                let l = v.len();
                let flat = l <= 9.0;
                let was = w.part.clone();
                let back = self.tool_step().is_some_and(|s| s.does.down());
                self.held = Some(Held { back, place: g.place, from: d.at, first: i.value, value: i.value, way: v.unit(), mm: if flat { eye.pixel(g.at) } else { k / l as f64 }, flat, was, grip: g });
            }
            Phase::Move => {
                let Some(mut h) = self.held.take() else { return };
                let Some(i) = self.info(&h.grip.n) else { return };
                let by = d.at - h.from;
                let along = if h.flat { -by.y } else { by.dot(h.way) } as f64 * h.mm;
                let off = (by.x * h.way.y - by.y * h.way.x).abs();
                let raw = h.first + along * h.grip.gain;
                let step = if h.first.abs() < 3.0 && raw.abs() < 3.0 { 0.1 } else if raw.abs() < 12.0 { 0.5 } else { 1.0 } * if off > 70.0 { 0.1 } else { 1.0 };
                let v = app_doc::sums::round4((raw / step).round() * step);
                if (v - h.value).abs() > 1e-9 {
                    if h.grip.turns { self.turn_height(v, h.back); h.value = v; }
                    else { let v = v.clamp(if i.min < 0.0 || matches!(&h.grip.n, N::Doc(At::Step(_, k)) if matches!(k.0, "from" | "upto")) { i.min } else { 0.1f64.max(i.min) }, i.max); if self.set_num(&h.grip.n, v, false).is_ok() { h.value = v; } }
                }
                self.held = Some(h);
            }
            Phase::End => { if let Some(h) = self.held.take() { if let N::Doc(_) = h.grip.n { self.finish_number(&h.grip.n.clone(), h.value); } } }
            Phase::Stop => { if let Some(h) = self.held.take() { if let N::Own(k) = h.grip.n { self.own_set(k, h.first); } else { self.give_back(h.was); } } }
        }
        self.dirty = true;
    }
    /// A height that may go to the other side: up adds, down cuts.
    fn turn_height(&mut self, v: f64, was: bool) {
        let Some(id) = self.tool().and_then(|t| t.step) else { return };
        let solid = self.work().is_some_and(|w| !w.before.is_empty());
        let back = v < 0.0;
        self.change(true, |p| { p.set_value(&At::Step(id, Key::new("h")), v.abs().max(0.1))?; turn(p, id, was != back, solid); Ok(()) }).ok();
    }
    /// Whether a minus in front of this number makes sense: a pull with the tool open goes to the other side.
    pub fn turns(&self, n: &N) -> bool {
        matches!(n, N::Doc(At::Step(id, k)) if k.0 == "h" && self.tool_step().is_some_and(|s| s.id == *id && matches!(&s.does, Does::Extrude(Extrude { to: To::Far, .. }) | Does::Simple(Simple { to: To::Far, .. }))))
    }
    /// A height typed with a minus: into the part, where the shape cuts. What stays in the document has no minus.
    pub fn push_in(&mut self, at: &At, v: f64, text: &str) -> Result<(), Said> {
        let At::Step(id, _) = at else { return Ok(()) };
        let solid = self.work().is_some_and(|w| !w.before.is_empty());
        let t = text.trim();
        let less = t.strip_prefix('-').map(str::trim).filter(|r| app_doc::sums::good_name(r).is_ok());
        let (id, at) = (*id, at.clone());
        self.change(false, |p| {
            if app_doc::sums::plain(t) { p.set_value(&at, -v)?; } else { p.set_text(&at, &less.map_or_else(|| format!("-({t})"), str::to_string))?; }
            turn(p, id, true, solid);
            Ok(())
        })
    }
    /// Puts the document back to how it was when a gesture began.
    pub fn give_back(&mut self, was: app_doc::Part) {
        let Some(w) = self.work_mut() else { return };
        w.part = was;
        if !w.holds() { w.past.cancel(); }
        w.changed();
        self.ask(false);
    }
}
