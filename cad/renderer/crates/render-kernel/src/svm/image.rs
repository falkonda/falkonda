/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/image.h`.

use render_math::*;

use crate::camera::projection::*;
use crate::generic::Float3Type;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::image::*;

fn svm_image_texture(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    id: i32,
    uv: Dual2,
    flags: u32,
    missing_rgba: Float4,
) -> Float4 {
    let mut r = kernel_image_interp_with_udim(kg, sd, id, uv, missing_rgba);
    let alpha = r.w;

    if (flags & NODE_IMAGE_ALPHA_UNASSOCIATE as u32) != 0 && alpha != 1.0 && alpha != 0.0 {
        r /= alpha;
        r.w = alpha;
    }

    if (flags & NODE_IMAGE_COMPRESS_AS_SRGB as u32) != 0 {
        r = color_srgb_to_linear_v4(r);
    }

    r
}

/// `Float3` and `Dual3` as coordinates of an image. The original makes a `dual2` of the result in every case.
pub trait ImageCoordinate: Float3Type + StackLoad<SVMStackOffset> {
    fn into_dual3(self) -> Dual3;
    fn image_map_to_sphere(self) -> Dual2;
    fn image_map_to_tube(self) -> Dual2;
    fn image_flat(self) -> Dual2;
    fn environment_equirectangular(self) -> Dual2;
    fn environment_mirrorball(self) -> Dual2;
    /// `(co - make_float3(0.5f, 0.5f, 0.5f)) * 2.0f`
    fn remap_square(self) -> Self;
    fn safe_normalized(self) -> Self;
}

impl ImageCoordinate for Float3 {
    #[inline(always)]
    fn into_dual3(self) -> Dual3 {
        Dual3::from_val(self)
    }
    #[inline(always)]
    fn image_map_to_sphere(self) -> Dual2 {
        Dual2::from_val(map_to_sphere(self))
    }
    #[inline(always)]
    fn image_map_to_tube(self) -> Dual2 {
        Dual2::from_val(map_to_tube(self))
    }
    #[inline(always)]
    fn image_flat(self) -> Dual2 {
        Dual2::from_val(self.into())
    }
    #[inline(always)]
    fn environment_equirectangular(self) -> Dual2 {
        Dual2::from_val(direction_to_equirectangular(self))
    }
    #[inline(always)]
    fn environment_mirrorball(self) -> Dual2 {
        Dual2::from_val(direction_to_mirrorball(self))
    }
    #[inline(always)]
    fn remap_square(self) -> Float3 {
        (self - make_float3(0.5, 0.5, 0.5)) * 2.0
    }
    #[inline(always)]
    fn safe_normalized(self) -> Float3 {
        safe_normalize(self)
    }
}

impl ImageCoordinate for Dual3 {
    #[inline(always)]
    fn into_dual3(self) -> Dual3 {
        self
    }
    #[inline(always)]
    fn image_map_to_sphere(self) -> Dual2 {
        map_to_sphere(self)
    }
    #[inline(always)]
    fn image_map_to_tube(self) -> Dual2 {
        map_to_tube(self)
    }
    #[inline(always)]
    fn image_flat(self) -> Dual2 {
        self.into()
    }
    #[inline(always)]
    fn environment_equirectangular(self) -> Dual2 {
        direction_to_equirectangular(self)
    }
    #[inline(always)]
    fn environment_mirrorball(self) -> Dual2 {
        direction_to_mirrorball(self)
    }
    #[inline(always)]
    fn remap_square(self) -> Dual3 {
        (self - make_float3(0.5, 0.5, 0.5)) * 2.0
    }
    #[inline(always)]
    fn safe_normalized(self) -> Dual3 {
        safe_normalize(self)
    }
}

/* Remap coordinate from 0..1 box to -1..-1 */
fn texco_remap_square<T: ImageCoordinate>(co: T) -> T {
    co.remap_square()
}

fn svm_node_tex_image_mapping<T: ImageCoordinate>(co: T, proj: u32) -> Dual2 {
    if proj == NODE_IMAGE_PROJ_SPHERE {
        return texco_remap_square(co).image_map_to_sphere();
    }
    if proj == NODE_IMAGE_PROJ_TUBE {
        return texco_remap_square(co).image_map_to_tube();
    }
    co.image_flat()
}

fn missing_rgba(stack: &SVMStack, missing: SVMInputFloat3, missing_alpha: SVMInputFloat) -> Float4 {
    let missing: Float3 = stack_load(stack, missing);
    let missing_alpha: f32 = stack_load(stack, missing_alpha);
    make_float4_3(missing, missing_alpha)
}

fn store_rgba(stack: &mut SVMStack, out_offset: SVMStackOffset, alpha_offset: SVMStackOffset, f: Float4) {
    if stack_valid(out_offset) {
        stack_store_float3(stack, out_offset, f.into());
    }
    if stack_valid(alpha_offset) {
        stack_store_float(stack, alpha_offset, f.w);
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_image<T: ImageCoordinate>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeTexImage,
) {
    let missing = missing_rgba(stack, node.missing, node.missing_alpha);

    let co: T = stack_load(stack, node.co);
    let tex_co = svm_node_tex_image_mapping(co, node.projection);
    let f = svm_image_texture(kg, sd, node.id, tex_co, node.flags as u32, missing);

    store_rgba(stack, node.out_offset, node.alpha_offset, f);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_image_box<T: ImageCoordinate>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeTexImageBox,
) {
    /* get object space normal */
    let mut N = sd.N;
    object_inverse_normal_transform(kg, sd, &mut N);

    /* project from direction vector to barycentric coordinates in triangles */
    let signed_N = N;

    N = fabs(N);
    N /= N.x + N.y + N.z;

    /* basic idea is to think of this as a triangle, each corner representing
     * one of the 3 faces of the cube. in the corners we have single textures,
     * in between we blend between two textures, and in the middle we a blend
     * between three textures.
     *
     * The `Nxyz` values are the barycentric coordinates in an equilateral
     * triangle, which in case of blending, in the middle has a smaller
     * equilateral triangle where 3 textures blend. this divides things into
     * 7 zones, with an `if()` test for each zone. */

    let mut weight = make_float3(0.0, 0.0, 0.0);
    let blend = node.blend;
    let limit = 0.5 * (1.0 + blend);

    /* first test for corners with single texture */
    if N.x > limit * (N.x + N.y) && N.x > limit * (N.x + N.z) {
        weight.x = 1.0;
    } else if N.y > limit * (N.x + N.y) && N.y > limit * (N.y + N.z) {
        weight.y = 1.0;
    } else if N.z > limit * (N.x + N.z) && N.z > limit * (N.y + N.z) {
        weight.z = 1.0;
    } else if blend > 0.0 {
        /* in case of blending, test for mixes between two textures */
        if N.z < (1.0 - limit) * (N.y + N.x) {
            weight.x = N.x / (N.x + N.y);
            weight.x = saturatef((weight.x - 0.5 * (1.0 - blend)) / blend);
            weight.y = 1.0 - weight.x;
        } else if N.x < (1.0 - limit) * (N.y + N.z) {
            weight.y = N.y / (N.y + N.z);
            weight.y = saturatef((weight.y - 0.5 * (1.0 - blend)) / blend);
            weight.z = 1.0 - weight.y;
        } else if N.y < (1.0 - limit) * (N.x + N.z) {
            weight.x = N.x / (N.x + N.z);
            weight.x = saturatef((weight.x - 0.5 * (1.0 - blend)) / blend);
            weight.z = 1.0 - weight.x;
        } else {
            /* last case, we have a mix between three */
            weight.x = ((2.0 - limit) * N.x + (limit - 1.0)) / (2.0 * limit - 1.0);
            weight.y = ((2.0 - limit) * N.y + (limit - 1.0)) / (2.0 * limit - 1.0);
            weight.z = ((2.0 - limit) * N.z + (limit - 1.0)) / (2.0 * limit - 1.0);
        }
    } else {
        /* Desperate mode, no valid choice anyway, fall back to one side. */
        weight.x = 1.0;
    }

    /* now fetch textures */
    let mut f = zero_float4();

    let missing = missing_rgba(stack, node.missing, node.missing_alpha);

    let co = stack_load::<T, _>(stack, node.co).into_dual3();
    let flags = node.flags as u32;

    /* Map so that no textures are flipped, rotation is somewhat arbitrary. */
    if weight.x > 0.0 {
        let uv = make_float2_d(if signed_N.x < 0.0 { 1.0 - co.y() } else { co.y() }, co.z());
        f += weight.x * svm_image_texture(kg, sd, node.id, uv, flags, missing);
    }
    if weight.y > 0.0 {
        let uv = make_float2_d(if signed_N.y > 0.0 { 1.0 - co.x() } else { co.x() }, co.z());
        f += weight.y * svm_image_texture(kg, sd, node.id, uv, flags, missing);
    }
    if weight.z > 0.0 {
        let uv = make_float2_d(if signed_N.z > 0.0 { 1.0 - co.y() } else { co.y() }, co.x());
        f += weight.z * svm_image_texture(kg, sd, node.id, uv, flags, missing);
    }

    store_rgba(stack, node.out_offset, node.alpha_offset, f);
}

fn svm_node_tex_environment_projection<T: ImageCoordinate>(co: T, proj: u32) -> Dual2 {
    let co = co.safe_normalized();
    if proj == 0 {
        return co.environment_equirectangular();
    }
    co.environment_mirrorball()
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_environment<T: ImageCoordinate>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeTexEnvironment,
) {
    let missing = missing_rgba(stack, node.missing, node.missing_alpha);

    let co: T = stack_load(stack, node.co);
    let uv = svm_node_tex_environment_projection(co, node.projection);
    let f = svm_image_texture(kg, sd, node.id, uv, node.flags as u32, missing);

    store_rgba(stack, node.out_offset, node.alpha_offset, f);
}
