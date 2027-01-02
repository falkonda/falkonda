//! Whole parts, milled and compared. The shapes are made here from flat outlines and heights.
use crate::form::{AS_DRAWN, Shape, disc, oblong, pt};
use crate::gcode::{tools, write};
use crate::plan::{Hold, Job, Plan, plan};
use crate::sim::{Fault, Report, simulate};
use crate::tools::{Tool, machine, stuff};
use app_print::Watch;
use app_print::area::{Area, Ring, U, or, sub};

#[derive(Default, Clone)]
pub struct Mesh { pub p: Vec<[f64; 3]>, pub t: Vec<[u32; 3]>, pub f: Vec<u32> }
impl Mesh {
    pub fn shape(&self) -> Shape<'_> { Shape { points: &self.p, tri: &self.t, face: &self.f } }
    pub fn tri(&mut self, q: [[f64; 3]; 3], f: u32) { let n = self.p.len() as u32; self.p.extend(q); self.t.push([n, n + 1, n + 2]); self.f.push(f); }
    /// A flat face at one height, looking up or down, cut into strips.
    fn flat(&mut self, a: &Area, z: f64, up: bool, f: u32) {
        let mut ys: Vec<i64> = a.iter().flatten().map(|p| p[1]).collect();
        ys.sort_unstable();
        ys.dedup();
        for w in ys.windows(2) {
            let mid = (w[0] + w[1]) as f64 / 2.0;
            let mut l: Vec<(f64, f64, f64)> = vec![];
            for r in a { for i in 0..r.len() { let (p, q) = (r[i], r[(i + 1) % r.len()]); if (p[1] as f64 - mid) * (q[1] as f64 - mid) < 0.0 { let x = |y: i64| p[0] as f64 + (q[0] - p[0]) as f64 * (y - p[1]) as f64 / (q[1] - p[1]) as f64; l.push((x(w[0]), x(w[1]), (x(w[0]) + x(w[1])) / 2.0)); } } }
            l.sort_by(|a, b| a.2.total_cmp(&b.2));
            for k in l.chunks_exact(2) {
                let (y0, y1) = (w[0] as f64 / U, w[1] as f64 / U);
                let q = [[k[0].0 / U, y0, z], [k[1].0 / U, y0, z], [k[1].1 / U, y1, z], [k[0].1 / U, y1, z]];
                for t in [[0, 1, 2], [0, 2, 3]] { let t = if up { t } else { [t[0], t[2], t[1]] }; let t = t.map(|i| q[i]); if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] { self.tri(t, f); } }
            }
        }
    }
    /// Layers from below: from which height to which, and the outline.
    pub fn layers(l: &[(f64, f64, Area)]) -> Self {
        let mut m = Self::default();
        let mut f = 0;
        for (i, (z0, z1, a)) in l.iter().enumerate() {
            let none = vec![];
            let above = l.get(i + 1).map_or(&none, |q| &q.2);
            let below = if i > 0 { &l[i - 1].2 } else { &none };
            m.flat(&sub(a, above), *z1, true, f);
            m.flat(&sub(a, below), *z0, false, f + 1);
            f += 2;
            for r in a { for k in 0..r.len() { let q = |p: [i64; 2], z: f64| [p[0] as f64 / U, p[1] as f64 / U, z]; let (a, b) = (r[k], r[(k + 1) % r.len()]); m.tri([q(a, *z0), q(b, *z0), q(b, *z1)], f); m.tri([q(a, *z0), q(b, *z1), q(a, *z1)], f); } f += 1; }
        }
        m
    }
    /// A block with this surface on top.
    pub fn hills(w: f64, d: f64, step: f64, z: impl Fn(f64, f64) -> f64) -> Self {
        let mut m = Self::default();
        let (nx, ny) = ((w / step).round() as usize, (d / step).round() as usize);
        let at = |i: usize, j: usize| { let (x, y) = (i as f64 / nx as f64 * w, j as f64 / ny as f64 * d); [x, y, z(x, y)] };
        for j in 0..ny { for i in 0..nx { let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]; m.tri([q[0], q[1], q[2]], 0); m.tri([q[0], q[2], q[3]], 0); } }
        let g = |p: [f64; 3]| [p[0], p[1], 0.0];
        for i in 0..nx { let (a, b) = (at(i, 0), at(i + 1, 0)); m.tri([g(a), g(b), b], 1); m.tri([g(a), b, a], 1); let (a, b) = (at(i + 1, ny), at(i, ny)); m.tri([g(a), g(b), b], 2); m.tri([g(a), b, a], 2); }
        for j in 0..ny { let (a, b) = (at(nx, j), at(nx, j + 1)); m.tri([g(a), g(b), b], 3); m.tri([g(a), b, a], 3); let (a, b) = (at(0, j + 1), at(0, j)); m.tri([g(a), g(b), b], 4); m.tri([g(a), b, a], 4); }
        m.flat(&vec![oblong([0.0, 0.0], [w, d])], 0.0, false, 5);
        m
    }
}
pub fn hole(x: f64, y: f64, r: f64) -> Ring { disc([x, y], r) }
/// A box with round corners.
pub fn soft(lo: [f64; 2], hi: [f64; 2], r: f64) -> Area { app_print::area::offset(&[oblong([lo[0] + r, lo[1] + r], [hi[0] - r, hi[1] - r])], r * U, 5.0) }

