//! The sketch itself: its points, the things drawn with them, and the constraints that hold them.

use ecad_say::{Said, say, word};
use crate::beside::Beside;
use crate::curve::{Curve, Recipe};
use crate::geom::Free;
use crate::words::{Refusal, say};
use kern_math::Point2;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

/// A point of a sketch. Its number never changes, also when other points are no longer in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointId(pub(crate) u32);

/// A thing that is drawn, or one of the two axes. Numbers are never used twice in a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub(crate) u32);

/// A constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConId(pub(crate) u32);

impl PointId {
    /// The middle of the sketch. It is always there and never moves.
    pub const ORIGIN: Self = Self(0);
    /// Its place in the list of all points.
    pub fn index(self) -> usize { self.0 as usize }
}

impl EntityId {
    /// The X axis, wherever a constraint takes a line.
    pub const X: Self = Self(u32::MAX - 1);
    /// The Y axis.
    pub const Y: Self = Self(u32::MAX);

    /// The axis with this name, or `None` for something drawn.
    pub fn axis(self) -> Option<Axis> {
        match self { Self::X => Some(Axis::X), Self::Y => Some(Axis::Y), _ => None }
    }
}

macro_rules! id {
    ($T:ident, $letter:literal) => {
        impl $T {
            pub const fn new(number: u32) -> Self { Self(number) }
            pub const fn number(self) -> u32 { self.0 }
        }
        /// The same short form as in the text of a sketch.
        impl FromStr for $T {
            type Err = ();
            fn from_str(s: &str) -> Result<Self, ()> {
                let digits = s.strip_prefix($letter).ok_or(())?;
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return Err(()); }
                digits.parse().map(Self).map_err(|_| ())
            }
        }
    };
}
id!(PointId, 'p');
id!(ConId, 'k');

impl EntityId {
    pub const fn new(number: u32) -> Self { Self(number) }
    pub const fn number(self) -> u32 { self.0 }
}
/// `X`, `Y`, or the letter e and a number.
impl FromStr for EntityId {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "X" => Ok(Self::X),
            "Y" => Ok(Self::Y),
            _ => {
                let digits = s.strip_prefix('e').ok_or(())?;
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return Err(()); }
                digits.parse().map(Self).ok().filter(|e| e.axis().is_none()).ok_or(())
            }
        }
    }
}
impl fmt::Display for PointId { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "p{}", self.0) } }
impl fmt::Display for ConId { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "k{}", self.0) } }
impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.axis() { Some(Axis::X) => f.write_str("X"), Some(Axis::Y) => f.write_str("Y"), None => write!(f, "e{}", self.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis { X, Y }

/// What a drawn thing is. Its points are shared with whatever else uses them.
#[derive(Clone, Debug, PartialEq)]
pub enum Entity {
    Line { a: PointId, b: PointId },
    Circle { c: PointId, r: f64 },
    /// Runs counter-clockwise from `a` to `b`. With `a` = `b` it goes all the way round.
    Arc { c: PointId, a: PointId, b: PointId },
    /// `a` and `b` are where its half axes end, square to each other. With `ends` it is only the part that runs counter-clockwise from the
    /// first to the second.
    Ellipse { c: PointId, a: PointId, b: PointId, ends: Option<[PointId; 2]> },
    /// A free curve through points or pulled by them, also a conic.
    Spline(Arc<Spline>),
    /// All places at some distance from an ellipse or a spline.
    Beside(Arc<Beside>),
    /// A single point that was drawn on purpose.
    Dot { p: PointId },
    /// One of the two axes: a line without ends.
    Axis(Axis),
}

/// A free curve: its points, and how they make it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    /// Those it runs through or that pull it, in this order. After them the ends of its handles.
    pub pts: Vec<PointId>,
    pub recipe: Recipe,
}

impl Spline {
    /// How many of the points it runs through, or is pulled by.
    pub fn count(&self) -> usize { if let Recipe::Through { n, .. } = self.recipe { n } else { self.pts.len() } }
    pub fn is_closed(&self) -> bool { matches!(self.recipe, Recipe::Through { closed: true, .. } | Recipe::Pulled { closed: true, .. }) }
    /// Puts what says how it runs in the order of its points, as it is written.
    pub(crate) fn in_order(&mut self) {
        let Recipe::Through { n, handle, bend, .. } = &mut self.recipe else { return };
        let mut pts = self.pts[..*n].to_vec();
        for i in 0..*n {
            let ends = [(0, 0), (1, *n - 1)].into_iter().filter(|e| e.1 == i).map(|e| e.0);
            let mut put = |k: &mut Option<usize>| if let Some(k) = k { pts.push(self.pts[*k]); *k = pts.len() - 1; };
            put(&mut handle[i]);
            for e in ends { put(&mut bend[e]); }
        }
        self.pts = pts;
    }
    /// Whether it runs through its points.
    pub fn is_through(&self) -> bool { matches!(self.recipe, Recipe::Through { .. }) }
    /// Three points and a weight: a part of an ellipse, a parabola or a hyperbola.
    pub fn is_conic(&self) -> bool { matches!(&self.recipe, Recipe::Pulled { degree: 2, weights, closed: false, .. } if weights.len() == 3) }
    /// The end of the handle at this point, if there is one.
    pub fn handle(&self, p: PointId) -> Option<PointId> {
        let Recipe::Through { n, handle, .. } = &self.recipe else { return None };
        let i = self.pts[..*n].iter().position(|&q| q == p)?;
        handle[i].map(|k| self.pts[k])
    }
    /// Each handle: the point it belongs to and where it ends.
    pub fn handles(&self) -> impl Iterator<Item = [PointId; 2]> + '_ {
        let l: &[Option<usize>] = if let Recipe::Through { handle, .. } = &self.recipe { handle } else { &[] };
        l.iter().enumerate().filter_map(|(i, k)| k.map(|k| [self.pts[i], self.pts[k]]))
    }
    /// The point that says how much it bends at this end, if there is one.
    pub fn bend(&self, p: PointId) -> Option<PointId> { self.bends().find(|b| b[0] == p).map(|b| b[2]) }
    /// At each end where the bend is set: the point there, the end of its handle, and the point for the bend.
    pub fn bends(&self) -> impl Iterator<Item = [PointId; 3]> + '_ {
        let (n, bend) = if let Recipe::Through { n, bend, .. } = &self.recipe { (*n, *bend) } else { (0, [None; 2]) };
        [(0, bend[0]), (n.max(1) - 1, bend[1])].into_iter().filter_map(move |(i, b)| Some([self.pts[i], self.handle(self.pts[i])?, self.pts[b?]]))
    }
    /// What its helper lines join: each point and the end of its handle, and that and the point for the bend.
    pub(crate) fn stems(&self) -> Vec<[PointId; 2]> { self.handles().chain(self.bends().map(|[_, t, b]| [t, b])).collect() }
    /// The same with other points.
    pub fn map(&self, f: impl FnMut(PointId) -> PointId) -> Self { Self { pts: self.pts.iter().copied().map(f).collect(), recipe: self.recipe.clone() } }
}

