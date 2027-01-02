//! What was built before and may be needed again. Everything is found by a number made from all that went into it,
//! so a changed step only costs what really depends on it, and undo costs nothing.
use app_doc::Face;
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{KernelError, Path, Seg3};
use std::collections::HashMap;
use std::hash::Hasher;
use std::sync::{Arc, Mutex};

/// Stands for the content of something.
pub type Key = u128;

/// Makes a [`Key`] from what an operation is given.
#[derive(Clone)]
pub struct Mix(std::hash::DefaultHasher, std::hash::DefaultHasher);
impl Mix {
    pub fn new(what: &str) -> Self {
        let mut m = Self(Default::default(), Default::default());
        m.1.write_u64(0x9e37_79b9_7f4a_7c15);
        m.text(what)
    }
    fn put(mut self, v: u64) -> Self { self.0.write_u64(v); self.1.write_u64(v); self }
    pub fn text(self, s: &str) -> Self { self.bytes(s.as_bytes()) }
    pub fn bytes(mut self, s: &[u8]) -> Self { self.0.write(s); self.1.write(s); self.put(s.len() as u64) }
    /// 0 and -0 are the same.
    pub fn num(self, v: f64) -> Self { self.put((v + 0.0).to_bits()) }
    pub fn nums(self, v: impl IntoIterator<Item = f64>) -> Self { v.into_iter().fold(self, Self::num) }
    pub fn vec(self, v: kern_math::Vec3) -> Self { self.nums([v.x, v.y, v.z]) }
    pub fn int(self, v: impl Into<u64>) -> Self { let v = v.into(); self.put(v) }
    pub fn key(self, k: Key) -> Self { self.put(k as u64).put((k >> 64) as u64) }
    pub fn frame(self, f: &kern_math::Frame) -> Self { self.vec(f.origin()).vec(f.x()).vec(f.y()).vec(f.z()) }
    pub fn done(self) -> Key { (self.0.finish() as u128) << 64 | self.1.finish() as u128 }
}

/// What an operation gave.
#[derive(Clone)]
pub struct Got { pub bodies: Vec<Body>, pub remarks: Vec<(String, String)>, /** The number of each, where some of a row are missing. */ pub nos: Option<Vec<u32>>, /** How far it is from the exact form at most, if it is not that. */ pub off: Option<f64> }
#[derive(Clone)]
enum Kept { Made(Result<Got, KernelError>), Seen(Arc<crate::shown::Seen>), Names(Arc<Vec<Face>>), Ways(Arc<Vec<Path>>), Cast(Arc<crate::run::mould::Cast3>) }

struct Slot { kept: Kept, size: usize, used: u64 }
#[derive(Default)]
struct Inner { slots: HashMap<Key, Slot>, size: usize, clock: u64 }

/// Shared by everything that builds.
pub struct Store { inner: Mutex<Inner>, most: usize }
impl Default for Store { fn default() -> Self { Self::new(room()) } }

/// A quarter of the memory of this computer, so that a large assembly does not push itself out and is not read again for every
/// change; 1 GB at least, and 2 GB where nothing tells how much there is.
fn room() -> usize {
    let all = std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("MemTotal:")?.trim().strip_suffix("kB")?.trim().parse::<usize>().ok()));
    all.map_or(2 << 30, |kb| (kb / 4 * 1024).clamp(1 << 30, 16 << 30))
}

impl Store {
    /// Keeps about this many bytes.
    pub fn new(most: usize) -> Self { Self { inner: Mutex::default(), most } }

    fn get(&self, k: Key) -> Option<Kept> {
        let mut s = self.inner.lock().ok()?;
        s.clock += 1;
        let now = s.clock;
        let slot = s.slots.get_mut(&k)?;
        slot.used = now;
        Some(slot.kept.clone())
    }
    fn put(&self, k: Key, kept: Kept, size: usize) {
        let Ok(mut s) = self.inner.lock() else { return };
        s.clock += 1;
        let used = s.clock;
        s.size += size;
        if let Some(old) = s.slots.insert(k, Slot { kept, size, used }) { s.size -= old.size; }
        if s.size > self.most {
            // The oldest go, down to three quarters.
            let mut all: Vec<(u64, Key)> = s.slots.iter().map(|(k, v)| (v.used, *k)).collect();
            all.sort_unstable();
            for (_, k) in all { if s.size <= self.most / 4 * 3 { break; } if let Some(o) = s.slots.remove(&k) { s.size -= o.size; } }
        }
    }

