//! From what somebody asked for to a cable that runs: which thickness and bend it has, over which positions it is tried, what came out and what
//! is wrong with it, for cables, bundles, hoses and pipes alike.
use ecad_say::{Said, say};
use crate::chain::Limits;
use crate::lay::{Ask, Fault, Hold, Laid, lay};
use crate::pipe::{Bends, Pipe, Rule, lead};
use crate::seek::{Gate, Room, seek};
use crate::travel::{Travel, group, home, travel};
use crate::tube::{self, Shape, packed};
use crate::world::{Body, World, boxed};
use app_doc::app_joint::{Assembly, CompId};
use app_doc::assembly::Grip;
use app_doc::cables::{Cable, Sort, Stop, USUAL};
use app_stage::mesh::{Mesh, corner};
use app_stage::touch::{Skin, Under};
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A cable that stands in the way of another one has a tag from here on, by its number.
pub const OTHER: usize = usize::MAX / 2;

/// How thick it is from outside, in mm.
pub fn across(c: &Cable) -> f64 {
    c.d.filter(|d| *d > 0.0).unwrap_or_else(|| {
        if !c.sort.wired() || c.wires.is_empty() { return USUAL; }
        let core = 2.0 * packed(&c.wires.iter().map(|w| w.across() / 2.0).collect::<Vec<_>>()).1;
        // the jacket, as it is usual for thin ones
        let all = if c.sort == Sort::Cable { core + 2.0 * (0.4 + 0.06 * core) } else { core };
        (all * 10.0).ceil() / 10.0
    })
}
/// The radius of the bends of a pipe. Elbows are shorter than what a machine bends.
pub fn usual(c: &Cable, moves: bool) -> f64 {
    let d = across(c);
    if c.sort == Sort::Pipe && c.elbows { return 1.5 * d; }
    // loose wires slide along each other: each one is bent for itself, ten times its own thickness where it moves
    if c.sort == Sort::Bundle && moves && !c.wires.is_empty() { let w = c.wires.iter().map(|w| w.across()).fold(0.0, f64::max); return ((10.0 * w).max(4.0 * d).min(8.0 * d) * 2.0).ceil() / 2.0; }
    Cable::usual_bend(&c.sort, d, moves)
}

/// Something that is wrong with a cable.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /** So much is missing, in mm. */ Short(f64),
    /** The tag of the body it runs into. */ Caught(usize),
    /** The tag of the body, how much air is there, in mm. */ Near(usize, f64),
    /** It is bent to this radius. */ Bent(f64),
    /** There is no way from one point to the next. */ NoWay,
    /** The ends of a pipe move against each other. */ Stiff,
    /** Two bends of a pipe have no room beside each other: so much is missing, in mm. */ Tight(f64),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong { pub what: Trouble, /** Between this point and the next one. */ pub span: usize, /** At which position, see [`Travel::say`]. */ pub spot: usize, /** Where, seen from the ground at that position. */ pub at: Option<Point3> }
impl Wrong { /** It can't be made like this. The others are only not as they should be. */ pub fn bad(&self) -> bool { !matches!(self.what, Trouble::Near(..)) } }

#[derive(Clone, Debug)]
enum Course { Soft(Laid), /** Its corners, seen from the group. */ Stiff { group: usize, pipe: Pipe } }

/// A cable that was laid.
#[derive(Clone, Debug)]
pub struct Run {
    of: Of,
    pub d: f64,
    /// The smallest radius it may have.
    pub allowed: f64,
    /// The radius that is usual for one like this. More than `allowed` if there is no room for it.
    pub usual: f64,
    pub length: f64,
    /// Each piece between two points: how long it is, and whether its ends move against each other.
    pub spans: Vec<(f64, bool)>,
    /// How long those that move have to be at least, summed up with the others.
    pub least: f64,
    /// The tightest bend and the least air anywhere, at any position. Infinite where it is straight, or nothing is near.
    pub bend: f64, pub gap: f64,
    pub wrong: Vec<Wrong>,
    pub travel: Arc<Travel>,
    world: Arc<World>,
    course: Course,
    /// A direction across its last end, seen from the component there: what is in it does not turn in its plug while that moves.
    across: Option<Vec3>,
}
/// Everything a run follows from: nothing has to be worked out again while this is the same.
#[derive(Clone, Debug, PartialEq)]
struct Of { cable: Cable, joints: String, bodies: Vec<(usize, Transform, u64)>, others: Vec<(u32, usize, Vec<Point3>)> }

