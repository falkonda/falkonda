//! The step that writes on a face: letters cut into it or raised on it.
use ecad_say::{Said, say};
use crate::fault::{Do, Fault, Mend, no};
use crate::knows::Knows;
use crate::letters::{self, Letter};
use crate::run::{Made, Run, at};
use crate::shape::Shape;
use crate::sheet::Sheet;
use crate::store::{Key, Mix};
use crate::Stood;
use app_doc::Step;
use app_doc::steps::{Blend, Letters, On, Stand, Stroke};
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::show::lies;
use kern_occt::{Occt, inside};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Seg2};
use rayon::prelude::*;

/// A cut begins this much over the face, and letters raised on a round one go this deep into it: round faces that lie in
/// each other are hard on the kernel, and here nobody sees the difference.
fn root(h: f64) -> f64 { (h * 0.5).clamp(0.01, 0.2) }

/// What a step is going to write, known long before the kernel has cut it.
#[derive(Clone, Debug)]
pub struct Writing {
    /// Everything is measured on it: a flat face like a drawing, a round one from the place of the text.
    pub here: Sheet,
    pub from: Point2,
    pub turn: f64,
    pub tall: f64,
    pub rows: usize,
    pub all: Vec<Letter>,
}
impl Writing {
    pub fn new(sheet: &Sheet, words: &str, tall: f64, (stroke, stand): (&Stroke, &Stand), at: Point2, turn: f64) -> Result<Self, Said> {
        let (here, from) = match sheet { Sheet::Flat(_) => (*sheet, at), Sheet::Round(_) => (sheet.about(at).ok_or(say!("The place of the text is not on the face"))?, Point2::ZERO) };
        Ok(Self { here, from, turn, tall, rows: words.lines().count().max(1), all: letters::set(words, tall, stroke, stand, from, turn)? })
    }
    fn turned(&self, p: Point2, back: f64) -> Point2 { let (s, c) = (self.turn.to_radians() * back).sin_cos(); Point2::new(p.x * c - p.y * s, p.x * s + p.y * c) }
    /// The box around the letters along their lines, seen from the place of the text.
    pub fn size(&self) -> Option<(Point2, Point2)> {
        self.all.iter().flat_map(|l| outline(&l.shapes)).map(|p| self.turned(p - self.from, -1.0)).fold(None, |b: Option<(Point2, Point2)>, p| Some(b.map_or((p, p), |b| (b.0.min(p), b.1.max(p)))))
    }
    /// The same box around each line of the text by itself, with its number. A line in which nothing can be seen has none.
    pub fn lines(&self) -> Vec<(usize, Point2, Point2)> {
        let mut v: Vec<(usize, Point2, Point2)> = vec![];
        for l in &self.all {
            let row = l.row();
            for p in outline(&l.shapes) {
                let p = self.turned(p - self.from, -1.0);
                match v.last_mut() { Some(b) if b.0 == row => { b.1 = b.1.min(p); b.2 = b.2.max(p); } _ => v.push((row, p, p)) }
            }
        }
        v
    }
    /// The place on the outline of a letter that is nearest to `p`, both seen from the place of the text.
    pub fn touch(&self, letter: &Letter, p: Point2) -> Option<Point2> {
        outline(&letter.shapes).into_iter().map(|q| self.turned(q - self.from, -1.0)).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
    }
    /// Where a place of that box lies in space: `x` runs along the lines there, and `z` out of the material.
    pub fn place(&self, p: Point2) -> Option<Frame> {
        let f = self.here.frame(self.from + self.turned(p, 1.0))?;
        let x = self.turned(Point2::new(1.0, 0.0), 1.0);
        Frame::new(f.origin(), f.z(), f.x() * x.x + f.y() * x.y)
    }
    /// Whether a point of the face is on the text or less than `more` beside it.
    pub fn holds(&self, q: Vec3, more: f64) -> bool {
        let Some((lo, hi)) = self.size() else { return false };
        let p = self.turned(self.here.find(q) - self.from, -1.0);
        p.x > lo.x - more && p.x < hi.x + more && p.y > lo.y - more && p.y < hi.y + more
    }
    /// Every letter as ink on the face, cut into triangles by `cut`, which gets an outline and the holes in it. With the
    /// direction the letter looks to. What the face does not reach is left out.
    pub fn ink(&self, cut: impl Fn(&[Point2], &[Vec<Point2>]) -> Vec<[Point2; 3]>) -> Vec<(Frame, Vec<[Vec3; 3]>)> {
        let ring = |r: &[(u32, Piece)]| r.iter().flat_map(|(_, g)| { let mut t = g.trace(0.0, 1.0); t.pop(); t }).collect::<Vec<_>>();
        self.all.iter().filter_map(|l| {
            let f = self.here.frame(l.mid)?;
            let on = |p: Point2| { let p = p - l.mid; let z = if let Sheet::Flat(_) = self.here { 0.0 } else { self.here.over(&f, p, 0.0)? }; Some(f.to_world(Vec3::new(p.x, p.y, z))) };
            let cuts = l.shapes.iter().flat_map(|q| cut(&ring(&q.outer), &q.holes.iter().map(|h| ring(h)).collect::<Vec<_>>()));
            Some((f, cuts.filter_map(|[a, b, c]| Some([on(a)?, on(b)?, on(c)?])).collect()))
        }).collect()
    }
}

