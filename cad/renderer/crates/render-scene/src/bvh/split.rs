/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/split.h` and `bvh/split.cpp`: the best split of a range into two sets of references, or at a plane that
//! cuts triangles in two.

use render_kernel::types::PRIMITIVE_TRIANGLE;
use render_math::*;

use super::build::BVHBuild;
use super::params::*;
use super::sort::bvh_reference_sort;

/// Object Split
pub(super) struct BVHObjectSplit {
    pub sah: f32,
    pub dim: usize,
    pub num_left: usize,
    pub left_bounds: BoundBox,
    pub right_bounds: BoundBox,
}

impl BVHObjectSplit {
    pub fn new(
        builder: &BVHBuild,
        storage: &mut BVHSpatialStorage,
        range: &BVHRange,
        references: &mut [BVHReference],
        nodeSAH: f32,
    ) -> Self {
        let mut best = BVHObjectSplit {
            sah: FLT_MAX,
            dim: 0,
            num_left: 0,
            left_bounds: BoundBox::empty(),
            right_bounds: BoundBox::empty(),
        };
        let refs = &mut references[range.start..range.end()];

        for dim in 0..3 {
            /* Sort references. */
            bvh_reference_sort(refs, dim);

            storage.right_bounds.resize(range.size, BoundBox::empty());

            /* sweep right to left and determine bounds. */
            let mut right_bounds = BoundBox::empty();
            for i in (1..range.size).rev() {
                right_bounds.grow_box(refs[i].bounds());
                storage.right_bounds[i - 1] = right_bounds;
            }

            /* sweep left to right and select lowest SAH. */
            let mut left_bounds = BoundBox::empty();

            for i in 1..range.size {
                left_bounds.grow_box(refs[i - 1].bounds());
                let right_bounds = storage.right_bounds[i - 1];

                let sah = nodeSAH
                    + left_bounds.safe_area() * builder.params.primitive_cost(i)
                    + right_bounds.safe_area() * builder.params.primitive_cost(range.size - i);

                if sah < best.sah {
                    best = BVHObjectSplit { sah, dim, num_left: i, left_bounds, right_bounds };
                }
            }
        }
        best
    }

    pub fn split(&self, references: &mut [BVHReference], range: &BVHRange) -> (BVHRange, BVHRange) {
        /* sort references according to split */
        bvh_reference_sort(&mut references[range.start..range.end()], self.dim);

        /* split node ranges */
        (
            new_range(self.left_bounds, range.start, self.num_left),
            new_range(self.right_bounds, range.start + self.num_left, range.size - self.num_left),
        )
    }
}

/// The spatial split does not need the bounds of the centers.
fn new_range(bounds: BoundBox, start: usize, size: usize) -> BVHRange {
    BVHRange { bounds, cent_bounds: BoundBox::empty(), start, size }
}

/// Spatial Split
pub(super) struct BVHSpatialSplit {
    pub sah: f32,
    pub dim: usize,
    pub pos: f32,
}

impl Default for BVHSpatialSplit {
    fn default() -> Self {
        BVHSpatialSplit { sah: FLT_MAX, dim: 0, pos: 0.0 }
    }
}

impl BVHSpatialSplit {
    pub fn new(
        builder: &BVHBuild,
        storage: &mut BVHSpatialStorage,
        range: &BVHRange,
        references: &[BVHReference],
        nodeSAH: f32,
    ) -> Self {
        let mut best = Self::default();

        /* initialize bins. */
        let range_bounds = range.bounds;
        let origin = range_bounds.min;
        let binSize = (range_bounds.max - origin) * (1.0 / NUM_SPATIAL_BINS as f32);
        let invBinSize = safe_divide(make_float3_f(1.0), binSize);

        storage.bins = [[BVHSpatialBin::EMPTY; NUM_SPATIAL_BINS]; 3];

        /* chop references into bins. */
        for ref_ in &references[range.start..range.end()] {
            let prim_bounds = ref_.bounds();
            let firstBinf = (prim_bounds.min - origin) * invBinSize;
            let lastBinf = (prim_bounds.max - origin) * invBinSize;

            for dim in 0..3 {
                let firstBin = clamp(float_to_int(firstBinf[dim]), 0, NUM_SPATIAL_BINS as i32 - 1);
                let lastBin = clamp(float_to_int(lastBinf[dim]), firstBin, NUM_SPATIAL_BINS as i32 - 1);
                let (firstBin, lastBin) = (firstBin as usize, lastBin as usize);

                let mut currRef = *ref_;

                for i in firstBin..lastBin {
                    let (leftRef, rightRef) =
                        split_reference(builder, &currRef, dim, origin[dim] + binSize[dim] * (i + 1) as f32);
                    storage.bins[dim][i].bounds.grow_box(leftRef.bounds());
                    currRef = rightRef;
                }

                storage.bins[dim][lastBin].bounds.grow_box(currRef.bounds());
                storage.bins[dim][firstBin].enter += 1;
                storage.bins[dim][lastBin].exit += 1;
            }
        }

        /* select best split plane. */
        storage.right_bounds.resize(NUM_SPATIAL_BINS, BoundBox::empty());
        for dim in 0..3 {
            /* sweep right to left and determine bounds. */
            let mut right_bounds = BoundBox::empty();
            for i in (1..NUM_SPATIAL_BINS).rev() {
                right_bounds.grow_box(&storage.bins[dim][i].bounds);
                storage.right_bounds[i - 1] = right_bounds;
            }

            /* sweep left to right and select lowest SAH. */
            let mut left_bounds = BoundBox::empty();
            let mut leftNum = 0;
            let mut rightNum = range.size;

            for i in 1..NUM_SPATIAL_BINS {
                left_bounds.grow_box(&storage.bins[dim][i - 1].bounds);
                leftNum += storage.bins[dim][i - 1].enter;
                rightNum -= storage.bins[dim][i - 1].exit;

                let sah = nodeSAH
                    + left_bounds.safe_area() * builder.params.primitive_cost(leftNum)
                    + storage.right_bounds[i - 1].safe_area() * builder.params.primitive_cost(rightNum);

                if sah < best.sah {
                    best = BVHSpatialSplit { sah, dim, pos: origin[dim] + binSize[dim] * i as f32 };
                }
            }
        }
        best
    }

    pub fn split(
        &self,
        builder: &BVHBuild,
        storage: &mut BVHSpatialStorage,
        refs: &mut Vec<BVHReference>,
        range: &BVHRange,
    ) -> (BVHRange, BVHRange) {
        /* Categorize references and compute bounds.
         *
         * Left-hand side:          [left_start, left_end[
         * Uncategorized/split:     [left_end, right_start[
         * Right-hand side:         [right_start, refs.size()[ */

        let left_start = range.start;
        let mut left_end = left_start;
        let mut right_start = range.end();
        let mut right_end = range.end();
        let mut left_bounds = BoundBox::empty();
        let mut right_bounds = BoundBox::empty();

        let mut i = left_end;
        while i < right_start {
            let prim_bounds = *refs[i].bounds();
            if prim_bounds.max[self.dim] <= self.pos {
                /* entirely on the left-hand side */
                left_bounds.grow_box(&prim_bounds);
                refs.swap(i, left_end);
                left_end += 1;
            } else if prim_bounds.min[self.dim] >= self.pos {
                /* entirely on the right-hand side */
                right_bounds.grow_box(&prim_bounds);
                right_start -= 1;
                refs.swap(i, right_start);
                /* Look at the one that came here next. */
                continue;
            }
            i += 1;
        }

        /* Duplicate or unsplit references intersecting both sides.
         *
         * Duplication happens into a temporary pre-allocated vector in order to
         * reduce number of `memmove()` calls happening in `vector.insert()`. */
        let new_refs = &mut storage.new_references;
        new_refs.clear();
        while left_end < right_start {
            /* split reference. */
            let curr_ref = refs[left_end];
            let (lref, rref) = split_reference(builder, &curr_ref, self.dim, self.pos);

            /* compute SAH for duplicate/unsplit candidates. */
            let mut lub = left_bounds; // Unsplit to left:     new left-hand bounds.
            let mut rub = right_bounds; // Unsplit to right:    new right-hand bounds.
            let mut ldb = left_bounds; // Duplicate:           new left-hand bounds.
            let mut rdb = right_bounds; // Duplicate:           new right-hand bounds.

            lub.grow_box(curr_ref.bounds());
            rub.grow_box(curr_ref.bounds());
            ldb.grow_box(lref.bounds());
            rdb.grow_box(rref.bounds());

            let lac = builder.params.primitive_cost(left_end - left_start);
            let rac = builder.params.primitive_cost(right_end - right_start);
            let lbc = builder.params.primitive_cost(left_end - left_start + 1);
            let rbc = builder.params.primitive_cost(right_end - right_start + 1);

            let unsplitLeftSAH = lub.safe_area() * lbc + right_bounds.safe_area() * rac;
            let unsplitRightSAH = left_bounds.safe_area() * lac + rub.safe_area() * rbc;
            let duplicateSAH = ldb.safe_area() * lbc + rdb.safe_area() * rbc;
            let minSAH = min(min(unsplitLeftSAH, unsplitRightSAH), duplicateSAH);

            if minSAH == unsplitLeftSAH {
                /* unsplit to left */
                left_bounds = lub;
                left_end += 1;
            } else if minSAH == unsplitRightSAH {
                /* unsplit to right */
                right_bounds = rub;
                right_start -= 1;
                refs.swap(left_end, right_start);
            } else {
                /* duplicate */
                left_bounds = ldb;
                right_bounds = rdb;
                refs[left_end] = lref;
                left_end += 1;
                new_refs.push(rref);
                right_end += 1;
            }
        }
        /* Insert duplicated references into actual array in one go. */
        if !new_refs.is_empty() {
            refs.splice(range.end()..range.end(), new_refs.drain(..));
        }
        (
            new_range(left_bounds, left_start, left_end - left_start),
            new_range(right_bounds, right_start, right_end - right_start),
        )
    }
}

/// Calculates boundaries of left and right nodes needed for spatial split.
fn split_triangle_primitive(
    verts: &[Float3; 3],
    dim: usize,
    pos: f32,
    left_bounds: &mut BoundBox,
    right_bounds: &mut BoundBox,
) {
    let mut v1 = verts[2];

    for &vert in verts {
        let v0 = v1;
        v1 = vert;
        let v0p = v0[dim];
        let v1p = v1[dim];

        /* insert vertex to the boxes it belongs to. */
        if v0p <= pos {
            left_bounds.grow(v0);
        }

        if v0p >= pos {
            right_bounds.grow(v0);
        }

        /* edge intersects the plane => insert intersection to both boxes. */
        if (v0p < pos && v1p > pos) || (v0p > pos && v1p < pos) {
            let t = mix(v0, v1, clamp((pos - v0p) / (v1p - v0p), 0.0, 1.0));
            left_bounds.grow(t);
            right_bounds.grow(t);
        }
    }
}

fn split_reference(builder: &BVHBuild, ref_: &BVHReference, dim: usize, pos: f32) -> (BVHReference, BVHReference) {
    /* Initialize bounding-boxes. */
    let mut left_bounds = BoundBox::empty();
    let mut right_bounds = BoundBox::empty();

    /* loop over vertices/edges. Objects are never split: the tree of the scene has no spatial splits. */
    debug_assert!((ref_.prim_type() & PRIMITIVE_TRIANGLE) != 0);
    let geometry = &builder.geometry[builder.objects[ref_.prim_object() as usize].geometry];
    let verts = geometry.verts(ref_.prim_index() as usize, 0);
    split_triangle_primitive(&verts, dim, pos, &mut left_bounds, &mut right_bounds);

    /* intersect with original bounds. */
    left_bounds.max[dim] = pos;
    right_bounds.min[dim] = pos;

    left_bounds.intersect(ref_.bounds());
    right_bounds.intersect(ref_.bounds());

    /* set references */
    (
        BVHReference::new(left_bounds, ref_.prim_index(), ref_.prim_object(), ref_.prim_type()),
        BVHReference::new(right_bounds, ref_.prim_index(), ref_.prim_object(), ref_.prim_type()),
    )
}

/// Mixed Object-Spatial Split
pub(super) struct BVHMixedSplit {
    object: BVHObjectSplit,
    spatial: BVHSpatialSplit,

    minSAH: f32,

    pub no_split: bool,
}

impl BVHMixedSplit {
    pub fn new(
        builder: &BVHBuild,
        storage: &mut BVHSpatialStorage,
        range: &BVHRange,
        references: &mut [BVHReference],
        level: usize,
    ) -> Self {
        /* find split candidates. */
        let area = range.bounds.safe_area();

        let leafSAH = area * builder.params.primitive_cost(range.size);
        let nodeSAH = area * builder.params.node_cost(2);

        let object = BVHObjectSplit::new(builder, storage, range, references, nodeSAH);
        let mut spatial = BVHSpatialSplit::default();

        if level < MAX_SPATIAL_DEPTH {
            let mut overlap = object.left_bounds;
            overlap.intersect(&object.right_bounds);

            if overlap.safe_area() >= builder.spatial_min_overlap {
                spatial = BVHSpatialSplit::new(builder, storage, range, references, nodeSAH);
            }
        }

        /* leaf SAH is the lowest => create leaf. */
        let minSAH = min(min(leafSAH, object.sah), spatial.sah);
        let no_split =
            minSAH == leafSAH && builder.range_within_max_leaf_size(&references[range.start..range.end()]);
        BVHMixedSplit { object, spatial, minSAH, no_split }
    }

    pub fn split(
        &self,
        builder: &BVHBuild,
        storage: &mut BVHSpatialStorage,
        references: &mut Vec<BVHReference>,
        range: &BVHRange,
    ) -> (BVHRange, BVHRange) {
        if self.minSAH == self.spatial.sah {
            let (left, right) = self.spatial.split(builder, storage, references, range);
            if left.size != 0 && right.size != 0 {
                return (left, right);
            }
        }
        self.object.split(references, range)
    }
}
