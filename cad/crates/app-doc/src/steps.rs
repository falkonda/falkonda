//! What a part is made of: the steps, each with its numbers and with the names of what it works on.
use ecad_say::{Said, code, say, word};
use crate::case::{Case, Own};
use crate::circuit::Circuit;
use crate::frames::{Cap, Frame, Gusset};
use crate::metal::{Convert, Curl, Flange, Fold, Form, Hem, Morph, Plate, Press, Rule, Stamp};
use crate::names::{Body, Edge, Face};
use crate::machine::{Bar, Coil, Winds};
use crate::gears::Gear;
use crate::plastic::Plastic;
use crate::mould::Mould;
use crate::norms::Norm;
use crate::wood::{Banding, Bond, Cabinet, Chest, Joinery};
use crate::sums::number;
use crate::tree::{Bad, Node, Read, Save};
use crate::{choice, record};
use std::collections::BTreeSet;
use std::sync::Arc;

/// A number as it was typed: `20`, or a sum with parameters such as `reach/2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Num(pub String);
impl From<f64> for Num { fn from(v: f64) -> Self { Num(number(v)) } }
impl From<&str> for Num { fn from(v: &str) -> Self { Num(v.into()) } }
impl Save for Num {
    fn save(&self) -> Node { if self.0.parse::<f64>().is_ok() { Node::Word(self.0.clone()) } else { Node::Text(self.0.clone()) } }
    fn load(n: &Node) -> Read<Self> { n.str().map(|s| Num(s.into())) }
}

/// What is drawn in a sketch.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Drawing(pub app_sketch::Sketch);
impl Save for Drawing {
    fn save(&self) -> Node { Node::Text(self.0.to_text()) }
    fn load(n: &Node) -> Read<Self> { app_sketch::Sketch::from_text(n.str()?).map(Drawing).map_err(|e| Bad(e.why.into())) }
}

/// The cage of a soft form. A step holds it as one, so that keeping many states of a large form for undo costs nothing.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Caged(pub Arc<kern_form::Cage>);
impl Save for Caged {
    fn save(&self) -> Node { Node::Text(self.0.to_text()) }
    fn load(n: &Node) -> Read<Self> { kern_form::Cage::from_text(n.str()?).map(|c| Caged(Arc::new(c))).map_err(|e| Bad(e.into())) }
}

choice! {
    /// A flat place.
    pub enum On { Top = "top", Front = "front", Right = "right", Plane(u32) = "plane", Face(Face) = "face" }
}
choice! {
    /// A line to turn around or to go along.
    pub enum Axis {
        X = "x", Y = "y", Z = "z",
        /// The middle of a round face, or square to a flat one.
        Face(Face) = "face",
        Edge(Edge) = "edge",
        /// A line of a sketch: the step and the number of the line.
        Line((u32, u32)) = "line",
        /// An axis with a step of its own.
        Step(u32) = "step",
    }
}
choice! {
    /// What becomes of a new shape.
    pub enum Blend { Join = "join", Cut = "cut", Common = "common", New = "new", /** Nothing solid: only the skin that its lines leave behind them, open ones too. */ Skin = "surface" }
}
choice! {
    /// How far a shape is pulled.
    pub enum To {
        Far = "far",
        /// Half of it to each side.
        Both = "both",
        /// This much to the other side as well.
        Two(Num) = "two",
        Through = "through",
        Face(Face) = "face",
    }
}
record! {
    /// One closed shape of a sketch, by the lines around it.
    pub struct Region { pub lines: Vec<u32> = vec![], pub at: [f64; 2] = [0.0; 2] }
}

record! {
    /// Where the hand has put a size of a sketch: pixels from what it measures, and the angle on a rim.
    pub struct Put { pub size: u32 = 0, pub off: Option<f64> = None, pub ang: Option<f64> = None, pub out: Option<f64> = None, pub flip: bool = false }
}
choice! {
    /// What a line of a drawing comes from when it is not a plain edge. A curve lies there as a row of arcs: the two numbers say which
    /// one of them the line is, and how many there are.
    pub enum Cast {
        /// One piece of a curved edge.
        Bit((Edge, (u32, u32))) = "bit",
        /// A line of another sketch: its step and its number. With the number 0 the step is a curve in space, and these are its pieces.
        Line(((u32, u32), (u32, u32))) = "line",
        /// Where a round face ends for the eye that looks straight at the drawing.
        Rim((Face, (u32, u32))) = "rim",
        /// Where the paper itself cuts through a face: which of the places where it does, of how many, and then which arc of it.
        Cut(((Face, (u32, u32)), (u32, u32))) = "cut",
    }
}
/// What a line of a drawing follows.
#[derive(Clone, Debug, PartialEq)]
pub enum Source { Edge(Edge), Cast(Cast) }
impl From<Edge> for Source { fn from(e: Edge) -> Self { Self::Edge(e) } }
impl From<Cast> for Source { fn from(c: Cast) -> Self { Self::Cast(c) } }
impl Source {
    /// Whether it needs none of these steps.
    pub fn without(&self, gone: &BTreeSet<u32>) -> bool {
        match self { Self::Edge(e) | Self::Cast(Cast::Bit((e, _))) => !gone.contains(&e.a.step) && !gone.contains(&e.b.step), Self::Cast(Cast::Line(((s, _), _))) => !gone.contains(s), Self::Cast(Cast::Rim((f, _)) | Cast::Cut(((f, _), _))) => !gone.contains(&f.step) }
    }
}
/// A plain edge is written as in the first version of the files: it has three parts, everything else has two.
impl Save for Source {
    fn save(&self) -> Node { match self { Self::Edge(e) => e.save(), Self::Cast(c) => c.save() } }
    fn whole(&self) -> Node { match self { Self::Edge(e) => e.whole(), Self::Cast(c) => c.whole() } }
    fn load(n: &Node) -> Read<Self> { if n.list()?.len() == 3 { Edge::load(n).map(Self::Edge) } else { Cast::load(n).map(Self::Cast) } }
}
record! {
    pub struct Sketch {
        pub on: On = On::Top,
        pub draw: Drawing = Drawing::default(),
        pub puts: Vec<Put> = vec![],
        /// Lines that were projected from the part or from another sketch, by their numbers: they go where that goes.
        pub ties: Vec<(u32, Source)> = vec![],
        pub texts: Vec<Lettering> = vec![],
        pub repeats: Vec<Repeat> = vec![],
    }
}
record! {
    /// Things of a sketch that are repeated in rows or in a ring. The copies are worked out from it, and cannot be changed one by one.
    pub struct Repeat {
        /// Never used twice in a sketch, and less than 32.
        pub id: u32 = 0,
        /// What is repeated, by its numbers. A thing that is gone leaves a 0, so that the others keep their place.
        pub of: Vec<u32> = vec![],
        pub ring: bool = false,
        /// How many there are with the first one, along the row or round the ring.
        pub many: Num = Num::from(3.0),
        /// From one to the next, or from the first to the last.
        pub apart: Num = Num::from(20.0),
        pub total: bool = false,
        /// The row runs along this line, or 0 for the X axis.
        pub along: u32 = 0,
        /// How far it is turned away from there.
        pub toward: Num = Num::from(0.0),
        /// Rows beside the first one. One is none.
        pub rows: Num = Num::from(1.0),
        pub gap: Num = Num::from(20.0),
        /// The direction of these, seen from the first row.
        pub across: Num = Num::from(90.0),
        /// The middle of a ring: something round or a point. 0 is the origin.
        pub on: u32 = 0,
        /// How far round it goes. 360 is once all around.
        pub over: Num = Num::from(360.0),
        /// The copies of a ring keep their direction.
        pub upright: bool = false,
        /// Copies that are left out, by their place in the row and their row.
        pub skip: Vec<(u32, u32)> = vec![],
    }
}
record! {
    /// A text in a sketch. Its letters are closed shapes like everything else that is drawn there.
    pub struct Lettering {
        /// Never used twice in a sketch, and less than 1024.
        pub id: u32 = 0,
        /// What it stands on, by its number: a point, or a line or a curve that it follows.
        pub on: u32 = 0,
        /// Lines stand below each other. A sum in braces shows its value: `{width}`.
        pub words: String = String::new(),
        /// How high a capital letter is.
        pub tall: Num = Num::from(10.0),
        pub stroke: Stroke = Stroke::Normal,
        /// Whether it begins, has its middle or ends at its point, or at the beginning, the middle or the end of its line.
        pub stand: Stand = Stand::Left,
        /// It runs against its line, and so stands on the other side of it.
        pub back: bool = false,
        /// As it looks in a mirror, for stamps and moulds.
        pub mirrored: bool = false,
        /// How far it stands over its line.
        pub lift: Num = Num::from(0.0),
        /// How far it is moved along its line.
        pub shift: Num = Num::from(0.0),
        /// More room between two letters.
        pub gap: Num = Num::from(0.0),
        /// Its direction where it stands on a point.
        pub turn: Num = Num::from(0.0),
    }
}
choice! {
    /// Where a wall stands, seen from the lines it was drawn with.
    pub enum Stands { /** As much on one side as on the other. */ Middle = "middle", /** Outside of what is closed, to the right of what is open. */ Out = "out", /** On the other side. */ In = "in" }
}
record! {
    pub struct Extrude {
        pub of: u32 = 0,
        /// None means everything that is closed.
        pub shapes: Vec<Region> = vec![],
        /// Only a wall of this thickness along the lines, which need not be closed then.
        pub thin: Option<Num> = None,
        pub stands: Stands = Stands::Middle,
        /// The lines that get a wall. None means the edges of the shapes, or all lines where no shape was picked either.
        pub lines: Vec<u32> = vec![],
        /// How far from its sketch it begins, the way it is pulled.
        pub start: Num = Num::from(0.0),
        pub h: Num = Num::from(10.0),
        pub to: To = To::Far,
        pub flip: bool = false,
        pub taper: Num = Num::from(0.0),
        pub result: Blend = Blend::Join,
    }
}
choice! {
    /// Which way a rib grows from its lines.
    pub enum Grows { /** In the plane of its sketch, to one side. */ Along = "along", /** Straight away from the sketch, as in a grid of ribs in a box. */ Down = "down" }
}
record! {
    /// A thin wall from a line to wherever the part stops it. Its open ends run on until they meet the part.
    pub struct Rib {
        pub of: u32 = 0,
        /// None means all lines of the sketch.
        pub lines: Vec<u32> = vec![],
        pub t: Num = Num::from(2.0),
        pub stands: Stands = Stands::Middle,
        pub grows: Grows = Grows::Along,
        pub flip: bool = false,
        /// How much thicker it gets towards the part, on each side.
        pub taper: Num = Num::from(0.0),
    }
}
choice! {
    /// What a drawing leaves where it is projected onto a face.
    pub enum Print { /** Only its lines. */ Lines = "lines", /** A floor that follows the face, below it. */ In = "in", /** The same above it. */ Out = "out" }
}
record! {
    /// A drawing cast straight onto the part, whatever form the faces there have.
    pub struct Project {
        pub of: u32 = 0,
        /// None means all of it.
        pub shapes: Vec<Region> = vec![],
        /// Only these faces take it. None means what it meets first.
        pub onto: Vec<Face> = vec![],
        pub how: Print = Print::Lines,
        /// How far in or out, measured the way it is projected.
        pub h: Num = Num::from(0.5),
        pub flip: bool = false,
    }
}
record! {
    pub struct Revolve {
        pub of: u32 = 0,
        pub shapes: Vec<Region> = vec![],
        /// As for an extrude.
        pub thin: Option<Num> = None,
        pub stands: Stands = Stands::Middle,
        pub lines: Vec<u32> = vec![],
        pub axis: Axis = Axis::X,
        pub angle: Num = Num::from(360.0),
        pub flip: bool = false,
        pub result: Blend = Blend::Join,
    }
}
record! {
    pub struct Sweep {
        pub of: u32 = 0,
        pub shapes: Vec<Region> = vec![],
        /// The sketch with the way, and its lines; none means all.
        pub along: u32 = 0,
        pub lines: Vec<u32> = vec![],
        pub edges: Vec<Edge> = vec![],
        /// A round wire of this diameter in place of a sketch.
        pub wire: Option<Num> = None,
        /// How thick the wall of the wire is, which makes it a tube.
        pub wall: Option<Num> = None,
        /// The sketch lies anywhere: its zero is put at the beginning of the way, and square to it.
        pub put: bool = false,
        /// Around a helix the shape stands in the plane through the axis, like the form of a thread, and not square to the way.
        pub axial: bool = false,
        pub result: Blend = Blend::Join,
    }
}
/// What runs along a curve from a formula.
pub const RUNS: &str = "t";

choice! {
    /// How a curve in space runs.
    pub enum Bow {
        /// Around an axis and along it. With another diameter at its end it is a cone.
        Helix = "helix",
        /// Flat, wider with every turn.
        Spiral = "spiral",
        /// Through places.
        Through = "through",
        /// As sums say: where it is for every `t`.
        Formula = "formula",
        /// Straight lines between places, any two of them: what a frame is drawn with.
        Net = "net",
    }
}
choice! {
    /// How a line goes on from one of its points to the next.
    pub enum Leg { Straight = "straight", Smooth = "smooth" }
}
record! {
    /// A point of a line in space.
    pub struct Stop {
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub z: Num = Num::from(0.0),
        /// It holds on to this end of an edge, a line or a curve, and its numbers count from there.
        pub tie: Option<Tip> = None,
        /// How it goes on from here, where that is not as the whole line does.
        pub leg: Option<Leg> = None,
        /// A radius of its own for the corner here.
        pub round: Option<Num> = None,
    }
}
record! {
    /// A straight line between two points of a net. Its number is never used twice in it.
    pub struct Strut { pub id: u32 = 0, pub a: u32 = 0, pub b: u32 = 0 }
}
impl Curve {
    /// Whether its points are places in space that were clicked.
    pub fn has_stops(&self) -> bool { matches!(self.how, Bow::Through | Bow::Net) }
    /// Draws a line between two points of a net, unless there is one.
    pub fn rod(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (a.min(b) as u32, a.max(b) as u32);
        if a == b || b as usize >= self.stops.len() || self.rods.iter().any(|r| (r.a.min(r.b), r.a.max(r.b)) == (a, b)) { return false; }
        let id = self.rods.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        self.rods.push(Strut { id, a, b });
        true
    }
    /// Takes a point away, with the lines that end in it.
    pub fn drop_stop(&mut self, i: usize) {
        if i >= self.stops.len() { return; }
        self.stops.remove(i);
        let i = i as u32;
        self.rods.retain(|r| r.a != i && r.b != i);
        for r in &mut self.rods { for p in [&mut r.a, &mut r.b] { if *p > i { *p -= 1; } } }
    }
    /// The pieces between the points of a line in space.
    pub fn legs(&self) -> usize { if self.closed { self.stops.len() } else { self.stops.len().saturating_sub(1) } }
    pub fn is_straight(&self, leg: usize) -> bool { self.stops.get(leg).and_then(|s| s.leg.as_ref()).map_or(self.straight, |l| *l == Leg::Straight) }
    /// Whether two straight pieces meet at this point, so that it can be round.
    pub fn is_corner(&self, i: usize) -> bool { let n = self.stops.len(); n > 2 && i < n && (self.closed || i > 0 && i + 1 < n) && self.is_straight((i + n - 1) % n) && self.is_straight(i) }
}
record! {
    /// A line in space, to lead a shape along.
    pub struct Curve {
        pub on: On = On::Top,
        pub how: Bow = Bow::Helix,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub d: Num = Num::from(20.0),
        /// The diameter at the end of a helix.
        pub d2: Option<Num> = None,
        /// How far one turn goes: along the axis, or outwards in a spiral.
        pub pitch: Num = Num::from(5.0),
        pub h: Num = Num::from(30.0),
        /// How often it goes round. A spiral has these; a helix goes by them in place of the pitch where `counted` is set.
        pub n: Num = Num::from(4.0),
        pub counted: bool = false,
        /// Where on the circle it begins.
        pub turn: Num = Num::from(0.0),
        pub left: bool = false,
        /// Down in place of up.
        pub flip: bool = false,
        pub stops: Vec<Stop> = vec![],
        /// The lines of a net.
        pub rods: Vec<Strut> = vec![],
        /// Straight from place to place, with corners of this radius.
        pub straight: bool = false,
        pub r: Num = Num::from(0.0),
        pub closed: bool = false,
        /// The sums of a formula, with `t` for what runs from `low` to `high`. Angles in them are in degrees.
        pub fx: Num = "t / 5".into(),
        pub fy: Num = code("10 * sin(2 * t)").into(),
        pub fz: Num = "0".into(),
        pub low: Num = Num::from(0.0),
        pub high: Num = Num::from(360.0),
    }
}
record! {
    pub struct Loft {
        pub through: Vec<u32> = vec![], pub ruled: bool = false, pub result: Blend = Blend::Join,
        /// Edges that a surface begins at before the first line, and those it ends at after the last one. It goes over into the faces beside them.
        pub a: Rail = Rail::default(), pub b: Rail = Rail::default(),
    }
}

