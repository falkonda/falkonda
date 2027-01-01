//! The instructions as a film: one step after the other, each part on its way in. What the letters say is put on by whoever has some.
use crate::art::{Eye, Picture, Rgb, draw_in};
use crate::show::{BIG, NEW, OLD, PAPER, Page, Part, Scene, Story};

/// Pictures in a second.
pub const RATE: usize = 24;
/// How long each piece of a step takes, in pictures.
const TURN: usize = 16;
const LOOK: usize = 14;
const GO: usize = 22;
const REST: usize = 12;
const OPEN: usize = 48;
const END: usize = 72;

/// What happens in a stretch of the film.
enum Does {
    /** The finished thing, before or after everything. */ Whole { turn: bool },
    /** From one step to the next. */ Turn { part: usize, page: usize },
    /** The new parts stand around, with arrows. */ Look { part: usize, page: usize },
    /** Some of them go in. */ Go { part: usize, page: usize, wave: usize },
    /** All are in. */ Rest { part: usize, page: usize },
}
struct Bit { from: usize, long: usize, does: Does }
pub struct Film<'a> { story: &'a Story<'a>, parts: &'a [Part], size: (usize, usize), bits: Vec<Bit>, scenes: Vec<Vec<(Scene, Vec<Vec<usize>>)>>, long: usize }

/// The words that belong to a picture.
#[derive(Clone, Copy, Debug)]
pub enum Says<'a> { Title, /** The first page of something that is built on its own. */ Page { part: &'a Part, page: &'a Page }, Done }

fn soft(t: f64) -> f64 { let t = t.clamp(0.0, 1.0); t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }
fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb { std::array::from_fn(|i| (f64::from(a[i]) * (1.0 - k) + f64::from(b[i]) * k).round() as u8) }