    /// What was made from the same before, or the work done now. A stop is not kept, a failure is.
    pub fn made(&self, k: Key, work: impl FnOnce() -> Result<Got, KernelError>) -> Result<Got, KernelError> {
        if let Some(Kept::Made(r)) = self.get(k) { return r; }
        let r = work();
        let size = match &r { Ok(g) => 256 + g.bodies.iter().map(|b| Occt.size(b)).sum::<usize>(), Err(e) if e.kind == kern_script::kernel::ErrorKind::Cancelled => return r, Err(_) => 256 };
        self.put(k, Kept::Made(r.clone()), size);
        r
    }
    pub fn seen(&self, k: Key, work: impl FnOnce() -> Result<Arc<crate::shown::Seen>, KernelError>) -> Result<Arc<crate::shown::Seen>, KernelError> {
        if let Some(Kept::Seen(s)) = self.get(k) { return Ok(s); }
        let s = work()?;
        self.put(k, Kept::Seen(s.clone()), s.size());
        Ok(s)
    }
    /// What was made before, if anything was.
    pub fn kept(&self, k: Key) -> Option<Result<Got, KernelError>> { match self.get(k)? { Kept::Made(r) => Some(r), _ => None } }
    /// Why something failed before, with the advice of the kernel.
    pub fn why(&self, k: Key) -> Option<KernelError> { match self.get(k)? { Kept::Made(Err(e)) => Some(e), _ => None } }
    /// Names of the faces of a body.
    pub fn named(&self, k: Key, work: impl FnOnce() -> Result<Vec<Face>, KernelError>) -> Result<Arc<Vec<Face>>, KernelError> {
        if let Some(Kept::Names(s)) = self.get(k) { return Ok(s); }
        let s = Arc::new(work()?);
        self.put(k, Kept::Names(s.clone()), 64 + size_of_val(&s[..]));
        Ok(s)
    }
    /// Lines in space.
    pub fn ways(&self, k: Key, work: impl FnOnce() -> Result<Vec<Path>, KernelError>) -> Result<Arc<Vec<Path>>, KernelError> {
        if let Some(Kept::Ways(s)) = self.get(k) { return Ok(s); }
        let s = Arc::new(work()?);
        let size = s.iter().flat_map(|p| &p.segs).map(|s| 128 + if let Seg3::Nurbs(c) = s { 48 * c.poles.len() } else { 0 }).sum::<usize>();
        self.put(k, Kept::Ways(s.clone()), 64 + size);
        Ok(s)
    }
    /// A mould, or why there is none. None if it was given up.
    pub(crate) fn cast(&self, k: Key, work: impl FnOnce() -> Option<crate::run::mould::Cast3>) -> Option<Arc<crate::run::mould::Cast3>> {
        if let Some(Kept::Cast(s)) = self.get(k) { return Some(s); }
        let s = Arc::new(work()?);
        let size = s.as_ref().as_ref().map_or(0, |m| m.0.iter().map(|b| Occt.size(b)).sum::<usize>());
        self.put(k, Kept::Cast(s.clone()), 512 + size);
        Some(s)
    }
    /// Forgets everything, so that it is made again.
    pub fn clear(&self) { if let Ok(mut s) = self.inner.lock() { s.slots.clear(); s.size = 0; } }
    pub fn has(&self, k: Key) -> bool { self.inner.lock().is_ok_and(|s| s.slots.contains_key(&k)) }
    pub fn len(&self) -> (usize, usize) { self.inner.lock().map_or((0, 0), |s| (s.slots.len(), s.size)) }
    pub fn is_empty(&self) -> bool { self.len().0 == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_tells_things_apart() {
        let a = Mix::new("a").num(1.0).text("bc").done();
        assert_eq!(a, Mix::new("a").num(1.0).text("bc").done());
        for b in [Mix::new("a").num(1.0 + 1e-15).text("bc").done(), Mix::new("ab").num(1.0).text("c").done(), Mix::new("a").num(-1.0).text("bc").done()] { assert_ne!(a, b); }
        assert_eq!(Mix::new("").num(0.0).done(), Mix::new("").num(-0.0).done());
    }

    #[test]
    fn the_oldest_goes_first() {
        let s = Store::new(1000);
        let mut runs = 0;
        for k in [0, 1, 2, 0, 3u128] { let _ = s.made(k, || { runs += 1; Err(KernelError::failed("x")) }); }
        assert_eq!(runs, 4);
        assert!(s.has(0) && !s.has(1), "{:?}", s.len());
        assert!(s.made(9, || Err(KernelError::cancelled())).is_err() && !s.has(9));
    }
}
