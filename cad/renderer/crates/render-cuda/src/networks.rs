/* SPDX-License-Identifier: Apache-2.0 */

//! Takes the noise out of pictures on the card: the steps of `render_denoise::network`, each done by the card's `convolve_step`.

use render_denoise::cpu::{BLOCK, Eight};
use render_denoise::engine::Trouble;
use render_denoise::network::{Convolution, Network};
use render_denoise::weights::Weights;

use std::collections::VecDeque;
use std::sync::Arc;

use crate::bytes;
use crate::driver::{Card, Memory, Result, Started};

/// The sizes of a step. The same struct is in render-cuda-kernel.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Sizes {
    width: u32,
    height: u32,
    blocks: [u32; 2],
    result: u32,
    half: [u32; 2],
    pool: u32,
}

/// The numbers of a convolution in the order in which the card reads them:
/// `[block of the result][block of the sources][row][column][channel of the source][channel of the result]`.
fn packed(c: &Convolution) -> Vec<f32> {
    let (outputs, inputs) = (c.outputs.div_ceil(BLOCK), c.inputs.div_ceil(BLOCK));
    let mut all = Vec::with_capacity(outputs * inputs * 9 * BLOCK * BLOCK);
    for block in 0..outputs {
        for from in 0..inputs {
            for place in 0..9 {
                for i in from * BLOCK..(from + 1) * BLOCK {
                    for o in block * BLOCK..(block + 1) * BLOCK {
                        let there = o < c.outputs && i < c.inputs;
                        all.push(if there { c.weight[(o * c.inputs + i) * 9 + place] } else { 0.0 });
                    }
                }
            }
        }
    }
    all
}

/// A network in the memory of the card.
struct OnCard {
    weights: Weights,
    network: Network,
    /// The step after which a tensor is not read any more.
    last_use: Vec<usize>,
    /// Weights and biases of each convolution.
    numbers: Vec<[Memory; 2]>,
}

impl OnCard {
    fn new(card: &Arc<Card>, weights: Weights) -> Result<Self> {
        let mut network = Network::new(weights.archive()).map_err(|e| e.to_string())?;
        let send = |values: &[f32]| -> Result<Memory> {
            let memory = card.memory(size_of_val(values))?;
            memory.write(bytes(values))?;
            Ok(memory)
        };
        let mut numbers = Vec::new();
        for c in &mut network.convolutions {
            let mut bias = c.bias.clone();
            bias.resize(c.outputs.next_multiple_of(BLOCK), 0.0);
            numbers.push([send(&packed(c))?, send(&bias)?]);
            c.weight = Vec::new();
        }
        let mut last_use = vec![0; network.tensors.len()];
        for (index, step) in network.steps.iter().enumerate() {
            for source in &step.sources {
                last_use[source.tensor] = index;
            }
        }
        Ok(OnCard { weights, network, last_use, numbers })
    }
}

/// The networks that were needed so far.
pub struct Networks {
    card: Arc<Card>,
    all: Vec<OnCard>,
    /// Multiplications in a second, found out on the way.
    speed: f64,
}

/// Work that the card has been given, and how many multiplications it is.
type Queue = VecDeque<(Started, f64)>;

impl Networks {
    pub fn new(card: Arc<Card>) -> Self {
        /* Less than any card does, so that the first pieces are short. */
        Networks { card, all: Vec::new(), speed: 2e10 }
    }

    /// Runs a network. `input` and `result` are its first and last tensor, `done` is told how much of the work is finished,
    /// and says whether to go on.
    pub fn run(
        &mut self,
        weights: Weights,
        size: (usize, usize),
        input: &[Eight],
        result: &mut [Eight],
        done: &(dyn Fn(f64) -> bool + Sync),
    ) -> std::result::Result<(), Trouble> {
        let mut queue = Queue::new();
        let end = self.work(weights, size, input, result, done, &mut queue);
        /* The memory is given back now, so nothing may be at work in it. */
        for (step, _) in &queue {
            let _ = step.wait();
        }
        match end {
            Ok(true) => Ok(()),
            Ok(false) => Err(Trouble::Cancelled),
            Err(error) => Err(Trouble::Failed(error)),
        }
    }

