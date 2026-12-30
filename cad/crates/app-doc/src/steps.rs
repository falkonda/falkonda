//! What a part is made of: the steps, each with its numbers and with the names of what it works on.
use crate::case::{Case, Own};
use crate::circuit::Circuit;
use crate::names::{Body, Edge, Face};
use crate::norms::Norm;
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
    fn load(n: &Node) -> Read<Self> { app_sketch::Sketch::from_text(n.str()?).map(Drawing).map_err(|e| Bad(format!("{e}"))) }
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
    }
}
choice! {
    /// What becomes of a new shape.
    pub enum Blend { Join = "join", Cut = "cut", Common = "common", New = "new" }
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
        /// A line of another sketch: its step and its number.
        Line(((u32, u32), (u32, u32))) = "line",
        /// Where a round face ends for the eye that looks straight at the drawing.
        Rim((Face, (u32, u32))) = "rim",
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
        match self { Self::Edge(e) | Self::Cast(Cast::Bit((e, _))) => !gone.contains(&e.a.step) && !gone.contains(&e.b.step), Self::Cast(Cast::Line(((s, _), _))) => !gone.contains(s), Self::Cast(Cast::Rim((f, _))) => !gone.contains(&f.step) }
    }
}
/// A plain edge is written as in the first version of the files: it has three parts, everything else has two.
impl Save for Source {
    fn save(&self) -> Node { match self { Self::Edge(e) => e.save(), Self::Cast(c) => c.save() } }
    fn load(n: &Node) -> Read<Self> { if n.list()?.len() == 3 { Edge::load(n).map(Self::Edge) } else { Cast::load(n).map(Self::Cast) } }
}
record! {
    pub struct Sketch {
        pub on: On = On::Top,
        pub draw: Drawing = Drawing::default(),
        pub puts: Vec<Put> = vec![],
        /// Lines that were projected from the part or from another sketch, by their numbers: they go where that goes.
        pub ties: Vec<(u32, Source)> = vec![],
    }
}
record! {
    pub struct Extrude {
        pub of: u32 = 0,
        /// None means everything that is closed.
        pub shapes: Vec<Region> = vec![],
        pub h: Num = Num::from(10.0),
        pub to: To = To::Far,
        pub flip: bool = false,
        pub taper: Num = Num::from(0.0),
        pub result: Blend = Blend::Join,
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
        pub result: Blend = Blend::Join,
    }
}
choice! {
    /// How a curve in space runs.
    pub enum Bow {
        /// Around an axis and along it. With another diameter at its end it is a cone.
        Helix = "helix",
        /// Flat, wider with every turn.
        Spiral = "spiral",
        /// Through places.
        Through = "through",
    }
}
record! { pub struct Stop { pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub z: Num = Num::from(0.0) } }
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
        /// Straight from place to place, with corners of this radius.
        pub straight: bool = false,
        pub r: Num = Num::from(0.0),
        pub closed: bool = false,
    }
}
record! { pub struct Loft { pub through: Vec<u32> = vec![], pub ruled: bool = false, pub result: Blend = Blend::Join } }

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
    }
}

choice! { pub enum Pick { Edge(Edge) = "edge", Face(Face) = "face" } }
record! { pub struct Round { pub at: Vec<Pick> = vec![], pub r: Num = Num::from(1.5), /** Its curve runs into the faces without a jump in curvature; `r` is then how far it reaches into them. */ pub smooth: bool = false } }
record! { pub struct Chamfer { pub at: Vec<Pick> = vec![], pub r: Num = Num::from(1.0), pub other: Option<Num> = None } }
record! { pub struct Shell { pub open: Vec<Face> = vec![], pub t: Num = Num::from(2.0) } }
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
record! { pub struct Pattern { pub what: Vec<u32> = vec![], pub bodies: Vec<Body> = vec![], pub how: Array = Array::Ring(Ring::default()) } }
record! { pub struct Mirror { pub what: Vec<u32> = vec![], pub bodies: Vec<Body> = vec![], pub about: On = On::Right, pub join: bool = true } }
record! { pub struct Combine { pub to: Vec<Body> = vec![], pub with: Vec<Body> = vec![], pub result: Blend = Blend::Join, pub keep: bool = false } }
record! { pub struct Split { pub bodies: Vec<Body> = vec![], pub by: On = On::Right, pub one: bool = false, pub flip: bool = false } }
record! {
    pub struct Move {
        pub bodies: Vec<Body> = vec![],
        pub x: Num = Num::from(0.0), pub y: Num = Num::from(0.0), pub z: Num = Num::from(0.0),
        pub axis: Axis = Axis::Z, pub turn: Num = Num::from(0.0),
        /// In percent. The bodies grow or shrink around the middle of their mass, before they turn and move.
        pub size: Num = Num::from(100.0),
        pub copy: bool = false,
    }
}
record! { pub struct Plane { pub from: On = On::Top, pub d: Num = Num::from(10.0), pub about: Axis = Axis::X, pub angle: Num = Num::from(0.0) } }
record! { pub struct File { pub name: String = String::new(), pub data: Arc<String> = Arc::default() } }

