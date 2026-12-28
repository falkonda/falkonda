//! Many assemblies made by chance, checked by arithmetic that has nothing to do with the solver.

mod common;
use app_joint::*;
use common::*;

const KINDS: [Kind; 8] = [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Screw { pitch: 5.0 }, Kind::Slot];

/// How much is made of what.
#[derive(Clone, Copy)]
struct Mix { parts: usize, loops: usize, limits: bool, links: usize, held: usize }

/// Parts are thrown into space, and then joined where they are, so everything holds from the beginning. The first one stands on the ground.
fn random(rnd: &mut Rnd, mix: Mix) -> Assembly {
    let mut a = Assembly::new();
    let c: Vec<CompId> = (0..mix.parts).map(|i| a.part(format!("Part {i}"))).collect();
    a.set_ground(c[0], true).unwrap();
    for &c in &c { a.set_world(c, rnd.place(100.0)).unwrap(); }
    for i in 1..mix.parts + mix.loops {
        let (p, q) = if i < mix.parts { (c[rnd.below(i)], c[i]) } else { loop { let (p, q) = (rnd.pick(&c), rnd.pick(&c)); if p != q { break (p, q); } } };
        let kind = rnd.pick(&KINDS);
        let v: Vec<f64> = kind.values().iter().map(|(u, n)| match u { Unit::Mm => rnd.between(-40.0, 40.0), Unit::Degrees if *n == "tilt about y" => rnd.between(-70.0, 70.0), Unit::Degrees => rnd.between(-170.0, 170.0) }).collect();
        let (offset, start, flip) = (rnd.between(-10.0, 10.0), rnd.between(-90.0, 90.0), rnd.next() < 0.5);
        let from = of(&rnd.place(100.0));
        let mut ask = kind.between(put(&a, p, &from), put(&a, q, &across(&from, &kind, &v, offset, start, flip))).offset(offset).start(start).flip(flip);
        if mix.limits { for (k, v) in v.iter().enumerate() { if rnd.next() < 0.4 { ask = ask.limits_of(k, Some(v - rnd.between(5.0, 60.0)), Some(v + rnd.between(5.0, 60.0))); } } }
        let j = a.tie(ask).unwrap();
        for (k, v) in v.iter().enumerate() { if !matches!(kind, Kind::Ball) { near(a.joint(j).unwrap().values()[k].now, *v, 1e-9, "read as it was made"); } }
    }
    // numbers that hang on each other, or are held, as they are now
    let all: Vec<Val> = a.joints().iter().filter(|j| j.kind != Kind::Ball).flat_map(|j| (0..j.kind.free() as u8).map(|k| j.id.val(k))).collect();
    if all.len() > 1 { for _ in 0..mix.links { let (f, t) = (rnd.pick(&all), rnd.pick(&all)); if f != t { a.link(f, t, rnd.pick(&[-2.0, -0.5, 0.3, 1.0, 3.0]), None).unwrap(); } } }
    if !all.is_empty() { for _ in 0..mix.held { let v = rnd.pick(&all); let now = a.joint(v.joint).unwrap().values()[v.k as usize].now; a.set_drive(v, Some(now)).unwrap(); } }
    holds(&a, 1e-9, 1e-9, "as it is made");
    a
}
/// Every loose part goes a little out of place.
fn shaken(a: &Assembly, rnd: &mut Rnd, mm: f64, degrees: f64) -> Assembly {
    let mut b = a.clone();
    for c in a.components().iter().filter(|c| !c.ground) {
        let turn = Place::turned(c.place.at, rnd.vec(1.0), rnd.between(-degrees, degrees)).unwrap_or(Place::HOME);
        let mut p = c.place.then(&turn);
        p.at = p.at + rnd.vec(mm);
        b.set_place(c.id, p).unwrap();
    }
    b
}

