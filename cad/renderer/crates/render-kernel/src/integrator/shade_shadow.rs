/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_shadow.h`.
//!
//! Volumes are not ported: `support::unsupported` refuses scenes that have them, so the volume stack is always empty
//! here. Resuming after a missing image tile exists only on graphics cards.

use render_math::*;

use crate::bvh::util::*;
use crate::features::*;
use crate::film::light_passes::*;
use crate::geom::shader_data::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::integrator::surface_shader::*;
use crate::integrator::volume_stack::*;
use crate::types::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TransparentShadowEvalResult {
    Continue,
    Opaque,
}

#[inline(always)]
fn shadow_num_hits_get(packed_num_hits: u32) -> u32 {
    packed_num_hits
}

#[inline(always)]
fn shadow_intersections_has_remaining(packed_num_hits: u32) -> bool {
    shadow_num_hits_get(packed_num_hits) >= INTEGRATOR_SHADOW_ISECT_SIZE as u32
}

#[inline]
fn integrate_transparent_surface_shadow(
    kg: &KernelGlobals,
    state: &mut IntegratorShadowState,
    hit: u32,
) -> TransparentShadowEvalResult {
    let mut shadow_sd = ShaderData::new();

    /* Setup shader data at surface. */
    let mut isect = Intersection::default();
    integrator_state_read_shadow_isect(state, &mut isect, hit as i32);

    let mut ray = Ray::default();
    integrator_state_read_shadow_ray(state, &mut ray);

    shader_setup_from_ray(kg, &mut shadow_sd, &ray, &isect);

    /* Evaluate shader. */
    if (shadow_sd.shader_flag & SD_HAS_ONLY_VOLUME) == 0 {
        surface_shader_eval::<KERNEL_FEATURE_NODE_MASK_SURFACE_SHADOW, IntegratorShadowState>(
            kg,
            state,
            &mut shadow_sd,
            &mut [],
            PATH_RAY_VISIBILITY_SHADOW,
            PATH_RAY_FLAG_NONE,
            false,
        );
        /* The processor loads images before it renders. */
        debug_assert!((shadow_sd.runtime_flag & SR_CACHE_MISS) == 0);
    } else {
        state.shadow_path.volume_bounds_bounce = state.shadow_path.volume_bounds_bounce.wrapping_add(1);
        if state.shadow_path.volume_bounds_bounce as u32 > VOLUME_BOUNDS_MAX {
            return TransparentShadowEvalResult::Opaque;
        }
    }

    /* Exit/enter volume. */
    volume_stack_enter_exit(kg, state, &shadow_sd);

    /* Disable transparent shadows for ray portals */
    if (shadow_sd.runtime_flag & SR_RAY_PORTAL) != 0 {
        return TransparentShadowEvalResult::Opaque;
    }

    /* Compute transparency from closures. */
    let transparency = surface_shader_transparency(&shadow_sd);
    let throughput = Spectrum::from(state.shadow_path.throughput) * transparency;

    if is_zero(throughput) {
        return TransparentShadowEvalResult::Opaque;
    }

    state.shadow_path.throughput = throughput.into();
    state.shadow_path.transparent_bounce = state.shadow_path.transparent_bounce.wrapping_add(1);
    state.shadow_path.rng_offset = state.shadow_path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);

    TransparentShadowEvalResult::Continue
}

#[inline]
fn integrate_transparent_shadow(
    kg: &KernelGlobals,
    state: &mut IntegratorShadowState,
    packed_num_hits: u32,
) -> TransparentShadowEvalResult {
    /* Accumulate shadow for transparent surfaces. */
    let num_hits = shadow_num_hits_get(packed_num_hits);
    let num_recorded_hits = min(num_hits, INTEGRATOR_SHADOW_ISECT_SIZE as u32);

    /* The original goes one step further to account for world volume, which has no boundary to hit
     * but casts shadows. */
    for hit in 0..num_recorded_hits {
        /* Volume shaders. */
        debug_assert!(integrator_state_shadow_volume_stack_is_empty(kg, state));

        /* Surface shaders. */
        let result = integrate_transparent_surface_shadow(kg, state, hit);
        if result != TransparentShadowEvalResult::Continue {
            return result;
        }
        /* Note we do not need to check max_transparent_bounce here, the number
         * of intersections is already limited and made opaque in the
         * INTERSECT_SHADOW kernel. */
    }

    if shadow_intersections_has_remaining(packed_num_hits) {
        /* There are more hits that we could not recorded due to memory usage,
         * adjust ray to intersect again from the last hit. */
        let last_hit_t = state.shadow_isect[num_recorded_hits as usize - 1].t;
        state.shadow_ray.tmin = intersection_t_offset(last_hit_t);
    }

    TransparentShadowEvalResult::Continue
}

pub fn integrator_shade_shadow(kg: &KernelGlobals, state: &mut IntegratorShadowState, render_buffer: &mut [f32]) {
    let packed_num_hits = state.shadow_path.packed_num_hits as u32;

    /* Evaluate transparent shadows. */
    if integrate_transparent_shadow(kg, state, packed_num_hits) == TransparentShadowEvalResult::Opaque {
        integrator_shadow_path_terminate(state, DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW);
        return;
    }

    if shadow_intersections_has_remaining(packed_num_hits) {
        /* More intersections to find, continue shadow ray. */
        integrator_shadow_path_next(
            state,
            DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW,
        );
        return;
    }

    film_write_direct_light(kg, state, render_buffer);
    integrator_shadow_path_terminate(state, DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW);
}
