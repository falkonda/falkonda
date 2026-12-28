/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/sort.cpp`.
//!
//! The order is total: a range never holds the same primitive twice, because the two halves of a split triangle always go
//! to different children. So every way of sorting gives the same result, and the original's own threaded quick sort for
//! large ranges needs no copy.

use core::cmp::Ordering;

use super::params::BVHReference;
use super::threads::join;

const BVH_SORT_THRESHOLD: usize = 4096;

/// `BVHReferenceCompare::compare`
#[inline(always)]
fn compare(ra: &BVHReference, rb: &BVHReference, dim: usize) -> Ordering {
    let ca = ra.bounds().min[dim] + ra.bounds().max[dim];
    let cb = rb.bounds().min[dim] + rb.bounds().max[dim];

    if ca < cb {
        return Ordering::Less;
    }
    if ca > cb {
        return Ordering::Greater;
    }
    ra.prim_object()
        .cmp(&rb.prim_object())
        .then(ra.prim_index().cmp(&rb.prim_index()))
        .then(ra.prim_type().cmp(&rb.prim_type()))
}

pub(super) fn bvh_reference_sort(references: &mut [BVHReference], dim: usize) {
    if references.len() < BVH_SORT_THRESHOLD {
        references.sort_unstable_by(|a, b| compare(a, b, dim));
        return;
    }
    let mid = references.len() / 2;
    let (left, _, right) = references.select_nth_unstable_by(mid, |a, b| compare(a, b, dim));
    join(|| bvh_reference_sort(left, dim), || bvh_reference_sort(right, dim));
}