choice! { pub enum Outline { Rect = "rect", Circle = "circle", Slot = "slot" } }
record! {
    /// A block, a cylinder or a slot, drawn straight on a face or a plane.
    pub struct Simple {
        pub on: On = On::Top,
        pub shape: Outline = Outline::Rect,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub w: Num = Num::from(20.0),
        pub l: Num = Num::from(12.0),
        pub d: Num = Num::from(14.0),
        /// Corners of a rectangle.
        pub r: Num = Num::from(0.0),
        pub h: Num = Num::from(10.0),
        pub to: To = To::Far,
        pub flip: bool = false,
        pub result: Blend = Blend::Join,
    }
}
choice! { pub enum Round3 { Ball = "ball", Cone = "cone", Ring = "ring" } }
record! {
    pub struct Solid {
        pub on: On = On::Top,
        pub shape: Round3 = Round3::Ball,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub z: Num = Num::from(0.0),
        pub d: Num = Num::from(20.0),
        /// The upper end of a cone, or how thick a ring is.
        pub d2: Num = Num::from(0.0),
        pub h: Num = Num::from(20.0),
        pub result: Blend = Blend::Join,
    }
}

record! {
    /// A soft form, held by a cage of flat faces that is pushed and pulled like clay.
    pub struct Clay {
        /// The cage is given as seen from there.
        pub on: On = On::Top,
        pub cage: Caged = Caged::default(),
        pub result: Blend = Blend::New,
    }
}

choice! {
    /// What the hole is for.
    pub enum Fit {
        /// The size in `d`.
        Plain = "plain",
        /// Lets the screw through.
        Clear = "clear",
        /// The screw holds in it.
        Thread = "thread",
        /// A brass insert is melted into it, and the screw holds in that.
        Insert = "insert",
        /// A pipe or its fitting is screwed into it. `screw` then names a pipe thread, such as `G 1/4`.
        Pipe = "pipe",
    }
}
choice! { pub enum Head { None = "none", Sunk = "sunk", Cone = "cone" } }
record! { pub struct Spot { pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0) } }
record! { pub struct Circle { pub d: Num = Num::from(50.0), pub n: Num = Num::from(6.0), pub turn: Num = Num::from(0.0) } }
record! {
    pub struct Hole {
        pub on: On = On::Top,
        pub spots: Vec<Spot> = vec![],
        /// The holes stand on a circle around each spot.
        pub circle: Option<Circle> = None,
        pub fit: Fit = Fit::Clear,
        /// `M4` and so on, for a screw.
        pub screw: String = "M4".into(),
        pub head: Head = Head::Sunk,
        pub d: Num = Num::from(8.0),
        /// The seat: how wide and how deep, where no screw says it.
        pub seat: Num = Num::from(14.0),
        pub deep: Num = Num::from(5.0),
        /// How far it goes in; none means through.
        pub h: Option<Num> = None,
        /// A hole at every point of this sketch, and not at `spots`. 0 for none.
        pub of: u32 = 0,
        /// Only at these points of it, each a line and what of it: 0 its middle or a lone point, 1 and 2 its ends, 3 halfway along it. None means at all that stand alone; where there are none of them, in the middle of every circle, and
        /// where there is no circle either, at the ends of all lines.
        pub dots: Vec<(u32, u32)> = vec![],
        /// It goes out of the front of the flat place and not into it.
        pub flip: bool = false,
        /// The whole angle of a bore that becomes narrower on its way in.
        pub taper: Option<Num> = None,
        /// Such a bore is as wide as `d` at its narrow end, and not at its mouth.
        pub small: bool = false,
    }
}

choice! { pub enum Pick { Edge(Edge) = "edge", Face(Face) = "face" } }
record! { pub struct Round { pub at: Vec<Pick> = vec![], pub r: Num = Num::from(1.5), /** Its curve runs into the faces without a jump in curvature; `r` is then how far it reaches into them. */ pub smooth: bool = false, /** The radius changes along the edge. */ pub vary: Option<Vary> = None, /** It ends with the chosen edges, also where they go on smoothly. */ pub ends: bool = false } }
record! {
    /// How the radius of a round changes from the start of a run of edges to its end. The start is the lower end, else
    /// the left one, else the front one. A run that comes back to its start has only the places between.
    pub struct Vary {
        /// The radius at the end.
        pub to: Num = Num::from(1.5),
        pub by: Vec<Width> = vec![],
        /// Without a kink in the size: it is level at both ends and at every largest and smallest one.
        pub soft: bool = false,
    }
}
record! { /** A radius at a place of the run, in percent of its length. */ pub struct Width { pub at: Num = Num::from(50.0), pub r: Num = Num::from(1.5) } }
record! {
    /// One size on both sides, a second one for the other side, or an angle to the side that the size lies on.
    pub struct Chamfer { pub at: Vec<Pick> = vec![], pub r: Num = Num::from(1.0), pub other: Option<Num> = None, pub angle: Option<Num> = None, /** The size with the angle lies on the other side. */ pub turn: bool = false, /** It ends with the chosen edges, also where they go on smoothly. */ pub ends: bool = false }
}
record! { pub struct Shell { pub open: Vec<Face> = vec![], pub t: Num = Num::from(2.0) } }
record! {
    /// Faces that are taken away. Those around them close the gap.
    pub struct Erase { pub faces: Vec<Face> = vec![] }
}
record! {
    /// Faces that move along their normals, outwards or inwards if `d` is negative. Those around them follow.
    pub struct Push { pub faces: Vec<Face> = vec![], pub d: Num = Num::from(2.0) }
}
record! {
    /// Lines on faces that divide them. The body stays as it is, and each part is a face of its own from then on.
    pub struct Score {
        pub faces: Vec<Face> = vec![],
        /// Lines of this sketch, which go straight through; none means all of them. 0 if something else divides.
        pub of: u32 = 0,
        pub lines: Vec<u32> = vec![],
        /// The lines go only one way from their sketch: into what it is drawn on, or out of it with `flip`.
        pub one: bool = false,
        pub flip: bool = false,
        /// A plane, also that of a flat face, or a curved face as far as it goes.
        pub by: Option<On> = None,
        /// All faces of a surface. It is kept.
        pub with: Option<Body> = None,
    }
}
record! {
    /// One of two things that meet: lines of a sketch, which reach as far as they have to on both sides of it, faces, a plane, or a surface.
    pub struct Party {
        pub faces: Vec<Face> = vec![],
        /// Lines of this sketch; none means all of them. 0 if it is something else.
        pub of: u32 = 0,
        pub lines: Vec<u32> = vec![],
        /// A plane that no face lies in.
        pub by: Option<On> = None,
        /// All faces of a surface. It is kept.
        pub with: Option<Body> = None,
    }
}
impl Party {
    pub fn is_empty(&self) -> bool { self.faces.is_empty() && self.of == 0 && self.by.is_none() && self.with.is_none() }
}
record! {
    /// The curve in space where two things meet. Seen along the first sketch it looks like that one, and along the second like the other.
    pub struct Meet { pub a: Party = Party::default(), pub b: Party = Party::default(), /** Which one, where they meet in several: the longest is 0. */ pub which: u32 = 0 }
}
choice! {
    /// How a bridge goes over into the curve it begins at.
    pub enum Joint {
        /// They only touch, with a corner.
        Touch = "touch",
        /// In the same direction.
        Flow = "flow",
        /// In the same direction and with the same bend, so that no eye sees where one ends.
        Bend = "bend",
    }
}
record! {
    /// An end of a curve.
    pub struct Tip {
        pub edge: Option<Edge> = None,
        /// Where it is no edge: a sketch with this line, or a curve in space.
        pub of: u32 = 0,
        pub line: u32 = 0,
        /// The end where it stops, not that where it begins.
        pub last: bool = false,
        pub how: Joint = Joint::Bend,
        /// How long it keeps to the direction there, in percent of what looks best.
        pub pull: Num = Num::from(100.0),
    }
}
impl Tip {
    pub fn is_empty(&self) -> bool { self.edge.is_none() && self.of == 0 }
    /// Whether both are an end of the same thing, and the same end.
    pub fn same(&self, o: &Tip) -> bool { !self.is_empty() && (self.edge, self.of, self.line, self.last) == (o.edge, o.of, o.line, o.last) }
}
record! {
    /// A curve in space from the end of one to the end of another.
    pub struct Bridge {
        pub a: Tip = Tip::default(),
        pub b: Tip = Tip::default(),
        /// The two it joins belong to it, so that all three are one way.
        pub whole: bool = false,
    }
}
record! {
    /// A line that a surface begins at or runs through: edges in a row, all lines of a sketch, or a curve in space.
    pub struct Rail {
        pub edges: Vec<Edge> = vec![],
        /// Where it is no edge: the sketch or the curve.
        pub of: u32 = 0,
        /// How the surface goes over into the face beside its edges.
        pub how: Joint = Joint::Bend,
        /// How far it keeps the direction of that, in percent of what looks best.
        pub pull: Num = Num::from(100.0),
    }
}
impl Rail {
    pub fn is_empty(&self) -> bool { self.edges.is_empty() && self.of == 0 }
}
record! {
    /// A surface from one line to another. Lines that run along with it lead it.
    pub struct Span { pub a: Rail = Rail::default(), pub b: Rail = Rail::default(), pub along: Vec<Rail> = vec![], /** It becomes one with the surfaces whose open edges it touches. */ pub sew: bool = true }
}
record! {
    /// A surface through two families of lines that cross each other.
    pub struct Net { pub a: Vec<Rail> = vec![], pub b: Vec<Rail> = vec![], /** It becomes one with the surfaces whose open edges it touches. */ pub sew: bool = true }
}
record! {
    /// An open edge of a surface that moves onto another line. The surface bends along with it as far as `reach`.
    pub struct Match { pub edges: Vec<Edge> = vec![], pub to: Rail = Rail::default(), /** In percent of the way across the face. */ pub reach: Num = Num::from(100.0), pub sew: bool = false }
}
record! {
    /// Surfaces that get back what was cut away from them.
    pub struct Untrim { pub edges: Vec<Edge> = vec![], /** All open edges and holes of these. */ pub bodies: Vec<Body> = vec![] }
}
record! {
    /// Faces that give way to the surface of another face or to a plane.
    pub struct Swap { pub faces: Vec<Face> = vec![], pub by: Option<On> = None }
}
record! {
    /// A surface without thickness: a copy of faces, or what lies within closed shapes of a sketch.
    pub struct Sheet { pub of: u32 = 0, /** None means all of it. */ pub shapes: Vec<Region> = vec![], pub faces: Vec<Face> = vec![], /** How far before them it lies, or behind if negative. */ pub d: Num = Num::from(0.0) }
}
record! {
    /// Surfaces that go on beyond their open edges, or end earlier if `d` is negative.
    pub struct Extend { pub edges: Vec<Edge> = vec![], /** All open edges of these. */ pub bodies: Vec<Body> = vec![], pub d: Num = Num::from(10.0) }
}
impl Patch {
    /// How it goes over at the edges that say nothing else.
    pub fn usual(&self) -> Joint { if !self.smooth { Joint::Touch } else if self.bend { Joint::Bend } else { Joint::Flow } }
    pub fn how(&self, e: &Edge) -> Joint { self.odd.iter().find(|o| o.0 == *e).map_or_else(|| self.usual(), |o| o.1.clone()) }
    /// Whether it follows a face anywhere, so that it can swell.
    pub fn follows(&self) -> bool { self.smooth || self.odd.iter().any(|o| o.1 != Joint::Touch) }
}
record! {
    /// A surface over closed runs of open edges.
    pub struct Patch {
        pub edges: Vec<Edge> = vec![],
        /** All openings of these. */ pub bodies: Vec<Body> = vec![],
        /// It goes over into the faces beside its edges without a kink.
        pub smooth: bool = false,
        /// Also with equal curvature, so that no eye sees where one ends. Only with `smooth`.
        pub bend: bool = false,
        /// Edges that go over in another way than the rest.
        pub odd: Vec<(Edge, Joint)> = vec![],
        /// Sketches and curves in space that it runs through.
        pub through: Vec<u32> = vec![],
        /// How far a smooth one swells, in percent; 100 is round.
        pub bulge: Num = Num::from(100.0),
        /// It becomes one with the surfaces around it, and solid where that closes.
        pub sew: bool = true,
    }
}
record! {
    /// Strips of straight lines that stand on edges.
    pub struct Ruled {
        pub edges: Vec<Edge> = vec![],
        /** All open edges of these. */ pub bodies: Vec<Body> = vec![],
        pub d: Num = Num::from(10.0),
        /// Counted from the face beside the edge: 0 goes on like it, 90 stands upright on it. With `dir` it leans away from that.
        pub angle: Num = Num::from(0.0),
        /// The strip goes this way everywhere.
        pub dir: Option<Axis> = None,
        pub flip: bool = false,
        /// It counts from the face on the other side of the edges.
        pub other: bool = false,
        /// It becomes one with the surface whose open edges it stands on.
        pub sew: bool = true,
    }
}
record! {
    /// Surfaces that become solid by a thickness.
    pub struct Thicken {
        pub bodies: Vec<Body> = vec![],
        pub t: Num = Num::from(2.0),
        /// `Out` is before the surface: outside of a closed line, or where its faces look.
        pub stands: Stands = Stands::Out,
        pub result: Blend = Blend::New,
    }
}
record! {
    /// Surfaces that become one along their common edges. What is closed then is solid.
    pub struct Sew { pub bodies: Vec<Body> = vec![], /** Edges closer than this belong together. */ pub gap: Num = Num::from(0.01) }
}
record! { pub struct Draft { pub faces: Vec<Face> = vec![], pub from: On = On::Top, pub angle: Num = Num::from(2.0) } }
record! {
    /// Threads in bores and on shafts. They are only drawn, unless they are cut for real.
    pub struct Thread {
        pub on: Vec<Face> = vec![],
        /// `M6`, or nothing for the one that goes with the face.
        pub size: String = String::new(),
        /// How far one turn goes; none means what is usual for the size.
        pub pitch: Option<Num> = None,
        /// How far it runs from the end where it begins; none means all of the face.
        pub len: Option<Num> = None,
        pub left: bool = false,
        /// It begins at the other end.
        pub flip: bool = false,
        pub real: bool = false,
    }
}

choice! {
    /// Where the lines of a text begin, have their middle or end: at the place of the text.
    pub enum Stand { Left = "left", Middle = "middle", Right = "right" }
}
choice! { pub enum Stroke { Thin = "thin", Normal = "normal", Bold = "bold" } }
record! {
    /// Letters cut into a face or raised on it. The face may be round.
    pub struct Letters {
        pub on: On = On::Top,
        /// Lines stand below each other. A sum in braces shows its value: `{width}`.
        pub words: String = String::new(),
        /// How high a capital letter is.
        pub tall: Num = Num::from(6.0),
        /// How deep they go in, or how far they stand out.
        pub h: Num = Num::from(0.4),
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub turn: Num = Num::from(0.0),
        pub stand: Stand = Stand::Middle,
        pub stroke: Stroke = Stroke::Normal,
        pub result: Blend = Blend::Cut,
    }
}

