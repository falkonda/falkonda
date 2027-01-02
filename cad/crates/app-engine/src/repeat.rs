//! Patterns in a sketch: things repeated in rows or in a ring. The copies become lines of the drawing that is worked out, with numbers that
//! say what they are a copy of. The drawing in the document does not hold them.
use ecad_say::{Said, say};
use app_doc::Values;
use app_doc::steps::{Num, Repeat};
use app_sketch::{Entity, EntityId, Piece, Point2, Shift, Sketch};
use kern_math::Vec2;

/// Lines of copies have numbers from here on, below those of letters. In them stand the pattern (5 bits), the copy (11) and the thing (10).
const FIRST: u32 = 1 << 26;
/// So many patterns in a sketch, copies in one, and things that are repeated.
pub const PATTERNS: u32 = 32;
pub const COPIES: usize = 2047;
pub const THINGS: usize = 1024;
/// So many lines are still quick enough to draw with.
const LINES: usize = 20_000;

/// Whether a line belongs to a copy.
pub fn is_copy(line: u32) -> bool { (FIRST..FIRST << 1).contains(&line) }
/// The pattern a line belongs to, which copy in it, and the place of its original.
pub fn copy_of(line: u32) -> Option<(u32, u32, usize)> { is_copy(line).then(|| ((line - FIRST) >> 21, (line >> 10) & 0x7FF, (line & 0x3FF) as usize)) }
/// The number that stands for all copies of a pattern together, however many they are.
pub fn whole(id: u32) -> u32 { FIRST | id << 21 }
/// What a line is when it does not matter which copy it belongs to, or which letter of a text.
pub fn kin(line: u32) -> u32 {
    if let Some(t) = crate::lettering::text_of(line) { return crate::lettering::whole(t); }
    if is_copy(line) { line & !(0x7FF << 10) } else { line }
}
/// The line that a copy was made of.
pub fn origin(line: u32, all: &[Repeat]) -> Option<u32> { let (id, _, i) = copy_of(line)?; all.iter().find(|r| r.id == id)?.of.get(i).copied().filter(|n| *n != 0) }

/// A pattern with its numbers worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Copies { pub of: Repeat, pub many: usize, pub rows: usize, pub apart: f64, pub toward: f64, pub gap: f64, pub across: f64, pub over: f64 }
/// One copy: its number, its place in the row and its row, and where it goes.
pub struct Copy { pub no: u32, pub at: (u32, u32), pub to: Shift }

