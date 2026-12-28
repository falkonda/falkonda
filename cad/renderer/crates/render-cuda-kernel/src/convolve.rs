/* SPDX-License-Identifier: Apache-2.0 */

//! One step of a network that takes the noise out: a convolution of 3 x 3 (outside of the picture is 0), then `max(x, 0)`, then
//! perhaps the largest of every 2 x 2 values. What a step is, says `render_denoise::network`; the host is
//! `render-cuda/src/networks.rs`.
//!
//! This file is also compiled for the processor, for the tests there.

/// Channels that lie side by side, as in `render_denoise::cpu`: a picture is block after block, in it row after row.
pub const BLOCK: usize = 8;

/// Four numbers that the card fetches at once.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct Four(pub [f32; 4]);

/// The sizes of a step. The same struct is in render-cuda.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// Of the picture that is convolved.
    pub width: u32,
    pub height: u32,
    /// Blocks of channels of the sources, which are put beside each other, and of the result.
    pub blocks: [u32; 2],
    pub result: u32,
    /// 1: this source is half as large, and every value stands for four.
    pub half: [u32; 2],
    /// 1: of every 2 x 2 results only the largest.
    pub pool: u32,
}

/// Does the same for a list of numbers, written out, so that no loop is left and all values stay in registers.
macro_rules! each {
    ($i:ident in [$($n:literal)*] $body:block) => { $({ const $i: usize = $n; $body })* };
}

/// The work of one thread of the card: 2 x 2 places of the picture for eight channels of the result. That many places share each
/// number of the convolution, for fetching takes longer than multiplying.
///
/// `weights` is `[block of the result][block of the sources][row][column][channel of the source][channel of the result]`.
///
/// # Safety
/// Everything is there and as large as `sizes` says.
#[inline(always)]
#[allow(non_upper_case_globals, clippy::erasing_op, clippy::identity_op)]
pub unsafe fn convolve(
    sizes: &Sizes,
    sources: [*const Four; 2],
    weights: *const Four,
    bias: *const Four,
    result: *mut Four,
    index: usize,
) {
    unsafe {
        let (width, height) = (sizes.width as usize, sizes.height as usize);
        let columns = width.div_ceil(2);
        /* Threads that run together have the same channels and are neighbours in a row. */
        let (x, rest) = (index % columns * 2, index / columns);
        let (channels, y) = (rest % sizes.result as usize, rest / sizes.result as usize * 2);
        if y >= height {
            return;
        }

        let mut sum = [[0.0f32; BLOCK]; 4];
        each!(h in [0 1] {
            let start = (*bias.add(channels * 2 + h)).0;
            each!(p in [0 1 2 3] { each!(o in [0 1 2 3] { sum[p][4 * h + o] = start[o]; }); });
        });

        let mut weight = weights.add(channels * (sizes.blocks[0] + sizes.blocks[1]) as usize * 9 * BLOCK * 2);
        let mut which = 0;
        while which < 2 {
            let half = sizes.half[which] as usize;
            let (wide, high) = (width >> half, height >> half);
            let mut block = 0;
            while block < sizes.blocks[which] as usize {
                let source = sources[which].add(block * wide * high * 2);
                /* The 4 x 4 places around. */
                let mut seen = [[[0.0f32; BLOCK]; 4]; 4];
                each!(r in [0 1 2 3] { each!(c in [0 1 2 3] {
                    /* One less than 0 becomes a very large number. */
                    let (sx, sy) = ((x + c).wrapping_sub(1), (y + r).wrapping_sub(1));
                    if sx < width && sy < height {
                        let at = source.add(((sy >> half) * wide + (sx >> half)) * 2);
                        let (low, high) = ((*at).0, (*at.add(1)).0);
                        each!(i in [0 1 2 3] { seen[r][c][i] = low[i]; seen[r][c][4 + i] = high[i]; });
                    }
                }); });
                each!(r in [0 1 2] { each!(c in [0 1 2] { each!(i in [0 1 2 3 4 5 6 7] { each!(h in [0 1] {
                    let w = (*weight.add(((r * 3 + c) * BLOCK + i) * 2 + h)).0;
                    each!(p in [0 1 2 3] {
                        let value = seen[r + p / 2][c + p % 2][i];
                        each!(o in [0 1 2 3] { sum[p][4 * h + o] += w[o] * value; });
                    });
                }); }); }); });
                weight = weight.add(9 * BLOCK * 2);
                block += 1;
            }
            which += 1;
        }

        let larger = |a: f32, b: f32| if a > b { a } else { b };
        each!(p in [0 1 2 3] { each!(o in [0 1 2 3 4 5 6 7] { sum[p][o] = larger(sum[p][o], 0.0); }); });
        if sizes.pool != 0 {
            let to = result.add(((channels * (height / 2) + y / 2) * (width / 2) + x / 2) * 2);
            each!(h in [0 1] {
                let mut most = [0.0; 4];
                each!(o in [0 1 2 3] {
                    const k: usize = 4 * h + o;
                    most[o] = larger(larger(sum[0][k], sum[1][k]), larger(sum[2][k], sum[3][k]));
                });
                *to.add(h) = Four(most);
            });
        } else {
            each!(p in [0 1 2 3] {
                let (x, y) = (x + p % 2, y + p / 2);
                if x < width && y < height {
                    let to = result.add(((channels * height + y) * width + x) * 2);
                    each!(h in [0 1] {
                        let mut four = [0.0; 4];
                        each!(o in [0 1 2 3] { four[o] = sum[p][4 * h + o]; });
                        *to.add(h) = Four(four);
                    });
                }
            });
        }
    }
}
