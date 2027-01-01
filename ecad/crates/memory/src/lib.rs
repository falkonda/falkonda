//! What was worked out before, so that it needn't be again.
//!
//! Everything is found by all that went into it, never by when it was made or for which board: if anything
//! that counts is another, its [`Key`] is another too. So what comes out with a memory is the same, to the
//! last digit, as without one. There is nothing to be told when something changes, and nothing that can be
//! forgotten to be told.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How many runs something is kept that nobody asked for and that nothing kept is made of. The one before the
/// last is there for whoever takes a change back.
const RUNS: u32 = 2;

/// Stands for everything that went into something. Two that are not the same have the same key once in
/// 10^38 times.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct Key(pub u64, pub u64);

/// Makes a [`Key`] of one number after the other.
#[derive(Clone, Copy, Debug)]
pub struct Digest(u64, u64);

const FIRST: u64 = 0x9E37_79B9_7F4A_7C15;
const SECOND: u64 = 0xD6E8_FEB8_6659_FD93;

fn fold(a: u64, b: u64) -> u64 {
    let all = u128::from(a) * u128::from(b);
    (all as u64) ^ ((all >> 64) as u64)
}

/// A number with only its first `bits` binary digits. What is rounded before it goes on to the next step
/// makes nothing be worked out anew there if it changed by next to nothing.
pub fn rounded(value: f64, bits: u32) -> f64 {
    let rest = 52_u32.saturating_sub(bits);
    if rest == 0 || !value.is_finite() {
        return value;
    }
    f64::from_bits((value.to_bits() + (1 << (rest - 1))) >> rest << rest)
}

impl Default for Digest {
    fn default() -> Digest {
        Digest(FIRST, SECOND)
    }
}

impl Digest {
    /// `what` tells things apart that are made of the same numbers.
    pub fn new(what: &str) -> Digest {
        let mut own = Digest::default();
        own.write(what.as_bytes());
        own
    }

    pub fn word(&mut self, word: u64) -> &mut Digest {
        // Two ways of mixing, so that a number that makes nothing of one of them doesn't of the other.
        self.0 = fold(self.0 ^ word, FIRST).wrapping_add(word);
        self.1 = fold(self.1.rotate_left(23) ^ word, SECOND) ^ word.rotate_left(32);
        self
    }

    pub fn number(&mut self, number: f64) -> &mut Digest {
        self.word(number.to_bits())
    }

    pub fn key(&mut self, key: Key) -> &mut Digest {
        self.word(key.0).word(key.1)
    }

    /// Anything that can be hashed.
    pub fn all(&mut self, what: &(impl Hash + ?Sized)) -> &mut Digest {
        what.hash(self);
        self
    }

    /// Anything, by how it is printed for people who write programs.
    pub fn shown(&mut self, what: &impl std::fmt::Debug) -> &mut Digest {
        struct Writes<'a>(&'a mut Digest);
        impl std::fmt::Write for Writes<'_> {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                self.0.write(text.as_bytes());
                Ok(())
            }
        }
        // Nothing can go wrong in there.
        let _ = std::fmt::write(&mut Writes(self), format_args!("{what:?}"));
        self
    }

    pub fn done(&self) -> Key {
        let (a, b) = (fold(self.0 ^ SECOND, FIRST), fold(self.1 ^ FIRST, SECOND));
        Key(a ^ self.1, b ^ self.0.rotate_left(17))
    }
}

impl Hasher for Digest {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        words.iter().for_each(|w| {
            self.word(u64::from_le_bytes(*w));
        });
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        // With the length, as zeros at the end would not count otherwise.
        self.word(u64::from_le_bytes(last)).word(bytes.len() as u64);
    }

    fn write_u32(&mut self, i: u32) {
        self.word(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.word(i);
    }

    fn write_usize(&mut self, i: usize) {
        self.word(i as u64);
    }

    fn finish(&self) -> u64 {
        self.done().0
    }
}

