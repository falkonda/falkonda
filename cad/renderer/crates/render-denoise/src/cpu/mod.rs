//! The networks on the processor.
//!
//! A tensor lies in memory as blocks of eight channels, so that one place of a block is one register. A step is done row
//! by row: a thread takes one row of the result and computes it for all channels.

pub mod conv;
pub mod threads;

use crate::engine::{Engine, Trouble};
use crate::filter::Error;
use crate::lanes::{Machine, run};
use crate::network::{Network, TensorShape};
use crate::weights::Weights;
use conv::{Packed, RowJob, rows};
use threads::for_each;

/// Channels that lie side by side.
pub const BLOCK: usize = 8;

/// Eight channels of one place.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(align(32))]
pub struct Eight(pub [f32; BLOCK]);

impl Eight {
    pub const ZERO: Eight = Eight([0.0; BLOCK]);
}

/// A picture with many channels: block after block, in it row after row.
#[derive(Clone, Debug)]
pub struct Tensor {
    pub blocks: usize,
    pub width: usize,
    pub height: usize,
    pub data: Vec<Eight>,
}

impl Tensor {
    /// A row of one block of channels.
    pub fn row(&self, block: usize, y: usize) -> &[Eight] {
        let at = (block * self.height + y) * self.width;
        &self.data[at..at + self.width]
    }

    /// All rows with the same place in the picture, one for each block, for the whole height.
    fn split_rows(&mut self) -> Vec<Vec<&mut [Eight]>> {
        let mut rows: Vec<Vec<_>> = (0..self.height).map(|_| Vec::with_capacity(self.blocks)).collect();
        for (i, row) in self.data.chunks_exact_mut(self.width).enumerate() {
            rows[i % self.height].push(row);
        }
        rows
    }
}

/// Memory of tensors that are done, for the next ones.
#[derive(Default)]
struct Store(Vec<Vec<Eight>>);

impl Store {
    fn take(&mut self, shape: TensorShape, width: usize, height: usize) -> Tensor {
        let (blocks, width, height) = (shape.channels.div_ceil(BLOCK), width >> shape.level, height >> shape.level);
        let size = blocks * width * height;
        /* The smallest that is large enough; the old numbers in it do not matter, every one is written. */
        let fitting = (0..self.0.len()).filter(|&i| self.0[i].capacity() >= size).min_by_key(|&i| self.0[i].capacity());
        let mut data = match fitting {
            Some(index) => self.0.swap_remove(index),
            None => {
                self.0.pop();
                Vec::with_capacity(size)
            }
        };
        data.resize(size, Eight::ZERO);
        Tensor { blocks, width, height, data }
    }

    fn give(&mut self, tensor: Tensor) {
        self.0.push(tensor.data);
    }
}

/// A network with its numbers in the order in which the processor reads them.
pub struct Runner {
    machine: Machine,
    network: Network,
    packed: Vec<Packed>,
    /// The step after which a tensor is not read any more.
    last_use: Vec<usize>,
}

impl Runner {
    pub fn new(machine: Machine, mut network: Network) -> Runner {
        let packed = network.convolutions.iter().map(Packed::new).collect();
        for convolution in &mut network.convolutions {
            convolution.weight = Vec::new();
        }
        let mut last_use = vec![0; network.tensors.len()];
        for (index, step) in network.steps.iter().enumerate() {
            for source in &step.sources {
                last_use[source.tensor] = index;
            }
            /* The concatenation takes whole blocks: only the last source may have a rest. */
            for source in &step.sources[..step.sources.len() - 1] {
                assert_eq!(network.tensors[source.tensor].channels % BLOCK, 0);
            }
        }
        Runner { machine, network, packed, last_use }
    }

    pub fn network(&self) -> &Network {
        &self.network
    }

    pub fn machine(&self) -> Machine {
        self.machine
    }