impl Entity {
    /// Takes the handle between these two points off a spline, and with it what sets the bend there, or only that. Tells whether there was one.
    pub(crate) fn let_go(&mut self, ends: [PointId; 2]) -> bool {
        let Self::Spline(s) = self else { return false };
        if !s.stems().contains(&ends) { return false; }
        let all: Vec<[PointId; 3]> = s.bends().collect();
        let s = Arc::make_mut(s);
        let Recipe::Through { n, handle, bend, .. } = &mut s.recipe else { return false };
        let mut gone = vec![];
        for (k, i) in [(0, 0), (1, *n - 1)] { if let Some(q) = bend[k] && all.iter().any(|b| b[2] == s.pts[q] && b[0] == s.pts[i] && ([b[0], b[1]] == ends || [b[1], b[2]] == ends)) { bend[k] = None; gone.push(q); } }
        for i in 0..*n { if let Some(k) = handle[i].filter(|&k| s.pts[i] == ends[0] && s.pts[k] == ends[1]) { handle[i] = None; gone.push(k); } }
        gone.sort_unstable();
        for k in gone.into_iter().rev() {
            s.pts.remove(k);
            for h in handle.iter_mut().chain(bend.iter_mut()).flatten() { if *h > k { *h -= 1; } }
        }
        true
    }

    /// A line, or an axis.
    pub fn is_line(&self) -> bool { matches!(self, Self::Line { .. } | Self::Axis(_)) }
    /// A circle or an arc.
    pub fn is_round(&self) -> bool { matches!(self, Self::Circle { .. } | Self::Arc { .. }) }
    /// An ellipse, a part of one, a spline, or a copy of these at a distance.
    pub fn is_curve(&self) -> bool { matches!(self, Self::Ellipse { .. } | Self::Spline(_) | Self::Beside(_)) }
    pub fn beside(&self) -> Option<&Beside> { if let Self::Beside(b) = self { Some(b) } else { None } }

    /// The points it is drawn with, the centre first.
    pub fn points(&self) -> impl Iterator<Item = PointId> + Clone + use<> {
        let l = match *self {
            Self::Line { a, b } => [Some(a), Some(b), None, None, None],
            Self::Circle { c, .. } => [Some(c), None, None, None, None],
            Self::Arc { c, a, b } => [Some(c), Some(a), Some(b), None, None],
            Self::Ellipse { c, a, b, ends } => [Some(c), Some(a), Some(b), ends.map(|l| l[0]), ends.map(|l| l[1])],
            Self::Dot { p } => [Some(p), None, None, None, None],
            Self::Axis(_) | Self::Spline(_) | Self::Beside(_) => [None; 5],
        };
        let far = if let Self::Beside(b) = self { b.points() } else { vec![] };
        let free = if let Self::Spline(s) = self { Some(s.clone()) } else { None };
        l.into_iter().flatten().chain((0..free.as_ref().map_or(0, |s| s.pts.len())).filter_map(move |i| free.as_ref().map(|s| s.pts[i]))).chain(far)
    }