record! { pub struct Ring { pub axis: Axis = Axis::Z, pub n: Num = Num::from(4.0), pub turn: Num = Num::from(360.0) } }
record! {
    pub struct Grid {
        pub a: Axis = Axis::X, pub n: Num = Num::from(3.0), pub gap: Num = Num::from(20.0),
        pub b: Axis = Axis::Y, pub m: Num = Num::from(1.0), pub gap2: Num = Num::from(20.0),
    }
}
choice! { pub enum Array { Ring(Ring) = "ring", Grid(Grid) = "grid" } }
record! {
    pub struct Pattern {
        pub what: Vec<u32> = vec![], pub bodies: Vec<Body> = vec![], pub how: Array = Array::Ring(Ring::default()),
        /// Copies that are left out, by their place in both directions; `(0, 0)` is what was there before. A ring has only the first.
        pub skip: Vec<(u32, u32)> = vec![],
        /// Copies that are not like the others.
        pub other: Vec<Other> = vec![],
    }
}
record! {
    /// How one copy of a pattern differs: it stands elsewhere, or has other sizes.
    pub struct Other {
        pub at: (u32, u32) = (0, 0),
        /// Away from the place the pattern gives it, along the axes of the space.
        pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub z: Num = Num::from(0.0),
        pub own: Vec<Instead> = vec![],
    }
}
record! {
    /// A number of a repeated step that is another one here: the step, the name of the number, and which one where there are several.
    pub struct Instead { pub of: u32 = 0, pub key: String = String::new(), pub no: u32 = 0, pub is: Num = Num::from(0.0) }
}
record! { pub struct Mirror { pub what: Vec<u32> = vec![], pub bodies: Vec<Body> = vec![], pub about: On = On::Right, pub join: bool = true } }
record! { pub struct Combine { pub to: Vec<Body> = vec![], pub with: Vec<Body> = vec![], pub result: Blend = Blend::Join, pub keep: bool = false } }
record! { pub struct Split { pub bodies: Vec<Body> = vec![], pub by: On = On::Right, /** A surface that cuts instead of `by`. It is kept. */ pub with: Option<Body> = None, /** Lines of this sketch cut instead, straight through; 0 if something else does. */ pub of: u32 = 0, pub one: bool = false, pub flip: bool = false } }
record! {
    pub struct Move {
        pub bodies: Vec<Body> = vec![],
        pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub z: Num = Num::from(0.0),
        pub axis: Axis = Axis::Z, pub turn: Num = Num::from(0.0),
        /// In percent. The bodies grow or shrink around the middle of their mass, before they turn and move.
        pub size: Num = Num::from(100.0),
        /// Each direction has its own size, `sx`, `sy` and `sz`, and `size` does not count.
        pub each: bool = false,
        pub sx: Num = Num::from(100.0), pub sy: Num = Num::from(100.0), pub sz: Num = Num::from(100.0),
        pub copy: bool = false,
    }
}
choice! {
    /// What is done to a body between two planes.
    pub enum Flexing { Bend = "bend", Twist = "twist", Taper = "taper", Stretch = "stretch" }
}
choice! {
    /// Which end of a flexed body stays where it is.
    pub enum Stays { Start = "start", Middle = "middle", End = "end" }
}
choice! {
    /// What keeps its length when a body is bent.
    pub enum Keeps { Inner = "inner", Middle = "middle", Outer = "outer" }
}
record! {
    /// Bends, twists, tapers or stretches bodies between two planes. What lies outside of them goes along as it is.
    pub struct Flex {
        pub bodies: Vec<Body> = vec![],
        pub how: Flexing = Flexing::Bend,
        /// The direction along the bodies. X, Y and Z go through the middle of them.
        pub axis: Axis = Axis::Z,
        /// How far the two planes are from the ends of the bodies, so that a bend of all of it stays one when they become longer.
        pub from: Num = Num::from(0.0),
        pub upto: Num = Num::from(0.0),
        /// How far it is bent or twisted.
        pub turn: Num = Num::from(90.0),
        /// The direction of the bend, as an angle about the axis.
        pub side: Num = Num::from(0.0),
        /// How wide the end of a taper is, in percent.
        pub size: Num = Num::from(50.0),
        /// The taper is in one direction only, that of `side`.
        pub one: bool = false,
        /// How much longer it gets.
        pub more: Num = Num::from(10.0),
        pub keeps: Keeps = Keeps::Middle,
        pub stays: Stays = Stays::Start,
    }
}
choice! {
    /// What is done to a body that is only triangles.
    pub enum Netting { /** A solid or a surface becomes one. */ Make = "make", Mend = "mend", Fewer = "fewer", Calm = "smooth", /** It becomes a solid with faces and edges. */ Solid = "solid" }
}
record! {
    /// Work on meshes: bodies that are only triangles.
    pub struct Meshed {
        pub bodies: Vec<Body> = vec![],
        pub act: Netting = Netting::Mend,
        /// How far the triangles may lie from what they stand for.
        pub off: Num = Num::from(0.05),
        /// How many triangles are left, if it goes by that.
        pub n: Num = Num::from(10000.0),
        pub count: bool = true,
        /// Only holes up to this wide are closed, or all.
        pub holes: Option<Num> = None,
        /// Loose crumbs stay.
        pub crumbs: bool = false,
        /// How much noise is taken out.
        pub much: Num = Num::from(30.0),
        /// Edges that turn by more than this stay sharp.
        pub keep: Num = Num::from(40.0),
        /// No place moves farther than this.
        pub most: Option<Num> = None,
        /// Holes and rounds are found again behind the triangles of a solid.
        pub round: bool = true,
    }
}
choice! {
    /// A point that something goes by.
    pub enum Spot3 {
        /// Where X, Y and Z are nothing.
        Zero = "zero",
        /// The ends of an edge, and the place halfway along it.
        Start(Edge) = "start", End(Edge) = "end", Middle(Edge) = "middle",
        /// The middle of a round edge.
        Centre(Edge) = "centre",
        /// The middle of a ball, and of what lies around a flat face.
        Face(Face) = "face",
        /// A point of a sketch: the step, a line of it, and what of that: 0 its middle or a lone point, 1 and 2 its ends, 3 halfway along it.
        Dot((u32, (u32, u32))) = "dot",
        /// A point with a step of its own.
        Step(u32) = "step",
    }
}
choice! {
    pub enum Lies {
        /// At a distance from another flat place, and tilted from it.
        Off = "off",
        /// Through three points.
        Three = "three",
        /// Touching a round face, along the flat place `from` and turned around the face by `angle`.
        Touch = "touch",
        /// Halfway between two flat places. Where they are not parallel it halves the angle between them.
        Midway = "midway",
        /// Square to a line, at a point of it.
        Square = "square",
    }
}
record! {
    pub struct Plane {
        pub from: On = On::Top, pub d: Num = Num::from(10.0), pub about: Axis = Axis::X, pub angle: Num = Num::from(0.0),
        pub how: Lies = Lies::Off,
        /// The points it goes through: three, or the one where it stands square to `about`.
        pub at: Vec<Spot3> = vec![],
        pub touch: Option<Face> = None,
        /// The second of two places that it lies between.
        pub to: Option<On> = None,
        /// It touches on the other side, or halves the other angle.
        pub flip: bool = false,
    }
}
choice! {
    pub enum Rod {
        /// The middle of something round, or a straight line: `of`.
        Along = "along",
        /// Through two points.
        Two = "two",
        /// Where two flat places meet.
        Cross = "cross",
        /// Through a point, square to a flat place.
        Square = "square",
    }
}
record! {
    /// An axis to turn things around, to repeat them along or to measure from.
    pub struct Axle { pub how: Rod = Rod::Along, pub of: Option<Axis> = None, pub at: Vec<Spot3> = vec![], pub a: Option<On> = None, pub b: Option<On> = None }
}
choice! {
    pub enum Mark {
        /// As far from the first of `at` as `x`, `y` and `z` say.
        Off = "off",
        /// Halfway between two points.
        Between = "between",
        /// Where a line goes through a flat place.
        Cross = "cross",
    }
}
record! {
    /// A point to build on.
    pub struct Point {
        pub how: Mark = Mark::Off, pub at: Vec<Spot3> = vec![],
        pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub z: Num = Num::from(0.0),
        pub of: Option<Axis> = None, pub on: Option<On> = None,
    }
}
record! { pub struct File { pub name: String = String::new(), pub data: Arc<String> = Arc::default(), /** What it calls its solids, how they look and what they are made of is known here. */ pub seen: bool = false } }
/// How the data of a file begins that holds meshes. Each stands on a line of its own after it, as `kern_mesh::pack` writes it.
pub const MESH: &str = "MESH\n";
impl File { /** It holds bodies of triangles, and no STEP. */ pub fn is_mesh(&self) -> bool { self.data.starts_with(MESH) } }
record! {
    /// A picture to draw over. It lies on a flat place, in its true size, and changes nothing of the part.
    pub struct Image {
        pub on: On = On::Top,
        pub name: String = String::new(),
        /// The file itself, PNG or JPEG, as letters.
        pub data: Arc<String> = Arc::default(),
        /// How many points it has across and down, as it is looked at.
        pub size: (u32, u32) = (1, 1),
        pub w: Num = Num::from(100.0),
        pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub turn: Num = Num::from(0.0),
        /// How much of what is behind it shows, in percent.
        pub clear: u32 = 30,
        pub flip: bool = false,
        /// It shows through the part.
        pub over: bool = false,
    }
}

choice! {
    pub enum Does {
        Sketch(Sketch) = "sketch", Extrude(Extrude) = "extrude", Revolve(Revolve) = "revolve", Sweep(Sweep) = "sweep", Loft(Loft) = "loft",
        Simple(Simple) = "simple", Solid(Solid) = "solid", Clay(Clay) = "form", Letters(Letters) = "letters", Project(Project) = "project", Rib(Rib) = "rib", Sheet(Sheet) = "sheet", Thicken(Thicken) = "thicken", Sew(Sew) = "sew", Extend(Extend) = "extend", Patch(Patch) = "patch", Ruled(Ruled) = "ruled", Span(Span) = "blend", Net(Net) = "net", Match(Match) = "match", Untrim(Untrim) = "untrim", Hole(Hole) = "hole",
        Round(Round) = "round", Chamfer(Chamfer) = "chamfer", Shell(Shell) = "shell", Draft(Draft) = "draft", Erase(Erase) = "erase", Swap(Swap) = "swap", Push(Push) = "push", Score(Score) = "score", Thread(Thread) = "thread",
        Pattern(Pattern) = "pattern", Mirror(Mirror) = "mirror",
        /** Another part that this one takes edges and faces from. */ Beside(crate::beside::Beside) = "beside",
        Combine(Combine) = "combine", Split(Split) = "split", Move(Move) = "move", Flex(Flex) = "flex",
        Plane(Plane) = "plane", Axle(Axle) = "axis", Point(Point) = "point", Curve(Curve) = "curve", Meet(Meet) = "meet", Bridge(Bridge) = "bridge", File(File) = "file", Meshed(Meshed) = "mesh", Image(Image) = "image", Case(Case) = "case", Circuit(Circuit) = "circuit", Norm(Norm) = "norm", Shaft(Bar) = "shaft", Spring(Coil) = "spring", Gear(Gear) = "gear", Mould(Mould) = "mould",
        Plate(Plate) = "plate", Flange(Flange) = "flange", Hem(Hem) = "hem", Fold(Fold) = "fold", Convert(Convert) = "convert", Stamp(Stamp) = "stamp", Morph(Morph) = "morph", Plastic(Plastic) = "plastic",
        Frame(Frame) = "frame", Cap(Cap) = "cap", Gusset(Gusset) = "gusset",
        Cabinet(Cabinet) = "cabinet", Chest(Chest) = "chest", Joinery(Joinery) = "joinery", Banding(Banding) = "banding",
    }
}
impl Does {
    /// What becomes of the shape it makes, where that can be chosen.
    pub fn blend_mut(&mut self) -> Option<&mut Blend> { match self { Does::Extrude(x) => Some(&mut x.result), Does::Revolve(x) => Some(&mut x.result), Does::Sweep(x) => Some(&mut x.result), Does::Loft(x) => Some(&mut x.result), Does::Simple(x) => Some(&mut x.result), Does::Solid(x) => Some(&mut x.result), Does::Clay(x) => Some(&mut x.result), Does::Letters(x) => Some(&mut x.result), Does::Combine(x) => Some(&mut x.result), Does::Thicken(x) => Some(&mut x.result), _ => None } }
    pub fn flip_mut(&mut self) -> Option<&mut bool> { match self { Does::Extrude(x) => Some(&mut x.flip), Does::Revolve(x) => Some(&mut x.flip), Does::Simple(x) => Some(&mut x.flip), Does::Project(x) => Some(&mut x.flip), Does::Rib(x) => Some(&mut x.flip), Does::Split(x) => Some(&mut x.flip), Does::Score(x) => Some(&mut x.flip), Does::Ruled(x) => Some(&mut x.flip), Does::Norm(x) => Some(&mut x.flip), Does::Shaft(x) => Some(&mut x.flip), Does::Spring(x) => Some(&mut x.flip), Does::Gear(x) => Some(&mut x.flip), Does::Plate(x) => Some(&mut x.flip), Does::Convert(x) => Some(&mut x.flip), Does::Stamp(x) => Some(&mut x.flip), Does::Morph(x) => Some(&mut x.flip), Does::Flange(x) => Some(&mut x.flip), Does::Hem(x) => Some(&mut x.flip), Does::Fold(x) => Some(&mut x.flip), Does::Plastic(x) => Some(&mut x.flip), Does::Hole(x) => Some(&mut x.flip), Does::Plane(x) => Some(&mut x.flip), _ => None } }
    /// A flat place, a line, a point, a drawing or a part beside this one: something to build on, and nothing of the part itself.
    pub fn helps(&self) -> bool { matches!(self, Does::Beside(_) | Does::Sketch(_) | Does::Plane(_) | Does::Axle(_) | Does::Point(_) | Does::Image(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_)) }
    /// Whether a pull goes down from its plane: a cut goes into the material by itself, everything else rises, and `flip` turns both round.
    pub fn down(&self) -> bool { match self { Does::Extrude(Extrude { result, flip, .. }) | Does::Simple(Simple { result, flip, .. }) => (*result == Blend::Cut) != *flip, _ => false } }
    pub fn to_mut(&mut self) -> Option<&mut To> { match self { Does::Extrude(x) => Some(&mut x.to), Does::Simple(x) => Some(&mut x.to), _ => None } }
}
record! {
    pub struct Step {
        /// Never used twice in a part.
        pub id: u32 = 0,
        pub name: String = String::new(),
        pub off: bool = false,
        pub note: String = String::new(),
        pub does: Does = Does::Sketch(Sketch::default()),
    }
}