pub fn run(name: &str, m: &Mesh, job: &Job) -> (Plan, Report) {
    let w = Watch::default();
    let t0 = std::time::Instant::now();
    let mut p = plan(m.shape(), &AS_DRAWN, job, &w).expect(name);
    let t1 = t0.elapsed();
    let all = tools(&p);
    let mut f = write(&p, name);
    let mut r = simulate(&p, &f, &all, &w).expect(name);
    for _ in 0..2 { if !crate::check::ease(&mut p, &r) { break; } f = write(&p, name); r = simulate(&p, &f, &all, &w).expect(name); }
    if std::env::var("SAY").is_ok() {
        println!("\n=== {name}: {:?} planned in {t1:.1?}, all in {:.1?}, {:.0} min, off {:.3}", p.hold, t0.elapsed(), p.secs() / 60.0, r.off);
        for s in &p.sides { for o in &s.ops { println!("  {:24} {:22} {:6} moves {:6.1} min  S{} F{} deep {}", o.id, o.tool.name().english(), o.moves.len(), o.secs / 60.0, o.run.turns, o.run.feed, o.run.deep); } }
        for n in &p.notes { println!("  note {n:?}"); }
        for f in &r.found { println!("  FOUND {f:?}"); }
        for s in r.left.iter().take(6) { println!("  left {s:?}"); }
        for s in &p.sides { for t in &s.tabs { println!("  {t:?}"); } }
        for s in r.lack.iter().take(6) { println!("  LACK {s:?}"); }
        if let Some(e) = &r.wrong { println!("  WRONG {e:?}"); }
        println!("  power {:?} files {:?}", r.power, f.iter().map(|f| (f.name.as_str(), f.text.lines().count())).collect::<Vec<_>>());
        if let Ok(d) = std::env::var("OUT") { for q in &f { std::fs::write(format!("{d}/{}.{}", q.name, p.control().end()), &q.text).unwrap(); } }
    }
    (p, r)
}
/// Nothing broken, nothing cut away that belongs there, and nothing left but in corners.
pub fn good(name: &str, r: &Report) {
    assert!(r.wrong.is_none(), "{name}: {:?}", r.wrong);
    assert!(r.found.iter().all(|f| matches!(f.fault, Fault::Power | Fault::Heavy)), "{name}: {:?}", r.found);
    assert!(r.lack.is_empty(), "{name}: too much is gone, {:?}", r.lack);
    let l: Vec<_> = r.left.iter().filter(|s| !s.corner).collect();
    assert!(l.is_empty(), "{name}: left {l:?}");
    assert!(r.off < 0.05, "{name}: {}", r.off);
}

/// A plate with a round pocket, a square one with round corners, four holes and a step.
pub fn plate() -> Mesh {
    let all = soft([0.0, 0.0], [80.0, 50.0], 5.0);
    let holes: Area = vec![hole(8.0, 8.0, 2.5), hole(72.0, 8.0, 2.5), hole(8.0, 42.0, 2.5), hole(72.0, 42.0, 2.5)];
    let base = sub(&all, &holes);
    let pocket = or(&[&soft([20.0, 12.0], [45.0, 38.0], 4.0), &vec![hole(60.0, 25.0, 9.0)]]);
    Mesh::layers(&[(0.0, 5.0, base.clone()), (5.0, 12.0, sub(&base, &pocket))])
}
fn job(m: &str, s: &str) -> Job { Job::new(machine(m), stuff(s)) }