#[test]
fn shaken_and_solved() {
    let mut rnd = Rnd(1234);
    let (mut worst, mut loops) = (0.0f64, 0);
    for round in 0..600 {
        let parts = 2 + rnd.below(11);
        let mix = Mix { parts, loops: rnd.below(4), limits: round % 3 == 0, links: if round % 4 == 0 { 1 + rnd.below(2) } else { 0 }, held: if round % 5 == 0 { 1 } else { 0 } };
        let a = random(&mut rnd, mix);
        loops += mix.loops;
        // as it is nothing has to move
        let mut b = a.clone();
        let s = b.solve();
        assert!(s.ok && s.moved < 1e-8, "round {round}: {s:?}");
        holds(&b, 1e-8, 1e-8, &format!("round {round}, untouched"));
        let mut b = shaken(&a, &mut rnd, 2.0, 1.5);
        let s = b.solve();
        assert!(s.ok, "round {round}: {:?}", b.state().clash);
        holds(&b, 1e-8, 1e-8, &format!("round {round}, shaken"));
        worst = worst.max(s.off.mm);
        assert!(b.off().mm < 1e-8 && b.off().degrees < 1e-8, "round {round}: {:?}", b.off());
        // solved again nothing moves, to the last bit
        let c = b.clone();
        b.solve();
        assert!(b == c, "round {round}: {:?}", b.to_text().lines().zip(c.to_text().lines()).filter(|(p, q)| p != q).collect::<Vec<_>>());
        assert_eq!(Assembly::from_text(&b.to_text()).unwrap(), b);
    }
    assert!(loops > 500 && worst < 1e-9, "{worst}");
}

/// In how many ways parts can move, by how fast they may go: every joint says which speeds of its two sides have to be the same.
fn free_by_hand(a: &Assembly) -> usize {
    let loose: Vec<CompId> = a.components().iter().filter(|c| !c.ground).map(|c| c.id).collect();
    let n = 6 * loose.len();
    let mut rows: Vec<Vec<f64>> = vec![];
    let far = 100.0;
    // the speed of `on` at `p` along `d`, or about `d`, as a row of all six speeds of each part
    let speed = |on: CompId, p: Vec3, d: Vec3, turn: bool, sign: f64, row: &mut Vec<f64>| {
        let Some(i) = loose.iter().position(|c| *c == on) else { return };
        let (w, m) = if turn { (d, Vec3::ZERO) } else { (p.cross(d) / far, d) };
        for (k, v) in [w.x, w.y, w.z, m.x, m.y, m.z].into_iter().enumerate() { row[6 * i + k] += sign * v; }
    };
    let mut rates: Vec<(Val, Vec<f64>)> = vec![];
    for j in a.joints().iter().filter(|j| j.on) {
        let (p, q) = (times(&world(a, j.a.on), &seen(&j.a)), times(&world(a, j.b.on), &seen(&j.b)));
        let axis = |k: usize| Vec3::new(p[0][k], p[1][k], p[2][k]);
        let at = Vec3::new(q[0][3], q[1][3], q[2][3]);
        // one against the other: along or about an axis of the first connector
        let row = |k: usize, turn: bool| { let mut r = vec![0.0; n]; speed(j.b.on, at, axis(k), turn, 1.0, &mut r); speed(j.a.on, at, axis(k), turn, -1.0, &mut r); r };
        let (go, turn): (&[usize], &[usize]) = match j.kind {
            Kind::Rigid => (&[0, 1, 2], &[0, 1, 2]),
            Kind::Turning => (&[0, 1, 2], &[0, 1]),
            Kind::Sliding => (&[0, 1], &[0, 1, 2]),
            Kind::Cylinder => (&[0, 1], &[0, 1]),
            Kind::Flat => (&[2], &[0, 1]),
            Kind::Ball => (&[0, 1, 2], &[]),
            Kind::Screw { .. } => (&[0, 1], &[0, 1]),
            Kind::Slot => (&[1, 2], &[0, 1]),
        };
        for &k in go { rows.push(row(k, false)); }
        for &k in turn { rows.push(row(k, true)); }
        if let Kind::Screw { pitch } = j.kind { rows.push(row(2, false).iter().zip(row(2, true)).map(|(g, t)| g - pitch / std::f64::consts::TAU / far * t).collect()); }
        // how fast its numbers go, in mm and in turns times 100 mm
        let its: Vec<(usize, bool)> = match j.kind { Kind::Rigid | Kind::Ball => vec![], Kind::Turning | Kind::Screw { .. } => vec![(2, true)], Kind::Sliding => vec![(2, false)], Kind::Cylinder => vec![(2, false), (2, true)], Kind::Flat => vec![(0, false), (1, false), (2, true)], Kind::Slot => vec![(0, false), (2, true)] };
        for (k, (axis, turn)) in its.into_iter().enumerate() { rates.push((j.id.val(k as u8), row(axis, turn))); }
    }
    let rate = |v: Val| rates.iter().find(|r| r.0 == v).map(|r| r.1.clone());
    let unit = |v: Val| match a.joint(v.joint).unwrap().kind.values()[v.k as usize].0 { Unit::Mm => 1.0, Unit::Degrees => 180.0 / std::f64::consts::PI / far };
    for l in a.links() { if let (Some(f), Some(t)) = (rate(l.from), rate(l.to)) { let (p, q) = (l.ratio * unit(l.from), unit(l.to)); let most = p.abs().max(q); rows.push(f.iter().zip(&t).map(|(f, t)| (q * t - p * f) / most).collect()); } }
    for j in a.joints() { for (k, v) in j.values().iter().enumerate() { if v.drive.is_some() { rows.extend(rate(j.id.val(k as u8))); } } }
    // how many of the rows say something of their own: always the largest number that is left goes first
    let mut rank = 0;
    while let Some((i, k, most)) = rows.iter().enumerate().flat_map(|(i, r)| r.iter().enumerate().map(move |(k, v)| (i, k, v.abs()))).max_by(|a, b| a.2.total_cmp(&b.2)) {
        if most < 1e-7 { break; }
        let r = rows.swap_remove(i);
        for o in &mut rows { let f = o[k] / r[k]; if f != 0.0 { for (o, r) in o.iter_mut().zip(&r) { *o -= f * r; } } }
        rank += 1;
    }
    n - rank
}

