/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/device/cpu/kernel_arch_impl.h`.
//!
//! What the host calls. Most entry points of the original only pass their arguments on, so the host uses these functions
//! directly: `integrator_init_from_camera`, `integrator_megakernel`, `kernel_displace_evaluate`,
//! `kernel_background_evaluate`, `kernel_volume_density_evaluate`, `film_adaptive_sampling_*`, `film_cryptomatte_post`,
//! `volume_guiding_filter_x`, `volume_guiding_filter_y`. The conversion of passes to pixels is written here.

use render_math::*;

use crate::film::read::*;
use crate::types::*;

/* Pass accessors. */

/// `film_convert_NAME`: `width` pixels of the pass as numbers, `pixel_stride` apart in `pixel`.
/// `film_convert_half_rgba_NAME`: the same as half floats for the screen, with the overlays of the pass drawn over it.
macro_rules! film_convert {
    ($($name:ident $half_rgba:ident $get:ident $is_float:literal;)+) => {$(
        pub fn $name(
            kfilm_convert: &KernelFilmConvert,
            buffer: &[f32],
            pixel: &mut [f32],
            width: i32,
            buffer_stride: i32,
            pixel_stride: i32,
        ) {
            for i in 0..width as usize {
                $get(kfilm_convert, &buffer[i * buffer_stride as usize..], &mut pixel[i * pixel_stride as usize..]);
            }
        }

        pub fn $half_rgba(
            kfilm_convert: &KernelFilmConvert,
            buffer: &[f32],
            pixel: &mut [Half4],
            width: i32,
            buffer_stride: i32,
        ) {
            for i in 0..width as usize {
                let buffer = &buffer[i * buffer_stride as usize..];
                let mut pixel_rgba = [0.0, 0.0, 0.0, 1.0];
                $get(kfilm_convert, buffer, &mut pixel_rgba);
                if $is_float {
                    pixel_rgba[1] = pixel_rgba[0];
                    pixel_rgba[2] = pixel_rgba[0];
                }
                film_apply_pass_pixel_overlays_rgba(kfilm_convert, buffer, &mut pixel_rgba);
                pixel[i] = float4_to_half4_display(make_float4(
                    pixel_rgba[0],
                    pixel_rgba[1],
                    pixel_rgba[2],
                    pixel_rgba[3],
                ));
            }
        }
    )+};
}

film_convert! {
    film_convert_depth film_convert_half_rgba_depth film_get_pass_pixel_depth true;
    film_convert_mist film_convert_half_rgba_mist film_get_pass_pixel_mist true;
    film_convert_sample_count film_convert_half_rgba_sample_count film_get_pass_pixel_sample_count true;
    film_convert_volume_majorant film_convert_half_rgba_volume_majorant film_get_pass_pixel_volume_majorant true;
    film_convert_float film_convert_half_rgba_float film_get_pass_pixel_float true;
    film_convert_light_path film_convert_half_rgba_light_path film_get_pass_pixel_light_path false;
    film_convert_rgbe film_convert_half_rgba_rgbe film_get_pass_pixel_rgbe false;
    film_convert_float3 film_convert_half_rgba_float3 film_get_pass_pixel_float3 false;
    film_convert_motion film_convert_half_rgba_motion film_get_pass_pixel_motion false;
    film_convert_cryptomatte film_convert_half_rgba_cryptomatte film_get_pass_pixel_cryptomatte false;
    film_convert_shadow_catcher film_convert_half_rgba_shadow_catcher film_get_pass_pixel_shadow_catcher false;
    film_convert_shadow_catcher_matte_with_shadow film_convert_half_rgba_shadow_catcher_matte_with_shadow
        film_get_pass_pixel_shadow_catcher_matte_with_shadow false;
    film_convert_combined film_convert_half_rgba_combined film_get_pass_pixel_combined false;
    film_convert_float4 film_convert_half_rgba_float4 film_get_pass_pixel_float4 false;
}