/// Which number of a step: its name, and which one where there are several. A size of a sketch is called
/// `size` and has the number of the constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub &'static str, pub u32);
impl Key { pub const fn new(name: &'static str) -> Self { Key(name, 0) } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Length, Angle, Count, /** From 0 to 100. */ Percent, /** A number without a unit. */ Plain }

/// Something a step works on.
#[derive(Clone, Copy, Debug)]
pub enum Ref<'a> { Step(&'a u32), Face(&'a Face), Edge(&'a Edge), Body(&'a Body) }
pub enum RefMut<'a> { Step(&'a mut u32), Face(&'a mut Face), Edge(&'a mut Edge), Body(&'a mut Body) }

macro_rules! numbers_of {
    ($does:expr, $v:ident) => {{
        macro_rules! put { ($k:literal, $n:expr) => { $v.push((Key($k, 0), $n)) }; ($k:literal, $i:expr, $n:expr) => { $v.push((Key($k, $i), $n)) }; }
        #[allow(unused_macros)]
        macro_rules! bond { ($b:expr) => {{ let Bond { play, mill, d, long, end, step, wide, deep, stop, .. } = $b; put!("play", play); put!("mill", mill); if let Some(n) = d { put!("d", n); } if let Some(n) = long { put!("long", n); } if let Some(n) = end { put!("end", n); } if let Some(n) = step { put!("step", n); } if let Some(n) = wide { put!("wide", n); } if let Some(n) = deep { put!("deep", n); } put!("stop", stop); }} }
        match $does {
            // where it stands on a point there is no line to go along
            Does::Sketch(Sketch { draw, texts, repeats, .. }) => { for Lettering { id, on, tall, lift, shift, gap, turn, .. } in texts {
                put!("tall", *id, tall);
                if matches!(draw.0.entity(app_sketch::EntityId::new(*on)), Some(app_sketch::Entity::Dot { .. })) { put!("turn", *id, turn); } else { put!("lift", *id, lift); put!("shift", *id, shift); }
                put!("space", *id, gap);
            }
            for Repeat { id, ring, many, apart, toward, rows, gap, across, over, .. } in repeats {
                put!("many", *id, many);
                if *ring { put!("over", *id, over); continue; }
                put!("apart", *id, apart);
                put!("toward", *id, toward);
                put!("rows", *id, rows);
                put!("beside", *id, gap);
                put!("across", *id, across);
            } }
            Does::Span(Span { a, b, .. }) => for (k, Rail { edges, how, pull, .. }) in [("pull", a), ("pull2", b)] { if !edges.is_empty() && *how != Joint::Touch { $v.push((Key(k, 0), pull)); } },
            Does::Net(Net { a, b, .. }) => for (k, l) in [("pull", a), ("pull2", b)] { for (i, Rail { edges, how, pull, .. }) in l.into_iter().enumerate() { if !edges.is_empty() && *how != Joint::Touch { $v.push((Key(k, i as u32), pull)); } } },
            Does::Match(Match { to: Rail { edges, how, pull, .. }, reach, .. }) => { if !edges.is_empty() && *how != Joint::Touch { put!("pull", pull); } put!("reach", reach); }
            Does::Loft(Loft { a, b, .. }) => for (k, Rail { edges, how, pull, .. }) in [("pull", a), ("pull2", b)] { if !edges.is_empty() && *how != Joint::Touch { $v.push((Key(k, 0), pull)); } },
            Does::Mould(Mould { shrink, wall, over, slides, .. }) => { if let Some(n) = shrink { put!("shrink", n); } if let Some(n) = wall { put!("wall", n); } if let Some(n) = over { put!("over", n); } put!("slides", slides); }
            Does::Beside(_) | Does::Untrim(_) | Does::Clay(_) | Does::Combine(_) | Does::Split(_) | Does::Mirror(_) | Does::File(_) | Does::Circuit(_) => {}
            Does::Sheet(Sheet { d, .. }) | Does::Extend(Extend { d, .. }) | Does::Push(Push { d, .. }) => put!("d", d),
            Does::Thicken(Thicken { t, .. }) => put!("t", t),
            Does::Meshed(Meshed { act, off, n, count, holes, much, keep, most, .. }) => match act {
                Netting::Make => put!("off", off),
                Netting::Mend => if let Some(h) = holes { put!("holes", h); },
                Netting::Fewer => if *count { put!("n", n) } else { put!("off", off) },
                Netting::Calm => { put!("much", much); put!("keep", keep); if let Some(m) = most { put!("most", m); } }
                Netting::Solid => {}
            },
            Does::Sew(Sew { gap, .. }) => put!("gap", gap),
            Does::Flex(Flex { how, from, upto, turn, side, size, one, more, .. }) => {
                match how { Flexing::Bend | Flexing::Twist => put!("turn", turn), Flexing::Taper => put!("wide", size), Flexing::Stretch => put!("more", more) }
                if matches!(how, Flexing::Bend) || matches!(how, Flexing::Taper) && *one { put!("side", side); }
                put!("from", from); put!("upto", upto);
            }
            Does::Ruled(Ruled { d, angle, .. }) => { put!("d", d); put!("angle", angle); }
            Does::Patch(Patch { smooth, odd, bulge, .. }) => if *smooth || odd.iter().any(|o| o.1 != Joint::Touch) { put!("bulge", bulge) },
            Does::Sweep(Sweep { wire, wall, .. }) => if let Some(d) = wire { put!("d", d); if let Some(t) = wall { put!("t", t); } }
            Does::Curve(Curve { how, x, y, d, d2, pitch, h, n, counted, turn, stops, straight, r, low, high, .. }) => match how {
                Bow::Helix => { put!("d", d); if let Some(d) = d2 { put!("d2", d); } put!("h", h); if *counted { put!("n", n); } else { put!("pitch", pitch); } put!("turn", turn); put!("x", x); put!("y", y); }
                Bow::Spiral => { put!("d", d); put!("pitch", pitch); put!("n", n); put!("turn", turn); put!("x", x); put!("y", y); }
                Bow::Formula => { put!("low", low); put!("high", high); }
                Bow::Net => for (i, Stop { x, y, z, .. }) in stops.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); put!("z", i as u32, z); }
                Bow::Through => {
                    if *straight || stops.iter().any(|s| s.leg == Some(Leg::Straight)) { put!("r", r); }
                    for (i, Stop { x, y, z, round, .. }) in stops.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); put!("z", i as u32, z); if let Some(r) = round { put!("round", i as u32, r); } }
                }
            },
            Does::Norm(Norm { of, x, y, len, .. }) => { if crate::norms::family(of).is_some_and(|f| f.long() != crate::norms::Long::None) { put!("len", len); } put!("x", x); put!("y", y); },
            Does::Shaft(Bar { x, y, bore, .. }) => { put!("bore", bore); put!("x", x); put!("y", y); },
            Does::Spring(Coil { x, y, winds, d, middle, turns, free, moved, .. }) => { put!("wire", d); put!("middle", middle); put!("turns", turns); if matches!(winds, Winds::Push) { put!("free", free); } put!("moved", moved); put!("x", x); put!("y", y); },
            Does::Gear(Gear { x, y, form, m, z, wide, bore, lean, shift, rim, q, .. }) => { use crate::gears::Form; if form.toothed() { put!("z", z); put!("m", m); } put!("wide", wide); if matches!(form, Form::Wheel | Form::Worm | Form::Hollow) { put!("bore", bore); } if matches!(form, Form::Wheel | Form::Ring) { put!("lean", lean); } if matches!(form, Form::Wheel | Form::Ring | Form::Hollow) { put!("shift", shift); } if matches!(form, Form::Ring | Form::Plate) { put!("rim", rim); } if matches!(form, Form::Worm | Form::Hollow) { put!("q", q); } put!("x", x); put!("y", y); },
            Does::Extrude(Extrude { h, to, taper, thin, start, result, .. }) => {
                let skin = matches!(result, Blend::Skin);
                put!("h", h);
                if let To::Two(n) = to { put!("h2", n); }
                if let Some(t) = thin { if !skin { put!("t", t); } }
                put!("start", start);
                if !skin { put!("taper", taper); }
            }
            Does::Revolve(Revolve { angle, thin, result, .. }) => { put!("angle", angle); if let Some(t) = thin { if !matches!(result, Blend::Skin) { put!("t", t); } } }
            Does::Rib(Rib { t, taper, .. }) => { put!("t", t); put!("taper", taper); }
            Does::Simple(Simple { shape, x, y, w, l, d, r, h, to, .. }) => {
                put!("h", h);
                if let To::Two(n) = to { put!("h2", n); }
                match shape { Outline::Rect => { put!("w", w); put!("l", l); put!("r", r); } Outline::Circle => put!("d", d), Outline::Slot => { put!("l", l); put!("d", d); } }
                put!("x", x); put!("y", y);
            }
            Does::Solid(Solid { shape, x, y, z, d, d2, h, .. }) => {
                put!("d", d);
                match shape { Round3::Ball => {} Round3::Cone => { put!("d2", d2); put!("h", h); } Round3::Ring => put!("d2", d2) }
                put!("x", x); put!("y", y); put!("z", z);
            }
            Does::Letters(Letters { tall, h, x, y, turn, .. }) => { put!("tall", tall); put!("h", h); put!("x", x); put!("y", y); put!("turn", turn); }
            Does::Project(Project { how, h, .. }) => if !matches!(how, Print::Lines) { put!("h", h) },
            Does::Hole(Hole { of, spots, circle, fit, head, d, seat, deep, h, taper, .. }) => {
                if let Fit::Plain = fit { put!("d", d); if let Some(a) = taper { put!("taper", a); } match head { Head::None => {} Head::Sunk => { put!("seat", seat); put!("deep", deep); } Head::Cone => put!("seat", seat) } }
                if let Some(h) = h { put!("h", h); }
                if let Some(Circle { d, n, turn }) = circle { put!("n", n); put!("circle", d); put!("turn", turn); }
                if *of == 0 { for (i, Spot { x, y }) in spots.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); } }
            }
            Does::Round(Round { r, vary, .. }) => { put!("r", r); if let Some(Vary { to, by, .. }) = vary { put!("r2", to); for (i, Width { at, r }) in by.into_iter().enumerate() { put!("at", i as u32, at); put!("wide", i as u32, r); } } }
            Does::Chamfer(Chamfer { r, other, angle, .. }) => { put!("r", r); if let Some(o) = other { put!("r2", o); } if let Some(o) = angle { put!("angle", o); } }
            Does::Shell(Shell { t, .. }) => put!("t", t),
            Does::Draft(Draft { angle, .. }) => put!("angle", angle),
            Does::Erase(_) | Does::Swap(_) | Does::Score(_) | Does::Meet(_) => {}
            Does::Bridge(Bridge { a: Tip { how: x, pull: p, .. }, b: Tip { how: y, pull: q, .. }, .. }) => { if *x != Joint::Touch { put!("pull", p); } if *y != Joint::Touch { put!("pull2", q); } }
            Does::Thread(Thread { pitch, len, .. }) => { if let Some(n) = len { put!("len", n); } if let Some(n) = pitch { put!("pitch", n); } }
            Does::Pattern(Pattern { how, other, .. }) => {
                match how {
                    Array::Ring(Ring { n, turn, .. }) => { put!("n", n); put!("turn", turn); }
                    Array::Grid(Grid { n, gap, m, gap2, .. }) => { put!("n", n); put!("gap", gap); put!("m", m); put!("gap2", gap2); }
                }
                let mut k = 0;
                for (i, Other { x, y, z, own, .. }) in other.into_iter().enumerate() {
                    put!("x", i as u32, x); put!("y", i as u32, y); put!("z", i as u32, z);
                    for Instead { is, .. } in own { put!("own", k, is); k += 1; }
                }
            }
            Does::Move(Move { x, y, z, turn, size, each, sx, sy, sz, .. }) => { put!("x", x); put!("y", y); put!("z", z); put!("turn", turn); if *each { put!("sx", sx); put!("sy", sy); put!("sz", sz); } else { put!("scale", size); } }
            Does::Plane(Plane { how, d, angle, .. }) => match how { Lies::Off => { put!("d", d); put!("angle", angle); } Lies::Touch => put!("angle", angle), _ => {} },
            Does::Axle(_) => {}
            Does::Point(Point { how, x, y, z, .. }) => if matches!(how, Mark::Off) { put!("x", x); put!("y", y); put!("z", z); },
            Does::Image(Image { w, x, y, turn, .. }) => { put!("w", w); put!("x", x); put!("y", y); put!("turn", turn); }
            Does::Plate(Plate { form, x, y, w, l, wide, rule: crate::metal::Rule { t, r, k, slot, gap, .. }, .. }) => {
                put!("t", t);
                match form { Form::Rect => { put!("w", w); put!("l", l); put!("x", x); put!("y", y); } Form::Path => put!("wide", wide), Form::Drawn => {} }
                put!("r", r); put!("k", k); if let Some(n) = slot { put!("slot", n); } put!("gap", gap);
            }
            Does::Convert(Convert { rule: Rule { t, r, k, slot, gap, .. }, .. }) => { put!("t", t); put!("r", r); put!("k", k); if let Some(n) = slot { put!("slot", n); } put!("gap", gap); }
            Does::Morph(Morph { n, rule: Rule { t, k, .. }, .. }) => { put!("t", t); put!("n", n); put!("k", k); }
            Does::Stamp(Stamp { of, spots, press, l, w, h, d, r, turn, .. }) => {
                match press { Press::Louver | Press::Bridge | Press::Emboss | Press::Bead => { put!("l", l); put!("w", w); } Press::Dimple => { put!("d", d); put!("w", w); } Press::Collar => put!("d", d) }
                put!("h", h); if let Some(n) = r { put!("r", n); }
                if !matches!(press, Press::Dimple | Press::Collar) { put!("turn", turn); }
                if *of == 0 { for (i, Spot { x, y }) in spots.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); } }
            }
            Does::Flange(Flange { h, angle, r, from, upto, .. }) => { put!("h", h); put!("angle", angle); if let Some(r) = r { put!("r", r); } put!("from", from); put!("upto", upto); }
            Does::Hem(Hem { curl, l, d, angle, .. }) => { if !matches!(curl, Curl::Rolled) { put!("l", l); } if !matches!(curl, Curl::Closed) { put!("d", d); } if matches!(curl, Curl::Rolled) { put!("angle", angle); } }
            Does::Fold(Fold { angle, r, jog, .. }) => { put!("angle", angle); if let Some(n) = jog { put!("jog", n); } if let Some(r) = r { put!("r", r); } }
            Does::Plastic(Plastic { sizes, spots, seats, .. }) => {
                for crate::plastic::Own { of, to } in sizes { $v.push((Key(crate::plastic::key(of), 0), to)); }
                for (i, Spot { x, y }) in spots.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); }
                for (i, crate::plastic::Seat { along, .. }) in seats.into_iter().enumerate() { put!("along", i as u32, along); }
            }
            Does::Frame(Frame { turn, gap, unlike, .. }) => { put!("turn", turn); put!("gap", gap); for crate::frames::Unlike { bar, turn, .. } in unlike { put!("turn", *bar, turn); } }
            Does::Cap(Cap { t, back, .. }) => { put!("t", t); put!("back", back); }
            Does::Cabinet(Cabinet { x, y, w, h, l, t, thin, side, bond, base, cols, shelves, drawers, front, grip, band, .. }) => {
                put!("w", w); put!("h", h); put!("l", l); put!("t", t); put!("thin", thin); put!("side", side); put!("base", base); put!("cols", cols); put!("shelves", shelves); put!("drawers", drawers); put!("front", front); put!("grip", grip); put!("band", band); put!("x", x); put!("y", y);
                bond!(bond);
            }
            Does::Chest(Chest { x, y, w, l, h, t, thin, bond, nx, ny, .. }) => { put!("w", w); put!("l", l); put!("h", h); put!("t", t); put!("thin", thin); put!("nx", nx); put!("ny", ny); put!("x", x); put!("y", y); bond!(bond); }
            Does::Joinery(Joinery { bond, .. }) => bond!(bond),
            Does::Banding(Banding { t, .. }) => put!("t", t),
            Does::Gusset(Gusset { w, h, t, tip, nick, off, .. }) => { put!("w", w); put!("h", h); put!("t", t); put!("tip", tip); put!("nick", nick); put!("off", off); }
            Does::Case(Case { gap, wall, floor, lid, below, above, corner, room, post, light, own, wide, deep, high, fan, fan_size, .. }) => {
                put!("wall", wall); put!("floor", floor); put!("lid", lid); put!("gap", gap); put!("below", below); put!("above", above); put!("corner", corner); put!("room", room); put!("post", post); put!("light", light); if fan.is_some() { put!("fan", fan_size); }
                if let Some(n) = wide { put!("wide", n); } if let Some(n) = deep { put!("deep", n); } if let Some(n) = high { put!("high", n); }
                for Own { no, room, along, .. } in own { if let Some(n) = room { put!("room", *no, n); } if let Some(n) = along { put!("along", *no, n); } }
            }
        }
    }};
}

