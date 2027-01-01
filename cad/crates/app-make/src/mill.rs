//! Milling: a cutter that turns comes from outside. What it can't reach, which corners stay round, what breaks it, and how often the part is turned over.
use crate::look::turned;
use crate::{About, Fix, Grade, Heat, Look, Point, Verdict, Way, mm, side};
use ecad_say::{Said, Word, say, word};
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::{Bend, EdgeKind};
use rayon::prelude::*;

/// What it is cut from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stuff { #[default] Metal, Plastic }
impl Stuff {
    pub fn name(self) -> &'static str { match self { Self::Metal => word!("Metal"), Self::Plastic => word!("Plastic") } }
    /// Walls that are usual, and those that just go. Hubs, looked up on 31 December 2026.
    pub fn walls(self) -> (f64, f64) { match self { Self::Metal => (0.8, 0.5), Self::Plastic => (1.5, 1.0) } }
}

/// A cutter as long as this many times its width still works well; twice that is the end.
const LONG: f64 = 4.0;
const END: f64 = 10.0;
/// The same for a gap, whose sides both rub on it.
const GAP: f64 = 8.0;

pub fn mill(l: &mut Look, of: Stuff) -> Verdict {
    let turns = l.lathe();
    let slim = |l: &Look, w: usize| -> Vec<bool> { (0..l.mid.len()).into_par_iter().map(|t| l.free[w][t] && !narrow(l, t, l.ways[w])).collect() };
    let mut free: Vec<Vec<bool>> = (0..l.ways.len()).map(|w| slim(l, w)).collect();
    // the directions that the cutter comes from, the most useful first
    let mut left: Vec<bool> = (0..l.mid.len()).into_par_iter().map(|t| !l.thread(l.face(t)) && !l.pinched(t)).collect();
    let mut from: Vec<usize> = vec![];
    let sum = |l: &Look, m: &dyn Fn(usize) -> bool| (0..l.mid.len()).filter(|t| m(*t)).map(|t| l.size[t]).sum::<f64>();
    let small = 0.0005 * l.whole;
    let mut odd = 0;
    while from.len() < 24 {
        let gains: Vec<f64> = (0..l.ways.len()).map(|w| sum(l, &|t| left[t] && free[w][t])).collect();
        // what faces the cutter counts more than what it passes on its way down
        let worth: Vec<f64> = (0..l.ways.len()).map(|w| sum(l, &|t| left[t] && free[w][t]) + sum(l, &|t| left[t] && free[w][t] && l.out[t].dot(l.ways[w]) > 0.1)).collect();
        // of nearly equal ones a main direction, and the one from above first
        let best = gains.iter().copied().fold(0.0, f64::max);
        let main = |w: usize| { let d = l.ways[w]; if d.z > 0.9999 { 3 } else if d.x.abs().max(d.y.abs()).max(d.z.abs()) > 0.9999 { 2 } else { 1 } };
        if best > small.max(0.05) {
            let top = (0..worth.len()).filter(|w| gains[*w] > small).map(|w| worth[w]).fold(0.0, f64::max);
            let w = (0..gains.len()).filter(|w| worth[*w] > 0.98 * top).max_by(|a, b| main(*a).cmp(&main(*b)).then(b.cmp(a))).unwrap_or(0);
            for t in 0..left.len() { left[t] &= !free[w][t]; }
            from.push(w);
            continue;
        }
        // nothing of what is left is seen from there: straight at the largest piece of it, or along it
        if odd > 10 { break; }
        odd += 1;
        let rest = l.marked(|t| left[t]);
        let new = rest.iter().take(40).find_map(|(f, _)| {
            let t = (0..left.len()).filter(|t| left[*t] && l.face(*t) == *f).max_by(|a, b| l.size[*a].total_cmp(&l.size[*b]))?;
            let (p, n) = (l.mid[t], l.out[t]);
            let x = n.cross(if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized()?;
            let y = n.cross(x);
            let ring = (0..8).flat_map(|i| { let (s, c) = (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos(); let q = x * c + y * s; [n * 0.866 + q * 0.5, n * 0.5 + q * 0.866, n * 0.17 + q * 0.985, q] });
            std::iter::once(n).chain(ring).find(|d| l.open(p, n, *d) && l.ways.iter().all(|w| w.dot(*d) < 0.9999))
        });
        match new { Some(d) => { let w = l.come(d); if w == free.len() { free.push(slim(l, w)); } } None => break }
    }
    let mut v = Verdict::new(Way::Mill, l);
    v.from = from.iter().map(|w| l.ways[*w]).collect();
    let axis = turns.map(|t| t.1);
    if turns.is_some() { v.facts.push((say!("Made on"), say!("a lathe, then a mill for the rest"))); }

    // what no straight cutter gets to
    let faces: Vec<usize> = l.marked(|t| left[t]).iter().map(|f| f.0).collect();
    let on = |t: usize| left[t] && faces.contains(&l.face(t));
    let (mut lathe, mut hook, mut none, mut saw) = (vec![], vec![], vec![], vec![]);
    for f in faces.iter().copied() {
        if turns.is_some_and(|(o, a)| turned(&l.faces[f].sits, o, a)) { lathe.push(f); continue; }
        // a T-slot cutter goes down beside it and then in under it
        let all: Vec<usize> = (0..left.len()).filter(|t| left[*t] && l.face(*t) == f).collect();
        let (mut can, mut sum) = (0.0, 0.0);
        for t in all.iter().step_by((all.len() / 60).max(1)) { sum += l.size[*t]; if from.iter().any(|w| under(l, l.mid[*t], l.out[*t], l.ways[*w])) { can += l.size[*t]; } }
        if can > 0.8 * sum { hook.push(f) } else if all.iter().filter(|t| l.free.iter().any(|w| w[**t])).count() * 10 > all.len() * 9 { saw.push(f) } else { none.push(f) }
    }
    let at = |f: &[usize]| (0..left.len()).filter(|t| on(*t) && f.contains(&l.face(*t))).max_by(|a, b| l.size[*a].total_cmp(&l.size[*b])).map_or(Vec3::ZERO, |t| l.mid[t]);
    for t in 0..left.len() { if on(t) { v.heat[t] = if none.contains(&l.face(t)) { Heat::Bad } else { Heat::Warn }; } }
    if !none.is_empty() { v.points.push(Point::new(Grade::Bad, About::Undercut, say!("No cutter gets to {n} face|No cutter gets to {n} faces", n = none.len()), say!("Material is in the way from every side. Open the shape, or make it of two parts. In a very large part a cutter on an angled head may still do it.")).at(at(&none)).faces(none.clone())); }
    if !hook.is_empty() { v.points.push(Point::new(Grade::Warn, About::Side, say!("{n} undercut needs a special cutter|{n} undercuts need a special cutter", n = hook.len()), say!("A T-slot cutter goes down beside it and in under it. Shops have them for 3 to 40 mm, and it costs more.")).at(at(&hook)).faces(hook.clone())); }
    if !saw.is_empty() { v.points.push(Point::new(Grade::Warn, About::Deep, say!("{n} side of a gap is too deep for how narrow it is|{n} sides of gaps are too deep for how narrow each is", n = saw.len()), say!("A cutter that fits in would be more than {GAP} times as long as wide. A saw blade or a wire that erodes does it, at a price. Make the gap wider or less deep.")).at(at(&saw)).faces(saw.clone())); }
    if !lathe.is_empty() { v.points.push(Point::new(Grade::Warn, About::Lathe, say!("{n} face has to be turned on a lathe|{n} faces have to be turned on a lathe", n = lathe.len()), say!("A mill does not reach in there, but the part is round: a hooked tool makes it while the part turns.")).at(at(&lathe)).faces(lathe.clone())); }
    if none.is_empty() && saw.is_empty() && hook.is_empty() && lathe.is_empty() { v.points.push(Point::new(Grade::Good, About::Undercut, say!("A cutter gets everywhere"), Said::default())); }

    // how often it is clamped
    let mut said: Vec<Said> = v.from.iter().filter_map(|d| side(*d)).collect();
    let slant = v.from.len() - said.len();
    if slant > 0 { said.push(say!("{slant} slanted direction|{slant} slanted directions")); }
    v.facts.push((say!("Cut from"), Said::join(said, ", ")));
    match from.len() {
        0..=3 => v.points.push(Point::new(Grade::Good, About::Setups, match from.len() { 0 | 1 => say!("Clamped once"), 2 => say!("Clamped twice"), n => say!("Clamped {n} times") }, Said::default())),
        n if n <= 6 && slant == 0 => v.points.push(Point::new(Grade::Good, About::Setups, say!("Cut from {n} sides"), Said::default())),
        n => v.points.push(Point::new(Grade::Warn, About::Setups, say!("Cut from {n} directions, {slant} of them slanted"), say!("Each time the part is turned over costs time and a little precision. A machine with five axes does it in one or two."))),
    }

    if !l.threads.is_empty() { v.facts.push((say!("Threads"), Said::join(l.threads.iter().map(|t| say!("pitch {}", mm(t.pitch))), ", "))); }
    // corners that a round cutter can't leave sharp
    let sharp: Vec<usize> = (0..l.edges.len()).into_par_iter().filter(|e| !l.edges[*e].faces.iter().any(|f| l.thread(*f)) && !corner(l, *e, turns)).collect();
    // letters and other fine lines are cut with a pointed one
    let (fine, sharp): (Vec<usize>, Vec<usize>) = sharp.into_iter().partition(|e| l.edges[*e].len < 3.0);
    if !fine.is_empty() { v.points.push(Point::new(Grade::Warn, About::Corner, say!("{n} tiny sharp corner inside|{n} tiny sharp corners inside", n = fine.len()), say!("As in letters. A pointed cutter leaves only 0.1 to 0.2 mm of radius there, but it is slow.")).at(l.edges[fine[0]].mid).edges(fine.clone())); }
    // six flat sides around a hole, as for a hexagon key: pressed in, as in every screw
    let tilt = |e: usize| { let i = &l.edges[e]; Some(l.normal(i.faces[0], i.mid)?.dot(l.normal(i.faces[1], i.mid)?)) };
    let six: Vec<usize> = sharp.iter().copied().filter(|e| tilt(*e).is_some_and(|k| (k - 0.5).abs() < 1e-3) && l.edges[*e].faces.iter().all(|f| sharp.iter().filter(|g| l.edges[**g].faces.contains(f) && tilt(**g).is_some_and(|k| (k - 0.5).abs() < 1e-3)).count() == 2)).collect();
    let sharp: Vec<usize> = if six.len() >= 6 { sharp.into_iter().filter(|e| !six.contains(e)).collect() } else { sharp };
    if six.len() >= 6 { v.points.push(Point::new(Grade::Warn, About::Corner, say!("{n} hexagon hole|{n} hexagon holes", n = six.len() / 6), say!("A cutter that turns can't make its corners. It is drilled and then pressed in with a broach, as in every screw. Common sizes are no problem.")).at(l.edges[six[0]].mid).edges(six.clone())); }
    // where two sides meet nearly flat, a small ball leaves almost nothing
    let (blunt, sharp): (Vec<usize>, Vec<usize>) = sharp.into_iter().partition(|e| tilt(*e).is_some_and(|k| k > 0.501));
    if !blunt.is_empty() { v.points.push(Point::new(Grade::Warn, About::Corner, say!("{n} blunt corner inside|{n} blunt corners inside", n = blunt.len()), say!("A cutter with a small round tip goes along there and leaves 0.1 to 0.2 mm. A fillet instead is faster.")).at(l.edges[blunt[0]].mid).edges(blunt.clone())); }
    if !sharp.is_empty() {
        let deep = sharp.iter().map(|e| l.edges[*e].len).fold(0.0, f64::max);
        let line = |e: &usize| matches!(l.edges[*e].kind, EdgeKind::Line { .. });
        // a third more than the cutter that is needed, and never so much that the shape is lost
        let room = sharp.iter().flat_map(|e| l.edges[*e].faces).map(|f| { let mut s = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| { let (a, b) = l.reach(&[f], d); b - a }); s.sort_by(f64::total_cmp); if s[1] > 0.1 { s[1] } else { s[2] } }).fold(f64::INFINITY, f64::min);
        let r = ((deep / (2.0 * LONG)).max(1.0).min(room * 0.3) * 2.0).round().max(1.0) / 2.0;
        v.points.push(Point::new(Grade::Bad, About::Corner, say!("{n} sharp corner inside|{n} sharp corners inside", n = sharp.len()), if sharp.len() == 1 { say!("A cutter turns, so it leaves a radius there. Give it at least {}, a third of the depth is best.", mm(r)) } else { say!("A cutter turns, so it leaves a radius there. Give them at least {}, a third of the depth is best.", mm(r)) }).at(l.edges[sharp[0]].mid).edges(sharp.clone()).fix(sharp.iter().any(line).then(|| Fix::Fillet { edges: sharp.clone(), r })));
    }

    // inner fillets that ask for a long thin cutter
    let mut least: Option<f64> = None;
    let mut slim: Vec<(usize, f64, f64)> = vec![];
    for n in &l.nooks {
        if turns.is_some_and(|(o, a)| turned(&l.faces[n.face].sits, o, a)) { continue; }
        if least.is_none_or(|r| n.r < r) { least = Some(n.r); }
        let Some((a, deep)) = n.line else { continue };
        // a fillet at the bottom is made by the round tip of a cutter from the open side
        if deep <= LONG * 2.0 * n.r { continue; }
        let tris: Vec<usize> = (0..l.mid.len()).filter(|t| l.face(*t) == n.face).collect();
        let out = l.faces[n.face].out;
        let Some(x) = (out - a * out.dot(a)).normalized() else { continue };
        let y = a.cross(x);
        let tip = (-3..=3).map(|i| { let (s, c) = (i as f64 * 0.26).sin_cos(); let d = x * c + y * s; tris.iter().filter(|t| l.open(l.mid[**t], l.out[**t], d)).count() as f64 / tris.len().max(1) as f64 }).fold(0.0, f64::max);
        // only the piece that something stands in front of needs the long cutter
        let deep = deep * (1.0 - tip);
        if deep > LONG * 2.0 * n.r { slim.push((n.face, deep, 2.0 * n.r)); }
    }
    if let Some(r) = least { v.facts.push((say!("Smallest inner fillet"), Said::measure(mm(r)))); }
    slim.sort_by(|a, b| (b.1 / b.2).total_cmp(&(a.1 / a.2)));
    if let Some(&(f, deep, d)) = slim.first() {
        let bad = deep > 30.0 * d;
        let r = (deep / (2.0 * LONG) * 2.0).ceil() / 2.0;
        v.points.push(Point::new(if bad { Grade::Bad } else { Grade::Warn }, About::Deep, say!("{n} corner needs a cutter that is long and thin: {deep} deep with {d}|{n} corners need a cutter that is long and thin: {deep} deep with {d}", n = slim.len(), deep = mm(deep), d = mm(d)), say!("Up to {LONG} times as long as wide works well. From {END} times on it bends and chatters. A radius of {} would do.", mm(r))).faces(slim.iter().map(|s| s.0).collect()).at(l.faces[f].spot).fix(Some(Fix::Radius { faces: slim.iter().map(|s| s.0).collect(), r })));
    }

    // holes
    let mut deep: Vec<(&crate::look::Bore, f64)> = l.bores.iter().filter(|b| !(turns.is_some_and(|(o, a)| turned(&l.faces[b.faces[0]].sits, o, a)) && b.r > 3.0)).map(|b| (b, b.long / (2.0 * b.r))).collect();
    deep.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some((b, k)) = deep.first().copied().filter(|d| d.1 > END) {
        let many: Vec<usize> = deep.iter().filter(|d| d.1 > END).flat_map(|d| d.0.faces.clone()).collect();
        let n = deep.iter().filter(|d| d.1 > END).count();
        v.points.push(Point::new(if k > 40.0 { Grade::Bad } else { Grade::Warn }, About::Hole, say!("{n} hole is very deep: {long} at {d} wide|{n} holes are very deep: {long} at {d} wide", long = mm(b.long), d = mm(2.0 * b.r)), say!("Up to 10 times as deep as wide a normal drill does it, up to 40 times a special one.")).faces(many).at(b.o));
    }
    let tiny: Vec<&crate::look::Bore> = l.bores.iter().filter(|b| b.r < 0.5 - 1e-6).collect();
    if let Some(b) = tiny.iter().min_by(|a, b| a.r.total_cmp(&b.r)) { v.points.push(Point::new(if b.r < 0.05 { Grade::Bad } else { Grade::Warn }, About::Hole, say!("{n} hole is only {d} wide|{n} holes are only {d} wide", n = tiny.len(), d = mm(2.0 * b.r)), say!("Drills below 1 mm break easily. Not every shop has them.")).faces(tiny.iter().flat_map(|b| b.faces.clone()).collect()).at(b.o)); }

    // walls that give way
    let (usual, end) = of.walls();
    match l.thin {
        Some(t) if t.t < usual - 1e-6 => v.points.push(Point::new(if t.t < end - 1e-6 && !t.small() { Grade::Bad } else { Grade::Warn }, About::Wall, say!("A wall is only {} thick", mm(t.t)), say!("It gives way under the cutter and shakes. {} should have {} or more.", Word(of.name()), mm(usual))).faces(t.faces.to_vec()).at(t.at).fix(Some(Fix::Wall { faces: t.faces, t: usual }))),
        Some(t) => { v.facts.push((say!("Thinnest wall"), Said::measure(mm(t.t)))); v.points.push(Point::new(Grade::Good, About::Wall, say!("No wall is thinner than {}", mm(t.t)), Said::default())); }
        None => {}
    }
    let _ = axis;
    v.close(l)
}

/// The place is on the side of a gap that is too deep for any cutter that fits into it. Bores are judged by themselves.
fn narrow(l: &Look, t: usize, d: Vec3) -> bool {
    let (p, n) = (l.mid[t], l.out[t]);
    if n.dot(d).abs() > 0.02 || l.bores.iter().any(|b| b.faces.contains(&l.face(t))) { return false; }
    let p = p + n * 0.01;
    let Some(g) = l.far(p, n) else { return false };
    let up = p + d * (GAP * g);
    let as_narrow = |q: Vec3| l.far(q, n).is_some_and(|h| h < 1.5 * g);
    // where a round side touches a flat one the gap opens right beside it: that is a corner and no gap
    let s = n.cross(d) * (4.0 * g);
    l.mesh.bounds.contains(up) && as_narrow(up) && as_narrow(p + s) && as_narrow(p - s)
}

/// Down beside the place and in from the side.
fn under(l: &Look, p: Vec3, n: Vec3, d: Vec3) -> bool {
    let Some(x) = d.cross(if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized() else { return false };
    let y = d.cross(x);
    let p = p + n * 0.05;
    (0..12).any(|i| {
        let (s, c) = (i as f64 * std::f64::consts::PI / 6.0).sin_cos();
        let q = x * c + y * s;
        // what looks up or down is cut by the flat of the cutter, a side by its rim: then it stands in front of it
        (n.dot(d).abs() > 0.9 || (n - d * n.dot(d)).normalized().is_some_and(|m| m.dot(q) > 0.5)) && beside(l, p, q, d)
    })
}
/// Whether a shank fits somewhere `q` from here, for a cutter that is wider than it. Shops have them up to 40 mm wide.
fn beside(l: &Look, p: Vec3, q: Vec3, d: Vec3) -> bool {
    let room = l.far(p, q).unwrap_or(f64::INFINITY);
    let s = q.cross(d);
    [1.0, 2.0, 4.0, 7.0, 11.0, 16.0].iter().any(|k| { let o = p + q * *k; let wide = 0.3 * k.max(3.0); k + wide < room && l.clear(o, d) && [s, -s].iter().all(|s| l.far(o, *s).is_none_or(|f| f > wide)) })
}

/// Whether a cutter can leave this edge as it is.
fn corner(l: &Look, e: usize, turns: Option<(Vec3, Vec3)>) -> bool {
    let i = &l.edges[e];
    if i.bend != Bend::Concave || i.faces[0] == i.faces[1] || i.len < 0.2 { return true; }
    if turns.is_some_and(|(o, a)| i.faces.iter().all(|f| turned(&l.faces[*f].sits, o, a))) { return true; }
    let at = l.places(e);
    if at.is_empty() { return true; }
    // one of the two is the floor under the flat end of the cutter, the other is a side of it or leans away
    let floor = |f: usize, g: usize| {
        let Sits::Plane { n: a, .. } = l.faces[f].sits else { return false };
        let side = |p: &Vec3| -> Option<Vec3> { l.normal(g, *p) };
        let bent = match l.faces[g].sits { Sits::Cylinder { axis, .. } => axis.dot(a).abs() < 0.999, _ => false };
        !bent && at.iter().all(|p| side(p).is_some_and(|m| m.dot(a) > -0.02 && { let away = (m + a).normalized().unwrap_or(a); let q = *p + away * 0.02; let up = m.dot(a).abs() < 0.02; l.clear(q, if up { (a + m * 1e-4).normalized().unwrap_or(a) } else { a }) || up && [a, -a].iter().any(|d| beside(l, q, m, *d)) }))
    };
    if floor(i.faces[0], i.faces[1]) || floor(i.faces[1], i.faces[0]) { return true; }
    // the tip of a drill, and where round things run into each other: the ball of a cutter goes along there or the drill leaves it so
    let round = |f: usize| !matches!(l.faces[f].sits, Sits::Plane { .. });
    let known = at.iter().all(|p| i.faces.iter().all(|f| l.normal(*f, *p).is_some()));
    if !known { return true; }
    // the edge of a flat end fits into every corner that is wider than square, if it can be tilted into it
    let wide = at.iter().all(|p| matches!((l.normal(i.faces[0], *p), l.normal(i.faces[1], *p)), (Some(m), Some(n)) if m.dot(n) > 0.02 && { let b = (m + n).normalized().unwrap_or(m); [m, n, b].iter().any(|d| l.clear(*p + b * 0.02, *d)) }));
    wide || i.faces.iter().all(|f| round(*f)) && matches!(i.kind, EdgeKind::Circle { .. })
}
