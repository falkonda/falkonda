/* SPDX-FileCopyrightText: 2009-2011 Intel Corporation
 * SPDX-FileCopyrightText: 2012-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from Intel Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/binning.h` and `bvh/binning.cpp`.

use render_math::*;

use super::params::{BVHRange, BVHReference};
use super::threads::join;

const MAX_BINS: usize = 32;
const LOG_BLOCK_SIZE: i32 = 2;

/// Both halves of a range this large are looked at together, by two threads.
const THREAD_SIZE: usize = 16384;

/// Single threaded object binner. Finds the split with the best SAH heuristic
/// by testing for each dimension multiple partitionings for regular spaced
/// partition locations. A partitioning for a partition location is computed,
/// by putting primitives whose centroid is on the left and right of the split
/// location to different sets. The SAH is evaluated by computing the number of
/// blocks occupied by the primitives in the partitions.
///
/// All functions take the references of their own range only, not those of the whole tree.
#[derive(Clone, Copy)]
pub(super) struct BVHObjectBinning {
    pub range: BVHRange,
    /// SAH cost of the best split
    pub splitSAH: f32,
    /// SAH cost of creating a leaf
    pub leafSAH: f32,

    /// best split dimension
    dim: usize,
    /// best split position
    pos: i32,
    /// actual number of bins to use
    num_bins: usize,
    /// scaling factor to compute bin
    scale: Float3,
}

/// compute the number of blocks occupied in one dimension.
#[inline(always)]
fn blocks(a: i32) -> f32 {
    ((a + ((1 << LOG_BLOCK_SIZE) - 1)) >> LOG_BLOCK_SIZE) as f32
}

#[inline(always)]
fn get_best_dimension(bestSAH: [f32; 3]) -> usize {
    let minSAH = min(bestSAH[0], min(bestSAH[1], bestSAH[2]));

    if bestSAH[0] == minSAH {
        return 0;
    }
    if bestSAH[1] == minSAH {
        return 1;
    }
    2
}

impl BVHObjectBinning {
    pub fn new(range: BVHRange, prims: &[BVHReference]) -> Self {
        debug_assert!(prims.len() == range.size);

        /* compute number of bins to use and precompute scaling factor for binning */
        let num_bins = min(MAX_BINS, (4.0 + 0.05 * range.size as i32 as f32) as usize);
        let mut binning = BVHObjectBinning {
            range,
            splitSAH: FLT_MAX,
            leafSAH: FLT_MAX,
            dim: 0,
            pos: 0,
            num_bins,
            scale: safe_divide(make_float3_f(num_bins as f32), range.cent_bounds.size()),
        };

        /* initialize binning counter and bounds */
        let mut bin_bounds = [[BoundBox::empty(); 3]; MAX_BINS]; /* bounds for every bin in every dimension */
        let mut bin_count = [[0i32; 3]; MAX_BINS]; /* number of primitives mapped to bin */

        /* map geometry to bins */
        for prim in prims {
            let bounds = prim.bounds();
            let bin = binning.get_bin_clamped(bounds);

            /* increase bounds for bins for primitive */
            for dim in 0..3 {
                let b = bin[dim] as usize;
                bin_count[b][dim] += 1;
                bin_bounds[b][dim].grow_box(bounds);
            }
        }

        /* sweep from right to left and compute parallel prefix of merged bounds */
        let mut r_area = [[0.0f32; 3]; MAX_BINS]; /* area of bounds of primitives on the right */
        let mut r_count = [[0.0f32; 3]; MAX_BINS]; /* number of primitives on the right */
        let mut count = [0i32; 3];
        let mut b = [BoundBox::empty(); 3];

        for i in (1..num_bins).rev() {
            for dim in 0..3 {
                count[dim] += bin_count[i][dim];
                r_count[i][dim] = blocks(count[dim]);

                b[dim] = merge(&b[dim], &bin_bounds[i][dim]);
                r_area[i][dim] = b[dim].half_area();
            }
        }

        /* sweep from left to right and compute SAH */
        let mut bestSAH = [FLT_MAX; 3];
        let mut bestSplit = [-1i32; 3];

        count = [0; 3];
        b = [BoundBox::empty(); 3];

        for i in 1..num_bins {
            for dim in 0..3 {
                count[dim] += bin_count[i - 1][dim];

                b[dim] = merge(&b[dim], &bin_bounds[i - 1][dim]);
                let lArea = b[dim].half_area();
                let lCount = blocks(count[dim]);
                let sah = lArea * lCount + r_area[i][dim] * r_count[i][dim];

                if sah < bestSAH[dim] {
                    bestSplit[dim] = i as i32;
                    bestSAH[dim] = sah;
                }
            }
        }

        let cent_size = range.cent_bounds.size();
        for dim in 0..3 {
            if cent_size[dim] <= 0.0 {
                bestSAH[dim] = FLT_MAX;
            }
        }

        /* find best dimension */
        binning.dim = get_best_dimension(bestSAH);
        binning.splitSAH = bestSAH[binning.dim];
        binning.pos = bestSplit[binning.dim];
        binning.leafSAH = range.bounds.half_area() * blocks(range.size as i32);
        binning
    }

    /// computes the bin numbers for each dimension for a box.
    #[inline(always)]
    fn get_bin_clamped(&self, bounds: &BoundBox) -> [i32; 3] {
        let a = self.get_bin(bounds.center2());
        a.map(|a| clamp(a, 0, self.num_bins as i32 - 1))
    }

    /// computes the bin numbers for each dimension for a point.
    #[inline(always)]
    fn get_bin(&self, c: Float3) -> [i32; 3] {
        /* Rounds to the nearest: with the half taken off that is the bin. */
        let a = Int4::from((c - self.range.cent_bounds.min) * self.scale - make_float3_f(0.5));
        [a.x, a.y, a.z]
    }

    /// Sorts the references into left and right.
    pub fn split(&self, prims: &mut [BVHReference]) -> (BVHObjectBinning, BVHObjectBinning) {
        let N = self.range.size;

        let mut lgeom_bounds = BoundBox::empty();
        let mut rgeom_bounds = BoundBox::empty();
        let mut lcent_bounds = BoundBox::empty();
        let mut rcent_bounds = BoundBox::empty();

        /* [l, end) are the references that are not sorted yet. */
        let mut l = 0;
        let mut end = N;

        while l < end {
            let bounds = prims[l].bounds();
            let center = bounds.center2();

            if self.get_bin(center)[self.dim] < self.pos {
                lgeom_bounds.grow_box(bounds);
                lcent_bounds.grow(center);
                l += 1;
            } else {
                rgeom_bounds.grow_box(bounds);
                rcent_bounds.grow(center);
                prims.swap(l, end - 1);
                end -= 1;
            }
        }

        /* object medium split if we did not make progress, can happen when all
         * primitives have same centroid */
        if l == 0 || l == N {
            l = N / 2;
            let bounds = |prims: &[BVHReference]| {
                let mut geom_bounds = BoundBox::empty();
                let mut cent_bounds = BoundBox::empty();
                for prim in prims {
                    geom_bounds.grow_box(prim.bounds());
                    cent_bounds.grow(prim.bounds().center2());
                }
                (geom_bounds, cent_bounds)
            };
            (lgeom_bounds, lcent_bounds) = bounds(&prims[..l]);
            (rgeom_bounds, rcent_bounds) = bounds(&prims[l..]);
        }

        let start = self.range.start;
        let left_range = BVHRange { bounds: lgeom_bounds, cent_bounds: lcent_bounds, start, size: l };
        let right_range =
            BVHRange { bounds: rgeom_bounds, cent_bounds: rcent_bounds, start: start + l, size: N - l };
        let (left, right) = prims.split_at(l);
        if N < THREAD_SIZE {
            (BVHObjectBinning::new(left_range, left), BVHObjectBinning::new(right_range, right))
        } else {
            join(|| BVHObjectBinning::new(left_range, left), || BVHObjectBinning::new(right_range, right))
        }
    }
}
