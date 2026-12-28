/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bake/bake.h`.
//!
//! `input` and `output` are whole arrays, `offset` is the entry to compute. Left out: `kernel_curve_shadow_transparency_evaluate`.

use render_math::*;

use crate::camera::projection::equirectangular_to_direction;
use crate::features::*;
use crate::geom::object::*;
use crate::geom::shader_data::{shader_setup_from_background, shader_setup_from_displace, shader_setup_from_volume};
use crate::globals::KernelGlobals;
use crate::integrator::displacement_shader::displacement_shader_eval;
use crate::integrator::state::IntegratorBakeState;
use crate::integrator::surface_shader::{surface_shader_background, surface_shader_eval};
use crate::integrator::volume_shader::volume_shader_eval_entry;
use crate::integrator::volume_stack::volume_is_homogeneous;
use crate::kernel_data_fetch;
use crate::sample::lcg::lcg_state_init;
use crate::sample::sobol_burley::sobol_burley_sample_3D;
use crate::types::*;
use crate::util::colorspace::spectrum_to_rgb;

pub fn kernel_displace_evaluate(kg: &KernelGlobals, input: &[KernelShaderEvalInput], output: &mut [f32], offset: i32) {
    let offset = offset as usize;

    /* Setup shader data. */
    let r#in = input[offset];

    let mut sd = ShaderData::new();
    shader_setup_from_displace(kg, &mut sd, r#in.object, r#in.prim, r#in.u, r#in.v);

    /* Evaluate displacement shader. */
    let P = sd.P;
    displacement_shader_eval(kg, &IntegratorBakeState, &mut sd);
    let mut D = sd.P - P;
    debug_assert!((sd.runtime_flag & SR_CACHE_MISS) == 0);
    object_inverse_dir_transform(kg, &sd, &mut D);

    /* Ensure finite displacement, preventing BVH from becoming degenerate and avoiding possible
     * traversal issues caused by non-finite math. */
    let D = ensure_finite(D);

    /* Write output. */
    output[offset * 3..][..3].copy_from_slice(&[D.x, D.y, D.z]);
}

pub fn kernel_background_evaluate(
    kg: &KernelGlobals,
    input: &[KernelShaderEvalInput],
    output: &mut [f32],
    offset: i32,
) {
    let offset = offset as usize;

    /* Setup ray */
    let r#in = input[offset];
    let ray_P = zero_float3();
    let ray_D = equirectangular_to_direction(r#in.u, r#in.v);
    let ray_time = 0.5;

    /* Compute ray differential from resolution passed via object and prim fields. */
    let du = 1.0 / r#in.object as f32;
    let dv = 1.0 / r#in.prim as f32;
    let ray_D_du = equirectangular_to_direction(r#in.u + du, r#in.v);
    let ray_D_dv = equirectangular_to_direction(r#in.u, r#in.v + dv);
    let ray_dD = 0.5 * (len(ray_D_du - ray_D) + len(ray_D_dv - ray_D));

    /* Setup shader data. */
    let mut sd = ShaderData::new();
    shader_setup_from_background(kg, &mut sd, ray_P, ray_D, ray_dD, ray_time);

    /* Evaluate shader.
     * This is being evaluated for all BSDFs, so path flag does not contain a specific type.
     * However, we want to flag the ray visibility to ignore the sun in the background map. */
    const NODE_FEATURE_MASK: u64 =
        KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT & !(KERNEL_FEATURE_NODE_RAYTRACE | KERNEL_FEATURE_NODE_LIGHT_PATH);
    let path_flag = PATH_RAY_EMISSION | PATH_RAY_IMPORTANCE_BAKE;
    surface_shader_eval::<NODE_FEATURE_MASK, _>(
        kg,
        &IntegratorBakeState,
        &mut sd,
        &mut [],
        PATH_RAY_VISIBILITY_NONE,
        path_flag,
        false,
    );
    debug_assert!((sd.runtime_flag & SR_CACHE_MISS) == 0);

    /* Ensure finite color, avoiding possible numerical instabilities in the path tracing kernels. */
    let color = ensure_finite(surface_shader_background(&sd));

    let color_rgb = spectrum_to_rgb(color);

    /* Write output. */
    output[offset * 3..][..3].copy_from_slice(&[color_rgb.x, color_rgb.y, color_rgb.z]);
}

/// Smallest and largest density in the voxel number `offset`. `input`: the place and the object, then the size of the voxel
/// and the shader. (Not whole arrays as in the original: there are two million voxels.)
pub fn kernel_volume_density_evaluate(
    kg: &KernelGlobals,
    input: &[KernelShaderEvalInput; 2],
    offset: i32,
) -> Extrema<f32> {
    if input[1].object == SHADER_NONE {
        return Extrema::new(0.0, 0.0);
    }

    let r#in = input[0];

    /* Setup ray. */
    let ray = Ray {
        P: make_float3(__int_as_float(r#in.prim), r#in.u, r#in.v),
        D: zero_float3(),
        tmin: 0.0,
        /* Motion blur is ignored when computing the extrema of the density, but we also don't expect the
         * value to change a lot in one frame. */
        time: 0.5,
        ..Default::default()
    };

    /* Setup shader data. */
    let mut sd = ShaderData::new();
    shader_setup_from_volume(&mut sd, &ray, r#in.object);
    sd.runtime_flag = SR_IS_VOLUME_SHADER_EVAL;
    sd.shader_flag = 0;
    /* For stochastic texture sampling. */
    sd.lcg_state = lcg_state_init(offset as u32, 0, 0, 0x15b4f88d);

    /* Evaluate extinction and emission without allocating closures. */
    sd.num_closure_left = 0;
    /* Evaluate density for camera ray because it usually makes the most visual impact. For shaders
     * that depends on ray types, the extrema are estimated on the fly. */
    let path_visibility = PATH_RAY_VISIBILITY_CAMERA;
    let path_flag = PATH_RAY_FLAG_NONE;

    /* Setup volume stack entry. */
    let r#in = input[1];
    let shader = r#in.object;
    let entry = VolumeStack { object: sd.object, shader };

    let voxel_size = make_float3(__int_as_float(r#in.prim), r#in.u, r#in.v);
    let mut extrema = Extrema::new(f32::MAX, -f32::MAX);
    /* For heterogeneous volume, we take 16 samples per grid;
     * for homogeneous volume, only 1 sample is needed. */
    let num_samples = if volume_is_homogeneous(kg, &entry) { 1 } else { 16 };

    let need_transformation =
        (kernel_data_fetch!(kg, object_flag, sd.object) & SD_OBJECT_TRANSFORM_APPLIED) == 0;
    let tfm = if need_transformation {
        object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM)
    } else {
        transform_identity()
    };
    for sample in 0..num_samples {
        /* Blue noise indexing. The sequence length is the number of samples. */
        let index = make_uint3((sample + offset * num_samples) as u32, 0, 0xffffffff);

        /* Sample a random position inside the voxel. */
        let rand_p = sobol_burley_sample_3D(index.x, PRNG_BAKE_VOLUME_DENSITY_EVAL as u32, index.y, index.z);
        sd.P = ray.P + rand_p * voxel_size;
        if need_transformation {
            /* Convert to world space. */
            sd.P = transform_point(&tfm, sd.P);
        }
        sd.closure_transparent_extinction = zero_float3();
        sd.closure_emission_background = zero_float3();

        /* Evaluate volume coefficients. */
        const NODE_FEATURE_MASK: u64 = KERNEL_FEATURE_NODE_MASK_VOLUME & !KERNEL_FEATURE_NODE_LIGHT_PATH;
        volume_shader_eval_entry::<false, NODE_FEATURE_MASK, _>(
            kg,
            &IntegratorBakeState,
            &mut sd,
            &entry,
            path_visibility,
            path_flag,
        );
        debug_assert!((sd.runtime_flag & SR_CACHE_MISS) == 0);

        let sigma = reduce_max(sd.closure_transparent_extinction);
        let emission = reduce_max(sd.closure_emission_background);

        /* (The other way around in the original, but its compiler swaps them: it shows in the sign of a zero.) */
        extrema = merge_extrema_value(&extrema, fmaxf(emission, sigma));
    }

    /* Write output. */
    let scale = object_volume_density(kg, sd.object);
    Extrema::new(extrema.min / scale, extrema.max / scale)
}