#[test]
fn as_many_ways_as_counted_by_hand() {
    let mut rnd = Rnd(77);
    let mut seen = [0; 40];
    for round in 0..500 {
        let mix = Mix { parts: 2 + rnd.below(7), loops: rnd.below(4), limits: false, links: rnd.below(3) / 2, held: rnd.below(5) / 4 };
        let a = random(&mut rnd, mix);
        let s = a.state();
        assert!(s.clash.is_none(), "round {round}: {:?}", s.clash);
        let n = free_by_hand(&a);
        assert_eq!(s.free, n, "round {round}: {:?}", a.joints().iter().map(|j| (j.kind, j.a.on, j.b.on)).collect::<Vec<_>>());
        assert_eq!(a.ways().iter().map(|w| w.n).sum::<usize>(), n, "round {round}");
        assert_eq!(s.loose.is_empty(), n == 0);
        seen[n.min(39)] += 1;
    }
    assert!(seen[0] > 10 && seen[1] > 10 && seen[5] > 10, "{seen:?}");
}

#[test]
fn pulled_about() {
    let mut rnd = Rnd(99);
    let (mut back, mut all) = (0, 0);
    for round in 0..150 {
        let mix = Mix { parts: 3 + rnd.below(8), loops: rnd.below(3), limits: round % 2 == 0, links: usize::from(round % 5 == 0), held: 0 };
        let mut a = random(&mut rnd, mix);
        let start = a.clone();
        let c = a.components()[1 + rnd.below(mix.parts - 1)].id;
        let p = a.world(c).point(rnd.vec(40.0));
        let (u, w) = (rnd.vec(60.0), rnd.vec(60.0));
        let mut d = Drag::new(c, p);
        for i in 1..=60 {
            let t = f64::from(i) / 60.0 * std::f64::consts::TAU;
            let to = p + u * t.sin() + w * (1.0 - t.cos());
            let s = d.step(&mut a, to);
            assert!(s.ok, "round {round}, step {i}: {:?}", a.state().clash);
            holds(&a, 1e-8, 1e-8, &format!("round {round}, step {i}"));
            // what it says is so
            near(s.at.dist(to), s.off, 1e-9, "how far it is off");
        }
        all += 1;
        if a.components().iter().zip(start.components()).all(|(p, q)| p.place.at.dist(q.place.at) < 1e-4) { back += 1; }
    }
    assert!(back * 10 >= all * 9, "only {back} of {all} came back to where they began");
}