struct Kept {
    value: Arc<dyn Any + Send + Sync>,
    /// Holds what it was made of. Nobody asks for that as long as the whole is there, but it is needed as soon
    /// as a part of it is another.
    _made_of: Option<Box<dyn Any + Send + Sync>>,
    /// The last run that asked for it.
    used: u32,
}

#[derive(Default)]
struct Shelf {
    run: u32,
    kept: HashMap<(TypeId, Key), Kept, BuildHasherDefault<Digest>>,
}

/// Keeps what was worked out. It can be used by many at once.
#[derive(Default)]
pub struct Memory(Mutex<Shelf>);

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Memory({})", self.open().kept.len())
    }
}

impl Memory {
    fn open(&self) -> MutexGuard<'_, Shelf> {
        // Whoever stopped in the middle left it whole.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many things it holds.
    pub fn len(&self) -> usize {
        self.open().kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Begins another run, and lets go of what the last ones did not need.
    pub fn next(&self) {
        let mut shelf = self.open();
        shelf.run += 1;
        let run = shelf.run;
        let is_old = |k: &Kept| k.used + RUNS < run && Arc::strong_count(&k.value) == 1;
        let old: Vec<_> = shelf.kept.extract_if(|_, k| is_old(k)).collect();
        drop(shelf);
        // This can take a while.
        drop(old);
    }

    pub fn get<T: Send + Sync + 'static>(&self, key: Key) -> Option<Arc<T>> {
        let mut shelf = self.open();
        let run = shelf.run;
        let kept = shelf.kept.get_mut(&(TypeId::of::<T>(), key))?;
        kept.used = run;
        Arc::clone(&kept.value).downcast().ok()
    }

    pub fn keep<T: Send + Sync + 'static>(&self, key: Key, value: &Arc<T>) {
        self.put(key, value, None);
    }

    /// Keeps something, and with it other things of this memory that it was made of.
    pub fn keep_with<T: Send + Sync + 'static>(&self, key: Key, value: &Arc<T>, made_of: impl Send + Sync + 'static) {
        self.put(key, value, Some(Box::new(made_of)));
    }

    fn put<T: Send + Sync + 'static>(&self, key: Key, value: &Arc<T>, made_of: Option<Box<dyn Any + Send + Sync>>) {
        let mut shelf = self.open();
        let kept = Kept { value: Arc::<T>::clone(value), _made_of: made_of, used: shelf.run };
        shelf.kept.insert((TypeId::of::<T>(), key), kept);
    }

    /// What was made of the same before, or else what is made now.
    pub fn or<T: Send + Sync + 'static>(&self, key: Key, make: impl FnOnce() -> T) -> Arc<T> {
        self.get(key).unwrap_or_else(|| {
            let new = Arc::new(make());
            self.keep(key, &new);
            new
        })
    }
}

/// Keeps the last few things that were worked out, for work with thousands of results of which only some come again. It
/// can be used by many at once.
#[derive(Debug)]
pub struct Recent<T> {
    most: usize,
    weigh: fn(&T) -> usize,
    kept: Mutex<Lately<T>>,
}

#[derive(Debug)]
struct Lately<T> {
    weight: usize,
    /// With what each weighs. The one that was asked for last is at the end.
    all: Vec<(Key, usize, Arc<T>)>,
}

impl<T> Recent<T> {
    pub const fn new(most: usize) -> Recent<T> {
        Recent::weighing(most, |_| 1)
    }

    /// Keeps as much as weighs no more than `most` together.
    pub const fn weighing(most: usize, weigh: fn(&T) -> usize) -> Recent<T> {
        Recent { most, weigh, kept: Mutex::new(Lately { weight: 0, all: Vec::new() }) }
    }

