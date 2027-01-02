//! What a script says about how its bodies move against each other: `join`, `couple`, `drive`, `clearance` and `assembly`.
//!
//! In a script every body stands where it belongs already, so a joint moves nothing: it says what may move from there. The bodies are only
//! built at the end of a script. What has to be looked up on them, such as the axis of a pin, is therefore looked up afterwards.
use crate::same::one_of_many;
use crate::words::{Given, place};
use app_doc::app_joint::{Assembly, CompId, Connector, How, JointId, Kind, Leg, Unit, Vec3};
use app_doc::assembly;
use app_doc::reel::Drive;
use app_gear::Sort;
use app_stage::Mesh;
use app_stage::touch::{Gap, Skin, Under};
use kern_math::{Aabb3, Transform};
use kern_occt::Body;
use kern_occt::show::{Fine, Shown, Sits, show};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub type Built = BTreeMap<u32, Arc<Vec<Body>>>;

/// The kinds of joints by name, the same as in the window.
pub const KINDS: [(&str, Kind); 8] = [
    ("fixed", Kind::Rigid), ("turns", Kind::Turning), ("slides", Kind::Sliding), ("turns and slides", Kind::Cylinder), ("flat", Kind::Flat), ("ball", Kind::Ball),
    ("screw", Kind::Screw { pitch: 1.0 }), ("slot", Kind::Slot),
];

#[derive(Clone, Debug)]
pub struct Join { pub a: Vec<Given>, pub b: Vec<Given>, pub kind: Kind, pub at: Option<[f64; 3]>, pub axis: Option<[f64; 3]>, pub lo: Option<f64>, pub hi: Option<f64>, pub name: String }
/// How far a joint goes for another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate { /** So many times as far. */ By(f64), /** Read off the shapes: as this sort, or as what fits best. */ Seen(Option<Sort>) }
#[derive(Clone, Copy, Debug)]
pub struct Tie { pub a: usize, pub b: usize, pub rate: Rate }
/// What a script calls them.
pub const TIES: [(&str, Sort); 4] = [("gears", Sort::Gears), ("belt", Sort::Belt), ("rack", Sort::Rack), ("cam", Sort::Cam)];
/// A movement whose distances are wanted.
#[derive(Clone, Debug)]
pub struct Check { pub joint: usize, pub to: Vec<f64>, /** Nothing may come nearer than this. */ pub gap: Option<f64>, pub steps: usize, /** The joints as they were said until then. */ pub joints: Joints }

/// All that was said about joints until now.
#[derive(Clone, Debug, Default)]
pub struct Joints {
    pub list: Vec<Join>,
    pub held: Vec<Given>,
    /// The second one follows the first.
    pub links: Vec<Tie>,
    /// Where joints stand, one after the other.
    pub set: Vec<(usize, Vec<f64>)>,
    /// What runs between them.
    pub cables: Vec<crate::cables::Lay>,
    /// Gaps that are watched for when every part is a bit off.
    pub gaps: Vec<Watch>,
}
/// A gap between two faces, each told by a place on it.
#[derive(Clone, Debug)]
pub struct Watch { pub name: String, pub ends: [Given; 2], pub at: [[f64; 3]; 2], pub min: Option<f64>, pub max: Option<f64>, /** So many of 1,000 may be off. */ pub out: Option<f64> }

/// The joints on real bodies.
pub struct Mech { pub asm: Assembly, /** For each body that was asked for. */ pub comps: Vec<CompId>, pub joints: Vec<JointId>, /** What the links were read off. */ pub drives: BTreeMap<u32, assembly::Drive> }

fn v(p: [f64; 3]) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
fn called(g: &Given) -> String { g.name.as_deref().unwrap_or("a body").to_string() }

impl Joints {
    pub fn is_empty(&self) -> bool { self.list.is_empty() }

