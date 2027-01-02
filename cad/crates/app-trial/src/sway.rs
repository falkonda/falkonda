//! How does it swing by itself?
use crate::strength::{Set, begun, set};
use crate::{Answer, Drawn, Job, Lack};
use app_solve::cells::P;
use app_solve::sway::{Ways, swings};

/// So many ways to swing are looked for.
const MANY: usize = 6;

/// One way to swing.
#[derive(Clone, Debug)]
pub struct Swing { /** Times a second. Less than nothing: it has already given way under its load. */ pub hz: f64, /** Which share of the weight goes along x, y and z. */ pub takes: P, /** The bodies, bent as they swing; the largest movement is 1. */ pub drawn: Vec<Option<Drawn>> }
#[derive(Clone, Debug)]
pub struct Swung { pub ways: Vec<Swing>, /** Nothing holds it: in so many ways it can move as a whole. */ pub free: usize }

/// The bodies in one of their ways to move. `like` has the triangles if they were cut before.
pub(crate) fn drawn(job: &Job, w: &Ways, way: usize, like: &mut Option<Vec<Drawn>>) -> Vec<Option<Drawn>> {
    let at = |i: usize| move |p: P, n: P| { let u = w.at(way, i, p, n); (crate::len(u), u) };
    let l: Vec<Drawn> = match like { Some(l) => l.iter().enumerate().map(|(i, d)| d.again(at(i))).collect(), None => job.which.iter().enumerate().map(|(i, b)| Drawn::new(&job.ask.bodies[*b].mesh, job.size[i] * 0.7, at(i))).collect() };
    if like.is_none() { *like = Some(l.clone()); }
    job.all(l)
}
pub fn answer(job: &Job, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
    let Set { holds, loads, .. } = set(job);
    let task = job.task(&holds, &loads);
    let loaded = job.ask.trial.loaded;
    let stands = if loaded { Some(begun(job, &task, None, &mut |p| hear(p * 0.6))?) } else { None };
    let from = if loaded { 0.6 } else { 0.0 };
    let w = swings(&task, stands.as_ref(), if job.rough { 3 } else { MANY }, if job.rough { 1e-2 } else { 1e-3 }, &mut |p| hear(from + p * (0.95 - from))).map_err(|n| job.lack(n))?;
    let mut like = None;
    let ways: Vec<Swing> = (0..w.ways.len()).map(|i| Swing { hz: w.ways[i].much, takes: w.ways[i].takes, drawn: drawn(job, &w, i, &mut like) }).collect();
    let (pairs, bolts) = job.told(stands.as_ref());
    Ok(Answer { flowed: None, rough: job.rough, key: job.ask.key(), drawn: ways.first().map_or(job.ask.bodies.iter().map(|_| None).collect(), |w| w.drawn.clone()), strain: None, warmed: None, swung: Some(Swung { ways, free: w.free }), pairs, bolts, cells: job.count(), size: job.size.iter().copied().fold(f64::MAX, f64::min), grams: job.grams(), seconds: 0.0 })
}