macro_rules! refs_of {
    ($does:expr, $v:ident, $R:ident) => {{
        macro_rules! on { ($o:expr) => { match $o { On::Plane(s) => $v.push($R::Step(s)), On::Face(f) => $v.push($R::Face(f)), _ => {} } }; }
        macro_rules! axis { ($o:expr) => { match $o { Axis::Line((s, _)) | Axis::Step(s) => $v.push($R::Step(s)), Axis::Face(f) => $v.push($R::Face(f)), Axis::Edge(e) => $v.push($R::Edge(e)), _ => {} } }; }
        macro_rules! spot { ($o:expr) => { match $o { Spot3::Zero => {} Spot3::Start(e) | Spot3::End(e) | Spot3::Middle(e) | Spot3::Centre(e) => $v.push($R::Edge(e)), Spot3::Face(f) => $v.push($R::Face(f)), Spot3::Dot((s, _)) | Spot3::Step(s) => $v.push($R::Step(s)) } }; }
        macro_rules! rail { ($o:expr) => {{ let Rail { edges, of, .. } = $o; for e in edges { $v.push($R::Edge(e)); } if *of != 0 { $v.push($R::Step(of)); } }}; }
        macro_rules! to { ($o:expr) => { if let To::Face(f) = $o { $v.push($R::Face(f)); } }; }
        macro_rules! picks { ($o:expr) => { for p in $o { match p { Pick::Edge(e) => $v.push($R::Edge(e)), Pick::Face(f) => $v.push($R::Face(f)) } } }; }
        match $does {
            Does::Sketch(Sketch { on, ties, .. }) => { on!(on); for (_, e) in ties { match e { Source::Edge(e) | Source::Cast(Cast::Bit((e, _))) => $v.push($R::Edge(e)), Source::Cast(Cast::Line(((s, _), _))) => $v.push($R::Step(s)), Source::Cast(Cast::Rim((f, _)) | Cast::Cut(((f, _), _))) => $v.push($R::Face(f)) } } }
            Does::Extrude(Extrude { of, to, .. }) => { $v.push($R::Step(of)); to!(to); }
            Does::Rib(Rib { of, .. }) => $v.push($R::Step(of)),
            Does::Sheet(Sheet { of, faces, .. }) => { if *of != 0 { $v.push($R::Step(of)); } for f in faces { $v.push($R::Face(f)); } }
            Does::Thicken(Thicken { bodies, .. }) | Does::Sew(Sew { bodies, .. }) | Does::Meshed(Meshed { bodies, .. }) => for b in bodies { $v.push($R::Body(b)); },
            Does::Mould(Mould { of, .. }) => if let Some(b) = of { $v.push($R::Body(b)); },
            Does::Patch(Patch { edges, bodies, odd, through, .. }) => { for e in edges { $v.push($R::Edge(e)); } for b in bodies { $v.push($R::Body(b)); } for (e, _) in odd { $v.push($R::Edge(e)); } for s in through { $v.push($R::Step(s)); } }
            Does::Span(Span { a, b, along, .. }) => { rail!(a); rail!(b); for r in along { rail!(r); } }
            Does::Net(Net { a, b, .. }) => for r in a.into_iter().chain(b) { rail!(r); },
            Does::Match(Match { edges, to, .. }) => { for e in edges { $v.push($R::Edge(e)); } rail!(to); }
            Does::Extend(Extend { edges, bodies, .. }) | Does::Untrim(Untrim { edges, bodies }) => { for e in edges { $v.push($R::Edge(e)); } for b in bodies { $v.push($R::Body(b)); } }
            Does::Ruled(Ruled { edges, bodies, dir, .. }) => { for e in edges { $v.push($R::Edge(e)); } for b in bodies { $v.push($R::Body(b)); } if let Some(dir) = dir { axis!(dir); } }
            Does::Revolve(Revolve { of, axis, .. }) => { $v.push($R::Step(of)); axis!(axis); }
            Does::Sweep(Sweep { of, along, edges, .. }) => { if *of != 0 { $v.push($R::Step(of)); } if *along != 0 { $v.push($R::Step(along)); } for e in edges { $v.push($R::Edge(e)); } }
            Does::Loft(Loft { through, a, b, .. }) => { for s in through { $v.push($R::Step(s)); } rail!(a); rail!(b); }
            Does::Project(Project { of, onto, .. }) => { $v.push($R::Step(of)); for f in onto { $v.push($R::Face(f)); } }
            Does::Simple(Simple { on, to, .. }) => { on!(on); to!(to); }
            Does::Solid(Solid { on, .. }) | Does::Clay(Clay { on, .. }) | Does::Letters(Letters { on, .. }) | Does::Image(Image { on, .. }) | Does::Norm(Norm { on, .. }) | Does::Gear(Gear { on, .. }) | Does::Shaft(Bar { on, .. }) | Does::Spring(Coil { on, .. }) => on!(on),
            Does::Hole(Hole { on, of, .. }) => if *of == 0 { on!(on) } else { $v.push($R::Step(of)) },
            Does::Curve(Curve { on, how, stops, .. }) => { on!(on); if matches!(how, Bow::Through | Bow::Net) { for Stop { tie, .. } in stops { if let Some(Tip { edge, of, .. }) = tie { if let Some(e) = edge { $v.push($R::Edge(e)); } if *of != 0 { $v.push($R::Step(of)); } } } } }
            Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => picks!(at),
            Does::Shell(Shell { open, .. }) => for f in open { $v.push($R::Face(f)); },
            Does::Draft(Draft { faces, from, .. }) => { for f in faces { $v.push($R::Face(f)); } on!(from); }
            Does::Erase(Erase { faces }) | Does::Push(Push { faces, .. }) => for f in faces { $v.push($R::Face(f)); },
            Does::Swap(Swap { faces, by }) => { for f in faces { $v.push($R::Face(f)); } if let Some(by) = by { on!(by); } }
            Does::Score(Score { faces, of, by, with, .. }) => { for f in faces { $v.push($R::Face(f)); } if *of != 0 { $v.push($R::Step(of)); } if let Some(by) = by { on!(by); } if let Some(b) = with { $v.push($R::Body(b)); } }
            Does::Meet(Meet { a, b, .. }) => for Party { faces, of, by, with, .. } in [a, b] { for f in faces { $v.push($R::Face(f)); } if *of != 0 { $v.push($R::Step(of)); } if let Some(by) = by { on!(by); } if let Some(b) = with { $v.push($R::Body(b)); } },
            Does::Bridge(Bridge { a, b, .. }) => for Tip { edge, of, .. } in [a, b] { if let Some(e) = edge { $v.push($R::Edge(e)); } if *of != 0 { $v.push($R::Step(of)); } },
            Does::Thread(Thread { on, .. }) => for f in on { $v.push($R::Face(f)); },
            Does::Pattern(Pattern { what, bodies, how, other, .. }) => {
                for s in what { $v.push($R::Step(s)); }
                for Other { own, .. } in other { for Instead { of, .. } in own { $v.push($R::Step(of)); } }
                for b in bodies { $v.push($R::Body(b)); }
                match how { Array::Ring(Ring { axis, .. }) => axis!(axis), Array::Grid(Grid { a, b, .. }) => { axis!(a); axis!(b); } }
            }
            Does::Mirror(Mirror { what, bodies, about, .. }) => { for s in what { $v.push($R::Step(s)); } for b in bodies { $v.push($R::Body(b)); } on!(about); }
            Does::Combine(Combine { to, with, .. }) => { for b in to { $v.push($R::Body(b)); } for b in with { $v.push($R::Body(b)); } }
            Does::Split(Split { bodies, by, with, of, .. }) => { for b in bodies { $v.push($R::Body(b)); } if *of != 0 { $v.push($R::Step(of)); } else if let Some(b) = with { $v.push($R::Body(b)); } else { on!(by); } }
            Does::Move(Move { bodies, axis, .. }) | Does::Flex(Flex { bodies, axis, .. }) => { for b in bodies { $v.push($R::Body(b)); } axis!(axis); }
            Does::Plane(Plane { from, about, how, at, touch, to, .. }) => match how {
                Lies::Off => { on!(from); axis!(about); }
                Lies::Three => for p in at { spot!(p); },
                Lies::Touch => { on!(from); if let Some(f) = touch { $v.push($R::Face(f)); } }
                Lies::Midway => { on!(from); if let Some(o) = to { on!(o); } }
                Lies::Square => { axis!(about); for p in at { spot!(p); } }
            },
            Does::Axle(Axle { how, of, at, a, b }) => match how {
                Rod::Along => if let Some(of) = of { axis!(of); },
                Rod::Two => for p in at { spot!(p); },
                Rod::Cross => for o in [a, b] { if let Some(o) = o { on!(o); } },
                Rod::Square => { for p in at { spot!(p); } if let Some(o) = a { on!(o); } }
            },
            Does::Point(Point { how, at, of, on, .. }) => if matches!(how, Mark::Cross) { if let Some(of) = of { axis!(of); } if let Some(o) = on { on!(o); } } else { for p in at { spot!(p); } },
            Does::Plate(Plate { on, form, of, .. }) => if matches!(form, Form::Rect) { on!(on) } else { $v.push($R::Step(of)) },
            Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. }) => for e in edges { $v.push($R::Edge(e)); },
            Does::Fold(Fold { of, .. }) => $v.push($R::Step(of)),
            Does::Convert(Convert { face, bends, .. }) => { if let Some(f) = face { $v.push($R::Face(f)); } picks!(bends); }
            Does::Stamp(Stamp { on, of, .. }) => if *of == 0 { on!(on) } else { $v.push($R::Step(of)) },
            Does::Morph(Morph { from, to, .. }) => for s in [from, to] { if *s != 0 { $v.push($R::Step(s)); } },
            Does::Plastic(Plastic { on, seats, with, .. }) => { on!(on); for crate::plastic::Seat { edge, .. } in seats { $v.push($R::Edge(edge)); } if let Some(b) = with { $v.push($R::Body(b)); } }
            Does::Frame(Frame { of, edges, own, .. }) => { for s in of { $v.push($R::Step(s)); } for e in edges { $v.push($R::Edge(e)); } if *own != 0 { $v.push($R::Step(own)); } }
            Does::Cap(Cap { ends, .. }) => for f in ends { $v.push($R::Face(f)); },
            Does::Cabinet(Cabinet { on, .. }) | Does::Chest(Chest { on, .. }) => on!(on),
            Does::Joinery(Joinery { bodies, odd, .. }) => { for b in bodies { $v.push($R::Body(b)); } for crate::wood::Odd { a, b, .. } in odd { $v.push($R::Body(a)); $v.push($R::Body(b)); } }
            Does::Banding(Banding { faces, .. }) => for f in faces { $v.push($R::Face(f)); },
            Does::Gusset(Gusset { at, .. }) => for (a, b) in at { $v.push($R::Face(a)); $v.push($R::Face(b)); },
            Does::Beside(_) | Does::File(_) | Does::Case(_) | Does::Circuit(_) => {}
        }
    }};
}

impl Ref<'_> {
    /// The steps that have to come before.
    fn steps(&self, out: &mut BTreeSet<u32>) {
        match self { Ref::Step(s) => { out.insert(**s); } Ref::Face(f) => { out.insert(f.step); } Ref::Edge(e) => { out.insert(e.a.step); out.insert(e.b.step); } Ref::Body(b) => { out.insert(b.step); } }
    }
}

impl Step {
    /// Its numbers in the order they are shown, without the sizes of a sketch.
    pub fn numbers(&self) -> Vec<(Key, &Num)> { let mut v = vec![]; numbers_of!(&self.does, v); v }
    pub fn numbers_mut(&mut self) -> Vec<(Key, &mut Num)> { let mut v = vec![]; numbers_of!(&mut self.does, v); v }
    pub fn refs(&self) -> Vec<Ref<'_>> { let mut v = vec![]; refs_of!(&self.does, v, Ref); v }
    pub fn refs_mut(&mut self) -> Vec<RefMut<'_>> { let mut v = vec![]; refs_of!(&mut self.does, v, RefMut); v }
    /// The steps it needs.
    pub fn uses(&self) -> BTreeSet<u32> { let mut s = BTreeSet::new(); for r in self.refs() { r.steps(&mut s); } s.remove(&0); s.remove(&self.id); s }

