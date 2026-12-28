//! Small helpers: a quick hash, work spread over the cores, and roots.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Default)]
pub(crate) struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 { self.0.rotate_left(26) }
    fn write(&mut self, b: &[u8]) { for c in b.chunks(8) { let mut w = [0; 8]; w[..c.len()].copy_from_slice(c); self.write_u64(u64::from_le_bytes(w)); } }
    fn write_u32(&mut self, v: u32) { self.write_u64(v.into()); }
    fn write_u64(&mut self, v: u64) { self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95); }
    fn write_i64(&mut self, v: i64) { self.write_u64(v as u64); }
    fn write_usize(&mut self, v: usize) { self.write_u64(v as u64); }
}
pub(crate) type Map<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

fn cores() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(16))
}

/// `f` for every number below `n`, on several cores where that pays, with the results in order. `grain` is how many are worth a core.
pub(crate) fn spread<T: Send>(n: usize, grain: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let many = cores().min(n.div_ceil(grain.max(1)));
    if many <= 1 { return (0..n).map(f).collect(); }
    let bite = (n / (many * 8)).max(grain / 8).max(1);
    let next = AtomicUsize::new(0);
    let work = || {
        let mut mine = vec![];
        loop {
            let a = next.fetch_add(bite, Ordering::Relaxed);
            if a >= n { return mine; }
            mine.push((a, (a..(a + bite).min(n)).map(&f).collect::<Vec<T>>()));
        }
    };
    let mut parts = std::thread::scope(|s| {
        let hands: Vec<_> = (1..many).map(|_| s.spawn(work)).collect();
        let mut all = work();
        for h in hands { match h.join() { Ok(v) => all.extend(v), Err(e) => std::panic::resume_unwind(e) } }
        all
    });
    parts.sort_unstable_by_key(|p| p.0);
    let mut out = Vec::with_capacity(n);
    for (_, p) in parts { out.extend(p); }
    out
}

/// Where `f` is zero between `a` and `b`, when it has different signs there.
pub(crate) fn root(mut a: f64, mut b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut fa, mut fb) = (f(a), f(b));
    if fa == 0.0 { return a; }
    if fb == 0.0 { return b; }
    let mut last = 0;
    for i in 0..80 {
        // the secant, and every fourth time the middle, so that it always gets there
        let m = if i % 4 == 3 { 0.5 * (a + b) } else { (a * fb - b * fa) / (fb - fa) };
        let m = if m > a.min(b) && m < a.max(b) { m } else { 0.5 * (a + b) };
        let fm = f(m);
        if fm == 0.0 || (b - a).abs() <= 1e-15 * (1.0 + a.abs()) { return m; }
        if (fm > 0.0) == (fa > 0.0) { (a, fa) = (m, fm); if last == 1 { fb *= 0.5; } last = 1; } else { (b, fb) = (m, fm); if last == 2 { fa *= 0.5; } last = 2; }
    }
    0.5 * (a + b)
}

/// The angles between 0 and a full turn at which `a cos t + b sin t = c`. Two of them, or none.
pub(crate) fn turns(a: f64, b: f64, c: f64) -> Option<[f64; 2]> {
    let h = a.hypot(b);
    if !(h > 0.0) || c.abs() > h { return None; }
    let (m, w) = (b.atan2(a), (c / h).acos());
    Some([m - w, m + w])
}

/// The same angle between 0 and a full turn.
pub(crate) fn wrap(t: f64) -> f64 { let t = t.rem_euclid(std::f64::consts::TAU); if t >= std::f64::consts::TAU { 0.0 } else { t } }

/// Puts numbers into order and leaves out those closer than `e` to the one before.
pub(crate) fn tidy(v: &mut Vec<f64>, e: f64) { v.sort_unstable_by(f64::total_cmp); v.dedup_by(|b, a| *b - *a <= e); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_comes_back_in_order() {
        for n in [0, 1, 7, 1000, 100_003] { assert!(spread(n, 16, |i| i * 3).into_iter().enumerate().all(|(i, v)| v == i * 3)); }
        assert_eq!(spread(100_003, 16, |i| i).len(), 100_003);
    }

    #[test]
    fn roots_are_found() {
        assert!((root(0.0, 2.0, |x| x * x - 2.0) - 2f64.sqrt()).abs() < 1e-14);
        assert!((root(3.0, -1.0, |x| x.powi(9)) - 0.0).abs() < 1e-3);
        assert!((root(0.0, 1.0, |x| if x < 0.3 { -1.0 } else { 1.0 }) - 0.3).abs() < 1e-14);
        let [a, b] = turns(3.0, 4.0, 2.5).unwrap();
        for t in [a, b] { assert!((3.0 * t.cos() + 4.0 * t.sin() - 2.5).abs() < 1e-14); }
        assert!(turns(3.0, 4.0, 5.1).is_none());
        assert_eq!(wrap(-1e-20), 0.0);
    }
}
