//! How warm bodies get.
use crate::cells::{Cells, P, Skin, dot};
use crate::shape;
use crate::strength::{Faces, Near, No, Solid, Touch, inside, joints, spots, every};
use crate::system::{Bond, Film, Grip, Law, System};

/// What the air at a face does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Air {
    /// Nobody moves it: warm air rises by itself. `size` is about how high the body is, mm.
    Still { size: f64 },
    /// It blows, m/s. `size` is how far it goes along the body, mm.
    Blows { speed: f64, size: f64 },
    /// W/(m² K), known from elsewhere.
    Known(f64),
}
impl Air {
    /// W/(m² K) at this difference in temperature.
    pub fn takes(self, warmer: f64) -> f64 {
        match self {
            // the usual formula for upright walls in room air, laminar
            Air::Still { size } => 1.42 * (warmer.abs() / (size / 1000.0)).powf(0.25),
            // along a flat wall: laminar, and turbulent beyond half a million
            Air::Blows { speed, size } => { let (l, re) = (size / 1000.0, speed * size / 1000.0 / 1.6e-5); let nu = if re < 5e5 { 0.664 * re.sqrt() } else { 0.037 * re.powf(0.8) - 871.0 }; nu * 0.89 * 0.026 / l }
            Air::Known(h) => h,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// W, spread over faces.
    Face { on: Vec<Faces>, watt: f64 },
    /// W, made inside a whole body.
    Body { body: usize, watt: f64 },
    /// °C, kept there.
    Kept { on: Vec<Faces>, at: f64 },
    /// Air at °C, and how well the face radiates, 0 to 1.
    Cools { on: Vec<Faces>, air: Air, at: f64, shines: f64 },
}
pub struct Task<'t, 'a> { pub solids: &'t [Solid], pub cells: &'a [Cells], pub sources: &'t [Source], pub touches: &'t [Touch], /** How badly a joint leads heat, mm² K/W. */ pub joint: f64 }

pub struct Answer<'a> {
    system: System<'a, 1>,
    x: Vec<[f64; 1]>,
    /// For each source: W that go into the bodies there.
    pub into: Vec<f64>,
    pub rounds: usize,
}

const RAYS: f64 = 5.670374e-8;
const ZERO: f64 = 273.15;

pub fn solve<'a>(task: &Task<'_, 'a>, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer<'a>, No> {
    if task.solids.is_empty() || task.cells.iter().any(|c| c.elems.is_empty()) { return Err(No::Nothing); }
    let bodies = || task.cells.iter().zip(task.solids).map(|(c, s)| (c, Law::Heat { k: s.stuff.leads / 1000.0 })).collect::<Vec<_>>();
    let mut bonds: Vec<Bond> = vec![];
    let mut bond_of = vec![];
    // no air gets to where another body lies, but it does get to the rest of that face
    let near: Vec<Option<Near>> = (0..task.solids.len()).map(|b| task.touches.iter().any(|t| t.a == b || t.b == b).then(|| Near::new(&task.solids[b].skin))).collect();
    let covered = |body: u32, s: &crate::cells::Spot| task.touches.iter().filter_map(|t| if t.a == body as usize { Some(t.b) } else if t.b == body as usize { Some(t.a) } else { None }).filter_map(|o| near[o].as_ref()).any(|n| n.nearest(s.place, crate::NEAR).is_some_and(|(_, n, far)| far <= crate::NEAR && dot(n, s.normal) <= -0.7));
    // where air takes heat: which source it is, the temperature of the air
    let mut films: Vec<Film> = vec![];
    let mut film_of: Vec<(usize, f64)> = vec![];
    for (i, s) in task.sources.iter().enumerate() { match s {
        Source::Kept { on, at } => for s in spots(task.solids, task.cells, on) { bonds.push(Bond { a: s, b: None, grip: Grip::All, to: [*at, 0.0, 0.0], gap: 0.0, drags: 0.0 }); bond_of.push(i); },
        Source::Cools { on, at, .. } => for (body, spot) in every(task.solids, task.cells, on) { if covered(body, &spot) { continue; } films.push(Film { body, spot, air: 0.0 }); film_of.push((i, *at)); },
        _ => {}
    } }
    bonds.extend(joints(task.solids, task.cells, task.touches, task.joint));
    // every body needs a way to get rid of its heat
    let n = task.solids.len();
    let mut ok = vec![false; n];
    for b in &bonds { if b.b.is_none() { ok[b.a.0 as usize] = true; } }
    for f in &films { ok[f.body as usize] = true; }
    loop { let mut more = false; for b in &bonds { if let Some((o, _, _)) = &b.b { let (a, o) = (b.a.0 as usize, *o as usize); if ok[a] != ok[o] { (ok[a], ok[o]) = (true, true); more = true; } } } if !more { break; } }
    if let Some(body) = ok.iter().position(|o| !o) { return Err(No::Loose { body, slides: [0.0; 3], turns: [0.0; 3] }); }

    let mut system = System::<1>::new(bodies(), bonds, films);
    let mut fixed = vec![[0.0]; system.nodes];
    for s in task.sources { match s {
        Source::Face { on, watt } => { let l = every(task.solids, task.cells, on); let a: f64 = l.iter().map(|s| s.1.area).sum(); if a > 0.0 { for (b, s) in l { let b = &system.bodies[b as usize]; let f = shape::all(s.at).0; for k in 0..27 { fixed[b.start + b.cells.elems[s.elem as usize].node[k] as usize][0] += f[k] * s.area * watt / a; } } } }
        Source::Body { body, watt } => { let b = &system.bodies[*body]; let v = b.cells.volume(); inside(b.cells, |_, _, e, w, f, _| for k in 0..27 { fixed[b.start + e.node[k] as usize][0] += w * f[k] * watt / v; }); }
        _ => {}
    } }
    system.given(&mut fixed);
    let start = film_of.first().map_or(20.0, |f| f.1);
    let mut x = vec![[start]; system.nodes];
    let changes = task.sources.iter().any(|s| matches!(s, Source::Cools { air, shines, .. } if *shines > 0.0 || matches!(air, Air::Still { .. })));
    let mut rounds = 0;
    let mut warm: Vec<f64> = film_of.iter().map(|f| f.1 + 30.0).collect();
    let mut taken = vec![0.0; film_of.len()];
    let mut before = warm.clone();
    let turns = if changes { 20 } else { 1 };
    for turn in 0..turns {
        for (i, (s, air)) in film_of.iter().enumerate() {
            let Source::Cools { air: a, shines, .. } = &task.sources[*s] else { continue };
            // the straight line that touches the curve of what air and rays take at the present warmth
            let (t, o) = (warm[i].max(-200.0) + ZERO, air + ZERO);
            let h = a.takes(warm[i] - air);
            taken[i] = (h * (warm[i] - air) + shines * RAYS * (t.powi(4) - o.powi(4))) * 1e-6;
            system.films[i].air = (h * if matches!(a, Air::Still { .. }) { 1.25 } else { 1.0 } + 4.0 * shines * RAYS * t.powi(3)).max(if turns > 1 { 0.1 } else { 0.0 }) * 1e-6;
        }
        system.refresh();
        let mut b = fixed.clone();
        for (i, f) in system.films.iter().enumerate() { let push = f.air * warm[i] - taken[i]; let v = shape::all(f.spot.at).0; let body = &system.bodies[f.body as usize]; for k in 0..27 { b[body.start + body.cells.elems[f.spot.elem as usize].node[k] as usize][0] += v[k] * f.spot.area * push; } }
        let ready = system.ready(|_| [[1.0]]);
        let part = turn as f64 / turns as f64;
        let n = ready.solve(&system, &b, &mut x, 1e-8, 400, &mut |p| hear(part + p / turns as f64)).ok_or(No::Stopped)?;
        if n >= 400 { return Err(No::Unsure); }
        rounds += n;
        before.copy_from_slice(&warm);
        let mut off = 0f64;
        for (i, f) in system.films.iter().enumerate() { let t = system.at(&x, f.body, f.spot.elem, f.spot.at).0[0]; off = off.max((t - warm[i]).abs()); warm[i] = t; }
        if off < 0.02 { break; }
    }
    let mut into = vec![0.0; task.sources.len()];
    for (i, s) in task.sources.iter().enumerate() { if let Source::Face { watt, .. } | Source::Body { watt, .. } = s { into[i] = *watt; } }
    for (b, i) in system.bonds.iter().zip(&bond_of) { into[*i] -= system.taken(&x, b, 0.0)[0] * b.a.1.area; }
    for (k, (f, t)) in system.films.iter().zip(&warm).enumerate() { let i = film_of[k].0; into[i] -= f.spot.area * (taken[k] + f.air * (t - before[k])); }
    Ok(Answer { system, x, into, rounds })
}
impl Answer<'_> {
    /// °C at a place in an element.
    pub fn in_cell(&self, body: usize, elem: u32, at: P) -> f64 {
        let b = &self.system.bodies[body];
        let e = &b.cells.elems[elem as usize];
        let f = shape::all(at).0;
        (0..27).map(|k| f[k] * self.x[b.start + e.node[k] as usize][0]).sum()
    }
    /// °C at a place on the surface.
    pub fn at(&self, body: usize, p: P, normal: P) -> f64 { let (e, at) = self.system.bodies[body].cells.find(p, normal); self.in_cell(body, e, at) }
    /// W/mm² that go through a place, and where to.
    pub fn flow(&self, body: usize, p: P, normal: P) -> P {
        let b = &self.system.bodies[body];
        let (e, at) = b.cells.find(p, normal);
        let (_, g) = self.system.at(&self.x, body as u32, e, at);
        b.law.flow(&g)[0].map(|v| -v)
    }
}
/// Directions out of the material at the corners of a surface, each the mean of its triangles.
pub fn outwards(s: &Skin) -> Vec<P> {
    let mut n = vec![[0.0; 3]; s.pts.len()];
    for t in 0..s.tri.len() { let [a, b, c] = s.corners(t); let x = crate::cells::cross(crate::cells::sub(b, a), crate::cells::sub(c, a)); for i in s.tri[t] { for k in 0..3 { n[i as usize][k] += x[k]; } } }
    n.into_iter().map(|v| if dot(v, v) > 0.0 { crate::cells::unit(v) } else { v }).collect()
}
