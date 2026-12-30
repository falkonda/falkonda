//! Tools. One that makes something adds its step at once and changes it live inside one gesture of undo, so the same
//! card serves a new step and an old one. A click goes to the field that waits for it, or to the first other field
//! that can use it.
use crate::app::App;
use crate::kit::*;
use crate::num::{Info, N};
use crate::theme::T;
use crate::work::{Picked, Sel, Under, Work, vec};
use crate::words::line_key;
use crate::worker::Shown;
use app_doc::app_sketch::{EntityId, Point2};
use app_doc::names::{Body as Name, Side};
use app_doc::steps::*;
use app_doc::{At, Edge, Face};
use app_engine::shape::{remember, usual};

use crate::cutting::Cutting;
use app_stage::Ray;
use app_ui::el::{Drag, Mods};
use app_ui::geom::{Color, Pt};
use kern_math::{Frame, Vec2, Vec3};
use kern_script::kernel::EdgeKind;
use std::sync::Arc;

/// Where a tool puts what is clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Slot { Shapes, Drawing, Line, Way, Through, Edges, Open, Faces, Rounds, Fixed, What, Dir, Dir2, About, To, With, Bodies, By, From, On, Until, Spots, Write, Second, Stops }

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
    /// Letters that are not in the part yet, as ink on their face: those of the text in hand at a state of the document, and those at the pointer.
    pub ink: Option<(u64, Ink)>,
    pub ghost_ink: Option<Ink>,
}
impl Tool {
    fn new(id: &'static str) -> Self { static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); Self { id, turn: TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed), step: None, edit: false, slot: None, ends: vec![], then: None, shape: Outline::Rect, drawn: None, spot: None, ghost: None, next: None, was: None, guides: vec![], hand: Vec2::ZERO, ink: None, ghost_ink: None } }
    /// Drops what hangs at the pointer. True if there was something.
    pub fn let_go(&mut self) -> bool { let was = self.ghost.is_some() || self.next.is_some() || !self.guides.is_empty(); (self.ghost, self.ghost_ink, self.next) = (None, None, None); self.guides.clear(); was }
    /// Whether it can use edges, and those between smooth faces as well.
    pub fn takes_edges(&self) -> (bool, bool) { (matches!(self.id, "round" | "chamfer" | "measure" | "revolve" | "sweep" | "pattern" | "move" | "plane" | "pull" | "section"), self.id == "measure") }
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
            Does::Thread(d) => for f in &d.on { face(f, t.blue); },
            Does::Project(d) => for f in &d.onto { face(f, t.blue); },
            Does::Split(d) => if let On::Face(f) = &d.by { face(f, t.orange); },
            Does::Mirror(d) => if let On::Face(f) = &d.about { face(f, t.orange); },
            Does::Plane(d) => if let On::Face(f) = &d.from { face(f, t.blue); },
            _ => {}
        }
        // everything this step made shines a little, orange where it cut
        // a case is all there is, so it keeps its own colour
        if !matches!(s.does, Does::Case(_)) { v.push((Sel::Step(s.id), if s.cuts() { t.orange } else { t.blue }, 0.2, 0.6)); }
        for b in match &s.does { Does::Move(d) => &d.bodies[..], _ => &[] } { v.push((Sel::Body(*b), t.blue, 0.24, 0.7)); }
        v
    }
}

/// Blue for what a tool works on, orange for what it goes by.
pub fn ink_of(t: T, s: Option<Slot>) -> Color { match s { Some(Slot::Line | Slot::Way | Slot::Fixed | Slot::Dir | Slot::About | Slot::With | Slot::By | Slot::Until | Slot::Second) => t.orange, Some(Slot::Dir2) => t.teal, _ => t.blue } }


/// Settings of a tool that are the same again the next time.
#[derive(Clone, Debug)]
pub struct Last { pub r: f64, /** Rounds are smooth ones. */ pub smooth: bool, pub bevel: f64, pub wall: f64, pub hole: Hole, /** Threads are cut for real. */ pub real: bool, /** Whether the last sketch was projected as lines, let in or raised, and how far. */ pub project: Project, /** How the last text was written, with the words that were typed before there is a place for them. */ pub letters: Letters, /** What the sheet of standard parts began with last. */ pub norms: crate::norms::Last }
impl Default for Last { fn default() -> Self { Self { norms: crate::norms::Last::default(), r: 1.5, smooth: false, bevel: 1.0, wall: 2.0, hole: Hole::default(), real: false, project: Project::default(), letters: Letters::default() } } }

/// The fields of a step that take something from the stage.
pub fn slots(d: &Does) -> Vec<Slot> {
    use Slot::*;
    let mut v = match d {
        Does::Extrude(_) => vec![Shapes], Does::Revolve(_) => vec![Shapes, Line], Does::Sweep(e) => if e.wire.is_some() { vec![Way] } else { vec![Shapes, Way] }, Does::Curve(c) => if c.how == Bow::Through { vec![Stops, On] } else { vec![On] }, Does::Loft(_) => vec![Through], Does::Project(_) => vec![Drawing, Faces],
        Does::Simple(_) | Does::Solid(_) | Does::Norm(_) => vec![On], Does::Hole(_) => vec![Spots], Does::Letters(_) => vec![Write],
        Does::Round(_) | Does::Chamfer(_) => vec![Edges], Does::Shell(_) => vec![Open], Does::Draft(_) => vec![Faces, Fixed], Does::Thread(_) => vec![Rounds],
        Does::Pattern(p) => if matches!(p.how, Array::Ring(_)) { vec![What, Dir] } else { vec![What, Dir, Dir2] },
        Does::Mirror(_) => vec![What, About], Does::Combine(_) => vec![To, With], Does::Split(_) => vec![Bodies, By], Does::Move(_) => vec![Bodies, Dir], Does::Plane(_) => vec![From, Dir],
        Does::Sketch(_) | Does::File(_) | Does::Case(_) | Does::Circuit(_) => vec![],
    };
    if let Does::Extrude(Extrude { to: app_doc::steps::To::Face(_), .. }) | Does::Simple(Simple { to: app_doc::steps::To::Face(_), .. }) = d { v.push(Until); }
    v
}

/// Nothing has been picked yet that it could work on.
pub fn blank(d: &Does) -> bool {
    match d {
        Does::Extrude(e) => e.of == 0, Does::Revolve(e) => e.of == 0, Does::Curve(c) => c.how == Bow::Through && c.stops.len() < 2, Does::Sweep(e) => e.of == 0 && e.wire.is_none() || e.along == 0 && e.edges.is_empty(), Does::Loft(e) => e.through.len() < 2, Does::Project(e) => e.of == 0,
        Does::Hole(h) => h.spots.is_empty(), Does::Letters(l) => l.words.trim().is_empty(), Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => at.is_empty(), Does::Draft(d) => d.faces.is_empty(), Does::Thread(d) => d.on.is_empty(),
        Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. }) => what.is_empty() && bodies.is_empty(),
        Does::Combine(c) => c.to.is_empty() || c.with.is_empty(), Does::Move(m) => m.bodies.is_empty(), _ => false,
    }
}