    /// `bodies` stand as they were built, everything that a joint holds comes along.
    pub fn build(&self, bodies: &[Given], built: &Built) -> Result<Mech, String> {
        let mut all: Vec<Given> = bodies.to_vec();
        for g in self.list.iter().flat_map(|j| j.a.iter().chain(&j.b)) { if place(g, &all).is_none() { all.push(g.clone()); } }
        let mut asm = Assembly::new();
        let mut names: HashMap<String, usize> = HashMap::new();
        let comps: Vec<CompId> = all.iter().map(|g| { let n = called(g); let k = names.entry(n.clone()).or_default(); *k += 1; asm.part(if *k == 1 { n } else { format!("{n} {k}") }) }).collect();
        let of = |g: &Given| place(g, &all).map_or(0, |i| i);
        // who hangs together, however it moves: such a group needs one that stands still
        let mut group: Vec<usize> = (0..all.len()).collect();
        fn top(g: &mut [usize], mut i: usize) -> usize { while g[i] != i { g[i] = g[g[i]]; i = g[i]; } i }
        let mut firm: Vec<(usize, usize)> = vec![];
        for j in &self.list {
            for side in [&j.a, &j.b] { for g in &side[1..] { let p = (of(&side[0]), of(g)); if p.0 != p.1 && !firm.contains(&p) { firm.push(p); } } }
            let (a, b) = (of(&j.a[0]), of(&j.b[0]));
            let (x, y) = (top(&mut group, a), top(&mut group, b));
            group[x] = y;
        }
        for &(a, b) in &firm { let (x, y) = (top(&mut group, a), top(&mut group, b)); group[x] = y; }
        // what is held together moves as one: a group that carries its bodies
        let mut rig: Vec<usize> = (0..all.len()).collect();
        for &(a, b) in &firm { let (x, y) = (top(&mut rig, a), top(&mut rig, b)); rig[x.max(y)] = x.min(y); }
        let mut carries: Vec<CompId> = comps.clone();
        for i in 0..all.len() {
            let l: Vec<usize> = (0..all.len()).filter(|k| top(&mut rig, *k) == i).collect();
            if l.len() < 2 { continue; }
            // `leg_1` and `leg_2` are the leg, otherwise it is called after the first of them
            let own = |k: usize| one_of_many(all[k].name.as_deref().unwrap_or("a body")).to_string();
            let n = if l.iter().all(|k| own(*k) == own(i)) { own(i) } else { format!("{} and {} more", own(i), l.len() - 1) };
            let g = asm.part(n);
            asm.set_hollow(g, true).map_err(|e| e.why)?;
            for k in l { asm.nest(comps[k], Some(g)).map_err(|e| e.why)?; carries[k] = g; }
        }
        let mut stands: Vec<usize> = self.held.iter().filter_map(|g| place(g, &all)).collect();
        for i in 0..all.len() {
            let root = top(&mut group, i);
            if root != i || stands.clone().iter().any(|s| top(&mut group, *s) == root) { continue; }
            // the second side of a joint is the one that stays, and who never moves for another joint most of all
            let l: Vec<(usize, usize)> = self.list.iter().map(|j| (of(&j.a[0]), of(&j.b[0]))).filter(|p| top(&mut group, p.0) == root).collect();
            stands.push(l.iter().find(|p| !l.iter().any(|q| q.0 == p.1)).or(l.first()).map_or(i, |p| p.1));
        }
        for i in stands { asm.set_ground(carries[i], true).map_err(|e| e.why)?; }
        let mut joints = vec![];
        for j in &self.list {
            let wrong = |e: String| format!("{}: {e}", j.name);
            let (at, axis) = seat(j, built).map_err(wrong)?;
            let side = |g: &Given| Connector::along(carries[of(g)], at, axis);
            let mut ask = j.kind.between(side(&j.b[0]), side(&j.a[0])).name(j.name.clone()).flip(false);
            if j.kind.free() > 0 { ask = ask.limits_of(0, j.lo, j.hi); }
            joints.push(asm.tie(ask).map_err(|e| wrong(e.why.into()))?);
        }
        let mut drives = BTreeMap::new();
        for t in &self.links {
            let (x, y) = (&self.list[t.a], &self.list[t.b]);
            let wrong = |e: String| format!("{} and {}: {e}", x.name, y.name);
            let want = match t.rate { Rate::By(r) => { asm.link(joints[t.a], joints[t.b], r, Some(0.0)).map_err(|e| wrong(e.why.into()))?; continue } Rate::Seen(w) => w };
            let shapes = |j: &Join| -> Result<Vec<Mesh>, String> { Ok(j.a.iter().map(|g| seen(g, built)).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().map(|s| mesh(&s)).collect()) };
            let (sa, sb) = (shapes(x)?, shapes(y)?);
            fn stand(l: &[Mesh]) -> Vec<app_gear::Body<'_>> { l.iter().map(|m| app_gear::Body { mesh: m, at: Transform::IDENTITY }).collect() }
            let (ca, cb) = (carries[of(&x.a[0])], carries[of(&y.a[0])]);
            let l = app_gear::offers(&asm, ca, cb, &stand(&sa), &stand(&sb)).map_err(|e| wrong(e.into()))?;
            let o = match want {
                None => l.into_iter().find(|o| o.sure).ok_or_else(|| wrong("their shapes do not say how they drive each other, so say it: couple(j1,j2,-0.5)".into()))?,
                Some(s) => l.into_iter().find(|o| o.sort == s).ok_or_else(|| wrong(format!("they are no {}", TIES.iter().find(|t| t.1 == s).map_or("pair", |t| t.0))))?,
            };
            if let Some(w) = o.warn { return Err(wrong(w.into())); }
            // it stands where it was built, also where that leaves a gap to a cam
            let mut c = o.couple;
            c.offset = Some(match &c.how { How::Cam(law) => -law.look(0.0).0, _ => 0.0 });
            let l = asm.couple(c).map_err(|e| wrong(e.why.into()))?;
            drives.insert(l.number(), assembly::Drive { a: ca.number(), b: cb.number(), own: false, da: o.wheels.a, db: o.wheels.b });
        }
        let s = asm.solve();
        if !s.ok { return Err("the joints do not fit together as the bodies stand".into()); }
        for (j, to) in &self.set { for (k, to) in to.iter().enumerate() { asm.go(joints[*j].val(k as u8), *to).map_err(|e| format!("{}: {}", self.list[*j].name, e.why.english()))?; } }
        Ok(Mech { asm, comps: comps[..bodies.len()].to_vec(), joints, drives })
    }