choice! {
    pub enum Does {
        Sketch(Sketch) = "sketch", Extrude(Extrude) = "extrude", Revolve(Revolve) = "revolve", Sweep(Sweep) = "sweep", Loft(Loft) = "loft",
        Simple(Simple) = "simple", Solid(Solid) = "solid", Letters(Letters) = "letters", Project(Project) = "project", Hole(Hole) = "hole",
        Round(Round) = "round", Chamfer(Chamfer) = "chamfer", Shell(Shell) = "shell", Draft(Draft) = "draft", Thread(Thread) = "thread",
        Pattern(Pattern) = "pattern", Mirror(Mirror) = "mirror",
        Combine(Combine) = "combine", Split(Split) = "split", Move(Move) = "move",
        Plane(Plane) = "plane", Curve(Curve) = "curve", File(File) = "file", Case(Case) = "case", Circuit(Circuit) = "circuit", Norm(Norm) = "norm",
    }
}
impl Does {
    /// What becomes of the shape it makes, where that can be chosen.
    pub fn blend_mut(&mut self) -> Option<&mut Blend> { match self { Does::Extrude(x) => Some(&mut x.result), Does::Revolve(x) => Some(&mut x.result), Does::Sweep(x) => Some(&mut x.result), Does::Loft(x) => Some(&mut x.result), Does::Simple(x) => Some(&mut x.result), Does::Solid(x) => Some(&mut x.result), Does::Letters(x) => Some(&mut x.result), Does::Combine(x) => Some(&mut x.result), _ => None } }
    pub fn flip_mut(&mut self) -> Option<&mut bool> { match self { Does::Extrude(x) => Some(&mut x.flip), Does::Revolve(x) => Some(&mut x.flip), Does::Simple(x) => Some(&mut x.flip), Does::Project(x) => Some(&mut x.flip), Does::Split(x) => Some(&mut x.flip), Does::Norm(x) => Some(&mut x.flip), _ => None } }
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
pub enum Kind { Length, Angle, Count }

/// Something a step works on.
#[derive(Clone, Copy, Debug)]
pub enum Ref<'a> { Step(&'a u32), Face(&'a Face), Edge(&'a Edge), Body(&'a Body) }
pub enum RefMut<'a> { Step(&'a mut u32), Face(&'a mut Face), Edge(&'a mut Edge), Body(&'a mut Body) }

macro_rules! numbers_of {
    ($does:expr, $v:ident) => {{
        macro_rules! put { ($k:literal, $n:expr) => { $v.push((Key($k, 0), $n)) }; ($k:literal, $i:expr, $n:expr) => { $v.push((Key($k, $i), $n)) }; }
        match $does {
            Does::Sketch(_) | Does::Loft(_) | Does::Combine(_) | Does::Split(_) | Does::Mirror(_) | Does::File(_) | Does::Circuit(_) => {}
            Does::Sweep(Sweep { wire, wall, .. }) => if let Some(d) = wire { put!("d", d); if let Some(t) = wall { put!("t", t); } }
            Does::Curve(Curve { how, x, y, d, d2, pitch, h, n, counted, turn, stops, straight, r, .. }) => match how {
                Bow::Helix => { put!("d", d); if let Some(d) = d2 { put!("d2", d); } put!("h", h); if *counted { put!("n", n); } else { put!("pitch", pitch); } put!("turn", turn); put!("x", x); put!("y", y); }
                Bow::Spiral => { put!("d", d); put!("pitch", pitch); put!("n", n); put!("turn", turn); put!("x", x); put!("y", y); }
                Bow::Through => {
                    if *straight { put!("r", r); }
                    for (i, Stop { x, y, z }) in stops.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); put!("z", i as u32, z); }
                }
            }
            Does::Norm(Norm { of, x, y, len, .. }) => { if crate::norms::family(of).is_some_and(|f| f.long() != crate::norms::Long::None) { put!("len", len); } put!("x", x); put!("y", y); },
            Does::Extrude(Extrude { h, to, taper, .. }) => { put!("h", h); if let To::Two(n) = to { put!("h2", n); } put!("taper", taper); }
            Does::Revolve(Revolve { angle, .. }) => put!("angle", angle),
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
            Does::Hole(Hole { spots, circle, fit, head, d, seat, deep, h, .. }) => {
                if let Fit::Plain = fit { put!("d", d); match head { Head::None => {} Head::Sunk => { put!("seat", seat); put!("deep", deep); } Head::Cone => put!("seat", seat) } }
                if let Some(h) = h { put!("h", h); }
                if let Some(Circle { d, n, turn }) = circle { put!("n", n); put!("circle", d); put!("turn", turn); }
                for (i, Spot { x, y }) in spots.into_iter().enumerate() { put!("x", i as u32, x); put!("y", i as u32, y); }
            }
            Does::Round(Round { r, .. }) => put!("r", r),
            Does::Chamfer(Chamfer { r, other, .. }) => { put!("r", r); if let Some(o) = other { put!("r2", o); } }
            Does::Shell(Shell { t, .. }) => put!("t", t),
            Does::Draft(Draft { angle, .. }) => put!("angle", angle),
            Does::Thread(Thread { pitch, len, .. }) => { if let Some(n) = len { put!("len", n); } if let Some(n) = pitch { put!("pitch", n); } }
            Does::Pattern(Pattern { how, .. }) => match how {
                Array::Ring(Ring { n, turn, .. }) => { put!("n", n); put!("turn", turn); }
                Array::Grid(Grid { n, gap, m, gap2, .. }) => { put!("n", n); put!("gap", gap); put!("m", m); put!("gap2", gap2); }
            },
            Does::Move(Move { x, y, z, turn, size, .. }) => { put!("x", x); put!("y", y); put!("z", z); put!("turn", turn); put!("scale", size); }
            Does::Plane(Plane { d, angle, .. }) => { put!("d", d); put!("angle", angle); }
            Does::Case(Case { gap, wall, floor, lid, below, above, corner, room, post, light, own, wide, deep, high, .. }) => {
                put!("wall", wall); put!("floor", floor); put!("lid", lid); put!("gap", gap); put!("below", below); put!("above", above); put!("corner", corner); put!("room", room); put!("post", post); put!("light", light);
                if let Some(n) = wide { put!("wide", n); } if let Some(n) = deep { put!("deep", n); } if let Some(n) = high { put!("high", n); }
                for Own { no, room, along, .. } in own { if let Some(n) = room { put!("room", *no, n); } if let Some(n) = along { put!("along", *no, n); } }
            }
        }
    }};
}