    /// Both ends of a line, an arc or an open curve.
    pub fn ends(&self) -> Option<[PointId; 2]> {
        match *self {
            Self::Line { a, b } | Self::Arc { a, b, .. } => Some([a, b]),
            Self::Ellipse { ends, .. } => ends,
            Self::Beside(ref b) => b.ends,
            Self::Spline(ref s) if !s.is_closed() => Some([s.pts[0], s.pts[s.count() - 1]]),
            _ => None,
        }
    }
    /// Lets one of its ends be another point: the first one with `begins`.
    pub(crate) fn set_end(&mut self, begins: bool, p: PointId) {
        match self {
            Self::Line { a, b } | Self::Arc { a, b, .. } | Self::Ellipse { ends: Some([a, b]), .. } => *if begins { a } else { b } = p,
            Self::Beside(b) => { let b = Arc::make_mut(b); let k = usize::from(!begins); if let Some(l) = &mut b.ends { l[k] = p; b.level[k] = None; } }
            Self::Spline(s) if !s.is_closed() => { let i = if begins { 0 } else { s.count() - 1 }; Arc::make_mut(s).pts[i] = p; }
            _ => {}
        }
    }

    /// The centre of a circle, an arc or an ellipse.
    pub fn centre(&self) -> Option<PointId> {
        match *self { Self::Circle { c, .. } | Self::Arc { c, .. } | Self::Ellipse { c, .. } => Some(c), _ => None }
    }
    /// The same with other points in the place of its own.
    pub fn map(&self, mut f: impl FnMut(PointId) -> PointId) -> Self {
        match *self {
            Self::Line { a, b } => Self::Line { a: f(a), b: f(b) },
            Self::Circle { c, r } => Self::Circle { c: f(c), r },
            Self::Arc { c, a, b } => Self::Arc { c: f(c), a: f(a), b: f(b) },
            Self::Ellipse { c, a, b, ends } => Self::Ellipse { c: f(c), a: f(a), b: f(b), ends: ends.map(|l| l.map(f)) },
            Self::Spline(ref s) => Self::Spline(Arc::new(s.map(f))),
            Self::Beside(ref b) => Self::Beside(Arc::new(b.map(f))),
            Self::Dot { p } => Self::Dot { p: f(p) },
            Self::Axis(a) => Self::Axis(a),
        }
    }

    /// What it is in one word.
    pub(crate) fn word(&self) -> &'static str { match self { Self::Line { .. } | Self::Axis(_) => word!("line"), Self::Circle { .. } => word!("circle"), Self::Arc { .. } => word!("arc"), Self::Ellipse { .. } => word!("ellipse"), Self::Spline(s) => if s.is_conic() { word!("conic") } else { word!("spline") }, Self::Beside(_) => word!("offset curve"), Self::Dot { .. } => word!("point") } }

    /// The ends of a line, an arc or a curve, or the place of a dot.
    pub(crate) fn tips(&self) -> impl Iterator<Item = PointId> + Clone + use<> {
        let l = match *self { Self::Dot { p } => [Some(p), None], _ => self.ends().map_or([None; 2], |[a, b]| [Some(a), Some(b)]) };
        l.into_iter().flatten()
    }
}

/// A drawn thing with its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub id: EntityId,
    pub what: Entity,
    /// A helper line: it guides others and never becomes part of a shape.
    pub help: bool,
}

/// What a level or an upright speaks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Span<P = PointId, E = EntityId> {
    Line(E),
    /// Two points, as if a line ran between them.
    Points(P, P),
}

/// What a constraint asks for. The first thirteen are rules, the others are sizes and carry a number.
///
/// The two parameters are only something else than ids in a [`Snap`](crate::Snap), where one of the things may not be there yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConKind<P = PointId, E = EntityId> {
    Level(Span<P, E>),
    Upright(Span<P, E>),
    /// Two points are at the same place.
    Together(P, P),
    /// A point stays where it is.
    Fix(P),
    /// A point lies on a line, a circle, an arc or a curve, or anywhere on how these go on.
    On(P, E),
    /// A point is in the middle of a line or an arc, or in the centre of a circle.
    Middle(P, E),
    Parallel(E, E),
    Square(E, E),
    /// Two lines run in one line.
    Inline(E, E),
    /// Two round things or curves touch, or a line and one of them.
    Tangent(E, E),
    /// Two curves that meet at an end run on smoothly there and bend equally. One of them is a free curve.
    Curvature(E, E),
    /// Two lines are equally long, or two round things equally big.
    Equal(E, E),
    Concentric(E, E),
    /// Two points are mirror images of each other about a line.
    Alike(P, P, E),
    /// The length of a line.
    Len(E),
    /// How far two points are apart, straight or only along one axis.
    Dist { p: P, q: P, along: Option<Axis> },
    /// How far a point is from a line or a curve.
    Gap(P, E),
    /// How far two lines are apart, which makes them parallel, or the wall between two round things.
    Apart(E, E),
    Dia(E),
    Rad(E),
    /// In degrees, from the first line to the second.
    Angle(E, E),
}

impl<P: Copy, E: Copy> ConKind<P, E> {
    /// A size carries a number, a rule does not.
    pub fn is_size(&self) -> bool {
        matches!(self, Self::Len(_) | Self::Dist { .. } | Self::Gap(..) | Self::Apart(..) | Self::Dia(_) | Self::Rad(_) | Self::Angle(..))
    }

