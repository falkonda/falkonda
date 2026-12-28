//! The convolution of 3 x 3.
//!
//! Every sum is added in the same order, which decides about its last bits: bias, then the input's blocks of eight channels,
//! in a block the rows, in a row the columns, in a place the eight channels, each multiplied and added with one rounding.
//! Rows and columns outside of the picture are left out. In which order the *results* are computed is free, and chosen so
//! that twelve sums stay in registers and the rows that are read stay in the cache.

use super::{BLOCK, Eight, Tensor};
use crate::lanes::Lanes;
use crate::network::Convolution;

/// Weights from one block of inputs to one block of outputs: `[row][column][input][output]`.
pub type Weights = [[[Eight; BLOCK]; 3]; 3];

/// The numbers of a convolution in the order in which they are read.
pub struct Packed {
    inputs: usize,
    outputs: usize,
    /// `[output block * inputs + input block]`.
    weights: Vec<Weights>,
    bias: Vec<Eight>,
}

impl Packed {
    pub fn new(c: &Convolution) -> Packed {
        let (inputs, outputs) = (c.inputs.div_ceil(BLOCK), c.outputs.div_ceil(BLOCK));
        let mut weights = vec![[[[Eight::ZERO; BLOCK]; 3]; 3]; inputs * outputs];
        let mut bias = vec![Eight::ZERO; outputs];
        for o in 0..c.outputs {
            bias[o / BLOCK].0[o % BLOCK] = c.bias[o];
            for i in 0..c.inputs {
                let block = &mut weights[o / BLOCK * inputs + i / BLOCK];
                for (at, &weight) in c.weight[(o * c.inputs + i) * 9..][..9].iter().enumerate() {
                    block[at / 3][at % 3][i % BLOCK].0[o % BLOCK] = weight;
                }
            }
        }
        Packed { inputs, outputs, weights, bias }
    }
}

/// So many places are computed for all outputs before the next: their inputs fit into the second cache.
const STRIP: usize = 96;
/// Places that are summed at once, with two blocks of outputs: twelve registers.
const WIDE: usize = 6;

/// A convolution between tensors of a size.
pub struct RowJob<'a> {
    packed: &'a Packed,
    /// The blocks of the input: tensor, block, whether every value stands for 2 x 2.
    sources: Vec<(&'a Tensor, usize, bool)>,
    width: usize,
    height: usize,
    pool: bool,
}

/// What a thread needs for itself.
pub struct Scratch {
    /// Rows of the sources that are doubled.
    doubled: Vec<Eight>,
    /// Two rows of the result before the largest values are taken.
    unpooled: Vec<Eight>,
}

impl<'a> RowJob<'a> {
    pub fn new(packed: &'a Packed, sources: Vec<(&'a Tensor, bool)>, pool: bool) -> Self {
        let (first, upsample) = sources[0];
        let (width, height) = (first.width << upsample as u32, first.height << upsample as u32);
        for (tensor, upsample) in &sources {
            assert_eq!((tensor.width << *upsample as u32, tensor.height << *upsample as u32), (width, height));
        }
        let sources: Vec<_> =
            sources.into_iter().flat_map(|(tensor, upsample)| (0..tensor.blocks).map(move |b| (tensor, b, upsample))).collect();
        assert_eq!(sources.len(), packed.inputs);
        RowJob { packed, sources, width, height, pool }
    }

    pub fn scratch(&self) -> Scratch {
        let doubled = self.sources.iter().filter(|s| s.2).count();
        Scratch {
            /* Of three rows below each other two come from the same row of the smaller picture. */
            doubled: vec![Eight::ZERO; doubled * 2 * self.width],
            unpooled: vec![Eight::ZERO; if self.pool { 2 * self.packed.outputs * self.width } else { 0 }],
        }
    }
}

/// Computes the row `y` of the result, `target` has a row for every block of channels.
#[inline(always)]
pub fn rows<L: Lanes>(l: L, job: &RowJob, scratch: &mut Scratch, y: usize, target: &mut [&mut [Eight]]) {
    if !job.pool {
        return row(l, job, &mut scratch.doubled, y, target);
    }
    let mut unpooled = scratch.unpooled.chunks_exact_mut(job.width);
    for y in [2 * y, 2 * y + 1] {
        let mut pair: Vec<&mut [Eight]> = unpooled.by_ref().take(job.packed.outputs).collect();
        row(l, job, &mut scratch.doubled, y, &mut pair);
    }
    let (upper, lower) = scratch.unpooled.split_at(job.packed.outputs * job.width);
    let rows = upper.chunks_exact(job.width).zip(lower.chunks_exact(job.width));
    for (target, (upper, lower)) in target.iter_mut().zip(rows) {
        for ((to, a), b) in target.iter_mut().zip(upper.chunks_exact(2)).zip(lower.chunks_exact(2)) {
            let a = l.max(l.load(&a[0].0), l.load(&a[1].0));
            let b = l.max(l.load(&b[0].0), l.load(&b[1].0));
            l.store(l.max(a, b), &mut to.0);
        }
    }
}

