//! Parts made by dice: shapes on faces of each other, holes, rounds, shells, patterns and so on, in sizes that often fall together, as they do in
//! drawings of people. Each step is held against what it says it does: whether places are inside, whether what is seen closes and has the volume
//! the kernel says, whether the part comes back from its file, its script and a STEP file as it was, and whether a number changed and changed back
//! leaves no trace. A step may be refused, but then it says why, and the part stays as it was.
//!
//! `cargo test` builds a few. More: `WILD=0..500 STEPS=10 cargo test --release -p app-engine --test wild -- --ignored --nocapture hunt`, one again
//! with every step: `LOUD=1 WILD=17..18`, and `ASKS=1` lists what was refused, and how often. `SLIPS=20` puts 20 numbers that nobody means into
//! every part instead, and `TELL=file` leaves there what was tried last, should the program end.
use app_doc::names::{Body as Name, Side};
use app_doc::steps::*;
use app_doc::{Part, file::Project};
use app_engine::script::write;
use app_engine::{Built, Engine, Is, Order, Solid as Real, fine_for, pick_edge};
use app_sketch::{Point2, Sketch as Paper};
use kern_math::{Aabb3, Vec3};
use kern_occt::{Body, Occt};
use kern_script::kernel::{Ctx, FaceKind, Format, Part as Named};
use kern_script::{Kernel, Options, Runner};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

struct Dice(u64);
impl Dice {
    fn new(seed: u64) -> Self { let mut d = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 31); d.any(2); d }
    fn any(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) % n.max(1) as u64) as usize }
    fn of<T: Clone>(&mut self, l: &[T]) -> T { l[self.any(l.len())].clone() }
    fn odds(&mut self, n: usize) -> bool { self.any(n) == 0 }
    fn unit(&mut self) -> f64 { self.any(1 << 30) as f64 / (1u64 << 30) as f64 }
    /// Sizes that people type, most of them so that things fall together.
    fn size(&mut self) -> f64 { if self.odds(6) { (self.unit() * 30000.0).round() / 1000.0 + 0.5 } else { self.of(&[2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 25.0, 30.0, 40.0]) } }
    fn small(&mut self) -> f64 { self.of(&[0.2, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0]) }
    fn place(&mut self) -> f64 { if self.odds(5) { (self.unit() * 30000.0).round() / 1000.0 - 15.0 } else { self.of(&[0.0, 0.0, 0.0, 5.0, -5.0, 10.0, -10.0, 15.0, -15.0, 20.0, -6.0, 3.0]) } }
}

fn flat_faces(b: &Built) -> Vec<app_doc::names::Face> { b.bodies.iter().flat_map(|s| Occt.faces(&s.body).unwrap().into_iter().zip(s.faces.iter()).filter(|(i, _)| matches!(i.kind, FaceKind::Flat { .. })).map(|(_, f)| *f).collect::<Vec<_>>()).collect() }
fn on(d: &mut Dice, b: &Built) -> On { let l = flat_faces(b); if l.is_empty() || d.odds(4) { d.of(&[On::Top, On::Front, On::Right]) } else { On::Face(d.of(&l)) } }
fn mix(d: &mut Dice) -> Blend { d.of(&[Blend::Join, Blend::Join, Blend::Join, Blend::Cut, Blend::Cut, Blend::Cut, Blend::New, Blend::Common]) }

