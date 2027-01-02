//! What bodies do where they lie on each other, found by itself: screws and what they press together, bearings, and pairs that count as glued.
//!
//! A screw is not taken as it is drawn. Its thread overlaps its hole there, and nobody wants to pay for the cells of a thread. It becomes a
//! turned body with a head and a shank as strong as its thread, glued where it is screwed in, and it is tightened before anything else pushes.
use crate::{Ask, Body, Round, add, len};
use app_doc::trial::{Class, How, Who};
use app_solve::cells::{P, Skin, cross, dot, sub, unit};
use app_solve::meet::{Between, Round as True, Screw};
use app_solve::strength::{Near, Solid, Touch};

/// A standard part, as far as it is taken for something simpler. `o` is where it touches, `z` looks out of the material there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stock {
    /// Under its head; the shank goes against `z`. `wide` and `high` are of the head, `cone`: it is sunk, and `o` lies on top of it.
    Screw { o: P, z: P, d: f64, pitch: f64, len: f64, wide: f64, high: f64, cone: bool },
    /// A bearing counts as one ring: bore, outside, width, from `o` along `z`.
    Bearing { o: P, z: P, d: f64, w: f64, b: f64 },
    /// Nobody drew it, but a joint needs it: see [`pin`]. It carries, and is not judged itself.
    Pin,
}
/// The pin that two parts need to turn on each other, where both have a hole on the line of their joint and nothing goes through. It belongs
/// to the first of them, and `id` tells it from other bodies there.
pub fn pin(bodies: &[Body], a: &[usize], b: &[usize], o: P, z: P, id: u32) -> Option<Body> {
    let z = unit(z);
    let all = |l: &[usize]| -> Vec<(f64, f64, f64)> { l.iter().flat_map(|i| (0..bodies[*i].rounds.len()).filter_map(|f| along(&bodies[*i], f, o, z)).filter(|q| q.2.hollow).map(|q| (q.0, q.1, q.2.r))).collect() };
    let (mut x, y) = (all(a), all(b));
    if x.is_empty() || y.is_empty() { return None; }
    x.extend(y);
    // a hole that gets wider for a head or a bearing counts where it is narrow
    let small = x.iter().map(|q| q.2).fold(f64::MAX, f64::min);
    x.retain(|q| q.2 < 1.5 * small);
    x.sort_by(|p, q| p.0.total_cmp(&q.0));
    if x.windows(2).any(|w| w[1].0 < w[0].1 - 0.05) { return None; }
    let (lo, hi) = (x[0].0, x[x.len() - 1].1);
    // something is in there already
    if bodies.iter().any(|q| (0..q.rounds.len()).filter_map(|f| along(q, f, o, z)).any(|q| !q.2.hollow && q.2.r > 0.5 * small && q.2.r < 1.5 * small + 0.1 && q.0 < hi && q.1 > lo)) { return None; }
    let mut line = vec![([0.0, lo], 0)];
    let mut rounds = vec![None];
    for (k, q) in x.iter().enumerate() {
        rounds.push(Some(Round { o, axis: z, r: q.2, hollow: false }));
        line.push(([q.2, q.0], rounds.len() as u32 - 1));
        rounds.push(None);
        line.push(([q.2, q.1], rounds.len() as u32 - 1));
        // between two holes it is as thin as the thinner one
        if let Some(n) = x.get(k + 1).filter(|n| n.0 - q.1 > 0.05) { let r = q.2.min(n.2); if q.2 > r + 1e-9 { line.push(([r, q.1], rounds.len() as u32 - 1)); } if n.2 > r + 1e-9 { line.push(([r, n.0], rounds.len() as u32 - 1)); } }
    }
    line.push(([0.0, hi], rounds.len() as u32 - 1));
    let s = turned(o, z, &line);
    let mut v = vec![];
    for t in 0..s.tri.len() { let [a, b, c] = s.corners(t); let n = unit(cross(sub(b, a), sub(c, a))); for p in [a, b, c] { v.push([p[0] as f32, p[1] as f32, p[2] as f32, n[0] as f32, n[1] as f32, n[2] as f32, f32::from_bits(s.face[t])]); } }
    let mut m = app_stage::Mesh::bare(v, (0..s.tri.len() as u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect(), rounds.len(), vec![]);
    // the same pin is the same question
    m.id = { use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); for c in &m.v { for q in c { q.to_bits().hash(&mut h); } } h.finish() | 1 << 63 };
    let first = &bodies[a[0]];
    Some(Body { comp: first.comp, id: app_doc::Body { step: id, piece: 0 }, stock: Some(Stock::Pin), mesh: std::sync::Arc::new(m), faces: vec![], rounds, material: app_doc::tables::material("steel") })
}
/// Why two bodies are taken as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why { /** Somebody said so. */ Said, /** Bodies of one part. */ One, /** A screw presses them together. */ Screwed, /** A joint lets them move. */ Moves, /** Nothing is known about them. */ Unknown }