    /// Bytes that the tensors need at most at one time for each pixel.
    pub fn bytes_per_pixel(&self) -> f64 {
        let bytes = |index: usize| {
            let shape = self.network.tensors[index];
            (shape.channels.next_multiple_of(BLOCK) * 4) as f64 / (1u64 << (2 * shape.level)) as f64
        };
        let mut alive: Vec<usize> = vec![self.network.input];
        let mut most = 0.0f64;
        for (index, step) in self.network.steps.iter().enumerate() {
            alive.push(step.target);
            most = most.max(alive.iter().map(|&t| bytes(t)).sum());
            alive.retain(|&t| self.last_use[t] > index || t == step.target);
        }
        most
    }

    /// Runs the network. `width` and `height` are multiples of the alignment. `fill` writes one row of the input, `read`
    /// gets one row of the result, both by the blocks of channels. `done` is told how much of the work a finished step was,
    /// and says whether to go on. An `engine` is asked first; what it cannot do is done here.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &self,
        size: (usize, usize),
        threads: usize,
        memory: &mut Memory,
        engine: Option<(&dyn Engine, Weights)>,
        fill: impl Fn(usize, &mut [&mut [Eight]]) + Sync,
        done: &(dyn Fn(f64) -> bool + Sync),
        mut read: impl FnMut(&Tensor),
    ) -> Result<(), Error> {
        let (width, height) = size;
        let store = &mut memory.0;
        let mut tensors: Vec<Option<Tensor>> = vec![None; self.network.tensors.len()];
        let mut input = store.take(self.network.tensors[self.network.input], width, height);
        for_each(threads, input.split_rows().into_iter().enumerate(), || (), |_, (y, mut row)| fill(y, &mut row));
        if let Some((engine, weights)) = engine {
            let last = self.network.steps[self.network.steps.len() - 1].target;
            let mut result = store.take(self.network.tensors[last], width, height);
            match engine.run(weights, size, &input.data, &mut result.data, done) {
                Ok(()) => {
                    read(&result);
                    store.give(input);
                    store.give(result);
                    return Ok(());
                }
                Err(Trouble::Cancelled) => return Err(Error::Cancelled),
                Err(Trouble::Failed(_)) => store.give(result),
            }
        }
        tensors[self.network.input] = Some(input);

        let work: Vec<f64> = self.network.steps.iter().map(|step| self.work(step.convolution, step.target, step.pool)).collect();
        let whole: f64 = work.iter().sum();
        let stopped = std::sync::atomic::AtomicBool::new(false);
        for (index, step) in self.network.steps.iter().enumerate() {
            let mut target = store.take(self.network.tensors[step.target], width, height);
            let sources: Vec<(&Tensor, bool)> =
                step.sources.iter().map(|s| (tensors[s.tensor].as_ref().expect("made by an earlier step"), s.upsample)).collect();
            let job = RowJob::new(&self.packed[step.convolution], sources, step.pool);
            for_each(threads, target.split_rows().into_iter().enumerate(), || job.scratch(), |scratch, (y, mut row)| {
                use std::sync::atomic::Ordering::Relaxed;
                if stopped.load(Relaxed) {
                    return;
                }
                if !done(0.0) {
                    stopped.store(true, Relaxed);
                }
                run!(self.machine, rows(
                    job: &RowJob<'_> = &job,
                    scratch: &mut conv::Scratch = scratch,
                    y: usize = y,
                    target: &mut [&mut [Eight]] = &mut row,
                ));
            });
            drop(job);
            tensors[step.target] = Some(target);
            for source in &step.sources {
                if self.last_use[source.tensor] == index
                    && let Some(tensor) = tensors[source.tensor].take()
                {
                    store.give(tensor);
                }
            }
            if stopped.load(std::sync::atomic::Ordering::Relaxed) || !done(work[index] / whole) {
                return Err(Error::Cancelled);
            }
        }
        let result = tensors[self.network.steps[self.network.steps.len() - 1].target].take().expect("the last step made it");
        read(&result);
        store.give(result);
        Ok(())
    }

    /// Multiplications of a convolution for each pixel.
    fn work(&self, convolution: usize, target: usize, pool: bool) -> f64 {
        let level = self.network.tensors[target].level - pool as u32;
        let c = &self.network.convolutions[convolution];
        (c.inputs * c.outputs * 9) as f64 / (1u64 << (2 * level)) as f64
    }
}

/// Memory that is kept from one tile to the next.
#[derive(Default)]
pub struct Memory(Store);
