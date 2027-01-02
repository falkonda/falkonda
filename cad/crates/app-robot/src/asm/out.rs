//! From an assembly to a robot. What cannot move against each other becomes one link, and the joints between those become the tree that every
//! simulator asks for. Joints that close a loop are told apart, because most simulators want to know them apart.
use ecad_say::{Said, say};
use super::{heavy, small, v3};
use crate::{Drives, Heavy, Joint, Kind, Link, Loop, MM, Motor, Piece, Robot, Shape, Stance, Tie, beside, fit, skin};
use app_doc::assembly::Assembly;
use app_doc::robot::{self as doc, Form, Touch};
use app_joint::{CompId, Connector, Kind as Way, Place};
use app_mesh::Mesh;
use kern_math::Vec3;
use kern_occt::kern_mesh;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

/// Something that is seen of a component, in mm as it stands in there. Equal ones share their triangles, and then a file too.
#[derive(Clone, Debug)]
pub struct Skin { pub comp: u32, pub name: String, pub color: [f64; 4], pub mesh: Arc<Mesh> }

/// What touches, where nobody has said it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Touches {
    /// A box, a cylinder, a ball or a capsule where one fits well, else a skin around it.
    #[default]
    Simple,
    /// A tight skin around each body.
    Hull,
    /// Several of them, so that hollows stay hollow.
    Hulls,
    /// The same triangles that are seen.
    Same,
    Nothing,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    pub touches: Touches,
    /// Nothing holds it: it can walk away and fall over.
    pub free: bool,
    /// Every joint gets a motor that holds it where it is told, if no motor is known at all.
    pub motors: bool,
}
impl Default for How { fn default() -> Self { Self { touches: Touches::Simple, free: false, motors: true } } }

/// Who hangs together.
struct Sets { up: Vec<usize>, /** One of them has to be a link of its own. */ own: Vec<bool> }
impl Sets {
    fn top(&mut self, i: usize) -> usize { let mut i = i; while self.up[i] != i { self.up[i] = self.up[self.up[i]]; i = self.up[i]; } i }
    fn join(&mut self, a: usize, b: usize) { let (a, b) = (self.top(a), self.top(b)); if a != b { let (a, b) = (a.min(b), a.max(b)); self.up[b] = a; self.own[a] |= self.own[b]; } }
}
/// One thing a joint does, about or along an axis through the origin of its first side. `k` is its number there.
#[derive(Clone, Copy)]
struct Step { kind: Kind, axis: Vec3, k: usize }
const DEG: f64 = 180.0 / std::f64::consts::PI;

/// A name that all simulators take.
fn word(s: &str, or: &str) -> String { let s: String = s.trim().chars().map(|c| if c.is_alphanumeric() || "_-./".contains(c) { c } else { '_' }).collect(); if s.is_empty() { or.into() } else { s } }