#[test]
fn a_plate_in_a_vise() { let (p, r) = run("vise", &plate(), &job("haas", "alu")); assert_eq!((p.hold, p.sides.len()), (Hold::Vise, 2)); good("vise", &r); }
#[test]
fn a_plate_on_a_router() { let (p, r) = run("router", &plate(), &job("router", "alu")); assert_eq!(p.hold, Hold::Board); good("router", &r); }
#[test]
fn hills() {
    let m = Mesh::hills(50.0, 40.0, 0.5, |x, y| 10.0 + 3.0 * (x / 8.0).sin() * (y / 9.0).cos());
    for (n, k) in [("haas", "alu"), ("router", "wood")] { let (_, r) = run(&format!("hills {n}"), &m, &job(n, k)); good(n, &r); }
}
#[test]
fn a_ring_with_a_window() {
    let a = sub(&vec![oblong([0.0, 0.0], [90.0, 70.0])], &vec![oblong([15.0, 15.0], [75.0, 55.0])]);
    let m = Mesh::layers(&[(0.0, 6.0, a)]);
    for (n, k) in [("router", "wood"), ("mach", "plastic")] { let (p, r) = run(&format!("ring {n}"), &m, &job(n, k)); if p.hold == Hold::Board { assert!(p.sides[0].tabs.len() >= 4); } good(n, &r); }
}
#[test]
fn numbers_are_kept() { let _ = (pt(0.0, 0.0), Tool::read("flat 3")); }

fn rnd(s: &mut u64) -> f64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; (*s % 1_000_000) as f64 / 1e6 }
/// A part out of the blue: steps, pockets, holes, hills, all sizes.
fn random(seed: u64) -> (Mesh, Job, String) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for _ in 0..5 { rnd(&mut s); }
    let mut r = |a: f64, b: f64| a + (b - a) * rnd(&mut s);
    let (w, d, h) = (r(8.0, 90.0), r(8.0, 70.0), r(1.5, 30.0));
    let id = ["desk", "router", "mach", "linux", "haas", "fanuc", "siemens"][r(0.0, 7.0) as usize];
    let k = ["alu", "brass", "steel", "plastic", "wood", "inox"][r(0.0, 6.0) as usize];
    let mut j = job(id, k);
    match r(0.0, 6.0) as usize { 0 => j.hold = Some(Hold::Vise), 1 => j.hold = Some(Hold::Board), 2 => j.table = true, 3 => j.zero = crate::plan::Zero::Middle, _ => {} }
    if r(0.0, 1.0) < 0.2 { j.above = Some(r(0.0, 3.0)); }
    if r(0.0, 1.0) < 0.1 { j.both = Some(r(0.0, 1.0) < 0.5); }
    let say = format!("{seed} {id} {k} {w:.1}x{d:.1}x{h:.1}");
    if r(0.0, 1.0) < 0.15 {
        let (a, b, c) = (r(5.0, 15.0), r(5.0, 15.0), h * r(0.1, 0.35));
        return (Mesh::hills(w, d, 0.8, |x, y| h - c + c * (x / a).sin() * (y / b).cos()), j, format!("hills {say}"));
    }
    let all = if r(0.0, 1.0) < 0.6 { soft([0.0, 0.0], [w, d], r(0.2, 4.0f64.min(w.min(d) * 0.4))) } else { vec![oblong([0.0, 0.0], [w, d])] };
    let n = r(1.0, 4.99) as usize;
    let mut l: Vec<(f64, f64, Area)> = vec![];
    let mut now = all;
    let mut z = 0.0;
    for i in 0..n {
        // each layer up has less: what is cut from it is open above
        let mut cuts: Vec<Area> = vec![];
        for _ in 0..r(0.0, 4.0) as usize {
            let (x, y) = (r(0.0, w), r(0.0, d));
            cuts.push(match r(0.0, 4.0) as usize { 0 => vec![hole(x, y, r(0.5, 8.0))], 1 => { let q = (r(1.0, 5.0) * 10.0).round() / 20.0; vec![hole(x, y, q)] } 2 => { let (a, b) = (r(2.0, 25.0), r(2.0, 25.0)); soft([x, y], [x + a, y + b], r(0.1, 0.9)) } _ => vec![oblong([x, y], [x + r(1.0, 40.0), y + r(1.0, 40.0)])] });
        }
        let next = cuts.iter().fold(now.clone(), |a, c| sub(&a, c));
        let next = app_print::area::islands(&app_print::area::open(&next, 0.3 * U, 20.0)).into_iter().max_by(|a, b| app_print::area::total(a).total_cmp(&app_print::area::total(b))).unwrap_or_default();
        if app_print::area::total(&next) < 20.0 * U * U { break; }
        now = app_print::area::and(&now, &next);
        let top = h * (i + 1) as f64 / n as f64;
        l.push((z, top, now.clone()));
        z = top;
    }
    if l.is_empty() { l.push((0.0, h, vec![oblong([0.0, 0.0], [w, d])])); }
    (Mesh::layers(&l), j, say)
}
/// Many parts that nobody chose. `FROM` and `COUNT` set which.
#[test]
fn out_of_the_blue() {
    let get = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (from, count) = (get("FROM", 1), get("COUNT", 12));
    let mut bad = vec![];
    for seed in from..from + count {
        let (m, j, say) = random(seed);
        let t = std::time::Instant::now();
        let Ok((p, r)) = std::panic::catch_unwind(|| run(&say, &m, &j)) else { bad.push(format!("{say}: PANIC")); continue };
        let f = write(&p, &say);
        let mut w: Vec<String> = r.wrong.iter().map(|e| format!("{e:?}")).collect();
        w.extend(r.found.iter().filter(|f| f.fault != Fault::Heavy || f.much > 1.6).map(|f| format!("{f:?}")));
        w.extend(r.lack.iter().take(2).map(|f| format!("LACK {f:?}")));
        // left without a word about it
        let said = |s: &crate::sim::Spot| s.corner || !p.sides[s.side].missed.is_empty() || p.notes.iter().any(|n| matches!(n, crate::plan::Note::NoDrill(..) | crate::plan::Note::Hidden(..) | crate::plan::Note::Below(..) | crate::plan::Note::Slab(..))) || !p.sides[s.side].pointed.is_empty();
// and a tool of the drawer would have got there
        let gets = |s: &crate::sim::Spot| { let q = &p.sides[s.side].part; let low = q.top(s.at[0], s.at[1]).max(0.0) + 0.05; crate::tools::drawer(j.machine.most).iter().filter(|t| t.kind == crate::tools::Kind::Flat && t.flute >= q.size[2] - low).any(|t| { let r = t.d / 2.0; (0..=8).any(|a| (0..24).any(|b| { let (d, w) = (r * 0.99 * f64::from(a) / 8.0, f64::from(b) * std::f64::consts::TAU / 24.0); q.drop(&t.cutter(), s.at[0] + d * w.cos(), s.at[1] + d * w.sin()).0 <= low })) }) };
        w.extend(r.left.iter().filter(|s| !said(s) && gets(s)).take(2).map(|f| format!("left {f:?}")));
        // whatever stays is told
        if r.left.iter().any(|s| s.mm3 > 1.0 && !s.corner) && !crate::check::checks(&p, &f, &r).iter().any(|c| c.grade != app_print::Grade::Good) { w.push("nobody is told what stays".into()); }
        if r.off > 0.05 { w.push(format!("off {}", r.off)); }
        if t.elapsed().as_secs_f64() > 20.0 { w.push(format!("slow {:.0?}", t.elapsed())); }
        if !w.is_empty() { bad.push(format!("{say} {:?}: {}", p.hold, w.join("\n     "))); }
    }
    assert!(bad.is_empty(), "{} of {count}\n{}", bad.len(), bad.join("\n"));
}

