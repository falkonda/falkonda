//! The bodies of a drawing, made ready once for all views.

use crate::features::Features;
use crate::known::Solid;
use crate::see::{Ask, Cut, Flat, Run, see};
use crate::solid::Body;
use crate::space::Look;
use crate::tools::spread;
use kern_math::{Aabb3, Transform, Vec2, Vec3};
use std::sync::{Arc, Mutex, OnceLock};

/// Bodies made ready to be drawn. When one of them changes, make this anew; everything that belongs to a sheet finds its faces again by
/// their numbers. Views are worked out once and kept.
#[derive(Default)]
pub struct Solids { pub(crate) all: Vec<Solid>, pub(crate) name: String, faults: Vec<String>, features: Vec<OnceLock<Features>>, kept: Mutex<Vec<(Key, Arc<Flat>)>>, pub(crate) seats: Mutex<Vec<(Look, Arc<Vec<(u64, Vec2)>>)>>, /** The same bodies pulled apart. */ apart: Option<Arc<Solids>> }

type Key = (Look, Option<(Vec2, Vec<Slice>, Vec<u64>)>, How);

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
        let mut out = Self::of(bodies);
        if bodies.iter().any(|b| b.apart.is_some_and(|d| d.is_finite() && d.norm() > 0.0)) {
            let went: Vec<Vec3> = bodies.iter().map(|b| b.apart.filter(|d| d.is_finite()).unwrap_or(Vec3::ZERO)).collect();
            let pull = |went: &[Vec3]| Self::of(&spread(bodies.len(), 1, |i| { let b = &bodies[i]; let by = Transform::translation(went[i]); Body { place: Some(b.place.map_or(by, |p| p.then(&by))), apart: None, ..b.clone() } }));
            let mut far = pull(&went);
            // what still stands behind something goes further out, as long as more parts are seen that way
            let more = crate::free::further(&far, &went);
            if !more.is_empty() {
                let mut on = went.clone();
                for (i, v) in more { on[i] = on[i] + v; }
                let better = pull(&on);
                let seen = |s: &Solids| s.fronts(&Look::iso()).len();
                if seen(&better) > seen(&far) { far = better; }
            }
            out.apart = Some(Arc::new(far));
        }
        out
    }
    /// The bodies as a view has them: where they belong, or pulled apart.
    pub(crate) fn at(&self, apart: bool) -> &Solids { self.apart.as_deref().filter(|_| apart).unwrap_or(self) }
    /// Whether there is anything to pull apart.
    pub fn opens(&self) -> bool { self.apart.is_some() }
    fn of(bodies: &[Body]) -> Self {
        let made = spread(bodies.len(), 1, |i| { let mut f = vec![]; (Solid::new(&bodies[i], &mut f), f) });
        let mut out = Self::default();
        for (s, f) in made { out.all.push(s); out.faults.extend(f); out.features.push(OnceLock::new()); }
        // bolts, pins and shafts are not cut along: nothing is inside of them
        if out.all.len() > 1 {
            let found = spread(out.all.len(), 1, |i| {
                let f = out.features(i);
                let (o, d) = f.turned?;
                let across = |h: &crate::features::Hole| h.axis.cross(d).norm() > 1e-6;
                let far = out.all[i].at.iter().map(|p| ((*p - o).cross(d).norm(), (*p - o).dot(d))).fold((0.0_f64, f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.max(p.0), a.1.min(p.1), a.2.max(p.1)));
                Some((d, f.holes.iter().all(across) && far.2 - far.1 > 2.4 * far.0))
            });
            for (s, f) in out.all.iter_mut().zip(found) { if let Some((d, long)) = f { s.axis = Some(d); if s.whole.is_none() { s.whole = Some(long); } } }
        }
        out
    }
    /// What all of it together is called.
    pub fn called(mut self, name: &str) -> Self { self.name = name.into(); self }
    /// What was wrong with the bodies, in words. They are drawn without it.
    pub fn faults(&self) -> &[String] { &self.faults }
    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    pub fn bounds(&self) -> Aabb3 { self.all.iter().fold(Aabb3::EMPTY, |b, s| b.union(s.bounds)) }
    /// How far everything reaches in a direction. Round faces are taken as round, not as their triangles.
    pub(crate) fn reach(&self, d: Vec3) -> f64 {
        self.all.iter().map(|s| {
            let far = s.at.iter().map(|p| p.dot(d)).fold(f64::NEG_INFINITY, f64::max);
            s.faces.iter().filter(|f| !f.hollow && !f.tris.is_empty()).filter_map(|f| f.sits.reach(d).filter(|r| *r > far && *r <= far + 2.0 * f.sag + 1e-9)).fold(far, f64::max)
        }).fold(f64::NEG_INFINITY, f64::max)
    }
    pub(crate) fn features(&self, body: usize) -> &Features { self.features[body].get_or_init(|| Features::of(&self.all[body])) }

    /// What is seen from somewhere, in the millimetres of the part.
    pub fn view(&self, look: &Look, how: How) -> Arc<Flat> { self.keep((*look, None, how)) }
    /// The same with a section. `along` is the direction in the view the pieces follow each other in; one piece from minus to plus
    /// infinity cuts all of it, and where there is none nothing is cut.
    pub fn section(&self, look: &Look, along: Vec2, slices: &[Slice], how: How) -> Arc<Flat> { self.section_but(look, along, slices, &[], how) }
    /// The same, but the bodies with these numbers are cut although they would stay whole, or the other way round.
    pub fn section_but(&self, look: &Look, along: Vec2, slices: &[Slice], turned: &[u64], how: How) -> Arc<Flat> {
        let Some(along) = along.normalized() else { return self.view(look, how) };
        let mut list: Vec<Slice> = slices.iter().filter(|s| s.from < s.to && s.near.is_finite()).copied().collect();
        list.sort_by(|a, b| a.from.total_cmp(&b.from));
        self.keep((*look, Some((along, list, turned.to_vec())), how))
    }
    fn keep(&self, k: Key) -> Arc<Flat> {
        let lock = || self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = lock().iter().find(|x| x.0 == k) { return f.1.clone(); }
        let cut = k.1.as_ref().map(|(along, l, _)| Cut { along: *along, runs: l.iter().map(|s| Run { from: s.from, to: s.to, near: s.near }).collect() });
        let f = Arc::new(see(&self.all, &Ask { look: k.0, cut: cut.as_ref(), turned: k.1.as_ref().map_or(&[], |c| &c.2), hidden: k.2.hidden, crumb: k.2.crumb }));
        let mut all = lock();
        // a section that is dragged leaves many behind
        if all.len() >= 24 { all.remove(0); }
        all.push((k, f.clone()));
        f
    }
}
