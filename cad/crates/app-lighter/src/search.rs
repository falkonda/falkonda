//! Looks for the lightest part that still holds: takes away more and more, builds the part each time, and asks the page Strength and heat.
use ecad_say::{Said, say};
use crate::grow::{Grow, Shape, Way};
use crate::plan::Plan;
use crate::{No, Wish, steps};
use app_doc::Part;
use app_doc::tables::material;
use app_doc::trial::{Asks, Finely, Trial};
use app_engine::{Engine, Is, Order, fine_for};
use app_trial::{Answer, Ask, Body, Round};
use kern_occt::show::{ShownFace, Sits};
use std::sync::Arc;

/// How far it is.
pub struct Told<'a> { pub say: &'a Said, pub share: f64 }

/// A lighter part.
#[derive(Clone)]
pub struct Offer {
    pub part: Part,
    /// The steps that make it lighter, the last ones of the part.
    pub steps: Vec<u32>,
    pub grams: f64,
    /// How many times over it holds in the hardest load case, and how far it moves at most, mm.
    pub holds: f64, pub moves: f64,
    /// At how many times the load something thin buckles.
    pub buckles: f64,
    /// For each load case what the page Strength and heat says.
    pub answers: Vec<Arc<Answer>>,
    /// How much of what could go was kept.
    pub share: f64,
}
/// All that was found, the lightest first, and what it began with.
pub struct Found { pub was: Offer, pub offers: Vec<Offer>, pub wall: f64, pub corner: f64, pub walls: usize, /** It holds with the least that could be made: more could go only with thinner bars. */ pub least: bool }

/// The one body of a part, as the question needs it.
fn body_of(engine: &Engine, part: &Part) -> Result<(Body, Vec<ShownFace>), No> {
    let b = engine.build(part, &Order::default()).ok_or(No::Stopped)?;
    if let Some(s) = b.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some(f.why.clone()) } else { None }) { return Err(No::Broken(s)); }
    let l: Vec<_> = b.bodies.iter().filter(|s| !part.look(s.id).hide && !s.body.sheet).collect();
    let s = match l[..] { [] => return Err(No::Nothing), [s] => s, _ => return Err(No::Many) };
    let size = s.body.bounds().map_or(100.0, |b| b.size().norm());
    let seen = engine.seen(s, fine_for(size)).map_err(|e| No::Broken(Said::known(e.to_string())))?;
    let p = |v: kern_math::Vec3| [v.x, v.y, v.z];
    let rounds = seen.faces.iter().map(|f| if let Sits::Cylinder { o, axis, r } = f.sits { Some(Round { o: p(o), axis: p(axis), r, hollow: f.hollow }) } else { None }).collect();
    Ok((Body { comp: 0, id: s.id, stock: None, mesh: seen.mesh.clone(), faces: s.faces.to_vec(), rounds, material: material(part.material_of(s.id)) }, seen.faces.clone()))
}
/// One question for each load case.
fn asks(t: &Trial, body: &Body, finely: Finely) -> Vec<Ask> {
    t.cases.iter().map(|c| Ask { bodies: vec![body.clone()], trial: Trial { now: c.id, asks: Asks::Strength, finely, ..t.clone() }, moves: vec![], boards: vec![] }).collect()
}

/// A real wall is never quite straight, so it has to stand this many times the load before it buckles. The page says so, too.
const STRAIGHT: f64 = 3.0;