/// Places on the outline of a letter, close enough together for any face that can carry it.
pub fn outline(shapes: &[Shape]) -> Vec<Point2> { shapes.iter().flat_map(|q| &q.outer).flat_map(|(_, p)| if let Piece::Line { a, b } = p { (0..4).map(|i| a.lerp(*b, i as f64 / 4.0)).collect() } else { p.trace(0.0, 1.0) }).collect() }

/// Letters as they stand on a round face, or none if one of them does not fit there. `lo` and `hi` are heights over it.
pub fn stand(here: &Sheet, all: &[Letter], (lo, hi): (f64, f64)) -> Option<Vec<Stood>> {
    all.par_iter().map(|l| {
        if here.laps(l.mid) { return None; }
        let frame = here.frame(l.mid)?;
        let shapes: Vec<Shape> = l.shapes.iter().map(|q| q.moved(1.0, |p| p - l.mid)).collect();
        let under = here.under(&frame, &outline(&shapes), lo.min(hi), lo.max(hi))?;
        Some(Stood { no: l.no, frame, shapes, under })
    }).collect()
}

impl Run<'_> {
    pub(crate) fn sheet(&self, on: &On) -> Do<Sheet> {
        let On::Face(f) = on else { return Ok(Sheet::Flat(self.frame(on)?)) };
        let (b, i) = self.face(f)?;
        let l = &lies(&self.bodies[b].body)?[i];
        Sheet::of(&l.sits, l.hollow).ok_or_else(|| Fault::new(say!("Letters need a flat or a round face, and this one is neither")).into())
    }

    pub(crate) fn write(&mut self, s: &Step, e: &Letters) -> Do<()> {
        let sheet = self.sheet(&e.on)?;
        let cut = matches!(e.result, Blend::Cut | Blend::Common);
        if cut && self.bodies.is_empty() { return Err(Fault::new(say!("There is nothing to engrave yet")).fix(say!("Emboss the letters"), Mend::Result(s.id, Blend::Join)).into()); }
        let place = Point2::new(self.num(&e.x)?, self.num(&e.y)?);
        self.did.frame = match sheet { Sheet::Flat(f) => Some(f), Sheet::Round(_) => sheet.about(place).and_then(|s| s.frame(Point2::ZERO)) };
        let words = self.part.say(&self.v, &e.words).map_err(Fault::new)?;
        let (tall, turn, h) = (self.size(s.id, "tall", &e.tall, 6.0)?, self.num(&e.turn)?, self.num(&e.h)?);
        if h.abs() < 1e-4 { return Err(Fault::new(if cut { say!("The letters have no depth yet") } else { say!("The letters have no height yet") }).fix(say!("Use 0.4 mm"), Mend::Set(at(s.id, "h"), 0.4)).into()); }
        let Writing { here, all, .. } = Writing::new(&sheet, &words, tall, (&e.stroke, &e.stand), place, turn).map_err(Fault::new)?;
        if all.is_empty() { return no(say!("Type the words first")); }
        // a cut goes into the material, everything else rises, and a height below nothing goes the other way
        let span = if cut { (root(h.abs()), -h.abs()) } else if e.result == Blend::Join && h > 0.0 && matches!(sheet, Sheet::Round(_)) { (-root(h), h) } else { (0.0, h) };
        let tools = match &here {
            Sheet::Flat(frame) => {
                self.did.shapes = all.iter().flat_map(|l| l.shapes.clone()).collect();
                self.stamped(s.id, frame, &all, span)?
            }
            Sheet::Round(_) => {
                let Some(stood) = stand(&here, &all, span) else { return Err(self.too_large(s.id, &here, &all, span, tall, cut).into()) };
                let tools = self.wrapped(s.id, &here, &stood, span)?;
                self.did.letters = stood;
                tools
            }
        };
        self.did.span = Some((0.0, span.1));
        self.over_the_edge(&here, &all, cut)?;
        self.blend(s, tools, &e.result)
    }

    /// Straight prisms on a flat face.
    fn stamped(&mut self, id: u32, frame: &Frame, all: &[Letter], (lo, hi): (f64, f64)) -> Do<Vec<Made>> {
        let (base, dir) = (frame.with_origin(frame.origin() + frame.z() * lo), frame.z() * (hi - lo));
        let mut todo = vec![];
        for l in all {
            let f = self.eng.own(id, l.no);
            let (lines, caps) = Self::caps(&l.shapes);
            self.know(f, Knows::Pull { frame: *frame, lines, caps, lo, hi });
            todo.extend(l.shapes.iter().map(|q| (f, q)));
        }
        todo.par_iter().map(|(f, q)| self.one(q.mix(Mix::new("pull").frame(&base).vec(dir).int(*f)).done(), *f, |cx| Occt.extrude(cx, &q.profile(base), dir))).collect()
    }

    /// Prisms that end on both sides in the same curve as the face.
    fn wrapped(&mut self, id: u32, here: &Sheet, all: &[Stood], (lo, hi): (f64, f64)) -> Do<Vec<Made>> {
        let mut todo = vec![];
        for l in all {
            let f = self.eng.own(id, l.no);
            let (lines, caps) = Self::caps(&l.shapes);
            self.know(f, Knows::Letter { frame: l.frame, lines, caps, on: *here, lo, hi });
            todo.extend(l.shapes.iter().map(|q| (f, l, q)));
        }
        let made = todo.par_iter().map(|(f, l, q)| self.op(key(*f, l, q), *f, |cx| {
            let u = &l.under;
            let ring = Occt.revolve(cx, &u.profile, u.o, u.axis, u.angle)?;
            let z = l.frame.z();
            let prism = Occt.extrude(cx, &q.profile(l.frame.with_origin(l.frame.origin() + z * u.span.0)), z * (u.span.1 - u.span.0))?;
            Occt.boolean(cx, BoolOp::Intersection, &[&prism], &[&ring])
        })).collect::<Do<Vec<_>>>()?;
        if made.iter().any(Vec::is_empty) { return no(say!("A letter cannot be made here")); }
        Ok(made.into_iter().flatten().collect())
    }

    /// Says how large the letters may be on this face.
    fn too_large(&self, id: u32, here: &Sheet, all: &[Letter], span: (f64, f64), tall: f64, cut: bool) -> Fault {
        let fits = |k: f64| {
            let small: Vec<Letter> = all.iter().map(|l| Letter { mid: l.mid * k, shapes: l.shapes.iter().map(|q| q.moved(k, |p| p * k)).collect(), ..l.clone() }).collect();
            stand(here, &small, span).is_some()
        };
        if !fits(1e-3) { return Fault::new(if cut { say!("The letters are too deep for this round face") } else { say!("The letters are too high for this round face") }); }
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..10 { let m = (a + b) / 2.0; if fits(m) { a = m } else { b = m } }
        let f = Fault::new(say!("The letters are too large for this round face"));
        let t = (tall * a * 10.0).floor() / 10.0;
        if t < 0.5 { f } else { f.fix(say!("Use {}", crate::run::mm(t)), Mend::Set(at(id, "tall"), t)) }
    }

    /// Letters that hang over the edge of the part or over a hole, or lie beside it.
    fn over_the_edge(&self, here: &Sheet, all: &[Letter], cut: bool) -> Do<()> {
        if self.bodies.is_empty() { return Ok(()); }
        // the four ends of every letter, a little below the face
        let ends = |l: &Letter| -> Vec<Vec3> {
            let p = outline(&l.shapes);
            let far = |d: Point2| p.iter().copied().max_by(|a, b| a.dot(d).total_cmp(&b.dot(d)));
            [Point2::new(1.0, 0.0), Point2::new(-1.0, 0.0), Point2::new(0.0, 1.0), Point2::new(0.0, -1.0)].into_iter().filter_map(far).filter_map(|p| Some(here.below(p, 0.02)?)).collect()
        };
        let places: Vec<Vec<Vec3>> = all.iter().map(ends).collect();
        let row: Vec<Vec3> = places.iter().flatten().copied().collect();
        let mut held = vec![false; row.len()];
        for r in self.bodies.par_iter().map(|b| Ok(inside(&b.body, &row)?)).collect::<Do<Vec<_>>>()? { for (h, q) in held.iter_mut().zip(r) { *h |= q; } }
        let (mut from, mut off, mut over) = (0, vec![], vec![]);
        for (l, p) in all.iter().zip(&places) {
            let n = held[from..from + p.len()].iter().filter(|h| **h).count();
            from += p.len();
            if n == 0 { off.push((l, p)); } else if n < p.len() { over.push((l, p)); }
        }
        if off.len() == all.len() {
            // letters may well stand on their own, but nobody engraves the air
            if cut { return no(say!("The letters lie beside the part")); }
            self.remark(Fault::new(say!("The letters stand beside the part")));
            return Ok(());
        }
        for (some, beside) in [(&off, true), (&over, false)] {
            let Some((l, p)) = some.first() else { continue };
            let f = Fault::new(match (&some[..], beside) { ([_], true) => say!("The letter {} lies beside the part", l.sign.to_string()), ([_], false) => say!("The letter {} hangs over an edge", l.sign.to_string()), (_, true) => say!("{} letter lies beside the part|{} letters lie beside the part", some.len()), _ => say!("{} letter hangs over an edge|{} letters hang over an edge", some.len()) });
            self.remark(match p.first() { Some(p) => f.at(*p), None => f });
        }
        Ok(())
    }
}

