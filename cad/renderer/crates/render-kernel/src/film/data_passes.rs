/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/data_passes.h`.

use render_math::*;

use crate::camera::camera::*;
use crate::film::cryptomatte_passes::film_write_cryptomatte_slots;
use crate::film::write::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::surface_shader::*;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline]
pub fn film_write_cryptomatte_pass(buffer: &mut [f32], depth: usize, id: f32, matte_weight: f32) -> usize {
    film_write_cryptomatte_slots(buffer, (depth * 2) as i32, id, matte_weight);
    depth * 4
}

pub fn film_write_data_passes(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    path_flag: u32,
    sd: &ShaderData,
    render_buffer: &mut [f32],
) {
    if (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) == 0 {
        return;
    }

    /* Don't write data passes for paths that were split off for shadow catchers
     * to avoid double-counting. */
    if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    let film = &kg.data.film;
    let flag = film.pass_flag;

    if (flag & PASS_ANY) == 0 && film.pass_denoising_backward_motion == PASS_UNUSED {
        return;
    }

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    if (path_flag & PATH_RAY_SINGLE_PASS_DONE) == 0 {
        if state.path.sample == 0 {
            if (flag & PASSMASK(PASS_DEPTH)) != 0 {
                let depth = camera_z_depth(kg, sd.P);
                film_overwrite_pass_float(&mut buffer[film.pass_depth as usize..], depth);
            }
            if (flag & PASSMASK(PASS_OBJECT_ID)) != 0 {
                let id = object_pass_id(kg, sd.object);
                film_overwrite_pass_float(&mut buffer[film.pass_object_id as usize..], id);
            }
            if (flag & PASSMASK(PASS_MATERIAL_ID)) != 0 {
                let id = shader_pass_id(kg, sd) as f32;
                film_overwrite_pass_float(&mut buffer[film.pass_material_id as usize..], id);
            }
            if (flag & PASSMASK(PASS_POSITION)) != 0 {
                let position = sd.P;
                film_overwrite_pass_float3(&mut buffer[film.pass_position as usize..], position);
            }
        }

        if (sd.runtime_flag & (SR_TRANSPARENT | SR_RAY_PORTAL)) == 0
            || film.pass_alpha_threshold == 0.0
            || average(surface_shader_alpha(sd)) >= film.pass_alpha_threshold
        {
            if (flag & PASSMASK(PASS_NORMAL)) != 0 {
                let normal = surface_shader_average_normal(sd);
                film_write_pass_float3(&mut buffer[film.pass_normal as usize..], normal);
            }
            if (flag & PASSMASK(PASS_ROUGHNESS)) != 0 {
                let roughness = surface_shader_average_roughness(sd);
                film_write_pass_float(&mut buffer[film.pass_roughness as usize..], roughness);
            }
            if (flag & PASSMASK(PASS_UV)) != 0 {
                let uv = primitive_uv(kg, sd);
                film_write_pass_float3(&mut buffer[film.pass_uv as usize..], uv);
            }
            if (flag & PASSMASK(PASS_MOTION)) != 0 {
                let speed = primitive_motion_vector(kg, sd);
                film_write_pass_float4(&mut buffer[film.pass_motion as usize..], speed);
                film_write_pass_float(&mut buffer[film.pass_motion_weight as usize..], 1.0);
            }

            state.path.flag |= PATH_RAY_SINGLE_PASS_DONE;
        }
    }

    let throughput: Spectrum = state.path.throughput.into();

    if film.cryptomatte_passes != 0 {
        let matte_weight = average(throughput) * (1.0 - average(surface_shader_transparency(sd)));
        if matte_weight > 0.0 {
            let mut at = film.pass_cryptomatte as usize;
            let depth = film.cryptomatte_depth as usize;
            if (film.cryptomatte_passes & CRYPT_OBJECT) != 0 {
                let id = object_cryptomatte_id(kg, sd.object);
                at += film_write_cryptomatte_pass(&mut buffer[at..], depth, id, matte_weight);
            }
            if (film.cryptomatte_passes & CRYPT_MATERIAL) != 0 {
                let id = kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).cryptomatte_id;
                at += film_write_cryptomatte_pass(&mut buffer[at..], depth, id, matte_weight);
            }
            if (film.cryptomatte_passes & CRYPT_ASSET) != 0 {
                let id = object_cryptomatte_asset_id(kg, sd.object);
                film_write_cryptomatte_pass(&mut buffer[at..], depth, id, matte_weight);
            }
        }
    }

    if (flag & PASSMASK(PASS_DIFFUSE_COLOR)) != 0 {
        film_write_pass_spectrum(
            &mut buffer[film.pass_diffuse_color as usize..],
            surface_shader_diffuse(kg, sd) * throughput,
        );
    }
    if (flag & PASSMASK(PASS_GLOSSY_COLOR)) != 0 {
        film_write_pass_spectrum(
            &mut buffer[film.pass_glossy_color as usize..],
            surface_shader_glossy(kg, sd) * throughput,
        );
    }
    if (flag & PASSMASK(PASS_TRANSMISSION_COLOR)) != 0 {
        film_write_pass_spectrum(
            &mut buffer[film.pass_transmission_color as usize..],
            surface_shader_transmission(kg, sd) * throughput,
        );
    }
    if (flag & PASSMASK(PASS_MIST)) != 0 {
        /* Bring depth into 0..1 range. */
        let mist_start = film.mist_start;
        let mist_inv_depth = film.mist_inv_depth;

        let depth = camera_distance(kg, sd.P);
        let mut mist = saturatef((depth - mist_start) * mist_inv_depth);

        /* Falloff */
        let mist_falloff = film.mist_falloff;

        if mist_falloff == 1.0 {
        } else if mist_falloff == 2.0 {
            mist = mist * mist;
        } else if mist_falloff == 0.5 {
            mist = sqrtf(mist);
        } else {
            mist = powf(mist, mist_falloff);
        }

        /* Modulate by transparency */
        let alpha = surface_shader_alpha(sd);
        let mist_output = (1.0 - mist) * average(throughput * alpha);

        /* Note that the final value in the render buffer we want is 1 - mist_output,
         * to avoid having to tracking this in the Integrator state we do the negation
         * after rendering. */
        film_write_pass_float(&mut buffer[film.pass_mist as usize..], mist_output);
    }
}

pub fn film_write_data_passes_background(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    path_flag: u32,
    render_buffer: &mut [f32],
) {
    if (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) == 0 {
        return;
    }

    /* Don't write data passes for paths that were split off for shadow catchers
     * to avoid double-counting. */
    if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    let film = &kg.data.film;
    let flag = film.pass_flag;

    if (flag & PASS_ANY) == 0 {
        return;
    }

    if (path_flag & PATH_RAY_SINGLE_PASS_DONE) == 0 {
        let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

        if state.path.sample == 0 {
            if (flag & PASSMASK(PASS_DEPTH)) != 0 {
                film_overwrite_pass_float(&mut buffer[film.pass_depth as usize..], 0.0);
            }
            if (flag & PASSMASK(PASS_OBJECT_ID)) != 0 {
                film_overwrite_pass_float(&mut buffer[film.pass_object_id as usize..], 0.0);
            }
            if (flag & PASSMASK(PASS_MATERIAL_ID)) != 0 {
                film_overwrite_pass_float(&mut buffer[film.pass_material_id as usize..], 0.0);
            }
            if (flag & PASSMASK(PASS_POSITION)) != 0 {
                film_overwrite_pass_float3(&mut buffer[film.pass_position as usize..], zero_float3());
            }
        }
    }
}
