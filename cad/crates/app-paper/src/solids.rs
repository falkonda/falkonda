//! The bodies of a drawing, made ready once for all views.

use crate::features::Features;
use crate::known::Solid;
use crate::see::{Ask, Cut, Flat, Run, see};
use crate::solid::Body;
use crate::space::Look;
use crate::tools::spread;
use kern_math::{Aabb3, Vec2};
use std::sync::{Arc, Mutex, OnceLock};

/// Bodies made ready to be drawn. When one of them changes, make this anew; everything that belongs to a sheet finds its faces again by
/// their numbers. Views are worked out once and kept.
#[derive(Default)]
pub struct Solids { pub(crate) all: Vec<Solid>, faults: Vec<String>, features: Vec<OnceLock<Features>>, kept: Mutex<Vec<(Key, Arc<Flat>)>>, pub(crate) seats: Mutex<Vec<(Look, Arc<Vec<(u64, Vec2)>>)>> }

type Key = (Look, Option<(Vec2, Vec<Slice>)>, How);

/// How a view is made, apart from where one looks from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    /// Also gives the lines behind something.
    pub hidden: bool,
    /// Shorter pieces take the look of their neighbours, in millimetres of the part.
    pub crumb: f64,
}
impl Default for How { fn default() -> Self { Self { hidden: true, crumb: 0.0 } } }

/// A piece of a section: from one place to another along a direction of the view, everything nearer to the eye than `near` is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice { pub from: f64, pub to: f64, pub near: f64 }

impl Solids {
    pub fn new(bodies: &[Body]) -> Self {
        let made = spread(bodies.len(), 1, |i| { let mut f = vec![]; (Solid::new(&bodies[i], &mut f), f) });
        let mut out = Self::default();
        for (s, f) in made { out.all.push(s); out.faults.extend(f); out.features.push(OnceLock::new()); }
        out
    }
    /// What was wrong with the bodies, in words. They are drawn without it.
    pub fn faults(&self) -> &[String] { &self.faults }
    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    pub fn bounds(&self) -> Aabb3 { self.all.iter().fold(Aabb3::EMPTY, |b, s| b.union(s.bounds)) }
    pub(crate) fn features(&self, body: usize) -> &Features { self.features[body].get_or_init(|| Features::of(&self.all[body])) }

    /// What is seen from somewhere, in the millimetres of the part.
    pub fn view(&self, look: &Look, how: How) -> Arc<Flat> { self.keep((*look, None, how)) }
    /// The same with a section. `along` is the direction in the view the pieces follow each other in; one piece from minus to plus
    /// infinity cuts all of it, and where there is none nothing is cut.
    pub fn section(&self, look: &Look, along: Vec2, slices: &[Slice], how: How) -> Arc<Flat> {
        let Some(along) = along.normalized() else { return self.view(look, how) };
        let mut list: Vec<Slice> = slices.iter().filter(|s| s.from < s.to && s.near.is_finite()).copied().collect();
        list.sort_by(|a, b| a.from.total_cmp(&b.from));
        self.keep((*look, Some((along, list)), how))
    }
    fn keep(&self, k: Key) -> Arc<Flat> {
        let lock = || self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = lock().iter().find(|x| x.0 == k) { return f.1.clone(); }
        let cut = k.1.as_ref().map(|(along, l)| Cut { along: *along, runs: l.iter().map(|s| Run { from: s.from, to: s.to, near: s.near }).collect() });
        let f = Arc::new(see(&self.all, &Ask { look: k.0, cut: cut.as_ref(), hidden: k.2.hidden, crumb: k.2.crumb }));
        let mut all = lock();
        // a section that is dragged leaves many behind
        if all.len() >= 24 { all.remove(0); }
        all.push((k, f.clone()));
        f
    }
}
