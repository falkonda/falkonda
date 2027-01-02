//! Another part in place of one: it comes to stand where the old one stood, and every joint looks for the place on it that is most like the
//! one it had. Joints that find none, or that cannot hold any more, are switched off and named.
use ecad_say::{Said, say, word};
use super::joining::{What, places, taken_name};
use super::{Asm, On, Piece};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::right::{frame, go, title};
use app_doc::app_joint::{CompId, Connector, JointId, Kind, Place, Taken};
use app_doc::assembly::{Assembly, Comp, Grip, Of, plain_name};
use app_doc::steps::Pick;
use app_ui::el::row;
use kern_math::{Aabb3, Transform, Vec3};

/// A place on the new part that a joint can take, seen from the component.
#[derive(Clone, Debug)]
struct Spot { at: Vec3, z: Vec3, x: Vec3, from: Taken, grip: Grip, /** At an end, not in the middle. */ end: bool }
/// How it went.
#[derive(Clone, Debug, Default)]
pub struct Told { pub was: Said, pub now: Said, pub kept: usize, /** Switched off, and why. */ pub off: Vec<(JointId, Said)>, /** Cables that end on it, or are held by it, where it has no such place. */ pub loose: Vec<u32>, /** They hold, but the sizes do not go together. */ pub odd: Vec<(JointId, Said)>, /** How many more there are of the old one. */ pub more: Vec<CompId> }
#[derive(Clone, Debug)]
pub enum Step { /** Which part it should be. */ Choose, /** The new part is still being built. */ Waits { of: Of, row: Option<usize>, more: Vec<CompId> }, Done(Told) }
#[derive(Clone, Debug)]
pub struct Swapping { pub comp: CompId, pub step: Step }

fn d_of(t: &Taken) -> Option<f64> { match t { Taken::Hole { d } | Taken::Shaft { d } | Taken::Ball { d } | Taken::Socket { d } | Taken::Thread { d, .. } => Some(*d), _ => None } }
/// Places of one sort can stand for each other.
fn sort(t: &Taken) -> u8 { match t { Taken::Hole { .. } | Taken::Bolts { .. } | Taken::Slot { .. } | Taken::Thread { inner: true, .. } => 1, Taken::Shaft { .. } | Taken::Thread { inner: false, .. } => 2, Taken::Flat => 3, Taken::Edge => 4, Taken::Point => 5, Taken::Ball { .. } => 6, Taken::Socket { .. } => 7, Taken::Unknown => 0 } }
/// What a joint missed on the new part.
fn want(t: &Taken) -> Said { match sort(t) { 1 => say!("There is no hole on it"), 2 => say!("There is nothing round on it"), 3 => say!("There is no flat face on it that looks the same way"), 4 => say!("There is no edge on it that runs the same way"), 5 => say!("There is no corner on it"), 6 => say!("There is no ball on it"), 7 => say!("There is no socket on it"), _ => say!("There is no place on it like the one it had") } }