struct Search<'a> { engine: &'a Engine, part: &'a Part, wish: &'a Wish, hear: &'a mut dyn FnMut(Told) -> bool, done: f64 }
impl Search<'_> {
    fn tell(&mut self, say: &Said, more: f64) -> Result<(), No> { if (self.hear)(Told { say, share: (self.done + more).min(0.99) }) { Ok(()) } else { Err(No::Stopped) } }
    /// What the page Strength and heat says about a part.
    fn ask(&mut self, part: Part, steps: Vec<u32>, share: f64, finely: Finely, say: &Said, much: f64) -> Result<Offer, No> {
        let clock = std::time::Instant::now();
        let (body, _) = body_of(self.engine, &part)?;
        let built = clock.elapsed().as_secs_f64();
        let l = asks(&part.trial, &body, finely);
        let (mut holds, mut buckles, mut moves, mut answers) = (f64::INFINITY, f64::INFINITY, 0.0f64, vec![]);
        for (i, q) in l.iter().enumerate() {
            let (from, k) = (self.done + much * i as f64 / l.len() as f64, much / l.len() as f64);
            let a = q.answer(false, &mut |p| (self.hear)(Told { say, share: (from + p * k).min(0.99) })).map_err(|e| if e == app_trial::Lack::Stopped { No::Stopped } else { No::Lacks(e) })?;
            if let Some(s) = &a.strain {
                moves = moves.max(s.far.1 * q.times());
                if let Some(g) = &s.gives { buckles = buckles.min(g.times / q.times()); }
                // whatever comes first: it breaks, it buckles, or it cracks after a while
                holds = holds.min(s.holds / q.times()).min(buckles).min(q.life(&a).map_or(f64::INFINITY, |l| l.room));
            }
            answers.push(Arc::new(a));
        }
        note!(ecad_say::plain!("    built in {built:.1} s, checked in {:.1} s, {} triangles, {} cells", clock.elapsed().as_secs_f64() - built, body.mesh.tri.len(), answers.first().map_or(0, |a| a.cells)));
        self.done += much;
        Ok(Offer { grams: answers.first().map_or(0.0, |a| a.grams), part, steps, holds, moves, buckles, answers, share })
    }
    /// How much better it is than it has to be. Less than 1: it is not good enough.
    fn over(&self, o: &Offer) -> f64 { (o.holds / self.wish.want).min(o.buckles / self.wish.want.max(STRAIGHT)).min(self.wish.most.map_or(f64::INFINITY, |m| m / o.moves.max(1e-12))) }
    fn made(&mut self, plan: &Plan, grow: &mut Grow, share: f64, from: Option<&Shape>, finely: Finely, much: f64) -> Result<Option<(Offer, Shape)>, No> {
        let from_here = self.done;
        let shape = grow.run(share, from, &mut |p, _| (self.hear)(Told { say: &say!("Taking away what carries little"), share: (from_here + p * much * 0.6).min(0.99) })).ok_or(No::Stopped)?;
        self.done += much * 0.6;
        self.tell(&say!("Drawing the pockets"), 0.0)?;
        let l: Vec<_> = plan.walls.iter().enumerate().map(|(f, w)| (w.clone(), plan.outlines(f, &shape.soft[f], &grow.planes))).collect();
        let mut part = self.part.clone();
        let steps = steps::put(&mut part, &l);
        if steps.is_empty() { self.done += much * 0.4; return Ok(None); }
        match self.ask(part, steps, share, finely, &say!("Checking whether it holds"), much * 0.4) {
            Ok(o) => Ok(Some((o, shape))),
            Err(No::Stopped) => Err(No::Stopped),
            // fell apart, or the kernel could not cut it: another share gives another shape
            Err(e) => { note!(ecad_say::plain!("share {share}: {e:?}")); self.done = from_here + much; Ok(None) }
        }
    }
}

