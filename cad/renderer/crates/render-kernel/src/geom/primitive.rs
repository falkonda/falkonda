/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/primitive.h`.
//!
//! Generic functions to look up mesh and volume primitive attributes for shading and render passes.

use render_math::*;

use crate::camera::camera::camera_motion_vector;
use crate::generic::Float3Type;
use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::geom::volume::{VolumeAttributeType, volume_attribute_float4, volume_attribute_value};
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// `primitive_surface_attribute<T>`: the types that a surface attribute can be read as, with and without derivatives.
pub trait SurfaceAttributeType: Copy {
    fn primitive_surface_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self;
}

/// Surface Attributes
///
/// Read geometry attributes for surface shading. This is distinct from volume
/// attributes for performance, mainly for GPU performance to avoid bringing in
/// heavy volume interpolation code.
#[inline(always)]
pub fn primitive_surface_attribute<T: SurfaceAttributeType>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    desc: AttributeDescriptor,
) -> T {
    T::primitive_surface_attribute(kg, sd, desc)
}

macro_rules! surface_attribute_type {
    ($($T:ty)+) => {$(
        impl SurfaceAttributeType for $T {
            #[inline(always)]
            fn primitive_surface_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self {
                if (desc.element & (ATTR_ELEMENT_OBJECT | ATTR_ELEMENT_MESH)) != 0 {
                    return attribute_data_fetch::<$T>(kg, desc.element, desc.offset);
                }

                if (sd.type_ & PRIMITIVE_TRIANGLE) != 0 {
                    return triangle_attribute::<$T>(kg, sd, desc);
                }
                make_zero::<$T>()
            }
        }

        impl SurfaceAttributeType for Dual<$T> {
            #[inline(always)]
            fn primitive_surface_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self {
                if (desc.element & (ATTR_ELEMENT_OBJECT | ATTR_ELEMENT_MESH)) != 0 {
                    return Dual::from_val(attribute_data_fetch::<$T>(kg, desc.element, desc.offset));
                }

                if (sd.type_ & PRIMITIVE_TRIANGLE) != 0 {
                    return triangle_attribute_dual::<$T>(kg, sd, desc);
                }
                make_zero::<Dual<$T>>()
            }
        }
    )+};
}
surface_attribute_type! { f32 Float2 Float3 Float4 Quaternion }

/// Set sd->N to the undisplaced normal. For smooth shading, use the stored undisplaced
/// normal attribute. For flat shading, compute the geometric face normal from undisplaced
/// triangle positions.
pub fn primitive_normal_set_undisplaced(kg: &KernelGlobals, sd: &mut ShaderData, position_undisplaced_offset: i32) {
    let mut N;

    if (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
        let ndesc = find_attribute(kg, sd, ATTR_STD_NORMAL_UNDISPLACED as u64);
        if !is_attribute_found(&ndesc) {
            return;
        }
        N = safe_normalize(primitive_surface_attribute::<Float3>(kg, sd, ndesc));
    } else {
        N = triangle_face_normal_undisplaced(kg, sd, position_undisplaced_offset);
    }

    object_normal_transform(kg, sd, &mut N);
    sd.N = if (sd.runtime_flag & SR_BACKFACING) != 0 { -N } else { N };
}

/* Volume Attributes
 *
 * Read geometry attributes for volume shading. This is distinct from surface
 * attributes for performance, mainly for GPU performance to avoid bringing in
 * heavy volume interpolation code. */

#[inline(always)]
pub fn primitive_is_volume_attribute(sd: &ShaderData) -> bool {
    sd.type_ == PRIMITIVE_VOLUME
}

/// `sd` gives and gets the random numbers for `stochastic`.
#[inline]
pub fn primitive_volume_attribute<T: VolumeAttributeType + MakeZero>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    desc: AttributeDescriptor,
    stochastic: bool,
) -> T {
    if primitive_is_volume_attribute(sd) {
        return volume_attribute_value::<T>(volume_attribute_float4(kg, sd, desc, stochastic));
    }
    make_zero::<T>()
}

/// Default UV coordinate
#[inline]
pub fn primitive_uv(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
    let desc = find_attribute(kg, sd, ATTR_STD_UV as u64);

    if !is_attribute_found(&desc) {
        return make_float3(0.0, 0.0, 0.0);
    }

    let uv = primitive_surface_attribute::<Float2>(kg, sd, desc);
    make_float3(uv.x, uv.y, 1.0)
}

/// PTEX coordinates.
#[inline]
pub fn primitive_ptex(kg: &KernelGlobals, sd: &ShaderData, uv: &mut Float2, face_id: &mut i32) -> bool {
    /* storing ptex data as attributes is not memory efficient but simple for tests */
    let desc_face_id = find_attribute(kg, sd, ATTR_STD_PTEX_FACE_ID as u64);
    let desc_uv = find_attribute(kg, sd, ATTR_STD_PTEX_UV as u64);

    if !is_attribute_found(&desc_face_id) || !is_attribute_found(&desc_uv) {
        return false;
    }

    let uv3 = primitive_surface_attribute::<Float3>(kg, sd, desc_uv);
    let face_id_f = primitive_surface_attribute::<f32>(kg, sd, desc_face_id);

    *uv = make_float2(uv3.x, uv3.y);
    *face_id = float_to_int(face_id_f);

    true
}

/// Surface tangent
pub fn primitive_tangent<T: PrimitiveTangent>(kg: &KernelGlobals, sd: &ShaderData) -> T {
    /* try to create spherical tangent from generated coordinates */
    let desc = find_attribute(kg, sd, ATTR_STD_GENERATED as u64);

    if is_attribute_found(&desc) {
        return T::from_generated(kg, sd, desc);
    }
    /* otherwise use surface derivatives */
    T::from_val(normalize(sd.dPdu))
}

/// What `primitive_tangent` does differently with and without derivatives.
pub trait PrimitiveTangent: Float3Type {
    fn from_generated(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self;
}

impl PrimitiveTangent for Float3 {
    fn from_generated(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self {
        let mut data = primitive_surface_attribute::<Float3>(kg, sd, desc);
        data = make_float3(-(data.y - 0.5), data.x - 0.5, 0.0);
        object_normal_transform(kg, sd, &mut data);
        cross(sd.N, normalize(cross(data, sd.N)))
    }
}

impl PrimitiveTangent for Dual3 {
    fn from_generated(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Self {
        let mut data = primitive_surface_attribute::<Dual3>(kg, sd, desc);
        data = make_float3_d(-(data.y() - 0.5), data.x() - 0.5, Dual1::default());
        object_normal_transform(kg, sd, &mut data);
        cross(sd.N, normalize(cross(data, sd.N)))
    }
}

/// Motion vector common
#[inline]
pub fn primitive_motion_position(kg: &KernelGlobals, sd: &ShaderData, offset: i32) -> Float3 {
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, sd.prim);
    let [v0, v1, v2] = tri_verts_fetch(kg, offset, tri_vindex);
    triangle_interpolate(sd.u, sd.v, v0, v1, v2)
}

#[inline]
pub fn primitive_motion_data_without_camera(
    kg: &KernelGlobals,
    sd: &ShaderData,
    motion_center: &mut Float3,
    motion_pre: &mut Float3,
    motion_post: &mut Float3,
) {
    *motion_center = sd.P;

    *motion_pre = *motion_center;
    *motion_post = *motion_center;

    /* deformation motion */
    let kobject = &kernel_data_fetch!(kg, objects, sd.object);
    let pos_offset = kobject.position_offset;
    let numverts = kobject.numverts;
    let num_motion_steps = kobject.num_geom_steps as i32;

    if (sd.object_flag & SD_OBJECT_HAS_VERTEX_MOTION) != 0 {
        /* Motion steps are stored after the center position in the dedicated position arrays. */
        let mut offset = pos_offset + numverts;
        *motion_pre = primitive_motion_position(kg, sd, offset);
        if num_motion_steps > 2 {
            offset += numverts;
            *motion_post = primitive_motion_position(kg, sd, offset);
        } else {
            object_inverse_position_transform(kg, sd, motion_post);
        }
    }

    /* object motion. note that depending on the mesh having motion vectors, this
     * transformation was set match the world/object space of motion_pre/post */
    let mut tfm;

    tfm = object_fetch_motion_pass_transform(kg, sd.object, OBJECT_PASS_MOTION_PRE);
    *motion_pre = transform_point(&tfm, *motion_pre);

    tfm = object_fetch_motion_pass_transform(kg, sd.object, OBJECT_PASS_MOTION_POST);
    *motion_post = transform_point(&tfm, *motion_post);
}

/// Motion vector for motion pass
#[inline]
pub fn primitive_motion_vector(kg: &KernelGlobals, sd: &ShaderData) -> Float4 {
    let (mut motion_center, mut motion_pre, mut motion_post) = (zero_float3(), zero_float3(), zero_float3());
    primitive_motion_data_without_camera(kg, sd, &mut motion_center, &mut motion_pre, &mut motion_post);

    camera_motion_vector(kg, motion_center, motion_pre, motion_post)
}

/// Motion vector for denoising backward motion pass
#[inline]
pub fn primitive_motion_vector_backward_depth_delta(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
    let (mut motion_center, mut motion_pre, mut motion_post) = (zero_float3(), zero_float3(), zero_float3());
    primitive_motion_data_without_camera(kg, sd, &mut motion_center, &mut motion_pre, &mut motion_post);

    /* Get camera-space vectors for linear depth delta. */
    let mut tfm = &kg.data.cam.worldtocamera;
    let motion_center_cam = transform_point(tfm, motion_center);
    tfm = &kg.data.cam.motion_pass_pre;
    let motion_pre_cam = transform_point(tfm, motion_pre);

    let motion = camera_motion_vector(kg, motion_center, motion_pre, motion_post);

    let linear_depth_delta_pre = motion_pre_cam.z - motion_center_cam.z;

    make_float3(motion.x, motion.y, linear_depth_delta_pre)
}

/// Motion vector for reflections
#[inline]
pub fn project_reflection(reflector_P: Float3, reflector_N: Float3, P: Float3) -> Float3 {
    /* See Ray Tracing Gems chapter 32.4.3 Reflection Motion Vectors */

    let reflector_to_o = P - reflector_P;
    let N = if dot(reflector_N, reflector_to_o) < 0.0 { -reflector_N } else { reflector_N };
    let (mut T, mut B) = (zero_float3(), zero_float3());
    make_orthonormals(N, &mut T, &mut B);

    let P_o = to_local(reflector_to_o, T, B, N);

    let z_o = max(P_o.z, 1e-5);
    let x_o = P_o.x;
    let y_o = P_o.y;
    let inverse_f = 0.0;
    let z_i = 1.0 / (inverse_f - 1.0 / z_o);
    let x_i = -(z_i / z_o) * x_o;
    let y_i = -(z_i / z_o) * y_o;

    reflector_P + to_global(make_float3(x_i, y_i, z_i), T, B, N)
}

#[inline]
pub fn primitive_motion_vector_reflection(
    kg: &KernelGlobals,
    reflector_P: Float3,
    reflector_N: Float3,
    sd: &ShaderData,
) -> Float4 {
    let (mut motion_center, mut motion_pre, mut motion_post) = (zero_float3(), zero_float3(), zero_float3());
    primitive_motion_data_without_camera(kg, sd, &mut motion_center, &mut motion_pre, &mut motion_post);

    /* TODO: This does not handle cases where the reflector is moving. */
    motion_center = project_reflection(reflector_P, reflector_N, motion_center);
    motion_pre = project_reflection(reflector_P, reflector_N, motion_pre);
    motion_post = project_reflection(reflector_P, reflector_N, motion_post);

    camera_motion_vector(kg, motion_center, motion_pre, motion_post)
}