/// Gears that share wheels, as in a planetary gear, say what each joint does only all together. This works out which joints lead, and gives each
/// other one what it does by those alone. What a simulator can take as it is stays as it was said.
fn settled(ties: Vec<Tie>, motor: &[usize]) -> Vec<Tie> {
    let n = ties.iter().flat_map(|t| t.of.iter().map(|o| o.0).chain([t.to])).max().map_or(0, |m| m + 1);
    let mut set = Sets { up: (0..n).collect(), own: vec![false; n] };
    for t in &ties { for o in &t.of { set.join(t.to, o.0); } }
    let mut by: BTreeMap<usize, Vec<Tie>> = BTreeMap::new();
    for t in ties { by.entry(set.top(t.to)).or_default().push(t); }
    let mut out = vec![];
    for (_, l) in by {
        // each follows only one, and nobody follows two or in a circle
        let up = |j: usize| l.iter().find(|t| t.to == j).map(|t| t.of[0].0);
        let circle = |j: usize| { let mut o = up(j); for _ in 0..l.len() { if o == Some(j) { return true; } o = o.and_then(up); } false };
        if l.iter().enumerate().all(|(i, t)| t.of.len() == 1 && !circle(t.to) && !motor.contains(&t.to) && l[..i].iter().all(|s| s.to != t.to)) { out.extend(l); continue; }
        // led ones and those that only lead come last, so that they are left over
        let mut cols: Vec<usize> = vec![];
        let mut add = |j: usize| if !cols.contains(&j) { cols.push(j) };
        for t in &l { add(t.to); }
        for t in &l { for o in t.of.iter().skip(1) { add(o.0); } }
        for t in &l { add(t.of[0].0); }
        cols.sort_by_key(|j| motor.contains(j));
        let w = cols.len();
        let mut rows: Vec<Vec<f64>> = l.iter().map(|t| { let mut v = vec![0.0; w + 1]; for (k, c) in cols.iter().enumerate() { if *c == t.to { v[k] += 1.0; } for o in &t.of { if o.0 == *c { v[k] -= o.1; } } } v[w] = t.plus; v }).collect();
        let mut from = 0;
        let mut held = vec![];
        for k in 0..w {
            let Some(p) = (from..rows.len()).max_by(|a, b| rows[*a][k].abs().total_cmp(&rows[*b][k].abs())).filter(|p| rows[*p][k].abs() > 1e-9) else { continue };
            rows.swap(from, p);
            let f = rows[from][k];
            for v in &mut rows[from] { *v /= f; }
            let lead = rows[from].clone();
            for (i, row) in rows.iter_mut().enumerate() { let f = row[k]; if i != from && f != 0.0 { for (v, l) in row.iter_mut().zip(&lead) { *v -= f * l; } } }
            held.push(k);
            from += 1;
        }
        for (row, k) in rows.iter().zip(&held) { out.push(Tie { to: cols[*k], of: (0..w).filter(|i| i != k && row[*i].abs() > 1e-9).map(|i| (cols[i], -row[i])).collect(), plus: row[w] }); }
    }
    out
}

