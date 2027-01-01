//! What two nearly equal solids differ by. Taken whole, the kernel often gives up on them, because most of their faces lie on each
//! other without being the same. So the places where they differ are looked for first, and only a block around each is compared.
use kern_math::{Aabb3, Frame, Vec3};
use kern_occt::{Body, Occt, show};
use kern_script::kernel::{BoolOp, Ctx, EdgeKind, Kernel};
use rayon::prelude::*;
use std::collections::HashMap;

/// Lines that are drawn this near to each other are the same.
const NEAR: f64 = 5e-3;
/// More places than this are no small change.
const PLACES: usize = 48;

pub(super) fn size(l: &[Body]) -> f64 { l.iter().filter_map(|b| b.mass().ok()).map(|m| m.volume).sum() }
pub(super) fn cut(cx: &Ctx, a: &Body, b: &[Body]) -> Option<Vec<Body>> {
    let tools: Vec<&Body> = b.iter().collect();
    let mut l = Occt.boolean(cx, BoolOp::Difference, &[a], &tools).ok()?;
    l.retain(|p| p.mass().is_ok_and(|m| m.volume > 1e-7));
    Some(l)
}
/// How far off a volume may be, because the edges of a file are rough.
fn rough(l: &[Body]) -> f64 { l.iter().filter_map(|b| crate::solid::Measure::of(b).ok()).map(|m| 2.0 * m.loose * m.area).sum() }
/// Whether pieces are what lies between two sizes. Nothing at all is no answer if these differ.
pub(super) fn sound(own: f64, want: f64, less: &[Body], more: &[Body]) -> bool {
    let (l, m) = (size(less), size(more));
    (own - l + m - want).abs() <= 1e-6 * own.max(want) + 1e-3 * (l + m).min((own - want).abs() + 0.1 * (l + m))
}