/// All places of what stands there now, as far as these joints could use them.
fn spots(l: &[Piece], edges: bool) -> Vec<Spot> {
    let mut out = vec![];
    for p in l.iter().filter(|p| !p.is().hide) {
        let f = p.is();
        let all = (0..f.shown.solid.faces.len()).map(What::Face).chain((0..if edges { f.shown.seen.mesh.edges.len() } else { 0 }).map(What::Edge));
        for w in all {
            for q in places(f, w) {
                let on = || match w { What::Face(i) => f.shown.solid.faces.get(i).map(|f| Pick::Face(*f)), What::Edge(i) => app_engine::pick_edge(&f.shown.solid, i) };
                let grip = Grip { body: Some(f.shown.solid.id), on: on(), spot: q.n, inner: p.path.clone() };
                out.push(Spot { at: p.local.point(q.at), z: p.local.vector(q.z).normalized().unwrap_or(Vec3::Z), x: p.local.vector(q.x), from: q.from, grip, end: q.n > 0 || matches!((w, &q.from), (What::Edge(_), Taken::Hole { .. } | Taken::Shaft { .. })) });
            }
        }
    }
    out
}
struct Old { id: JointId, c: Connector, z: Vec3, end: bool, /** How thick what is held there on the other side is. */ d: Option<f64> }
/// How well a place does for a joint when the new part stands like `t` says. The less the better, `None` if it cannot.
fn cost(o: &Old, s: &Spot, t: &Transform, size: f64) -> Option<f64> {
    let (a, b) = (sort(&o.c.from), sort(&s.from));
    if a != b && a != 0 { return None; }
    let lean = t.vector(o.z).dot(s.z);
    // a hole has no front. A face does
    let round = matches!(a, 0 | 1 | 2 | 4 | 5);
    let ang = if a == 6 || a == 7 || a == 5 { 0.0 } else if round { (1.0 - lean.abs()) + if lean < 0.0 { 0.02 } else { 0.0 } } else { 1.0 - lean };
    if ang > 0.3 { return None; }
    let far = t.point(o.c.at).dist(s.at) / size;
    let thick = match (o.d.or(d_of(&o.c.from)), d_of(&s.from)) { (Some(x), Some(y)) if x > 0.0 && y > 0.0 => (x / y).ln().abs().min(2.0) * 0.6, _ => 0.0 };
    Some(far + ang * 2.0 + thick + if o.end == s.end { 0.0 } else { 0.12 } + if a != b { 0.3 } else { 0.0 })
}
/// The best place for each joint, and what that costs in all.
fn pair(old: &[Old], new: &[Spot], t: &Transform, size: f64) -> (Vec<Option<usize>>, f64) {
    let mut sum = 0.0;
    let mut out: Vec<Option<usize>> = vec![];
    for (i, o) in old.iter().enumerate() {
        // two joints on two places stay on two places
        let gone = |k: usize| out.iter().enumerate().any(|(j, q)| *q == Some(k) && old[j].c.at.dist(o.c.at) > 1e-6 && i != j);
        let best = new.iter().enumerate().filter_map(|(k, s)| cost(o, s, t, size).map(|c| (k, c))).filter(|(k, _)| !gone(*k)).min_by(|a, b| a.1.total_cmp(&b.1));
        sum += best.map_or(3.0, |b| b.1.min(2.5));
        out.push(best.map(|b| b.0));
    }
    (out, sum)
}
/// The turn that brings one direction onto another by the shortest way.
fn lean(from: Vec3, to: Vec3) -> Option<Transform> {
    let k = from.cross(to);
    if k.norm() > 1e-9 { return Transform::rotation(Vec3::ZERO, k, k.norm().atan2(from.dot(to))); }
    if from.dot(to) > 0.0 { Some(Transform::IDENTITY) } else { Transform::rotation(Vec3::ZERO, from.any_perp()?, std::f64::consts::PI) }
}
/// How the old part has to be moved so that it lies on the new one best, both seen from their component.
fn lay(old: &[Old], new: &[Spot], was: Aabb3, now: Aabb3) -> (Transform, Vec<Option<usize>>) {
    let size = was.size().norm().max(now.size().norm()).max(1e-6);
    let mut ways = vec![Transform::IDENTITY];
    if !was.is_empty() && !now.is_empty() { ways.push(Transform::translation(now.center() - was.center())); }
    // laid on by one joint after the other, the roundest first
    let mut lead: Vec<&Old> = old.iter().collect();
    lead.sort_by_key(|o| match sort(&o.c.from) { 1 | 2 => 0, 6 | 7 => 1, 3 => 2, _ => 3 });
    for o in lead.iter().take(2) {
        let mut l: Vec<(&Spot, f64)> = new.iter().filter(|s| sort(&s.from) == sort(&o.c.from) && s.end == o.end).map(|s| (s, match (o.d.or(d_of(&o.c.from)), d_of(&s.from)) { (Some(x), Some(y)) => (x / y).ln().abs(), _ => 0.0 } + 0.2 * o.c.at.dist(s.at) / size + 0.1 * (1.0 - o.z.dot(s.z)))).collect();
        l.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (s, _) in l.into_iter().take(24) {
            let signs: &[f64] = if sort(&o.c.from) == 3 { &[1.0] } else { &[1.0, -1.0] };
            for sign in signs {
                let z = s.z * *sign;
                let Some(turn) = lean(o.z, z) else { continue };
                let to = Transform::translation(-o.c.at).then(&turn).then(&Transform::translation(s.at));
                let mut turns: Vec<f64> = (0..4).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_2).collect();
                // turned so that a second joint finds its place too
                for q in old.iter().filter(|q| q.id != o.id).take(3) {
                    let side = |p: Vec3| { let d = p - s.at; d - z * d.dot(z) };
                    let a = side(to.point(q.c.at));
                    if a.norm() < 0.02 * size { continue; }
                    for k in new.iter().filter(|k| sort(&k.from) == sort(&q.c.from) && k.end == q.end).take(200) { let b = side(k.at); if (b.norm() - a.norm()).abs() < 0.1 * size && b.norm() > 1e-9 { turns.push(z.dot(a.cross(b)).atan2(a.dot(b))); } }
                }
                turns.truncate(40);
                for a in turns { if let Some(r) = Transform::rotation(s.at, z, a) { ways.push(to.then(&r)); } }
            }
        }
    }
    let mut best: Option<(f64, Transform, Vec<Option<usize>>)> = None;
    for (i, t) in ways.iter().enumerate() {
        let (l, c) = pair(old, new, t, size);
        // a new version of the same part keeps its origin, and nobody expects it to turn without a reason
        let turned = 1.0 - (0..3).map(|k| { let v = [Vec3::X, Vec3::Y, Vec3::Z][k]; t.vector(v).dot(v) }).sum::<f64>() / 3.0;
        let over = if was.is_empty() || now.is_empty() { 0.0 } else { t.point(was.center()).dist(now.center()) / size };
        let c = c + if i == 0 { 0.0 } else { 0.05 } + 0.08 * turned + 0.1 * over;
        if best.as_ref().is_none_or(|b| c < b.0 - 1e-9) { best = Some((c, *t, l)); }
    }
    best.map_or((Transform::IDENTITY, vec![None; old.len()]), |b| (b.1, b.2))
}