    /// The points it names itself. Those of the things it names are not among them.
    pub fn points(&self) -> impl Iterator<Item = P> + Clone + use<P, E> {
        let l = match *self {
            Self::Level(Span::Points(p, q)) | Self::Upright(Span::Points(p, q)) | Self::Together(p, q) | Self::Alike(p, q, _) | Self::Dist { p, q, .. } => {
                [Some(p), Some(q)]
            }
            Self::Fix(p) | Self::On(p, _) | Self::Middle(p, _) | Self::Gap(p, _) => [Some(p), None],
            _ => [None, None],
        };
        l.into_iter().flatten()
    }

    /// The things it names, in the order they were picked.
    pub fn entities(&self) -> impl Iterator<Item = E> + Clone + use<P, E> {
        let l = match *self {
            Self::Level(Span::Line(e)) | Self::Upright(Span::Line(e)) | Self::On(_, e) | Self::Middle(_, e) | Self::Alike(_, _, e) => [Some(e), None],
            Self::Len(e) | Self::Gap(_, e) | Self::Dia(e) | Self::Rad(e) => [Some(e), None],
            Self::Parallel(a, b) | Self::Square(a, b) | Self::Inline(a, b) | Self::Tangent(a, b) | Self::Curvature(a, b) | Self::Equal(a, b) => [Some(a), Some(b)],
            Self::Concentric(a, b) | Self::Apart(a, b) | Self::Angle(a, b) => [Some(a), Some(b)],
            _ => [None, None],
        };
        l.into_iter().flatten()
    }

    /// Whether this can be the side of it, see [`Constraint::side`].
    pub(crate) fn has_side(&self, s: i8) -> bool { if matches!(self, Self::Angle(..)) { matches!(s, 1 | 2 | -1 | -2) } else { matches!(s, -1..=1) } }

    /// The same about other points and things. `None` as soon as one of them has no counterpart.
    pub fn map<Q, F>(self, mut p: impl FnMut(P) -> Option<Q>, mut e: impl FnMut(E) -> Option<F>) -> Option<ConKind<Q, F>> {
        use ConKind as K;
        let mut span = |s| Some(match s { Span::Line(l) => Span::Line(e(l)?), Span::Points(a, b) => Span::Points(p(a)?, p(b)?) });
        Some(match self {
            Self::Level(s) => K::Level(span(s)?),
            Self::Upright(s) => K::Upright(span(s)?),
            Self::Together(a, b) => K::Together(p(a)?, p(b)?),
            Self::Fix(a) => K::Fix(p(a)?),
            Self::On(a, l) => K::On(p(a)?, e(l)?),
            Self::Middle(a, l) => K::Middle(p(a)?, e(l)?),
            Self::Parallel(a, b) => K::Parallel(e(a)?, e(b)?),
            Self::Square(a, b) => K::Square(e(a)?, e(b)?),
            Self::Inline(a, b) => K::Inline(e(a)?, e(b)?),
            Self::Tangent(a, b) => K::Tangent(e(a)?, e(b)?),
            Self::Curvature(a, b) => K::Curvature(e(a)?, e(b)?),
            Self::Equal(a, b) => K::Equal(e(a)?, e(b)?),
            Self::Concentric(a, b) => K::Concentric(e(a)?, e(b)?),
            Self::Alike(a, b, l) => K::Alike(p(a)?, p(b)?, e(l)?),
            Self::Len(l) => K::Len(e(l)?),
            Self::Dist { p: a, q: b, along } => K::Dist { p: p(a)?, q: p(b)?, along },
            Self::Gap(a, l) => K::Gap(p(a)?, e(l)?),
            Self::Apart(a, b) => K::Apart(e(a)?, e(b)?),
            Self::Dia(l) => K::Dia(e(l)?),
            Self::Rad(l) => K::Rad(e(l)?),
            Self::Angle(a, b) => K::Angle(e(a)?, e(b)?),
        })
    }
}

/// A constraint as it stands in a sketch.
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub id: ConId,
    pub kind: ConKind,
    /// The number of a size in mm, or in degrees for an angle; never below zero. 0 for a rule.
    pub value: f64,
    /// What was typed for the number if it was a sum, like `reach/2 + 3`. Only kept: working it out is up to the caller.
    pub text: Option<String>,
    /// What the user calls this size.
    pub name: Option<String>,
    /// Which of two answers is meant, so that a shape never turns into its mirror image. Written by the solver.
    ///
    /// 1 or -1 is one side or the other. For an angle -1 means clockwise, and 2 or -2 that the first line is read backwards.
    /// For two round things that touch, 0 is from outside, 1 the second one in the first, -1 the first one in the second.
    pub side: Option<i8>,
    /// A size that follows from the others. It holds nothing and only shows what it measures.
    pub driven: bool,
    /// Made by a tool: it may repeat others without anyone hearing of it.
    pub quiet: bool,
    /// The size whose number this one takes. That one always has a number of its own, and both hold or both follow.
    pub leader: Option<ConId>,
    /// The side was turned round by a minus just now. Never set in a sketch at rest.
    pub(crate) flip: bool,
}