fn drawing(d: &mut Dice) -> Paper {
    let mut s = Paper::new();
    let (x, y) = (d.place(), d.place());
    let p = |x: f64, y: f64| Point2::new(x, y);
    let run = |s: &mut Paper, l: &[Point2]| for i in 0..l.len() { let _ = s.line(l[i], l[(i + 1) % l.len()]); };
    match d.any(7) {
        0 => { let (w, h) = (d.size(), d.size()); run(&mut s, &[p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)]); }
        1 => { let r = d.size() / 2.0; let _ = s.circle(p(x, y), r); if d.odds(2) { let _ = s.circle(p(x, y), r / 2.0); } }
        2 => { let (r, n) = (d.size(), 3 + d.any(6)); let l: Vec<_> = (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; p(x + r * a.cos(), y + r * a.sin()) }).collect(); run(&mut s, &l); }
        3 => { let (w, h, t) = (d.size() + 4.0, d.size() + 4.0, 2.0); run(&mut s, &[p(x, y), p(x + w, y), p(x + w, y + t), p(x + t, y + t), p(x + t, y + h), p(x, y + h)]); }
        4 => { let (w, r) = (d.size(), d.size() / 2.0); let _ = s.line(p(x, y), p(x + w, y)); let _ = s.arc(p(x + w, y + r), p(x + w, y), p(x + w, y + 2.0 * r)); let _ = s.line(p(x + w, y + 2.0 * r), p(x, y + 2.0 * r)); let _ = s.arc(p(x, y + r), p(x, y + 2.0 * r), p(x, y)); }
        5 => { let r = d.size(); let n = 4 + d.any(4); let l: Vec<_> = (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; let q = r * (0.7 + 0.6 * d.unit()); p(x + q * a.cos(), y + q * a.sin()).into() }).collect(); let _ = s.spline(&l, true); }
        _ => { let (a, b) = (d.size(), d.size()); let _ = s.ellipse(p(x, y), p(x + a, y), b); }
    }
    s
}