fn key(f: u32, l: &Stood, q: &Shape) -> Key {
    let u = &l.under;
    let m = u.profile.outer.iter().fold(Mix::new("letter").frame(&l.frame).frame(&u.profile.frame).vec(u.o).vec(u.axis).nums([u.angle, u.span.0, u.span.1]), |m, s| match s { Seg2::Line { a, b } | Seg2::Arc { a, b, .. } => m.nums([a.x, a.y, b.x, b.y]), _ => m });
    q.mix(m.int(f)).done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kern_occt::show::Sits;
    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }

    #[test]
    fn what_is_written_is_known_before_it_is_cut() {
        let on = |s: &Sheet, at: Point2, turn: f64| Writing::new(s, "HE", 10.0, (&Stroke::Normal, &Stand::Left), at, turn).unwrap();
        // turned by a quarter its lines run up
        let w = on(&Sheet::Flat(Frame::WORLD), p(3.0, 4.0), 90.0);
        let (lo, hi) = w.size().unwrap();
        assert!(lo.dist(p(0.0, -5.0)) < 1e-6 && (hi.y - 5.0).abs() < 1e-6 && hi.x > 12.0);
        assert!((lo.y - letters::base(1, 0, 10.0)).abs() < 1e-6);
        let f = w.place(p(hi.x, 0.0)).unwrap();
        assert!(f.origin().dist(Vec3::new(3.0, 4.0 + hi.x, 0.0)) < 1e-9 && f.x().dist(Vec3::Y) < 1e-9 && f.z().dist(Vec3::Z) < 1e-9);
        assert!(w.holds(Vec3::new(3.0, 4.0 + hi.x / 2.0, 0.0), 0.0) && !w.holds(Vec3::new(9.0, 10.0, 0.0), 0.5) && w.holds(Vec3::new(9.0, 10.0, 0.0), 1.5));
        // on a shaft all of them lie on it, and look away from it
        let s = Sheet::of(&Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: 20.0 }, false).unwrap();
        let w = on(&s, p(31.0, 12.0), 0.0);
        // a fan is no way to cut an E into triangles, but its corners are those of the letter
        let l = w.ink(|r, h| { assert!(r.len() >= 12 && h.is_empty()); r.windows(2).skip(1).map(|w| [r[0], w[0], w[1]]).collect() });
        assert_eq!(l.len(), 2);
        for (f, t) in &l { assert!(!t.is_empty()); for q in t.iter().flatten() { assert!((q.x.hypot(q.y) - 20.0).abs() < 1e-6 && (7.0 - 1e-6..17.0 + 1e-6).contains(&q.z) && f.z().dot(*q) > 0.0); } }
        assert!(w.holds(l[1].1[0][0], 0.1) && !w.holds(Vec3::new(-20.0, 0.0, 12.0), 1.0));
        assert_eq!(Writing::new(&s, "☃", 5.0, (&Stroke::Thin, &Stand::Left), Point2::ZERO, 0.0).unwrap_err(), "The sign ☃ is not in this font");
    }
}