fn boxed(l: &[Piece]) -> Aabb3 { l.iter().filter(|p| !p.is().hide).fold(Aabb3::EMPTY, |b, p| b.union(super::boxed(p.is().shown.seen.mesh.bounds, &p.local))) }
/// How far the second side of a joint is turned from the first one, about the axis of the first.
fn angle(d: &Assembly, a: &Connector, b: &Connector) -> Option<(f64, bool)> { let (f, g) = (d.mech.connector_frame(a)?, d.mech.connector_frame(b)?); Some((g.x().dot(f.y()).atan2(g.x().dot(f.x())).to_degrees(), f.z().dot(g.z()) < 0.0)) }

/// Cables go along to the same place on the new part. One that finds none stays where it was in space, held by nothing of the shape.
fn hang(d: &mut Assembly, c: CompId, new: &[Spot], t: &Transform, size: f64, told: &mut Told) {
    for (k, cable) in &mut d.cables {
        for s in cable.stops.iter_mut().filter(|s| s.on == c.number() && s.tie.is_none()) {
            let turned = |v: Option<[f64; 3]>| v.map(|v| { let v = t.vector(Vec3::new(v[0], v[1], v[2])); [v.x, v.y, v.z] });
            let p = t.point(s.p());
            (s.at, s.way, s.up) = ([p.x, p.y, p.z], turned(s.way), turned(s.up));
            // the plugs of a board are found by their names
            if s.grip.spot == super::looms::PLUG || s.grip.on.is_none() && s.grip.body.is_none() { continue; }
            let out = s.up.or(s.way).and_then(|v| Vec3::new(v[0], v[1], v[2]).normalized());
            let free = s.grip.spot == super::cables::FREE;
            let far = |q: &Spot| {
                if out.is_some_and(|o| o.dot(q.z) < 0.95) || free && q.from != Taken::Flat { return None; }
                let off = p - q.z * s.high - q.at;
                // longer or shorter matters less than somewhere else
                let high = off.dot(q.z);
                Some(0.2 * high.abs() + (off - q.z * high).norm() * if free { 1e-3 } else { 1.0 })
            };
            let best = new.iter().filter_map(|q| Some((far(q)?, q))).filter(|q| q.0 < 0.15 * size).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, q)) = best { let to = if free { p - q.z * (p - q.z * s.high - q.at).dot(q.z) } else { q.at + q.z * s.high }; s.at = [to.x, to.y, to.z]; }
            // cables are not held by parts inside of an assembly
            s.grip = match best { Some((_, q)) if q.grip.inner.is_empty() => Grip { spot: if free { super::cables::FREE } else { q.grip.spot }, ..q.grip.clone() }, _ => Grip::default() };
            if best.is_none() && !told.loose.contains(k) { told.loose.push(*k); }
        }
    }
}
/// Puts something else in place of a component, and its joints on that.
fn put(d: &mut Assembly, c: CompId, comp: &Comp, name: Option<&str>, was: &[Piece], now: &[Piece], told: &mut Told) -> Result<(), Said> {
    let fine = d.mech.solve().ok;
    let mut old: Vec<Old> = vec![];
    let mut edges = false;
    for j in d.mech.joints_of(c) {
        if d.joint_of(j.id).is_some() || d.holds_of(j.id).is_some() || j.a.on == j.b.on { continue; }
        let (mine, other, k) = if j.a.on == c { (j.a, j.b, 0) } else { (j.b, j.a, 1) };
        let g = d.grips.get(&j.id.number()).map(|g| g[k].clone()).unwrap_or_default();
        let edge = matches!(g.on, Some(Pick::Edge(_)));
        edges |= edge || matches!(mine.from, Taken::Edge | Taken::Point) || g.on.is_none() && mine.from == Taken::Unknown;
        // what goes into it says better how wide it should be than how wide it was
        let pair = matches!((&mine.from, &other.from), (Taken::Hole { .. }, Taken::Shaft { .. }) | (Taken::Shaft { .. }, Taken::Hole { .. }));
        old.push(Old { id: j.id, c: mine, z: mine.z.normalized().unwrap_or(Vec3::Z), end: g.spot > 0 || edge, d: d_of(&other.from).filter(|_| pair) });
    }
    edges |= d.cables.values().flat_map(|k| &k.stops).any(|s| s.on == c.number() && matches!(s.grip.on, Some(Pick::Edge(_))));
    let new = spots(now, edges);
    let (t, places) = lay(&old, &new, boxed(was), boxed(now));
    let stood = d.mech.world(c);
    let to = Place::from_transform(&t.inverse().then(&stood.transform())).unwrap_or(stood);
    let turns: Vec<Option<(f64, bool)>> = old.iter().map(|o| d.mech.joint(o.id).and_then(|j| angle(d, &j.a, &j.b))).collect();
    // it becomes the other one
    let is = d.comps.get_mut(&c.number()).ok_or(say!("This part is not there any more"))?;
    (is.of, is.row, is.only, is.flip) = (comp.of.clone(), comp.row, comp.only, false);
    is.bodies.clear();
    if let Some(n) = name { let n = d.free_name(n); d.mech.rename(c, n).ok(); }
    d.mech.set_world(c, to).map_err(|e| e.why)?;
    let mut order: Vec<(f64, usize)> = vec![];
    for (i, o) in old.iter().enumerate() {
        let on = d.mech.joint(o.id).is_some_and(|j| j.on);
        let first = d.mech.joint(o.id).is_some_and(|j| j.a.on == c);
        let Some(s) = places[i].map(|k| &new[k]) else {
            if let Some(g) = d.grips.get_mut(&o.id.number()) { g[usize::from(!first)] = Grip::default(); }
            // it stays where it was, seen from the old part, for whoever switches it on again
            d.mech.edit(o.id, |j| { let q = if first { &mut j.a } else { &mut j.b }; (q.at, q.z, q.x) = (t.point(q.at), t.vector(q.z), t.vector(q.x)); j.on = false; }).map_err(|e| e.why)?;
            if on { told.off.push((o.id, want(&o.c.from).into())); }
            continue;
        };
        let n = Connector::new(c, s.at, s.z, s.x).from(s.from);
        d.mech.edit(o.id, |j| { *if first { &mut j.a } else { &mut j.b } = n; }).map_err(|e| e.why)?;
        let g = d.grips.entry(o.id.number()).or_default();
        g[usize::from(!first)] = s.grip.clone();
        // the same way round as before, although its axes may lie differently now
        if let (Some(j), Some(was)) = (d.mech.joint(o.id).cloned(), turns[i]) && j.kind != Kind::Ball && let Some(now) = angle(d, &j.a, &j.b) {
            let (by, over) = (now.0 - was.0, now.1 != was.1);
            let back = over && first;
            if by.abs() > 1e-6 || over { d.mech.edit(o.id, |j| { j.flip ^= over; j.start = (j.start + by + 180.0).rem_euclid(360.0) - 180.0; if back { j.offset = -j.offset; } }).map_err(|e| e.why)?; }
        }
        if on { order.push((cost(o, s, &t, 1.0).unwrap_or(9.0), i)); }
    }
    hang(d, c, &new, &t, boxed(now).size().norm(), told);
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    // it may only be asked to hold what it can
    if fine && !d.mech.solve().ok {
        for (_, i) in &order { d.mech.set_on(old[*i].id, false).ok(); }
        d.mech.set_world(c, to).ok();
        d.mech.solve();
        for (_, i) in &order {
            let mut with = d.mech.clone();
            with.set_on(old[*i].id, true).ok();
            if with.solve().ok { d.mech = with; } else { told.off.push((old[*i].id, say!("It cannot hold together with the others: its place is somewhere else on the new part"))); }
        }
    }
    for (_, i) in &order {
        let Some(j) = d.mech.joint(old[*i].id).filter(|j| j.on) else { continue };
        told.kept += 1;
        if let (Taken::Hole { d: h }, Taken::Shaft { d: s }) | (Taken::Shaft { d: s }, Taken::Hole { d: h }) = (j.a.from, j.b.from) {
            let was = d_of(&old[*i].c.from);
            let now = if j.a.on == c { d_of(&j.a.from) } else { d_of(&j.b.from) };
            if was.zip(now).is_some_and(|(a, b)| (a - b).abs() > 1e-3) && (s > h + 1e-3 || h - s > (0.1 * h).max(0.6)) { told.odd.push((j.id, say!("{} sits in {}", taken_name(&Taken::Shaft { d: s }).large(), taken_name(&Taken::Hole { d: h })))); }
        }
    }
    Ok(())
}