/// `weights` is what the components weigh by their materials, for those of which nothing else is known.
pub fn out(a: &Assembly, skins: &[Skin], weights: &[(u32, Heavy)], how: &How) -> Result<Robot, Said> {
    let m = &a.mech;
    let comps = m.components();
    if comps.is_empty() { return Err(say!("there is nothing in this assembly")); }
    let index: HashMap<CompId, usize> = comps.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    // the last one is the ground itself
    let ground = comps.len();
    let mut s = Sets { up: (0..=ground).collect(), own: comps.iter().map(|c| a.robot.limb(c.id.number()).own).chain([false]).collect() };
    for (i, c) in comps.iter().enumerate() {
        if let Some(h) = c.holder.and_then(|h| m.component(h)) { if !h.flexible || c.ground { s.join(i, index[&h.id]); } } else if c.ground && !s.own[i] { s.join(i, ground); }
    }
    let on = |c: &Connector| if c.on == CompId::GROUND { Some(ground) } else { index.get(&c.on).copied() };
    let live: Vec<(&app_joint::Joint, usize, usize)> = m.joints().iter().filter(|j| j.on).filter_map(|j| Some((j, on(&j.a)?, on(&j.b)?))).collect();
    for (j, x, y) in &live { if j.kind == Way::Rigid { let (x, y) = (s.top(*x), s.top(*y)); if !(s.own[x] && s.own[y]) { s.join(x, y); } } }

    // every set that has something to say is a link, called after its own one, or else after the heaviest thing in it
    let mut r = Robot { name: a.name.clone(), ..Robot::default() };
    let weight = |c: u32| a.robot.heft(c).map(heavy).or_else(|| weights.iter().find(|w| w.0 == c).map(|w| w.1)).filter(|h| h.mass > 0.0);
    let mut sets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..comps.len() { sets.entry(s.top(i)).or_default().push(i); }
    let tied: Vec<usize> = live.iter().flat_map(|(_, x, y)| { let (x, y) = (s.top(*x), s.top(*y)); if x == y { vec![] } else { vec![x, y] } }).collect();
    let base = s.top(ground);
    let mut link_of: HashMap<usize, usize> = HashMap::new();
    // where each link stands, in mm
    let mut frame: Vec<Place> = vec![];
    let mut files: HashMap<usize, PathBuf> = HashMap::new();
    let mut open: Vec<String> = vec![];
    for (top, list) in &sets {
        let shown = |i: &usize| skins.iter().any(|k| k.comp == comps[*i].id.number());
        if !tied.contains(top) && !list.iter().any(|i| shown(i) || s.own[*i] || weight(comps[*i].id.number()).is_some()) { continue; }
        let chief = list.iter().copied().find(|i| a.robot.limb(comps[*i].id.number()).own).or_else(|| list.iter().copied().filter(|i| shown(i)).max_by(|x, y| { let w = |i: &usize| weight(comps[*i].id.number()).map_or(0.0, |h| h.mass); w(x).total_cmp(&w(y)).then(y.cmp(x)) })).unwrap_or(list[0]);
        let c = &comps[chief];
        let limb = a.robot.limb(c.id.number());
        let home = m.world(c.id);
        let mut l = Link { name: r.free_link(&word(&c.name, "link")), between: limb.between, ..Link::default() };
        for i in list {
            let id = comps[*i].id;
            let n = id.number();
            let at = small(&if *i == chief { Place::HOME } else { m.world(id).then(&home.inverse()) });
            if let Some(h) = weight(n) { let h = h.moved(&at); l.heavy = Some(l.heavy.map_or(h, |o| o.plus(&h))); } else if skins.iter().any(|k| k.comp == n) && !a.robot.limb(n).own { open.push(comps[*i].name.clone()); }
            let touch = a.robot.limb(n).touch;
            for k in skins.iter().filter(|k| k.comp == n) {
                let key = Arc::as_ptr(&k.mesh) as usize;
                let part = fit::exact(&k.mesh);
                let plain = part.is_some() && !matches!(part, Some((_, Shape::Capsule { .. })));
                let name = word(&k.name, "body");
                let shape = |r: &mut Robot, files: &mut HashMap<usize, PathBuf>| {
                    let file = files.entry(key).or_insert_with(|| file(r, &if k.name.is_empty() { comps[*i].name.clone() } else { k.name.clone() }, &k.mesh)).clone();
                    Shape::Mesh { file, scale: [1.0 / MM; 3] }
                };
                let (q, sh) = match part { Some((q, sh)) => (small(&q).then(&at), sh), None => (at, shape(&mut r, &mut files)) };
                l.looks.push(Piece { color: Some(k.color), ..Piece::new(name.clone(), q, sh.clone()) });
                if touch.is_some() { continue; }
                match how.touches {
                    Touches::Nothing => {}
                    Touches::Same => l.hits.push(Piece::new(name, q, sh)),
                    _ if plain => l.hits.push(Piece::new(name, q, sh)),
                    t => {
                        let list = match t { Touches::Hulls => skin::hulls(&k.mesh, 16), _ => skin::hull(&k.mesh.corners).into_iter().collect() };
                        for (n, h) in list.into_iter().enumerate() {
                            let (q, sh) = match (t == Touches::Simple).then(|| fit::around(&h)).flatten() {
                                Some((q, sh)) => (small(&q).then(&at), sh),
                                None => (at, Shape::Mesh { file: file(&mut r, &format!("{}_touch", if k.name.is_empty() { &comps[*i].name } else { &k.name }), &fit::fewer(&h)), scale: [1.0 / MM; 3] }),
                            };
                            l.hits.push(Piece::new(if n == 0 { name.clone() } else { format!("{name}_{}", n + 1) }, q, sh));
                        }
                    }
                }
            }
            for t in touch.iter().flatten() {
                let q = Place { at: v3(t.at), turn: t.turn };
                let Some(sh) = form(a, t, &mut r, &comps[*i].name) else { continue };
                l.hits.push(Piece { grip: t.grip, ..Piece::new(word(&t.name, ""), small(&q).then(&at), sh) });
            }
        }
        link_of.insert(*top, r.links.len());
        let i = r.links.len();
        if *top == base || list.iter().any(|i| comps[*i].ground && comps[*i].holder.is_none()) || (!tied.contains(top) && !list.iter().any(|i| a.runs.loose.contains(&comps[*i].id.number()))) { r.stands.insert(i, small(&home)); } else { r.loose.push(i); r.stands.insert(i, small(&home)); }
        frame.push(home);
        r.links.push(l);
    }
    // a joint may hold on to the ground itself, with nothing standing there
    if tied.contains(&base) && !link_of.contains_key(&base) { link_of.insert(base, r.links.len()); r.stands.insert(r.links.len(), Place::HOME); frame.push(Place::HOME); let name = r.free_link("world"); r.links.push(Link { name, ..Link::default() }); }
    if r.links.is_empty() { return Err(say!("nothing in this assembly has a shape")); }
    if let Some(n) = open.first() { r.note(if open.len() == 1 { say!("Nobody has said what {n} is made of, so it weighs nothing there. Choose its material.") } else { say!("Nobody has said what {} parts are made of, such as {n}, so they weigh nothing there. Choose their materials.", open.len()) }); }

    // the tree: joints that can close a loop as well come last, so that as few as possible of the others have to
    let mut left: Vec<(&app_joint::Joint, usize, usize)> = live.iter().filter_map(|(j, x, y)| { let (x, y) = (link_of.get(&s.top(*x))?, link_of.get(&s.top(*y))?); (x != y).then_some((*j, *x, *y)) }).collect();
    left.sort_by_key(|(j, ..)| matches!(j.kind, Way::Rigid | Way::Ball | Way::Turning));
    let mut t = Sets { up: (0..r.links.len()).collect(), own: vec![false; r.links.len()] };
    let fixed = |r: &Robot, i: usize| !r.loose.contains(&i);
    // two that stand on the ground are held already
    let mut firm = r.links.len();
    for i in 0..r.links.len() { if fixed(&r, i) { if firm < r.links.len() && !r.links[i].name.is_empty() { t.join(firm, i); } else { firm = i; } } }
    let (mut tree, mut loops) = (vec![], vec![]);
    for (j, x, y) in left { if t.top(x) == t.top(y) { loops.push((j, x, y)); } else { t.join(x, y); tree.push((j, x, y)); } }
    tree.sort_by_key(|(j, ..)| m.joints().iter().position(|q| q.id == j.id));
    // which side is nearer to where all begins
    let mut near = vec![usize::MAX; r.links.len()];
    let mut line: Vec<usize> = (0..near.len()).filter(|i| fixed(&r, *i)).collect();
    for i in &line { near[*i] = 0; }
    let mut at = 0;
    for i in 0..=near.len() {
        while at < line.len() { let l = line[at]; at += 1; for (_, x, y) in &tree { let o = if *x == l { *y } else if *y == l { *x } else { continue }; if near[o] == usize::MAX { near[o] = near[l] + 1; line.push(o); } } }
        // nothing holds this one: it begins with the first link that is no second side of a joint
        if i < near.len() && near[i] == usize::MAX { let set = t.top(i); let first = (i..near.len()).filter(|k| t.top(*k) == set).find(|k| !tree.iter().any(|(_, _, y)| y == k)).unwrap_or(i); near[first] = 0; line.push(first); }
    }
    let side = |c: &Connector, l: usize, frame: &[Place]| -> Place {
        let f = c.frame().map_or(Place::HOME, |f| Place::from_frame(&f));
        small(&if c.on == CompId::GROUND { f.then(&frame[l].inverse()) } else { f.then(&m.world(c.on)).then(&frame[l].inverse()) })
    };
    // by joint and which of its numbers: the joint there, and how much one of ours is
    let mut nums: HashMap<(u32, usize), (usize, usize)> = HashMap::new();
    let mut balls: HashMap<u32, (usize, Place, bool)> = HashMap::new();
    for (j, x, y) in &tree {
        let back = near[*x] > near[*y];
        joint(&mut r, a, j, (*x, *y), [side(&j.a, *x, &frame), side(&j.b, *y, &frame)], back, None, &mut nums, &mut balls);
    }
    for (j, x, y) in &loops {
        let at = [side(&j.a, *x, &frame), side(&j.b, *y, &frame)];
        let name = r.free_joint(&word(&j.name, "loop"));
        if fixed(&r, *x) && fixed(&r, *y) && near[*x] == 0 && near[*y] == 0 { continue; }
        // how it is seated is part of the second side
        let mut at = [at[0], seat(j).inverse().then(&at[1])];
        at[0] = Place::shift(0.0, 0.0, j.offset / MM).then(&at[0]);
        match j.kind {
            Way::Rigid | Way::Ball | Way::Turning => r.loops.push(Loop { name, a: *x, b: *y, at, firm: j.kind != Way::Ball, turns: j.kind == Way::Turning }),
            // it moves in a way that no loop knows: a small thing in between moves so, and is held to the other side
            _ => {
                let l = r.links.len();
                let n = r.free_link(&format!("{name}_end"));
                r.links.push(Link { name: n, between: true, ..Link::default() });
                joint(&mut r, a, j, (*x, l), [side(&j.a, *x, &frame), seat(j)], false, Some(Place::HOME), &mut nums, &mut balls);
                r.loops.push(Loop { name, a: l, b: *y, at: [seat(j).inverse().then(&seat(j)), side(&j.b, *y, &frame)], firm: true, turns: false });
            }
        }
    }
    if !r.loops.is_empty() { r.note(say!("One joint closes a loop. ROS knows none, so there it is left out.|{n} joints close a loop. ROS knows none, so there they are left out.", n = r.loops.len())); }
    // links that hang on something do not stand anywhere
    let held: Vec<usize> = r.joints.iter().map(|j| j.child).collect();
    r.stands.retain(|l, p| !held.contains(l) && *p != Place::HOME);
    r.loose.retain(|l| !held.contains(l));
    if how.free { r.loose = r.roots().into_iter().filter(|l| r.links[*l].name != "world" || !r.links[*l].looks.is_empty()).collect(); }

    // gears, belts and racks: each says what number of a joint follows which others
    let mut ties: Vec<Tie> = vec![];
    for l in m.links().iter().filter(|l| l.on) {
        let find = |v: app_joint::Val| nums.get(&(v.joint.number(), v.k as usize)).copied().filter(|n| n.1 == 0).map(|n| n.0);
        let Some(t) = find(l.to) else { continue };
        if matches!(l.how, app_joint::How::Cam(_)) { let n = r.joints[t].name.clone(); r.note(say!("{n} is moved by a cam, and simulators know no cams. It moves by itself there.")); continue; }
        let u = |j: usize| if r.joints[j].kind == Kind::Slide { MM } else { DEG };
        let of: Option<Vec<(usize, f64)>> = [(l.from, l.ratio)].iter().chain(&l.with).map(|(v, by)| find(*v).map(|f| (f, by * u(f) / u(t)))).collect();
        match of { Some(of) => ties.push(Tie { to: t, of, plus: l.offset / u(t) }), None => { let n = r.joints[t].name.clone(); r.note(say!("What {n} goes along with is no link there, so it moves by itself.")); } }
    }
    let motor: Vec<usize> = a.runs.leads.iter().filter_map(|l| nums.get(&(l.joint.0, l.joint.1 as usize)).map(|n| n.0)).collect();
    for t in settled(ties, &motor) {
        match t.of[..] {
            [] => { (r.joints[t.to].lo, r.joints[t.to].hi) = (Some(t.plus), Some(t.plus)); let n = r.joints[t.to].name.clone(); r.note(say!("Its gears hold {n} where it is.")); }
            [(f, by)] => r.joints[t.to].follows = Some((f, by, t.plus)),
            _ => r.ties.push(t),
        }
    }
    let stance = |p: &app_doc::assembly::Pose| {
        let mut by: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
        for ((j, k), v) in &p.at { if let Some((n, slot)) = nums.get(&(*j, *k as usize)) { let q = &r.joints[*n]; let len = q.free(); let v = v / if q.kind == Kind::Slide || q.kind == Kind::Plane && *slot < 2 { MM } else { DEG }; if let Some(o) = by.entry(*n).or_insert_with(|| vec![0.0; len]).get_mut(*slot) { *o = v; } } }
        for (j, (n, to, back)) in &balls {
            let v = |k: u32| p.at.get(&(*j, k)).copied().unwrap_or(0.0);
            if !p.at.contains_key(&(*j, 0)) { continue; }
            // as our joint turns it, seen from the link that hangs there
            let one = |ax: Vec3, d: f64| Place::turned(Vec3::ZERO, ax, d).unwrap_or(Place::HOME);
            let t = one(Vec3::Z, v(2)).then(&one(Vec3::Y, v(1))).then(&one(Vec3::X, v(0)));
            let t = to.then(&if *back { t.inverse() } else { t }).then(&to.inverse());
            by.insert(*n, xyz(&t).to_vec());
        }
        Stance { name: word(&p.name, "pose"), at: by.into_iter().collect() }
    };
    let mut stances: Vec<Stance> = a.poses.iter().map(stance).collect();
    let now = a.pose("as_drawn");
    if stances.is_empty() && !a.robot.limbs.values().any(|l| l.own) && now.at.values().any(|v| v.abs() > 1e-9) { stances.push(stance(&now)); }
    r.stances = stances;
    for (x, y) in &a.meant {
        let l = |c: &u32| index.get(&CompId::new(*c)).map(|i| s.up[*i]).and_then(|t| { let mut t = t; while s.up[t] != t { t = s.up[t]; } link_of.get(&t).copied() });
        if let (Some(x), Some(y)) = (l(x), l(y)) && x != y && !r.apart.contains(&(x, y)) { r.apart.push((x, y)); }
    }
    motors(&mut r, a, how, &nums);
    r.check()?;
    Ok(r)
}