/// What is done next to the part. One thing, or a drawing and what is made of it.
fn next(d: &mut Dice, p: &Part, b: &Built) -> Vec<Does> {
    let bodies: Vec<Name> = b.bodies.iter().map(|s| s.id).collect();
    if b.bodies.is_empty() {
        return match d.any(4) {
            0 => vec![Does::Simple(Simple { shape: Outline::Circle, d: (d.size() + 4.0).into(), h: d.size().into(), result: Blend::New, ..Default::default() })],
            1 => vec![Does::Solid(Solid { shape: d.of(&[Round3::Ball, Round3::Cone, Round3::Ring]), d: (d.size() + 10.0).into(), d2: d.small().into(), h: d.size().into(), result: Blend::New, ..Default::default() })],
            _ => vec![Does::Simple(Simple { w: (d.size() + 10.0).into(), l: (d.size() + 10.0).into(), h: d.size().into(), r: d.of(&[0.0, 0.0, 2.0]).into(), result: Blend::New, ..Default::default() })],
        };
    }
    let s: &Real = &b.bodies[d.any(b.bodies.len())];
    let edges = |d: &mut Dice| { let n = Occt.edges(&s.body).unwrap().len(); (0..1 + d.any(4)).filter_map(|_| pick_edge(s, d.any(n))).fold(vec![], |mut l: Vec<Pick>, e| { if !l.contains(&e) { l.push(e); } l }) };
    let face = |d: &mut Dice| s.faces[d.any(s.faces.len())];
    let to = |d: &mut Dice| d.of(&[To::Far, To::Far, To::Far, To::Both, To::Through, To::Two(3.0.into())]);
    match d.any(24) {
        0..4 => vec![Does::Simple(Simple { on: on(d, b), shape: d.of(&[Outline::Rect, Outline::Rect, Outline::Circle, Outline::Slot]), x: d.place().into(), y: d.place().into(), w: d.size().into(), l: d.size().into(), d: d.size().into(), r: d.of(&[0.0, 0.0, 1.0]).into(), h: d.size().into(), to: to(d), flip: d.odds(5), result: mix(d) })],
        4 => vec![Does::Solid(Solid { on: on(d, b), shape: d.of(&[Round3::Ball, Round3::Cone, Round3::Ring]), x: d.place().into(), y: d.place().into(), z: d.of(&[0.0, 0.0, 5.0]).into(), d: d.size().into(), d2: d.small().into(), h: d.size().into(), result: mix(d) })],
        5..8 => {
            let s = Does::Sketch(Sketch { on: on(d, b), draw: Drawing(drawing(d)), ..Default::default() });
            let of = p.last + 1;
            vec![s, if d.odds(4) { Does::Revolve(Revolve { of, axis: d.of(&[Axis::X, Axis::Y]), angle: d.of(&[360.0, 360.0, 180.0, 90.0, 45.0]).into(), result: mix(d), ..Default::default() }) } else { Does::Extrude(Extrude { of, h: d.size().into(), to: to(d), flip: d.odds(5), taper: d.of(&[0.0, 0.0, 0.0, 3.0, -3.0]).into(), thin: d.odds(5).then(|| 1.0.into()), result: mix(d), ..Default::default() }) }]
        }
        8..10 => {
            let l: Vec<On> = flat_faces(b).into_iter().map(On::Face).collect();
            if l.is_empty() { return vec![]; }
            let circle = d.odds(4).then(|| Circle { d: d.size().into(), n: (2.0 + d.any(6) as f64).into(), turn: 0.0.into() });
            vec![Does::Hole(Hole { on: d.of(&l), spots: (0..1 + d.any(2)).map(|_| Spot { x: d.place().into(), y: d.place().into() }).collect(), circle, fit: d.of(&[Fit::Plain, Fit::Clear, Fit::Thread]), screw: d.of(&["M3", "M4", "M6"]).into(), head: d.of(&[Head::None, Head::Sunk, Head::Cone]), d: d.of(&[2.0, 4.0, 8.0]).into(), h: d.odds(2).then(|| d.size().into()), ..Default::default() })]
        }
        10..14 => vec![Does::Round(Round { at: edges(d), r: d.small().into(), smooth: d.odds(8), ..Default::default() })],
        14..16 => vec![Does::Chamfer(Chamfer { at: edges(d), r: d.small().into(), other: d.odds(5).then(|| d.small().into()), ..Default::default() })],
        16 => vec![Does::Shell(Shell { open: (0..1 + d.any(2)).map(|_| face(d)).fold(vec![], |mut l, f| { if !l.contains(&f) { l.push(f); } l }), t: d.of(&[0.5, 1.0, 2.0]).into() })],
        17 => vec![Does::Draft(Draft { faces: vec![face(d)], from: On::Top, angle: d.of(&[2.0, 5.0, -3.0]).into() })],
        18 => vec![Does::Push(Push { faces: vec![face(d)], d: d.of(&[1.0, 2.0, 5.0, -1.0, -2.0]).into() })],
        19 => vec![Does::Erase(Erase { faces: vec![face(d)] })],
        20 => {
            let made: Vec<u32> = p.steps.iter().filter(|s| matches!(s.does, Does::Simple(_) | Does::Extrude(_) | Does::Hole(_) | Does::Solid(_))).map(|s| s.id).collect();
            let (what, of) = if made.is_empty() || d.odds(4) { (vec![], vec![s.id]) } else { (vec![d.of(&made)], vec![]) };
            let how = if d.odds(2) { Array::Ring(Ring { n: (2.0 + d.any(5) as f64).into(), ..Default::default() }) } else { Array::Grid(Grid { n: (1.0 + d.any(3) as f64).into(), gap: d.size().into(), m: (1.0 + d.any(3) as f64).into(), gap2: d.size().into(), ..Default::default() }) };
            vec![Does::Pattern(Pattern { what, bodies: of, how, ..Default::default() })]
        }
        21 => vec![Does::Mirror(Mirror { bodies: vec![s.id], about: if d.odds(2) { d.of(&[On::Right, On::Front]) } else { on(d, b) }, join: d.odds(2), ..Default::default() })],
        22 => vec![Does::Split(Split { bodies: vec![s.id], by: on(d, b), ..Default::default() })],
        _ => {
            if bodies.len() > 1 && d.odds(2) { let k = d.any(bodies.len()); return vec![Does::Combine(Combine { to: vec![bodies[k]], with: vec![bodies[(k + 1) % bodies.len()]], result: d.of(&[Blend::Join, Blend::Cut, Blend::Common]), keep: d.odds(4) })]; }
            vec![Does::Move(Move { bodies: vec![s.id], x: d.place().into(), y: d.place().into(), z: d.of(&[0.0, 5.0]).into(), turn: d.of(&[0.0, 0.0, 30.0, 90.0]).into(), copy: d.odds(3), ..Default::default() })]
        }
    }
}

fn cx() -> Ctx { Ctx::new(1, Default::default()) }
fn volume(l: &[Real]) -> f64 { l.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
fn round_all(b: &[Real]) -> Aabb3 { b.iter().map(|s| Occt.bounds(&s.body).unwrap()).reduce(|a, b| Aabb3 { min: Vec3::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y), a.min.z.min(b.min.z)), max: Vec3::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y), a.max.z.max(b.max.z)) }).unwrap() }