impl Copies {
    pub fn new(v: &Values, r: &Repeat) -> Result<Self, Said> {
        let n = |n: &Num| v.num(n);
        let count = |x: &Num, no: Said| { let k = v.num(x)?; if k < 1.0 - 1e-9 || (k - k.round()).abs() > 1e-6 { Err(no) } else { Ok(k.round().min(1e6) as usize) } };
        let q = Self { many: count(&r.many, say!("The copies in a row have to be a whole number, 1 or more"))?, rows: if r.ring { 1 } else { count(&r.rows, say!("The rows have to be a whole number, 1 or more"))? }, apart: n(&r.apart)?, toward: n(&r.toward)?, gap: n(&r.gap)?, across: n(&r.across)?, over: n(&r.over)?, of: r.clone() };
        if q.many * q.rows > COPIES { return Err(say!("A pattern has {COPIES} copies at most")); }
        if r.id >= PATTERNS { return Err(say!("There are too many patterns in this sketch")); }
        if r.of.len() > THINGS { return Err(say!("A pattern repeats {THINGS} things at most")); }
        if !r.ring && (q.many > 1 && q.apart == 0.0 || q.rows > 1 && q.gap == 0.0) { return Err(say!("The copies need a distance")); }
        if r.ring && q.over == 0.0 && q.many > 1 { return Err(say!("The copies need an angle")); }
        Ok(q)
    }
    /// All that makes it what it is, for the store.
    pub fn key(&self) -> String { format!("{self:?}") }
    /// The directions of the row and of the rows beside it.
    pub fn ways(&self, sk: &Sketch) -> Result<[Vec2; 2], Said> {
        let base = match self.of.along { 0 => Vec2::new(1.0, 0.0), n => match sk.piece(EntityId::new(n)) { Some(Piece::Line { a, b }) if a.dist(b) > 1e-9 => (b - a) / a.dist(b), _ => return Err(say!("The line that gives the direction is gone")) } };
        // quarters are exact
        let turn = |d: Vec2, w: f64| Shift { turn: w, ..Shift::default() }.at(d);
        let u = turn(base, self.toward);
        Ok([u, turn(u, self.across)])
    }
    /// The middle of the ring.
    pub fn middle(&self, sk: &Sketch) -> Result<Point2, Said> {
        if self.of.on == 0 { return Ok(Point2::ZERO); }
        match sk.entity(EntityId::new(self.of.on)) { Some(Entity::Dot { p }) => sk.point(p), Some(e) => e.centre().and_then(|c| sk.point(c)), None => None }.ok_or_else(|| say!("The middle of the ring is gone"))
    }
    /// What is left of the things that are repeated.
    pub fn things(&self, sk: &Sketch) -> Vec<EntityId> { self.of.of.iter().filter(|n| **n != 0).map(|n| EntityId::new(*n)).filter(|e| sk.drawn(*e).is_some()).collect() }
    /// All copies, with those that are left out if `every`.
    pub fn list(&self, sk: &Sketch, every: bool) -> Result<Vec<Copy>, Said> {
        let mut out = vec![];
        let mut add = |i: usize, j: usize, to: Shift| if i + j > 0 && (every || !self.of.skip.contains(&(i as u32, j as u32))) { out.push(Copy { no: (j * self.many + i) as u32, at: (i as u32, j as u32), to }); };
        if self.of.ring {
            let c = self.middle(sk)?;
            let step = if self.over.abs() > 360.0 - 1e-9 { 360f64.copysign(self.over) / self.many as f64 } else { self.over / (self.many - 1).max(1) as f64 };
            let hub = if self.of.upright { hub(sk, &self.things(sk)) } else { c };
            for i in 0..self.many {
                let turn = Shift { turn: step * i as f64, about: c, ..Shift::default() };
                add(i, 0, if self.of.upright { let by = turn.at(hub) - hub; Shift { by, ..Shift::default() } } else { turn });
            }
        } else {
            let [u, w] = self.ways(sk)?;
            let one = |d: f64, n: usize| if self.of.total { d / (n - 1).max(1) as f64 } else { d };
            let (a, b) = (one(self.apart, self.many), one(self.gap, self.rows));
            for j in 0..self.rows { for i in 0..self.many { add(i, j, Shift { by: u * (a * i as f64) + w * (b * j as f64), ..Shift::default() }); } }
        }
        Ok(out)
    }
}
/// The middle of the box around things.
pub fn hub(sk: &Sketch, l: &[EntityId]) -> Point2 {
    let mut b: Option<(Point2, Point2)> = None;
    for e in l {
        let (lo, hi) = match (sk.piece(*e), sk.entity(*e)) { (Some(g), _) => crate::shape::extent(&[crate::shape::Shape { outer: vec![(0, g)], holes: vec![] }]), (None, Some(Entity::Dot { p })) => { let p = sk.point(p).unwrap_or_default(); (p, p) } _ => continue };
        b = Some(b.map_or((lo, hi), |(a, z)| (a.min(lo), z.max(hi))));
    }
    b.map_or(Point2::ZERO, |(a, z)| (a + z) * 0.5)
}

/// The drawing with all copies in it.
pub fn full(sk: &Sketch, all: &[Copies]) -> Result<Sketch, Said> {
    let mut t = sk.clone();
    // their numbers have to grow
    let mut l: Vec<&Copies> = all.iter().collect();
    l.sort_by_key(|r| r.of.id);
    for r in l {
        let slots: Vec<EntityId> = r.of.of.iter().map(|n| EntityId::new(*n)).collect();
        let l = r.list(sk, false)?;
        if l.len() * slots.len() > LINES { return Err(say!("These are more than {LINES} lines. Repeat the finished body instead")); }
        for c in l { t.stamp(&slots, &c.to, |i| whole(r.of.id) | c.no << 10 | i as u32).map_err(|e| e.why)?; }
    }
    Ok(t)
}
/// Which closed shapes are only made of copies, for each pattern.
pub fn sets(r: &app_sketch::Regions, all: &[Copies]) -> Vec<(u32, Vec<usize>)> {
    all.iter().map(|q| (whole(q.of.id), r.list.iter().enumerate().filter(|(_, g)| g.outline.sides.iter().all(|s| copy_of(s.from.number()).is_some_and(|c| c.0 == q.of.id))).map(|l| l.0).collect())).collect()
}
