//! Something else than the processor that can run the networks: a graphics card.

use crate::cpu::Eight;
use crate::weights::Weights;

/// Why there is no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It was told to stop.
    Cancelled,
    /// It cannot, now or ever. The processor does it instead.
    Failed(String),
}

pub trait Engine: Send + Sync {
    /// Runs the network of these weights. `input` and `result` are its first and last tensor, as in `cpu::Tensor`: block after
    /// block of eight channels, in it row after row. `done` is told how much of the work a finished part was, and says
    /// whether to go on.
    fn run(
        &self,
        weights: Weights,
        size: (usize, usize),
        input: &[Eight],
        result: &mut [Eight],
        done: &(dyn Fn(f64) -> bool + Sync),
    ) -> Result<(), Trouble>;
}