/// Its own triangles as a file.
fn file(r: &mut Robot, name: &str, m: &Mesh) -> PathBuf {
    let base = crate::pack::plain(name);
    let n = crate::free(&base, |n| r.made.iter().any(|f| f.0.file_stem().is_some_and(|s| s.to_string_lossy() == n)));
    let p = PathBuf::from(format!("{n}.stl"));
    r.made.push((p.clone(), skin::stl(m, 1.0)));
    p
}
fn form(a: &Assembly, t: &Touch, r: &mut Robot, name: &str) -> Option<Shape> {
    Some(match &t.form {
        Form::Box(s) => Shape::Box(s.map(|v| v / MM)), Form::Cylinder([q, l]) => Shape::Cylinder { r: q / MM, l: l / MM }, Form::Capsule([q, l]) => Shape::Capsule { r: q / MM, l: l / MM }, Form::Ball(q) => Shape::Ball { r: q / MM }, Form::Egg(s) => Shape::Ellipsoid(s.map(|v| v / MM)),
        Form::Net(n) => {
            let m = kern_mesh::unpack(a.robot.nets.get(n)?)?;
            let b = skin::stl(&Mesh { corners: m.p, triangles: m.t }, 1.0);
            let file = match r.made.iter().find(|f| f.1 == b) { Some(f) => f.0.clone(), None => { let n = crate::free(&crate::pack::plain(&format!("{name}_touch")), |n| r.made.iter().any(|f| f.0.file_stem().is_some_and(|s| s.to_string_lossy() == n))); let p = PathBuf::from(format!("{n}.stl")); r.made.push((p.clone(), b)); p } };
            Shape::Mesh { file, scale: [1.0 / MM; 3] }
        }
    })
}