/// What is seen of a body closes, and holds as much as the kernel says.
fn seen(e: &Engine, s: &Real) -> Result<(), String> {
    let m = Occt.mass(&s.body).map_err(|e| format!("it cannot be weighed: {e}"))?;
    if !m.volume.is_finite() || m.volume <= 0.0 { return Err(format!("a body of {} mm³", m.volume)); }
    let bad = Occt.check(&s.body).map_err(|e| e.to_string())?;
    if !bad.is_empty() { return Err(format!("the kernel finds fault with it: {bad:?}")); }
    let b = Occt.bounds(&s.body).unwrap();
    let fine = fine_for(b.min.dist(b.max));
    let q = e.seen(s, fine).map_err(|e| format!("it cannot be seen: {e}"))?;
    // what is drawn has single precision: a kilometre from the origin its points are 0.06 mm apart, and at a thousand of them 64 mm. Only the kernel can be held to its word there
    if [b.min, b.max].iter().any(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()) > 1e6) { return Ok(()); }
    let at = |i: u32| { let v = q.mesh.v[i as usize]; Vec3::new(v[0].into(), v[1].into(), v[2].into()) };
    let mut ids: std::collections::HashMap<[i64; 3], u32> = Default::default();
    let mut id = |p: Vec3| { let n = ids.len() as u32; *ids.entry([p.x, p.y, p.z].map(|x| (x * 1e4).round() as i64)).or_insert(n) };
    let mut sides: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    let (mut vol, mut area) = (0.0, 0.0);
    for t in &q.mesh.tri {
        let [a, b, c] = t.map(at);
        vol += a.dot(b.cross(c)) / 6.0;
        area += (b - a).cross(c - a).norm() / 2.0;
        let k = [a, b, c].map(&mut id);
        for i in 0..3 { let (a, b) = (k[i], k[(i + 1) % 3]); if a != b { *sides.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 }; } }
    }
    let open = sides.values().filter(|n| **n != 0).count();
    if (vol - m.volume).abs() > m.area * fine.chord * 1.5 + 1e-3 { return Err(format!("what is seen holds {vol:.4} mm³, the kernel says {:.4}", m.volume)); }
    if (area - m.area).abs() > m.area * 0.02 + 0.01 { return Err(format!("what is seen has {area:.4} mm², the kernel says {:.4}", m.area)); }
    if open > 0 { return Err(format!("what is seen has {open} open edges")); }
    Ok(())
}

/// Places taken by dice are inside where the step says so.
fn inside(d: &mut Dice, before: &[Real], b: &Built, id: u32) -> Result<(), String> {
    let Some(tools) = b.tools.get(&id).filter(|t| !t.is_empty()) else { return Ok(()) };
    let how = &tools[0].how;
    if tools.iter().any(|t| t.how != *how) || b.step(id).unwrap().did.met.len() > 1 { return Ok(()); }
    let all: Vec<&Body> = before.iter().map(|s| &s.body).chain(b.bodies.iter().map(|s| &s.body)).chain(tools.iter().map(|t| &t.body)).collect();
    let around = all.iter().map(|b| Occt.bounds(b).unwrap()).fold(Aabb3 { min: Vec3::new(1e9, 1e9, 1e9), max: Vec3::new(-1e9, -1e9, -1e9) }, |a, b| Aabb3 { min: Vec3::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y), a.min.z.min(b.min.z)), max: Vec3::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y), a.max.z.max(b.max.z)) });
    let within = |mut l: &mut dyn Iterator<Item = &Body>, p: Vec3| Iterator::any(&mut l, |b| Occt.contains(b, p).unwrap_or(false));
    let mut odd = vec![];
    for _ in 0..60 {
        let p = Vec3::new(around.min.x + d.unit() * (around.max.x - around.min.x), around.min.y + d.unit() * (around.max.y - around.min.y), around.min.z + d.unit() * (around.max.z - around.min.z));
        let (was, tool, is) = (within(&mut before.iter().map(|s| &s.body), p), within(&mut tools.iter().map(|t| &t.body), p), within(&mut b.bodies.iter().map(|s| &s.body), p));
        // an overlap leaves the bodies alone that it was not made with
        let should = match how { Blend::Join | Blend::New => was || tool, Blend::Cut => was && !tool, Blend::Common if before.len() == 1 => was && tool, _ => continue };
        if is != should { odd.push(p); }
    }
    if let Some(p) = odd.first() { return Err(format!("{how:?}: {} of 60 places are wrong, such as {:.3} {:.3} {:.3}", odd.len(), p.x, p.y, p.z)); }
    Ok(())
}

