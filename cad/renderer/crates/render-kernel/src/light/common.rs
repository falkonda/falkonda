/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/common.h`.

use render_math::*;

use crate::sample::mapping::sample_uniform_disk;
use crate::types::*;

/// Light Sample Result
#[derive(Clone, Copy, Debug, Default)]
pub struct LightSample {
    /// position on light, or direction for distant light
    pub P: Float3,
    /// normal on light
    pub Ng: PackedFloat3,
    /// distance to light (FLT_MAX for distant light)
    pub t: f32,
    /// direction from shading point to light
    pub D: Float3,
    /// pdf for selecting light and point on light
    pub pdf: f32,
    /// pdf for selecting light
    pub pdf_selection: f32,
    /// intensity multiplier
    pub eval_fac: f32,
    /// object id for triangle/curve lights
    pub object: i32,
    /// primitive id for triangle/curve lights
    pub prim: i32,
    /// shader id
    pub shader: i32,
    /// lightgroup
    pub group: i32,
    /// type of light
    pub type_: LightType,
    /// index in the emitter array
    pub emitter_id: i32,
}

/// Light evaluation result
#[derive(Clone, Copy, Debug, Default)]
pub struct LightEval {
    /// intensity multiplier
    pub eval_fac: f32,
    /// pdf of sampling the point on the light
    pub pdf: f32,
}

/* Area light sampling */

#[inline(always)]
pub fn ellipse_sample(ru: Float3, rv: Float3, rand: Float2) -> Float3 {
    let uv = sample_uniform_disk(rand);
    ru * uv.x + rv * uv.y
}

#[inline(always)]
pub fn rectangle_sample(ru: Float3, rv: Float3, rand: Float2) -> Float3 {
    ru * (2.0 * rand.x - 1.0) + rv * (2.0 * rand.y - 1.0)
}

pub fn disk_light_sample(n: Float3, rand: Float2) -> Float3 {
    let mut ru = zero_float3();
    let mut rv = zero_float3();

    make_orthonormals(n, &mut ru, &mut rv);

    ellipse_sample(ru, rv, rand)
}

pub fn light_pdf_area_to_solid_angle(Ng: Float3, I: Float3, t: f32) -> f32 {
    let cos_pi = dot(Ng, I);

    if cos_pi <= 0.0 {
        return 0.0;
    }

    t * t / cos_pi
}

/// Visibility flag om the light shader.
#[inline(always)]
pub fn is_light_shader_visible_to_path(shader: i32, path_visibility: PathRayVisibility, path_flag: u32) -> bool {
    if (shader & SHADER_EXCLUDE_ANY) == 0 {
        return true;
    }

    if ((shader & SHADER_EXCLUDE_DIFFUSE) != 0 && (path_visibility & PATH_RAY_VISIBILITY_DIFFUSE) != 0)
        || ((shader & SHADER_EXCLUDE_GLOSSY) != 0
            && ((path_visibility & PATH_RAY_VISIBILITY_GLOSSY) != 0 && (path_flag & PATH_RAY_REFLECT) != 0))
        || ((shader & SHADER_EXCLUDE_TRANSMIT) != 0 && (path_visibility & PATH_RAY_VISIBILITY_TRANSMIT) != 0)
        || ((shader & SHADER_EXCLUDE_CAMERA) != 0 && (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0)
        || ((shader & SHADER_EXCLUDE_SCATTER) != 0 && (path_visibility & PATH_RAY_VISIBILITY_VOLUME_SCATTER) != 0)
    {
        return false;
    }

    true
}