/// Edges at 45°, a countersunk hole, and a drilled one with its tip.
#[test]
fn chamfers() {
    // a box of 40 x 30 x 12 with a 1 mm chamfer around its top and a countersunk hole
    let mut m = Mesh::layers(&[(0.0, 11.0, sub(&vec![oblong([0.0, 0.0], [40.0, 30.0])], &vec![hole(20.0, 15.0, 2.5)]))]);
    let top = (0..m.t.len()).filter(|i| m.t[*i].iter().all(|k| m.p[*k as usize][2] == 11.0)).collect::<Vec<_>>();
    for i in top.into_iter().rev() { m.t.remove(i); m.f.remove(i); }
    let (o, i) = ([[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], [[1.0, 1.0], [39.0, 1.0], [39.0, 29.0], [1.0, 29.0]]);
    for k in 0..4 { let j = (k + 1) % 4; let p = |q: [f64; 2], z| [q[0], q[1], z]; m.tri([p(o[k], 11.0), p(o[j], 11.0), p(i[j], 12.0)], 90 + k as u32); m.tri([p(o[k], 11.0), p(i[j], 12.0), p(i[k], 12.0)], 90 + k as u32); }
    let n = 64;
    let c = |k: usize, r: f64, z: f64| { let (s, c) = (k as f64 / f64::from(n) * std::f64::consts::TAU).sin_cos(); [20.0 + r * c, 15.0 + r * s, z] };
    for k in 0..n as usize { m.tri([c(k, 2.5, 11.0), c(k, 3.5, 12.0), c(k + 1, 3.5, 12.0)], 99); m.tri([c(k, 2.5, 11.0), c(k + 1, 3.5, 12.0), c(k + 1, 2.5, 11.0)], 99); }
    let ring: Ring = (0..n as usize).map(|k| { let q = c(k, 3.5, 12.0); pt(q[0], q[1]) }).collect();
    m.flat(&sub(&vec![oblong(i[0], i[2])], &vec![ring]), 12.0, true, 98);
    for id in ["haas", "router"] {
        let (p, r) = run(&format!("chamfers {id}"), &m, &job(id, "alu"));
        good(id, &r);
        let l: Vec<&str> = p.sides[0].ops.iter().map(|o| o.step.id()).collect();
        assert!(l.contains(&"edges") && l.contains(&"drill") && !l.contains(&"surface"), "{l:?}");
    }
}
/// Between the turns of a spring a thin ball would fall far down: the holder would touch what stands there, so it goes over the gap.
#[test]
fn a_spring() {
    let mut m = Mesh::default();
    let (n, k) = (300, 16);
    let at = |i: usize, j: usize| {
        let a = i as f64 / n as f64 * 5.0 * std::f64::consts::TAU;
        let b = j as f64 / f64::from(k) * std::f64::consts::TAU;
        let r = 10.0 + b.cos();
        [r * a.cos(), r * a.sin(), 1.0 + i as f64 / n as f64 * 20.0 + b.sin()]
    };
    for i in 0..n { for j in 0..k as usize { let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]; m.tri([q[0], q[1], q[2]], 0); m.tri([q[0], q[2], q[3]], 0); } }
    for (i, turned) in [(0, false), (n, true)] { for j in 1..k as usize - 1 { let q = [at(i, 0), at(i, j), at(i, j + 1)]; m.tri(if turned { [q[0], q[2], q[1]] } else { q }, 1 + u32::from(turned)); } }
    for id in ["router", "haas"] {
        let (_, r) = run(&format!("spring {id}"), &m, &job(id, "wood"));
        assert!(r.found.is_empty() && r.lack.is_empty(), "{id}: {:?} {:?}", r.found, r.lack);
    }
}
/// What a round tool leaves in the sharp corners of a box with thin walls is said to be just that.
#[test]
fn corners_of_a_thin_box() {
    let all = vec![oblong([0.0, 0.0], [80.0, 50.0])];
    let m = Mesh::layers(&[(0.0, 2.0, all.clone()), (2.0, 24.0, sub(&all, &vec![oblong([2.0, 2.0], [78.0, 48.0])]))]);
    for id in ["router", "haas"] {
        let (_, r) = run(&format!("thin box {id}"), &m, &job(id, "plastic"));
        assert!(r.found.is_empty() && r.lack.is_empty() && !r.left.is_empty() && r.left.iter().all(|s| s.corner), "{id}: {:?} {:?} {:?}", r.found, r.lack, r.left);
    }
}
/// A chamfer goes on around round corners, whose faces the mesher cuts into several rows, and no ball has to come for them.
#[test]
fn chamfers_around_corners() {
    let (w, d, r, c, n) = (60.0, 44.0, 8.0, 1.5, 24);
    // the corner middles, and what lies between two angles there at a height above the foot of the chamfer
    let mid = [[w - r, r], [w - r, d - r], [r, d - r], [r, r]];
    let at = |k: usize, i: usize, up: f64| { let a = (k as f64 - 1.0 + i as f64 / f64::from(n)) * std::f64::consts::FRAC_PI_2; let q = r - up; [mid[k % 4][0] + q * a.cos(), mid[k % 4][1] + q * a.sin(), 10.0 + up] };
    let round = |up: f64| -> Ring { (0..4).flat_map(|k| (0..=n as usize).map(move |i| (k, i))).map(|(k, i)| { let q = at(k, i, up); pt(q[0], q[1]) }).collect() };
    let mut m = Mesh::layers(&[(0.0, 10.0, vec![round(0.0)])]);
    let top = (0..m.t.len()).filter(|i| m.t[*i].iter().all(|k| m.p[*k as usize][2] == 10.0)).collect::<Vec<_>>();
    for i in top.into_iter().rev() { m.t.remove(i); m.f.remove(i); }
    m.flat(&vec![round(c)], 10.0 + c, true, 98);
    for k in 0..4 {
        for s in 0..3 { let (u, v) = (c * f64::from(s) / 3.0, c * f64::from(s + 1) / 3.0); for i in 0..n as usize { let q = [at(k, i, u), at(k, i + 1, u), at(k, i + 1, v), at(k, i, v)]; m.tri([q[0], q[1], q[2]], 90 + k as u32); m.tri([q[0], q[2], q[3]], 90 + k as u32); } }
        let (a, b, j) = (at(k, n as usize, 0.0), at(k, n as usize, c), (k + 1) % 4);
        let (e, f) = (at(j, 0, 0.0), at(j, 0, c));
        m.tri([a, e, f], 80 + k as u32);
        m.tri([a, f, b], 80 + k as u32);
    }
    for id in ["haas", "router"] {
        let (p, r) = run(&format!("corners {id}"), &m, &job(id, "alu"));
        good(id, &r);
        let l: Vec<&str> = p.sides[0].ops.iter().map(|o| o.step.id()).collect();
        assert!(l.contains(&"edges") && !l.contains(&"surface"), "{l:?}");
    }
}
/// G-code that somebody spoiled: the simulation has to notice.
#[test]
fn spoiled() {
    let w = Watch::default();
    let m = plate();
    let p = plan(m.shape(), &AS_DRAWN, &job("mach", "alu"), &w).unwrap();
    let t = tools(&p);
    let f = write(&p, "x");
    let faults = |f: &[crate::gcode::File]| { let r = simulate(&p, f, &t, &w).unwrap(); r.wrong.iter().map(|w| w.1.say.english().to_owned()).chain(r.found.iter().map(|f| format!("{:?}", f.fault))).chain(r.lack.iter().map(|_| "lack".into())).chain(r.left.iter().filter(|s| !s.corner).map(|_| "left".into())).collect::<Vec<String>>() };
    assert_eq!(faults(&f), Vec::<String>::new());
    let with = |g: &dyn Fn(&str) -> String| { let mut f = f.clone(); f[0].text = g(&f[0].text); f };
    let lines: Vec<&str> = f[0].text.lines().collect();
    let z = lines.iter().enumerate().filter(|(_, l)| l.contains(" Z-") || l.starts_with("Z-") || l.starts_with("G1 Z-")).map(|(i, _)| i).collect::<Vec<_>>();
    // deeper, at some places in the text
    let mut seen = 0;
    for k in 0..12 {
        let at = z[z.len() * k / 12 + 3];
        let s = with(&|_| lines.iter().enumerate().map(|(i, l)| if i == at { l.split(' ').map(|w| if let Some(v) = w.strip_prefix("Z-") { format!("Z-{:.3}", v.parse::<f64>().unwrap() + 9.0) } else { w.into() }).collect::<Vec<_>>().join(" ") } else { (*l).to_string() }).collect::<Vec<_>>().join("\n"));
        // some of them only cut into what is thrown away
        seen += usize::from(!faults(&s).is_empty());
    }
    assert!(seen >= 8, "{seen}");
    // a wrong tool, no lifting, no spindle, a comma, half a file, the wrong units
    assert!(!faults(&with(&|t| t.replacen("T2 M6", "T1 M6", 1).replacen("H2", "H1", 1))).is_empty());
    assert!(faults(&with(&|t| t.replace("Z5.\n", "Z-3.\n"))).iter().any(|f| f == "Rapid"));
    for (a, b) in [("M3\n", "M5\n"), ("X8", "X8,"), ("G21 ", "G20 "), ("G90 ", "G91 "), ("M30", ""), ("G43 ", "")] { assert!(!faults(&with(&|t| t.replacen(a, b, 1))).is_empty(), "{a:?}"); }
    assert!(!faults(&with(&|t| t[..t.len() / 2].rsplit_once('\n').unwrap().0.into())).is_empty());
}
/// Whoever leaves out a step or asks for nonsense gets an answer, never a crash.
#[test]
fn odd_wishes() {
    let m = plate();
    let mut j = job("haas", "alu");
    let (p, _) = run("all", &m, &j);
    let ids: Vec<String> = p.sides.iter().flat_map(|s| &s.ops).map(|o| o.id.clone()).collect();
    assert!(ids.len() > 6);
    j.off = ids.clone();
    let w = crate::check::make(m.shape(), &AS_DRAWN, &j, "none", &Watch::default()).unwrap();
    assert!(w.files.is_empty() && w.checks[0].grade == app_print::Grade::Bad && w.checks[0].fix == Some(crate::check::Fix::AllSteps));
    // each alone is off: another step does its work safely, or somebody is told
    let mut told = vec![];
    for id in &ids {
        j.off = vec![id.clone()];
        let w = crate::check::make(m.shape(), &AS_DRAWN, &j, "some", &Watch::default()).unwrap();
        assert!(w.report.lack.is_empty() && w.report.found.iter().all(|f| matches!(f.fault, Fault::Heavy | Fault::Power)), "{id}: {:?}", w.checks);
        let as_drawn = w.report.found.is_empty() && w.report.left.iter().all(|s| s.corner);
        if w.checks.iter().any(|c| c.grade != app_print::Grade::Good && c.fix == Some(crate::check::Fix::AllSteps)) { told.push(id.as_str()); } else { assert!(as_drawn, "{id}: {:?}", w.checks); }
    }
    assert!(told.iter().any(|i| i.contains("drill")), "{ids:?}: only {told:?}");
    j.off.clear();
    for f in [|j: &mut Job| { j.side = Some(-5.0); j.above = Some(-1.0); j.below = Some(0.0); j.grip = Some(0.0); }, |j: &mut Job| { j.only = true; }, |j: &mut Job| { j.only = true; j.tools = vec![crate::plan::Pick::of(Tool::read("ball 6").unwrap())]; }, |j: &mut Job| { j.hold = Some(Hold::Board); j.side = Some(0.0); }, |j: &mut Job| { j.hurry = 0.01; j.most = Some(1.0); }, |j: &mut Job| { j.tab = Some([50.0, 50.0]); j.hold = Some(Hold::Board); }, |j: &mut Job| { j.more = Some(9.0); j.ridge = 1.0; }] {
        let mut j = j.clone();
        f(&mut j);
        let w = crate::check::make(m.shape(), &AS_DRAWN, &j, "odd", &Watch::default()).unwrap();
        assert!(!w.checks.is_empty() && !crate::check::sheet(&w.plan, &w.files, &w.checks, "odd").is_empty());
    }
    // nothing at all, and a sheet without thickness
    assert!(crate::check::make(Shape { points: &[], tri: &[], face: &[] }, &AS_DRAWN, &j, "", &Watch::default()).is_none());
    assert!(crate::check::make(Shape { points: &[[0.0; 3], [9.0, 0.0, 0.0], [9.0, 9.0, 0.0]], tri: &[[0, 1, 2]], face: &[0] }, &AS_DRAWN, &j, "", &Watch::default()).is_none());
    let w = Watch::default();
    w.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(crate::check::make(m.shape(), &AS_DRAWN, &j, "", &w).is_none());
}