impl Run {
    /// What is wrong with it, in one sentence. `what` names a body by its tag.
    pub fn say(&self, w: &Wrong, what: &dyn Fn(usize) -> Said) -> Said {
        let mm = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
        let with = self.travel.say(w.spot);
        let is = !(with.is_empty() || !self.moves() && w.what == Trouble::NoWay);
        let s = match &w.what {
            Trouble::Short(s) => say!("It is {} mm too short", mm(s.max(0.1))),
            Trouble::Caught(t) => say!("It is caught at {}", what(*t)),
            Trouble::Near(t, g) => say!("Only {} mm away from {}", mm(g.max(0.0)), what(*t)),
            Trouble::Bent(r) => say!("It is bent to R {}, less than R {}", mm(*r), mm(self.allowed)),
            Trouble::NoWay if is => return say!("There is no way through for it with {with}. Give it another point, or make it thinner"),
            Trouble::NoWay => return say!("There is no way through for it. Give it another point, or make it thinner"),
            Trouble::Stiff if is => return say!("Its ends move against each other with {with}. A pipe can't follow that, a hose can"),
            Trouble::Stiff => return say!("Its ends move against each other. A pipe can't follow that, a hose can"),
            Trouble::Tight(l) => return say!("Two bends have no room beside each other: {} mm are missing", mm(*l)),
        };
        if is { say!("{s} with {with}") } else { s }
    }
    /** It has a way, so its length means something. */ pub fn found(&self) -> bool { !self.wrong.iter().any(|w| w.what == Trouble::NoWay) }
    pub fn moves(&self) -> bool { self.spans.iter().any(|s| s.1) }
    /// Its middle line where the components stand like this.
    pub fn line(&self, at: &[Transform]) -> Vec<Point3> {
        match &self.course {
            Course::Soft(l) => { let mut out: Vec<Point3> = vec![]; for s in l.shape(&self.world, at) { out.extend(s.into_iter().skip(usize::from(!out.is_empty()))); } out }
            Course::Stiff { group, pipe } => { let t = at.get(*group).copied().unwrap_or(Transform::IDENTITY); pipe.line(6.0).iter().map(|p| t.point(*p)).collect() }
        }
    }
    /// Where something can branch off when `f` of its way is behind it, seen from the component where it begins, the best place first. Such a
    /// place stays there while the rest of it moves, so nothing may come by, and it is no farther from its way than it has to be.
    pub fn rests(&self, f: f64) -> Vec<Point3> {
        let Course::Soft(l) = &self.course else { return vec![] };
        let g = l.ends().0;
        let spots = &self.travel.moves.spots;
        let step = (spots.len() / 24).max(1);
        // all that ever comes by, seen from that component
        let seen: Vec<Vec<Transform>> = spots.iter().map(|s| { let back = s.at[g].inverse(); s.at.iter().map(|t| t.then(&back)).collect() }).collect();
        let lines: Vec<Vec<Point3>> = seen.iter().step_by(step).map(|at| self.line(at)).collect();
        let on = |line: &[Point3], f: f64| { let mut left = crate::chain::length(line) * f; for w in line.windows(2) { let d = w[0].dist(w[1]); if d >= left && d > 0.0 { return w[0].lerp(w[1], left / d); } left -= d; } line[line.len() - 1] };
        let there: Vec<Point3> = lines.iter().map(|l| on(l, f)).collect();
        let want = self.d / 2.0 + self.of.cable.gap.max(0.0) + 0.5 * self.d;
        let all = self.world.stand_all(&seen, Aabb3::from_points(lines.iter().flatten().copied()).inflate(want));
        let mut out: Vec<(f64, Point3)> = [0.0, -0.08, 0.08, -0.16, 0.16, -0.25, 0.25].iter().filter(|s| (0.08..0.92).contains(&(f + **s))).flat_map(|s| lines.iter().map(move |l| (*s, l))).map(|(s, l)| {
            let p = on(l, f + s);
            let air = all.nearest(p, want).map_or(want, |w| w.d);
            (10.0 * (want - air) + there.iter().map(|q| q.dist(p)).fold(0.0, f64::max) + self.length * s.abs(), p)
        }).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut some: Vec<Point3> = vec![];
        for (_, p) in out { if some.iter().all(|q| q.dist(p) > 2.0 * self.d) { some.push(p); } }
        some
    }
    /// The components at both ends, and the two directions across its last end, seen from the first of them.
    fn last(&self, line: &[Point3], at: &[Transform]) -> Option<(Transform, Transform, (Vec3, Vec3))> {
        let Course::Soft(l) = &self.course else { return None };
        let (a, b) = l.ends();
        let (a, b) = (*at.get(a)?, *at.get(b)?);
        let back = a.inverse();
        Some((a, b, *crate::tube::across(&line.iter().map(|p| back.point(*p)).collect::<Vec<_>>()).last()?))
    }
    /// The lines of the wires in it, along its own line where the components stand like this. Each stays where it is in both plugs.
    pub fn strands(&self, line: &[Point3], at: &[Transform], wires: &[(f64, f64)], lay: f64) -> Vec<Vec<Point3>> {
        let (base, more) = match (self.last(line, at), self.across) {
            (Some((a, b, (u, v))), Some(w)) => { let w = a.inverse().direction(b.direction(w)); (a, w.dot(v).atan2(w.dot(u))) }
            _ => (Transform::IDENTITY, 0.0),
        };
        let back = base.inverse();
        crate::tube::strands(&line.iter().map(|p| back.point(*p)).collect::<Vec<_>>(), wires, lay, more).into_iter().map(|l| l.into_iter().map(|p| base.point(p)).collect()).collect()
    }
    /// The bends of a pipe, one after the other.
    pub fn bends(&self) -> Option<Bends> { if let Course::Stiff { pipe, .. } = &self.course { Some(pipe.bends()) } else { None } }
    pub fn corners(&self, at: &[Transform]) -> Option<Vec<Point3>> { if let Course::Stiff { pipe, group } = &self.course { let t = at.get(*group)?; Some(pipe.corners.iter().map(|p| t.point(*p)).collect()) } else { None } }
}