/// A constraint that is asked for: what it is, and what else is known about it.
///
/// A size without a number takes what it measures now.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub kind: ConKind,
    pub value: Option<f64>,
    pub text: Option<String>,
    pub name: Option<String>,
    /// See [`Constraint::side`]. Without it the side is meant on which things are.
    pub side: Option<i8>,
    /// For an angle: a place in the corner that is meant, for example where the number stands.
    pub at: Option<Point2>,
    pub quiet: bool,
    pub leader: Option<ConId>,
}

impl Ask {
    /// The number, in mm or degrees. A minus means the other side.
    pub fn value(mut self, v: f64) -> Self { self.value = Some(v); self.text = None; self }
    /// The number together with the sum that was typed for it.
    pub fn sum(mut self, v: f64, text: impl Into<String>) -> Self { self.value = Some(v); self.text = Some(text.into()); self }
    pub fn name(mut self, name: impl Into<String>) -> Self { self.name = Some(name.into()); self }
    pub fn side(mut self, side: i8) -> Self { self.side = Some(side); self }
    pub fn at(mut self, at: Point2) -> Self { self.at = Some(at); self }
    pub fn quiet(mut self) -> Self { self.quiet = true; self }
    pub fn leader(mut self, size: ConId) -> Self { self.leader = Some(size); self }
}
impl From<ConKind> for Ask {
    fn from(kind: ConKind) -> Self { Self { kind, value: None, text: None, name: None, side: None, at: None, quiet: false, leader: None } }
}
impl ConKind {
    /// Asks for this size with a number.
    pub fn value(self, v: f64) -> Ask { Ask::from(self).value(v) }
    /// Asks for this size with a number and the sum that was typed for it.
    pub fn sum(self, v: f64, text: impl Into<String>) -> Ask { Ask::from(self).sum(v, text) }
}

/// Where something new begins or ends: at a point that is there, which is then shared, or at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place { Point(PointId), At(Point2) }
impl From<PointId> for Place { fn from(p: PointId) -> Self { Self::Point(p) } }
impl From<Point2> for Place { fn from(p: Point2) -> Self { Self::At(p) } }
impl From<[f64; 2]> for Place { fn from([x, y]: [f64; 2]) -> Self { Self::At(Point2::new(x, y)) } }
impl From<(f64, f64)> for Place { fn from((x, y): (f64, f64)) -> Self { Self::At(Point2::new(x, y)) } }

/// Places further out than this are refused, so that nothing overflows on the way.
pub const FAR: f64 = 1e6;

/// A drawing held together by constraints.
///
/// It is plain data: a copy is all an undo needs, and [`Sketch::to_text`] writes it down. Whatever is refused leaves it as it was.
/// The origin and both axes are always there. Points of things that were removed stay in the list, so a [`PointId`] is good for ever;
/// [`Sketch::used`] tells which ones still matter.
#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    pub(crate) pts: Vec<Point2>,
    /// Points that never move, by number: the origin comes first.
    pub(crate) fixed: Vec<PointId>,
    /// By number, smallest first. The same goes for the constraints.
    pub(crate) ents: Vec<Drawn>,
    pub(crate) cons: Vec<Constraint>,
    /// The last number that was given to a thing or a constraint.
    pub(crate) n: u32,
}

impl Default for Sketch { fn default() -> Self { Self::new() } }

impl Sketch {
    pub fn new() -> Self { Self { pts: vec![Point2::ZERO], fixed: vec![PointId::ORIGIN], ents: vec![], cons: vec![], n: 0 } }

    // ---- looking things up ----

    /// All points, also those nothing uses any more. A [`PointId`] is an index into this.
    pub fn points(&self) -> &[Point2] { &self.pts }
    pub fn point(&self, p: PointId) -> Option<Point2> { self.pts.get(p.0 as usize).copied() }
    /// Everything that is drawn, the oldest first.
    pub fn entities(&self) -> &[Drawn] { &self.ents }
    /// What this thing is, also for the axes.
    pub fn entity(&self, id: EntityId) -> Option<Entity> {
        match id.axis() { Some(a) => Some(Entity::Axis(a)), None => self.drawn(id).map(|e| e.what.clone()) }
    }
    pub fn drawn(&self, id: EntityId) -> Option<&Drawn> { self.index(id).map(|i| &self.ents[i]) }
    pub fn constraints(&self) -> &[Constraint] { &self.cons }
    pub fn constraint(&self, id: ConId) -> Option<&Constraint> { self.con_index(id).map(|i| &self.cons[i]) }
    /// Points that never move. The origin is always one of them.
    pub fn fixed(&self) -> &[PointId] { &self.fixed }

    /// The points something is drawn with, and the origin.
    pub fn used(&self) -> Vec<PointId> {
        let mut seen = vec![false; self.pts.len()];
        let mut out = vec![];
        for p in std::iter::once(PointId::ORIGIN).chain(self.ents.iter().flat_map(|e| e.what.points())) {
            if !std::mem::replace(&mut seen[p.0 as usize], true) { out.push(p); }
        }
        out
    }

    /// The radius of a circle or an arc.
    pub fn radius(&self, id: EntityId) -> Option<f64> { self.entity(id).filter(Entity::is_round).map(|e| self.radius_of(&e)) }