    /// Shows by itself how it moves: each joint that has two ends once there and back, or a single one without ends all the way round.
    pub fn shows(&self) -> (Vec<Drive>, f64) {
        let leads = |i: usize| !self.links.iter().any(|l| l.b == i);
        let now = |i: usize| self.set.iter().rev().find(|s| s.0 == i).and_then(|s| s.1.first().copied()).unwrap_or(0.0);
        let (mut out, mut at) = (vec![], 0.0);
        let mut go = |joint: usize, to: f64| { out.push(Drive { joint: joint as u32, value: 0, to, from: at, until: at + 2.0 }); at += 2.0; };
        for (i, j) in self.list.iter().enumerate().filter(|(i, _)| leads(*i)) {
            if let (Some(lo), Some(hi)) = (j.lo, j.hi) && hi > lo { let n = now(i); go(i, if hi - n >= n - lo { hi } else { lo }); go(i, n); }
        }
        if out.is_empty() {
            let free: Vec<usize> = (0..self.list.len()).filter(|i| leads(*i) && matches!(self.list[*i].kind, Kind::Turning) && (self.list[*i].lo, self.list[*i].hi) == (None, None)).collect();
            if let [i] = free[..] { out.push(Drive { joint: i as u32, value: 0, to: now(i) + 360.0, from: 0.0, until: 4.0 }); at = 4.0; }
        }
        (out, at)
    }
}

pub(crate) fn fine(b: &Body) -> Result<Fine, String> { let s = b.bounds().map_err(|e| e.message)?.size().norm(); Ok(Fine { chord: (s / 4000.0).clamp(0.002, 0.2), turn: 0.1, small: 0.0 }) }
fn seen(g: &Given, built: &Built) -> Result<Vec<Shown>, String> {
    built.get(&g.id).ok_or_else(|| format!("{} was not built", called(g)))?.iter().map(|b| show(b, fine(b)?).map_err(|e| e.message)).collect()
}

