/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/read.h`.
//!
//! Functions to retrieving render passes for display or output. Reading from
//! the raw render buffer and normalizing based on the number of samples,
//! computing alpha, compositing shadow catchers, etc.
//!
//! `film_get_pass_pixel_*` of the original, called through `device::film_convert_*`. `buffer` and `pixel` begin at the
//! pixel.

use render_math::*;

use crate::film::write::*;
use crate::types::*;

/* --------------------------------------------------------------------
 * Common utilities.
 */

/// The input buffer contains transparency = 1 - alpha, this converts it to
/// alpha. Also clamp since alpha might end up outside of 0..1 due to Russian
/// roulette.
#[inline(always)]
pub fn film_transparency_to_alpha(transparency: f32) -> f32 {
    saturatef(1.0 - transparency)
}

/// The part of the buffer that begins at a pass.
#[inline(always)]
fn at(buffer: &[f32], pass: i32) -> &[f32] {
    &buffer[pass as usize..]
}

/// Three numbers of a pass.
#[inline(always)]
fn read3(buffer: &[f32], pass: i32) -> Float3 {
    kernel_read_pass_float3(at(buffer, pass))
}

#[inline(always)]
fn put3(pixel: &mut [f32], f: Float3) {
    film_overwrite_pass_float3(pixel, f);
}

#[inline]
pub fn film_get_scale(kfilm_convert: &KernelFilmConvert, buffer: &[f32]) -> f32 {
    if kfilm_convert.pass_sample_count == PASS_UNUSED {
        return kfilm_convert.scale;
    }

    if kfilm_convert.pass_use_filter != 0 {
        let sample_count = at(buffer, kfilm_convert.pass_sample_count)[0].to_bits();
        return kfilm_convert.scale / sample_count as f32;
    }

    kfilm_convert.scale
}

#[inline]
pub fn film_get_scale_exposure(kfilm_convert: &KernelFilmConvert, buffer: &[f32]) -> f32 {
    if kfilm_convert.pass_sample_count == PASS_UNUSED {
        return kfilm_convert.scale_exposure;
    }

    let scale = film_get_scale(kfilm_convert, buffer);

    if kfilm_convert.pass_use_exposure != 0 {
        return scale * kfilm_convert.exposure;
    }

    scale
}

#[inline]
pub fn film_get_scale_and_scale_exposure(
    kfilm_convert: &KernelFilmConvert,
    buffer: &[f32],
    scale: &mut f32,
    scale_exposure: &mut f32,
) -> bool {
    if kfilm_convert.pass_sample_count == PASS_UNUSED {
        *scale = kfilm_convert.scale;
        *scale_exposure = kfilm_convert.scale_exposure;
        return true;
    }

    if kfilm_convert.pass_use_filter != 0 {
        let sample_count = at(buffer, kfilm_convert.pass_sample_count)[0].to_bits();
        if sample_count == 0 {
            *scale = 0.0;
            *scale_exposure = 0.0;
            return false;
        }

        *scale = kfilm_convert.scale / sample_count as f32;
    } else {
        *scale = kfilm_convert.scale;
    }

    if kfilm_convert.pass_use_exposure != 0 {
        *scale_exposure = *scale * kfilm_convert.exposure;
    } else {
        *scale_exposure = *scale;
    }

    true
}

/* --------------------------------------------------------------------
 * Float (scalar) passes.
 */

#[inline]
pub fn film_get_pass_pixel_depth(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale_exposure = film_get_scale_exposure(kfilm_convert, buffer);

    let f = at(buffer, kfilm_convert.pass_offset)[0];

    pixel[0] = if f == 0.0 { 1e10 } else { f * scale_exposure };
}

#[inline]
pub fn film_get_pass_pixel_mist(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale_exposure = film_get_scale_exposure(kfilm_convert, buffer);

    let f = at(buffer, kfilm_convert.pass_offset)[0];

    /* Note that we accumulate 1 - mist in the kernel to avoid having to
     * track the mist values in the integrator state. */
    pixel[0] = saturatef(1.0 - f * scale_exposure);
}

#[inline]
pub fn film_get_pass_pixel_sample_count(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    /* TODO(sergey): Consider normalizing into the [0..1] range, so that it is possible to see
     * meaningful value when adaptive sampler stopped rendering image way before the maximum
     * number of samples was reached (for examples when number of samples is set to 0 in
     * viewport). */

    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let f = at(buffer, kfilm_convert.pass_offset)[0];

    pixel[0] = f.to_bits() as f32 * kfilm_convert.scale;
}

#[inline]
pub fn film_get_pass_pixel_volume_majorant(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale_exposure = film_get_scale_exposure(kfilm_convert, buffer);

    let count = at(buffer, kfilm_convert.pass_divide)[0];
    let f = at(buffer, kfilm_convert.pass_offset)[0];

    pixel[0] = if count != 0.0 { expf(-(f * scale_exposure) / count) } else { 0.0 };
}

#[inline]
pub fn film_get_pass_pixel_rgbe(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let f = kernel_read_pass_rgbe(at(buffer, kfilm_convert.pass_offset));

    put3(pixel, f);
}

#[inline]
pub fn film_get_pass_pixel_float(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 1);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale_exposure = film_get_scale_exposure(kfilm_convert, buffer);

    let f = at(buffer, kfilm_convert.pass_offset)[0];

    pixel[0] = f * scale_exposure;
}

/* --------------------------------------------------------------------
 * Float 3 passes.
 */

/// Optional alpha channel.
#[inline(always)]
fn put_alpha(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    if kfilm_convert.num_components >= 4 {
        if kfilm_convert.pass_combined != PASS_UNUSED {
            let (mut scale, mut scale_exposure) = (0.0, 0.0);
            film_get_scale_and_scale_exposure(kfilm_convert, buffer, &mut scale, &mut scale_exposure);

            let alpha = at(buffer, kfilm_convert.pass_combined)[3] * scale;
            pixel[3] = film_transparency_to_alpha(alpha);
        } else {
            pixel[3] = 1.0;
        }
    }
}

#[inline]
pub fn film_get_pass_pixel_light_path(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 3);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    /* Read light pass. */
    let mut f = read3(buffer, kfilm_convert.pass_offset);

    /* Optionally add indirect light pass. */
    if kfilm_convert.pass_indirect != PASS_UNUSED {
        let f_indirect = read3(buffer, kfilm_convert.pass_indirect);
        f += f_indirect;
    }

    /* Optionally divide out color. */
    if kfilm_convert.pass_divide != PASS_UNUSED {
        let f_divide = read3(buffer, kfilm_convert.pass_divide);
        f = safe_divide_even_color(f, f_divide);

        /* Exposure only, sample scale cancels out. */
        f *= kfilm_convert.exposure;
    } else {
        /* Sample scale and exposure. */
        f *= film_get_scale_exposure(kfilm_convert, buffer);
    }

    put3(pixel, f);

    put_alpha(kfilm_convert, buffer, pixel);
}

#[inline]
pub fn film_get_pass_pixel_float3(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 3);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale_exposure = film_get_scale_exposure(kfilm_convert, buffer);

    let f = read3(buffer, kfilm_convert.pass_offset) * scale_exposure;

    put3(pixel, f);

    put_alpha(kfilm_convert, buffer, pixel);
}

/* --------------------------------------------------------------------
 * Float4 passes.
 */

#[inline]
pub fn film_get_pass_pixel_motion(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components == 4);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);
    debug_assert!(kfilm_convert.pass_motion_weight != PASS_UNUSED);

    let weight = at(buffer, kfilm_convert.pass_motion_weight)[0];
    let weight_inv = if weight > 0.0 { 1.0 / weight } else { 0.0 };

    let motion = kernel_read_pass_float4(at(buffer, kfilm_convert.pass_offset)) * weight_inv;

    pixel[0] = motion.x;
    pixel[1] = motion.y;
    pixel[2] = motion.z;
    pixel[3] = motion.w;
}

#[inline]
pub fn film_get_pass_pixel_cryptomatte(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components == 4);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let scale = film_get_scale(kfilm_convert, buffer);

    let f = kernel_read_pass_float4(at(buffer, kfilm_convert.pass_offset));

    /* x and z contain integer IDs, don't rescale them.
     * y and w contain matte weights, they get scaled. */
    pixel[0] = f.x;
    pixel[1] = f.y * scale;
    pixel[2] = f.z;
    pixel[3] = f.w * scale;
}

#[inline]
pub fn film_get_pass_pixel_float4(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components == 4);
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let (mut scale, mut scale_exposure) = (0.0, 0.0);
    film_get_scale_and_scale_exposure(kfilm_convert, buffer, &mut scale, &mut scale_exposure);

    let color = read3(buffer, kfilm_convert.pass_offset) * scale_exposure;
    let alpha = at(buffer, kfilm_convert.pass_offset)[3] * scale;

    put3(pixel, color);
    pixel[3] = alpha;
}

#[inline]
pub fn film_get_pass_pixel_combined(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components == 4);

    /* 3rd channel contains transparency = 1 - alpha for the combined pass. */

    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);

    let (mut scale, mut scale_exposure) = (0.0, 0.0);
    if !film_get_scale_and_scale_exposure(kfilm_convert, buffer, &mut scale, &mut scale_exposure) {
        pixel[..4].fill(0.0);
        return;
    }

    let color = read3(buffer, kfilm_convert.pass_offset) * scale_exposure;
    let alpha = at(buffer, kfilm_convert.pass_offset)[3] * scale;

    put3(pixel, color);
    pixel[3] = film_transparency_to_alpha(alpha);
}

/* --------------------------------------------------------------------
 * Shadow catcher.
 */

#[inline]
pub fn film_calculate_shadow_catcher_denoised(kfilm_convert: &KernelFilmConvert, buffer: &[f32]) -> Float3 {
    debug_assert!(kfilm_convert.pass_shadow_catcher != PASS_UNUSED);

    let (mut scale, mut scale_exposure) = (0.0, 0.0);
    film_get_scale_and_scale_exposure(kfilm_convert, buffer, &mut scale, &mut scale_exposure);

    read3(buffer, kfilm_convert.pass_shadow_catcher) * scale_exposure
}

#[inline]
pub fn safe_divide_shadow_catcher(a: Float3, b: Float3) -> Float3 {
    let x = if b.x != 0.0 { a.x / b.x } else { 1.0 };
    let y = if b.y != 0.0 { a.y / b.y } else { 1.0 };
    let z = if b.z != 0.0 { a.z / b.z } else { 1.0 };

    make_float3(x, y, z)
}

#[inline]
pub fn film_calculate_shadow_catcher(kfilm_convert: &KernelFilmConvert, buffer: &[f32]) -> Float3 {
    /* For the shadow catcher pass we divide combined pass by the shadow catcher.
     * Note that denoised shadow catcher pass contains value which only needs ot be scaled (but not
     * to be calculated as division). */

    if kfilm_convert.is_denoised != 0 {
        return film_calculate_shadow_catcher_denoised(kfilm_convert, buffer);
    }

    debug_assert!(kfilm_convert.pass_shadow_catcher_sample_count != PASS_UNUSED);

    /* If there is no shadow catcher object in this pixel, there is no modification of the light
     * needed, so return one. */
    let num_samples = at(buffer, kfilm_convert.pass_shadow_catcher_sample_count)[0];
    if num_samples == 0.0 {
        return one_float3();
    }

    debug_assert!(kfilm_convert.pass_shadow_catcher != PASS_UNUSED);

    /* NOTE: It is possible that the Shadow Catcher pass is requested as an output without actual
     * shadow catcher objects in the scene. In this case there will be no auxiliary passes required
     * for the decision (to save up memory). So delay the asserts to this point so that the number of
     * samples check handles such configuration. */
    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);
    debug_assert!(kfilm_convert.pass_combined != PASS_UNUSED);
    debug_assert!(kfilm_convert.pass_shadow_catcher_matte != PASS_UNUSED);

    /* No scaling needed. The integration works in way that number of samples in the combined and
     * shadow catcher passes are the same, and exposure is canceled during the division. */
    let color_catcher = read3(buffer, kfilm_convert.pass_shadow_catcher);
    let color_combined = read3(buffer, kfilm_convert.pass_combined);
    let color_matte = read3(buffer, kfilm_convert.pass_shadow_catcher_matte);

    /* Need to ignore contribution of the matte object when doing division (otherwise there will be
     * artifacts caused by anti-aliasing). Since combined pass is used for adaptive sampling and need
     * to contain matte objects, we subtract matte objects contribution here. This is the same as if
     * the matte objects were not accumulated to the combined pass. */
    let combined_no_matte = color_combined - color_matte;

    let shadow_catcher = safe_divide_shadow_catcher(combined_no_matte, color_catcher);

    let scale = film_get_scale(kfilm_convert, buffer);
    let transparency = at(buffer, kfilm_convert.pass_combined)[3] * scale;
    let alpha = film_transparency_to_alpha(transparency);

    /* Alpha-over on white using transparency of the combined pass. This allows to eliminate
     * artifacts which are happening on an edge of a shadow catcher when using transparent film.
     * Note that we treat shadow catcher as straight alpha here because alpha got canceled out
     * during the division. */
    (1.0 - alpha) * one_float3() + alpha * shadow_catcher
}

#[inline]
pub fn film_calculate_shadow_catcher_matte_with_shadow(kfilm_convert: &KernelFilmConvert, buffer: &[f32]) -> Float4 {
    /* The approximation of the shadow is 1 - average(shadow_catcher_pass). A better approximation
     * is possible.
     *
     * The matte is alpha-overed onto the shadow (which is kind of alpha-overing shadow onto footage,
     * and then alpha-overing synthetic objects on top). */

    debug_assert!(kfilm_convert.pass_offset != PASS_UNUSED);
    debug_assert!(kfilm_convert.pass_shadow_catcher != PASS_UNUSED);
    debug_assert!(kfilm_convert.pass_shadow_catcher_matte != PASS_UNUSED);

    let (mut scale, mut scale_exposure) = (0.0, 0.0);
    if !film_get_scale_and_scale_exposure(kfilm_convert, buffer, &mut scale, &mut scale_exposure) {
        return zero_float4();
    }

    let shadow_catcher = film_calculate_shadow_catcher(kfilm_convert, buffer);
    let color_matte = read3(buffer, kfilm_convert.pass_shadow_catcher_matte) * scale_exposure;

    let transparency = at(buffer, kfilm_convert.pass_shadow_catcher_matte)[3] * scale;
    let alpha = saturatef(1.0 - transparency);

    let alpha_matte = (1.0 - alpha) * (1.0 - saturatef(average(shadow_catcher))) + alpha;

    if kfilm_convert.use_approximate_shadow_catcher_background != 0 {
        debug_assert!(kfilm_convert.pass_background != PASS_UNUSED);

        let color_background = read3(buffer, kfilm_convert.pass_background) * scale_exposure;
        let alpha_over = color_matte + color_background * (1.0 - alpha_matte);
        return make_float4_3(alpha_over, 1.0);
    }

    make_float4_3(color_matte, alpha_matte)
}

#[inline]
pub fn film_get_pass_pixel_shadow_catcher(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    debug_assert!(kfilm_convert.num_components >= 3);

    let pixel_value = film_calculate_shadow_catcher(kfilm_convert, buffer);

    put3(pixel, pixel_value);
}

#[inline]
pub fn film_get_pass_pixel_shadow_catcher_matte_with_shadow(
    kfilm_convert: &KernelFilmConvert,
    buffer: &[f32],
    pixel: &mut [f32],
) {
    debug_assert!(kfilm_convert.num_components == 3 || kfilm_convert.num_components == 4);

    let pixel_value = film_calculate_shadow_catcher_matte_with_shadow(kfilm_convert, buffer);

    pixel[0] = pixel_value.x;
    pixel[1] = pixel_value.y;
    pixel[2] = pixel_value.z;
    if kfilm_convert.num_components == 4 {
        pixel[3] = pixel_value.w;
    }
}

/* --------------------------------------------------------------------
 * Compositing and overlays.
 */

#[inline]
pub fn film_apply_pass_pixel_overlays_rgba(kfilm_convert: &KernelFilmConvert, buffer: &[f32], pixel: &mut [f32]) {
    if kfilm_convert.show_active_pixels != 0
        && kfilm_convert.pass_adaptive_aux_buffer != PASS_UNUSED
        && at(buffer, kfilm_convert.pass_adaptive_aux_buffer)[3] == 0.0
    {
        let active_rgb = make_float3(1.0, 0.0, 0.0);
        let mix_rgb = interp(make_float3(pixel[0], pixel[1], pixel[2]), active_rgb, 0.5);
        put3(pixel, mix_rgb);
    }
}