/// Volume, surface and middle of everything, the largest first.
fn sizes<'a>(l: impl Iterator<Item = &'a Body>) -> Vec<[f64; 5]> { let mut v: Vec<_> = l.map(|b| { let m = Occt.mass(b).unwrap(); [m.volume, m.area, m.center.x, m.center.y, m.center.z] }).collect(); v.sort_by(|a, b| { let k = |v: &[f64; 5]| v.map(|x| (x * 1e3).round()); k(b).partial_cmp(&k(a)).unwrap() }); v }
fn same(a: &[[f64; 5]], b: &[[f64; 5]], eps: f64) -> bool { a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| (0..5).all(|i| (x[i] - y[i]).abs() <= eps * if i < 2 { y[i].abs().max(1.0) } else { 10.0 }))) }

/// The whole part once more by every way there is.
fn ways(d: &mut Dice, e: &Engine, p: &Part, b: &Built) -> Result<(), String> {
    let is = sizes(b.bodies.iter().map(|s| &s.body));
    // from its file, in a program that was just started
    let mut full = Project::default();
    full.add(app_doc::What::Part(p.clone()));
    let text = full.write();
    let back = Project::read(&text).map_err(|e| format!("its file cannot be read: {}", e.english()))?;
    if back.write() != text { return Err("its file is written in another way the second time".into()); }
    let fresh = Engine::default();
    let q = back.items[0].part().unwrap().clone();
    let c = fresh.build(&q, &Order::default()).unwrap();
    let n = sizes(c.bodies.iter().map(|s| &s.body));
    if !same(&is, &n, 1e-6) { return Err(format!("from its file it is another part: {n:?}\n    and not {is:?}")); }
    // a number that changes and changes back
    let mut ats = vec![];
    for s in &p.steps { for (k, _) in s.numbers() { ats.push(app_doc::At::Step(s.id, k)); } }
    if !ats.is_empty() {
        let at = d.of(&ats);
        let was = p.text(&at).unwrap();
        if let Ok(v) = was.parse::<f64>() {
            let mut q = p.clone();
            if q.set_text(&at, &format!("{}", v * 1.5 + 0.25)).is_ok() {
                let (x, y) = (e.build(&q, &Order::default()).unwrap(), Engine::default().build(&q, &Order::default()).unwrap());
                let told = |b: &Built| b.steps.iter().map(|s| match &s.is { Is::Fails(f) => f.why.english().to_string(), o => format!("{o:?}") }).collect::<Vec<_>>();
                let (sx, sy) = (sizes(x.bodies.iter().map(|s| &s.body)), sizes(y.bodies.iter().map(|s| &s.body)));
                if !same(&sx, &sy, 1e-6) || told(&x) != told(&y) { return Err(format!("{at:?} from {was} to {}: what was kept and what is new differ: {sx:?} {:?}\n    {sy:?} {:?}", q.text(&at).unwrap(), told(&x), told(&y))); }
                let z = e.build(p, &Order::default()).unwrap();
                if !same(&is, &sizes(z.bodies.iter().map(|s| &s.body)), 1e-9) { return Err(format!("{at:?} there and back leaves another part")); }
            }
        }
    }
    // from its script
    let s = write(e, p, b);
    if s.unsaid.is_empty() {
        let text = s.text();
        let inputs = s.files.iter().map(|(n, d)| (n.clone(), d.as_bytes().into())).collect();
        let r = Runner::new(Occt).run(&text, &Options { inputs, ..Default::default() });
        if !r.ok() { return Err(format!("its script does not run:\n{text}\n{r}")); }
        let n = sizes(r.bodies.iter().filter(|(n, _)| s.out.contains(n)).flat_map(|(_, l)| l.iter()));
        if !same(&is, &n, 1e-5) { return Err(format!("its script makes another part: {n:?}\n    and not {is:?}\n{text}")); }
    }
    // as a STEP file
    let all: Vec<Body> = b.bodies.iter().map(|s| s.body.clone()).collect();
    let f = Occt.write(&cx(), Format::Step, &[Named { name: "a", bodies: &all }]).map_err(|e| format!("no STEP file: {e}"))?;
    let l = Occt.read(&cx(), &f).map_err(|e| format!("its STEP file cannot be read: {e}"))?;
    let n = sizes(l.iter());
    if !same(&is, &n, 1e-5) { return Err(format!("its STEP file holds another part: {n:?}\n    and not {is:?}")); }
    Ok(())
}