/// Where a joint sits and which way its axis runs. What the script did not say is looked up on the two bodies.
fn seat(j: &Join, built: &Built) -> Result<(Vec3, Vec3), String> {
    if let Some(at) = j.at && (j.axis.is_some() || matches!(j.kind, Kind::Rigid | Kind::Ball)) { return Ok((v(at), j.axis.map_or(Vec3::Z, v))); }
    // it only slides, or does not move at all: where it sits makes no difference
    if matches!(j.kind, Kind::Rigid) { return Ok((Vec3::ZERO, Vec3::Z)); }
    if matches!(j.kind, Kind::Sliding | Kind::Flat) && let Some(a) = j.axis { return Ok((Vec3::ZERO, v(a))); }
    let all = |l: &[Given]| -> Result<Vec<Sits>, String> { Ok(l.iter().map(|g| seen(g, built)).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().flat_map(|s| s.faces.into_iter().map(|f| f.sits)).collect()) };
    let (a, b) = (all(&j.a)?, all(&j.b)?);
    let near = |p: Vec3| j.at.is_none_or(|q| p.dist(v(q)) < 1e-3);
    let pair = format!("{} and {}", called(&j.a[0]), called(&j.b[0]));
    match j.kind {
        Kind::Ball => {
            let mut l: Vec<(f64, Vec3)> = a.iter().flat_map(|x| b.iter().filter_map(move |y| if let (Sits::Sphere { o, r }, Sits::Sphere { o: p, r: s }) = (x, y) { (o.dist(*p) < 1e-3).then_some(((r - s).abs(), *o)) } else { None })).collect();
            l.sort_by(|x, y| x.0.total_cmp(&y.0));
            l.first().map(|f| (f.1, Vec3::Z)).ok_or_else(|| format!("{pair} have no ball in a socket, so say where it sits with at=[x,y,z]"))
        }
        Kind::Flat => {
            let l = a.iter().find_map(|x| b.iter().find_map(|y| if let (Sits::Plane { o, n }, Sits::Plane { o: p, n: m }) = (x, y) { (n.dot(*m) < -1.0 + 1e-9 && (*o - *p).dot(*n).abs() < 1e-3).then_some((*p, *m)) } else { None }));
            l.ok_or_else(|| format!("{pair} do not lie on each other, so say which way is up with axis=Z"))
        }
        _ => {
            // a round face in a round hole, and of several the pair that fits best
            let mut l: Vec<(f64, Vec3, Vec3)> = vec![];
            for x in &a { for y in &b {
                let (Sits::Cylinder { o, axis, r }, Sits::Cylinder { o: p, axis: d, r: s }) = (x, y) else { continue };
                let off = *p - *o;
                if axis.cross(*d).norm() < 1e-6 && (off - *axis * off.dot(*axis)).norm() < 1e-3 && j.axis.is_none_or(|w| v(w).cross(*axis).norm() < 1e-6 * v(w).norm()) && j.at.is_none_or(|q| { let c = v(q) - *o; near(v(q)) && (c - *axis * c.dot(*axis)).norm() < 1e-3 }) { l.push(((r - s).abs(), *p, *axis)); }
            } }
            l.sort_by(|x, y| x.0.total_cmp(&y.0));
            let Some(&(_, o, axis)) = l.first() else {
                return match j.at { Some(at) => Ok((v(at), Vec3::Z)), None => Err(format!("{pair} have no round face in a hole in common, so say where it turns with at=[x,y,z] and axis=Z")) };
            };
            // the way that is up, else to the right, else back: so that plus and minus can be foretold
            let up = [axis.z, axis.x, axis.y].into_iter().find(|c| c.abs() > 1e-6).unwrap_or(1.0);
            let axis = j.axis.map_or(if up < 0.0 { -axis } else { axis }, v);
            Ok((j.at.map_or(o, v), axis))
        }
    }
}