#[inline(always)]
fn row<L: Lanes>(l: L, job: &RowJob, doubled: &mut [Eight], y: usize, target: &mut [&mut [Eight]]) {
    let width = job.width;
    /* Rows of the kernel that lie in the picture. */
    let first = (y == 0) as usize;
    let end = if y + 1 == job.height { 2 } else { 3 };

    /* The first and the last row of a doubled source that the kernel reads. Of three rows two are the same row of the
     * smaller picture, so there are no others. */
    let (upper_row, lower_row) = ((y + first - 1) / 2, (y + end - 2) / 2);
    let mut pairs = doubled.chunks_exact_mut(2 * width);
    for (tensor, block, _) in job.sources.iter().filter(|s| s.2) {
        let (upper, lower) = pairs.next().expect("room for every doubled source").split_at_mut(width);
        for (to, y) in [(upper, upper_row), (lower, lower_row)] {
            for (to, from) in to.chunks_exact_mut(2).zip(tensor.row(*block, y)) {
                to.fill(*from);
            }
        }
    }

    /* The three rows that each block of the input is read from. A row that lies outside is never looked at. */
    let mut pairs = doubled.chunks_exact(2 * width);
    let inputs: Vec<[&[Eight]; 3]> = job
        .sources
        .iter()
        .map(|&(tensor, block, upsample)| {
            let pair = if upsample { pairs.next() } else { None };
            std::array::from_fn(|k| match pair {
                _ if k < first || k >= end => &[][..],
                Some(pair) if (y + k - 1) / 2 == upper_row => &pair[..width],
                Some(pair) => &pair[width..],
                None => tensor.row(block, y + k - 1),
            })
        })
        .collect();

    for start in (0..width).step_by(STRIP) {
        let strip = start..(start + STRIP).min(width);
        let mut outputs = target.chunks_exact_mut(2);
        let mut output = 0;
        for pair in outputs.by_ref() {
            let [a, b] = pair else { unreachable!() };
            blocks(l, job.packed, output, &inputs, first..end, strip.clone(), [a, b]);
            output += 2;
        }
        if let [last] = outputs.into_remainder() {
            blocks(l, job.packed, output, &inputs, first..end, strip, [last]);
        }
    }
}

/// `N` blocks of the result, the places `xs` of a row.
#[inline(always)]
fn blocks<L: Lanes, const N: usize>(
    l: L,
    packed: &Packed,
    output: usize,
    inputs: &[[&[Eight]; 3]],
    ks: std::ops::Range<usize>,
    xs: std::ops::Range<usize>,
    mut target: [&mut [Eight]; N],
) {
    let width = target[0].len();
    let weights: [&[Weights]; N] = std::array::from_fn(|n| &packed.weights[(output + n) * packed.inputs..][..packed.inputs]);
    let bias: [&Eight; N] = std::array::from_fn(|n| &packed.bias[output + n]);
    let mut x = xs.start;
    while x < xs.end {
        /* The first and the last column have only two columns of inputs. */
        let columns = (x == 0) as usize..if x + 1 == width { 2 } else { 3 };
        if x > 0 && x + WIDE < width && x + WIDE <= xs.end {
            places::<L, N, WIDE>(l, weights, bias, inputs, ks.clone(), 0..3, x, &mut target);
            x += WIDE;
        } else {
            places::<L, N, 1>(l, weights, bias, inputs, ks.clone(), columns, x, &mut target);
            x += 1;
        }
    }
}

/// `N` blocks of the result at `W` places beside each other.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn places<L: Lanes, const N: usize, const W: usize>(
    l: L,
    weights: [&[Weights]; N],
    bias: [&Eight; N],
    inputs: &[[&[Eight]; 3]],
    ks: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
    x: usize,
    target: &mut [&mut [Eight]; N],
) {
    let mut sums: [[L::V; W]; N] = std::array::from_fn(|n| [l.load(&bias[n].0); W]);
    for (block, input) in inputs.iter().enumerate() {
        let weights: [&Weights; N] = std::array::from_fn(|n| &weights[n][block]);
        for k in ks.clone() {
            for column in columns.clone() {
                let from: &[Eight; W] = input[k][x + column - 1..].first_chunk().expect("the places lie in the row");
                for channel in 0..BLOCK {
                    let weights: [L::V; N] = std::array::from_fn(|n| l.load(&weights[n][k][column][channel].0));
                    for w in 0..W {
                        let value = l.splat(from[w].0[channel]);
                        for n in 0..N {
                            sums[n][w] = l.mul_add(value, weights[n], sums[n][w]);
                        }
                    }
                }
            }
        }
    }
    for n in 0..N {
        let target: &mut [Eight; W] = target[n][x..].first_chunk_mut().expect("the places lie in the row");
        for w in 0..W {
            l.store(l.max(sums[n][w], l.splat(0.0)), &mut target[w].0);
        }
    }
}
