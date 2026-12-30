//! How warm does it get?
use crate::{Answer, Drawn, Job, Lack, Place};
use app_doc::tables::Finish;
use app_doc::trial::Warmth;
use app_solve::heat::{self as solve, Air, Source, Task};
use app_solve::strength::Faces;

/// °C at which nothing pulls on itself: how warm it was when it was made and put together.
pub const ROOM: f64 = 20.0;
/// What a joint between two bodies lets through less than solid material, mm² K/W: clean metal, screwed together, no paste.
const JOINT: f64 = 50.0;

#[derive(Clone, Debug)]
pub struct Warmed {
    pub most: (Place, f64), pub least: (Place, f64),
    /// W that go in at each warmth, by its number: what a kept temperature needs is less than nothing if it cools.
    pub into: Vec<(u32, f64)>,
    /// W that the air takes, rays included.
    pub air: f64,
    /// Seconds until most of it, 95 %, is reached. Only known if the heat has a number and leaves through the air.
    pub until: Option<f64>,
    /// The body that is closest to getting weak: which one, how warm it is at most, and from where on it does.
    pub weak: (usize, f64, f64),
}

/// The sources, and whose they are; the last one is the air.
fn sources(job: &Job) -> (Vec<Source>, Vec<u32>) {
    let t = &job.ask.trial;
    let (mut l, mut of) = (vec![], vec![]);
    let mut closed: Vec<Faces> = vec![];
    for w in &t.warms {
        let on = job.on(&w.faces);
        closed.extend(on.iter().cloned());
        match w.kind { Warmth::Heats => l.push(Source::Face { on, watt: w.size }), Warmth::Kept => l.push(Source::Kept { on, at: w.size }), Warmth::Covered => continue }
        of.push(w.id);
    }
    let shut = |b: usize, f: u32| closed.iter().any(|c| c.body == b && c.faces.contains(&f));
    let (lo, hi) = job.solids.iter().map(|s| s.skin.bounds()).fold(([f64::MAX; 3], [f64::MIN; 3]), |a, b| (std::array::from_fn(|c| a.0[c].min(b.0[c])), std::array::from_fn(|c| a.1[c].max(b.1[c]))));
    let air = if t.wind > 0.0 { Air::Blows { speed: t.wind, size: (hi[0] - lo[0]).max(hi[1] - lo[1]).max(5.0) } } else { Air::Still { size: (hi[2] - lo[2]).max(10.0) } };
    for (b, s) in job.solids.iter().enumerate() {
        let mut faces: Vec<u32> = s.skin.face.iter().copied().filter(|f| !shut(b, *f)).collect();
        faces.sort_unstable();
        faces.dedup();
        let shines = if t.dull { 0.85 } else { match job.ask.bodies[job.which[b]].material.finish { Finish::Aluminium => 0.1, Finish::Steel => 0.3, Finish::White | Finish::Graphite | Finish::Green => 0.9 } };
        if !faces.is_empty() { l.push(Source::Cools { on: vec![Faces { body: b, faces }], air, at: t.air, shines }); of.push(0); }
    }
    (l, of)
}
pub fn warmth<'a>(job: &'a Job, hear: &mut dyn FnMut(f64) -> bool) -> Result<solve::Answer<'a>, Lack> {
    solve::solve(&Task { solids: &job.solids, cells: &job.cells, sources: &sources(job).0, touches: &job.touches, joint: JOINT }, hear).map_err(|n| job.lack(n))
}
/// What is worth telling, and the pictures with °C as values.
pub fn told(job: &Job, a: &solve::Answer) -> (Warmed, Vec<Drawn>) {
    let drawn: Vec<Drawn> = job.which.iter().enumerate().map(|(i, b)| Drawn::new(&job.ask.bodies[*b].mesh, job.size * 0.7, |p, n| (a.at(i, p, n), [0.0; 3]))).collect();
    let none = Place { body: 0, at: [0.0; 3], out: [0.0; 3], face: 0 };
    let (mut most, mut least, mut weak) = ((none, f64::MIN), (none, f64::MAX), (0, 0.0, 0.0));
    // joules for one degree, and the mean warmth
    let (mut stores, mut mean) = (0.0, 0.0);
    for (i, (d, b)) in drawn.iter().zip(&job.which).enumerate() {
        let (mut top, mut sum) = (f64::MIN, 0.0);
        for (c, v) in d.mesh.v.iter().zip(&d.bent.v) {
            let t = v[0] as f64;
            let place = || Place { body: *b, at: [c[0] as f64, c[1] as f64, c[2] as f64], out: [c[3] as f64, c[4] as f64, c[5] as f64], face: c[6].to_bits() };
            if t > most.1 { most = (place(), t); }
            if t < least.1 { least = (place(), t); }
            top = top.max(t);
            sum += t;
        }
        let m = job.ask.bodies[*b].material;
        if i == 0 || top - m.softens > weak.1 - weak.2 { weak = (*b, top, m.softens); }
        let j = job.solids[i].skin.volume().abs() / 1000.0 * m.density * m.stores;
        stores += j;
        mean += j * sum / d.bent.v.len().max(1) as f64;
    }
    mean /= f64::max(stores, 1e-12);
    let of = sources(job).1;
    let mut into: Vec<(u32, f64)> = vec![];
    let mut air = 0.0;
    for (id, w) in of.iter().zip(&a.into) { if *id == 0 { air -= w; } else { into.push((*id, *w)); } }
    let t = &job.ask.trial;
    let only_heats = t.warms.iter().all(|w| w.kind != Warmth::Kept);
    let watt: f64 = into.iter().map(|w| w.1).sum();
    let until = (only_heats && watt > 0.0).then(|| 3.0 * stores * (mean - t.air).max(0.0) / watt);
    (Warmed { most, least, into, air, until, weak }, drawn)
}
pub fn answer(job: &Job, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
    let a = warmth(job, hear)?;
    let (w, drawn) = told(job, &a);
    Ok(Answer { rough: job.rough, key: job.ask.key(), drawn: job.all(drawn), strain: None, warmed: Some(w), cells: job.count(), size: job.size, grams: job.grams(), seconds: 0.0 })
}
