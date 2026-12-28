/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/tex_coord.h`.

use render_math::*;

use crate::camera::camera::*;
use crate::generic::Float3Type;
use crate::geom::attribute::*;
use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::geom::triangle::*;
use crate::geom::volume::*;
use crate::globals::KernelGlobals;
use crate::svm::attribute::AttrFloat3;
use crate::svm::geometry::bump_offset_apply;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Smooth normal with screen-space derivatives for texture coordinate use.
 * Returns the interpolated normal in object space, with dx/dy representing
 * the per-pixel change from ray differentials. */
pub fn svm_texco_smooth_normal(kg: &KernelGlobals, sd: &ShaderData) -> Dual3 {
    if (sd.type_ & PRIMITIVE_TRIANGLE) != 0 && (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
        let mut N_x = zero_float3();
        let mut N_y = zero_float3();
        let mut N;
        if sd.type_ == PRIMITIVE_TRIANGLE {
            N = triangle_smooth_normal_d(
                kg,
                sd.Ng,
                sd.object,
                sd.object_flag as i32,
                sd.prim,
                sd.u,
                sd.v,
                sd.du,
                sd.dv,
                &mut N_x,
                &mut N_y,
            );
        } else {
            N = motion_triangle_smooth_normal_d(
                kg, sd.Ng, sd.object, sd.prim, sd.time, sd.u, sd.v, sd.du, sd.dv, &mut N_x, &mut N_y,
            );
        }
        if (sd.runtime_flag & SR_BACKFACING) != 0 {
            N = -N;
            N_x = -N_x;
            N_y = -N_y;
        }
        if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) != 0 {
            object_inverse_normal_transform(kg, sd, &mut N);
            object_inverse_normal_transform(kg, sd, &mut N_x);
            object_inverse_normal_transform(kg, sd, &mut N_y);
        }
        return Dual3::new(N, N_x - N, N_y - N);
    }
    /* Flat normal or non-triangle: no derivative. */
    let mut N = sd.N;
    object_inverse_normal_transform(kg, sd, &mut N);
    Dual3::from_val(N)
}

/* Texture Coordinate Node */

/// The types the coordinates are computed in: `Float3` and `Dual3`.
pub trait TexCoordFloat3: Float3Type {
    /// `-reflect(data, sd->N)`; the normal has no derivatives.
    fn reflect_incoming(self, N: Float3) -> Self;
    /// The case `NODE_TEXCO_NORMAL`.
    fn texco_normal(kg: &KernelGlobals, sd: &ShaderData) -> Self;
}

impl TexCoordFloat3 for Float3 {
    #[inline(always)]
    fn reflect_incoming(self, N: Float3) -> Float3 {
        -reflect(self, N)
    }
    #[inline(always)]
    fn texco_normal(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
        let mut data = sd.N;
        object_inverse_normal_transform(kg, sd, &mut data);
        data
    }
}

impl TexCoordFloat3 for Dual3 {
    #[inline(always)]
    fn reflect_incoming(self, N: Float3) -> Dual3 {
        -reflect(self, N)
    }
    #[inline(always)]
    fn texco_normal(kg: &KernelGlobals, sd: &ShaderData) -> Dual3 {
        svm_texco_smooth_normal(kg, sd)
    }
}

pub fn svm_texco_reflection<T: TexCoordFloat3>(sd: &ShaderData) -> T {
    let mut data: T = shading_incoming(sd);
    if sd.object != OBJECT_NONE {
        data = data.reflect_incoming(sd.N);
    }
    data
}

pub fn svm_texco_camera<T: TexCoordFloat3>(kg: &KernelGlobals, sd: &ShaderData, P: T) -> T {
    let mut data = P;
    let tfm = kg.data.cam.worldtocamera;
    if sd.object == OBJECT_NONE {
        data = data + camera_position(kg);
    }
    data = transform_point(&tfm, data);
    data
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_coord_eval<T: TexCoordFloat3>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    path_visibility: PathRayVisibility,
    type_: NodeTexCoord,
    offset: &mut i32,
) -> T {
    let mut data: T;

    match type_ {
        NODE_TEXCO_OBJECT | NODE_TEXCO_OBJECT_WITH_TRANSFORM => {
            data = shading_position(sd);
            if type_ == NODE_TEXCO_OBJECT {
                object_inverse_position_transform_if_object(kg, sd, &mut data);
            } else {
                let tfm: Transform = (*svm_node_get::<PackedTransform>(kg, offset)).into();
                data = transform_point(&tfm, data);
            }
        }
        NODE_TEXCO_NORMAL => {
            data = T::texco_normal(kg, sd);
        }
        NODE_TEXCO_CAMERA => {
            let P: T = shading_position(sd);
            data = svm_texco_camera(kg, sd, P);
        }
        NODE_TEXCO_WINDOW => {
            let mut val;
            let mut dx = zero_float3();
            let mut dy = zero_float3();
            if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0
                && sd.object == OBJECT_NONE
                && kg.data.cam.type_ == CAMERA_ORTHOGRAPHIC
            {
                val = camera_world_to_ndc(kg, sd, sd.ray_P);
            } else {
                val = camera_world_to_ndc(kg, sd, sd.P);
                if T::IS_DUAL {
                    dx.x = 1.0 / kg.data.cam.width;
                    dy.y = 1.0 / kg.data.cam.height;
                }
            }
            val.z = 0.0;
            data = T::new(val, dx, dy);
        }
        NODE_TEXCO_REFLECTION => {
            data = svm_texco_reflection(sd);
        }
        NODE_TEXCO_DUPLI_GENERATED => {
            data = T::from_val(object_dupli_generated(kg, sd.object));
        }
        NODE_TEXCO_DUPLI_UV => {
            data = T::from_val(object_dupli_uv(kg, sd.object));
        }
        NODE_TEXCO_VOLUME_GENERATED => {
            data = shading_position(sd);
            if sd.object != OBJECT_NONE {
                data = volume_normalized_position(kg, sd, data);
            }
        }
        _ => {
            data = make_zero();
        }
    }

    data
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_coord(
    kg: &KernelGlobals,
    sd: &ShaderData,
    path_visibility: PathRayVisibility,
    stack: &mut SVMStack,
    node: &SVMNodeTexCoord,
    mut offset: i32,
) -> i32 {
    let data: Float3 = svm_node_tex_coord_eval(kg, sd, path_visibility, node.texco_type, &mut offset);
    stack_store(stack, node.out_offset, data);
    offset
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_coord_skip(node: &SVMNodeTexCoord, mut offset: i32) -> i32 {
    if node.texco_type == NODE_TEXCO_OBJECT_WITH_TRANSFORM {
        offset += (size_of::<PackedTransform>() / size_of::<u32>()) as i32;
    }
    offset
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_coord_derivative(
    kg: &KernelGlobals,
    sd: &ShaderData,
    path_visibility: PathRayVisibility,
    stack: &mut SVMStack,
    node: &SVMNodeTexCoord,
    mut offset: i32,
) -> i32 {
    let mut data: Dual3 = svm_node_tex_coord_eval(kg, sd, path_visibility, node.texco_type, &mut offset);

    data = bump_offset_apply(data, node.bump_offset, node.bump_filter_width);

    /* Normal texture coordinate must be normalized after bump offset, matching OSL. */
    if node.texco_type == NODE_TEXCO_NORMAL {
        data = safe_normalize(data);
    }

    if node.store_derivatives != 0 {
        stack_store(stack, node.out_offset, data);
    } else {
        stack_store(stack, node.out_offset, data.val);
    }
    offset
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_normal_map(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeNormalMap) {
    let mut color: Float3 = stack_load(stack, node.color);
    color = 2.0 * make_float3(color.x - 0.5, color.y - 0.5, color.z - 0.5);

    if node.invert_green != 0 {
        color.y = -color.y;
    }

    let is_backfacing = (sd.runtime_flag & SR_BACKFACING) != 0;
    let mut N;
    let mut strength: f32 = stack_load(stack, node.strength);
    let mut linear_interpolate_strength = false;

    if node.space == NODE_NORMAL_MAP_TANGENT {
        /* tangent space */
        if sd.object == OBJECT_NONE || (sd.type_ & PRIMITIVE_TRIANGLE) == 0 {
            /* Fall back to unperturbed normal. */
            stack_store_float3(stack, node.normal_offset, sd.N);
            return;
        }

        /* first try to get tangent attribute */
        let attr = find_attribute(kg, sd, node.attr as u64);
        let attr_sign = find_attribute(kg, sd, node.attr_sign as u64);

        if !is_attribute_found(&attr) || !is_attribute_found(&attr_sign) {
            /* Fall back to unperturbed normal. */
            stack_store_float3(stack, node.normal_offset, sd.N);
            return;
        }

        /* get _unnormalized_ interpolated normal and tangent */
        let tangent: Float3 = primitive_surface_attribute(kg, sd, attr);
        let sign: f32 = primitive_surface_attribute(kg, sd, attr_sign);
        let mut normal: Float3;

        if (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
            let attr_undisplaced_normal = if node.use_original_base != 0 {
                find_attribute_object(kg, sd.object, sd.prim, ATTR_STD_NORMAL_UNDISPLACED as u64)
            } else {
                attribute_not_found()
            };
            if is_attribute_found(&attr_undisplaced_normal) {
                normal = primitive_surface_attribute(kg, sd, attr_undisplaced_normal);
                /* Can't interpolate in tangent space as the displaced normal is not used
                 * for the tangent frame. */
                linear_interpolate_strength = true;
            } else {
                normal = triangle_smooth_normal_unnormalized_object_space(kg, sd);
            }
        } else {
            normal = sd.Ng;

            /* the normal is already inverted, which is too soon for the math here */
            if is_backfacing {
                normal = -normal;
            }

            object_inverse_normal_transform(kg, sd, &mut normal);
        }
        /* Apply strength in the tangent case. */
        if !linear_interpolate_strength {
            color.x *= strength;
            color.y *= strength;
            color.z = mix(1.0, color.z, saturatef(strength));
        }

        /* apply normal map */
        let B = sign * cross(normal, tangent);
        N = safe_normalize(to_global(color, tangent, B, normal));

        /* transform to world space */
        object_normal_transform(kg, sd, &mut N);

        /* invert normal for backfacing polygons */
        if is_backfacing {
            N = -N;
        }
    } else {
        linear_interpolate_strength = true;

        /* strange blender convention */
        if node.space == NODE_NORMAL_MAP_BLENDER_OBJECT || node.space == NODE_NORMAL_MAP_BLENDER_WORLD {
            color.y = -color.y;
            color.z = -color.z;
        }

        /* object, world space */
        N = color;

        if node.space == NODE_NORMAL_MAP_OBJECT || node.space == NODE_NORMAL_MAP_BLENDER_OBJECT {
            object_normal_transform(kg, sd, &mut N);
        } else {
            N = safe_normalize(N);
        }

        /* invert normal for backfacing polygons */
        if is_backfacing {
            N = -N;
        }
    }

    /* Use simple linear interpolation if we can't do it in tangent space. */
    if linear_interpolate_strength && strength != 1.0 {
        strength = max(strength, 0.0);
        N = safe_normalize(sd.N + (N - sd.N) * strength);
    }

    if is_zero(N) || !isfinite_safe(N) {
        N = sd.N;
    }

    stack_store_float3(stack, node.normal_offset, N);
}

/// The types a tangent is computed in: `Float3` and `Dual3`.
pub trait TangentFloat3: AttrFloat3 {
    /// The tangent around the axis `axis`, before it is made orthogonal.
    fn radial(generated: Self, axis: NodeTangentAxis) -> Self;
    /// `cross(sd->N, normalize(cross(tangent, sd->N)))`
    fn orthogonal(tangent: Self, N: Float3) -> Self;
}

impl TangentFloat3 for Float3 {
    fn radial(generated: Float3, axis: NodeTangentAxis) -> Float3 {
        if axis == NODE_TANGENT_AXIS_X {
            make_float3(0.0, -(generated.z - 0.5), generated.y - 0.5)
        } else if axis == NODE_TANGENT_AXIS_Y {
            make_float3(-(generated.z - 0.5), 0.0, generated.x - 0.5)
        } else {
            make_float3(-(generated.y - 0.5), generated.x - 0.5, 0.0)
        }
    }
    fn orthogonal(tangent: Float3, N: Float3) -> Float3 {
        cross(N, normalize(cross(tangent, N)))
    }
}

impl TangentFloat3 for Dual3 {
    fn radial(generated: Dual3, axis: NodeTangentAxis) -> Dual3 {
        if axis == NODE_TANGENT_AXIS_X {
            make_float3_d(Dual1::default(), -(generated.z() - 0.5), generated.y() - 0.5)
        } else if axis == NODE_TANGENT_AXIS_Y {
            make_float3_d(-(generated.z() - 0.5), Dual1::default(), generated.x() - 0.5)
        } else {
            make_float3_d(-(generated.y() - 0.5), generated.x() - 0.5, Dual1::default())
        }
    }
    fn orthogonal(tangent: Dual3, N: Float3) -> Dual3 {
        cross(N, normalize(cross(tangent, N)))
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tangent<T>(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeTangent)
where
    T: TangentFloat3 + SafeNormalize<Output = T> + Normalize<Output = T>,
{
    let desc = find_attribute(kg, sd, node.attr as u64);

    let mut tangent: T;

    if node.direction_type == NODE_TANGENT_UVMAP {
        /* UV map */
        if !is_attribute_found(&desc) {
            stack_store(stack, node.tangent_offset, T::default());
            return;
        }
        if desc.type_ == NODE_ATTR_FLOAT2 {
            tangent = T::float2_attribute(kg, sd, desc).0;
        } else {
            tangent = primitive_surface_attribute(kg, sd, desc);
        }
    } else {
        /* radial */
        let generated: T;

        if !is_attribute_found(&desc) {
            generated = shading_position(sd);
        } else if desc.type_ == NODE_ATTR_FLOAT2 {
            generated = T::float2_attribute(kg, sd, desc).0;
        } else {
            generated = primitive_surface_attribute(kg, sd, desc);
        }

        tangent = T::radial(generated, node.axis);
    }

    object_normal_transform(kg, sd, &mut tangent);
    tangent = T::orthogonal(tangent, sd.N);
    stack_store(stack, node.tangent_offset, tangent);
}