impl Work {
    /// The step of the open tool, while it still waits for its first picks. That is no fault yet: the card says what comes next.
    pub fn unfilled(&self) -> Option<u32> { self.tool.as_ref()?.step.filter(|id| self.part.step(*id).is_some_and(|s| blank(&s.does))) }
    /// How many steps do not work.
    pub fn failed(&self) -> usize { let wait = self.unfilled(); self.built.as_ref().map_or(0, |b| b.steps.iter().filter(|s| matches!(s.is, app_engine::Is::Fails(_) | app_engine::Is::Waits(_)) && Some(s.id) != wait).count()) }
}

/// The tool that changes a step of this kind.
pub fn tool_of(d: &Does) -> &'static str {
    match d {
        Does::Sketch(_) => "sketch", Does::Extrude(_) => "extrude", Does::Revolve(_) => "revolve", Does::Sweep(_) => "sweep", Does::Loft(_) => "loft", Does::Project(_) => "project",
        Does::Simple(s) => if s.shape == Outline::Circle { "cylinder" } else { "block" }, Does::Solid(s) => match s.shape { Round3::Ball => "ball", Round3::Cone => "cone", Round3::Ring => "ring" },
        Does::Hole(_) => "hole", Does::Letters(_) => "text3d", Does::Round(_) => "round", Does::Chamfer(_) => "chamfer", Does::Shell(_) => "shell", Does::Draft(_) => "draft", Does::Thread(_) => "thread", Does::Pattern(_) => "pattern", Does::Mirror(_) => "mirror",
        Does::Combine(_) => "combine", Does::Split(_) => "split", Does::Move(_) => "move", Does::Plane(_) => "plane", Does::Curve(_) => "curve", Does::File(_) => "file", Does::Case(_) => "case", Does::Circuit(_) => "circuit", Does::Norm(_) => "norm",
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
pub fn repeatable(d: &Does) -> bool { matches!(d, Does::Extrude(_) | Does::Revolve(_) | Does::Sweep(_) | Does::Loft(_) | Does::Simple(_) | Does::Solid(_) | Does::Hole(_) | Does::Letters(_)) || matches!(d, Does::Project(p) if p.how != Print::Lines) }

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
    pub fn on_of(&self, s: &Sel) -> Option<On> { match s { Sel::Plane(o) => Some(o.clone()), Sel::Face(f) if self.is_flat(f) => Some(On::Face(*f)), Sel::Step(id) if matches!(self.part.step(*id)?.does, Does::Plane(_)) => Some(On::Plane(*id)), _ => None } }
    fn axis_of(&self, s: &Sel) -> Option<Axis> {
        match s {
            Sel::Face(f) => Some(Axis::Face(*f)), Sel::Line(k, l) => Some(Axis::Line((*k, *l))),
            Sel::Edge(e) => { let (b, i) = self.find_edge(e)?; let k = self.shown[b].solid.body.edges().ok()?.get(i)?.kind; matches!(k, EdgeKind::Line { .. } | EdgeKind::Circle { .. }).then_some(Axis::Edge(*e)) }
            _ => None,
        }
    }
    /// The step that something shows, if it can be repeated on its own.
    fn repeats(&self, s: &Sel) -> Option<u32> { let id = self.made_by(s)?; repeatable(&self.part.step(id)?.does).then_some(id) }

    /// Nothing was made of this sketch yet. One that was only projected into another is still free.
    fn unused(&self, id: u32) -> bool { self.part.users(id).iter().all(|u| self.part.step(*u).is_some_and(|s| s.sketch().is_some())) }

    /// Sketches that no step has used yet, the newest first. `closed` wants shapes in them, otherwise open lines.
    pub fn free_sketches(&self, closed: bool) -> Vec<u32> {
        let Some(b) = &self.built else { return vec![] };
        self.part.steps.iter().take(self.part.now).rev().filter(|s| s.sketch().is_some() && self.unused(s.id)).filter(|s| b.flats.get(&s.id).is_some_and(|f| f.plan.regions.list.is_empty() != closed && !f.plan.lines.is_empty())).map(|s| s.id).collect()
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
            Some((t, Under { what: Sel::Shape(*id, remember(&f.plan.regions.list[i])), at: f.frame.to_world(Vec3::new(q.x, q.y, 0.0)), body: 0, face: None, edge: None }))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// A line of a sketch near the pointer. The axes of the sketch count as well.
    fn line_under(&self, p: Pt, of: &[u32]) -> Option<Under> {
        let b = self.built.as_ref()?;
        let mut best: Option<(f32, Under)> = None;
        for id in of {
            let Some(f) = b.flats.get(id) else { continue };
            for (n, l) in &f.plan.every {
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
    fn trail_under(&self, p: Pt, not: Option<u32>) -> Option<Under> {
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
    /// The open tool wants a flat place, so the planes show by themselves.
    pub fn wants_plane(&self) -> bool { self.tool.as_ref().is_some_and(|t| t.id == "sketch" || matches!(t.slot, Some(Slot::About | Slot::By | Slot::From | Slot::On | Slot::Fixed)) || t.id == "extrude" && t.step.is_none() && self.shown.is_empty() || t.id == "text3d" && self.writes_free()) }

    /// What the pointer finds for the open tool.
    pub fn under_tool(&self, p: Pt, t: &Tool) -> Option<Under> {
        let does = t.step.and_then(|id| self.part.step(id)).map(|s| &s.does);
        let own = match does { Some(Does::Extrude(e)) => e.of, Some(Does::Revolve(e)) => e.of, Some(Does::Sweep(e)) => e.of, Some(Does::Project(e)) => e.of, _ => 0 };
        let mut near: Vec<u32> = self.free_sketches(true);
        if own != 0 && !near.contains(&own) { near.push(own); }
        match t.slot {
            Some(Slot::Shapes) | None if matches!(t.id, "extrude" | "revolve" | "sweep") => if let Some(u) = self.shape_under(p, &near) { return Some(u); },
            Some(Slot::Drawing) => { let mut open = self.free_sketches(false); if own != 0 { open.push(own); } if let Some(u) = self.shape_under(p, &near).or_else(|| self.line_under(p, &open)) { return Some(u); } }
            Some(Slot::Stops) => return None,
            Some(Slot::Through) => if let Some(mut u) = self.shape_under(p, &self.free_sketches(true).into_iter().chain(if let Some(Does::Loft(l)) = does { l.through.clone() } else { vec![] }).collect::<Vec<_>>()) { if let Sel::Shape(id, _) = u.what { u.what = Sel::Step(id); } return Some(u); },
            Some(Slot::Line) => if let Some(u) = self.line_under(p, &near) { return Some(u); },
            Some(Slot::Way) => { let mut open = self.free_sketches(false); if let Some(Does::Sweep(e)) = does && e.along != 0 { open.push(e.along); } if let Some(u) = self.line_under(p, &open).or_else(|| self.trail_under(p, t.step)) { return Some(u); } }
            _ => {}
        }
        let (edges, smooth) = t.takes_edges();
        if let Some(u) = self.under(p, edges, smooth) { return Some(u); }
        self.plane_under(p).filter(|_| self.wants_plane()).map(|o| Under { what: Sel::Plane(o), at: Vec3::ZERO, body: 0, face: None, edge: None })
    }

    /// Puts something into a field, or takes it out again. `None` if the field has no use for it.
    fn put(&self, own: u32, d: &Does, slot: Slot, s: &Sel) -> Option<Does> {
        let mut d = d.clone();
        let mine = |f: &Face| f.step == own;
        // a click on what the step made takes out the edge it was made from
        if let (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) = (slot, &mut d) {
            let gone = match s { Sel::Face(f) if mine(f) => Some(*f), Sel::Edge(e) => [e.a, e.b].into_iter().find(mine), _ => None };
            if let Some(f) = gone { let Side::Edge(n) = f.side else { return None }; let i = at.iter().position(|p| matches!(p, Pick::Edge(e) if { let mut l = [&e.a, &e.b]; l.sort(); app_engine::mark(&l) == n }))?; at.remove(i); return Some(d); }
        }
        if match s { Sel::Face(f) => mine(f), Sel::Edge(e) => mine(&e.a) || mine(&e.b), Sel::Body(b) => b.step == own, Sel::Step(id) => *id == own, _ => false } { return None; }
        let faces = |v: &mut Vec<Face>, f: &Face| if let Some(i) = v.iter().position(|q| q == f && vec(q.near).dist(vec(f.near)) < 1e-3) { v.remove(i); } else { v.push(*f); };
        match (slot, &mut d) {
            (Slot::Shapes, Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. })) => {
                let (id, r) = match s { Sel::Shape(id, r) => (*id, Some(r)), Sel::Step(id) if self.part.step(*id)?.sketch().is_some() => (*id, None), _ => return None };
                if *of != id { *of = id; *shapes = r.cloned().into_iter().collect(); return Some(d); }
                let r = r?;
                // an empty list stands for all of them
                if shapes.is_empty() { *shapes = usual(&self.built.as_ref()?.flats.get(&id)?.plan.regions).iter().map(remember).collect(); }
                if let Some(i) = shapes.iter().position(|q| q.lines == r.lines) { if shapes.len() == 1 { return None; } shapes.remove(i); } else { shapes.push(r.clone()); }
            }
            (Slot::Drawing, Does::Project(e)) => {
                let (id, r) = match s { Sel::Shape(id, r) => (*id, Some(r)), Sel::Step(id) | Sel::Line(id, _) if self.part.step(*id)?.sketch().is_some() => (*id, None), _ => return None };
                // the first click takes all of it, the next ones choose among its shapes
                if e.of != id { (e.of, e.shapes) = (id, vec![]); return Some(d); }
                let r = r?;
                if e.shapes.is_empty() { e.shapes = usual(&self.built.as_ref()?.flats.get(&id)?.plan.regions).iter().map(remember).collect(); }
                if let Some(i) = e.shapes.iter().position(|q| q.lines == r.lines) { if e.shapes.len() == 1 { return None; } e.shapes.remove(i); } else { e.shapes.push(r.clone()); }
            }
            (Slot::Line, Does::Revolve(e)) => e.axis = self.axis_of(s)?,
            (Slot::Way, Does::Sweep(e)) => match s {
                Sel::Line(id, _) | Sel::Step(id) if (self.part.step(*id)?.sketch().is_some() || self.trails(*id).is_some()) && *id != e.of => { e.along = *id; e.lines.clear(); e.edges.clear(); }
                Sel::Edge(q) => { e.along = 0; flip(&mut e.edges, *q); }
                _ => return None,
            },
            (Slot::Through, Does::Loft(e)) => { let id = match s { Sel::Step(id) | Sel::Shape(id, _) => *id, _ => return None }; self.part.step(id)?.sketch()?; flip(&mut e.through, id); }
            (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) => match s {
                Sel::Edge(e) => { let i = at.iter().position(|p| matches!(p, Pick::Edge(q) if self.same(&Sel::Edge(*q), s))); if let Some(i) = i { at.remove(i); } else { at.push(Pick::Edge(*e)); } }
                Sel::Face(f) => { let i = at.iter().position(|p| matches!(p, Pick::Face(q) if q == f)); if let Some(i) = i { at.remove(i); } else { at.push(Pick::Face(*f)); } }
                _ => return None,
            },
            (Slot::Open, Does::Shell(e)) => faces(&mut e.open, if let Sel::Face(f) = s { f } else { return None }),
            (Slot::Faces, Does::Project(e)) => faces(&mut e.onto, if let Sel::Face(f) = s { f } else { return None }),
            (Slot::Faces, Does::Draft(e)) => faces(&mut e.faces, if let Sel::Face(f) = s { f } else { return None }),
            (Slot::Fixed, Does::Draft(e)) => e.from = self.on_of(s)?,
            (Slot::Rounds, Does::Thread(e)) => {
                let Sel::Face(f) = s else { return None };
                let (d, hollow) = self.round_of(f).or_else(|| e.on.contains(f).then_some((0.0, true)))?;
                // the first one says which screw goes with it
                if e.on.is_empty() { e.size = app_engine::thread::fitting(d, hollow).name.into(); }
                faces(&mut e.on, f);
            }
            (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => match s {
                Sel::Body(b) => flip(bodies, *b),
                s => { let id = self.repeats(s)?; if self.part.index(id) >= self.part.index(own) { return None; } flip(what, id); }
            },
            (Slot::Dir, Does::Pattern(p)) => { let a = self.axis_of(s)?; match &mut p.how { Array::Ring(r) => r.axis = a, Array::Grid(g) => g.a = a } }
            (Slot::Dir2, Does::Pattern(Pattern { how: Array::Grid(g), .. })) => { g.b = self.axis_of(s)?; if g.m.0 == "1" { g.m = Num::from(2.0); } }
            (Slot::Dir, Does::Move(e)) => e.axis = self.axis_of(s)?,
            (Slot::Dir, Does::Plane(e)) => e.about = self.axis_of(s)?,
            (Slot::About, Does::Mirror(e)) => e.about = self.on_of(s)?,
            (Slot::To, Does::Combine(e)) => { let b = self.body_of(s)?; if e.with.contains(&b) { return None; } flip(&mut e.to, b); }
            (Slot::With, Does::Combine(e)) => { let b = self.body_of(s)?; if e.to.contains(&b) { return None; } flip(&mut e.with, b); }
            (Slot::Bodies, Does::Split(Split { bodies, .. }) | Does::Move(Move { bodies, .. })) => flip(bodies, self.body_of(s)?),
            (Slot::By, Does::Split(e)) => e.by = self.on_of(s)?,
            (Slot::From, Does::Plane(e)) => e.from = self.on_of(s)?,
            (Slot::On, Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Norm(app_doc::norms::Norm { on, .. }) | Does::Curve(Curve { on, .. })) => *on = self.on_of(s)?,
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
        if let Some(Does::Hole(h)) = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)).map(|s| &s.does) { for (i, s) in h.spots.iter().enumerate() { if Some(i) != not && let (Ok(x), Ok(y)) = (self.vals.num(&s.x), self.vals.num(&s.y)) { marks.push(Vec2::new(x, y)); } } }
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
        if id == "case" { self.board_dialog(); return; }
        if id == "norm" { self.open_norms(); return; }
        if self.asm().is_some() && id != "section" { self.tell("This tool changes a part. Double-click the part to open it.", None); return; }
        if self.here.is_none() { self.new_part(); }
        self.close_picture();
        self.close_paper();
        if id != "section" { self.close_trial(); }
        if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
        if let Some(t) = self.tool() { let same = t.id == id && !t.edit; self.leave_tool(!same); if same { return; } }
        self.note_used(id);
        let Some(w) = self.work() else { return };
        let sel: Vec<Picked> = w.sel.clone();
        let solid = !w.shown.is_empty() || w.asm.as_ref().is_some_and(|a| !a.pieces.is_empty());
        let is = |k: &[&str]| k.contains(&id);
        if !solid && is(&["project", "hole", "thread", "round", "chamfer", "shell", "draft", "pattern", "mirror", "combine", "split", "move", "pull", "measure", "section"]) {
            let free = w.free_sketches(true).first().and_then(|i| w.part.step(*i)).map(|s| (s.id, s.name.clone()));
            match free { Some((k, n)) => self.tell(&format!("Pull up {n} first, there is nothing solid yet"), Some(("Pull it up", act(move |a| { a.pick(Sel::Step(k), false); a.start("extrude"); })))), None => self.tell("Begin with a sketch, a block or a cylinder", None) }
            return;
        }
        let last = self.last.clone();
        let Some(w) = self.work() else { return };
        let one = sel.first().filter(|_| sel.len() == 1);
        let on = one.and_then(|p| w.on_of(&p.what));
        let at = |o: &On| -> (Num, Num) { let q = one.and_then(|p| p.at).and_then(|p| w.frame(o).map(|f| f.to_local(p))).map_or(Vec2::ZERO, |q| Vec2::new(q.x.round(), q.y.round())); (whole(q.x), whole(q.y)) };
        let bodies: Vec<Name> = { let mut v = vec![]; for p in &sel { if let Sel::Body(b) = &p.what { v.push(*b); } } v };
        let what: Vec<u32> = { let mut v: Vec<u32> = sel.iter().filter_map(|p| w.repeats(&p.what)).collect(); v.dedup(); v };
        let picks: Vec<Pick> = sel.iter().filter_map(|p| match &p.what { Sel::Edge(e) => Some(Pick::Edge(*e)), Sel::Face(f) => Some(Pick::Face(*f)), _ => None }).collect();
        let faces: Vec<Face> = sel.iter().filter_map(|p| if let Sel::Face(f) = &p.what { Some(*f) } else { None }).collect();
        // the sketch that is picked, or the newest one that nothing was made of yet
        let picked = sel.iter().find_map(|p| match &p.what { Sel::Step(k) | Sel::Shape(k, _) if w.part.step(*k).is_some_and(|s| s.sketch().is_some()) => Some(*k), _ => None });
        let shapes: Vec<Region> = sel.iter().filter_map(|p| if let Sel::Shape(_, r) = &p.what { Some(r.clone()) } else { None }).collect();
        let of = picked.or_else(|| w.free_sketches(true).first().copied());
        let join = if solid { Blend::Join } else { Blend::New };
        let does = match id {
            // always a new one: a sketch that is there opens with a double click or Enter
            "sketch" => { match on { Some(o) => self.new_sketch(o), None => self.look_only(id, None) } return; }
            "measure" => { let ends = sel.iter().filter(|p| matches!(p.what, Sel::Face(_) | Sel::Edge(_))).take(2).cloned().collect::<Vec<_>>(); self.look_only(id, None); if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.slot = (!ends.is_empty()).then_some(Slot::Second); t.ends = ends; } return; }
            "section" => { self.shut_lid(); self.look_only(id, None); self.open_cut(); return; }
            "pull" => { if let Some((n, k)) = self.big() { self.type_into(n, k, None); } else { self.pick_at(None, false); self.look_only(id, Some(Slot::Faces)); } return; }
            "extrude" => match (on.filter(|_| picked.is_none()), of) { (None, Some(of)) => Does::Extrude(Extrude { of, shapes, result: join, ..Default::default() }), (o, _) => { self.look_only(id, Some(Slot::Shapes)); if o.is_none() && !solid { self.tell("Press on a plane and drag to draw a shape", None); } return; } },
            "revolve" => { let of = of.unwrap_or(0); Does::Revolve(Revolve { of, shapes, axis: w.axis_in(of), result: join, ..Default::default() }) }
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
                let mut e = Sweep { of: of.unwrap_or(0), shapes, along, wire, result: join, ..Default::default() };
                e.put = w.lies_off(&e);
                Does::Sweep(e)
            }
            "project" => {
                let of = of.or_else(|| w.free_sketches(false).first().copied()).unwrap_or(0);
                Does::Project(Project { of, shapes, onto: faces, ..last.project })
            }
            "loft" => { let mut through = w.free_sketches(true); through.reverse(); Does::Loft(Loft { through, result: join, ..Default::default() }) }
            "block" | "cylinder" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); let big = !solid; let shape = if id == "block" { Outline::Rect } else { Outline::Circle }; let q = |a: f64, b: f64| Num::from(if big { a } else { b }); Does::Simple(Simple { on, x, y, shape, w: q(60.0, 20.0), l: q(40.0, 12.0), d: q(40.0, 14.0), h: if big { Num::from(if id == "block" { 20.0 } else { 30.0 }) } else { Num::from(10.0) }, result: join, ..Default::default() }) }
            "cone" | "ball" | "ring" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); let shape = match id { "cone" => Round3::Cone, "ball" => Round3::Ball, _ => Round3::Ring }; let d2 = Num::from(match id { "cone" => 10.0, "ring" => 6.0, _ => 0.0 }); Does::Solid(Solid { on, x, y, shape, d: Num::from(if id == "ring" { 40.0 } else { 30.0 }), d2, result: join, ..Default::default() }) }
            "hole" => match on { Some(o) => { let (x, y) = at(&o); Does::Hole(Hole { on: o, spots: vec![Spot { x, y }], ..last.hole }) } None => { self.pick_at(None, false); self.look_only(id, Some(Slot::Spots)); return; } },
            "text3d" => { let one = one.cloned(); self.begin_text(one); return; }
            "round" => Does::Round(Round { at: picks, r: Num::from(last.r), smooth: last.smooth }),
            "chamfer" => Does::Chamfer(Chamfer { at: picks, r: Num::from(last.bevel), other: None }),
            "shell" => Does::Shell(Shell { open: faces, t: Num::from(last.wall) }),
            "thread" => { let on: Vec<Face> = faces.into_iter().filter(|f| w.round_of(f).is_some()).collect(); let size = on.first().and_then(|f| w.round_of(f)).map_or(String::new(), |(d, hollow)| app_engine::thread::fitting(d, hollow).name.into()); Does::Thread(Thread { on, size, real: last.real, ..Default::default() }) }
            "draft" => Does::Draft(Draft { faces, ..Default::default() }),
            "pattern" => Does::Pattern(Pattern { what, bodies, ..Default::default() }),
            "mirror" => Does::Mirror(Mirror { what, bodies, ..Default::default() }),
            "combine" => { let all = w.bodies(); let v = if bodies.len() > 1 { bodies } else if all.len() == 2 { all } else { bodies }; Does::Combine(Combine { to: v.first().copied().into_iter().collect(), with: v.into_iter().skip(1).collect(), ..Default::default() }) }
            "split" => Does::Split(Split { bodies, by: on.unwrap_or(On::Right), ..Default::default() }),
            "move" => { let all = w.bodies(); Does::Move(Move { bodies: if bodies.is_empty() && all.len() == 1 { all } else { bodies }, ..Default::default() }) }
            "curve" => { let on = on.unwrap_or(On::Top); let (x, y) = at(&on); Does::Curve(Curve { on, x, y, ..Default::default() }) }
            "plane" => Does::Plane(Plane { from: on.unwrap_or(On::Top), ..Default::default() }),
            _ => return,
        };
        let slot = next_slot(&does, None);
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
        if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
        if self.tool().is_some() { self.leave_tool(true); }
        let Some(s) = self.work().and_then(|w| w.part.step(id)).cloned() else { return };
        let t = self.t;
        match &s.does {
            Does::Sketch(_) => { self.open_sketch(id); return; }
            Does::File(_) | Does::Circuit(_) => { self.pick(Sel::Step(id), false); return; }
            _ => {}
        }
        self.right = true;
        let Some(w) = self.work_mut() else { return };
        let now = w.mark();
        w.past.begin(&now);
        w.tool = Some(Tool { step: Some(id), edit: true, slot: slots(&s.does).first().copied(), ..Tool::new(tool_of(&s.does)) });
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
        let Some(id) = t.step else { return !matches!(t.id, "extrude" | "hole" | "sketch" | "pull" | "text3d") };
        let Some(s) = w.part.step(id) else { return false };
        !blank(&s.does) && (t.edit || !w.built.as_ref().and_then(|b| b.step(id)).is_some_and(|d| matches!(d.is, app_engine::Is::Fails(_))) || w.have != w.no)
    }
    pub fn leave_tool(&mut self, keep: bool) {
        (self.live, self.typing, self.held) = (None, None, None);
        self.dirty = true;
        let (t, clock) = (self.t, self.clock);
        let mut last = self.last.clone();
        let Some(w) = self.work_mut() else { return };
        let Some(tool) = w.tool.take() else { return };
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
                    let all = match &s.does { Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. }) if shapes.is_empty() => w.built.as_ref().and_then(|b| b.flats.get(of)).map(|f| usual(&f.plan.regions).iter().map(remember).collect::<Vec<_>>()), _ => None };
                    match &s.does { Does::Round(r) => (last.r, last.smooth) = (v(&r.r), r.smooth), Does::Chamfer(r) => last.bevel = v(&r.r), Does::Shell(r) => last.wall = v(&r.t), Does::Thread(q) => last.real = q.real, Does::Project(q) => last.project = Project { how: q.how.clone(), h: Num::from(v(&q.h)), ..Default::default() }, Does::Hole(h) => last.hole = Hole { spots: vec![], on: On::Top, ..h.clone() },
                        Does::Letters(l) => last.letters = Letters { on: On::Top, words: String::new(), x: Num::from(0.0), y: Num::from(0.0), turn: Num::from(0.0), tall: Num::from(v(&l.tall)), h: Num::from(v(&l.h)), result: if l.result == Blend::New { last.letters.result.clone() } else { l.result.clone() }, ..l.clone() },
                        _ => {}
                    }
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
        let Some(w) = self.work() else { return false };
        if w.sketch.is_some() { return true; }
        let Some(t) = &w.tool else { return false };
        match t.id { "section" => return false, "hole" => { self.drill(p, m); return true; } "text3d" => { self.write_at(p, m); return true; } "norm" => { self.norm_click(p, m.alt); return true; } "curve" if t.slot == Some(Slot::Stops) => { self.stop_click(p, m); return true; } "measure" => { self.measure_click(p); return true; } _ => {} }
        let Some(u) = w.under_tool(p, t) else { return true };
        match (t.id, &u.what, t.step) {
            ("sketch", s, _) => match (w.on_of(s), s) { (Some(o), _) => self.draw_on(o), (_, Sel::Step(k)) => { let k = *k; self.draw_in(k); } _ => self.tell("A sketch needs a flat face or a plane", None) },
            ("pull", s, _) => { let what = s.clone(); if let Sel::Face(f) = &what && crate::about::drive(w, f).is_some() { self.leave_tool(true); self.pick_at(Some(Picked { what, at: Some(u.at) }), false); } else { self.tell("No single number moves this face. Pick the step to change it.", None); } }
            (_, Sel::Shape(of, r), None) => { let (of, r, solid) = (*of, r.clone(), !w.shown.is_empty()); let all = w.built.as_ref().and_then(|b| b.flats.get(&of)).is_some_and(|f| usual(&f.plan.regions).len() == 1); let does = Does::Extrude(Extrude { of, shapes: if all { vec![] } else { vec![r] }, result: if solid { Blend::Join } else { Blend::New }, ..Default::default() }); self.open_step("extrude", does, Some(Slot::Shapes)); }
            (_, s, Some(_)) => { let s = s.clone(); self.give(&s); }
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
        let Some((slot, does)) = hit else { let say = wants(t.slot); self.tell(say, None); return };
        let next = next_slot(&does, Some(slot));
        self.set_does(does);
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.slot = next; }
    }
    /// Writes a changed step of the open tool.
    pub fn set_does(&mut self, mut does: Does) {
        let Some(id) = self.tool().and_then(|t| t.step) else { return };
        // a shape that does not lie on its way is put there, once a new way or shape is chosen
        if let (Does::Sweep(e), Some(w)) = (&mut does, self.work()) && let Some(Does::Sweep(o)) = w.part.step(id).map(|s| &s.does) && (o.of, o.along, &o.edges) != (e.of, e.along, &e.edges) { e.put = w.lies_off(e); }
        self.change(false, move |p| { if let Some(s) = p.step_mut(id) { let was = s.usual_name(); s.does = does; p.name_anew(id, was); } Ok(()) }).ok();
        let t = self.t;
        if let Some(w) = self.work_mut() { w.paint(t, false); }
    }
    /// Changes the step of the open tool in place.
    pub fn alter_tool(&mut self, f: impl FnOnce(&mut Does)) { let Some(mut d) = self.tool_step().map(|s| s.does.clone()) else { return }; f(&mut d); self.set_does(d); }
    pub fn set_slot(&mut self, s: Slot) { let t = self.t; if let Some(w) = self.work_mut() { if let Some(x) = &mut w.tool { x.slot = Some(s); } w.hot = None; w.paint(t, false); } }
    pub fn clear_slot(&mut self, s: Slot) {
        self.alter_tool(|d| match (s, d) {
            (Slot::Shapes, Does::Extrude(Extrude { shapes, .. }) | Does::Revolve(Revolve { shapes, .. }) | Does::Sweep(Sweep { shapes, .. })) => shapes.clear(),
            (Slot::Way, Does::Sweep(e)) => { e.along = 0; e.edges.clear(); }
            (Slot::Through, Does::Loft(e)) => e.through.clear(),
            (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) => at.clear(),
            (Slot::Open, Does::Shell(e)) => e.open.clear(), (Slot::Faces, Does::Draft(e)) => e.faces.clear(), (Slot::Faces, Does::Project(e)) => e.onto.clear(), (Slot::Drawing, Does::Project(e)) => e.shapes.clear(), (Slot::Rounds, Does::Thread(e)) => e.on.clear(),
            (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => { what.clear(); bodies.clear(); }
            (Slot::To, Does::Combine(e)) => e.to.clear(), (Slot::With, Does::Combine(e)) => e.with.clear(),
            (Slot::Bodies, Does::Split(Split { bodies, .. }) | Does::Move(Move { bodies, .. })) => bodies.clear(),
            (Slot::Spots, Does::Hole(e)) => e.spots.clear(), (Slot::Stops, Does::Curve(e)) => e.stops.clear(),
            _ => {}
        });
        self.set_slot(s);
    }

    pub fn tool_key(&mut self, k: &str) -> bool {
        if self.work().is_some_and(|w| w.sketch.is_some()) { return self.sketch_key(k); }
        let Some(t) = self.tool() else { return false };
        let (id, slot, spot) = (t.id, t.slot, t.spot);
        match k {
            "Enter" => { if self.tool_ready() { self.leave_tool(true); } else if id == "text3d" && self.tool_step().is_none_or(|s| blank(&s.does)) { let typed = self.tool_step().is_none() && !self.last.letters.words.trim().is_empty(); if !typed { self.focus = Some(line_key(0)); } self.tell(if typed { wants(slot) } else { "Type the words first" }, None); } else if let Some(s) = self.tool_step() && blank(&s.does) { self.tell(wants(slot), None); } else if self.tool_step().is_some() { self.tell("It does not work like this yet. The card says why.", None); } true }
            "Del" | "Backspace" if id == "text3d" => true,
            "Del" | "Backspace" => { if let Some(i) = spot { self.alter_tool(|d| match d { Does::Hole(h) if i < h.spots.len() => { h.spots.remove(i); } Does::Curve(c) if i < c.stops.len() => { c.stops.remove(i); } _ => {} }); if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } } else if let Some(s) = slot { self.clear_slot(s); } true }
            // where the tool has a number, digits are typed into it
            "1" | "2" | "3" if id == "sketch" || matches!(slot, Some(Slot::About | Slot::By | Slot::From)) && self.tool_step().is_some_and(|s| s.main().is_none()) => {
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
        if let Some(last) = last { w.hover_text(p, m, &last); return true; }
        let Some(tool) = w.tool.take() else { return false };
        let mut tool = tool;
        if tool.id == "hole" {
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
        if tool.id == "curve" && tool.slot == Some(Slot::Stops) {
            let near = w.stop_near(p, tool.step);
            w.tool = Some(tool);
            let next = if near.is_none() { w.stop_at(p, m.alt, None) } else { None };
            if let Some(x) = &mut w.tool { x.next = next; }
            w.moved = true;
            return true;
        }
        if tool.id == "section" { w.tool = Some(tool); return false; }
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
            ("hole", Some(id)) => { let i = w.spot_near(d.at, Some(id)); if let Some(t) = &mut w.tool { t.spot = i; } i.is_some() }
            ("curve", Some(id)) => { let i = w.stop_near(d.at, Some(id)); if i.is_some() && let Some(t) = &mut w.tool { (t.was, t.spot, t.next) = (t.spot, i, None); } i.is_some() }
            ("text3d", Some(_)) => { let h = w.text_hold(d.at); if let Some(t) = &mut w.tool { t.spot = h.map(|_| 0); if let Some(h) = h { t.hand = h; } } h.is_some() }
            _ => false,
        }
    }
    pub fn tool_drag(&mut self, d: &Drag) {
        let Some(w) = self.work_mut() else { return };
        if w.sketch.is_some() { self.sketch_drag(d); return; }
        let Some(t) = &w.tool else { return };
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
        if t.id == "curve" {
            if !d.moved { return; }
            let Some(q) = w.stop_at(d.at, d.mods.alt, Some(i)) else { return };
            self.change(true, |p| { if let Some(Does::Curve(c)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = c.stops.get_mut(i) { *s = crate::curve::stop(q); } Ok(()) }).ok();
            return;
        }
        let Some(Does::Hole(h)) = w.part.step(id).map(|s| &s.does) else { return };
        let Some(f) = w.frame(&h.on) else { return };
        let Some((p, _)) = w.on_flat(d.at, &f) else { return };
        let (q, g) = w.snap(&h.on.clone(), &f, p, d.mods.alt, Some(i));
        if let Some(t) = &mut w.tool { t.guides = g; }
        self.change(true, |p| { if let Some(Does::Hole(h)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = h.spots.get_mut(i) { *s = Spot { x: whole(q.x), y: whole(q.y) }; } Ok(()) }).ok();
    }
    pub fn tool_up(&mut self, d: &Drag) {
        self.dirty = true;
        let Some(w) = self.work_mut() else { return };
        if w.sketch.is_some() { self.sketch_up(d); return; }
        // a click on a point of a curve
        if !d.moved && w.tool.as_ref().is_some_and(|t| t.id == "curve") { self.stop_click(d.at, d.mods); return; }
        let solid = !w.shown.is_empty();
        let Some(t) = &mut w.tool else { return };
        t.guides.clear();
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
    pub fn tool_stop_draw(&mut self) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.drawn = None; t.guides.clear(); } self.settle(); }

    fn drill(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(t) = &w.tool else { return };
        if let Some(i) = w.spot_near(p, t.step) { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); } return; }
        let Some(u) = w.under(p, false, false) else { return };
        let Sel::Face(f) = &u.what else { return };
        let on = On::Face(*f);
        let Some(fr) = w.frame(&on) else { self.tell("A hole needs a flat face", None); return };
        let q = fr.to_local(u.at);
        let (q, _) = w.snap(&on, &fr, Vec2::new(q.x, q.y), m.alt, None);
        let spot = Spot { x: whole(q.x), y: whole(q.y) };
        let same = matches!(self.tool_step().map(|s| &s.does), Some(Does::Hole(h)) if h.spots.is_empty() || h.on == on || w.frame(&h.on).is_some_and(|g| g.origin().dist(fr.origin()) < 1e-6 && g.z().dist(fr.z()) < 1e-9));
        if t.step.is_some() && same { self.alter_tool(|d| if let Does::Hole(h) = d { if h.spots.is_empty() { h.on = on; } h.spots.push(spot); }); }
        else {
            // another face gets a step of its own, with the same settings
            if t.step.is_some() { self.leave_tool(true); }
            let hole = Hole { on, spots: vec![spot], ..self.last.hole.clone() };
            self.open_step("hole", Does::Hole(hole), Some(Slot::Spots));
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
        if k.starts_with("paper ") { return self.paper_info(k); }
        if k.starts_with("mat ") { return self.stock_info(k); }
        if k.starts_with("norm ") { return self.norms_info(k); }
        let w = self.work()?;
        let b = w.bounds();
        let l = &self.last.letters;
        let long = |n: &Num, min: f64, name: &str| Some(Info { value: w.vals.num(n).unwrap_or(0.0), sign: "", kind: Kind::Length, min, max: 10000.0, sum: None, drives: None, name: name.into() });
        match k {
            "tall" => long(&l.tall, 0.1, "Letter height"),
            "deep" => long(&l.h, 0.0, if l.result == Blend::Cut { "Depth" } else { "Height" }),
            // the hole that the next click makes
            "hole d" | "hole seat" | "hole deep" | "hole h" => {
                let h = &self.last.hole;
                let (k, n) = match k { "hole d" => ("d", &h.d), "hole seat" => ("seat", &h.seat), "hole deep" => ("deep", &h.deep), _ => ("h", h.h.as_ref()?) };
                let (name, sign, kind) = app_doc::Step { does: Does::Hole(h.clone()), ..Default::default() }.about(Key::new(k));
                Some(Info { value: w.vals.num(n).unwrap_or(0.0), sign, kind, min: 0.0, max: 10000.0, sum: None, drives: None, name: name.into() })
            }
            "cut" => { let (lo, hi) = [(b.min.x, b.max.x), (b.min.y, b.max.y), (b.min.z, b.max.z)][w.cut.axis]; Some(Info { value: w.cut.at, sign: "", kind: Kind::Length, min: lo.floor(), max: hi.ceil(), sum: None, drives: None, name: "Position".into() }) }
            _ => None,
        }
    }
    pub fn own_set(&mut self, k: &str, v: f64) {
        if k.starts_with("pic ") { self.pic_number(k, v); return; }
        if k.starts_with("paper ") { self.paper_number(k, v); return; }
        if k.starts_with("mat ") { self.stock_number(k, v); return; }
        if k.starts_with("norm ") { self.norms_number(k, v); return; }
        match k { "cut" => self.set_cut(|c, _| c.at = v), "tall" => self.write(|l| l.tall = whole(v)), "deep" => self.write(|l| l.h = whole(v)),
            "hole d" => self.last.hole.d = whole(v), "hole seat" => self.last.hole.seat = whole(v), "hole deep" => self.last.hole.deep = whole(v), "hole h" => self.last.hole.h = Some(whole(v)), _ => {}
        }
        self.dirty = true;
    }

    /// After a complete build came back: whether what would help really does is tried out next to the window.
    pub fn after_build(&mut self) {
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
    pub fn upto(&self) -> Option<usize> { let id = self.tool.as_ref().and_then(|t| t.step)?; self.part.index(id).map(|i| i + 1) }

    /// A hole of the open step near the pointer.
    fn spot_near(&self, p: Pt, step: Option<u32>) -> Option<usize> {
        let Does::Hole(h) = &self.part.step(step?)?.does else { return None };
        (0..h.spots.len()).filter_map(|i| { let q = self.seen_at(self.spot_at(h, i)?); let d = (q - p).len(); (d < 11.0).then_some((d, i)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// The line a new turned shape goes around: a helper line of the sketch if it has one, else its upright axis.
    fn axis_in(&self, of: u32) -> Axis {
        let l = self.part.step(of).and_then(|s| s.sketch()).and_then(|k| k.entities().iter().find(|e| e.help && k.piece(e.id).is_some_and(|p| p.is_line())).map(|e| e.id.number()));
        Axis::Line((of, l.unwrap_or(EntityId::Y.number())))
    }
}

/// The field that waits next: one that is still empty comes first.
pub fn next_slot(d: &Does, now: Option<Slot>) -> Option<Slot> {
    let empty = |s: &Slot| match (s, d) {
        (Slot::Shapes, Does::Extrude(e)) => e.of == 0, (Slot::Shapes, Does::Revolve(e)) => e.of == 0, (Slot::Shapes, Does::Sweep(e)) => e.of == 0 && e.wire.is_none(), (Slot::Stops, Does::Curve(_)) => now == Some(Slot::On), (Slot::Way, Does::Sweep(e)) => e.along == 0 && e.edges.is_empty(),
        (Slot::Drawing, Does::Project(e)) => e.of == 0, (Slot::Through, Does::Loft(e)) => e.through.len() < 2, (Slot::To, Does::Combine(e)) => e.to.is_empty(), (Slot::With, Does::Combine(e)) => e.with.is_empty(), _ => false,
    };
    let all = slots(d);
    all.iter().copied().find(empty).or(now).or(match d { Does::Revolve(_) => Some(Slot::Line), Does::Combine(_) => Some(Slot::With), Does::Split(_) => Some(Slot::By), _ => all.first().copied() })
}

/// What a field waits for.
pub fn wants(s: Option<Slot>) -> &'static str {
    match s {
        Some(Slot::Drawing) => "Click a sketch", Some(Slot::Shapes) => "Click a closed shape of a sketch", Some(Slot::Line) => "Click a line, an edge or a round face", Some(Slot::Way) => "Click the line or the edge to go along", Some(Slot::Through) => "Click the sketches, one after the other",
        Some(Slot::Edges) => "Click edges, or a face for all of its edges", Some(Slot::Open) => "Click the faces that should be open", Some(Slot::Faces) => "Click the faces", Some(Slot::Rounds) => "Click a bore or a shaft", Some(Slot::Fixed) => "Click the plane or the flat face that stays as it is",
        Some(Slot::What) => "Click a shape, a hole or a body to repeat", Some(Slot::Dir | Slot::Dir2) => "Click an edge or a round face", Some(Slot::About) => "Click a plane or a flat face",
        Some(Slot::To) => "Click the body to keep", Some(Slot::With) => "Click what to join or take away", Some(Slot::Bodies) => "Click a body", Some(Slot::By) => "Click a plane or a flat face to cut with", Some(Slot::From) => "Click a plane or a flat face to begin at",
        Some(Slot::On) => "Click a plane or a flat face to stand on", Some(Slot::Until) => "Click the face it goes up to", Some(Slot::Spots) => "Click where the hole should be", Some(Slot::Stops) => "Click where the curve goes", Some(Slot::Write) => "Click a flat or a round face to write on", Some(Slot::Second) => "Point at the second one", None => "Click a face or an edge",
    }
}

/// An arrow on the stage that changes a number.
#[derive(Clone, Debug)]
pub struct Grip { pub n: N, /** Where the arrow stands now. */ pub at: Vec3, pub dir: Vec3, /** How much the number changes for one millimetre. */ pub gain: f64, pub cut: bool, /** Below zero it turns round: up joins, down cuts. */ pub turns: bool, /** Where its scale begins. */ pub zero: Option<Vec3>, pub place: u64 }

fn grip(n: N, at: Vec3, dir: Vec3, gain: f64, zero: Option<Vec3>) -> Grip { let place = crate::num::place("grip", &n); Grip { n, at, dir, gain, cut: false, turns: false, zero, place } }

pub fn grips(a: &App) -> Vec<Grip> {
    let Some(w) = a.work() else { return vec![] };
    if w.sketch.is_some() || w.flight.is_some() { return vec![]; }
    let val = |id: u32, k: &'static str| { let n = crate::num::doc(id, Key::new(k)); a.info(&n).map(|i| (n, i.value)) };
    if let Some(t) = &w.tool {
        if t.id == "section" && w.cut.open { return vec![grip(N::Own("cut"), w.cut_frame().1, w.cut.dir(), 1.0, None)]; }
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
                let list = app_engine::shape::chosen(&f.plan.regions, &e.shapes).unwrap_or_default();
                let r = list.first()?;
                let p = r.point_inside();
                high(f.frame, Vec2::new(p.x, p.y), &e.to)
            })),
            Does::Simple(e) => one(w.frame(&e.on).and_then(|f| high(f, Vec2::new(w.vals.num(&e.x).ok()?, w.vals.num(&e.y).ok()?), &e.to))),
            Does::Solid(e) if e.shape == Round3::Cone => one(w.frame(&e.on).and_then(|f| { let (n, h) = val(id, "h")?; let v = |x: &Num| w.vals.num(x).unwrap_or(0.0); let b = f.to_world(Vec3::new(v(&e.x), v(&e.y), v(&e.z))); Some(grip(n, b + f.z() * h, f.z(), 1.0, Some(b))) })),
            Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => one(at.iter().rev().find_map(|p| if let Pick::Edge(e) = p { Some(*e) } else { None }).and_then(|e| {
                let (p, d) = w.outward(&e)?;
                let (n, r) = val(id, "r")?;
                Some(grip(n, p + d * r, d, 1.0, Some(p)))
            })),
            Does::Shell(e) => one(e.open.last().and_then(|f| w.face_before(f)).and_then(|(p, d)| { let (n, v) = val(id, "t")?; Some(grip(n, p - d * v, -d, 1.0, Some(p))) })),
            Does::Hole(h) if h.h.is_some() => one(w.spot_at(h, t.spot.unwrap_or(0).min(h.spots.len().saturating_sub(1))).and_then(|p| { let f = w.frame(&h.on)?; let (n, v) = val(id, "h")?; Some(Grip { cut: true, ..grip(n, p - f.z() * v, -f.z(), 1.0, Some(p)) }) })),
            // the letters grow and shrink about their middle
            Does::Letters(_) => one(w.writing_of(id).and_then(|(_, q)| { let (lo, hi) = q.size()?; let (n, _) = val(id, "tall")?; let y = app_engine::letters::base(q.rows, 0, q.tall) + q.tall; let f = q.place(Vec2::new((lo.x + hi.x) * 0.5, y))?; Some(grip(n, f.origin(), f.y(), q.tall / y, None)) })),
            Does::Plane(e) => one(w.frame(&e.from).and_then(|f| { let c = w.plane_middle(&On::Plane(id), &f); let b = f.to_world(Vec3::new(c.x, c.y, 0.0)); let (n, v) = val(id, "d")?; Some(grip(n, b + f.z() * v, f.z(), 1.0, Some(b))) })),
            Does::Curve(e) => w.curve_grips(id, e, t.spot).into_iter().filter_map(|(k, at, dir, gain, zero)| { let n = N::Doc(app_doc::At::Step(id, k)); a.info(&n)?; Some(grip(n, at, dir, gain, zero)) }).collect(),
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
    fn face_before(&self, f: &Face) -> Option<(Vec3, Vec3)> { let (s, i) = Self::face_in(&self.before, f)?; let q = &s.seen.faces[i]; Some((q.spot, q.out)) }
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
        let (Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) = &s.does else { return vec![] };
        let mut out = vec![];
        for b in &self.before {
            let Ok(all) = b.solid.body.edges() else { continue };
            let names = &b.solid.faces;
            let mut hit: Vec<bool> = vec![false; all.len()];
            for p in at {
                match p {
                    Pick::Edge(e) => { let i = all.iter().enumerate().filter(|(_, q)| match (names.get(q.faces[0]), names.get(q.faces[1])) { (Some(a), Some(b)) => *a == e.a && *b == e.b || *a == e.b && *b == e.a, _ => false }).min_by(|a, b| a.1.mid.dist(vec(e.near)).total_cmp(&b.1.mid.dist(vec(e.near)))).map(|x| x.0); if let Some(i) = i { let k = b.chains[i]; for (j, c) in b.chains.iter().enumerate() { hit[j] |= *c == k; } } }
                    Pick::Face(f) => for (j, q) in all.iter().enumerate() { hit[j] |= q.faces.iter().any(|i| names.get(*i) == Some(f)); },
                }
            }
            out.extend(hit.iter().enumerate().filter(|h| *h.1).filter_map(|(j, _)| b.seen.mesh.edges.get(j).map(|e| e.pts.clone())));
        }
        out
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
                    else { let v = v.clamp(if i.min < 0.0 { i.min } else { 0.1f64.max(i.min) }, i.max); if self.set_num(&h.grip.n, v, false).is_ok() { h.value = v; } }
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
    pub fn push_in(&mut self, at: &At, v: f64, text: &str) -> Result<(), String> {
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
