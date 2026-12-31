//! How often a program has erased each place of a memory, which wears it out.

use std::collections::BTreeMap;
use std::sync::Arc;

/// By the first bytes of the places. Copies share it.
#[derive(Clone, Debug, Default)]
pub struct Worn(Arc<BTreeMap<u32, u32>>);

impl Worn {
    pub(crate) fn add(&mut self, place: u32) {
        *Arc::make_mut(&mut self.0).entry(place).or_default() += 1;
    }

    /// The place that was erased most often counts, as the first to break.
    pub fn most(&self) -> u32 {
        self.0.values().copied().max().unwrap_or(0)
    }

    /// How many places were erased at all.
    pub fn places(&self) -> usize {
        self.0.len()
    }
}