    pub(crate) fn index(&self, id: EntityId) -> Option<usize> { self.ents.binary_search_by_key(&id, |e| e.id).ok() }
    pub(crate) fn con_index(&self, id: ConId) -> Option<usize> { self.cons.binary_search_by_key(&id, |c| c.id).ok() }
    /// The place of a point that is known to be there.
    #[inline]
    pub(crate) fn pt(&self, p: PointId) -> Point2 { self.pts[p.0 as usize] }
    pub(crate) fn is_fixed(&self, p: PointId) -> bool { self.fixed.binary_search(&p).is_ok() }
    pub(crate) fn radius_of(&self, e: &Entity) -> f64 {
        match *e {
            Entity::Circle { r, .. } => r,
            Entity::Beside(ref b) => b.r,
            Entity::Arc { c, a, b } => (self.pt(a).dist(self.pt(c)) + self.pt(b).dist(self.pt(c))) / 2.0,
            _ => 0.0,
        }
    }
    /// An ellipse or a spline as it lies there.
    pub(crate) fn curve_of(&self, e: &Entity) -> Option<Curve> {
        Some(match e {
            Entity::Ellipse { c, a, b, .. } => Recipe::Ellipse.curve(&[self.pt(*c), self.pt(*a), self.pt(*b)]),
            Entity::Spline(s) => s.recipe.curve(&s.pts.iter().map(|&p| self.pt(p)).collect::<Vec<_>>()),
            Entity::Beside(b) => self.beside_of(b).curve.as_ref().clone(),
            _ => return None,
        })
    }
    pub(crate) fn free_of(&self, e: &Entity) -> Option<Free> {
        if let Entity::Beside(b) = e { return Some(self.beside_of(b)); }
        let mut f = Free::whole(self.curve_of(e)?);
        if let Entity::Ellipse { ends: Some([p, q]), .. } = *e { f.cut_round(self.pt(p), self.pt(q), p == q); }
        Some(f)
    }
    /// Two places on a line or an axis, in the direction it runs.
    pub(crate) fn line_of(&self, e: &Entity) -> Option<[Point2; 2]> {
        match *e {
            Entity::Line { a, b } => Some([self.pt(a), self.pt(b)]),
            Entity::Axis(Axis::X) => Some([Point2::ZERO, Point2::new(1.0, 0.0)]),
            Entity::Axis(Axis::Y) => Some([Point2::ZERO, Point2::new(0.0, 1.0)]),
            _ => None,
        }
    }

    // ---- drawing ----

    /// A point that nothing is drawn with yet.
    pub fn add_point(&mut self, at: Point2) -> Result<PointId, Refusal> {
        self.check(at)?;
        Ok(self.push(at))
    }
    pub fn line(&mut self, a: impl Into<Place>, b: impl Into<Place>) -> Result<EntityId, Refusal> {
        let (a, b) = (a.into(), b.into());
        self.see(a)?;
        self.see(b)?;
        if let (Place::Point(a), Place::Point(b)) = (a, b) && a == b { return Err(say(TWO_ENDS)); }
        let (a, b) = (self.take(a), self.take(b));
        Ok(self.put(Entity::Line { a, b }, false))
    }
    pub fn circle(&mut self, c: impl Into<Place>, r: f64) -> Result<EntityId, Refusal> {
        let c = c.into();
        self.see(c)?;
        check_size(r)?;
        let c = self.take(c);
        Ok(self.put(Entity::Circle { c, r }, false))
    }
    /// An arc about `c`, counter-clockwise from `a` to `b`. Both ends should be equally far from the centre; the solver sees to it.
    pub fn arc(&mut self, c: impl Into<Place>, a: impl Into<Place>, b: impl Into<Place>) -> Result<EntityId, Refusal> {
        let (c, a, b) = (c.into(), a.into(), b.into());
        for p in [c, a, b] { self.see(p)?; }
        if let Place::Point(m) = c && (a == Place::Point(m) || b == Place::Point(m)) { return Err(say(CENTRE_ON_RIM)); }
        let (c, a, b) = (self.take(c), self.take(a), self.take(b));
        Ok(self.put(Entity::Arc { c, a, b }, false))
    }
    /// A single point that is drawn on purpose.
    pub fn dot(&mut self, p: impl Into<Place>) -> Result<EntityId, Refusal> {
        let p = p.into();
        self.see(p)?;
        let p = self.take(p);
        Ok(self.put(Entity::Dot { p }, false))
    }