/// From the first side of a joint to the second one while its numbers are 0, without the offset: the second as it stands in the first.
fn seat(j: &app_joint::Joint) -> Place {
    let t = Place::turned(Vec3::ZERO, Vec3::Z, j.start).unwrap_or(Place::HOME);
    if j.flip { Place::turned(Vec3::ZERO, Vec3::X, 180.0).unwrap_or(Place::HOME).then(&t) } else { t }
}
/// The turn as one about x, y and z, in this order: what a ball counts.
fn xyz(p: &Place) -> [f64; 3] {
    let (x, y, z) = (p.dir(Vec3::X), p.dir(Vec3::Y), p.dir(Vec3::Z));
    // Rx Ry Rz = [cy cz, -cy sz, sy; ..; .., sx.., cx cy]
    let b = z.x.clamp(-1.0, 1.0).asin();
    if z.x.abs() > 1.0 - 1e-12 { return [x.y.atan2(y.y), b, 0.0]; }
    [(-z.y).atan2(z.z), b, (-y.x).atan2(x.x)]
}

/// Puts a joint into the tree. `at` is where its two sides are in their links. Turned `back`, the first side hangs on the second.
#[allow(clippy::too_many_arguments)]
fn joint(r: &mut Robot, a: &Assembly, j: &app_joint::Joint, (x, y): (usize, usize), at: [Place; 2], back: bool, _own: Option<Place>, nums: &mut HashMap<(u32, usize), (usize, usize)>, balls: &mut HashMap<u32, (usize, Place, bool)>) {
    let muscle = a.robot.muscle(j.id.number());
    let (px, py, pz) = (Vec3::X, Vec3::Y, Vec3::Z);
    // what it does, the first one nearest to the second side
    let one = |kind, axis, k| Step { kind, axis, k };
    let mut steps = match j.kind {
        Way::Rigid => vec![one(Kind::Fixed, pz, 0)],
        Way::Turning => vec![one(Kind::Turn, pz, 0)],
        Way::Sliding => vec![one(Kind::Slide, pz, 0)],
        Way::Cylinder => vec![one(Kind::Turn, pz, 1), one(Kind::Slide, pz, 0)],
        Way::Flat => vec![one(Kind::Turn, pz, 2), one(Kind::Slide, py, 1), one(Kind::Slide, px, 0)],
        Way::Ball => vec![one(Kind::Ball, pz, 0)],
        Way::Screw { pitch } => vec![one(Kind::Screw { pitch: pitch / MM }, pz, 0)],
        Way::Slot => vec![one(Kind::Turn, pz, 1), one(Kind::Slide, px, 0)],
    };
    let shift = Place::shift(0.0, 0.0, j.offset / MM);
    // from the link that hangs to where its numbers count, and from there to the one that holds it
    let (parent, child, to, from) = if back { (y, x, at[0].inverse().then(&shift.inverse()), seat(j).inverse().then(&at[1])) } else { (x, y, at[1].inverse().then(&seat(j)), shift.then(&at[0])) };
    if back { steps.reverse(); for s in &mut steps { s.axis = -s.axis; } }
    // a plane is one joint where both count the same way in it
    let inner = to.inverse();
    if j.kind == Way::Flat && !back { let ax = inner.dir(pz); if (beside(ax).0 - inner.dir(px)).norm() < 1e-9 { steps = vec![one(Kind::Plane, pz, 0)]; } }
    let name = word(&j.name, "joint");
    let count = steps.len();
    let mut parent = parent;
    let mut from = from;
    // the first link of the chain is the one that holds, so the last thing done comes first
    for (n, s) in steps.iter().rev().enumerate() {
        let last = n + 1 == count;
        let next = if last { child } else { let l = r.links.len(); let n = r.free_link(&format!("{name}_{}", ["a", "b"][n.min(1)])); r.links.push(Link { name: n, between: true, ..Link::default() }); l };
        let called = r.free_joint(&if count == 1 { name.clone() } else { format!("{name}_{}", match (s.kind, s.axis.x.abs() > 0.5, s.axis.y.abs() > 0.5) { (Kind::Turn, ..) => "turn", (_, true, _) => "x", (_, _, true) => "y", _ => "slide" }) });
        let i = r.joints.len();
        let mut q = Joint::new(called, s.kind, parent, next, if last { to.then(&from) } else { from });
        if last { q.axis = inner.dir(s.axis); q.on = inner.at; if matches!(q.kind, Kind::Fixed) { q.axis = Vec3::Z; q.on = Vec3::ZERO; } } else { q.axis = s.axis; }
        // what is only a rounding away from an axis is on it
        for v in [&mut q.axis.x, &mut q.axis.y, &mut q.axis.z] { if (*v - v.round()).abs() < 1e-14 { *v = v.round(); } }
        for v in [&mut q.on.x, &mut q.on.y, &mut q.on.z] { if v.abs() < 1e-15 { *v = 0.0; } }
        if q.kind == Kind::Slide { q.on = Vec3::ZERO; }
        if q.free() == 1 {
            let v = j.values()[s.k];
            let u = if q.kind == Kind::Slide { MM } else { DEG };
            (q.lo, q.hi) = (v.lo.map(|v| v / u), v.hi.map(|v| v / u));
            nums.insert((j.id.number(), s.k), (i, 0));
        }
        if q.kind == Kind::Plane { for k in 0..3 { nums.insert((j.id.number(), k), (i, k)); } }
        if q.kind == Kind::Ball { balls.insert(j.id.number(), (i, Place { at: Vec3::ZERO, ..to }, back)); }
        if q.free() > 0 { (q.force, q.speed, q.damping, q.rubs, q.armature, q.spring, q.rest) = (muscle.force, muscle.speed, muscle.damping, muscle.rubs, muscle.armature, muscle.spring, muscle.rest); }
        r.joints.push(q);
        (parent, from) = (next, Place::HOME);
    }
}