impl<'a> Film<'a> {
    pub fn new(story: &'a Story<'a>, parts: &'a [Part], size: (usize, usize)) -> Self {
        // the part goes in first and then what holds it, equal ones together
        let scenes: Vec<Vec<(Scene, Vec<Vec<usize>>)>> = parts.iter().map(|p| p.pages.iter().map(|q| {
            let sc = story.scene(q.chapter, q.step);


            let w = waves(&sc);
            (sc, w)
        }).collect()).collect();
        let mut bits: Vec<Bit> = vec![];
        let mut long = 0;
        let mut add = |n: usize, does: Does| { bits.push(Bit { from: long, long: n, does }); long += n; };
        add(OPEN, Does::Whole { turn: false });
        for (part, p) in parts.iter().enumerate() { for page in 0..p.pages.len() {
            add(TURN, Does::Turn { part, page });
            let (sc, waves) = &scenes[part][page];
            if sc.ways.iter().any(|w| !w.legs.is_empty()) { add(LOOK, Does::Look { part, page }); for wave in 0..waves.len() { add(GO, Does::Go { part, page, wave }); } }
            add(REST, Does::Rest { part, page });
        } }
        add(END, Does::Whole { turn: true });
        Self { story, parts, size, bits, scenes, long }
    }
    /// How many pictures it has.
    pub fn len(&self) -> usize { self.long }
    pub fn is_empty(&self) -> bool { self.long == 0 }
    /// From when to when each step is shown, in seconds, in the order of their numbers.
    pub fn times(&self) -> Vec<(f64, f64)> {
        let mut l: Vec<(f64, f64)> = vec![];
        for b in &self.bits { let s = |n: usize| n as f64 / RATE as f64; match b.does { Does::Turn { .. } => l.push((s(b.from), s(b.from + b.long))), Does::Whole { .. } => {} _ => if let Some(q) = l.last_mut() { q.1 = s(b.from + b.long); } } }
        l
    }
    fn bit(&self, i: usize) -> &Bit { &self.bits[self.bits.partition_point(|b| b.from <= i).saturating_sub(1)] }
    /// Whether a picture is just the one before it.
    pub fn same(&self, i: usize) -> bool { let b = self.bit(i); i > b.from && matches!(b.does, Does::Whole { turn: false } | Does::Look { .. } | Does::Rest { .. }) }
    pub fn says(&self, i: usize) -> Says<'a> {
        match self.bit(i).does {
            Does::Whole { turn: false } => Says::Title,
            Does::Whole { turn: true } => Says::Done,
            Does::Turn { part, page } | Does::Look { part, page } | Does::Go { part, page, .. } | Does::Rest { part, page } => Says::Page { part: &self.parts[part], page: &self.parts[part].pages[page] },
        }
    }
    /// The eye of a page, for this size. The words need a strip at the bottom.
    fn eye(&self, p: &Page) -> Eye {
        let k = (BIG.0 as f64 / self.size.0 as f64).max(p.high as f64 / (self.size.1 as f64 * 0.69));
        let e = Eye { mm: p.eye.mm * k, ..p.eye };
        Eye { mid: e.mid - e.v * (self.size.1 as f64 * 0.125 * e.mm), ..e }
    }
    fn whole(&self, turn: f64) -> Eye {
        let all = self.story.box_of(&(0..self.story.w.units.len()).collect::<Vec<_>>());
        // all of it stays in the picture while it turns
        let mm = (0..12).map(|i| Eye::from(-35.0 + 30.0 * i as f64, 28.0).fit_all(&[all], self.size, 0.3).mm).fold(0.0, f64::max);
        let e = Eye::from(-35.0 + turn, 28.0).fit_all(&[all], self.size, 0.3);
        Eye { mid: all.center() - e.v * (self.size.1 as f64 * 0.11 * e.mm), mm, ..e }
    }
    pub fn picture(&self, i: usize) -> Picture {
        let b = self.bit(i);
        let x = (i - b.from + 1) as f64 / b.long as f64;
        let all = |e: &Eye| { let l: Vec<usize> = (0..self.story.w.units.len()).collect(); draw_in(&self.story.lit(&l, |_| OLD), e, self.size, &[], PAPER, 2) };
        match b.does {
            Does::Whole { turn } => all(&self.whole(if turn { soft(x) * 360.0 } else { 0.0 })),
            Does::Turn { part, page } => {
                let (p, sc) = (&self.parts[part].pages[page], &self.scenes[part][page].0);
                let to = self.eye(p);
                let k = soft(x);
                // on from the step before. Something else begins at once
                let (e, old) = if page > 0 {
                    let q = &self.parts[part].pages[page - 1];
                    let from = self.eye(q);
                    let turn = (p.view.0 - q.view.0 + 180.0).rem_euclid(360.0) - 180.0;
                    (Eye { mid: from.mid.lerp(to.mid, k), mm: from.mm * (to.mm / from.mm).powf(k), ..Eye::from(q.view.0 + turn * k, q.view.1 + (p.view.1 - q.view.1) * k) }, Some(&self.scenes[part][page - 1].0))
                } else { (to, None) };
                if old.is_none() && sc.there.is_empty() { return draw_in(&self.story.things(sc, |_| 1.0), &e, self.size, &[], PAPER, 2); }
                let was = |u: usize| old.and_then(|o| o.new.iter().find(|m| m.unit == u)).map_or(OLD, |m| mix(NEW[m.colour % NEW.len()], OLD, k));
                draw_in(&self.story.lit(&sc.there, was), &e, self.size, &[], PAPER, 2)
            }
            Does::Look { part, page } => { let e = self.eye(&self.parts[part].pages[page]); let sc = &self.scenes[part][page].0; draw_in(&self.story.things(sc, |_| 0.0), &e, self.size, &self.story.arrows(sc, &e, self.size), PAPER, 2) }
            Does::Go { part, page, wave } => { let (sc, waves) = &self.scenes[part][page]; let at = |put: usize| { let w = waves.iter().position(|w| w.contains(&put)).unwrap_or(0); if w < wave { 1.0 } else if w == wave { soft(x) } else { 0.0 } }; draw_in(&self.story.things(sc, at), &self.eye(&self.parts[part].pages[page]), self.size, &[], PAPER, 2) }
            Does::Rest { part, page } => draw_in(&self.story.things(&self.scenes[part][page].0, |_| 1.0), &self.eye(&self.parts[part].pages[page]), self.size, &[], PAPER, 2),
        }
    }
}
/// What of a step goes in at the same time: the part first and then what holds it, equal ones together.
pub fn waves(sc: &Scene) -> Vec<Vec<usize>> {
    let mut waves: Vec<(usize, Vec<usize>)> = vec![];
    for i in (0..sc.ways.len()).filter(|i| !sc.ways[*i].legs.is_empty()) { let c = sc.new.iter().find(|m| m.put == i).map_or(0, |m| m.colour); match waves.iter_mut().find(|w| w.0 == c) { Some(w) => w.1.push(i), None => waves.push((c, vec![i])) } }
    waves.into_iter().map(|w| w.1).collect()
}