/// Two bodies that touch, by their number in the question, and what they do there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub a: usize, pub b: usize, pub how: How, pub why: Why,
    /// N that press them together, N that friction holds and could hold, under the load.
    pub presses: f64, pub holds: f64, pub could: f64,
    /// mm² that touch then, and before.
    pub area: f64, pub before: f64,
    /// mm by which they slid or opened at most.
    pub slid: f64, pub opened: f64,
    /// Friction can't hold them any more.
    pub slips: bool,
}
/// What limits how tight a screw is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit { Screw, Head, Thread }
/// A screw and what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolt {
    pub body: usize, pub d: f64, pub class: Class, /** mm² of its thread that carry. */ pub area: f64,
    /// N: how tight it is, what it pulls under the load, and from where on it stays longer.
    pub tight: f64, pub pulls: f64, pub stands: f64,
    pub limit: Limit,
    /// N/mm² along the shank, at most, that the load adds to the pull of tightening, bending included.
    pub sways: f64,
    /// It has a nut or a thread to hold in; it has a part to press on, thick enough that it can be tightened.
    pub held: bool, pub grips: bool,
}

/// N/mm² until a screw stays longer.
pub fn stands(c: Class) -> f64 { match c { Class::C88 => 640.0, Class::C109 => 940.0, Class::C129 => 1100.0, Class::A70 => 450.0 } }
/// Share of that which a workshop tightens it to.
const TIGHT: f64 = 0.7;