/// Numbers that nobody means: a slip of the hand, a broken file. Each is answered, soon, and never by the end of the program.
fn slips(d: &mut Dice, seed: u64, e: &Engine, p: &Part, n: usize, f: &mut Found) {
    let ats: Vec<app_doc::At> = p.steps.iter().flat_map(|s| s.numbers().into_iter().map(|(k, _)| app_doc::At::Step(s.id, k)).collect::<Vec<_>>()).collect();
    for _ in 0..if ats.is_empty() { 0 } else { n } {
        let (at, v) = (d.of(&ats), d.of(&["0", "-1", "0.0000001", "-0.001", "1000000", "1000000000", "-1000000000", "1e300", "1e-300", "1/0", "0/0", "2147483648", "9e18"]));
        let mut q = p.clone();
        if q.set_text(&at, v).is_err() { continue; }
        let what = format!("seed {seed}: {at:?} is {v}: {:?}", if let app_doc::At::Step(id, _) = &at { q.step(*id).map(|s| s.does.clone()) } else { None });
        // told before, as the end of the program cannot be caught
        if let Some(to) = std::env::var_os("TELL") { let _ = std::fs::write(to, &what); }
        let from = Instant::now();
        let r = catch_unwind(AssertUnwindSafe(|| { let b = e.build(&q, &Order::default()).unwrap(); for s in b.bodies.iter().take(3) { seen(e, s).map_err(|w| format!("{w}"))?; } for s in &b.steps { if let Is::Fails(w) = &s.is && w.why.english().trim().is_empty() { return Err("refused without a word".to_string()); } } Ok(()) }));
        let took = from.elapsed().as_secs_f64();
        if took > f.slow.0 { f.slow = (took, what.chars().take(300).collect()); }
        match r { Err(_) => f.bad.push(format!("it ended: {what}")), Ok(Err(w)) => f.bad.push(format!("{w}: {what}")), Ok(Ok(())) if took > 20.0 => f.bad.push(format!("{took:.0} s: {what}")), _ => {} }
    }
}

#[derive(Default)]
struct Found { bad: Vec<String>, refused: BTreeMap<String, usize>, made: usize, slow: (f64, String) }

