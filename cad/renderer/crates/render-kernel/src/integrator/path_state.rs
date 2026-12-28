/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/path_state.h`.

use render_math::*;

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_util::IntegratorGenericState;
use crate::sample::pattern::*;
use crate::types::*;
use crate::util::colorspace::*;

/// Initialize queues, so that the this path is considered terminated.
/// Used for early outputs in the camera ray initialization, as well as initialization of split
/// states for shadow catcher.
#[inline]
pub fn path_state_init_queues(state: &mut IntegratorState) {
    state.path.queued_kernel = 0;
    state.shadow.shadow_path.queued_kernel = 0;
    state.ao.shadow_path.queued_kernel = 0;
}

/// Minimalistic initialization of the path state, which is needed for early outputs in the
/// integrator initialization to work.
#[inline]
pub fn path_state_init(state: &mut IntegratorState, tile: &KernelWorkTile, x: i32, y: i32) {
    let render_pixel_index =
        (tile.offset as u32).wrapping_add(x as u32).wrapping_add((y as u32).wrapping_mul(tile.stride));

    state.path.render_pixel_index = render_pixel_index;

    path_state_init_queues(state);
}

/// Initialize the rest of the path state needed to continue the path integration.
#[inline]
pub fn path_state_init_integrator(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    sample: i32,
    rng_pixel: u32,
    throughput: Spectrum,
) {
    state.path.sample = sample as u32;
    state.path.bounce = 0;
    state.path.diffuse_bounce = 0;
    state.path.glossy_bounce = 0;
    state.path.transmission_bounce = 0;
    state.path.transparent_bounce = 0;
    state.path.volume_bounce = 0;
    state.path.volume_bounds_bounce = 0;
    if (kg.data.kernel_features & KERNEL_FEATURE_NODE_PORTAL) != 0 {
        state.path.portal_bounce = 0;
    }
    state.path.rng_pixel = rng_pixel;
    state.path.rng_offset = PRNG_BOUNCE_NUM as u16;
    state.path.visibility = PATH_RAY_VISIBILITY_CAMERA as u8;
    state.path.flag = PATH_RAY_MIS_SKIP | PATH_RAY_TRANSPARENT_BACKGROUND;
    state.path.mis_ray_pdf = 0.0;
    state.path.min_ray_pdf = FLT_MAX;
    state.path.continuation_probability = 1.0;
    state.path.throughput = throughput.into();
    state.path.optical_depth = 0.0;
    state.path.mnee = 0;

    state.isect.object = OBJECT_NONE;
    state.isect.prim = PRIM_NONE;
    state.isect.type_ = PRIMITIVE_NONE;

    if (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0 {
        state.volume_stack[0].object = kg.data.background.object_index;
        state.volume_stack[0].shader = kg.data.background.volume_shader;
        state.volume_stack[1].object = OBJECT_NONE;
        state.volume_stack[1].shader = SHADER_NONE;
    }

    if (kg.data.kernel_features & KERNEL_FEATURE_DENOISING) != 0 {
        state.path.flag |= PATH_RAY_DENOISING_FEATURES;
        state.path.denoising_feature_throughput = one_spectrum();
    }

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) != 0 {
        state.path.mis_ray_object = kg.data.background.object_index;
    }
}

/// `label` is a `ClosureLabel`, `runtime_flag` that of the shader at the bounce.
#[inline]
pub fn path_state_next(kg: &KernelGlobals, state: &mut IntegratorState, label: i32, runtime_flag: i32) {
    let mut flag = state.path.flag;

    /* ray through transparent keeps same flags from previous ray and is
     * not counted as a regular bounce, transparent has separate max */
    if (label & (LABEL_TRANSPARENT | LABEL_RAY_PORTAL)) != 0 {
        let transparent_bounce = state.path.transparent_bounce as i32 + 1;

        flag |= PATH_RAY_TRANSPARENT;
        if transparent_bounce >= kg.data.integrator.transparent_max_bounce {
            /* FIXME: `transparent_max_bounce` could be 0, but `transparent_bounce` is at least 1 when we
             * enter this path. */
            flag |= PATH_RAY_TERMINATE_ON_NEXT_SURFACE;
        }

        if (runtime_flag & SR_RAY_PORTAL) != 0 {
            flag |= PATH_RAY_MIS_SKIP;
            state.path.portal_bounce = state.path.portal_bounce.wrapping_add(1);
        }

        state.path.flag = flag;
        state.path.transparent_bounce = transparent_bounce as u16;
        /* Random number generator next bounce. */
        state.path.rng_offset = state.path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);
        return;
    }

    let bounce = state.path.bounce as i32 + 1;
    if bounce >= kg.data.integrator.max_bounce {
        flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
    }

    let mut visibility = PATH_RAY_VISIBILITY_NONE;
    flag &= !(PATH_RAY_REFLECT
        | PATH_RAY_SINGULAR
        | PATH_RAY_TRANSPARENT
        | PATH_RAY_IMPORTANCE_BAKE
        | PATH_RAY_MIS_SKIP
        | PATH_RAY_MIS_HAD_TRANSMISSION);

    if (label & LABEL_VOLUME_SCATTER) != 0 {
        /* volume scatter */
        visibility |= PATH_RAY_VISIBILITY_VOLUME_SCATTER;
        flag |= PATH_RAY_MIS_HAD_TRANSMISSION;
        flag &= !PATH_RAY_TRANSPARENT_BACKGROUND;
        if (flag & PATH_RAY_ANY_PASS) == 0 {
            flag |= PATH_RAY_VOLUME_PASS;
        }

        let volume_bounce = state.path.volume_bounce as i32 + 1;
        state.path.volume_bounce = volume_bounce as u16;
        if volume_bounce >= kg.data.integrator.max_volume_bounce {
            flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
        }

        if bounce == 1 {
            flag &= !PATH_RAY_VOLUME_PRIMARY_TRANSMIT;
        }
    } else {
        /* surface reflection/transmission */
        if (label & LABEL_REFLECT) != 0 {
            flag |= PATH_RAY_REFLECT;
            flag &= !PATH_RAY_TRANSPARENT_BACKGROUND;

            if (label & LABEL_DIFFUSE) != 0 {
                let diffuse_bounce = state.path.diffuse_bounce as i32 + 1;
                state.path.diffuse_bounce = diffuse_bounce as u16;
                if diffuse_bounce >= kg.data.integrator.max_diffuse_bounce {
                    flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
                }
            } else {
                let glossy_bounce = state.path.glossy_bounce as i32 + 1;
                state.path.glossy_bounce = glossy_bounce as u16;
                if glossy_bounce >= kg.data.integrator.max_glossy_bounce {
                    flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
                }
            }
        } else {
            debug_assert!((label & LABEL_TRANSMIT) != 0);

            visibility |= PATH_RAY_VISIBILITY_TRANSMIT;

            if (label & LABEL_TRANSMIT_TRANSPARENT) == 0 {
                flag &= !PATH_RAY_TRANSPARENT_BACKGROUND;
            }

            let transmission_bounce = state.path.transmission_bounce as i32 + 1;
            state.path.transmission_bounce = transmission_bounce as u16;
            if transmission_bounce >= kg.data.integrator.max_transmission_bounce {
                flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
            }
        }

        /* diffuse/glossy/singular */
        if (label & LABEL_DIFFUSE) != 0 {
            visibility |= PATH_RAY_VISIBILITY_DIFFUSE;
            flag |= PATH_RAY_DIFFUSE_ANCESTOR;
        } else if (label & LABEL_GLOSSY) != 0 {
            visibility |= PATH_RAY_VISIBILITY_GLOSSY;
        } else {
            debug_assert!((label & LABEL_SINGULAR) != 0);
            visibility |= PATH_RAY_VISIBILITY_GLOSSY;
            flag |= PATH_RAY_SINGULAR | PATH_RAY_MIS_SKIP;
        }

        /* Flag for consistent MIS weights with light tree. */
        if (runtime_flag & SR_BSDF_HAS_TRANSMISSION) != 0 {
            flag |= PATH_RAY_MIS_HAD_TRANSMISSION;
        }

        /* Render pass categories. */
        if (flag & PATH_RAY_ANY_PASS) == 0 && (flag & PATH_RAY_TRANSPARENT_BACKGROUND) == 0 {
            flag |= PATH_RAY_SURFACE_PASS;
        }
    }

    state.path.visibility = visibility as u8;
    state.path.flag = flag;
    state.path.bounce = bounce as u16;

    /* Random number generator next bounce. */
    state.path.rng_offset = state.path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);
}

#[inline]
pub fn path_state_volume_next(state: &mut IntegratorState) -> bool {
    /* For volume bounding meshes we pass through without counting transparent
     * bounces, only sanity check in case self intersection gets us stuck. */
    let volume_bounds_bounce = state.path.volume_bounds_bounce as u32 + 1;
    state.path.volume_bounds_bounce = volume_bounds_bounce as u16;
    if volume_bounds_bounce > VOLUME_BOUNDS_MAX {
        return false;
    }

    /* Random number generator next bounce. */
    state.path.rng_offset = state.path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);

    true
}

#[inline]
pub fn path_state_ray_visibility(state: &IntegratorState) -> PathRayVisibility {
    let mut visibility = state.path.visibility as PathRayVisibility;

    /* For visibility, diffuse/glossy are for reflection only. */
    if (visibility & PATH_RAY_VISIBILITY_TRANSMIT) != 0 {
        visibility &= !(PATH_RAY_VISIBILITY_DIFFUSE | PATH_RAY_VISIBILITY_GLOSSY);
    }

    let path_flag = state.path.flag;
    SHADOW_CATCHER_PATH_VISIBILITY(path_flag, visibility)
}

#[inline]
pub fn path_state_continuation_probability(kg: &KernelGlobals, state: &IntegratorState, path_flag: u32) -> f32 {
    if (path_flag & PATH_RAY_TRANSPARENT) != 0 {
        let transparent_bounce = state.path.transparent_bounce as i32;
        /* Do at least specified number of bounces without RR. */
        if transparent_bounce <= kg.data.integrator.transparent_min_bounce {
            return 1.0;
        }
    } else {
        let bounce = state.path.bounce as i32;
        /* Do at least specified number of bounces without RR. */
        if bounce <= kg.data.integrator.min_bounce {
            return 1.0;
        }
    }

    /* Probabilistic termination: use `sqrt()` to roughly match typical view
     * transform and do path termination a bit later on average. */
    let throughput: Spectrum = state.path.throughput.into();
    min(sqrtf(reduce_max(fabs(throughput))), 1.0)
}

#[inline]
pub fn path_state_ao_bounce(kg: &KernelGlobals, state: &IntegratorState) -> bool {
    if kg.data.integrator.ao_bounces == 0 {
        return false;
    }

    let bounce = state.path.bounce as i32
        - state.path.transmission_bounce as i32
        - (state.path.glossy_bounce > 0) as i32
        + 1;
    bounce > kg.data.integrator.ao_bounces
}

/* Random Number Sampling Utility Functions
 *
 * For each random number in each step of the path we must have a unique
 * dimension to avoid using the same sequence twice.
 *
 * For branches in the path we must be careful not to reuse the same number
 * in a sequence and offset accordingly. */

/// RNG State loaded onto stack.
#[derive(Clone, Copy, Debug, Default)]
pub struct RNGState {
    pub rng_pixel: u32,
    pub rng_offset: u32,
    pub sample: i32,
}

/// `path_state_rng_load` and `shadow_path_state_rng_load`.
#[inline(always)]
pub fn path_state_rng_load<State: IntegratorGenericState>(state: &State, rng_state: &mut RNGState) {
    state.path_state_rng_load(rng_state);
}

#[inline]
pub fn path_state_rng_scramble(rng_state: &mut RNGState, seed: i32) {
    /* To get an uncorrelated sequence of samples (e.g. for subsurface random walk), just change
     * the dimension offset since all implemented samplers can generate unlimited numbers of
     * dimensions anyway. The only thing to ensure is that the offset is divisible by 4. */
    rng_state.rng_offset = hash_hp_seeded_uint(rng_state.rng_offset, seed as u32) & !0x3;
}

/// `rng_state->rng_offset + dimension`
#[inline(always)]
fn dimension_at(rng_state: &RNGState, dimension: i32) -> i32 {
    rng_state.rng_offset.wrapping_add(dimension as u32) as i32
}

/// `rng_state->sample * num_branches + branch`
#[inline(always)]
fn sample_of_branch(rng_state: &RNGState, branch: i32, num_branches: i32) -> i32 {
    rng_state.sample.wrapping_mul(num_branches).wrapping_add(branch)
}

#[inline]
pub fn path_state_rng_1D(kg: &KernelGlobals, rng_state: &RNGState, dimension: i32) -> f32 {
    path_rng_1D(kg, rng_state.rng_pixel, rng_state.sample as u32, dimension_at(rng_state, dimension))
}

#[inline]
pub fn path_state_rng_2D(kg: &KernelGlobals, rng_state: &RNGState, dimension: i32) -> Float2 {
    path_rng_2D(kg, rng_state.rng_pixel, rng_state.sample, dimension_at(rng_state, dimension))
}

#[inline]
pub fn path_state_rng_3D(kg: &KernelGlobals, rng_state: &RNGState, dimension: i32) -> Float3 {
    path_rng_3D(kg, rng_state.rng_pixel, rng_state.sample, dimension_at(rng_state, dimension))
}

#[inline]
pub fn path_branched_rng_1D(
    kg: &KernelGlobals,
    rng_state: &RNGState,
    branch: i32,
    num_branches: i32,
    dimension: i32,
) -> f32 {
    let sample = sample_of_branch(rng_state, branch, num_branches);
    path_rng_1D(kg, rng_state.rng_pixel, sample as u32, dimension_at(rng_state, dimension))
}

#[inline]
pub fn path_branched_rng_2D(
    kg: &KernelGlobals,
    rng_state: &RNGState,
    branch: i32,
    num_branches: i32,
    dimension: i32,
) -> Float2 {
    let sample = sample_of_branch(rng_state, branch, num_branches);
    path_rng_2D(kg, rng_state.rng_pixel, sample, dimension_at(rng_state, dimension))
}

#[inline]
pub fn path_branched_rng_3D(
    kg: &KernelGlobals,
    rng_state: &RNGState,
    branch: i32,
    num_branches: i32,
    dimension: i32,
) -> Float3 {
    let sample = sample_of_branch(rng_state, branch, num_branches);
    path_rng_3D(kg, rng_state.rng_pixel, sample, dimension_at(rng_state, dimension))
}

/// Utility functions to get light termination value,
/// since it might not be needed in many cases.
#[inline]
pub fn path_state_rng_light_termination(kg: &KernelGlobals, state: &RNGState) -> f32 {
    if kg.data.integrator.light_inv_rr_threshold > 0.0 {
        return path_state_rng_1D(kg, state, PRNG_LIGHT_TERMINATE);
    }
    0.0
}

#[inline]
pub fn dispersion_throughput_weight(kg: &KernelGlobals, rand: f32) -> Spectrum {
    let mut prob = 0.0;
    let wavelength = sample_wavelength(rand, Some(&mut prob));
    wavelength_to_rgb_d65(kg, wavelength) / prob
}

#[inline]
pub fn update_path_throughput_for_dispersion(kg: &KernelGlobals, state: &mut IntegratorState, rand: f32) {
    let path_flag = state.path.flag;
    if (path_flag & PATH_RAY_SPECTRAL) != 0 {
        /* Throughput is already updated. */
        return;
    }

    /* Update throughput since the path is now monochromatic. */
    state.path.throughput *= dispersion_throughput_weight(kg, rand);
    state.path.flag |= PATH_RAY_SPECTRAL;
}
