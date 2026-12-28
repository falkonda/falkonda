/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/alloc.h`.
//!
//! Closures are places in `sd.closure`, so the functions return their index instead of a pointer. The size of the
//! closure needs no parameter: every closure type fits into one slot, also when a slot is used for extra data.

use render_math::*;

use crate::closure::ClosureExtra;
use crate::constants::*;
use crate::svm::types::{CLOSURE_NONE_ID, CLOSURE_WEIGHT_CUTOFF, ClosureType};
use crate::types::*;

pub fn closure_alloc(sd: &mut ShaderData, type_: ClosureType, weight: Spectrum) -> Option<usize> {
    if sd.num_closure_left == 0 {
        return None;
    }

    let index = sd.num_closure as usize;
    let sc = &mut sd.closure[index];

    sc.type_ = type_;
    sc.weight = weight;

    sd.num_closure += 1;
    sd.num_closure_left -= 1;

    Some(index)
}

/// Allocate extra space for closure that need more parameters. We allocate
/// in chunks of sizeof(ShaderClosure) starting from the end of the closure
/// array.
///
/// This lets us keep the same fast array iteration over closures, as we
/// found linked list iteration and iteration with skipping to be slower.
///
/// Returns the index for `sd.extra` and `sd.set_extra`.
pub fn closure_alloc_extra(sd: &mut ShaderData) -> Option<i32> {
    let num_extra = 1;

    if num_extra > sd.num_closure_left {
        /* Remove previous closure if it was allocated. */
        sd.num_closure -= 1;
        sd.num_closure_left += 1;
        return None;
    }

    sd.num_closure_left -= num_extra;
    Some(sd.num_closure + sd.num_closure_left)
}

#[inline(always)]
pub fn closure_sample_weight(runtime_flag: i32, weight: &mut Spectrum) -> f32 {
    /* No negative weights allowed. */
    *weight = max(*weight, zero_float3());

    let sample_weight = fabsf(average(*weight));

    /* Use comparison this way to help dealing with non-finite weight: if the average is not finite
     * we will not allocate new closure. */
    if (sample_weight >= CLOSURE_WEIGHT_CUTOFF) || (runtime_flag & SR_IS_VOLUME_SHADER_EVAL) != 0 {
        return sample_weight;
    }

    0.0
}

#[inline(always)]
pub fn bsdf_alloc(sd: &mut ShaderData, mut weight: Spectrum) -> Option<usize> {
    let sample_weight = closure_sample_weight(sd.runtime_flag, &mut weight);
    if !(sample_weight > 0.0) {
        return None;
    }

    let sc = closure_alloc(sd, CLOSURE_NONE_ID, weight)?;

    sd.closure[sc].sample_weight = sample_weight;

    Some(sc)
}

/// Like bsdf_alloc, but if there is no space left and the shader has emission, returns a place for the closure that is
/// not part of the list, so that its albedo can still be used for layering. The original has a local variable of the
/// caller for this, here it is the slot behind the last one.
#[inline(always)]
pub fn bsdf_alloc_maybe_emission(sd: &mut ShaderData, mut weight: Spectrum) -> Option<usize> {
    if !(closure_sample_weight(sd.runtime_flag, &mut weight) > 0.0) {
        return None;
    }

    if sd.num_closure_left == 0 && (sd.shader_flag & SD_HAS_EMISSION) != 0 {
        sd.closure[MAX_CLOSURE].weight = weight;
        return Some(MAX_CLOSURE);
    }

    bsdf_alloc(sd, weight)
}