    /// Makes something a helper line or a real one again. `false` if it is not there.
    pub fn set_help(&mut self, id: EntityId, help: bool) -> bool {
        self.index(id).map(|i| self.ents[i].help = help).is_some()
    }
    /// Lets a point never move, like a corner taken over from a part, or sets it free again. The origin always stays.
    pub fn set_fixed(&mut self, p: PointId, fixed: bool) -> bool {
        if p.0 as usize >= self.pts.len() { return false; }
        match self.fixed.binary_search(&p) {
            Err(i) if fixed => self.fixed.insert(i, p),
            Ok(i) if !fixed && p != PointId::ORIGIN => { self.fixed.remove(i); }
            _ => {}
        }
        true
    }
    /// Puts a point somewhere else without asking the constraints: call [`Sketch::solve`] after it. The origin stays.
    pub fn move_point(&mut self, p: PointId, to: Point2) -> Result<(), Refusal> {
        self.check(to)?;
        if p == PointId::ORIGIN || p.0 as usize >= self.pts.len() { return Err(say(GONE)); }
        self.pts[p.0 as usize] = to;
        Ok(())
    }
    /// Gives a circle another radius without asking the constraints.
    pub fn set_radius(&mut self, id: EntityId, r: f64) -> Result<(), Refusal> {
        check_size(r)?;
        match self.index(id).map(|i| &mut self.ents[i].what) { Some(Entity::Circle { r: old, .. }) => { *old = r; Ok(()) } _ => Err(say(say!("Pick a circle or an arc."))) }
    }
    /// Gives a size another number without solving: call [`Sketch::solve`] after it. One that takes its number from another changes
    /// that one. [`Sketch::set_all`] does both for several at once.
    pub fn set_value(&mut self, id: ConId, v: f64) -> Result<(), Refusal> {
        let id = self.constraint(id).and_then(|c| c.leader).unwrap_or(id);
        let c = self.constraint(id).filter(|c| c.kind.is_size()).ok_or_else(|| say(SIZE_GONE))?;
        if let Some(why) = self.refuse(&c.kind, Some(v)).or((v < 0.0).then_some(say!("A size has to be more than zero."))) { return Err(say(why)); }
        if let Some(i) = self.con_index(id) { self.cons[i].value = v; }
        Ok(())
    }
    /// The sum behind a number, or none. `false` if there is no such size.
    pub fn set_text(&mut self, id: ConId, text: Option<String>) -> bool { self.size_mut(id).map(|c| c.text = text).is_some() }
    pub fn set_name(&mut self, id: ConId, name: Option<String>) -> bool { self.size_mut(id).map(|c| c.name = name).is_some() }
    /// Lets a size only measure, together with all that share its number. To let them hold again, [`Sketch::set`] it.
    pub fn let_follow(&mut self, id: ConId) -> bool {
        let id = self.constraint(id).and_then(|c| c.leader).unwrap_or(id);
        let Some(c) = self.size_mut(id) else { return false };
        c.driven = true;
        for c in self.cons.iter_mut().filter(|c| c.leader == Some(id)) { c.driven = true; }
        true
    }

    /// Takes away things and constraints, and every constraint that needs them. Gives the constraints that went.
    ///
    /// The helper lines that show the axes of an ellipse or the handles of a spline go with it. Without such a line a handle lets go: the curve
    /// changes, and the sketch is solved again.
    pub fn remove(&mut self, ents: &[EntityId], cons: &[ConId]) -> Vec<ConId> {
        let (mut ents, mut bent) = (ents.to_vec(), false);
        let mut i = 0;
        while let Some(&id) = ents.get(i) {
            i += 1;
            let Some(e) = self.entity(id) else { continue };
            for id in self.help_of(&e) { if !ents.contains(&id) { ents.push(id); } }
            if let Entity::Line { a, b } = e {
                let to = [a, b];
                // without a direction no bend can be set
                let l: Vec<[PointId; 2]> = self.ents.iter().filter_map(|e| if let Entity::Spline(s) = &e.what { Some(s) } else { None }).flat_map(|s| s.bends()).filter(|b| [b[0], b[1]] == to).map(|b| [b[1], b[2]]).collect();
                for o in &self.ents { if o.help && matches!(o.what, Entity::Line { a, b } if l.contains(&[a, b])) && !ents.contains(&o.id) { ents.push(o.id); } }
                for e in self.ents.iter_mut().filter(|e| !ents.contains(&e.id)) { bent |= e.what.let_go(to); }
            }
        }
        self.ents.retain(|e| !ents.contains(&e.id));
        let mut left = vec![false; self.pts.len()];
        for p in self.used().into_iter().chain(self.fixed.iter().copied()) { left[p.0 as usize] = true; }
        let (mut gone, mut out) = (cons.to_vec(), vec![]);
        loop {
            let (mut more, mut kept) = (false, Vec::with_capacity(self.cons.len()));
            for c in std::mem::take(&mut self.cons) {
                let asked = gone.contains(&c.id);
                if !asked && c.kind.entities().all(|e| self.entity(e).is_some()) && !c.leader.is_some_and(|l| gone.contains(&l)) && c.kind.points().all(|p| left[p.0 as usize]) {
                    kept.push(c);
                    continue;
                }
                if !asked { gone.push(c.id); more = true; }
                out.push(c.id);
            }
            self.cons = kept;
            if !more { self.part_ways(); if bent && !self.cons.is_empty() { self.solve(); } else { self.follow_bases(); } return out; }
        }
    }

    // ---- inside ----

