/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/noisetex.h`.

use render_math::*;

use crate::svm::fractal_noise::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* The following offset functions generate random offsets to be added to texture
 * coordinates to act as a seed since the noise functions don't have seed values.
 * A seed value is needed for generating distortion textures and color outputs.
 * The offset's components are in the range [100, 200], not too high to cause
 * bad precision and not too small to be noticeable. We use float seed because
 * OSL only support float hashes.
 */

pub fn random_float_offset(seed: f32) -> f32 {
    100.0 + hash_float_to_float(seed) * 100.0
}

pub fn random_float2_offset(seed: f32) -> Float2 {
    make_float2(
        100.0 + hash_float2_to_float(make_float2(seed, 0.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 1.0)) * 100.0,
    )
}

pub fn random_float3_offset(seed: f32) -> Float3 {
    make_float3(
        100.0 + hash_float2_to_float(make_float2(seed, 0.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 1.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 2.0)) * 100.0,
    )
}

pub fn random_float4_offset(seed: f32) -> Float4 {
    make_float4(
        100.0 + hash_float2_to_float(make_float2(seed, 0.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 1.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 2.0)) * 100.0,
        100.0 + hash_float2_to_float(make_float2(seed, 3.0)) * 100.0,
    )
}

/// What stays the same for all evaluations of one noise texture.
#[derive(Clone, Copy)]
struct NoiseParams {
    detail: f32,
    roughness: f32,
    lacunarity: f32,
    offset: f32,
    gain: f32,
    distortion: f32,
    type_: NodeNoiseType,
    normalize: bool,
    color_is_needed: bool,
}

fn noise_select<T: NoiseInput>(p: T, n: &NoiseParams) -> f32 {
    match n.type_ {
        NODE_NOISE_MULTIFRACTAL => noise_multi_fractal(p, n.detail, n.roughness, n.lacunarity),
        NODE_NOISE_FBM => noise_fbm(p, n.detail, n.roughness, n.lacunarity, n.normalize),
        NODE_NOISE_HYBRID_MULTIFRACTAL => {
            noise_hybrid_multi_fractal(p, n.detail, n.roughness, n.lacunarity, n.offset, n.gain)
        }
        NODE_NOISE_RIDGED_MULTIFRACTAL => {
            noise_ridged_multi_fractal(p, n.detail, n.roughness, n.lacunarity, n.offset, n.gain)
        }
        NODE_NOISE_HETERO_TERRAIN => noise_hetero_terrain(p, n.detail, n.roughness, n.lacunarity, n.offset),
        _ => {
            debug_assert!(false);
            0.0
        }
    }
}

fn noise_texture_1d(co: f32, n: &NoiseParams, value: &mut f32, color: &mut Float3) {
    let mut p = co;
    if n.distortion != 0.0 {
        p += (p + random_float_offset(0.0)).snoise() * n.distortion;
    }

    *value = noise_select(p, n);
    if n.color_is_needed {
        *color = make_float3(
            *value,
            noise_select(p + random_float_offset(1.0), n),
            noise_select(p + random_float_offset(2.0), n),
        );
    }
}

fn noise_texture_2d(co: Float2, n: &NoiseParams, value: &mut f32, color: &mut Float3) {
    let mut p = co;
    if n.distortion != 0.0 {
        p += make_float2(
            (p + random_float2_offset(0.0)).snoise() * n.distortion,
            (p + random_float2_offset(1.0)).snoise() * n.distortion,
        );
    }

    *value = noise_select(p, n);
    if n.color_is_needed {
        *color = make_float3(
            *value,
            noise_select(p + random_float2_offset(2.0), n),
            noise_select(p + random_float2_offset(3.0), n),
        );
    }
}

fn noise_texture_3d(co: Float3, n: &NoiseParams, value: &mut f32, color: &mut Float3) {
    let mut p = co;
    if n.distortion != 0.0 {
        p += make_float3(
            (p + random_float3_offset(0.0)).snoise() * n.distortion,
            (p + random_float3_offset(1.0)).snoise() * n.distortion,
            (p + random_float3_offset(2.0)).snoise() * n.distortion,
        );
    }

    *value = noise_select(p, n);
    if n.color_is_needed {
        *color = make_float3(
            *value,
            noise_select(p + random_float3_offset(3.0), n),
            noise_select(p + random_float3_offset(4.0), n),
        );
    }
}

fn noise_texture_4d(co: Float4, n: &NoiseParams, value: &mut f32, color: &mut Float3) {
    let mut p = co;
    if n.distortion != 0.0 {
        p += make_float4(
            (p + random_float4_offset(0.0)).snoise() * n.distortion,
            (p + random_float4_offset(1.0)).snoise() * n.distortion,
            (p + random_float4_offset(2.0)).snoise() * n.distortion,
            (p + random_float4_offset(3.0)).snoise() * n.distortion,
        );
    }

    *value = noise_select(p, n);
    if n.color_is_needed {
        *color = make_float3(
            *value,
            noise_select(p + random_float4_offset(4.0), n),
            noise_select(p + random_float4_offset(5.0), n),
        );
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_noise(stack: &mut SVMStack, node: &SVMNodeTexNoise) {
    let mut vector = stack_load_float3(stack, node.vector);
    let mut w: f32 = stack_load(stack, node.w);
    let scale: f32 = stack_load(stack, node.scale);
    let mut detail: f32 = stack_load(stack, node.detail);
    let mut roughness: f32 = stack_load(stack, node.roughness);
    let lacunarity: f32 = stack_load(stack, node.lacunarity);
    let offset: f32 = stack_load(stack, node.offset);
    let gain: f32 = stack_load(stack, node.gain);
    let distortion: f32 = stack_load(stack, node.distortion);

    detail = clamp(detail, 0.0, 15.0);
    roughness = fmaxf(roughness, 0.0);

    vector *= scale;
    w *= scale;

    let n = NoiseParams {
        detail,
        roughness,
        lacunarity,
        offset,
        gain,
        distortion,
        type_: node.noise_type,
        normalize: node.normalize != 0,
        color_is_needed: stack_valid(node.color_offset),
    };

    let mut value = 0.0;
    let mut color = zero_float3();
    match node.dimensions {
        1 => noise_texture_1d(w, &n, &mut value, &mut color),
        2 => noise_texture_2d(make_float2(vector.x, vector.y), &n, &mut value, &mut color),
        3 => noise_texture_3d(vector, &n, &mut value, &mut color),
        4 => noise_texture_4d(make_float4_3(vector, w), &n, &mut value, &mut color),
        _ => debug_assert!(false),
    }

    if stack_valid(node.value_offset) {
        stack_store_float(stack, node.value_offset, value);
    }
    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color);
    }
}