type Bit = (Vec3, Vec3);
/// The places along a curve, close enough for straight bits between them.
fn fine(p: &[Vec3], round: Option<(Vec3, Vec3, f64)>) -> Vec<Vec3> {
    const N: usize = 16;
    let (n, closed) = (p.len(), p[0].dist(p[p.len() - 1]) < 1e-9);
    let at = |i: isize| if i < 0 { if closed { p[n - 2] } else { p[0] * 2.0 - p[1] } } else if i as usize >= n { if closed { p[1] } else { p[n - 1] * 2.0 - p[n - 2] } } else { p[i as usize] };
    let mut out = vec![];
    for i in 0..n as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..N {
            let t = k as f64 / N as f64;
            let q = b + (c - a) * (0.5 * t) + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (0.5 * t * t) + (b * 3.0 - a - c * 3.0 + d) * (0.5 * t * t * t);
            out.push(match round { Some((o, z, r)) => { let v = q - o; let v = v - z * v.dot(z); let along = (b - o).dot(z); if v.norm() > 0.0 { o + z * along + v * (r / v.norm()) } else { q } } None => q });
        }
    }
    out.push(p[n - 1]);
    out
}
/// The edges of a body in short straight bits.
fn bits(b: &Body) -> Vec<Vec<Bit>> {
    (0..b.parts.edges.len()).into_par_iter().map(|i| {
        let mut p = show::trace(b, i);
        if p.len() > 2 { p = fine(&p, b.edges().ok().and_then(|e| if let EdgeKind::Circle { center, axis, r } = e.get(i)?.kind { Some((center, axis, r)) } else { None })); }
        p.windows(2).map(|w| (w[0], w[1])).collect()
    }).collect()
}
fn off(p: Vec3, (a, b): &Bit) -> f64 {
    let d = *b - *a;
    let t = if d.dot(d) > 0.0 { ((p - *a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(*a + d * t)
}
/// Bits by where they are, so that not all have to be asked.
struct Grid { bits: Vec<Bit>, cells: HashMap<[i32; 3], Vec<u32>>, step: f64 }
impl Grid {
    fn new(bits: Vec<Bit>, step: f64) -> Self {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (n, b) in bits.iter().enumerate() {
            // Long bits go in piece by piece: the box around a slanting one would be mostly empty.
            let k = (b.0.dist(b.1) / step).ceil().max(1.0) as usize;
            for i in 0..k {
                let at = |i: usize| b.0 + (b.1 - b.0) * (i as f64 / k as f64);
                let x = Aabb3::from_points([at(i), at(i + 1)]).inflate(NEAR);
                let (l, h) = (Self::cell(x.min, step), Self::cell(x.max, step));
                for a in l[0]..=h[0] { for b in l[1]..=h[1] { for c in l[2]..=h[2] { let v = cells.entry([a, b, c]).or_default(); if v.last() != Some(&(n as u32)) { v.push(n as u32); } } } }
            }
        }
        Self { bits, cells, step }
    }
    fn cell(p: Vec3, step: f64) -> [i32; 3] { [p.x, p.y, p.z].map(|v| (v / step).floor() as i32) }
    /// Whether something is drawn at a place.
    fn there(&self, p: Vec3) -> bool { self.cells.get(&Self::cell(p, self.step)).is_some_and(|l| l.iter().any(|n| off(p, &self.bits[*n as usize]) < NEAR)) }
}
/// Boxes around what is drawn in `a` and not in the others. A face with nothing but new edges is new as a whole.
fn alone(a: &Body, own: &[Vec<Bit>], others: &Grid, step: f64) -> Option<Vec<Aabb3>> {
    let each: Vec<(Vec<Aabb3>, bool)> = own.par_iter().map(|e| {
        let (mut l, mut seen) = (vec![], vec![]);
        for bit in e {
            let n = (bit.0.dist(bit.1) / step).ceil().max(if e.len() == 1 { 4.0 } else { 1.0 }) as usize;
            let at = |i: usize| bit.0 + (bit.1 - bit.0) * (i as f64 / n as f64);
            let new: Vec<bool> = (0..=n).map(|i| { let p = at(i); !others.there(p) }).collect();
            l.extend((0..n).filter(|i| new[*i] || new[*i + 1]).map(|i| Aabb3::from_points([at(i), at(i + 1)])));
            seen.extend(new);
        }
        // The ends of a new edge may lie on an old one.
        let all = seen.len() > 2 && seen[1..seen.len() - 1].iter().filter(|n| !**n).count() * 20 <= seen.len();
        (l, all)
    }).collect();
    let (edges, faces) = (a.edges().ok()?, a.faces().ok()?);
    let mut new: Vec<bool> = vec![true; faces.len()];
    for (e, (_, all)) in edges.iter().zip(&each) { for f in e.faces { if let Some(n) = new.get_mut(f) { *n &= *all; } } }
    Some(each.into_iter().flat_map(|e| e.0).chain(faces.iter().zip(new).filter(|f| f.1).map(|f| f.0.bounds)).collect())
}
/// Boxes that touch become one.
fn together(l: Vec<Aabb3>, room: f64) -> Vec<Aabb3> {
    let mut out: Vec<Aabb3> = vec![];
    for b in l {
        let mut b = b.inflate(room);
        while let Some(i) = out.iter().position(|o| o.intersects(&b)) { b = b.union(out.swap_remove(i)); }
        out.push(b);
    }
    out
}
fn block(cx: &Ctx, b: &Aabb3) -> Option<Body> { Occt.cuboid(cx, &Frame::WORLD.with_origin(b.min), b.size()).ok() }
/// What lies in a block. A cut can lose something without a word, so what is left outside has to fit to it.
fn inside(cx: &Ctx, l: &[Body], b: &Aabb3) -> Option<Vec<Body>> {
    let block = block(cx, b)?;
    let mut out = vec![];
    for x in l.iter().filter(|x| x.bounds().is_ok_and(|x| x.intersects(b))) {
        let (a, c) = rayon::join(|| Occt.boolean(cx, BoolOp::Intersection, &[x], &[&block]).ok(), || cut(cx, x, std::slice::from_ref(&block)));
        let (a, c, all) = (a?, c?, x.mass().ok()?.volume);
        if (size(&a) + size(&c) - all).abs() > 1e-5 * all + rough(std::slice::from_ref(x)).min(1e-3 * all) { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("  a block does not fit: {:.4} in it and {:.4} beside it, of {all:.4}", size(&a), size(&c)); } return None; }
        // It may also say that they do not meet at all.
        let spot = |i: usize| { let s = b.size(); b.min + Vec3::new(s.x * ((i % 5) as f64 + 0.47) / 5.0, s.y * ((i / 5 % 5) as f64 + 0.53) / 5.0, s.z * ((i / 25) as f64 + 0.51) / 5.0) };
        if size(&a) <= 1e-9 * all && (0..125).any(|i| Occt.contains(x, spot(i)).unwrap_or(false)) { return None; }
        out.extend(a);
    }
    Some(out)
}
/// The same with a block that is a little larger, where it does not work with this one.
fn insides(cx: &Ctx, own: &[Body], want: &[Body], b: &Aabb3, room: f64) -> Option<(Vec<Body>, Vec<Body>, Aabb3)> {
    let more = [0.0, 0.0137, 0.0411, 0.0893, 0.171].map(|k| k * b.size().norm());
    // Beside others there is only room for a little.
    let more = if more[1] < room { more } else { [0.0, 0.19, 0.37, 0.61, 0.89].map(|k| k * room) };
    more.iter().filter(|m| **m == 0.0 || **m < room).find_map(|m| { if cx.cancel.is_cancelled() { return None; } let b = b.inflate(*m); let (x, y) = rayon::join(|| inside(cx, own, &b), || inside(cx, want, &b)); Some((x?, y?, b)) })
}
/// How much a place may grow until it meets one of the others, if these grow as well.
fn room(l: &[Aabb3], i: usize) -> f64 {
    let gap = |a: &Aabb3, b: &Aabb3| (b.min.x - a.max.x).max(a.min.x - b.max.x).max(b.min.y - a.max.y).max(a.min.y - b.max.y).max(b.min.z - a.max.z).max(a.min.z - b.max.z);
    l.iter().enumerate().filter(|o| o.0 != i).map(|o| 0.49 * gap(&l[i], o.1)).fold(f64::INFINITY, f64::min)
}
fn both(cx: &Ctx, a: &[Body], b: &[Body]) -> Option<(Vec<Body>, Vec<Body>)> {
    let one = |a: &[Body], b: &[Body]| -> Option<Vec<Body>> { let mut l = vec![]; for x in a { l.extend(cut(cx, x, b)?); } Some(l) };
    let (less, more) = rayon::join(|| one(a, b), || one(b, a));
    let (less, more) = (less?, more?);
    sound(size(a), size(b), &less, &more).then_some((less, more))
}
/// The difference in one block. If that fails, in its halves.
fn within(cx: &Ctx, own: &[Body], want: &[Body], b: Aabb3, room: f64, deep: usize) -> Option<(Vec<Body>, Vec<Body>)> {
    if let Some((x, y, _)) = insides(cx, own, want, &b, room) && let Some(r) = both(cx, &x, &y) { return Some(r); }
    if deep == 0 { return None; }
    let s = b.size();
    // Not quite in the middle: many parts have a plane of symmetry there.
    let (mut p, mut q) = (b, b);
    let mid = |a: f64, b: f64| a + (b - a) * 0.4871;
    if s.x >= s.y && s.x >= s.z { p.max.x = mid(b.min.x, b.max.x); q.min.x = p.max.x; } else if s.y >= s.z { p.max.y = mid(b.min.y, b.max.y); q.min.y = p.max.y; } else { p.max.z = mid(b.min.z, b.max.z); q.min.z = p.max.z; }
    let (p, q) = rayon::join(|| within(cx, own, want, p, room, deep - 1), || within(cx, own, want, q, room, deep - 1));
    let ((mut a, mut b), (c, d)) = (p?, q?);
    a.extend(c); b.extend(d);
    Some((a, b))
}

/// Where the kernel cannot tell the two apart, all of the block goes, and what the file has there comes in its place.
fn swapped(cx: &Ctx, own: &[Body], want: &[Body], b: &Aabb3, room: f64) -> Option<(Vec<Body>, Vec<Body>, f64)> {
    let (x, y, b) = insides(cx, own, want, b, room)?;
    let block = block(cx, &b)?;
    if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("a block of {:?} is swapped, {:.4} for {:.4}", b.size(), size(&x), size(&y)); }
    Some((vec![block], y, size(&x)))
}
/// What goes and what comes.
pub(super) fn differ(cx: &Ctx, own: &[Body], want: &[Body], swap: bool) -> Option<(Vec<Body>, Vec<Body>)> {
    let whole = own.iter().chain(want).try_fold(Aabb3::EMPTY, |x, b| b.bounds().ok().map(|b| x.union(b)))?;
    let big = whole.size().norm();
    let (a, b): (Vec<_>, Vec<_>) = (own.iter().map(bits).collect(), want.iter().map(bits).collect());
    let flat = |l: &[Vec<Vec<Bit>>]| l.iter().flatten().flatten().copied().collect::<Vec<Bit>>();
    // The more is drawn, the smaller the cells: a fine pattern would fill a few of them with thousands of bits.
    let grid = |l: Vec<Bit>| { let step = big / (0.5 * (l.len() as f64).sqrt()).clamp(60.0, 600.0); Grid::new(l, step.max(4.0 * NEAR)) };
    let (all_a, all_b) = (grid(flat(&a)), grid(flat(&b)));
    let mut places = vec![];
    for (x, e) in own.iter().zip(&a) { places.extend(alone(x, e, &all_b, big / 100.0)?); }
    for (x, e) in want.iter().zip(&b) { places.extend(alone(x, e, &all_a, big / 100.0)?); }
    // Odd numbers, so that the blocks do not end where a face lies.
    let apart = |room: f64| together(places.clone(), room);
    let volume = |b: &Aabb3| { let s = b.size(); s.x * s.y * s.z };
    let mut places = apart(big * 0.00713 + 0.0137);
    // Changes that lie close together all over a body would make one place of it.
    if places.iter().any(|p| volume(p) > 0.5 * volume(&whole)) { let near = apart(big * 0.00071 + 0.0137); if near.len() > places.len() && near.len() <= PLACES { places = near; } }
    if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{} places in {:?}: {:?}", places.len(), whole.size(), places.iter().take(8).map(|p| [p.min.x, p.min.y, p.min.z, p.max.x, p.max.y, p.max.z]).collect::<Vec<_>>()); }
    if places.is_empty() || places.len() > PLACES { return None; }
    let all: Vec<_> = places.par_iter().enumerate().map(|(i, p)| if swap { None } else { within(cx, own, want, *p, room(&places, i), 1) }.map(|(l, m)| { let v = size(&l); (l, m, v) }).or_else(|| swapped(cx, own, want, p, room(&places, i)))).collect::<Option<_>>()?;
    let (mut less, mut more, mut gone) = (vec![], vec![], 0.0);
    for (l, m, v) in all { less.extend(l); more.extend(m); gone += v; }
    let (a, b, m) = (size(own), size(want), size(&more));
    (gone < 0.8 * a && (a - gone + m - b).abs() <= 1e-6 * a.max(b) + 1e-3 * (a - b).abs().min(gone + m) + rough(own).max(rough(want)).min(0.05 * (gone + m))).then_some((less, more))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cx() -> Ctx { Ctx::new(0, Default::default()) }
    fn bar(low: [f64; 3], high: [f64; 3]) -> Body { let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]); Occt.cuboid(&cx(), &Frame::WORLD.with_origin(v(low)), v(high) - v(low)).unwrap() }
    /// A plate that lost a notch at one end and got a block at the other.
    fn plates() -> ([Body; 1], [Body; 1]) {
        let own = bar([0.0, 0.0, 0.0], [100.0, 60.0, 10.0]);
        let less = cut(&cx(), &own, &[bar([-1.0, -1.0, 4.0], [7.0, 9.0, 11.0])]).unwrap();
        let more = Occt.boolean(&cx(), BoolOp::Union, &[&less[0], &bar([80.0, 40.0, 10.0], [90.0, 50.0, 15.0])], &[]).unwrap();
        ([own], [more.into_iter().next().unwrap()])
    }
    #[test]
    fn only_what_changed_is_found() {
        let (own, want) = plates();
        let (less, more) = differ(&cx(), &own, &want, false).unwrap();
        assert!((size(&less) - 7.0 * 9.0 * 6.0).abs() < 1e-6 && (size(&more) - 500.0).abs() < 1e-6, "{} {}", size(&less), size(&more));
        assert!(differ(&cx(), &own, &own, false).is_none(), "nothing changed");
    }
    #[test]
    fn blocks_are_swapped_whole() {
        let (own, want) = plates();
        let (less, more) = differ(&cx(), &own, &want, true).unwrap();
        let left: Vec<Body> = cut(&cx(), &own[0], &less).unwrap();
        assert!((size(&left) + size(&more) - size(&want)).abs() < 1e-6);
        assert!(size(&more) < 0.3 * size(&want), "most of the plate stays");
    }
}