/// A body of the assembly as the caller has it.
pub struct Solid { pub comp: CompId, pub at: Transform, pub skin: Skin, pub sheet: bool, pub tag: usize }

/// Lays all cables of an assembly. `before` is what came out the last time: what did not change is taken from there. None if it was stopped.
pub fn plan(mech: &Assembly, cables: &BTreeMap<u32, Cable>, solids: &[Solid], meant: &BTreeSet<(CompId, CompId)>, before: &BTreeMap<u32, Arc<Run>>, stop: &AtomicBool) -> Option<BTreeMap<u32, Arc<Run>>> {
    let home = home(mech);
    let g0 = crate::travel::groups(&home);
    // where a joint stands now does not matter: only what it is, and where everything begins
    let joints = mech.joints().iter().map(|j| format!("{:?}\n", (j.id, j.kind, j.on, &j.name, (j.a.on, j.a.at, j.a.z), (j.b.on, j.b.at, j.b.z), j.values().iter().map(|v| (v.lo, v.hi, v.rest, v.drive)).collect::<Vec<_>>()))).chain(mech.links().iter().map(|l| format!("{l:?}\n"))).chain(g0.iter().map(|t| format!("{:.5?}\n", [Vec3::ZERO, Vec3::X, Vec3::Y].map(|p| t.point(p))))).collect::<String>();
    let mut world = World { bodies: solids.iter().filter_map(|s| Some(Body { group: group(&home, s.comp)?, at: s.at, skin: s.skin.clone(), sheet: s.sheet, tag: s.tag })).collect() };
    let bodies: Vec<(usize, Transform, u64)> = world.bodies.iter().map(|b| (b.group, b.at, b.skin.mesh.id)).collect();
    let meant: BTreeSet<(usize, usize)> = meant.iter().filter_map(|(a, b)| { let (a, b) = (group(&home, *a)?, group(&home, *b)?); Some((a.min(b), a.max(b))) }).collect();
    let mut others: Vec<(u32, usize, Vec<Point3>)> = vec![];
    let mut out = BTreeMap::new();
    // pipes first, as whatever bends finds its way around them; then what has to stay where it is
    let mut order: Vec<(u8, u32)> = cables.iter().map(|(k, c)| (match c.sort { Sort::Pipe => 0, Sort::Hose => 1, _ => 2 }, *k)).collect();
    order.sort_unstable();
    for (_, k) in order {
        if stop.load(Ordering::Relaxed) { return None; }
        let c = &cables[&k];
        // names, colours and what it carries change nothing of its way
        let stops = c.stops.iter().map(|s| Stop { name: String::new(), grip: Grip::default(), high: 0.0, ..s.clone() }).collect();
        let plain = Cable { name: String::new(), color: String::new(), material: String::new(), hide: false, spare: 0.0, d: Some(across(c)), wires: vec![], stops, ..c.clone() };
        let of = Of { cable: plain, joints: joints.clone(), bodies: bodies.clone(), others: others.clone() };
        let run = match before.get(&k).filter(|r| r.of == of) { Some(r) => r.clone(), None => Arc::new(one(of, c, &home, &world, &meant, stop)?) };
        // what stays in its place is in the way of those that come after it
        if !run.moves() && let Some(g) = c.stops.first().and_then(|s| group(&home, CompId::new(s.on))) {
            let back = g0[g].inverse();
            let line: Vec<Point3> = tube::thin(&run.line(&g0), 0.05 * run.d).iter().map(|p| back.point(*p)).collect();
            world.bodies.push(Body { group: g, at: Transform::IDENTITY, skin: skin(&tube::tube(&line, run.d / 2.0, 0.0, 12)), sheet: false, tag: OTHER + k as usize });
            others.push((k, g, line));
        }
        out.insert(k, run);
    }
    Some(out)
}