macro_rules! refs_of {
    ($does:expr, $v:ident, $R:ident) => {{
        macro_rules! on { ($o:expr) => { match $o { On::Plane(s) => $v.push($R::Step(s)), On::Face(f) => $v.push($R::Face(f)), _ => {} } }; }
        macro_rules! axis { ($o:expr) => { match $o { Axis::Line((s, _)) => $v.push($R::Step(s)), Axis::Face(f) => $v.push($R::Face(f)), Axis::Edge(e) => $v.push($R::Edge(e)), _ => {} } }; }
        macro_rules! to { ($o:expr) => { if let To::Face(f) = $o { $v.push($R::Face(f)); } }; }
        macro_rules! picks { ($o:expr) => { for p in $o { match p { Pick::Edge(e) => $v.push($R::Edge(e)), Pick::Face(f) => $v.push($R::Face(f)) } } }; }
        match $does {
            Does::Sketch(Sketch { on, ties, .. }) => { on!(on); for (_, e) in ties { match e { Source::Edge(e) | Source::Cast(Cast::Bit((e, _))) => $v.push($R::Edge(e)), Source::Cast(Cast::Line(((s, _), _))) => $v.push($R::Step(s)), Source::Cast(Cast::Rim((f, _))) => $v.push($R::Face(f)) } } }
            Does::Extrude(Extrude { of, to, .. }) => { $v.push($R::Step(of)); to!(to); }
            Does::Revolve(Revolve { of, axis, .. }) => { $v.push($R::Step(of)); axis!(axis); }
            Does::Sweep(Sweep { of, along, edges, .. }) => { if *of != 0 { $v.push($R::Step(of)); } if *along != 0 { $v.push($R::Step(along)); } for e in edges { $v.push($R::Edge(e)); } }
            Does::Loft(Loft { through, .. }) => for s in through { $v.push($R::Step(s)); },
            Does::Project(Project { of, onto, .. }) => { $v.push($R::Step(of)); for f in onto { $v.push($R::Face(f)); } }
            Does::Simple(Simple { on, to, .. }) => { on!(on); to!(to); }
            Does::Solid(Solid { on, .. }) | Does::Letters(Letters { on, .. }) | Does::Hole(Hole { on, .. }) | Does::Norm(Norm { on, .. }) | Does::Curve(Curve { on, .. }) => on!(on),
            Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => picks!(at),
            Does::Shell(Shell { open, .. }) => for f in open { $v.push($R::Face(f)); },
            Does::Draft(Draft { faces, from, .. }) => { for f in faces { $v.push($R::Face(f)); } on!(from); }
            Does::Thread(Thread { on, .. }) => for f in on { $v.push($R::Face(f)); },
            Does::Pattern(Pattern { what, bodies, how }) => {
                for s in what { $v.push($R::Step(s)); }
                for b in bodies { $v.push($R::Body(b)); }
                match how { Array::Ring(Ring { axis, .. }) => axis!(axis), Array::Grid(Grid { a, b, .. }) => { axis!(a); axis!(b); } }
            }
            Does::Mirror(Mirror { what, bodies, about, .. }) => { for s in what { $v.push($R::Step(s)); } for b in bodies { $v.push($R::Body(b)); } on!(about); }
            Does::Combine(Combine { to, with, .. }) => { for b in to { $v.push($R::Body(b)); } for b in with { $v.push($R::Body(b)); } }
            Does::Split(Split { bodies, by, .. }) => { for b in bodies { $v.push($R::Body(b)); } on!(by); }
            Does::Move(Move { bodies, axis, .. }) => { for b in bodies { $v.push($R::Body(b)); } axis!(axis); }
            Does::Plane(Plane { from, about, .. }) => { on!(from); axis!(about); }
            Does::File(_) | Does::Case(_) | Does::Circuit(_) => {}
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
    /// What becomes of the shape it makes, where that is a choice.
    pub fn result(&self) -> Option<&Blend> {
        match &self.does {
            Does::Extrude(e) => Some(&e.result), Does::Revolve(e) => Some(&e.result), Does::Sweep(e) => Some(&e.result), Does::Loft(e) => Some(&e.result),
            Does::Simple(e) => Some(&e.result), Does::Solid(e) => Some(&e.result), Does::Letters(e) => Some(&e.result), Does::Combine(e) => Some(&e.result), _ => None,
        }
    }
    pub fn cuts(&self) -> bool { matches!(self.does, Does::Hole(_) | Does::Project(Project { how: Print::In, .. })) || matches!(self.result(), Some(Blend::Cut | Blend::Common)) }

    /// What a new step of this kind is called.
    pub fn usual_name(&self) -> &'static str {
        match &self.does {
            Does::Sketch(_) => "Sketch", Does::Extrude(_) => if self.cuts() { "Cut" } else { "Extrude" }, Does::Revolve(_) => "Revolve", Does::Sweep(e) => match (&e.wire, &e.wall) { (None, _) => "Sweep", (_, None) => "Wire", _ => "Tube" }, Does::Loft(_) => "Loft",
            Does::Simple(s) => match (self.cuts(), &s.shape) { (true, _) => "Cut", (_, Outline::Rect) => "Block", (_, Outline::Circle) => "Cylinder", _ => "Slot" },
            Does::Solid(s) => match s.shape { Round3::Ball => "Ball", Round3::Cone => "Cone", Round3::Ring => "Ring" }, Does::Letters(_) => "Text", Does::Project(p) => match p.how { Print::Lines => "Projected lines", Print::In => "Engraving", Print::Out => "Raised shape" },
            Does::Hole(h) => match (&h.circle, &h.fit) { (Some(_), _) => "Bolt circle", (_, Fit::Thread) => "Threaded hole", (_, Fit::Insert) => "Hole for an insert", (_, Fit::Clear) => "Screw hole", _ => "Hole" },
            Does::Round(_) => "Round", Does::Chamfer(_) => "Chamfer", Does::Shell(_) => "Shell", Does::Draft(_) => "Draft", Does::Thread(_) => "Thread", Does::Pattern(_) => "Pattern", Does::Mirror(_) => "Mirror",
            Does::Combine(c) => match c.result { Blend::Cut => "Subtract", Blend::Common => "Overlap", _ => "Join" }, Does::Split(_) => "Split", Does::Move(_) => "Move", Does::Plane(_) => "Plane", Does::Curve(c) => match c.how { Bow::Helix => "Helix", Bow::Spiral => "Spiral", Bow::Through => "Curve" }, Does::File(_) => "File", Does::Case(_) => "Case", Does::Circuit(_) => "Circuit board", Does::Norm(n) => n.family().map_or("Standard part", |f| f.name),
        }
    }
    /// The name of its picture in the icon file.
    pub fn icon(&self) -> &'static str {
        match &self.does {
            Does::Sketch(_) => "sketch", Does::Extrude(_) | Does::Simple(_) => if self.cuts() { "pocket" } else { "extrude" }, Does::Revolve(_) => "revolve", Does::Sweep(_) => "sweep", Does::Loft(_) => "loft",
            Does::Solid(s) => match s.shape { Round3::Ball => "ball", Round3::Cone => "cone", Round3::Ring => "ring" }, Does::Letters(_) => "text3d", Does::Project(_) => "project", Does::Hole(h) => if h.circle.is_some() { "circlepattern" } else { "hole" },
            Does::Round(_) => "round", Does::Chamfer(_) => "chamfer", Does::Shell(_) => "shell", Does::Draft(_) => "draft", Does::Thread(_) => "thread", Does::Pattern(p) => if matches!(p.how, Array::Ring(_)) { "circlepattern" } else { "pattern" },
            Does::Mirror(_) => "mirror", Does::Combine(_) => "combine", Does::Split(_) => "split", Does::Move(_) => "move", Does::Plane(_) => "plane", Does::Curve(_) => "curve", Does::File(_) => "import", Does::Case(_) => "case", Does::Circuit(_) => "board", Does::Norm(_) => "norm",
        }
    }
    /// The number that says most about it, shown in the list.
    pub fn main(&self) -> Option<Key> {
        let k = match &self.does {
            Does::Extrude(e) => if matches!(e.to, To::Through | To::Face(_)) { return None } else { "h" }, Does::Simple(e) => if matches!(e.to, To::Through | To::Face(_)) { "d" } else { "h" },
            Does::Revolve(_) | Does::Draft(_) => "angle", Does::Solid(_) => "d", Does::Letters(_) => "tall", Does::Project(_) => "h", Does::Hole(h) => match (&h.circle, &h.fit, &h.head) { (Some(_), ..) => "n", (_, Fit::Plain, Head::Sunk) => "seat", (_, Fit::Plain, _) => "d", _ => return None },
            Does::Round(_) | Does::Chamfer(_) => "r", Does::Shell(_) => "t", Does::Thread(_) | Does::Norm(_) => "len", Does::Pattern(_) => "n", Does::Plane(_) | Does::Curve(_) | Does::Sweep(_) => "d", Does::Case(_) => "wall", _ => return None,
        };
        self.numbers().iter().map(|n| n.0).find(|n| n.0 == k)
    }

    /// What a number is called, the sign before it, and what kind it is.
    pub fn about(&self, k: Key) -> (&'static str, &'static str, Kind) {
        use Kind::*;
        let cut = self.cuts();
        match (&self.does, k.0) {
            (Does::Case(_), k) => (match k { "wall" => "Walls", "floor" => "Floor", "lid" => "Lid", "gap" => "Gap around the board", "below" => "Room below the board", "above" => "Air over the tallest part", "corner" => "Corners", "room" => "Room around the plugs", "post" => "Posts", "light" => "Holes over the lights", "wide" => "Width outside", "deep" => "Depth outside", "high" => "Height outside", "along" => "From the left end of the wall", _ => "Room" }, match k { "corner" => "R", "post" | "light" => "⌀", _ => "" }, Length),
            (Does::Extrude(_) | Does::Simple(_), "h") => (if cut { "Depth" } else { "Height" }, "", Length),
            (Does::Letters(_) | Does::Project(_), "h") => (if cut { "Depth" } else { "Height" }, "", Length),
            (_, "tall") => ("Letter height", "", Length),
            (_, "h2") => ("Other side", "", Length),
            (Does::Hole(_), "h") => ("Depth", "", Length),
            (_, "h") => ("Height", "", Length),
            (_, "taper") => ("Draft", "", Angle),
            (_, "angle") => ("Angle", "", Angle),
            (Does::Pattern(_), "turn") => ("Angle", "", Angle),
            (Does::Curve(_), "turn") => ("Begins at", "", Angle),
            (_, "turn") => ("Turn", "", Angle),
            (_, "w") => ("Width", "", Length),
            (_, "l") => ("Length", "", Length),
            (Does::Simple(Simple { shape: Outline::Slot, .. }), "d") => ("Width", "", Length),
            (Does::Plane(_), "d") => ("Distance", "", Length),
            (Does::Curve(Curve { how: Bow::Helix, d2: Some(_), .. }), "d") => ("Diameter below", "⌀", Length),
            (Does::Curve(Curve { how: Bow::Spiral, .. }), "d") => ("Inner diameter", "⌀", Length),
            (Does::Curve(_), "d2") => ("Diameter above", "⌀", Length),
            (Does::Curve(Curve { how: Bow::Spiral, .. }), "pitch") => ("Gap between turns", "", Length),
            (Does::Curve(_), "pitch") => ("One turn goes up", "", Length),
            (Does::Curve(_), "n") => ("Turns", "", Length),
            (Does::Curve(Curve { how: Bow::Through, .. }), "r") => ("Corners", "R", Length),
            (Does::Curve(Curve { how: Bow::Through, .. }), "x") => ("X", "", Length),
            (Does::Curve(Curve { how: Bow::Through, .. }), "y") => ("Y", "", Length),
            (Does::Curve(_), "z") => ("Z", "", Length),
            (Does::Hole(Hole { head: Head::Sunk, .. }), "d") => ("Bore", "⌀", Length),
            (_, "d") => ("Diameter", "⌀", Length),
            (Does::Solid(Solid { shape: Round3::Ring, .. }), "d2") => ("Thickness", "⌀", Length),
            (_, "d2") => ("Top diameter", "⌀", Length),
            (Does::Hole(Hole { head: Head::Cone, .. }), "seat") => ("Cone", "⌀", Length),
            (_, "seat") => ("Seat", "⌀", Length),
            (_, "deep") => ("Seat depth", "", Length),
            (Does::Simple(_), "r") => ("Corners", "R", Length),
            (Does::Round(Round { smooth: false, .. }), "r") => ("Radius", "R", Length),
            (_, "r") => ("Size", "", Length),
            (_, "r2") => ("Other side", "", Length),
            (_, "t") => ("Wall", "", Length),
            (_, "len") => ("Length", "", Length),
            (_, "pitch") => ("Pitch", "", Length),
            (Does::Pattern(_), "m") => ("Second count", "", Count),
            (_, "n") => ("Count", "", Count),
            (Does::Pattern(_), "gap2") => ("Second spacing", "", Length),
            (_, "gap") => ("Spacing", "", Length),
            (_, "circle") => ("Circle", "⌀", Length),
            (Does::Move(_), "x") => ("Along X", "", Length),
            (Does::Move(_), "y") => ("Along Y", "", Length),
            (Does::Move(_), "z") => ("Along Z", "", Length),
            (Does::Move(_), "scale") => ("Size in percent", "", Count),
            (Does::Letters(Letters { stand: Stand::Left, .. }), "x") => ("Left end, X", "", Length),
            (Does::Letters(Letters { stand: Stand::Right, .. }), "x") => ("Right end, X", "", Length),
            (_, "x") => ("Middle, X", "", Length),
            (_, "y") => ("Middle, Y", "", Length),
            (_, "z") => ("Middle, Z", "", Length),
            _ => ("Size", "", Length),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::Side;

    #[test]
    fn numbers_and_names_are_found() {
        let f = Face { step: 2, side: Side::End(0), copy: 0, near: [0.0; 3] };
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
        let f = Face { step: 2, side: Side::Wall(4), copy: 0, near: [1.0, 2.0, 3.0] };
        let e = Edge::new(f, Face { side: Side::End(0), ..f }, [0.5; 3]);
        let b = Body { step: 1, piece: 0 };
        let all = [
            Does::Extrude(Extrude { of: 1, shapes: vec![Region { lines: vec![3, 4], at: [1.0, 2.5] }], h: "thick".into(), to: To::Two(3.0.into()), result: Blend::Cut, ..Default::default() }),
            Does::Revolve(Revolve { of: 1, axis: Axis::Line((1, 7)), ..Default::default() }), Does::Sweep(Sweep { of: 1, along: 2, edges: vec![e], ..Default::default() }), Does::Sweep(Sweep { along: 2, wire: Some(3.0.into()), wall: Some(0.5.into()), put: true, ..Default::default() }),
            Does::Curve(Curve { on: On::Face(f), d2: Some(8.0.into()), left: true, counted: true, ..Default::default() }), Does::Curve(Curve { how: Bow::Spiral, flip: true, ..Default::default() }), Does::Curve(Curve { how: Bow::Through, stops: vec![Stop::default(), Stop { z: "h/2".into(), ..Default::default() }], straight: true, closed: true, ..Default::default() }), Does::Loft(Loft { through: vec![1, 2], ruled: true, result: Blend::New }),
            Does::Simple(Simple { on: On::Face(f), shape: Outline::Slot, to: To::Face(f), ..Default::default() }), Does::Solid(Solid { shape: Round3::Ring, ..Default::default() }),
            Does::Hole(Hole { circle: Some(Circle::default()), spots: vec![Spot::default()], ..Default::default() }), Does::Round(Round { at: vec![Pick::Edge(e), Pick::Face(f)], r: 2.0.into(), smooth: true }),
            Does::Chamfer(Chamfer { at: vec![Pick::Face(f)], other: Some(2.0.into()), ..Default::default() }), Does::Shell(Shell { open: vec![f], ..Default::default() }), Does::Draft(Draft { faces: vec![f], from: On::Face(f), ..Default::default() }),
            Does::Pattern(Pattern { what: vec![3], how: Array::Grid(Grid { a: Axis::Edge(e), ..Default::default() }), ..Default::default() }), Does::Mirror(Mirror { bodies: vec![b], about: On::Plane(3), ..Default::default() }),
            Does::Combine(Combine { to: vec![b], with: vec![b], result: Blend::Common, keep: true }), Does::Split(Split { bodies: vec![b], by: On::Front, one: true, flip: true }), Does::Move(Move { bodies: vec![b], copy: true, size: 150.0.into(), ..Default::default() }),
            Does::Letters(Letters { on: On::Face(f), words: "M6 \"left\"\n{thick} mm".into(), stand: Stand::Right, stroke: Stroke::Bold, result: Blend::Join, ..Default::default() }),
            Does::Project(Project { of: 1, onto: vec![f], how: Print::Out, flip: true, ..Default::default() }), Does::Project(Project { of: 1, ..Default::default() }),
            Does::Plane(Plane { from: On::Face(f), about: Axis::Face(f), ..Default::default() }), Does::File(File { name: "a.step".into(), data: Arc::new("ISO-10303-21;\nDATA;\n".into()) }), Does::Case(crate::case::tests::case()), Does::Circuit(crate::circuit::tests::circuit()),
            Does::Norm(Norm { on: On::Face(f), of: "ball".into(), size: "608".into(), len: "reach".into(), flip: true, real: true, open: true, ..Norm::default() }), Does::Norm(Norm::default()),
        ];
        for d in all {
            let s = Step { id: 9, name: "A \"name\"".into(), off: true, note: "x".into(), does: d };
            let mut t = String::new();
            s.save().write(&mut t);
            assert_eq!(Step::load(&Node::read(&t).unwrap()[0].1).unwrap(), s, "{t}");
            for (k, _) in s.numbers() { assert!(!s.about(k).0.is_empty()); }
            assert!(!s.usual_name().is_empty() && !s.icon().is_empty());
        }
    }
}
