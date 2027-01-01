//! A map that many branches share. Each has a few changes of its own over layers that nobody changes any
//! more, so a new branch costs nothing, also when thousands of things are different from the board.

use crate::hash::FastMap;
use std::hash::Hash;
use std::sync::Arc;

/// Each layer has at least so many times as much as the one over it, so there are never many.
const RATIO: usize = 8;

#[derive(Clone, Debug)]
pub struct Stack<K, V> {
    /// From the first to the latest.
    below: Vec<Arc<FastMap<K, V>>>,
    own: FastMap<K, V>,
}

impl<K, V> Default for Stack<K, V> {
    fn default() -> Self {
        Stack { below: Vec::new(), own: FastMap::default() }
    }
}

impl<K: Eq + Hash + Copy, V: Clone> Stack<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.own.get(key).or_else(|| self.below.iter().rev().find_map(|l| l.get(key)))
    }

    pub fn has(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        if !self.own.contains_key(key) {
            let below = self.below.iter().rev().find_map(|l| l.get(key))?.clone();
            self.own.insert(*key, below);
        }
        self.own.get_mut(key)
    }

    pub fn insert(&mut self, key: K, value: V) {
        self.own.insert(key, value);
    }

    /// All keys, in no order. Some can come twice.
    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.below.iter().flat_map(|l| l.keys()).chain(self.own.keys()).copied()
    }

    /// The values that were never shared.
    pub fn own(&self) -> impl Iterator<Item = &V> {
        debug_assert!(self.below.is_empty());
        self.own.values()
    }

    /// Puts what is new into a layer, so that a copy of this costs next to nothing.
    pub fn share(&mut self) {
        if self.own.is_empty() {
            return;
        }
        let mut top = std::mem::take(&mut self.own);
        while let Some(under) = self.below.pop_if(|l| l.len() < RATIO * top.len()) {
            let mut under = Arc::try_unwrap(under).unwrap_or_else(|l| (*l).clone());
            under.extend(top);
            top = under;
        }
        self.below.push(Arc::new(top));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_do_not_see_each_other() {
        let mut first: Stack<u32, u32> = Stack::default();
        let mut all = FastMap::default();
        for i in 0..1000u32 {
            let key = i * 7919 % 400;
            first.insert(key, i);
            all.insert(key, i);
            if i % 3 == 0 {
                first.share();
                let mut other = first.clone();
                other.insert(key, 5000);
                *other.get_mut(&(all.len() as u32 / 2)).unwrap_or(&mut 0) = 6000;
                assert_eq!(other.get(&key).is_some_and(|v| *v >= 5000), true);
            }
        }
        assert!((0..401).all(|k| first.get(&k) == all.get(&k)));
        assert!(first.below.len() < 5, "{} layers", first.below.len());
        let mut keys: Vec<u32> = first.keys().collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }
}