pub fn mesh(s: &Shape) -> Mesh { Mesh::new(s.at.iter().zip(&s.out).zip(&s.part).map(|((p, o), f)| corner(*p, *o, *f)).collect(), s.tri.clone(), 3, vec![]) }
fn skin(s: &Shape) -> Skin { Skin { mesh: Arc::new(mesh(s)), under: Arc::new(vec![(Under::Free, false); 3]), chord: 0.0 } }

fn one(of: Of, c: &Cable, home: &Assembly, world: &World, meant: &BTreeSet<(usize, usize)>, stop: &AtomicBool) -> Option<Run> {
    let g0 = crate::travel::groups(home);
    let last = c.stops.len() - 1;
    // a point whose component is gone is taken out by the document before this
    let holds: Vec<Hold> = c.stops.iter().enumerate().map(|(i, s)| Hold { group: group(home, CompId::new(s.on)).unwrap_or(0), p: s.p(), way: s.w(), flat: s.up.filter(|_| i > 0 && i < last).map(|w| Vec3::new(w[0], w[1], w[2])) }).collect();
    let mut ends: Vec<usize> = holds.iter().map(|h| h.group).collect();
    ends.dedup();
    let d = across(c);
    let region = Aabb3::from_points(holds.iter().map(|h| g0[h.group].point(h.p)));
    let region = region.inflate(0.4 * region.size().norm() + 8.0 * d + 20.0);
    let t = travel(home, world, &ends, region, meant, stop)?;
    let pulled = t.ways.iter().any(|w| w.pulls);
    // only what ever comes near
    let mut size = region;
    for s in &t.moves.spots { size = size.union(Aabb3::from_points(holds.iter().map(|h| s.at[h.group].point(h.p)))); }
    let size = size.inflate(0.3 * size.size().norm() + 20.0);
    let world = World { bodies: world.bodies.iter().filter(|b| t.moves.spots.iter().any(|s| boxed(b.skin.bounds(), &b.at.then(&s.at[b.group])).intersects(&size))).cloned().collect() };
    let wished = usual(c, pulled);
    let allowed = c.bend.filter(|b| *b > 0.0).unwrap_or(wished).max(0.55 * d);
    let world = Arc::new(world);
    if c.sort == Sort::Pipe { return Some(stiff(of, c, &holds, t, world, d, allowed)); }
    let t = Arc::new(t);
    let lead = |bend: f64| soft(&of, c, &holds, &t, &world, Limits { r: d / 2.0, bend, gap: c.gap.max(0.0), sag: Vec3::ZERO }, stop);
    let mut best = Run { usual: wished, ..lead(allowed)? };
    // nobody asked for this bend, it is only what is usual. Where there is no room for it the widest one that fits is better than a way around the house
    let tight = |r: &Run| r.wrong.iter().any(|w| !matches!(w.what, Trouble::Short(_)));
    let least = if c.sort == Sort::Hose { 4.0 } else { 3.0 } * d;
    // no way at all is not a matter of the bend
    let lost = best.wrong.iter().any(|w| w.what == Trouble::NoWay);
    if c.bend.is_none() && !lost && tight(&best) && least < 0.95 * wished {
        let mut low = Run { usual: wished, ..lead(least)? };
        if tight(&low) { return Some(if low.length < best.length { low } else { best }); }
        let (mut a, mut b) = (least, wished);
        for _ in 0..2 { let m = (a * b).sqrt(); let r = Run { usual: wished, ..lead(m)? }; if tight(&r) { b = m; } else { (a, low) = (m, r); } }
        best = low;
    }
    Some(best)
}
/// A cable or a hose that may be bent as far as `limits` say.
fn soft(of: &Of, c: &Cable, holds: &[Hold], t: &Arc<Travel>, world: &Arc<World>, limits: Limits, stop: &AtomicBool) -> Option<Run> {
    let last = holds.len() - 1;
    let ask = |long: Vec<Option<f64>>| lay(world, &Ask { holds: holds.to_vec(), limits, long }, &t.moves, stop);
    // a length somebody gave goes to what moves, or else to the longest piece
    let l = ask(vec![None; last])?;
    let l = match c.long {
        Some(all) if all > 0.0 => {
            let i = (0..last).max_by(|a, b| (l.spans[*a].moves, l.spans[*a].long).partial_cmp(&(l.spans[*b].moves, l.spans[*b].long)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
            let rest = l.length() - l.spans[i].long;
            let least = l.spans[i].least;
            let mine = all - rest;
            // shorter than the shortest way: it is drawn as short as it goes, and what is missing is said
            let mut long = vec![None; last];
            long[i] = Some(mine.max(0.3 * least));
            ask(long)?
        }
        _ => l,
    };
    let wrong = l.faults().map(|(span, f, spot)| {
        let up = |p: Point3| t.moves.spots[spot].at[holds[span].group].point(p);
        let tag = |b: usize| world.bodies.get(b).map_or(0, |b| b.tag);
        let (what, at) = match f { Fault::Short(s) => (Trouble::Short(s), None), Fault::Caught(q) => (Trouble::Caught(tag(q.body)), Some(up(q.at))), Fault::Near(q) => (Trouble::Near(tag(q.body), q.gap), Some(up(q.at))), Fault::Bent(r, p) => (Trouble::Bent(r), Some(up(p))), Fault::NoWay => (Trouble::NoWay, None) };
        Wrong { what, span, spot, at }
    }).collect();
    // one that is pulled is bent at its plugs and cuts corners: that is no trouble of its own
    let mut wrong: Vec<Wrong> = wrong;
    let no_way = wrong.iter().any(|w| w.what == Trouble::NoWay);
    if no_way || wrong.iter().any(|w| matches!(w.what, Trouble::Short(_))) { wrong.retain(|w| if no_way { w.what == Trouble::NoWay } else { matches!(w.what, Trouble::Short(_)) }); }
    let mut run = Run { across: None, of: of.clone(), d: 2.0 * limits.r, allowed: limits.bend, usual: limits.bend, length: l.length(), spans: l.spans.iter().map(|s| (s.long, s.moves)).collect(), least: l.spans.iter().map(|s| s.least).sum(), bend: l.bend(), gap: l.gap(), wrong, travel: t.clone(), world: world.clone(), course: Course::Soft(l) };
    let home = &t.moves.spots[0].at;
    run.across = run.last(&run.line(home), home).map(|(a, b, (u, _))| b.inverse().direction(a.direction(u)));
    Some(run)
}

fn stiff(of: Of, c: &Cable, holds: &[Hold], t: Travel, world: Arc<World>, d: f64, bend: f64) -> Run {
    let g = holds[0].group;
    // all seen from the first point
    let spots: Vec<Vec<Transform>> = t.moves.spots.iter().map(|s| { let b = s.at[g].inverse(); s.at.iter().map(|q| q.then(&b)).collect() }).collect();
    let home = &spots[0];
    let mut wrong = vec![];
    let p: Vec<Point3> = holds.iter().map(|h| home[h.group].point(h.p)).collect();
    let all = world.bodies.iter().fold(Aabb3::from_points(p.iter().copied()), |b, q| b.union(boxed(q.skin.bounds(), &q.at.then(&home[q.group]))));
    let stand = world.stand_all(&spots, all.inflate(4.0 * bend));
    let rule = Rule { clear: d / 2.0 + c.gap.max(0.0), bend, between: if c.elbows { 0.5 * d } else { d } };
    let mut corners: Vec<Point3> = vec![p[0]];
    let mut out = holds[0].way.map(|w| home[g].direction(w));
    let n = holds.len() - 1;
    for i in 0..n {
        let to = holds[i + 1].way.map(|w| home[holds[i + 1].group].direction(w));
        let to = if i + 1 == n { to } else { None };
        let (a, b) = (Gate { p: *corners.last().unwrap_or(&p[i]), out }, Gate { p: p[i + 1], out: to });
        // along the axes if that goes, else straight across
        let l = lead(a, b, &world, home, &stand, rule).or_else(|| seek(a, b, &stand, all, Room { clear: rule.clear, straight: 1.1 * bend }).filter(|l| Pipe::new(l, bend).bends().tight.is_empty()));
        if l.is_none() { wrong.push(Wrong { what: Trouble::NoWay, span: i, spot: 0, at: None }); }
        let l = l.unwrap_or_else(|| vec![p[i], p[i + 1]]);
        out = l.windows(2).last().and_then(|w| (w[1] - w[0]).normalized());
        corners.extend(l.into_iter().skip(1));
    }
    // what has no way is only shown from point to point, and its bends mean nothing
    let lost = !wrong.is_empty();
    let pipe = Pipe::new(&corners, if lost { 0.5 * d } else { bend });
    let mut b = pipe.bends();
    if lost { b.tight.clear(); b.length = b.length.max(0.0); }
    for (k, lack) in b.tight.iter() { wrong.push(Wrong { what: Trouble::Tight(*lack), span: 0, spot: 0, at: pipe.corners.get(*k).copied() }); }
    // what moves against its first point can't be held by something stiff
    for (i, h) in holds.iter().enumerate().skip(1) { if let Some(spot) = spots.iter().position(|s| s[h.group].point(h.p).dist(p[i]) > 0.05) { wrong.push(Wrong { what: Trouble::Stiff, span: i - 1, spot, at: None }); break; } }
    // and what comes by has to leave it alone
    let line = pipe.line(6.0);
    let (mut gap, mut hit) = (f64::INFINITY, None);
    for (spot, s) in spots.iter().enumerate() {
        let st = world.stand(s, Aabb3::from_points(line.iter().copied()).inflate(rule.clear + 1.0));
        if st.is_empty() { continue; }
        for w in line.windows(2) { let k = (w[0].dist(w[1]) / (0.5 * d)).ceil().max(1.0) as usize; for j in 0..k {
            let q = w[0].lerp(w[1], j as f64 / k as f64);
            // beside its ends it is where it was put
            if q.dist(p[0]).min(q.dist(p[n])) < 1.5 * d { continue; }
            if let Some(w) = st.nearest(q, rule.clear + 1.0) && w.d - d / 2.0 < gap { gap = w.d - d / 2.0; hit = Some((world.bodies[w.body].tag, spot, q)); }
        } }
    }
    if let Some((tag, spot, q)) = hit && gap < c.gap - 0.1 && !wrong.iter().any(|w| matches!(w.what, Trouble::NoWay)) { let at = Some(t.moves.spots[spot].at[g].point(q)); wrong.push(Wrong { what: if gap < -0.02 { Trouble::Caught(tag) } else { Trouble::Near(tag, gap) }, span: 0, spot, at }); }
    // its ends come apart: nothing else matters before that
    if wrong.iter().any(|w| w.what == Trouble::Stiff) { wrong.retain(|w| w.what == Trouble::Stiff); }
    let bent = if b.bends.is_empty() { f64::INFINITY } else { bend };
    Run { across: None, of, d, allowed: bend, usual: bend, length: b.length, spans: vec![(b.length, false)], least: b.length, bend: bent, gap, wrong, travel: Arc::new(t), world, course: Course::Stiff { group: g, pipe } }
}