    /// Whether anything in it says how much a curve bends: equal curvature, or an end of a spline.
    pub fn bends(&self) -> bool {
        self.cons.iter().any(|c| matches!(c.kind, ConKind::Curvature(..))) || self.ents.iter().any(|e| match &e.what { Entity::Spline(s) => s.bends().next().is_some(), Entity::Beside(b) => b.base.bends().next().is_some(), _ => false })
    }
    /// The points where two things meet: ends of theirs, and points that are held on them.
    pub fn meeting(&self, a: EntityId, b: EntityId) -> Vec<PointId> {
        let of = |id: EntityId| -> Vec<PointId> {
            let l: Vec<PointId> = self.entity(id).into_iter().flat_map(|e| e.tips().collect::<Vec<_>>()).chain(self.cons.iter().filter_map(|c| match c.kind { ConKind::On(p, e) if e == id && !c.driven => Some(p), _ => None })).collect();
            l.into_iter().flat_map(|p| self.joined(p)).collect()
        };
        let other = of(b);
        let mut l = of(a);
        l.retain(|p| other.contains(p));
        l
    }
    /// Two curves that don't meet any more cannot bend equally there, nor can a spline whose end was let go: what is left is that they touch.
    pub(crate) fn part_ways(&mut self) {
        for i in 0..self.cons.len() {
            let ConKind::Curvature(a, b) = self.cons[i].kind else { continue };
            let l = self.meeting(a, b);
            let loose = |e: EntityId| matches!(self.entity(e), Some(Entity::Spline(s)) if s.is_through() && !s.is_closed() && [s.pts[0], s.pts[s.count() - 1]].iter().any(|&p| l.contains(&p) && s.bend(p).is_none()));
            if l.is_empty() || loose(a) || loose(b) { self.cons[i].kind = ConKind::Tangent(a, b); }
        }
    }

    /// The helper lines along the axes of an ellipse and the handles of a spline.
    pub(crate) fn help_of(&self, e: &Entity) -> Vec<EntityId> {
        let l: Vec<[PointId; 2]> = match e { Entity::Ellipse { c, a, b, .. } => vec![[*c, *a], [*c, *b]], Entity::Spline(s) => s.stems(), _ => return vec![] };
        self.ents.iter().filter(|o| o.help && matches!(o.what, Entity::Line { a, b } if l.contains(&[a, b]))).map(|o| o.id).collect()
    }

    fn size_mut(&mut self, id: ConId) -> Option<&mut Constraint> { self.con_index(id).map(|i| &mut self.cons[i]).filter(|c| c.kind.is_size()) }

    /// Whether a place can be used at all.
    pub(crate) fn check(&self, p: Point2) -> Result<(), Refusal> {
        if !p.is_finite() { Err(say(NO_NUMBER)) } else if p.x.abs() > FAR || p.y.abs() > FAR { Err(say(TOO_FAR)) } else { Ok(()) }
    }
    /// The coordinates of a place that something new may use.
    pub(crate) fn see(&self, p: Place) -> Result<Point2, Refusal> {
        match p { Place::Point(p) => self.point(p).ok_or_else(|| say(GONE)), Place::At(q) => self.check(q).map(|()| q) }
    }
    /// The point at a place that was looked at before; a new one if there is none.
    pub(crate) fn take(&mut self, p: Place) -> PointId { match p { Place::Point(p) => p, Place::At(q) => self.push(q) } }
    pub(crate) fn push(&mut self, p: Point2) -> PointId { self.pts.push(p); PointId(self.pts.len() as u32 - 1) }
    pub(crate) fn new_number(&mut self) -> u32 { self.n += 1; self.n }
    pub(crate) fn put(&mut self, what: Entity, help: bool) -> EntityId {
        let id = EntityId(self.new_number());
        self.ents.push(Drawn { id, what, help });
        id
    }
    /// Adds a constraint that is known to make sense.
    pub(crate) fn bind(&mut self, ask: impl Into<Ask>) -> ConId {
        let mut a: Ask = ask.into();
        a.side = a.side.filter(|&s| a.kind.has_side(s));
        let id = ConId(self.new_number());
        let mut c = Constraint { id, kind: a.kind, value: 0.0, text: a.text, name: a.name, side: a.side, driven: false, quiet: a.quiet, leader: a.leader, flip: false };
        if c.kind.is_size() {
            if a.at.is_some() && c.side.is_none() { c.side = self.corner_of(&c.kind, a.at, a.value); }
            c.value = a.value.unwrap_or_else(|| self.measure_with(&c.kind, c.side).unwrap_or(0.0));
        }
        self.cons.push(c);
        id
    }
}

pub(crate) const TWO_ENDS: Said = say!("A line needs two different ends.");
pub(crate) const CENTRE_ON_RIM: Said = say!("The centre of a circle cannot lie on the circle.");
pub(crate) const GONE: Said = say!("One of the things picked is not there any more.");
pub(crate) const SIZE_GONE: Said = say!("That size is not there any more.");
pub(crate) const NO_NUMBER: Said = say!("That is not a number.");
pub(crate) const TOO_FAR: Said = say!("That is too far.");
pub(crate) const TOO_SMALL: Said = say!("A size has to be more than zero.");

/// What is less than this is no size, in mm or degrees. Nobody could see it, and the direction of a line that short is only rounding.
pub(crate) const LEAST: f64 = 1e-6;

/// Whether a radius or another length can be used at all.
pub(crate) fn check_size(r: f64) -> Result<(), Refusal> {
    if !r.is_finite() { Err(say(NO_NUMBER)) } else if r > FAR { Err(say(TOO_FAR)) } else if r < LEAST { Err(say(TOO_SMALL)) } else { Ok(()) }
}