    /// What was made of the same lately, or else what is made now.
    pub fn or(&self, key: Key, make: impl FnOnce() -> T) -> Arc<T> {
        let open = || self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = open();
        if let Some(i) = kept.all.iter().rposition(|k| k.0 == key) {
            let found = kept.all.remove(i);
            let value = Arc::clone(&found.2);
            kept.all.push(found);
            return value;
        }
        drop(kept);
        let new = Arc::new(make());
        let weight = (self.weigh)(&new);
        if weight > self.most {
            return new;
        }
        let mut kept = open();
        kept.weight += weight;
        let mut left = kept.weight;
        let is_too_much = |k: &&(Key, usize, Arc<T>)| {
            let is_over = left > self.most;
            left -= if is_over { k.1 } else { 0 };
            is_over
        };
        let count = kept.all.iter().take_while(is_too_much).count();
        let old: Vec<_> = kept.all.drain(..count).collect();
        kept.weight -= old.iter().map(|k| k.1).sum::<usize>();
        kept.all.push((key, weight, Arc::clone(&new)));
        drop(kept);
        // Letting go of something large takes a while.
        drop(old);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_ones_are_kept() {
        let recent = Recent::new(2);
        let key = |n: u64| Digest::default().word(n).done();
        let ask = |n: u64, new: u64| *recent.or(key(n), || new);
        assert_eq!([ask(1, 10), ask(2, 20), ask(1, 11)], [10, 20, 10]);
        // 2 was asked for the longest ago.
        assert_eq!([ask(3, 30), ask(1, 12), ask(2, 21)], [30, 10, 21]);
    }

    #[test]
    fn what_is_heavy_makes_others_go() {
        let recent = Recent::weighing(10, |n: &usize| *n % 100);
        let ask = |n: u64, new: usize| *recent.or(Digest::default().word(n).done(), || new);
        assert_eq!([ask(1, 103), ask(2, 203), ask(3, 304)], [103, 203, 304]);
        assert_eq!([ask(1, 0), ask(2, 0), ask(3, 0)], [103, 203, 304]);
        // Takes the place of the first two. What is heavier than all may be is not kept at all.
        assert_eq!([ask(4, 405), ask(5, 511), ask(5, 512)], [405, 511, 512]);
        assert_eq!([ask(3, 0), ask(4, 0), ask(1, 101), ask(2, 201)], [304, 405, 101, 201]);
    }

    #[test]
    fn keys_differ_in_everything() {
        let of = |words: &[u64]| {
            let mut own = Digest::default();
            words.iter().for_each(|w| {
                own.word(*w);
            });
            own.done()
        };
        let mut all: Vec<Key> = (0..1000).flat_map(|i| [of(&[i, 0]), of(&[0, i]), of(&[i]), of(&[i << 40])]).collect();
        // `[0, 0]` is there twice, `[0]` and `[0 << 40]` are one.
        let count = all.len() - 2;
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        all.iter().for_each(|k| assert!(k.0 != k.1 && k.0 != 0));
        assert_ne!(Digest::new("ab").all("c").done(), Digest::new("a").all("bc").done());
    }

    #[test]
    fn rounds_to_what_counts() {
        for value in [1.0, -3.3, 1e-9, 0.999_999_999, 12345.678] {
            let own = rounded(value, 16);
            assert!((own / value - 1.0).abs() < 1.0 / 131_072.0 && rounded(own, 16) == own, "{own}");
        }
        assert_eq!(rounded(3.3, 16), rounded(3.3 + 1e-9, 16));
        assert_eq!((rounded(0.0, 16), rounded(0.999_999_999, 16)), (0.0, 1.0));
    }

    #[test]
    fn forgets_what_nobody_needs() {
        let memory = Memory::default();
        let key = Digest::new("one").done();
        assert_eq!(*memory.or(key, || 7), 7);
        // Another kind of thing with the same key is another thing.
        assert!(memory.get::<String>(key).is_none());
        for _ in 0..5 {
            memory.next();
            assert_eq!(*memory.or(key, || 8), 7);
        }
        (0..=RUNS).for_each(|_| memory.next());
        assert!(memory.get::<i32>(key).is_none());

        // What something is made of stays as long as it does.
        let part = memory.or(key, || 7);
        let whole = Digest::new("whole").done();
        memory.keep_with(whole, &Arc::new("whole"), part);
        for _ in 0..5 {
            memory.next();
            assert!(memory.get::<&str>(whole).is_some());
        }
        assert_eq!(memory.len(), 2);
        (0..=RUNS + 1).for_each(|_| memory.next());
        assert!(memory.is_empty());
    }
}