impl App {
    /// Asks what should stand in place of the picked part.
    pub fn swap_start(&mut self, c: CompId) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        self.asm_halt();
        let Some(a) = self.asm() else { return };
        // a copy is what its original is
        let c = a.doc.source(c);
        if *a.doc.of(c) == Of::Group { self.tell(say!("A group has no shape of its own. Pick one part in it"), None); return; }
        self.close_norms();
        self.close_fasten();
        self.note_used("replace");
        self.asm_pick(Some(On::Comp(c)), false);
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.want, a.cables.making) = (None, false, None, None); a.swap = Some(Swapping { comp: c, step: Step::Choose }); }
        self.right = true;
        self.sized();
    }
    pub fn swap_tool(&mut self) {
        if self.asm().is_some_and(|a| a.swap.is_some()) { self.asm_escape(); return; }
        match self.asm().and_then(Asm::comp) { Some(c) => self.swap_start(c), None => self.tell(say!("Pick the part that should become another one first"), None) }
    }
    /// Something of the project comes in its place, as soon as it is built.
    pub fn swap_to(&mut self, c: CompId, of: Of, row: Option<usize>, more: Vec<CompId>) {
        self.close_norms();
        if let Some(a) = self.asm_mut() { a.swap = Some(Swapping { comp: c, step: Step::Waits { of, row, more } }); }
        self.dirty = true;
        self.swap_tick();
    }
    /// What the shapes that are waited for belong to.
    pub fn swap_needs(&self) -> Option<Assembly> {
        let Step::Waits { of, row, .. } = &self.asm()?.swap.as_ref()?.step else { return None };
        let mut d = Assembly::new("");
        d.insert("", Comp { of: of.clone(), row: *row, ..Comp::default() }, Place::HOME);
        Some(d)
    }
    pub fn swap_tick(&mut self) {
        let Some(Swapping { comp, step: Step::Waits { of, row, more } }) = self.asm().and_then(|a| a.swap.clone()) else { return };
        let Some(doc) = self.swap_needs() else { return };
        if !self.built_all(&doc) { return; }
        let now = self.pieced(&doc).0;
        let Some(a) = self.asm() else { return };
        if a.doc.mech.component(comp).is_none() { if let Some(a) = self.asm_mut() { a.swap = None; } return; }
        if now.is_empty() { if let Some(a) = self.asm_mut() { a.swap = Some(Swapping { comp, step: Step::Choose }); } self.tell(say!("There is nothing solid in it yet, so nothing can be joined to it"), None); return; }
        let was = a.doc.comp(comp);
        let named = |of: &Of| if let Of::Part(p) | Of::Assembly(p) = of { self.works.iter().find(|w| w.id == *p).map(|w| w.part.is_norm().map_or_else(|| w.part.name.clone(), |(_, n)| n.short(n.len.0.parse().ok()).english().to_string())) } else { None };
        let (from, to) = (named(&was.of).unwrap_or_default(), named(&of).unwrap_or_default());
        let all: Vec<CompId> = std::iter::once(comp).chain(more.iter().copied()).collect();
        let olds: Vec<Vec<Piece>> = all.iter().map(|c| a.pieces.iter().filter(|p| p.comp == *c).cloned().collect()).collect();
        // whoever is called like the old part is called like the new one
        let own: Vec<bool> = all.iter().map(|c| { let n = a.name(*c); let n = n.english(); n == from || plain_name(n) == from }).collect();
        let next = Comp { of, row, ..Comp::default() };
        let mut told = Told { was: a.name(comp), now: Said::name(to.clone()), ..Told::default() };
        let done = self.asm_glide(|d| { for ((c, l), own) in all.iter().zip(&olds).zip(&own) { put(d, *c, &next, own.then_some(to.as_str()), l, &now, &mut told)?; } Ok(()) });
        let Some(a) = self.asm_mut() else { return };
        if done.is_none() { a.swap = None; return; }
        told.more = a.doc.mech.components().iter().map(|q| q.id).filter(|q| { let k = a.doc.comp(*q); (k.of == was.of && k.row == was.row && k.only == was.only) && a.doc.copy_of(*q).is_none() }).collect();
        // a gear with other teeth drives at another rate
        a.recount |= !a.doc.drives.is_empty();
        a.swap = Some(Swapping { comp, step: Step::Done(told) });
        self.dirty = true;
    }
    fn swap_more(&mut self) {
        let Some(Swapping { comp, step: Step::Done(t) }) = self.asm().and_then(|a| a.swap.clone()) else { return };
        let Some(q) = self.asm().map(|a| a.doc.comp(comp)) else { return };
        if let [first, rest @ ..] = &t.more[..] { self.swap_to(*first, q.of, q.row, rest.to_vec()); }
    }
}