fn mesh(s: &Shown) -> Mesh {
    let v = (0..s.at.len()).map(|i| { let (p, n) = (s.at[i], s.out[i]); [p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, f32::from_bits(s.face[i])] }).collect();
    Mesh::new(v, s.tri.clone(), s.faces.len(), vec![])
}
/// The surface of a body as something that can touch.
pub(crate) fn skin(s: &Shown, chord: f64) -> Skin {
    let under = s.faces.iter().map(|f| (match f.sits {
        Sits::Plane { .. } => Under::Flat, Sits::Cylinder { o, axis, r } => Under::Cylinder { o, axis, r }, Sits::Cone { tip, axis, half } => Under::Cone { tip, axis, half },
        Sits::Sphere { o, r } => Under::Ball { o, r }, Sits::Torus { o, axis, major, minor } => Under::Ring { o, axis, major, minor }, Sits::Other => Under::Free,
    }, f.hollow)).collect();
    Skin { mesh: Arc::new(mesh(s)), under: Arc::new(under), chord }
}

/// Two bodies on the way, where they come nearest.
#[derive(Clone, Debug)]
pub struct Near { pub a: String, pub b: String, /** Below zero: so deep they run into each other. */ pub mm: f64, /** Where the joint stands then. */ pub when: f64, /** They touch before anything moves. */ pub always: bool }
pub struct Told { pub name: String, pub from: f64, pub to: f64, pub unit: &'static str, pub near: Vec<Near> }

/// Further apart than this nobody wants to know it.
const FAR: f64 = 20.0;

impl Check {
    /// Goes the way step by step and looks how near everything comes to each other. Bodies that a joint holds together are left out where
    /// they only touch, because that is what a joint is for.
    pub fn run(&self, bodies: &[Given], built: &Built) -> Result<Told, String> {
        let m = self.joints.build(bodies, built)?;
        let said = &self.joints.list[self.joint];
        let id = m.joints[self.joint];
        let begin: Vec<f64> = m.asm.joint(id).map(|j| j.values().iter().map(|v| v.now).collect()).unwrap_or_default();
        let to: Vec<f64> = if self.to.is_empty() { vec![said.hi.unwrap_or(if matches!(said.kind.values().first(), Some((Unit::Degrees, _))) { begin[0] + 360.0 } else { return Err(format!("{}: say how far with to=", said.name)) })] } else { self.to.clone() };
        let n = self.steps;
        let legs: Vec<Leg> = (1..=n).map(|i| Leg { to: to.iter().enumerate().map(|(k, t)| (id.val(k as u8), begin[k] + (t - begin[k]) * i as f64 / n as f64)).collect(), seconds: 1.0, even: true }).collect();
        // the far end first: whether it can go there at all
        let mut asm = m.asm.clone();
        for (k, t) in to.iter().enumerate() { asm.go(id.val(k as u8), *t).map_err(|e| format!("{}: {}", said.name, e.why.english()))?; }
        let track = m.asm.motion(&legs, 30.0).map_err(|e| format!("{}: {}", said.name, e.why.english()))?;
        asm = m.asm.clone();
        let mut rows: Vec<Vec<Transform>> = vec![];
        for i in 0..=n { track.show(&mut asm, track.seconds() * i as f64 / n as f64); rows.push(m.comps.iter().map(|c| asm.world(*c).transform()).collect()); }

        let mut skins: Vec<(usize, Skin)> = vec![];
        for (i, g) in bodies.iter().enumerate() { for b in built.get(&g.id).into_iter().flat_map(|l| l.iter()) { let f = fine(b)?; skins.push((i, skin(&show(b, f).map_err(|e| e.message)?, f.chord))); } }
        let tied = |a: usize, b: usize| self.joints.list.iter().any(|j| { let s = |l: &[Given], i: usize| l.iter().any(|g| place(g, bodies) == Some(i)); (s(&j.a, a) && s(&j.b, b)) || (s(&j.a, b) && s(&j.b, a)) });
        let alike = |a: &Transform, b: &Transform| [Vec3::ZERO, Vec3::X * 100.0, Vec3::Y * 100.0, Vec3::Z * 100.0].iter().all(|p| a.point(*p).dist(b.point(*p)) < 1e-6);
        let rel = |r: &[Transform], a: usize, b: usize| r[b].then(&r[a].inverse());
        // only what moves against each other
        let pairs: Vec<(usize, usize)> = (0..skins.len()).flat_map(|p| (p + 1..skins.len()).map(move |q| (p, q))).filter(|&(p, q)| { let (a, b) = (skins[p].0, skins[q].0); a != b && rows.iter().any(|r| !alike(&rel(r, a, b), &rel(&rows[0], a, b))) }).collect();
        let boxed = |s: &Skin, t: &Transform| { let mut b = Aabb3::EMPTY; if !s.mesh.bounds.is_empty() { b = Aabb3::from_points(app_stage::corners(s.mesh.bounds).map(|p| t.point(p))); } b };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let look = || {
            let mut out: Vec<Near> = vec![];
            while let Some(&(p, q)) = pairs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let ((a, s), (b, t)) = (&skins[p], &skins[q]);
                let mut best: Option<(f64, usize)> = None;
                let mut always = false;
                let tied = tied(*a, *b);
                for (i, r) in rows.iter().enumerate() {
                    let most = best.map_or(FAR, |b| b.0.max(0.0));
                    let (x, y) = (boxed(s, &r[*a]), boxed(t, &r[*b]));
                    let out_by = (0..3).map(|k| { let g = |b: &Aabb3| [[b.min.x, b.max.x], [b.min.y, b.max.y], [b.min.z, b.max.z]][k]; let (x, y) = (g(&x), g(&y)); (y[0] - x[1]).max(x[0] - y[1]) }).fold(f64::MIN, f64::max);
                    if out_by > most { continue; }
                    let to = rel(r, *a, *b);
                    let mm = if let Some(h) = s.touch(t, &to, false) { -h.depth } else if tied { continue } else { match s.gap(t, &to, most.max(1e-9)) { Some(Gap { mm, .. }) => mm, None => continue } };
                    if i == 0 && mm <= 0.0 { always = true; }
                    if best.is_none_or(|b| mm < b.0) { best = Some((mm, i)); }
                }
                if let Some((mm, i)) = best { out.push(Near { a: called(&bodies[*a]), b: called(&bodies[*b]), mm, when: begin[0] + (to[0] - begin[0]) * i as f64 / n as f64, always }); }
            }
            out
        };
        let many = std::thread::available_parallelism().map_or(2, |n| n.get()).min(pairs.len().max(1));
        let mut near: Vec<Near> = std::thread::scope(|s| { let l: Vec<_> = (0..many).map(|_| s.spawn(look)).collect(); l.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect() });
        near.sort_by(|x, y| x.mm.total_cmp(&y.mm).then_with(|| (&x.a, &x.b).cmp(&(&y.a, &y.b))));
        let unit = if matches!(said.kind.values().first(), Some((Unit::Degrees, _))) { "°" } else { " mm" };
        Ok(Told { name: said.name.clone(), from: begin[0], to: to[0], unit, near })
    }
}
impl Told {
    /// What a person wants to read: what runs into each other, and what comes nearest.
    pub fn lines(&self) -> Vec<String> {
        let n = |v: f64| format!("{}", (v * 100.0).round() / 100.0 + 0.0);
        let (hits, clear): (Vec<&Near>, Vec<&Near>) = self.near.iter().partition(|q| q.mm < 0.0);
        let head = format!("{} from {} to {}{}", self.name, n(self.from), n(self.to), self.unit);
        let mut out = vec![match (hits.len(), clear.first()) { (0, None) => format!("{head}: nothing comes nearer than {FAR} mm"), (0, Some(c)) => format!("{head}: nothing touches, the nearest is {} mm", n(c.mm)), (h, _) => format!("{head}: {h} {} run into each other", if h == 1 { "pair" } else { "pairs" }) }];
        for q in &hits { out.push(format!("  {} runs {} mm into {} at {}{}{}", q.a, n(-q.mm), q.b, n(q.when), self.unit, if q.always { ", and does so before it moves" } else { "" })); }
        for q in clear.iter().take(5) { out.push(format!("  {} and {}: {} mm at {}{}", q.a, q.b, n(q.mm), n(q.when), self.unit)); }
        if clear.len() > 5 { out.push(format!("  {} more pairs further apart", clear.len() - 5)); }
        out
    }
}