    pub fn sketch(&self) -> Option<&app_sketch::Sketch> { if let Does::Sketch(s) = &self.does { Some(&s.draw.0) } else { None } }
    pub fn sketch_mut(&mut self) -> Option<&mut app_sketch::Sketch> { if let Does::Sketch(s) = &mut self.does { Some(&mut s.draw.0) } else { None } }
    /// The text it writes, with its sums still in braces.
    pub fn words(&self) -> Option<&str> { if let Does::Letters(l) = &self.does { Some(&l.words) } else { None } }
    pub fn words_mut(&mut self) -> Option<&mut String> { if let Does::Letters(l) = &mut self.does { Some(&mut l.words) } else { None } }
    /// Whether a program that knows files up to number 53 cannot read it.
    pub(crate) fn newest(&self) -> bool {
        let inch = |n: &str| crate::tables::screw(n).is_some_and(|s| s.is_inch());
        match &self.does {
            Does::Hole(h) => h.of != 0 || h.flip || h.taper.is_some() || h.fit == Fit::Pipe || h.fit != Fit::Plain && inch(&h.screw), Does::Thread(t) => inch(&t.size) || crate::tables::pipe(&t.size).is_some(),
            Does::Pattern(p) => !p.skip.is_empty() || !p.other.is_empty(), Does::Plane(p) => p.how != Lies::Off, Does::Axle(_) | Does::Point(_) => true, Does::Norm(n) => n.family().is_some_and(|f| f.is_inch()), _ => false,
        }
    }
    /// All texts in it, also those of a sketch.
    /// The sums that hold for every place of a curve. `t` in them is what runs, and no parameter.
    pub fn laws(&self) -> Vec<(&'static str, &Num)> { match &self.does { Does::Curve(Curve { how: Bow::Formula, fx, fy, fz, .. }) => vec![("X", fx), ("Y", fy), ("Z", fz)], _ => vec![] } }
    pub fn laws_mut(&mut self) -> Vec<&mut Num> { match &mut self.does { Does::Curve(Curve { how: Bow::Formula, fx, fy, fz, .. }) => vec![fx, fy, fz], _ => vec![] } }
    /// Every name its sums use, apart from those of a drawing and of words.
    pub fn sum_names(&self) -> BTreeSet<String> { self.numbers().iter().flat_map(|n| crate::sums::names_in(&n.1.0)).chain(self.laws().into_iter().flat_map(|l| crate::sums::names_in(&l.1.0)).filter(|n| n != RUNS)).collect() }
    pub fn texts(&self) -> impl Iterator<Item = &str> { self.words().into_iter().chain(if let Does::Sketch(k) = &self.does { &k.texts[..] } else { &[] }.iter().map(|t| &t.words[..])) }
    pub fn texts_mut(&mut self) -> Vec<&mut String> { match &mut self.does { Does::Letters(l) => vec![&mut l.words], Does::Sketch(k) => k.texts.iter_mut().map(|t| &mut t.words).collect(), _ => vec![] } }
    /// What becomes of the shape it makes, where that is a choice.
    pub fn result(&self) -> Option<&Blend> {
        match &self.does {
            Does::Extrude(e) => Some(&e.result), Does::Revolve(e) => Some(&e.result), Does::Sweep(e) => Some(&e.result), Does::Loft(e) => Some(&e.result),
            Does::Simple(e) => Some(&e.result), Does::Solid(e) => Some(&e.result), Does::Clay(e) => Some(&e.result), Does::Letters(e) => Some(&e.result), Does::Combine(e) => Some(&e.result), Does::Thicken(e) => Some(&e.result), _ => None,
        }
    }
    /// Whether it makes a surface out of lines, and nothing solid.
    pub fn skin(&self) -> bool { matches!(&self.does, Does::Extrude(Extrude { result, .. }) | Does::Revolve(Revolve { result, .. }) | Does::Sweep(Sweep { result, .. }) | Does::Loft(Loft { result, .. }) if *result == Blend::Skin) }
    pub fn cuts(&self) -> bool { matches!(self.does, Does::Hole(_) | Does::Project(Project { how: Print::In, .. })) || matches!(self.result(), Some(Blend::Cut | Blend::Common)) }

    /// What a new step of this kind is called.
    pub fn usual_name(&self) -> &'static str {
        if self.skin() { return word!("Surface"); }
        match &self.does {
            Does::Beside(_) => word!("Other part"), Does::Sheet(_) => word!("Surface"), Does::Thicken(_) => word!("Thickness"), Does::Sew(_) => word!("Stitched surfaces"), Does::Extend(_) => word!("Extended surface"), Does::Patch(_) => word!("Patch"), Does::Ruled(_) => word!("Ruled surface"), Does::Span(_) => word!("Blend surface"), Does::Net(_) => word!("Boundary surface"), Does::Match(_) => word!("Matched edge"), Does::Untrim(_) => word!("Untrimmed surface"),
            Does::Sketch(_) => word!("Sketch"), Does::Extrude(e) => if self.cuts() { word!("Cut") } else if e.thin.is_some() { word!("Wall") } else { word!("Extrude") }, Does::Revolve(_) => word!("Revolve"), Does::Sweep(e) => match (&e.wire, &e.wall) { (None, _) => word!("Sweep"), (_, None) => word!("Wire"), _ => word!("Tube") }, Does::Loft(_) => word!("Loft"),
            Does::Simple(s) => match (self.cuts(), &s.shape) { (true, _) => word!("Cut"), (_, Outline::Rect) => word!("Box"), (_, Outline::Circle) => word!("Cylinder"), _ => word!("Slot") },
            Does::Solid(s) => match s.shape { Round3::Ball => word!("Sphere"), Round3::Cone => word!("Cone"), Round3::Ring => word!("Torus") }, Does::Clay(_) => word!("Form"), Does::Letters(_) => word!("Text"), Does::Project(p) => match p.how { Print::Lines => word!("Projected lines"), Print::In => word!("Engraving"), Print::Out => word!("Raised shape") }, Does::Rib(_) => word!("Rib"),
            Does::Hole(h) => match (&h.circle, &h.fit) { (Some(_), _) => word!("Bolt circle"), (_, Fit::Thread) => word!("Threaded hole"), (_, Fit::Pipe) => word!("Pipe thread"), (_, Fit::Insert) => word!("Hole for an insert"), (_, Fit::Clear) => word!("Screw hole"), _ => if h.taper.is_some() { word!("Tapered hole") } else { word!("Hole") } },
            Does::Round(_) => word!("Fillet"), Does::Chamfer(_) => word!("Chamfer"), Does::Shell(_) => word!("Shell"), Does::Draft(_) => word!("Draft"), Does::Erase(_) => word!("Deleted faces"), Does::Swap(_) => word!("Replaced face"), Does::Push(_) => word!("Offset face"), Does::Score(_) => word!("Split face"), Does::Thread(_) => word!("Thread"), Does::Pattern(_) => word!("Pattern"), Does::Mirror(_) => word!("Mirror"),
            Does::Combine(c) => match c.result { Blend::Cut => word!("Subtract"), Blend::Common => word!("Intersect"), _ => word!("Join") }, Does::Split(_) => word!("Split"), Does::Move(_) => word!("Move"), Does::Mould(_) => word!("Mould"), Does::Flex(f) => match f.how { Flexing::Bend => word!("Bent body"), Flexing::Twist => word!("Twist"), Flexing::Taper => word!("Taper"), Flexing::Stretch => word!("Stretch") }, Does::Plane(_) => word!("Plane"), Does::Axle(_) => word!("Axis"), Does::Point(_) => word!("Point"), Does::Curve(c) => match c.how { Bow::Helix => word!("Helix"), Bow::Spiral => word!("Spiral"), Bow::Through => word!("Curve"), Bow::Formula => word!("Formula curve"), Bow::Net => word!("Lines in space") }, Does::Meet(_) => word!("Intersection curve"), Does::Bridge(_) => word!("Bridge curve"), Does::File(_) => word!("File"), Does::Meshed(q) => match q.act { Netting::Make => word!("Mesh"), Netting::Mend => word!("Repaired mesh"), Netting::Fewer => word!("Fewer triangles"), Netting::Calm => word!("Smoothed mesh"), Netting::Solid => word!("Solid from a mesh") }, Does::Image(_) => word!("Canvas"), Does::Case(_) => word!("Case"), Does::Circuit(_) => word!("Circuit board"), Does::Norm(n) => n.family().map_or(word!("Standard part"), |f| f.name), Does::Gear(g) => g.form.name(),
            Does::Convert(_) => word!("Convert to sheet"), Does::Morph(_) => word!("Lofted bend"), Does::Stamp(q) => q.press.name(),
            Does::Plastic(p) => p.name(), Does::Shaft(_) => word!("Shaft"), Does::Spring(c) => c.winds.name(),
            Does::Plate(_) => word!("Base flange"), Does::Flange(_) => word!("Flange"), Does::Hem(_) => word!("Hem"), Does::Fold(f) => if f.jog.is_some() { word!("Step in the sheet") } else { word!("Bend") },
            Does::Frame(_) => word!("Frame"), Does::Cap(_) => word!("End caps"), Does::Gusset(_) => word!("Gussets"),
            Does::Cabinet(_) => word!("Cabinet"), Does::Chest(c) => if c.bond.how != crate::wood::Bind::Dovetail && c.floor == crate::wood::Floor::Groove && c.lid == crate::wood::Lid::None { word!("Drawer") } else { word!("Box") }, Does::Joinery(_) => word!("Wood joints"), Does::Banding(_) => word!("Edge band"),
        }
    }
    /// The name of its picture in the icon file.
    pub fn icon(&self) -> &'static str {
        match &self.does {
            Does::Beside(_) => "inplace", Does::Sheet(_) => "surface", Does::Thicken(_) => "thicken", Does::Sew(_) => "sew", Does::Extend(_) => "extend", Does::Patch(_) => "patch", Does::Ruled(_) => "ruled", Does::Span(_) => "blendsurface", Does::Net(_) => "boundary", Does::Match(_) => "matchedge", Does::Untrim(_) => "untrim",
            Does::Sketch(_) => "sketch", Does::Extrude(_) | Does::Simple(_) => if self.cuts() { "pocket" } else { "extrude" }, Does::Revolve(_) => "revolve", Does::Sweep(_) => "sweep", Does::Loft(_) => "loft",
            Does::Solid(s) => match s.shape { Round3::Ball => "ball", Round3::Cone => "cone", Round3::Ring => "ring" }, Does::Clay(_) => "form", Does::Letters(_) => "text3d", Does::Project(_) => "project", Does::Rib(_) => "rib", Does::Hole(h) => if h.circle.is_some() { "circlepattern" } else { "hole" },
            Does::Round(_) => "round", Does::Chamfer(_) => "chamfer", Does::Shell(_) => "shell", Does::Draft(_) => "draft", Does::Erase(_) => "deleteface", Does::Swap(_) => "replaceface", Does::Push(_) => "offsetface", Does::Score(_) => "splitface", Does::Thread(_) => "thread", Does::Pattern(p) => if matches!(p.how, Array::Ring(_)) { "circlepattern" } else { "pattern" },
            Does::Mirror(_) => "mirror", Does::Combine(_) => "combine", Does::Split(_) => "split", Does::Move(_) => "move", Does::Mould(_) => "mould", Does::Flex(f) => match f.how { Flexing::Bend => "flex", Flexing::Twist => "twist", Flexing::Taper => "taper", Flexing::Stretch => "stretch" }, Does::Plane(_) => "plane", Does::Axle(_) => "axis", Does::Point(_) => "point", Does::Curve(c) => if c.how == Bow::Net { "net" } else { "curve" }, Does::Meet(_) => "meet", Does::Bridge(_) => "bridge", Does::File(_) => "import", Does::Meshed(q) => match q.act { Netting::Make => "meshbody", Netting::Mend => "meshmend", Netting::Fewer => "meshfewer", Netting::Calm => "meshcalm", Netting::Solid => "meshsolid" }, Does::Image(_) => "image", Does::Case(_) => "case", Does::Circuit(_) => "board", Does::Norm(_) => "norm", Does::Gear(_) => "gear",
            Does::Convert(_) => "tosheet", Does::Morph(_) => "loftedbend", Does::Stamp(q) => q.press.icon(),
            Does::Plastic(p) => p.icon(), Does::Shaft(_) => "shaft", Does::Spring(_) => "spring",
            Does::Plate(_) => "sheet", Does::Flange(_) => "flange", Does::Hem(_) => "hem", Does::Fold(f) => if f.jog.is_some() { "jog" } else { "fold" },
            Does::Frame(_) => "frame", Does::Cap(_) => "endcap", Does::Gusset(_) => "gusset",
            Does::Cabinet(_) => "cabinet", Does::Chest(_) => "chest", Does::Joinery(_) => "joinery", Does::Banding(_) => "edgeband",
        }
    }
    /// The number that says most about it, shown in the list.
    pub fn main(&self) -> Option<Key> {
        let k = match &self.does {
            Does::Extrude(e) => if matches!(e.to, To::Through | To::Face(_)) { return None } else { "h" }, Does::Simple(e) => if matches!(e.to, To::Through | To::Face(_)) { "d" } else { "h" },
            Does::Revolve(_) | Does::Draft(_) => "angle", Does::Solid(_) => "d", Does::Letters(_) => "tall", Does::Project(_) => "h", Does::Hole(h) => match (&h.circle, &h.fit, &h.head) { (Some(_), ..) => "n", (_, Fit::Plain, Head::Sunk) => "seat", (_, Fit::Plain, _) => "d", _ => return None },
            Does::Round(_) | Does::Chamfer(_) => "r", Does::Shell(_) | Does::Rib(_) | Does::Thicken(_) => "t", Does::Thread(_) | Does::Norm(_) => "len", Does::Gear(_) => "z", Does::Shaft(_) => "bore", Does::Spring(_) => "turns", Does::Meshed(q) => match q.act { Netting::Fewer if q.count => "n", Netting::Make | Netting::Fewer => "off", Netting::Calm => "much", _ => return None }, Does::Patch(_) => "bulge", Does::Pattern(_) => "n", Does::Plane(_) | Does::Curve(_) | Does::Sweep(_) | Does::Extend(_) | Does::Ruled(_) | Does::Sheet(_) | Does::Push(_) => "d", Does::Image(_) => "w", Does::Case(_) => "wall",
            Does::Flex(f) => match f.how { Flexing::Bend | Flexing::Twist => "turn", Flexing::Taper => "wide", Flexing::Stretch => "more" },
            Does::Cap(_) | Does::Banding(_) => "t", Does::Gusset(_) | Does::Cabinet(_) | Does::Chest(_) => "w",
            Does::Plate(_) | Does::Convert(_) | Does::Morph(_) => "t", Does::Stamp(q) => if matches!(q.press, Press::Dimple | Press::Collar) { "d" } else { "l" }, Does::Flange(_) => "h", Does::Hem(h) => if matches!(h.curl, Curl::Rolled) { "d" } else { "l" }, Does::Fold(f) => if f.jog.is_some() { "jog" } else { "angle" }, _ => return None,
        };
        self.numbers().iter().map(|n| n.0).find(|n| n.0 == k)
    }

    /// What a number is called, the sign before it, and what kind it is.
    pub fn about(&self, k: Key) -> (Said, &'static str, Kind) {
        use Kind::*;
        let cut = self.cuts();
        match (&self.does, k.0) {
            (Does::Plastic(p), k) => p.about(k),
            (Does::Case(_), k) => (match k { "wall" => say!("Walls"), "floor" => say!("Floor"), "lid" => say!("Lid"), "gap" => say!("Gap around the board"), "below" => say!("Room below the board"), "above" => say!("Air over the tallest part"), "corner" => say!("Corners"), "room" => say!("Room around the plugs"), "post" => say!("Posts"), "light" => say!("Holes over the lights"), "fan" => say!("Fan"), "wide" => say!("Width outside"), "deep" => say!("Depth outside"), "high" => say!("Height outside"), "along" => say!("From the left end of the wall"), _ => say!("Room", as "free space") }, match k { "corner" => "R", "post" | "light" => "⌀", _ => "" }, Length),
            (Does::Cabinet(_) | Does::Chest(_) | Does::Joinery(_), k) => match k {
                "w" => (say!("Width"), "", Length), "h" => (say!("Height"), "", Length), "l" => (say!("Depth"), "", Length), "t" => (say!("Sheet"), "", Length), "thin" => (if matches!(self.does, Does::Chest(_)) { say!("Sheet of the bottom") } else { say!("Sheet of the back") }, "", Length), "side" => (say!("Sheet of the drawers"), "", Length),
                "base" => (say!("Base"), "", Length), "cols" => (say!("Compartments"), "", Count), "shelves" => (say!("Shelves in each"), "", Count), "drawers" => (say!("Drawers in each"), "", Count), "nx" => (say!("Compartments across"), "", Count), "ny" => (say!("Compartments deep"), "", Count),
                "front" => (say!("Height of a drawer"), "", Length), "grip" => (say!("Screws of a handle"), "", Length), "band" => (say!("Edge band"), "", Length), "x" => (say!("Left end, X"), "", Length), "y" => (say!("Front, Y"), "", Length),
                "play" => (say!("Play"), "", Length), "mill" => (say!("Mill"), "⌀", Length), "d" => (say!("Diameter"), "⌀", Length), "long" => (say!("Length"), "", Length), "end" => (say!("First one from the end"), "", Length), "step" => (say!("At most between two"), "", Length), "wide" => (say!("Finger width"), "", Length), "deep" => (say!("Groove depth"), "", Length), "stop" => (say!("Ends before the edge"), "", Length),
                _ => (say!("Size"), "", Length),
            },
            (Does::Banding(_), "t") => (say!("Thickness"), "", Length),
            (Does::Gear(g), k) => match k { "z" => (if g.form == crate::gears::Form::Worm { say!("Threads") } else { say!("Teeth") }, "", Count), "m" => (say!("Module"), "", Plain), "wide" => (say!("Width"), "", Length), "bore" => (say!("Hole"), "⌀", Length), "lean" => (say!("Lean of the teeth"), "", Angle), "shift" => (say!("Shift"), "", Plain), "rim" => (say!("Rim"), "", Length), "q" => (say!("Thickness in modules"), "", Plain), "x" => (say!("X"), "", Length), _ => (say!("Y"), "", Length) },
            (Does::Mould(_), k) => match k { "shrink" => (say!("Shrinkage"), "", Percent), "wall" => (say!("Steel at the sides"), "", Length), "over" => (say!("Above and below"), "", Length), _ => (say!("Slides at most"), "", Count) },
            (Does::Shaft(_), "bore") => (say!("Hole all along"), "⌀", Length),
            (Does::Spring(_), "wire") => (say!("Wire"), "⌀", Length),
            (Does::Spring(_), "middle") => (say!("Middle width"), "⌀", Length),
            (Does::Spring(_), "turns") => (say!("Working turns"), "", Plain),
            (Does::Spring(_), "free") => (say!("Free length"), "", Length),
            (Does::Spring(Coil { winds: Winds::Twist, .. }), "moved") => (say!("Shown turned by"), "", Angle),
            (Does::Spring(Coil { winds: Winds::Pull, .. }), "moved") => (say!("Shown longer by"), "", Length),
            (Does::Spring(_), "moved") => (say!("Shown shorter by"), "", Length),
            (Does::Frame(_), "gap") => (say!("Gap for the weld"), "", Length),
            (Does::Frame(_), "turn") => (if k.1 == 0 { say!("Turn the profile") } else { say!("Turn this bar") }, "", Angle),
            (Does::Cap(c), "back") => (if c.seat == crate::frames::Seat::In { say!("How deep inside") } else { say!("Back from the edge") }, "", Length),
            (Does::Gusset(_), "w") => (say!("Along the first"), "", Length),
            (Does::Gusset(_), "h") => (say!("Along the second"), "", Length),
            (Does::Flex(f), "turn") => (if f.how == Flexing::Bend { say!("Bend by") } else { say!("Twist by") }, "", Angle),
            (Does::Flex(_), "wide") => (say!("Width at the end"), "", Percent),
            (Does::Flex(_), "more") => (say!("Longer by"), "", Length),
            (Does::Flex(_), "side") => (say!("Direction"), "", Angle),
            (Does::Flex(_), "from") => (say!("Starts after"), "", Length),
            (Does::Flex(_), "upto") => (say!("Ends before the end"), "", Length),
            (_, "tip") => (say!("Blunt points"), "", Length),
            (_, "nick") => (say!("Room for the weld"), "", Length),
            (Does::Plate(_) | Does::Convert(_) | Does::Morph(_) | Does::Cap(_) | Does::Gusset(_), "t") => (say!("Thickness"), "", Length),
            (Does::Plate(_) | Does::Flange(_) | Does::Fold(_) | Does::Convert(_) | Does::Stamp(_), "r") => (say!("Bend radius inside"), "R", Length),
            (_, "k") => (say!("K factor"), "", Plain),
            (_, "slot") => (say!("Relief width"), "", Length),
            (Does::Morph(_), "n") => (say!("Bends in a quarter turn"), "", Count),
            (Does::Stamp(Stamp { press: Press::Bridge, .. }), "l") => (say!("Length with its slopes"), "", Length),
            (Does::Stamp(Stamp { press: Press::Dimple, .. }), "w") => (say!("Outer diameter"), "⌀", Length),
            (Does::Stamp(_), "d") => (say!("Hole"), "⌀", Length),
            (Does::Plate(_) | Does::Convert(_), "gap") => (say!("Gap in corners"), "", Length),
            (Does::Plate(_), "wide") => (say!("Width"), "", Length),
            (_, "from") => (say!("Free at the start"), "", Length),
            (_, "upto") => (say!("Free at the end"), "", Length),
            (Does::Meshed(Meshed { act: Netting::Fewer, .. }), "off") => (say!("Off by at most"), "", Length),
            (Does::Meshed(_), "off") => (say!("Exact to"), "", Length),
            (_, "off") => (say!("To the side"), "", Length),
            (Does::Meshed(_), "n") => (say!("Triangles"), "", Count),
            (Does::Meshed(_), "holes") => (say!("Holes up to"), "", Length),
            (Does::Meshed(_), "much") => (say!("How much"), "", Percent),
            (Does::Meshed(_), "keep") => (say!("Sharp from"), "", Angle),
            (Does::Meshed(_), "most") => (say!("Moves by at most"), "", Length),
            (_, "jog") => (say!("Step height"), "", Length),
            (Does::Hem(Hem { curl: Curl::Open, .. }), "d") => (say!("Gap"), "", Length),
            (Does::Hem(_), "d") => (say!("Inner diameter"), "⌀", Length),
            (Does::Extrude(_) | Does::Simple(_), "h") => (if cut { say!("Depth") } else { say!("Height") }, "", Length),
            (Does::Letters(_) | Does::Project(_), "h") => (if cut { say!("Depth") } else { say!("Height") }, "", Length),
            (_, "tall") => (say!("Letter height"), "", Length),
            (Does::Sketch(_), "lift") => (say!("Above the line"), "", Length),
            (Does::Sketch(_), "shift") => (say!("Along the line"), "", Length),
            (Does::Sketch(_), "many") => (say!("How many"), "", Count),
            (Does::Sketch(_), "rows") => (say!("Rows"), "", Count),
            (Does::Sketch(_), "apart") => (say!("Distance"), "", Length),
            (Does::Sketch(_), "beside") => (say!("Between the rows"), "", Length),
            (Does::Sketch(_), "toward") => (say!("Direction"), "", Angle),
            (Does::Sketch(_), "across") => (say!("Direction of the rows"), "", Angle),
            (Does::Sketch(_), "over") => (say!("How far round"), "", Angle),
            (Does::Sketch(_), "space") => (say!("Room between letters"), "", Length),
            (_, "h2") => (say!("Other side"), "", Length),
            (Does::Hole(_), "h") => (say!("Depth"), "", Length),
            (_, "h") => (say!("Height"), "", Length),
            (_, "start") => (say!("Starts at"), "", Length),
            (Does::Hole(_), "taper") => (say!("Taper"), "", Angle),
            (Does::Hole(Hole { taper: Some(_), small, .. }), "d") => (if *small { say!("Narrow end") } else { say!("Wide end") }, "⌀", Length),
            (Does::Pattern(_), "own") => (say!("Size"), "", Plain),
            (Does::Pattern(_), "x") => (say!("Along X"), "", Length),
            (Does::Pattern(_), "y") => (say!("Along Y"), "", Length),
            (Does::Pattern(_), "z") => (say!("Along Z"), "", Length),
            (Does::Point(_), "x") => (Said::same("X"), "", Length),
            (Does::Point(_), "y") => (Said::same("Y"), "", Length),
            (Does::Point(_), "z") => (Said::same("Z"), "", Length),
            (_, "taper") => (say!("Draft", as "slope of a wall"), "", Angle),
            (_, "angle") => (say!("Angle"), "", Angle),
            (Does::Pattern(_), "turn") => (say!("Angle"), "", Angle),
            (Does::Match(_), "pull") => (say!("Pull"), "", Percent),
            (_, "reach") => (say!("Reaches back"), "", Percent),
            (Does::Loft(_), "pull") => (say!("Pull at the start"), "", Percent),
            (Does::Loft(_), "pull2") => (say!("Pull at the end"), "", Percent),
            (_, "pull") => (say!("Pull at the first"), "", Percent),
            (_, "pull2") => (say!("Pull at the second"), "", Percent),
            (Does::Curve(_), "turn") => (say!("Begins at"), "", Angle),
            (_, "turn") => (say!("Turn", as "angle"), "", Angle),
            (_, "w") => (say!("Width"), "", Length),
            (_, "l") => (say!("Length"), "", Length),
            (Does::Simple(Simple { shape: Outline::Slot, .. }), "d") => (say!("Width"), "", Length),
            (Does::Ruled(_), "d") => (say!("Length"), "", Length),
            (Does::Extend(_), "d") => (say!("Further by"), "", Length),
            (_, "bulge") => (say!("Bulge"), "", Percent),
            (Does::Plane(_) | Does::Sheet(_) | Does::Push(_), "d") => (say!("Distance"), "", Length),
            (Does::Curve(Curve { how: Bow::Helix, d2: Some(_), .. }), "d") => (say!("Diameter below"), "⌀", Length),
            (Does::Curve(Curve { how: Bow::Spiral, .. }), "d") => (say!("Inner diameter"), "⌀", Length),
            (Does::Curve(_), "d2") => (say!("Diameter above"), "⌀", Length),
            (Does::Curve(Curve { how: Bow::Spiral, .. }), "pitch") => (say!("Gap between turns"), "", Length),
            (Does::Curve(_), "pitch") => (say!("Pitch"), "", Length),
            (Does::Curve(_), "n") => (say!("Turns", as "how many times round"), "", Length),
            (Does::Curve(Curve { how: Bow::Through, .. }), "r") => (say!("Corners"), "R", Length),
            (Does::Curve(_), "round") => (say!("Corner here"), "R", Length),
            (Does::Curve(Curve { how: Bow::Through | Bow::Net, .. }), "x") => (Said::same("X"), "", Length),
            (Does::Curve(Curve { how: Bow::Through | Bow::Net, .. }), "y") => (Said::same("Y"), "", Length),
            (Does::Curve(_), "z") => (Said::same("Z"), "", Length),
            (Does::Curve(_), "low") => (say!("t from"), "", Plain),
            (Does::Curve(_), "high") => (say!("t to"), "", Plain),
            (Does::Hole(Hole { head: Head::Sunk, .. }), "d") => (say!("Bore"), "⌀", Length),
            (_, "d") => (say!("Diameter"), "⌀", Length),
            (Does::Solid(Solid { shape: Round3::Ring, .. }), "d2") => (say!("Thickness"), "⌀", Length),
            (_, "d2") => (say!("Top diameter"), "⌀", Length),
            (Does::Hole(Hole { head: Head::Cone, .. }), "seat") => (say!("Cone", as "for the head of a screw"), "⌀", Length),
            (_, "seat") => (say!("Seat", as "for the head of a screw"), "⌀", Length),
            (_, "deep") => (say!("Seat depth"), "", Length),
            (Does::Simple(_), "r") => (say!("Corners"), "R", Length),
            (Does::Round(Round { vary: Some(_), .. }), "r") => (say!("At the start"), "R", Length),
            (Does::Round(_), "r2") => (say!("At the end"), "R", Length),
            (Does::Round(_), "wide") => (say!("Radius"), "R", Length),
            (Does::Round(_), "at") => (say!("Place", as "along an edge"), "", Percent),
            (Does::Round(Round { smooth: false, .. }), "r") => (say!("Radius"), "R", Length),
            (_, "r") => (say!("Size"), "", Length),
            (_, "r2") => (say!("Other side"), "", Length),
            (Does::Sew(_), "gap") => (say!("Largest gap"), "", Length),
            (Does::Extrude(_) | Does::Revolve(_) | Does::Rib(_) | Does::Thicken(_), "t") => (say!("Thickness"), "", Length),
            (_, "t") => (say!("Wall"), "", Length),
            (_, "len") => (say!("Length"), "", Length),
            (_, "pitch") => (say!("Pitch"), "", Length),
            (Does::Pattern(_), "m") => (say!("Second count"), "", Count),
            (_, "n") => (say!("Count"), "", Count),
            (Does::Pattern(_), "gap2") => (say!("Second spacing"), "", Length),
            (_, "gap") => (say!("Spacing"), "", Length),
            (_, "circle") => (say!("Circle"), "⌀", Length),
            (Does::Move(_), "x") => (say!("Along X"), "", Length),
            (Does::Move(_), "y") => (say!("Along Y"), "", Length),
            (Does::Move(_), "z") => (say!("Along Z"), "", Length),
            (Does::Move(_), "scale") => (say!("Size"), "", Percent),
            (Does::Move(_), "sx") => (say!("Size along X"), "", Percent),
            (Does::Move(_), "sy") => (say!("Size along Y"), "", Percent),
            (Does::Move(_), "sz") => (say!("Size along Z"), "", Percent),
            (Does::Letters(Letters { stand: Stand::Left, .. }), "x") => (say!("Left end, X"), "", Length),
            (Does::Letters(Letters { stand: Stand::Right, .. }), "x") => (say!("Right end, X"), "", Length),
            (_, "x") => (say!("Middle, X"), "", Length),
            (_, "y") => (say!("Middle, Y"), "", Length),
            (_, "z") => (say!("Middle, Z"), "", Length),
            _ => (say!("Size"), "", Length),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::Side;

    #[test]
    fn numbers_and_names_are_found() {
        let f = Face { step: 2, side: Side::End(0), copy: 0, comp: 0, near: [0.0; 3] };
        let mut s = Step { id: 5, does: Does::Hole(Hole { on: On::Face(f), spots: vec![Spot::default(), Spot { x: "reach".into(), y: 0.0.into() }], fit: Fit::Plain, h: Some(8.0.into()), ..Default::default() }), ..Default::default() };
        assert_eq!(s.numbers().iter().map(|n| n.0).collect::<Vec<_>>(), [Key("d", 0), Key("seat", 0), Key("deep", 0), Key("h", 0), Key("x", 0), Key("y", 0), Key("x", 1), Key("y", 1)]);
        assert_eq!(s.uses().into_iter().collect::<Vec<_>>(), [2]);
        *s.numbers_mut()[6].1 = "wall".into();
        assert_eq!(s.numbers()[6].1.0, "wall");
        assert_eq!(s.main(), Some(Key("seat", 0)));
        assert_eq!(s.about(Key("seat", 0)).0, "Seat");
        for r in s.refs_mut() { if let RefMut::Face(f) = r { f.step = 9; } }
        assert!(s.uses().contains(&9));
    }

    #[test]
    fn every_kind_survives_being_written() {
        let f = Face { step: 2, side: Side::Wall(4), copy: 0, comp: 0, near: [1.0, 2.0, 3.0] };
        let e = Edge::new(f, Face { side: Side::End(0), ..f }, [0.5; 3]);
        let b = Body { step: 1, piece: 0 };
        let all = [
            Does::Extrude(Extrude { of: 1, shapes: vec![Region { lines: vec![3, 4], at: [1.0, 2.5] }], h: "thick".into(), to: To::Two(3.0.into()), result: Blend::Cut, ..Default::default() }),
            Does::Extrude(Extrude { of: 1, thin: Some("wall".into()), stands: Stands::In, lines: vec![3, 9], start: 2.0.into(), ..Default::default() }), Does::Revolve(Revolve { of: 1, thin: Some(1.5.into()), stands: Stands::Out, ..Default::default() }),
            Does::Revolve(Revolve { of: 1, axis: Axis::Line((1, 7)), ..Default::default() }), Does::Sweep(Sweep { of: 1, along: 2, edges: vec![e], ..Default::default() }), Does::Sweep(Sweep { along: 2, wire: Some(3.0.into()), wall: Some(0.5.into()), put: true, axial: true, ..Default::default() }),
            Does::Curve(Curve { on: On::Face(f), d2: Some(8.0.into()), left: true, counted: true, ..Default::default() }), Does::Curve(Curve { how: Bow::Spiral, flip: true, ..Default::default() }), Does::Curve(Curve { how: Bow::Through, stops: vec![Stop::default(), Stop { z: "h/2".into(), leg: Some(Leg::Smooth), round: Some("w".into()), tie: Some(Tip { edge: Some(e), last: true, ..Default::default() }), ..Default::default() }, Stop { tie: Some(Tip { of: 1, line: 4, ..Default::default() }), ..Default::default() }], straight: true, closed: true, ..Default::default() }), Does::Loft(Loft { through: vec![1, 2], ruled: true, result: Blend::New, ..Default::default() }),
            Does::Simple(Simple { on: On::Face(f), shape: Outline::Slot, to: To::Face(f), ..Default::default() }), Does::Solid(Solid { shape: Round3::Ring, ..Default::default() }),
            Does::Hole(Hole { circle: Some(Circle::default()), spots: vec![Spot::default()], ..Default::default() }), Does::Round(Round { at: vec![Pick::Edge(e), Pick::Face(f)], r: 2.0.into(), smooth: true, vary: Some(Vary { by: vec![Width::default()], ..Default::default() }), ends: true }),
            Does::Chamfer(Chamfer { at: vec![Pick::Face(f)], other: Some(2.0.into()), ..Default::default() }), Does::Chamfer(Chamfer { at: vec![Pick::Face(f)], angle: Some(30.0.into()), turn: true, ends: true, ..Default::default() }), Does::Shell(Shell { open: vec![f], ..Default::default() }), Does::Draft(Draft { faces: vec![f], from: On::Face(f), ..Default::default() }), Does::Erase(Erase { faces: vec![f] }), Does::Swap(Swap { faces: vec![f], by: Some(On::Face(f)) }), Does::Swap(Swap { faces: vec![f], by: None }), Does::Push(Push { faces: vec![f], d: (-3.0).into() }), Does::Score(Score { faces: vec![f], of: 1, lines: vec![2, 5], one: true, flip: true, ..Default::default() }), Does::Score(Score { faces: vec![f], by: Some(On::Face(f)), ..Default::default() }), Does::Score(Score { faces: vec![f], with: Some(b), ..Default::default() }),
            Does::Bridge(Bridge { a: Tip { edge: Some(e), last: true, how: Joint::Flow, pull: "reach".into(), ..Default::default() }, b: Tip { of: 1, line: 4, ..Default::default() }, whole: true }), Does::Bridge(Bridge::default()),
            Does::Meet(Meet { a: Party { of: 1, lines: vec![3, 5], ..Default::default() }, b: Party { faces: vec![f, f], ..Default::default() }, which: 2 }), Does::Meet(Meet { a: Party { with: Some(b), ..Default::default() }, b: Party { by: Some(On::Plane(3)), ..Default::default() }, which: 0 }),
            Does::Extrude(Extrude { of: 1, lines: vec![2], result: Blend::Skin, ..Default::default() }), Does::Sheet(Sheet { faces: vec![f], ..Default::default() }), Does::Sheet(Sheet { of: 1, shapes: vec![Region { lines: vec![3, 4], at: [1.0, 2.5] }], ..Default::default() }),
            Does::Thicken(Thicken { bodies: vec![b], t: "wall".into(), stands: Stands::Middle, result: Blend::Join }), Does::Sew(Sew { bodies: vec![b, b], gap: 0.1.into() }), Does::Sheet(Sheet { faces: vec![f], d: "-wall".into(), ..Default::default() }), Does::Extend(Extend { edges: vec![Edge::new(f, f, [2.0; 3])], bodies: vec![b], d: 4.0.into() }), Does::Patch(Patch { edges: vec![Edge::new(f, f, [2.0; 3])], bodies: vec![b], smooth: true, bulge: 80.0.into(), sew: false, ..Default::default() }), Does::Ruled(Ruled { edges: vec![Edge::new(f, f, [2.0; 3])], bodies: vec![b], d: "wall".into(), angle: 30.0.into(), dir: Some(Axis::Face(f)), flip: true, other: true, sew: false }),
            Does::Span(Span { a: Rail { edges: vec![Edge::new(f, f, [2.0; 3])], how: Joint::Flow, pull: "reach".into(), ..Default::default() }, b: Rail { of: 3, ..Default::default() }, along: vec![Rail { of: 4, ..Default::default() }], sew: false }), Does::Net(Net { a: vec![Rail { edges: vec![e], ..Default::default() }, Rail { of: 2, ..Default::default() }], b: vec![Rail { of: 5, ..Default::default() }], sew: false }), Does::Match(Match { edges: vec![Edge::new(f, f, [2.0; 3])], to: Rail { edges: vec![e], ..Default::default() }, reach: 40.0.into(), sew: true }), Does::Untrim(Untrim { edges: vec![e], bodies: vec![b] }),
            Does::Patch(Patch { edges: vec![e], smooth: true, bend: true, odd: vec![(e, Joint::Touch)], through: vec![4], ..Default::default() }), Does::Loft(Loft { through: vec![2], a: Rail { edges: vec![e], ..Default::default() }, b: Rail { edges: vec![e, e], how: Joint::Touch, ..Default::default() }, result: Blend::Skin, ..Default::default() }), Does::Split(Split { bodies: vec![b], of: 3, one: true, ..Default::default() }),
            Does::Pattern(Pattern { what: vec![3], how: Array::Grid(Grid { a: Axis::Edge(e), ..Default::default() }), ..Default::default() }), Does::Mirror(Mirror { bodies: vec![b], about: On::Plane(3), ..Default::default() }),
            Does::Combine(Combine { to: vec![b], with: vec![b], result: Blend::Common, keep: true }), Does::Split(Split { bodies: vec![b], by: On::Front, one: true, flip: true, ..Default::default() }), Does::Split(Split { with: Some(b), ..Default::default() }), Does::Move(Move { bodies: vec![b], each: true, sy: "reach".into(), sz: 250.0.into(), ..Default::default() }), Does::Meshed(Meshed { bodies: vec![b], act: Netting::Fewer, count: false, off: "wall".into(), ..Default::default() }), Does::Meshed(Meshed { bodies: vec![b], act: Netting::Calm, most: Some(0.1.into()), ..Default::default() }), Does::Meshed(Meshed { bodies: vec![b], act: Netting::Mend, holes: Some(5.0.into()), crumbs: true, ..Default::default() }), Does::Meshed(Meshed { bodies: vec![b], act: Netting::Solid, round: false, ..Default::default() }),
            Does::Move(Move { bodies: vec![b], copy: true, size: 150.0.into(), ..Default::default() }),
            Does::Flex(Flex { bodies: vec![b], axis: Axis::Edge(e), from: "gap".into(), upto: 3.0.into(), side: 90.0.into(), keeps: Keeps::Inner, stays: Stays::Middle, ..Default::default() }), Does::Flex(Flex { bodies: vec![b, b], how: Flexing::Taper, axis: Axis::X, one: true, size: 30.0.into(), ..Default::default() }), Does::Flex(Flex { bodies: vec![b], how: Flexing::Stretch, more: "reach".into(), ..Default::default() }),
            Does::Sketch(Sketch { repeats: vec![Repeat::default(), Repeat { id: 4, of: vec![3, 0, 9], ring: true, many: "holes".into(), apart: 7.5.into(), total: true, along: 12, toward: "tilt".into(), rows: 2.0.into(), gap: 11.0.into(), across: 60.0.into(), on: 5, over: 180.0.into(), upright: true, skip: vec![(1, 0), (2, 1)] }], texts: vec![Lettering::default(), Lettering { id: 3, on: 7, words: "M6 \"left\"\n{thick} mm".into(), tall: "wall".into(), stroke: Stroke::Bold, stand: Stand::Right, back: true, mirrored: true, lift: 1.0.into(), shift: (-2.0).into(), gap: 0.1.into(), turn: 45.0.into() }], ..Default::default() }),
            Does::Letters(Letters { on: On::Face(f), words: "M6 \"left\"\n{thick} mm".into(), stand: Stand::Right, stroke: Stroke::Bold, result: Blend::Join, ..Default::default() }),
            Does::Project(Project { of: 1, onto: vec![f], how: Print::Out, flip: true, ..Default::default() }), Does::Project(Project { of: 1, ..Default::default() }), Does::Rib(Rib { of: 1, lines: vec![4], stands: Stands::Out, grows: Grows::Down, flip: true, ..Default::default() }),
            Does::Beside(crate::beside::Beside { of: 1, row: Some(2), only: Some(b), place: [0.6, 0.8, 0.0, 0.0, 1.0 / 3.0, -2.0, 1e-7], ..Default::default() }),
            Does::Plane(Plane { from: On::Face(f), about: Axis::Face(f), ..Default::default() }), Does::Plane(Plane { how: Lies::Three, at: vec![Spot3::Zero, Spot3::Start(e), Spot3::Dot((1, (4, 1)))], ..Default::default() }), Does::Plane(Plane { how: Lies::Touch, touch: Some(f), flip: true, ..Default::default() }), Does::Plane(Plane { how: Lies::Midway, to: Some(On::Face(f)), ..Default::default() }), Does::Plane(Plane { how: Lies::Square, about: Axis::Edge(e), at: vec![Spot3::End(e)], ..Default::default() }),
            Does::Axle(Axle { of: Some(Axis::Step(7)), ..Default::default() }), Does::Axle(Axle { how: Rod::Two, at: vec![Spot3::Middle(e), Spot3::Centre(e)], ..Default::default() }), Does::Axle(Axle { how: Rod::Cross, a: Some(On::Top), b: Some(On::Plane(3)), ..Default::default() }), Does::Axle(Axle { how: Rod::Square, at: vec![Spot3::Step(4)], a: Some(On::Face(f)), ..Default::default() }),
            Does::Point(Point::default()), Does::Point(Point { how: Mark::Between, at: vec![Spot3::Face(f), Spot3::Zero], ..Default::default() }), Does::Point(Point { how: Mark::Cross, of: Some(Axis::Step(5)), on: Some(On::Right), ..Default::default() }),
            Does::Hole(Hole { of: 1, dots: vec![(3, 0), (9, 2)], flip: true, fit: Fit::Pipe, screw: "G 1/4".into(), ..Default::default() }), Does::Hole(Hole { fit: Fit::Plain, taper: Some("2 * atan(1/100)".into()), small: true, ..Default::default() }),
            Does::Pattern(Pattern { what: vec![3], skip: vec![(1, 0), (2, 1)], other: vec![Other { at: (3, 0), x: "reach".into(), own: vec![Instead { of: 3, key: "d".into(), no: 0, is: 9.0.into() }], ..Default::default() }], ..Default::default() }),
            Does::File(File { name: "a.step".into(), data: Arc::new("ISO-10303-21;\nDATA;\n".into()), seen: true }), Does::Image(Image { on: On::Face(f), name: "a \"b\".jpg".into(), data: Arc::new("/9j/4AA+".into()), size: (1600, 1200), w: "wide".into(), clear: 70, flip: true, over: true, ..Default::default() }), Does::Case(crate::case::tests::case()), Does::Circuit(crate::circuit::tests::circuit()),
            Does::Plate(Plate::default()), Does::Plate(Plate { form: Form::Path, of: 1, lines: vec![2, 3], flip: true, rule: crate::metal::Rule { slot: Some(1.0.into()), relief: crate::metal::Relief::Tear, ..Default::default() }, ..Default::default() }), Does::Plate(Plate { form: Form::Drawn, of: 1, shapes: vec![Region::default()], ..Default::default() }),
            Does::Flange(Flange { edges: vec![e], r: Some("reach".into()), seat: crate::metal::Seat::Beyond, corner: crate::metal::Corner::Mitre, flip: true, ..Default::default() }), Does::Hem(Hem { edges: vec![e], curl: Curl::Rolled, ..Default::default() }), Does::Hem(Hem { curl: Curl::Drop, ..Default::default() }), Does::Fold(Fold { of: 1, lines: vec![4], jog: Some(5.0.into()), r: Some(1.0.into()), down: true, ..Default::default() }),
            Does::Convert(Convert { face: Some(f), bends: vec![Pick::Edge(e), Pick::Face(f)], flip: true, corner: crate::metal::Corner::Open, ..Default::default() }), Does::Morph(Morph { from: 1, to: 2, n: "many".into(), ..Default::default() }), Does::Stamp(Stamp { on: On::Face(f), spots: vec![Spot::default()], press: Press::Bead, r: Some(1.0.into()), ..Default::default() }), Does::Stamp(Stamp { of: 1, dots: vec![(3, 1)], press: Press::Collar, ..Default::default() }),
            Does::Plastic(Plastic { on: On::Face(f), spots: vec![Spot::default()], with: Some(b), sizes: vec![crate::plastic::Own { of: "h".into(), to: "reach".into() }], screw: "M4".into(), hold: crate::plastic::Hold::Direct, mate: false, ..Default::default() }), Does::Plastic(Plastic { seats: vec![crate::plastic::Seat { edge: e, along: 3.0.into() }], opens: true, catch: crate::plastic::Catch::Window, flip: true, way: crate::plastic::Way::Moulded, ..Plastic::new(crate::plastic::What::Snap) }),
            Does::Mould(Mould::default()), Does::Mould(Mould { of: Some(b), cast: crate::mould::Cast::Silicone, resin: "pp".into(), open: crate::mould::Toward::Front, fill: crate::mould::Toward::Down, shrink: Some(1.5.into()), wall: Some("reach".into()), over: Some(9.0.into()), slides: 2.0.into(), pins: false, feed: false, vents: false, trays: false }),
            Does::Clay(Clay { on: On::Face(f), cage: Caged(Arc::new({ let mut c = kern_form::Cage::block(kern_form::Vec3::new(30.1, 20.0, 10.0 / 3.0), [2, 1, 1]).unwrap(); c.symmetric(kern_form::Vec3::ZERO, kern_form::Vec3::X).unwrap(); let e = c.edges()[3]; c.sharpen(&[e], 0.4).unwrap(); c })), result: Blend::Join }), Does::Clay(Clay::default()),
            Does::Norm(Norm { on: On::Face(f), of: "ball".into(), size: "608".into(), len: "reach".into(), flip: true, real: true, open: true, ..Norm::default() }), Does::Norm(Norm::default()),
            Does::Shaft(Bar { on: On::Face(f), stages: vec![crate::machine::Stage { long: 12.0, d: 8.0, round: 0.3 }, crate::machine::Stage::default()], slots: vec![crate::machine::Slot::default()], grooves: vec![crate::machine::Groove { at: 3.0, ..Default::default() }], bore: "reach".into(), ..Bar::default() }), Does::Shaft(Bar::default()),
            Does::Spring(Coil { winds: Winds::Pull, d: "reach".into(), ends: crate::machine::Ends::Open, left: true, legs: [1.0, 2.0], start: 3.0, ..Coil::default() }), Does::Spring(Coil::default()),
            Does::Gear(Gear { on: On::Face(f), form: crate::gears::Form::Ring, m: "module".into(), z: 60.0.into(), thin: 0.1, pegs: vec![crate::gears::Peg { at: [1.0, 2.0, 3.0], ..crate::gears::Peg::default() }], flip: true, ..Gear::default() }), Does::Gear(Gear::default()),
            Does::Curve(Curve { how: Bow::Net, stops: vec![Stop::default(), Stop { z: "high".into(), ..Default::default() }], rods: vec![Strut { id: 3, a: 0, b: 1 }], ..Default::default() }),
            Does::Frame(Frame { of: vec![1, 2], skip: vec![(1, 4)], edges: vec![e], kind: "angle".into(), size: "40 × 4".into(), own: 3, turn: "tilt".into(), spot: 0, meet: crate::frames::Meet::Butt, gap: 1.5.into(), cope: false, whole: false, joints: vec![crate::frames::Joint { bar: 4100, last: true, how: crate::frames::Meet::Square, first: 4101 }], unlike: vec![crate::frames::Unlike { bar: 4100, size: "50 × 5".into(), turn: 90.0.into() }] }), Does::Frame(Frame::default()),
            Does::Cabinet(Cabinet { on: On::Face(f), w: "wide".into(), fixed: true, rows: true, rear: crate::wood::Rear::On, doors: crate::wood::Doors::Two, bond: Bond { how: crate::wood::Bind::Dovetail, d: Some(6.0.into()), wide: Some("gap".into()), stop: 10.0.into(), ..Default::default() }, ..Default::default() }), Does::Cabinet(Cabinet::default()),
            Does::Chest(Chest { inside: true, lid: crate::wood::Lid::Loose, floor: crate::wood::Floor::None, nx: 3.0.into(), ..Default::default() }), Does::Chest(Chest::default()),
            Does::Joinery(Joinery { bodies: vec![Body { step: 1, piece: 0 }, Body { step: 2, piece: 1 }], odd: vec![crate::wood::Odd { a: Body { step: 1, piece: 0 }, b: Body { step: 2, piece: 1 }, how: crate::wood::Bind::Screw }], ..Default::default() }), Does::Banding(Banding { faces: vec![f], t: "edge".into() }),
            Does::Cap(Cap { ends: vec![f], seat: crate::frames::Seat::In, t: "wall".into(), back: 2.0.into() }), Does::Gusset(Gusset { at: vec![(f, f)], w: "leg".into(), ..Default::default() }),
        ];
        for d in all {
            let s = Step { id: 9, name: "A \"name\"".into(), off: true, note: "x".into(), does: d };
            let mut t = String::new();
            s.save().write(&mut t);
            assert_eq!(Step::load(&Node::read(&t).unwrap()[0].1).unwrap(), s, "{t}");
            assert_eq!(Step::load(&s.whole().bare()).unwrap(), s, "{t}");
            for (k, _) in s.numbers() { assert!(!s.about(k).0.is_empty()); }
            assert!(!s.usual_name().is_empty() && !s.icon().is_empty());
        }
    }
}

impl Sketch {
    /// An ellipse or a spline in it goes along with something that is no curve in space.
    pub(crate) fn follows_curves(&self) -> bool {
        self.ties.iter().any(|(line, from)| !matches!(from, Source::Cast(Cast::Line(((_, 0), _)))) && self.draw.0.entity(app_sketch::EntityId::new(*line)).is_some_and(|e| e.is_curve()))
    }
}