pub fn panel(v: &V<'_>, a: &Asm, s: &Swapping) -> El {
    let t = v.t;
    let c = s.comp;
    let close = |name: &str, look: Look| Some(row().kid(btn(t, None, name, look, act(|a| { a.asm_escape(); })).grow(1.0)));
    let says = |s: Said| Some(para(s, body(), t.ink2));
    match &s.step {
        Step::Choose => {
            let now = a.doc.comp(c);
            let mut l = vec![title(t, Some("replace"), &say!("Replace {}", a.name(c)), says(say!("The new part stands where it is now, and its joints go to it")))];
            let mut e = section(t, true).kid(head(t, say!("With a part of this project")));
            let mut any = false;
            for (id, name, asm) in v.a.can_insert() {
                let Some(w) = v.a.works.iter().find(|w| w.id == id) else { continue };
                let rows: Vec<(Option<usize>, String)> = std::iter::once((None, name.clone())).chain(w.part.variants.iter().enumerate().filter(|_| !asm).map(|(i, q)| (Some(w.part.no_of(i)), format!("{name}, {}", q.name)))).collect();
                for (r, name) in rows {
                    let of = if asm { Of::Assembly(id) } else { Of::Part(id) };
                    if of == now.of && r == now.row { continue; }
                    any = true;
                    e = e.kid(go(t, v.a.sign_of(id), &name, if asm { say!("An assembly") } else if w.part.steps.is_empty() { say!("Still empty") } else { say!("A part") }, "", act(move |a| a.swap_to(c, of.clone(), r, vec![]))).id(("swap-to", id, r)));
                }
            }
            if !any { e = e.kid(para(say!("There is no other part in it yet."), body(), t.ink3)); }
            l.push(e);
            let norm = v.a.norm_of(c).is_some();
            l.push(section(t, false).kid(head(t, say!("Or with something else"))).kid(go(t, "norm", if norm { say!("Another size or kind") } else { say!("A standard part") }, say!("Screws, bearings, profiles"), "", act(move |a| { if let Some(q) = a.asm_mut() { q.swap = None; } a.norms_instead(c); })).id("swap-norm"))
                .kid(go(t, "import", say!("A file"), say!("It becomes a part here, then choose it"), "Ctrl O", act(|a| a.open_dialog())).id("swap-file")));
            frame(t, ("swap", 0), l, close(word!("Cancel"), Look::Plain))
        }
        Step::Waits { .. } => frame(t, ("swap", 1), vec![title(t, Some("replace"), &say!("Replace {}", a.name(c)), says(say!("The new part is being built")))], close(word!("Cancel"), Look::Plain)),
        Step::Done(d) => {
            let mut l = vec![title(t, Some("replace"), &d.now, says(say!("It is in place of {}", d.was)))];
            let mut e = section(t, true);
            let all = d.kept + d.off.len();
            e = e.kid(if all == 0 { check(t, Mood::Plain, say!("It had no joints, so it stands where the old one stood"), None) } else if d.off.is_empty() { check(t, Mood::Good, if all == 1 { say!("Its joint fits") } else { say!("All {all} joints fit") }, None) } else { check(t, Mood::Plain, say!("{} of {all} joints fit", d.kept), None) });
            let show = |id: JointId| link(t, say!("Show"), act(move |a| a.asm_pick(Some(On::Joint(id)), false)));
            for (j, why) in d.off.iter().take(20) { e = e.kid(check(t, Mood::Warn, say!("{} is switched off. {why}", a.joint_name(*j)), None)).kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(show(*j))); }
            for (j, why) in d.odd.iter().take(20) { e = e.kid(check(t, Mood::Warn, say!("{}: {}", a.joint_name(*j), why.clone().inside()), None)).kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(show(*j))); }
            for k in d.loose.iter().take(20) { let k = *k; if let Some(q) = a.doc.cables.get(&k) { e = e.kid(check(t, Mood::Warn, say!("{} has no such place on the new part. It stays where it was", q.name), None)).kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(link(t, say!("Show"), act(move |a| a.asm_pick(Some(On::Cable(k)), false))))); } }
            l.push(e);
            if !d.more.is_empty() { l.push(section(t, false).kid(para(say!("{n} other one is still the old part.|{n} others are still the old part.", n = d.more.len()), body(), t.ink2).margin(6.0, 0.0, 0.0, 0.0)).kid(btn(t, None, &if d.more.len() == 1 { say!("Replace that one too") } else { say!("Replace all {}", d.more.len()) }, Look::Plain, act(|a| a.swap_more())).id("swap-more").margin(8.0, 0.0, 0.0, 0.0))); }
            l.push(section(t, false).kid(btn(t, None, say!("Take another one"), Look::Plain, act(move |a| a.swap_start(c))).margin(4.0, 0.0, 0.0, 0.0)));
            frame(t, ("swap", 2), l, close(word!("Done"), Look::Main))
        }
    }
}