/// One part. What went wrong comes with the steps up to there.
fn one(seed: u64, steps: usize, f: &mut Found) {
    let loud = std::env::var_os("LOUD").is_some();
    let (mut d, e) = (Dice::new(seed), Engine::default());
    let mut p = Part::new("wild");
    let mut b = e.build(&p, &Order::default()).unwrap();
    for _ in 0..steps {
        let new = next(&mut d, &p, &b);
        if new.is_empty() { continue; }
        let mut q = p.clone();
        let ids: Vec<u32> = new.iter().map(|n| q.add(n.clone())).collect();
        let id = *ids.last().unwrap();
        let what = format!("{:?}", q.step(id).unwrap().does);
        if loud { eprintln!("{what}"); }
        let from = Instant::now();
        let c = match catch_unwind(AssertUnwindSafe(|| e.build(&q, &Order::default()).unwrap())) { Ok(c) => c, Err(_) => { f.bad.push(format!("seed {seed}: it ended at {what}")); return; } };
        let took = from.elapsed().as_secs_f64();
        if took > f.slow.0 { f.slow = (took, format!("seed {seed}: {}", what.chars().take(200).collect::<String>())); }
        let kind = what.split('(').next().unwrap().to_string();
        if let Is::Fails(w) = &c.step(id).unwrap().is {
            if loud { eprintln!("   {took:.2} s, refused: {} {:?}", w.why.english(), w.fixes); }
            *f.refused.entry(format!("{kind}: {}", w.why.english().chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>().replace("##", "#").replace("##", "#"))).or_default() += 1;
            if w.why.english().trim().is_empty() { f.bad.push(format!("seed {seed}: refused without a word: {what}")); }
            // (the window tries them before it offers them)
            if let Some(x) = w.fixes.first() && !e.helps(&q, id, x, &Order::default()) { *f.refused.entry(format!("{kind}: a repair that does not help: {}", x.say.english().chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>())).or_default() += 1; }
            if volume(&c.bodies) != volume(&b.bodies) && !same(&sizes(c.bodies.iter().map(|s| &s.body)), &sizes(b.bodies.iter().map(|s| &s.body)), 1e-9) { f.bad.push(format!("seed {seed}: a refused step changed the part: {what}")); }
            continue;
        }
        f.made += 1;
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            for s in &c.bodies { seen(&e, s)?; }
            if c.bodies.iter().any(|s| s.faces.len() != Occt.faces(&s.body).unwrap().len()) { return Err("not every face has a name".into()); }
            inside(&mut d, &b.bodies, &c, id)
        })).unwrap_or_else(|_| Err("it ended while it was looked at".into()));
        if loud { eprintln!("   {took:.2} s, {} bodies, {:.3} mm³", c.bodies.len(), volume(&c.bodies)); }
        if let Err(w) = r {
            f.bad.push(format!("seed {seed}, step {}: {w}\n    {what}", q.steps.len()));
            if let Some(k) = std::env::var_os("KEEP") { let mut full = Project::default(); full.add(app_doc::What::Part(q.clone())); let _ = std::fs::create_dir_all(&k); let _ = std::fs::write(std::path::Path::new(&k).join(format!("wild-{seed}.cad")), full.write()); }
            return;
        }
        if c.bodies.is_empty() || c.bodies.len() > 20 { continue; }
        let wide = round_all(&c.bodies);
        if wide.min.dist(wide.max) > 2000.0 { continue; }
        c.refresh(&mut q);
        (p, b) = (q, c);
    }
    if b.bodies.is_empty() { return; }
    let _ = Side::Bore;
    if let Some(n) = std::env::var("SLIPS").ok().and_then(|n| n.parse().ok()) { return slips(&mut d, seed, &e, &p, n, f); }
    let r = catch_unwind(AssertUnwindSafe(|| ways(&mut d, &e, &p, &b))).unwrap_or_else(|_| Err("it ended on another way".into()));
    if let Err(w) = r {
        f.bad.push(format!("seed {seed}, whole: {w}\n    {}", p.steps.iter().map(|s| format!("{:?}", s.does)).collect::<Vec<_>>().join("\n    ")));
        if let Some(k) = std::env::var_os("KEEP") { let mut full = Project::default(); full.add(app_doc::What::Part(p.clone())); let _ = std::fs::create_dir_all(&k); let _ = std::fs::write(std::path::Path::new(&k).join(format!("wild-{seed}-whole.cad")), full.write()); }
    }
}

/// A few that go well, so that what they hold stays true.
#[test]
fn a_few_parts_made_by_dice() {
    let mut f = Found::default();
    for seed in 0..4 { one(seed, 6, &mut f); }
    let (mut p, e) = (Part::new("slips"), Engine::default());
    p.add(Does::Simple(Simple::default()));
    slips(&mut Dice::new(1), 1, &e, &p, 30, &mut f);
    assert!(f.bad.is_empty() && f.made > 8, "{} steps\n{}", f.made, f.bad.join("\n"));
}

#[test]
#[ignore]
fn hunt() {
    let w = std::env::var("WILD").unwrap_or("0..50".into());
    let (a, z) = w.split_once("..").expect("WILD=0..50");
    let steps = std::env::var("STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    let mut f = Found::default();
    for seed in a.parse().unwrap()..z.parse().unwrap() { let n = f.bad.len(); one(seed, steps, &mut f); for b in &f.bad[n..] { eprintln!("BAD {}", b.chars().take(3000).collect::<String>()); } }
    eprintln!("{} steps made, {} refused; slowest {:.1} s, {}", f.made, f.refused.values().sum::<usize>(), f.slow.0, f.slow.1);
    if std::env::var_os("ASKS").is_some() { let mut l: Vec<_> = f.refused.iter().collect(); l.sort_by_key(|x| std::cmp::Reverse(x.1)); for (k, n) in l { eprintln!("ASK {n} {k}"); } }
    assert!(f.bad.is_empty(), "{} mistakes", f.bad.len());
}
