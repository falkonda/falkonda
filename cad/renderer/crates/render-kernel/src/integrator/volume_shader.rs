/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/volume_shader.h`: volume shader evaluation and sampling. Path guiding is left out.

use render_math::*;

use crate::closure::volume::*;
use crate::features::*;
use crate::film::light_passes::*;
use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::primitive::primitive_volume_attribute;
use crate::geom::shader_data::shader_setup_object_transforms;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::integrator::volume_stack::volume_stack_read;
use crate::kernel_data_fetch;
use crate::svm::svm::svm_eval_nodes;
use crate::svm::types::{CLOSURE_IS_VOLUME_SCATTER, SHADER_TYPE_VOLUME};
use crate::types::*;

/* Merging */

#[inline]
pub fn volume_shader_merge_closures(sd: &mut ShaderData) {
    /* Merge identical closures to save closure space with stacked volumes. */
    let mut i = 0;
    while i < sd.num_closure {
        let sci = i as usize;
        i += 1;

        if !CLOSURE_IS_VOLUME_SCATTER(sd.closure[sci].type_) {
            continue;
        }

        let mut j = sci as i32 + 1;
        while j < sd.num_closure {
            let scj = j as usize;
            if !volume_phase_equal(&sd.closure[sci], &sd.closure[scj]) {
                j += 1;
                continue;
            }

            let (weight, sample_weight) = (sd.closure[scj].weight, sd.closure[scj].sample_weight);
            sd.closure[sci].weight += weight;
            sd.closure[sci].sample_weight += sample_weight;

            let size = sd.num_closure - (j + 1);
            for k in 0..size as usize {
                sd.closure[scj + k] = sd.closure[scj + k + 1];
            }

            sd.num_closure -= 1;
            debug_assert!(sd.num_closure >= 0);
        }
    }
}

#[inline]
pub fn volume_shader_copy_phases(phases: &mut ShaderVolumePhases, sd: &ShaderData) {
    phases.num_closure = 0;

    for i in 0..sd.num_closure as usize {
        let from_sc = &sd.closure[i];
        if CLOSURE_IS_VOLUME_SCATTER(from_sc.type_) {
            /* ShaderVolumeClosure is a subset of ShaderClosure, so this is fine for all volume scatter
             * closures. */
            phases.closure[phases.num_closure as usize] = ShaderVolumeClosure {
                weight: from_sc.weight,
                type_: from_sc.type_,
                sample_weight: from_sc.sample_weight,
                param: [from_sc.data[0], from_sc.data[1], from_sc.data[2]],
                ..Default::default()
            };
            phases.num_closure += 1;
            if phases.num_closure >= MAX_VOLUME_CLOSURE as i32 {
                break;
            }
        }
    }
}

/* Phase Evaluation & Sampling */

/// Randomly sample a volume phase function proportional to ShaderClosure.sample_weight. Returns its place in `phases`.
/* TODO: this isn't quite correct, we don't weight anisotropy properly depending on color channels,
 * even if this is perhaps not a common case */
#[inline]
pub fn volume_shader_phase_pick(phases: &ShaderVolumePhases, rand_phase: &mut Float2) -> usize {
    let mut sampled = 0;

    if phases.num_closure > 1 {
        /* Pick a phase closure based on sample weights. */
        /* For reservoir sampling, always accept the first in the stream. */
        let mut sum = phases.closure[0].sample_weight;

        for i in 1..phases.num_closure as usize {
            let sample_weight = phases.closure[i].sample_weight;
            sum += sample_weight;
            let thresh = sample_weight / sum;

            /* Rescale random number to reuse for volume phase direction sample. */
            if rand_phase.x < thresh {
                sampled = i;
                rand_phase.x /= thresh;
            } else {
                rand_phase.x = (rand_phase.x - thresh) / (1.0 - thresh);
            }
        }
    }

    sampled
}

/// `skip_svc`: the place of a closure that `result_eval`, `sum_pdf` and `sum_sample_weight` hold already.
#[inline]
fn _volume_shader_phase_eval_mis(
    sd: &ShaderData,
    phases: &ShaderVolumePhases,
    wo: Float3,
    skip_svc: Option<usize>,
    result_eval: &mut BsdfEval,
    mut sum_pdf: f32,
    mut sum_sample_weight: f32,
) -> f32 {
    for (i, svc) in phases.closure[..phases.num_closure as usize].iter().enumerate() {
        if skip_svc == Some(i) {
            continue;
        }

        let mut phase_pdf = 0.0;
        let eval = volume_phase_eval(sd, svc, wo, &mut phase_pdf);

        if phase_pdf != 0.0 {
            bsdf_eval_accum_value(result_eval, eval * svc.sample_weight);
            sum_pdf += phase_pdf * svc.sample_weight;
        }

        sum_sample_weight += svc.sample_weight;
    }

    bsdf_eval_mul(result_eval, 1.0 / sum_sample_weight);
    if sum_sample_weight > 0.0 { sum_pdf / sum_sample_weight } else { 0.0 }
}

pub fn volume_shader_phase_eval(
    sd: &ShaderData,
    phases: &ShaderVolumePhases,
    wo: Float3,
    phase_eval: &mut BsdfEval,
    light_shader_flags: u32,
) -> f32 {
    bsdf_eval_init_value(phase_eval, zero_spectrum());

    let mut pdf = _volume_shader_phase_eval_mis(sd, phases, wo, None, phase_eval, 0.0, 0.0);

    /* If the light does not use MIS, then it is only sampled via NEE, so the probability of hitting
     * the light using BSDF sampling is zero. */
    if (light_shader_flags & SHADER_USE_MIS as u32) == 0 {
        pdf = 0.0;
    }

    pdf
}

/// Sample direction for a picked phase function (`svc` is its place in `phases`), and return evaluation and PDF for all phase
/// functions combined using MIS.
#[allow(clippy::too_many_arguments)]
pub fn volume_shader_phase_sample(
    sd: &ShaderData,
    phases: &ShaderVolumePhases,
    svc: usize,
    rand_phase: Float2,
    phase_eval: &mut BsdfEval,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut f32,
) -> i32 {
    let closure = &phases.closure[svc];
    *sampled_roughness = 1.0 - fabsf(volume_phase_get_g(closure));
    let mut eval = zero_spectrum();

    *pdf = 0.0;
    let label = volume_phase_sample(sd, closure, rand_phase, &mut eval, wo, pdf);

    if *pdf != 0.0 {
        if phases.num_closure > 1 {
            let sample_weight = closure.sample_weight;
            bsdf_eval_init_value(phase_eval, eval * sample_weight);
            *pdf = _volume_shader_phase_eval_mis(
                sd,
                phases,
                *wo,
                Some(svc),
                phase_eval,
                *pdf * sample_weight,
                sample_weight,
            );
        } else {
            bsdf_eval_init_value(phase_eval, eval);
        }
    }

    label
}

/* Motion Blur */

#[inline]
fn volume_shader_motion_blur(kg: &KernelGlobals, sd: &mut ShaderData) {
    if (sd.object_flag & SD_OBJECT_HAS_VOLUME_MOTION) == 0 {
        return;
    }

    let v_desc = find_attribute(kg, sd, ATTR_STD_VOLUME_VELOCITY as u64);
    debug_assert!(is_attribute_found(&v_desc));

    let P = sd.P;
    let velocity_scale = kernel_data_fetch!(kg, objects, sd.object).mesh_volume().volume_velocity_scale;
    let time_offset = if kg.data.cam.motion_position == MOTION_POSITION_CENTER { 0.5 } else { 0.0 };
    let time = if kg.data.cam.motion_position == MOTION_POSITION_END {
        (1.0 - kg.data.cam.shuttertime) + sd.time
    } else {
        sd.time
    };

    /* Use a 1st order semi-lagrangian advection scheme to estimate what volume quantity
     * existed, or will exist, at the given time:
     *
     * `phi(x, T) = phi(x - (T - t) * u(x, T), t)`
     *
     * where
     *
     * x : position
     * T : super-sampled time (or ray time)
     * t : current time of the simulation (in rendering we assume this is center frame with
     * relative time = 0)
     * phi : the volume quantity
     * u : the velocity field
     *
     * But first we need to determine the velocity field `u(x, T)`, which we can estimate also
     * using semi-lagrangian advection.
     *
     * `u(x, T) = u(x - (T - t) * u(x, T), t)`
     *
     * This is the typical way to model self-advection in fluid dynamics, however, we do not
     * account for other forces affecting the velocity during simulation (pressure, buoyancy,
     * etc.): this gives a linear interpolation when fluid are mostly "curvy". For better
     * results, a higher order interpolation scheme can be used (at the cost of more lookups),
     * or an interpolation of the velocity fields for the previous and next frames could also
     * be used to estimate `u(x, T)` (which will cost more memory and lookups).
     *
     * References:
     * "Eulerian Motion Blur", Kim and Ko, 2007
     * "Production Volume Rendering", Wreninge et al., 2012
     */

    /* Always use linear interpolation for velocity. */
    let cubic_flag = sd.shader_flag & SD_VOLUME_CUBIC;
    sd.shader_flag &= !SD_VOLUME_CUBIC;

    /* Find velocity. */
    let mut velocity: Float3 = primitive_volume_attribute(kg, sd, v_desc, false);
    object_dir_transform(kg, sd, &mut velocity);

    /* Find advected P. */
    sd.P = P - (time - time_offset) * velocity_scale * velocity;

    /* Find advected velocity. */
    velocity = primitive_volume_attribute(kg, sd, v_desc, false);
    object_dir_transform(kg, sd, &mut velocity);

    /* Find advected P. */
    sd.P = P - (time - time_offset) * velocity_scale * velocity;

    /* Restore flag. */
    sd.shader_flag |= cubic_flag;
}

/* Volume Evaluation */

/// Evaluates the shader of one entry of the volume stack and adds it to `sd`. Returns false at the end of the stack.
#[inline]
pub fn volume_shader_eval_entry<const SHADOW: bool, const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &mut ShaderData,
    entry: &VolumeStack,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) -> bool {
    if entry.shader == SHADER_NONE {
        return false;
    }

    /* Setup shader-data from stack. It's mostly setup already in shader_setup_from_volume, this
     * switching should be quick. */
    sd.object = entry.object;
    sd.shader = entry.shader;

    sd.shader_flag = kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).flags;
    sd.object_flag &= !SD_OBJECT_FLAGS;

    if sd.object != OBJECT_NONE {
        sd.object_flag |= kernel_data_fetch!(kg, object_flag, sd.object);

        if SHADOW && (kernel_data_fetch!(kg, objects, sd.object).visibility & path_visibility) == 0 {
            /* If volume is invisible to shadow ray, the hit is not registered, but the volume is still
             * in the stack. Skip the volume in such cases. */
            /* NOTE: `SHADOW_CATCHER_PATH_VISIBILITY()` is omitted because `path_visibility` is just
             * `PATH_RAY_VISIBILITY_SHADOW` when evaluating shadows. */
            return true;
        }

        /* TODO: this is inefficient for motion blur, we should be caching matrices instead of
         * recomputing them each step. */
        shader_setup_object_transforms(kg, sd, sd.time);

        volume_shader_motion_blur(kg, sd);
    }

    /* Evaluate shader. */
    svm_eval_nodes::<NODE_FEATURE_MASK, SHADER_TYPE_VOLUME, State>(
        kg,
        state,
        sd,
        &mut [],
        path_visibility,
        path_flag,
    );

    true
}

#[inline]
pub fn volume_shader_eval<const SHADOW: bool, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &mut ShaderData,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    /* If path is being terminated, we are tracing a shadow ray or evaluating emission, then we don't
     * need to store closures. The emission, extinction and shadow shader data also do not have a
     * closure array to save GPU memory. */
    let max_closures = if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0
        || (path_flag & (PATH_RAY_TERMINATE | PATH_RAY_EMISSION | PATH_RAY_EXTINCTION)) != 0
    {
        0
    } else {
        kg.data.max_closures
    };

    /* reset closures once at the start, we will be accumulating the closures
     * for all volumes in the stack into a single array of closures */
    sd.num_closure = 0;
    sd.num_closure_left = max_closures as i32;
    sd.shader_flag = 0;
    sd.runtime_flag = SR_IS_VOLUME_SHADER_EVAL | (sd.runtime_flag & !SR_CLOSURE_FLAG);
    sd.object_flag = 0;

    for i in 0.. {
        let entry = volume_stack_read(state, i);
        if !volume_shader_eval_entry::<SHADOW, KERNEL_FEATURE_NODE_MASK_VOLUME, State>(
            kg,
            state,
            sd,
            &entry,
            path_visibility,
            path_flag,
        ) {
            /* Stack fully processed. */
            return;
        }

        /* Merge closures to avoid exceeding number of closures limit. */
        if !SHADOW && i > 0 {
            volume_shader_merge_closures(sd);
        }
    }
}