/// How quickly a joint that is held springs back, in turns a second. Quick enough that an arm does not hang, slow enough for the steps of a
/// simulator.
const QUICK: f64 = 6.0;
fn motors(r: &mut Robot, a: &Assembly, how: &How, nums: &HashMap<(u32, usize), (usize, usize)>) {
    let mut known = false;
    for (j, m) in &a.robot.muscles {
        let Some((i, _)) = nums.get(&(*j, 0)).or_else(|| nums.get(&(*j, 1))) else { continue };
        for m in &m.motors { known = true; r.motors.push(Motor { name: m.name.clone(), joint: *i, does: match m.does { doc::Drives::Force => Drives::Force, doc::Drives::Place([kp, kv]) => Drives::Place { kp, kv }, doc::Drives::Speed(kv) => Drives::Speed { kv } }, gear: m.gear, told: m.told, force: m.force }); }
    }
    // a robot of a file says itself which motors it has, and that it has none
    if known || !how.motors || a.robot.limbs.values().any(|l| l.own) { return; }
    let felt = crate::mjcf::felt(r);
    // those of the board, if there is one: only they turn something
    let leads: Vec<(usize, &app_doc::runs::Lead)> = a.runs.leads.iter().filter_map(|l| Some((nums.get(&(l.joint.0, l.joint.1 as usize))?.0, l))).collect();
    for i in 0..r.joints.len() {
        let lead = leads.iter().find(|l| l.0 == i).map(|l| l.1);
        if r.joints[i].free() != 1 || r.follows(i) || !leads.is_empty() && lead.is_none() { continue; }
        let w = QUICK * std::f64::consts::TAU;
        let kp = (felt[i] * w * w).max(1e-6);
        let j = &r.joints[i];
        let most = lead.and_then(|l| l.most).or(j.force);
        let name = lead.filter(|l| !l.motor.is_empty()).map_or_else(|| format!("{}_motor", j.name), |l| word(&l.motor, "motor"));
        let name = crate::free(&name, |n| r.motors.iter().any(|m| m.name == n));
        let does = if lead.is_some_and(|l| l.zero.is_none()) { Drives::Speed { kv: 2.0 * felt[i] * w } } else { Drives::Place { kp, kv: 2.0 * felt[i] * w } };
        let told = if matches!(does, Drives::Place { .. }) { j.lo.zip(j.hi).map(|(a, b)| [a, b]) } else { None };
        r.motors.push(Motor { name, joint: i, does, gear: 1.0, told, force: most.map(|f| [-f, f]) });
    }
}
