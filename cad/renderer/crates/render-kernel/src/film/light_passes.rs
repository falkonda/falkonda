/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/light_passes.h`.
//!
//! `buffer` begins at the pixel, `render_buffer` is the whole buffer.

use render_math::*;

use crate::features::*;
use crate::film::write::*;
use crate::globals::KernelGlobals;
use crate::integrator::shadow_catcher::*;
use crate::integrator::state::*;
use crate::sample::pattern::sample_is_class_A;
use crate::svm::types::*;
use crate::types::*;
use crate::util::colorspace::spectrum_to_rgb;

/* --------------------------------------------------------------------
 * BSDF Evaluation
 *
 * BSDF evaluation result, split between diffuse and glossy. This is used to
 * accumulate render passes separately. Note that reflection, transmission
 * and volume scattering are written to different render passes, but we assume
 * that only one of those can happen at a bounce, and so do not need to accumulate
 * them separately. */

/// `bsdf_eval_init(eval, sc, wo, value)`
#[inline]
pub fn bsdf_eval_init(eval: &mut BsdfEval, sc: &ShaderClosure, wo: Float3, value: Spectrum) {
    eval.diffuse = zero_spectrum();
    eval.glossy = zero_spectrum();

    if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) {
        eval.diffuse = value;
    } else if CLOSURE_IS_BSDF_GLOSSY(sc.type_) {
        eval.glossy = value;
    } else if CLOSURE_IS_GLASS(sc.type_) {
        /* Glass can count as glossy or transmission, depending on which side we end up on. */
        if dot(sc.N, wo) > 0.0 {
            eval.glossy = value;
        }
    }

    eval.sum = value;
}

/// `bsdf_eval_init(eval, value)`
#[inline]
pub fn bsdf_eval_init_value(eval: &mut BsdfEval, value: Spectrum) {
    eval.diffuse = zero_spectrum();
    eval.glossy = zero_spectrum();
    eval.sum = value;
}

/// `bsdf_eval_accum(eval, sc, wo, value)`
#[inline]
pub fn bsdf_eval_accum(eval: &mut BsdfEval, sc: &ShaderClosure, wo: Float3, value: Spectrum) {
    if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) {
        eval.diffuse += value;
    } else if CLOSURE_IS_BSDF_GLOSSY(sc.type_) {
        eval.glossy += value;
    } else if CLOSURE_IS_GLASS(sc.type_) {
        if dot(sc.N, wo) > 0.0 {
            eval.glossy += value;
        }
    }

    eval.sum += value;
}

/// `bsdf_eval_accum(eval, value)`
#[inline]
pub fn bsdf_eval_accum_value(eval: &mut BsdfEval, value: Spectrum) {
    eval.sum += value;
}

#[inline]
pub fn bsdf_eval_is_zero(eval: &BsdfEval) -> bool {
    is_zero(eval.sum)
}

/// `value` is an `f32` or a `Spectrum`.
#[inline]
pub fn bsdf_eval_mul<T: Copy>(eval: &mut BsdfEval, value: T)
where
    Spectrum: core::ops::Mul<T, Output = Spectrum>,
{
    eval.diffuse = eval.diffuse * value;
    eval.glossy = eval.glossy * value;
    eval.sum = eval.sum * value;
}

#[inline]
pub fn bsdf_eval_sum(eval: &BsdfEval) -> Spectrum {
    eval.sum
}

#[inline]
pub fn bsdf_eval_pass_diffuse_weight(eval: &BsdfEval) -> Spectrum {
    /* Ratio of diffuse weight to recover proportions for writing to render pass.
     * We assume reflection, transmission and volume scatter to be exclusive. */
    safe_divide(eval.diffuse, eval.sum)
}

#[inline]
pub fn bsdf_eval_pass_glossy_weight(eval: &BsdfEval) -> Spectrum {
    /* Ratio of glossy weight to recover proportions for writing to render pass.
     * We assume reflection, transmission and volume scatter to be exclusive. */
    safe_divide(eval.glossy, eval.sum)
}

/* --------------------------------------------------------------------
 * Clamping
 *
 * Clamping is done on a per-contribution basis so that we can write directly
 * to render buffers instead of using per-thread memory, and to avoid the
 * impact of clamping on other contributions. */

#[inline(always)]
pub fn film_clamp_light(kg: &KernelGlobals, L: &mut Spectrum, bounce: i32) {
    /* Make sure all components are finite, allowing the contribution to be usable by adaptive
     * sampling convergence check, but also to make it so render result never causes issues with
     * post-processing. */
    *L = ensure_finite(*L);

    let limit = if bounce > 0 {
        kg.data.integrator.sample_clamp_indirect
    } else {
        kg.data.integrator.sample_clamp_direct
    };
    let sum = reduce_add(fabs(*L));
    if sum > limit {
        *L *= limit / sum;
    }
}

/* --------------------------------------------------------------------
 * Adaptive sampling.
 */

/// Counts the sample, returns the number of the sample to take. The count is a `u32` kept as the bits of an `f32`.
#[inline]
pub fn film_write_sample(
    kg: &KernelGlobals,
    state: &IntegratorState,
    render_buffer: &mut [f32],
    sample: i32,
    sample_offset: i32,
) -> i32 {
    if kg.data.film.pass_sample_count == PASS_UNUSED {
        return sample;
    }

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    let count = &mut buffer[kg.data.film.pass_sample_count as usize];
    let before = count.to_bits();
    *count = f32::from_bits(before.wrapping_add(1));
    (before as i32).wrapping_add(sample_offset)
}

pub fn film_write_adaptive_buffer(kg: &KernelGlobals, sample: i32, contribution: Spectrum, buffer: &mut [f32]) {
    /* Adaptive Sampling. Fill the additional buffer with only one half of the samples and
     * calculate our stopping criteria. This is the heuristic from "A hierarchical automatic
     * stopping condition for Monte Carlo global illumination" except that here it is applied
     * per pixel and not in hierarchical tiles. */

    if kg.data.film.pass_adaptive_aux_buffer == PASS_UNUSED {
        return;
    }

    if sample_is_class_A(kg.data.integrator.sampling_pattern as i32, sample) {
        let contribution_rgb = spectrum_to_rgb(contribution);

        film_write_pass_float4(
            &mut buffer[kg.data.film.pass_adaptive_aux_buffer as usize..],
            make_float4(contribution_rgb.x * 2.0, contribution_rgb.y * 2.0, contribution_rgb.z * 2.0, 0.0),
        );
    }
}

/// Write the volume and surface contribution for volume scattering probability guiding.
#[inline]
pub fn film_write_volume_scattering_guiding_pass(
    kg: &KernelGlobals,
    buffer: &mut [f32],
    path_visibility: PathRayVisibility,
    path_flag: u32,
    contribution: Spectrum,
) {
    let mut pass_offset = PASS_UNUSED;
    if (path_flag & PATH_RAY_VOLUME_PRIMARY_TRANSMIT) != 0 {
        pass_offset = kg.data.film.pass_volume_transmit;
    } else if (path_visibility & PATH_RAY_VISIBILITY_VOLUME_SCATTER) != 0 {
        pass_offset = kg.data.film.pass_volume_scatter;
    }

    if pass_offset != PASS_UNUSED {
        film_write_pass_spectrum(&mut buffer[pass_offset as usize..], contribution);
    }
}

/* --------------------------------------------------------------------
 * Shadow catcher.
 */

/// Accumulate contribution to the Shadow Catcher pass.
///
/// Returns truth if the contribution is fully handled here and is not to be added to the other
/// passes (like combined, adaptive sampling).
pub fn film_write_shadow_catcher(
    kg: &KernelGlobals,
    path_flag: u32,
    contribution: Spectrum,
    buffer: &mut [f32],
) -> bool {
    if kg.data.integrator.has_shadow_catcher == 0 {
        return false;
    }

    debug_assert!(kg.data.film.pass_shadow_catcher != PASS_UNUSED);
    debug_assert!(kg.data.film.pass_shadow_catcher_matte != PASS_UNUSED);

    /* Matte pass. */
    if kernel_shadow_catcher_is_matte_path(path_flag) {
        film_write_pass_spectrum(&mut buffer[kg.data.film.pass_shadow_catcher_matte as usize..], contribution);
        /* NOTE: Accumulate the combined pass and to the samples count pass, so that the adaptive
         * sampling is based on how noisy the combined pass is as if there were no catchers in the
         * scene. */
    }

    /* Shadow catcher pass. */
    if kernel_shadow_catcher_is_object_pass(path_flag) {
        film_write_pass_spectrum(&mut buffer[kg.data.film.pass_shadow_catcher as usize..], contribution);
        return true;
    }

    false
}

pub fn film_write_shadow_catcher_transparent(
    kg: &KernelGlobals,
    path_flag: u32,
    contribution: Spectrum,
    transparent: f32,
    buffer: &mut [f32],
) -> bool {
    if kg.data.integrator.has_shadow_catcher == 0 {
        return false;
    }

    debug_assert!(kg.data.film.pass_shadow_catcher != PASS_UNUSED);
    debug_assert!(kg.data.film.pass_shadow_catcher_matte != PASS_UNUSED);

    if (path_flag & PATH_RAY_SHADOW_CATCHER_BACKGROUND) != 0 {
        return true;
    }

    /* Matte pass. */
    if kernel_shadow_catcher_is_matte_path(path_flag) {
        let contribution_rgb = spectrum_to_rgb(contribution);

        film_write_pass_float4(
            &mut buffer[kg.data.film.pass_shadow_catcher_matte as usize..],
            make_float4_3(contribution_rgb, transparent),
        );
        /* NOTE: Accumulate the combined pass and to the samples count pass, so that the adaptive
         * sampling is based on how noisy the combined pass is as if there were no catchers in the
         * scene. */
    }

    /* Shadow catcher pass. */
    if kernel_shadow_catcher_is_object_pass(path_flag) {
        /* NOTE: The transparency of the shadow catcher pass is ignored. It is not needed for the
         * calculation and the alpha channel of the pass contains numbers of samples contributed to a
         * pixel of the pass. */
        film_write_pass_spectrum(&mut buffer[kg.data.film.pass_shadow_catcher as usize..], contribution);
        return true;
    }

    false
}

pub fn film_write_shadow_catcher_transparent_only(
    kg: &KernelGlobals,
    path_flag: u32,
    transparent: f32,
    buffer: &mut [f32],
) {
    if kg.data.integrator.has_shadow_catcher == 0 {
        return;
    }

    debug_assert!(kg.data.film.pass_shadow_catcher_matte != PASS_UNUSED);

    /* Matte pass. */
    if kernel_shadow_catcher_is_matte_path(path_flag) {
        film_write_pass_float(&mut buffer[(kg.data.film.pass_shadow_catcher_matte + 3) as usize..], transparent);
    }
}

/// Write shadow catcher passes on a bounce from the shadow catcher object.
#[inline(always)]
pub fn film_write_shadow_catcher_bounce_data(kg: &KernelGlobals, state: &IntegratorState, render_buffer: &mut [f32]) {
    debug_assert!(kg.data.film.pass_shadow_catcher_sample_count != PASS_UNUSED);
    debug_assert!(kg.data.film.pass_shadow_catcher_matte != PASS_UNUSED);

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    /* Count sample for the shadow catcher object. */
    film_write_pass_float(&mut buffer[kg.data.film.pass_shadow_catcher_sample_count as usize..], 1.0);

    /* Since the split is done, the sample does not contribute to the matte, so accumulate it as
     * transparency to the matte. */
    let throughput: Spectrum = state.path.throughput.into();
    film_write_pass_float(
        &mut buffer[(kg.data.film.pass_shadow_catcher_matte + 3) as usize..],
        average(throughput),
    );
}

/* --------------------------------------------------------------------
 * Render passes.
 */

/// Write combined pass.
#[inline]
pub fn film_write_combined_pass(
    kg: &KernelGlobals,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    sample: i32,
    contribution: Spectrum,
    buffer: &mut [f32],
) {
    if film_write_shadow_catcher(kg, path_flag, contribution, buffer) {
        return;
    }

    if (kg.data.film.light_pass_flag & PASSMASK(PASS_COMBINED)) != 0 {
        film_write_pass_spectrum(&mut buffer[kg.data.film.pass_combined as usize..], contribution);
    }

    film_write_adaptive_buffer(kg, sample, contribution, buffer);
    film_write_volume_scattering_guiding_pass(kg, buffer, path_visibility, path_flag, contribution);
}

/// Write combined pass with transparency.
#[inline]
pub fn film_write_combined_transparent_pass(
    kg: &KernelGlobals,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    sample: i32,
    contribution: Spectrum,
    transparent: f32,
    buffer: &mut [f32],
) {
    if film_write_shadow_catcher_transparent(kg, path_flag, contribution, transparent, buffer) {
        return;
    }

    if (kg.data.film.light_pass_flag & PASSMASK(PASS_COMBINED)) != 0 {
        let contribution_rgb = spectrum_to_rgb(contribution);

        film_write_pass_float4(
            &mut buffer[kg.data.film.pass_combined as usize..],
            make_float4_3(contribution_rgb, transparent),
        );
    }

    film_write_adaptive_buffer(kg, sample, contribution, buffer);
    film_write_volume_scattering_guiding_pass(kg, buffer, path_visibility, path_flag, contribution);
}

/// Write background or emission to appropriate pass.
#[inline]
pub fn film_write_emission_or_background_pass(
    kg: &KernelGlobals,
    state: &IntegratorState,
    mut contribution: Spectrum,
    buffer: &mut [f32],
    pass: i32,
    lightgroup: i32,
) {
    if (kg.data.film.light_pass_flag & PASS_ANY) == 0 {
        return;
    }

    let path_flag = state.path.flag;
    let mut pass_offset = PASS_UNUSED;

    /* Denoising albedo. */
    if (path_flag & PATH_RAY_DENOISING_FEATURES) != 0 && kg.data.film.pass_denoising_albedo != PASS_UNUSED {
        let denoising_feature_throughput: Spectrum = state.path.denoising_feature_throughput.into();
        let denoising_albedo = denoising_feature_throughput * contribution;
        film_write_pass_spectrum(&mut buffer[kg.data.film.pass_denoising_albedo as usize..], denoising_albedo);
    }

    let is_shadowcatcher = (path_flag & PATH_RAY_SHADOW_CATCHER_HIT) != 0;
    if !is_shadowcatcher && lightgroup != LIGHTGROUP_NONE && kg.data.film.pass_lightgroup != PASS_UNUSED {
        film_write_pass_spectrum(
            &mut buffer[(kg.data.film.pass_lightgroup + 3 * lightgroup) as usize..],
            contribution,
        );
    }

    if (path_flag & PATH_RAY_ANY_PASS) == 0 {
        /* Directly visible, write to emission or background pass. */
        pass_offset = pass;
    } else if is_shadowcatcher {
        /* Don't write any light passes for shadow catcher, for easier
         * compositing back together of the combined pass. */
        return;
    } else if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 {
        if (path_flag & PATH_RAY_SURFACE_PASS) != 0 {
            /* Indirectly visible through reflection. */
            let diffuse_weight: Spectrum = state.path.pass_diffuse_weight.into();
            let glossy_weight: Spectrum = state.path.pass_glossy_weight.into();

            /* Glossy */
            let glossy_pass_offset = if state.path.bounce == 1 {
                kg.data.film.pass_glossy_direct
            } else {
                kg.data.film.pass_glossy_indirect
            };
            if glossy_pass_offset != PASS_UNUSED {
                film_write_pass_spectrum(&mut buffer[glossy_pass_offset as usize..], glossy_weight * contribution);
            }

            /* Transmission */
            let transmission_pass_offset = if state.path.bounce == 1 {
                kg.data.film.pass_transmission_direct
            } else {
                kg.data.film.pass_transmission_indirect
            };

            if transmission_pass_offset != PASS_UNUSED {
                /* Transmission is what remains if not diffuse and glossy, not stored explicitly to save
                 * GPU memory. */
                let transmission_weight = one_spectrum() - diffuse_weight - glossy_weight;
                film_write_pass_spectrum(
                    &mut buffer[transmission_pass_offset as usize..],
                    transmission_weight * contribution,
                );
            }

            /* Reconstruct diffuse subset of throughput. */
            pass_offset = if state.path.bounce == 1 {
                kg.data.film.pass_diffuse_direct
            } else {
                kg.data.film.pass_diffuse_indirect
            };
            if pass_offset != PASS_UNUSED {
                contribution *= diffuse_weight;
            }
        } else if (path_flag & PATH_RAY_VOLUME_PASS) != 0 {
            /* Indirectly visible through volume. */
            pass_offset = if state.path.bounce == 1 {
                kg.data.film.pass_volume_direct
            } else {
                kg.data.film.pass_volume_indirect
            };
        }
    }

    /* Single write call for GPU coherence. */
    if pass_offset != PASS_UNUSED {
        film_write_pass_spectrum(&mut buffer[pass_offset as usize..], contribution);
    }
}

/// Write light contribution to render buffer.
pub fn film_write_direct_light(kg: &KernelGlobals, state: &IntegratorShadowState, render_buffer: &mut [f32]) {
    /* The throughput for shadow paths already contains the light shader evaluation. */
    let mut contribution: Spectrum = state.shadow_path.throughput.into();
    film_clamp_light(kg, &mut contribution, state.shadow_path.bounce as i32);

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    let path_visibility = state.shadow_path.visibility as PathRayVisibility;
    let path_flag = state.shadow_path.flag;
    let sample = state.shadow_path.sample as i32;

    /* Ambient occlusion. */
    if (path_flag & PATH_RAY_SHADOW_FOR_AO) != 0 {
        if (kg.data.kernel_features & KERNEL_FEATURE_AO_PASS) != 0
            && (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0
        {
            film_write_pass_spectrum(&mut buffer[kg.data.film.pass_ao as usize..], contribution);
        }
        if (kg.data.kernel_features & KERNEL_FEATURE_AO_ADDITIVE) != 0 {
            let ao_weight: Spectrum = state.shadow_path.unshadowed_throughput.into();
            film_write_combined_pass(kg, path_visibility, path_flag, sample, contribution * ao_weight, buffer);
        }
        return;
    }

    /* Direct light shadow. */
    film_write_combined_pass(kg, path_visibility, path_flag, sample, contribution, buffer);

    if (kg.data.film.light_pass_flag & PASS_ANY) != 0 {
        /* Don't write any light passes for shadow catcher, for easier
         * compositing back together of the combined pass. */
        if (path_flag & PATH_RAY_SHADOW_CATCHER_HIT) != 0 {
            return;
        }

        /* Write lightgroup pass. LIGHTGROUP_NONE is ~0 so decode from unsigned to signed */
        let lightgroup = state.shadow_path.lightgroup as i32 - 1;
        if lightgroup != LIGHTGROUP_NONE && kg.data.film.pass_lightgroup != PASS_UNUSED {
            film_write_pass_spectrum(
                &mut buffer[(kg.data.film.pass_lightgroup + 3 * lightgroup) as usize..],
                contribution,
            );
        }

        if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 {
            let mut pass_offset = PASS_UNUSED;

            if (path_flag & PATH_RAY_SURFACE_PASS) != 0 {
                /* Indirectly visible through reflection. */
                let diffuse_weight: Spectrum = state.shadow_path.pass_diffuse_weight.into();
                let glossy_weight: Spectrum = state.shadow_path.pass_glossy_weight.into();

                /* Glossy */
                let glossy_pass_offset = if state.shadow_path.bounce == 0 {
                    kg.data.film.pass_glossy_direct
                } else {
                    kg.data.film.pass_glossy_indirect
                };
                if glossy_pass_offset != PASS_UNUSED {
                    film_write_pass_spectrum(&mut buffer[glossy_pass_offset as usize..], glossy_weight * contribution);
                }

                /* Transmission */
                let transmission_pass_offset = if state.shadow_path.bounce == 0 {
                    kg.data.film.pass_transmission_direct
                } else {
                    kg.data.film.pass_transmission_indirect
                };

                if transmission_pass_offset != PASS_UNUSED {
                    /* Transmission is what remains if not diffuse and glossy, not stored explicitly to save
                     * GPU memory. */
                    let transmission_weight = one_spectrum() - diffuse_weight - glossy_weight;
                    film_write_pass_spectrum(
                        &mut buffer[transmission_pass_offset as usize..],
                        transmission_weight * contribution,
                    );
                }

                /* Reconstruct diffuse subset of throughput. */
                pass_offset = if state.shadow_path.bounce == 0 {
                    kg.data.film.pass_diffuse_direct
                } else {
                    kg.data.film.pass_diffuse_indirect
                };
                if pass_offset != PASS_UNUSED {
                    contribution *= diffuse_weight;
                }
            } else if (path_flag & PATH_RAY_VOLUME_PASS) != 0 {
                /* Indirectly visible through volume. */
                pass_offset = if state.shadow_path.bounce == 0 {
                    kg.data.film.pass_volume_direct
                } else {
                    kg.data.film.pass_volume_indirect
                };
            }

            /* Single write call for GPU coherence. */
            if pass_offset != PASS_UNUSED {
                film_write_pass_spectrum(&mut buffer[pass_offset as usize..], contribution);
            }
        }
    }
}

/// Write transparency to render buffer.
///
/// Note that we accumulate transparency = 1 - alpha in the render buffer.
/// Otherwise we'd have to write alpha on path termination, which happens
/// in many places.
#[inline]
pub fn film_write_transparent(kg: &KernelGlobals, path_flag: u32, transparent: f32, buffer: &mut [f32]) {
    if (kg.data.film.light_pass_flag & PASSMASK(PASS_COMBINED)) != 0 {
        film_write_pass_float(&mut buffer[(kg.data.film.pass_combined + 3) as usize..], transparent);
    }

    film_write_shadow_catcher_transparent_only(kg, path_flag, transparent, buffer);

    if (path_flag & PATH_RAY_VOLUME_PRIMARY_TRANSMIT) != 0 {
        debug_assert!(kg.data.film.pass_volume_transmit != PASS_UNUSED);
        film_write_pass_spectrum(
            &mut buffer[kg.data.film.pass_volume_transmit as usize..],
            make_spectrum(transparent),
        );
    }
}

/// Write holdout to render buffer.
#[inline]
pub fn film_write_holdout(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_flag: u32,
    transparent: f32,
    render_buffer: &mut [f32],
) {
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
    film_write_transparent(kg, path_flag, transparent, buffer);
}

/// Write background contribution to render buffer.
///
/// Includes transparency, matching film_write_transparent.
#[inline]
pub fn film_write_background(
    kg: &KernelGlobals,
    state: &IntegratorState,
    L: Spectrum,
    transparent: f32,
    is_transparent_background_ray: bool,
    render_buffer: &mut [f32],
) {
    let mut contribution = Spectrum::from(state.path.throughput) * L;
    film_clamp_light(kg, &mut contribution, state.path.bounce as i32 - 1);

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    if is_transparent_background_ray {
        film_write_transparent(kg, path_flag, transparent, buffer);
    } else {
        let sample = state.path.sample as i32;
        film_write_combined_transparent_pass(
            kg,
            path_visibility,
            path_flag,
            sample,
            contribution,
            transparent,
            buffer,
        );
    }
    film_write_emission_or_background_pass(
        kg,
        state,
        contribution,
        buffer,
        kg.data.film.pass_background,
        kg.data.background.lightgroup,
    );
}

/// What the two functions below have in common.
#[inline]
fn film_write_emission(
    kg: &KernelGlobals,
    state: &IntegratorState,
    mut contribution: Spectrum,
    render_buffer: &mut [f32],
    lightgroup: i32,
) {
    film_clamp_light(kg, &mut contribution, state.path.bounce as i32 - 1);

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;
    let sample = state.path.sample as i32;

    film_write_combined_pass(kg, path_visibility, path_flag, sample, contribution, buffer);
    film_write_emission_or_background_pass(kg, state, contribution, buffer, kg.data.film.pass_emission, lightgroup);
}

/// Write emission to render buffer.
#[inline]
pub fn film_write_volume_emission(
    kg: &KernelGlobals,
    state: &IntegratorState,
    L: Spectrum,
    render_buffer: &mut [f32],
    lightgroup: i32,
) {
    film_write_emission(kg, state, L, render_buffer, lightgroup);
}

#[inline]
pub fn film_write_surface_emission(
    kg: &KernelGlobals,
    state: &IntegratorState,
    L: Spectrum,
    mis_weight: f32,
    render_buffer: &mut [f32],
    lightgroup: i32,
) {
    film_write_emission(kg, state, Spectrum::from(state.path.throughput) * L * mis_weight, render_buffer, lightgroup);
}
