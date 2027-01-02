//! No hole of a cabinet runs into another one or comes out where it should not.
use app_wood::{Ask, Bind, Board, Doors, How, Plan, Rear, Stuff, Tool, Use, cabinet, chest, Chest};
use kern_math::Vec3;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn of(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    fn in_(&mut self, a: f64, b: f64) -> f64 { (a + (b - a) * (self.next() % 10_000) as f64 / 10_000.0).round() }
}
/// How near two stretches come to each other.
fn near(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f64 {
    let (mut best, n) = (f64::INFINITY, 40);
    // good enough: points on one against the exact distance to the other
    for i in 0..=n { let p = a + (b - a) * (f64::from(i) / f64::from(n)); let u = d - c; let t = ((p - c).dot(u) / u.dot(u)).clamp(0.0, 1.0); best = best.min(p.dist(c + u * t)); }
    best
}
fn wrong(p: &Plan) -> Vec<String> {
    let mut bad = vec![];
    for (i, b) in p.boards.iter().enumerate() {
        let b: &Board = b;
        let all: Vec<_> = p.ops.iter().filter(|o| o.board == i).filter_map(|o| if let Tool::Drill { at, dir, d, deep, what, .. } = &o.tool { Some((*at, *dir, *d, *deep, *what)) } else { None }).filter(|h| h.4 != Use::Corner).collect();
        for (k, h) in all.iter().enumerate() {
            let (q, v) = (b.frame.to_local(h.0), b.frame.dir_to_local(h.1));
            let size = [b.l, b.w, b.t];
            let (q, v) = ([q.x, q.y, q.z], [v.x, v.y, v.z]);
            for n in 0..3 {
                if v[n].abs() > 0.9 {
                    let begins = if v[n] > 0.0 { q[n] } else { size[n] - q[n] };
                    if begins.abs() > 1e-6 { bad.push(format!("{}: {:?} does not begin at a face", b.name.english(), h.4)); }
                    let left = size[n] - h.3;
                    let through = matches!(h.4, Use::Screw | Use::Handle);
                    if through != (left.abs() < 1e-6) || !through && left < 0.99 { bad.push(format!("{}: {:?} leaves {left} mm", b.name.english(), h.4)); }
                } else if q[n] - h.2 / 2.0 < 0.9 || q[n] + h.2 / 2.0 > size[n] - 0.9 { bad.push(format!("{}: {:?} ⌀{} is {:.2} mm from a rim of {} at {n}", b.name.english(), h.4, h.2, q[n].min(size[n] - q[n]) - h.2 / 2.0, size[n])); }
            }
            for o in &all[..k] { let along = (o.0 - h.0).dot(h.1); let aside = (o.0 - h.0 - h.1 * along).norm(); let s = if h.1.dot(o.1) < -0.9 && aside < (h.2 + o.2) / 2.0 { along - h.3 - o.3 } else { near(h.0, h.0 + h.1 * h.3, o.0, o.0 + o.1 * o.3) - (h.2 + o.2) / 2.0 }; if s < 0.9 { bad.push(format!("{}: {:?} and {:?} are {s:.2} mm from each other", b.name.english(), h.4, o.4)); } }
        }
    }
    bad.sort(); bad.dedup(); bad
}
#[test]
fn no_hole_meets_another() {
    let mut r = Dice(0x9e37_79b9_7f4a_7c15);
    let (mut made, mut no, mut bad) = (0, std::collections::BTreeMap::<String, usize>::new(), vec![]);
    for n in 0..4000 {
        let t = [16.0, 18.0, 19.0, 22.0, 15.0][r.of(5)];
        let a = Ask { w: r.in_(250.0, 1800.0), d: r.in_(250.0, 700.0), h: r.in_(300.0, 2300.0), t, thin: [3.0, 5.0, 8.0][r.of(3)], side: [12.0, 15.0][r.of(2)], how: How { bind: [Bind::Dowel, Bind::Screw][r.of(2)], ..How::default() },
            rear: [Rear::None, Rear::Groove, Rear::On][r.of(3)], plinth: [0.0, 60.0, 80.0, 100.0][r.of(4)], cols: 1 + r.of(4), shelves: r.of(6), loose: r.of(3) > 0, rows: r.of(2) > 0, doors: [Doors::None, Doors::One, Doors::Two][r.of(3)], drawers: r.of(4), ..Ask::default() };
        match cabinet(&a) { Ok(p) => { made += 1; for b in wrong(&p) { bad.push((n, b, a.clone())); } } Err(e) => *no.entry(e.english().chars().filter(|c| !c.is_ascii_digit()).collect()).or_default() += 1 }
    }
    println!("{made} cabinets made, {no:#?}");
    let mut kinds = std::collections::BTreeMap::<String, (usize, String)>::new();
    for (n, b, a) in &bad { kinds.entry(b.split(": ").nth(1).unwrap().chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect()).or_insert((0, format!("{n} {b} {a:?}"))).0 += 1; }
    assert!(bad.is_empty(), "{kinds:#?}");
    assert!(made > 1500);
}
#[test]
fn a_box_with_dowels_has_room_for_them() {
    for t in [10.0, 12.0, 18.0] { let p = chest(&Chest { t, h: 150.0, ..Chest::default() }).unwrap(); let w = wrong(&p); assert!(w.is_empty(), "{t}: {w:#?}"); }
    assert!(chest(&Chest::default()).unwrap().boards.iter().all(|b| b.stuff == Stuff::Sheet));
}