/// The film of it: as long as the plan says, the same forwards and backwards, and at the end only the finished part is left.
#[test]
fn a_film_of_it() {
    for m in ["haas", "router"] {
        let mesh = plate();
        let w = crate::check::make(mesh.shape(), &AS_DRAWN, &job(m, "alu"), "film", &Watch::default()).unwrap();
        let t = std::time::Instant::now();
        let f = crate::Film::new(&w.plan, &w.files, &tools(&w.plan), &w.report, 45_000, &Watch::default()).unwrap();
        println!("{m}: film in {:.0?}, {} ways", t.elapsed(), f.ways.len());
        assert!((f.secs() / w.plan.secs() - 1.0).abs() < 0.05, "{} {}", f.secs(), w.plan.secs());
        assert_eq!(f.scenes.len(), w.plan.sides.iter().map(|s| s.ops.iter().filter(|o| o.on).count()).sum::<usize>());
        assert!(f.scenes.windows(2).all(|q| q[0].ways.1 == q[1].ways.0 && q[0].to <= q[1].from + 1e-9));
        let n = |t: f64| f.at(t).unwrap();
        let (mut a, mut b) = (None, None);
        // there in steps, and at once
        for k in 0..=40 { f.roll(&mut a, &n(f.secs() * 0.6 * f64::from(k) / 40.0)); }
        f.roll(&mut b, &n(f.secs()));
        f.roll(&mut b, &n(f.secs() * 0.6));
        assert!(a.as_ref().unwrap().block == b.as_ref().unwrap().block);
        let mut r = None;
        let t = std::time::Instant::now();
        f.roll(&mut r, &n(0.0));
        let first = f.skin(r.as_ref().unwrap());
        // the block as it came: its top and its four sides
        assert!(first.v.len() > 4 && first.v.iter().any(|v| v.2 == 0), "{}", first.v.len());
        let mid = f.skin(a.as_ref().unwrap());
        println!("skins of {} and {} corners in {:.0?}", first.v.len(), mid.v.len(), t.elapsed());
        f.roll(&mut r, &n(f.secs()));
        let last = r.as_ref().unwrap();
        let s = f.skin(last);
        // over the part itself nothing is left
        let (size, side) = (w.plan.sides[n(f.secs()).side].part.size, n(f.secs()).side);
        let over = s.v.iter().filter(|v| v.1[2] > 0.9 && v.0[2] > 0.1 && v.0[0] > 1.0 && v.0[1] > 1.0 && f64::from(v.0[0]) < size[0] - 1.0 && f64::from(v.0[1]) < size[1] - 1.0).count();
        assert!(over < 40, "{m} side {side}: {over}");
        // a line of the text and its moment
        let q = f.ways[f.ways.len() / 2];
        assert!((f.when(q.file, q.line).unwrap() - f.ends[f.ways.len() / 2]).abs() < 1e-6);
        assert!(!f.lines(0, 100_000)[0].is_empty());
    }
}
/// The side with all the pockets looks up, however it was drawn.
#[test]
fn the_right_side_up() {
    let m = plate();
    let l = crate::lays(m.shape(), None, None);
    assert!(l[0].turn == AS_DRAWN || l[0].is(&AS_DRAWN), "{l:?}");
    // the same part, drawn on its side
    let mut t = m.p.clone();
    for p in &mut t { *p = [p[0], p[2], -p[1]]; }
    let l = crate::lays(Shape { points: &t, tri: &m.t, face: &m.f }, None, None);
    assert!(l[0].name == "On its side" && l[0].lost(true) < 1.0 && l[0].holds, "{l:?}");
    for q in &l { println!("{} never {:.0} below {:.0} holds {} {:?}", q.name, q.never, q.below, q.holds, q.size); }
}