/// Looks for the lightest part that does what is wanted, and for two between it and the part as it is.
pub fn lighter(engine: &Engine, part: &Part, wish: &Wish, hear: &mut dyn FnMut(Told) -> bool) -> Result<Found, No> {
    let t = &part.trial;
    let clock = std::time::Instant::now();
    let mut s = Search { engine, part, wish, hear, done: 0.0 };
    s.tell(&say!("Looking at the part"), 0.0)?;
    let (body, seen) = body_of(engine, part)?;
    let list = asks(t, &body, Finely::Quick);
    for q in &list { if let Some(l) = q.lacks() { return Err(No::Lacks(l)); } }
    if list.is_empty() { return Err(No::Lacks(app_trial::Lack::NoLoad)); }
    let was = s.ask(part.clone(), vec![], 1.0, t.finely, &say!("Checking the part as it is"), 0.06)?;
    if s.over(&was) < 1.0 { return Err(if was.holds >= wish.want && was.buckles < STRAIGHT { No::Thin(was.buckles) } else { No::Weak(was.holds) }); }
    let fine = Plan::new(&list, &seen, wish, 30_000.0)?;
    // how much has to stay is looked for on a coarser grid, and only the answers are worked out finely
    let plan = Plan::new(&list, &seen, &Wish { wall: Some(fine.wall), corner: Some(fine.corner), ..wish.clone() }, 10_000.0).ok().filter(|p| p.walls.len() == fine.walls.len() && p.walls.iter().zip(&fine.walls).all(|(a, b)| a.axis == b.axis && (a.lo - b.lo).abs() + (a.hi - b.hi).abs() < 1e-6));
    let mut close = Grow::new(fine.set.clone(), Way::default());
    let coarse = plan.is_some();
    let plan = match plan { Some(p) => p, None => Plan::new(&list, &seen, wish, 30_000.0)? };
    note!(ecad_say::plain!("{:.1} s: holds {:.2}, {:.1} g", clock.elapsed().as_secs_f64(), was.holds, was.grams)); fine.tell();
    note!(ecad_say::plain!("{:.1} s: planned", clock.elapsed().as_secs_f64()));
    let mut grow = Grow::new(plan.set.clone(), Way::default());
    note!(ecad_say::plain!("  alike across {:?}", grow.planes));
    // the stress grows a little faster than the material goes
    let (mut slope, mut share) = (1.3, (s.over(&was).powf(-1.0 / 1.3) * 1.3).clamp(0.25, 0.6));
    let (mut good, mut bad): (Option<(Offer, Shape)>, f64) = (None, 0.0);
    let (mut last, mut known): (Option<(f64, f64)>, bool) = (None, false);
    let mut from: Option<Shape> = None;
    const LEAST: f64 = 0.08;
    for round in 0..7 {
        let got = s.made(&plan, &mut grow, share, from.as_ref(), Finely::Quick, 0.1)?;
        let over = got.as_ref().map(|g| s.over(&g.0));
        note!(ecad_say::plain!("{:.1} s: round {round}, share {share:.3}: {:?}, {:?} g", clock.elapsed().as_secs_f64(), over, got.as_ref().map(|g| g.0.grams)));
        if let (Some(v), Some((x, w))) = (over, last) && (share / x).ln().abs() > 0.03 { slope = ((v / w).ln() / (share / x).ln()).clamp(0.6, 4.0); known = true; }
        if let Some(v) = over { last = Some((share, v)); }
        match (got, over) {
            (Some(g), Some(v)) if v >= 1.0 => { from = Some(g.1.clone()); if good.as_ref().is_none_or(|b| g.0.grams < b.0.grams) { good = Some(g); } if v < 1.06 && (bad > 0.0 || known && slope > 0.9) { break; } }
            (g, _) => { bad = bad.max(share); if let Some(g) = g { from = Some(g.1); } }
        }
        let top = good.as_ref().map_or(1.0, |g| g.0.share);
        if top <= LEAST || top - bad < 0.01 + 0.06 * top { break; }
        let guess = last.map_or(share * 1.5, |(x, v)| x * (1.03 / v).powf(1.0 / slope));
        // between what is too little and what is enough
        let (lo, hi) = (bad.max(LEAST * 0.999), top);
        let (a, b) = (lo + (hi - lo) * 0.12, hi - (hi - lo) * 0.08);
        share = if bad == 0.0 && good.is_some() { // where one place decides, less material may hold just as well: that shows only further down
            guess.min(hi * 0.7).max(LEAST) } else { guess.clamp(a, b) };
        if share > 0.93 { break; }
    }
    let Some(mut best) = good else { return Err(No::Needed) };
    s.done = s.done.max(0.7);
    // now as finely as the page does; if it holds a little less than it seemed, a little more stays
    if coarse && let Some(g) = { let s0 = close.taken(&grow, &best.1); s.made(&fine, &mut close, best.0.share, Some(&s0), Finely::Quick, 0.05)? } && (g.0.grams < best.0.grams || s.over(&best.0) < 1.0) { best = g; }
    let (mut best, mut shape) = best;
    let mut offers = vec![];
    for _ in 0..4 {
        let o = if t.finely == Finely::Quick { best.clone() } else { s.ask(best.part.clone(), best.steps.clone(), best.share, t.finely, &say!("Checking it closely"), 0.03)? };
        let v = s.over(&o);
        note!(ecad_say::plain!("{:.1} s: closely, share {:.3}: {v:.3}, {:.1} g", clock.elapsed().as_secs_f64(), o.share, o.grams));
        if v >= 1.0 { offers.push(o); break; }
        let more = (best.share * (1.04 / v).powf(1.0 / slope.max(1.0))).max(best.share + 0.015).min(0.95);
        if shape.chosen.iter().map(Vec::len).ne(close.columns_of()) { shape = close.taken(&grow, &shape); }
        shape.close = true;
        match s.made(&fine, &mut close, more, Some(&shape), Finely::Quick, 0.03)? { Some(g) => (best, shape) = g, None => best.share = more }
    }
    // stronger than it has to be: the same bars, only thinner. From the start a smaller share finds others, which often are worse
    for _ in 0..4 {
        let Some(light) = offers.first() else { break };
        let v = s.over(light);
        if v < 1.12 || light.share <= LEAST * 1.01 { break; }
        if shape.chosen.iter().map(Vec::len).ne(close.columns_of()) { shape = close.taken(&grow, &shape); }
        shape.close = true;
        let less = (light.share * (1.04 / v).powf(1.0 / slope.max(1.0))).max(light.share * 0.7).max(LEAST);
        let Some((o, q)) = s.made(&fine, &mut close, less, Some(&shape), t.finely, 0.03)? else { break };
        note!(ecad_say::plain!("{:.1} s: thinner, share {less:.3}: {:.3}, {:.1} g", clock.elapsed().as_secs_f64(), s.over(&o), o.grams));
        if s.over(&o) < 1.0 || o.grams >= light.grams { break; }
        (offers[0], shape) = (o, q);
    }
    let Some(light) = offers.first() else { return Err(No::Needed) };
    let (low, least) = (light.share, light.share <= LEAST * 1.01);
    for k in [0.3, 0.6] {
        let share = low + (1.0 - low) * k;
        let seed = if coarse { grow.run(share, None, &mut |_, _| true).map(|g| close.taken(&grow, &g)) } else { None };
        if let Some((o, _)) = s.made(&fine, &mut close, share, seed.as_ref(), t.finely, 0.08)? {
            note!(ecad_say::plain!("{:.1} s: also {share:.3}: holds {:.2}, {:.1} g", clock.elapsed().as_secs_f64(), o.holds, o.grams));
            // one that is heavier and no better is no offer
            if offers.iter().all(|q: &Offer| o.grams > q.grams * 1.02 && (o.holds > q.holds * 1.02 || o.moves < q.moves * 0.98)) && o.grams < was.grams * 0.98 && s.over(&o) >= 1.0 { offers.push(o); }
        }
    }
    offers.retain(|o| o.grams < was.grams * 0.995);
    if offers.is_empty() { return Err(No::Needed); }
    Ok(Found { was, offers, wall: fine.wall, corner: fine.corner, walls: fine.walls.len(), least })
}

/// Only the shape with this share of the material, without asking whether it holds.
pub fn once(engine: &Engine, part: &Part, wish: &Wish, share: f64) -> Result<Part, No> {
    let (body, seen) = body_of(engine, part)?;
    let plan = Plan::new(&asks(&part.trial, &body, Finely::Quick), &seen, wish, std::env::var("CELLS").ok().and_then(|c| c.parse().ok()).unwrap_or(30_000.0))?;
    plan.tell();
    let mut grow = Grow::new(plan.set.clone(), Way::default());
    let shape = grow.run(share, None, &mut |_, _| true).ok_or(No::Stopped)?;
    let mut out = part.clone();
    steps::put(&mut out, &plan.walls.iter().enumerate().map(|(f, w)| (w.clone(), plan.outlines(f, &shape.soft[f], &grow.planes))).collect::<Vec<_>>());
    Ok(out)
}