    fn work(
        &mut self,
        weights: Weights,
        (width, height): (usize, usize),
        input: &[Eight],
        result: &mut [Eight],
        done: &(dyn Fn(f64) -> bool + Sync),
        queue: &mut Queue,
    ) -> Result<bool> {
        /// As in the kernel.
        const CROWD: usize = 128;
        /// For so long the card does nothing else, for it also draws the window.
        const STEP: f64 = 0.04;
        /// So much work waits at the card: this thread may wake up late when the processor is busy.
        const AHEAD: f64 = 0.15;

        let card = &self.card;
        let index = match self.all.iter().position(|n| n.weights == weights) {
            Some(index) => index,
            None => {
                self.all.push(OnCard::new(card, weights)?);
                self.all.len() - 1
            }
        };
        let OnCard { network, last_use, numbers, .. } = &self.all[index];

        let bytes_of = |tensor: usize| {
            let shape = network.tensors[tensor];
            shape.channels.div_ceil(BLOCK) * (width >> shape.level) * (height >> shape.level) * size_of::<Eight>()
        };
        let blocks_of = |tensor: usize| network.tensors[tensor].channels.div_ceil(BLOCK) as u32;
        let steps: Vec<Sizes> = network
            .steps
            .iter()
            .map(|step| {
                let level = network.tensors[step.target].level - step.pool as u32;
                let other = step.sources.get(1);
                Sizes {
                    width: (width >> level) as u32,
                    height: (height >> level) as u32,
                    blocks: [blocks_of(step.sources[0].tensor), other.map_or(0, |s| blocks_of(s.tensor))],
                    result: blocks_of(step.target),
                    half: [step.sources[0].upsample as u32, other.is_some_and(|s| s.upsample) as u32],
                    pool: step.pool as u32,
                }
            })
            .collect();
        let sizes = card.memory(size_of_val(&steps[..]))?;
        sizes.write(bytes(&steps))?;

        /* Multiplications of one thread, and how many threads a step has. */
        let each = |s: &Sizes| (4 * BLOCK * 9 * BLOCK) as f64 * f64::from(s.blocks[0] + s.blocks[1]);
        let threads = |s: &Sizes| (s.width.div_ceil(2) * s.height.div_ceil(2) * s.result) as usize;
        let whole: f64 = steps.iter().map(|s| each(s) * threads(s) as f64).sum();

        let mut tensors: Vec<Option<Memory>> = network.tensors.iter().map(|_| None).collect();
        assert_eq!(size_of_val(input), bytes_of(network.input));
        let first = card.memory(size_of_val(input))?;
        first.write(bytes(input))?;
        tensors[network.input] = Some(first);

        /* Memory of tensors that are done. The next step may write there at once: the card does one step after the other. */
        let mut free: Vec<Memory> = Vec::new();
        let (mut waiting, mut finished) = (0.0, 0.0);
        let speed = &mut self.speed;
        let mut wait = |queue: &mut Queue, waiting: &mut f64, speed: &mut f64| -> Result<bool> {
            let Some((step, amount)) = queue.front() else { return Ok(true) };
            let (amount, time) = (*amount, step.wait()?);
            /* Very short ones say little. Never more than twice as much as before. */
            if time > 0.002 {
                *speed = (amount / time).min(*speed * 2.0);
            }
            queue.pop_front();
            *waiting -= amount;
            finished += amount;
            Ok(done(amount / whole))
        };
        for (index, (step, s)) in network.steps.iter().zip(&steps).enumerate() {
            let need = bytes_of(step.target);
            let fitting = (0..free.len()).filter(|&i| free[i].len() >= need).min_by_key(|&i| free[i].len());
            let target = match fitting {
                Some(i) => free.swap_remove(i),
                None => card.memory(need)?,
            };
            let address = |i: usize| step.sources.get(i).map_or(0, |s| tensors[s.tensor].as_ref().expect("made before").address);
            let [weight, bias] = &numbers[step.convolution];
            let place = sizes.address + (index * size_of::<Sizes>()) as u64;
            let all = threads(s);
            let mut next = 0;
            while next < all {
                while !queue.is_empty() && waiting > AHEAD * *speed {
                    if !wait(queue, &mut waiting, speed)? {
                        return Ok(false);
                    }
                }
                let crowds = ((*speed * STEP / each(s)) as usize / CROWD).max(1).min((all - next).div_ceil(CROWD));
                let what = [place, address(0), address(1), weight.address, bias.address, target.address, next as u64];
                let started = unsafe { card.start(c"convolve_step", crowds as u32, CROWD as u32, &what)? };
                let amount = (all - next).min(crowds * CROWD) as f64 * each(s);
                queue.push_back((started, amount));
                waiting += amount;
                next += crowds * CROWD;
            }
            tensors[step.target] = Some(target);
            for source in &step.sources {
                if last_use[source.tensor] == index {
                    free.extend(tensors[source.tensor].take());
                }
            }
        }
        while !queue.is_empty() {
            if !wait(queue, &mut waiting, speed)? {
                return Ok(false);
            }
        }
        let last = tensors[network.steps[network.steps.len() - 1].target].take().expect("the last step made it");
        let bytes = unsafe { std::slice::from_raw_parts_mut(result.as_mut_ptr().cast::<u8>(), size_of_val(result)) };
        last.read(bytes)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::pretended;
    use render_denoise::cpu::Runner;
    use render_denoise::lanes::Machine;

    /// The same tensors as from the processor, but for the last bits: the card adds up in another order.
    #[test]
    fn networks_do_the_same_as_on_the_processor() {
        let _one = pretended::alone();
        let mut networks = Networks::new(pretended::card());
        for weights in [Weights::HdrAlbNrmSmall, Weights::HdrCalbCnrmLarge, Weights::AlbLarge, Weights::NrmLarge] {
            for size in [(48, 32), (16, 16)] {
                let runner = Runner::new(Machine::detect(), Network::new(weights.archive()).unwrap());
                let channels = runner.network().tensors[runner.network().input].channels;
                let value = |i: usize| ((i * 7919 + 13) % 1009) as f32 / 1009.0;
                let mut input = vec![Eight::ZERO; channels.div_ceil(BLOCK) * size.0 * size.1];
                for (i, place) in input.iter_mut().enumerate() {
                    let block = i / (size.0 * size.1);
                    for k in 0..BLOCK.min(channels - block * BLOCK) {
                        place.0[k] = value(i * BLOCK + k);
                    }
                }
                let fill = |y: usize, rows: &mut [&mut [Eight]]| {
                    for (block, row) in rows.iter_mut().enumerate() {
                        let at = (block * size.1 + y) * size.0;
                        row.copy_from_slice(&input[at..at + size.0]);
                    }
                };
                let mut expected = Vec::new();
                runner
                    .run(size, 4, &mut Default::default(), None, fill, &|_| true, |t| expected = t.data.clone())
                    .unwrap();
                let mut result = vec![Eight::ZERO; expected.len()];
                let share = std::sync::Mutex::new(0.0);
                let done = |part: f64| {
                    *share.lock().unwrap() += part;
                    true
                };
                networks.run(weights, size, &input, &mut result, &done).unwrap();
                assert!((*share.lock().unwrap() - 1.0).abs() < 1e-9);
                let mut largest = 0.0f32;
                for (a, b) in expected.iter().zip(&result) {
                    for c in 0..3 {
                        largest = largest.max(a.0[c].abs());
                        assert!((a.0[c] - b.0[c]).abs() < 1e-4, "{weights:?} {size:?}: {} and {}", a.0[c], b.0[c]);
                    }
                }
                assert!(largest > 0.1);
                /* Stopped, it says so. */
                assert!(matches!(networks.run(weights, size, &input, &mut result, &|_| false), Err(Trouble::Cancelled)));
            }
        }
        drop(networks);
        assert!(pretended::HELD.lock().unwrap().is_empty());
    }
}