/// The outlines from single lines are those that all triangles together have.
#[test]
fn outlines_as_from_every_triangle() {
    for seed in 40..70 {
        let (m, _, say) = random(seed);
        let Some(p) = crate::form::Part::new(m.shape(), &AS_DRAWN) else { continue };
        for k in [-0.1, 0.13, 0.5, 0.501, 0.87] {
            let z = p.size[2] * k;
            // each triangle cut at this height by itself
            let l: Area = (0..p.tri.len()).filter(|i| matches!(p.lies[*i], crate::form::Lies::Flat | crate::form::Lies::Slope)).filter_map(|i| {
                let t = p.t(i);
                let mut r = vec![];
                for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); if a[2] > z { r.push(pt(a[0], a[1])); } if (a[2] > z) != (b[2] > z) { let k = (z - a[2]) / (b[2] - a[2]); r.push(pt(a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k)); } }
                (r.len() > 2).then_some(r)
            }).collect();
            let (a, b) = (p.shadow(z - 1e-4), app_print::area::clean(&l));
            let off = app_print::area::total(&sub(&a, &b)) + app_print::area::total(&sub(&b, &a));
            assert!(off / U / U < 0.02, "{say} at {k}: {} mm² differ", off / U / U);
        }
    }
}
/// Where a tool may be it never touches the part, at any height, before and after the part is cut out.
#[test]
fn free_is_free() {
    let get = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut bad = vec![];
    for seed in get("FROM", 2052)..get("FROM", 2052) + get("COUNT", 10) {
        let (m, _, say) = random(seed);
        let Some(p) = crate::form::Part::new(m.shape(), &AS_DRAWN) else { continue };
        let (size, outline, side) = (p.size, p.shadow(-1.0), 26.0);
        for cut in [None, Some(16.4)] { for d in [12.0, 6.0, 3.0] { for k in 0..=8 {
            let f = crate::clear::Field { part: &p, lo: [-side, -side, 0.0], hi: [size[0] + side, size[1] + side, size[2]], shut: vec![], jaws: None, sheet: true, cut, outline: outline.clone(), shadows: Default::default() };
            let z = size[2] * f64::from(k) / 8.01 - 0.3;
            let free = f.free(z, &Tool::new(crate::tools::Kind::Flat, d), 25.0, 0.2, None);
            let into = app_print::area::total(&app_print::area::and(&free, &app_print::area::offset(&p.shadow(z), d * 0.45 * U, 200.0))) / U / U;
            if into > 1e-3 { bad.push(format!("{say}: cut {cut:?}, {d} mm at {z:.2}: {into:.3} mm² are in the part")); }
        } } }
    }
    assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
}