/// A turned body: the corners of half its cut, and the face that begins at each. Corners in the axis have the radius 0.
fn turned(o: P, z: P, line: &[([f64; 2], u32)]) -> Skin {
    let x = unit(cross(z, if z[0].abs() < 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let y = cross(z, x);
    let n = 48u32;
    let mut s = Skin { pts: vec![], tri: vec![], face: vec![] };
    for ([r, h], _) in line { for i in 0..n { let a = f64::from(i) * std::f64::consts::TAU / f64::from(n); s.pts.push(add(add(add(o, x, r * a.cos()), y, r * a.sin()), z, *h)); } }
    let m = line.len() as u32;
    // rings are closed: after the last corner comes the first again
    for k in 0..m { let l = (k + 1) % m; let (p, q) = (line[k as usize], line[l as usize]);
        if p.0[0] == 0.0 && q.0[0] == 0.0 { continue; }
        for i in 0..n { let j = (i + 1) % n; let (a, b, c, d) = (k * n + i, k * n + j, l * n + j, l * n + i);
            if p.0[0] > 0.0 { s.tri.push([a, b, c]); s.face.push(p.1); }
            if q.0[0] > 0.0 { s.tri.push([a, c, d]); s.face.push(p.1); }
        }
    }
    if s.volume() < 0.0 { for t in &mut s.tri { t.swap(1, 2); } }
    s
}

/// Where a round face lies along an axis, if it goes around just that one.
fn along(b: &Body, face: usize, o: P, z: P) -> Option<(f64, f64, Round)> {
    let r = b.rounds.get(face).copied().flatten()?;
    let d = sub(r.o, o);
    if len(cross(r.axis, z)) > 2e-3 || len(add(d, z, -dot(d, z))) > 0.1 { return None; }
    let m = &b.mesh;
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for t in (0..m.tri.len()).filter(|t| m.face_of(*t) as usize == face) { for i in m.tri[t] { let v = m.v[i as usize]; let h = dot(sub([v[0] as f64, v[1] as f64, v[2] as f64], o), z); (lo, hi) = (lo.min(h), hi.max(h)); } }
    (hi > lo).then_some((lo, hi, r))
}

/// A touching place before the bodies are cut into cells.
pub(crate) struct Meets { pub a: usize, pub b: usize, pub on: Vec<u32>, pub back: Vec<u32>, pub how: Between, pub rounds: Option<(True, True)>, pub reach: f64, /** Which pair of the answer. */ pub pair: Option<usize> }
#[derive(Clone, Copy, Debug)]
pub(crate) struct Beside { o: P, z: P, far: f64, from: f64, to: f64 }
impl Beside { pub fn has(&self, p: P) -> bool { let d = sub(p, self.o); let h = dot(d, self.z); h > self.from && h < self.to && len(add(d, self.z, -h)) < self.far } }
#[derive(Default)]
pub(crate) struct Joined
 { pub skins: Vec<Option<Skin>>, pub meets: Vec<Meets>, pub pairs: Vec<Pair>, pub bolts: Vec<Bolt>, pub screws: Vec<Screw>, /** Around each screw, from its axis `far` mm out and as long as it is, no stress counts: there its head presses, which is judged by itself, and the thread is only thought. */ pub beside: Vec<Beside>, /** Bodies that are not taken as drawn. */ pub plain: Vec<bool>, /** Screws that hold nothing. */ pub idle: Vec<bool> }
impl Joined { pub fn gone(&self, b: usize) -> bool { self.idle[b] } }

/// Looks at all bodies of a question. `skins` are as they are drawn.
pub(crate) fn join(ask: &Ask, skins: &[Skin]) -> Joined {
    let t = &ask.trial;
    let n = ask.bodies.len();
    let mut j = Joined { skins: vec![None; n], plain: vec![false; n], ..Joined::default() };
    let who = |i: usize| -> Who { (ask.bodies[i].comp, ask.bodies[i].id) };
    // threads first: bodies on the line of a screw
    let mut clamped: Vec<(usize, usize)> = vec![];
    let mut gone = vec![false; n];
    for (i, b) in ask.bodies.iter().enumerate() {
        match b.stock {
            Some(Stock::Pin) => j.plain[i] = true,
            Some(Stock::Bearing { o, z, d, w, b }) => { j.skins[i] = Some(turned(o, z, &[([d / 2.0, 0.0], 0), ([w / 2.0, 0.0], 1), ([w / 2.0, b], 2), ([d / 2.0, b], 3)])); j.plain[i] = true; }
            Some(Stock::Screw { o, z, d, pitch, len: long, wide, high, cone }) => {
                j.plain[i] = true;
                let core = d - 0.938_194 * pitch;
                let area = std::f64::consts::FRAC_PI_4 * core * core;
                let class = t.class.unwrap_or(if b.material.group == app_doc::materials::Group::Stainless { Class::A70 } else { Class::C88 });
                let (mut holds, mut line, mut clear) = (vec![], vec![], d * 1.1);
                for (k, q) in ask.bodies.iter().enumerate().filter(|(k, q)| *k != i && !matches!(q.stock, Some(Stock::Screw { .. }))) {
                    for f in 0..q.rounds.len() {
                        let Some((lo, hi, r)) = along(q, f, o, z) else { continue };
                        if !r.hollow || hi < -long || lo > high { continue; }
                        // what it is screwed into is narrower than the screw is wide
                        if r.r <= d / 2.0 + 0.01 && r.r > 0.3 * d { let (lo, hi) = (lo.max(-long), hi.min(0.0)); if hi - lo > 0.3 * pitch { holds.push((k, f as u32, lo, hi)); } }
                        else if r.r < 0.8 * d { line.push(k); if hi > -0.1 * d { clear = 2.0 * r.r; } }
                    }
                }
                let begins = holds.iter().map(|h| h.3).fold(f64::MIN, f64::max);
                let ends = holds.iter().map(|h| h.2).fold(f64::MAX, f64::min);
                for h in &holds { line.push(h.0); }
                line.sort_unstable();
                line.dedup();
                let held = !holds.is_empty();
                // a head that is sunk begins below `o`
                let (rs, rw) = (core / 2.0, wide / 2.0);
                let neck = if cone { (rw - d / 2.0).max(0.1 * d) } else { 0.0 };
                let free = if held { -begins - neck } else { 0.0 };
                let grips = held && free > 0.3 * d;
                let mut bolt = Bolt { body: i, d, class, area, tight: 0.0, pulls: 0.0, sways: 0.0, stands: stands(class) * area, limit: Limit::Screw, held, grips };
                if !held { gone[i] = true; j.bolts.push(bolt); continue; }
                let thread = -begins.min(-neck);
                let mut shape = if cone { vec![([0.0, 0.0], 0), ([rw, 0.0], 2), ([rs, -neck], 3)] } else { vec![([0.0, high], 0), ([rw, high], 1), ([rw, 0.0], 2), ([rs, 0.0], 3)] };
                if thread - neck > 1e-6 { shape.push(([rs, -thread], 4)); } else if let Some(l) = shape.last_mut() { l.1 = 4; }
                let end = (-ends).max(thread + 0.2 * d);
                shape.push(([rs, -end], 5));
                if long - end > 0.05 * d { shape.push(([rs, -long], 6)); shape.push(([0.0, -long], 6)); } else { shape.push(([0.0, -end], 5)); }
                let skin = turned(o, z, &shape);
                // what the head lies on
                let mut under: Vec<(usize, Vec<u32>)> = vec![];
                for (k, q) in skins.iter().enumerate().filter(|(k, _)| *k != i && !matches!(ask.bodies[*k].stock, Some(Stock::Screw { .. }))) {
                    let on = faces_near(&skin, q, if cone { 0.3 } else { app_solve::NEAR });
                    if on.contains(&2) { under.push((k, faces_near(q, &skin, if cone { 0.3 } else { app_solve::NEAR }))); }
                }
                let mut force = TIGHT * bolt.stands;
                let rings = std::f64::consts::FRAC_PI_4 * (wide * wide - clear * clear).max(0.1 * wide * wide);
                for (k, _) in &under { let most = 0.9 * ask.bodies[*k].material.yields * rings; if most < force { (force, bolt.limit) = (most, Limit::Head); } }
                // what the thread in the part stands before it is torn out, with something left
                let torn: f64 = holds.iter().map(|h| 0.6 * 0.58 * ask.bodies[h.0].material.yields * std::f64::consts::PI * d * 0.75 * (h.3 - h.2)).sum();
                if torn < force { (force, bolt.limit) = (torn, Limit::Thread); }
                if grips && !under.is_empty() { j.screws.push(Screw { body: i, o, z, from: -thread + 0.08 * free, to: -neck - 0.08 * free, force: force * t.tight / 100.0 }); } else { bolt.grips = false; }
                // only what is really pressed together is left to friction
                if bolt.grips { for (p, a) in line.iter().enumerate() { for b in &line[p + 1..] { clamped.push((*a, *b)); } } }
                for (k, back) in under { clamped.push((k, i)); j.meets.push(Meets { a: i, b: k, on: vec![2], back, how: Between::Rubs { grips: t.grip, tight: false }, rounds: None, reach: if cone { 0.3 } else { app_solve::NEAR }, pair: None }); }
                let mut by: Vec<(usize, Vec<u32>)> = vec![];
                for h in &holds { match by.iter_mut().find(|b| b.0 == h.0) { Some(b) => b.1.push(h.1), None => by.push((h.0, vec![h.1])) } }
                for (k, back) in by { j.meets
.push(Meets { a: i, b: k, on: vec![4], back, how: Between::Glued, rounds: None, reach: 0.25 * d, pair: None }); }
                j.beside.push(Beside { o, z, far: rw + 0.15 * d, from: -end - 0.5 * d, to: 0.3 * d });
                j.skins[i] = Some(skin);
                j.bolts.push(bolt);
            }
            None => {}
        }
    }
    // everything else that lies on each other
    let skin = |i: usize| j.skins[i].as_ref().unwrap_or(&skins[i]);
    let bounds: Vec<(P, P)> = (0..n).map(|i| skin(i).bounds()).collect();
    for a in 0..n { for b in a + 1..n {
        let is_screw = |i: usize| matches!(ask.bodies[i].stock, Some(Stock::Screw { .. }));
        let is_pin = |i: usize| ask.bodies[i].stock == Some(Stock::Pin);
        if gone[a] || gone[b] || is_screw(a) || is_screw(b) { continue; }
        if (0..3).any(|c| bounds[a].0[c] > bounds[b].1[c] + app_solve::NEAR || bounds[b].0[c] > bounds[a].1[c] + app_solve::NEAR) { continue; }
        let (said, one) = (t.touch(who(a), who(b)), ask.bodies[a].comp == ask.bodies[b].comp);
        let screwed = clamped.iter().any(|c| *c == (a, b) || *c == (b, a));
        let moves = ask.moves.iter().any(|m| [(m.0, m.1), (m.1, m.0)].contains(&(a, b)));
        let (how, why) = match said { Some(h) => (h, Why::Said), None if one && !screwed => (How::Glued, Why::One), None if screwed => (How::Rubs, Why::Screwed), None if moves => (if is_pin(a) || is_pin(b) { How::Slides } else { How::Rubs }, Why::Moves), None => (How::Glued, Why::Unknown) };
        // a wider look where one is pressed into the other: the drawing may already have the two sizes
        // what nobody drew fits, however roughly its hole is drawn
        let pinned = is_pin(a) || is_pin(b);
        let reach = if let How::Fit(_) = how { 0.1 } else if pinned { 0.02 + 0.006 * [a, b].iter().flat_map(|i| ask.bodies[*i].rounds.iter().flatten().filter(|_| is_pin(*i))).map(|r| r.r).fold(0.0, f64::max) } else { app_solve::NEAR };
        let mut on = faces_near(skin(a), skin(b), reach);
        if on.is_empty() { continue; }
        let mut back = faces_near(skin(b), skin(a), reach);
        let pair = j.pairs.len();
        j.pairs.push(Pair { a, b, how, why, presses: 0.0, holds: 0.0, could: 0.0, area: 0.0, before: 0.0, slid: 0.0, opened: 0.0, slips: false });
        let line = ask.bodies[if is_pin(a) { a } else { b }].rounds.iter().flatten().next().copied();
        // a pin that was only thought of has no play, so there is nothing to find out about where it presses
        let between = match how { _ if pinned && why == Why::Moves && line.is_some() => line.map_or(Between::Glued, |r| Between::Turns { o: r.o, axis: r.axis }), How::Glued => Between::Glued, How::Rubs => Between::Rubs { grips: t.grip, tight: false }, How::Slides => Between::Rubs { grips: 0.0, tight: false }, How::Fit(_) => Between::Rubs { grips: t.grip, tight: true }, How::Apart => continue };
        if let Between::Rubs { .. } = between {
            // a shaft in its hole by their true circles, not by the straight pieces they are drawn with
            let (qa, qb) = (&ask.bodies[a], &ask.bodies[b]);
            for f in on.clone() { let Some(r) = qa.rounds.get(f as usize).copied().flatten().filter(|_| !j.plain[a] || is_pin(a)) else { continue };
                for g in back.clone() { let Some(s) = qb.rounds.get(g as usize).copied().flatten().filter(|_| !j.plain[b] || is_pin(b)) else { continue };
                    let d = sub(s.o, r.o);
                    if s.hollow == r.hollow || (s.r - r.r).abs() > 0.1 || len(cross(r.axis, s.axis)) > 2e-3 || len(add(d, r.axis, -dot(d, r.axis))) > 0.1 { continue; }
                    let more = if let How::Fit(m) = how { let have = if r.hollow { s.r - r.r } else { r.r - s.r }; (m / 2.0 - have) / 2.0 } else { 0.0 };
                    let to = |r: Round| True { o: r.o, axis: r.axis, r: r.r + if r.hollow { -more } else { more }, hollow: r.hollow };
                    j.meets.push(Meets { a, b, on: vec![f], back: vec![g], how: between, rounds: Some((to(r), to(s))), reach: 0.12, pair: Some(pair) });
                    on.retain(|x| *x != f);
                    back.retain(|x| *x != g);
                    break;
                }
            }
        }
        if !on.is_empty() && !back.is_empty() { j.meets.push(Meets { a, b, on, back, how: if let Between::Rubs { grips, .. } = between { Between::Rubs { grips, tight: false } } else { between }, rounds: None, reach: if pinned { reach } else { app_solve::NEAR }, pair: Some(pair) }); }
    } }
    j.idle = gone;
    j
}
/// Which faces of `a` lie on `b`.
pub(crate) fn faces_near(a: &Skin, b: &Skin, reach: f64) -> Vec<u32> {
    let ((lo, hi), (bl, bh)) = (a.bounds(), b.bounds());
    if (0..3).any(|c| lo[c] > bh[c] + reach || bl[c] > hi[c] + reach) { return vec![]; }
    let near = Near::new(b);
    let step = len(sub(hi, lo)) / 60.0;
    let mut faces: Vec<u32> = app_solve::strength::all_over(a, step, Some((bl.map(|v| v - reach - 0.1), bh.map(|v| v + reach + 0.1)))).into_iter().filter(|(p, q, _)| near.nearest(*p, reach).is_some_and(|(_, m, d)| d <= reach && dot(m, *q) < -0.7)).map(|q| q.2).collect();
    faces.sort_unstable();
    faces.dedup();
    faces
}
/// The touching places for the sums, with the finer body first: its places are asked. `place` says where a body of the question is there.
pub(crate) fn touches(j: &Joined, cells: &[f64], place: &dyn Fn(usize) -> Option<usize>) -> (Vec<Touch>, Vec<Option<usize>>) {
    let mut of = vec![];
    let l = j.meets.iter().filter_map(|m| {
        let (a, b) = (place(m.a)?, place(m.b)?);
        of.push(m.pair);
        Some(if cells[a] <= cells[b] * 1.001 { Touch { a, b, faces: m.on.clone(), how: m.how, rounds: m.rounds, reach: m.reach } } else { Touch { a: b, b: a, faces: m.back.clone(), how: m.how, rounds: m.rounds.map(|(a, b)| (b, a)), reach: m.reach } })
    }).collect();
    (l, of)
}
/// How large the cubes of each body are, so that all together there are about `most`: small where it is thin.
pub(crate) fn sizes(solids: &[Solid], most: f64) -> Option<Vec<f64>> {
    let of: Vec<(f64, f64, f64)> = solids.iter().map(|s| {
        let f: Vec<u32> = { let mut f = s.skin.face.clone(); f.sort_unstable(); f.dedup(); f };
        let (v, a) = (s.skin.volume().abs(), s.skin.area(&f));
        (v, a, 2.0 * v / a.max(1e-12))
    }).collect();
    if of.iter().map(|o| o.0).sum::<f64>() <= 0.0 || of.iter().any(|o| o.0 <= 0.0) { return None; }
    // how many cubes there are: the inside, and the skin that cuts more of them
    let many = |o: &(f64, f64, f64), h: f64| o.0 / h.powi(3) + 0.5 * o.1 / (h * h);
    let one = |o: &(f64, f64, f64), k: f64| {
        // one alone takes all of it. Beside others a small body needs some, and none takes more than half
        let mut h = if of.len() == 1 { k } else { k * o.2.sqrt() };
        if of.len() > 1 { while many(o, h) < 40.0 { h *= 0.93; } while many(o, h) > most * 0.5 { h *= 1.07; } }
        h
    };
    let (mut lo, mut hi) = (1e-3, 1e4);
    for _ in 0..60 { let k = f64::sqrt(lo * hi); if of.iter().map(|o| many(o, one(o, k))).sum::<f64>() > most { lo = k; } else { hi = k; } }
    Some(of.iter().map(|o| one(o, hi)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turned_bodies_are_closed() {
        let s = turned([1.0, 2.0, 3.0], [0.0, 0.6, 0.8], &[([0.0, 4.0], 0), ([4.0, 4.0], 1), ([4.0, 0.0], 2), ([2.0, 0.0], 3), ([2.0, -10.0], 5), ([0.0, -10.0], 5)]);
        let mut sides = std::collections::HashMap::new();
        for t in &s.tri { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); *sides.entry((a, b)).or_insert(0) += 1; } }
        // corners in the axis lie on each other, so only their places count
        let at = |i: u32| s.pts[i as usize].map(|v| (v * 1e6).round() as i64);
        for ((a, b), _) in &sides { if at(*a) != at(*b) { assert!(sides.keys().any(|(c, d)| at(*c) == at(*b) && at(*d) == at(*a)), "{a} {b}"); } }
        let round = std::f64::consts::PI * (16.0 * 4.0 + 4.0 * 10.0);
        assert!((s.volume() / round - 1.0).abs() < 0.01, "{} {round}", s.volume());
        assert!((s.area(&[2]) / (std::f64::consts::PI * 12.0) - 1.0).abs() < 0.01);
        let ring = turned([0.0; 3], [0.0, 0.0, 1.0], &[([4.0, 0.0], 0), ([11.0, 0.0], 1), ([11.0, 7.0], 2), ([4.0, 7.0], 3)]);
        assert!((ring.volume() / (std::f64::consts::PI * 105.0 * 7.0) - 1.0).abs() < 0.01, "{}", ring.volume());
    }
}
