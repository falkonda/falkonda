/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/object.h`.
//!
//! All mesh primitives are part of an object. The same mesh may be instanced multiple times by different objects.
//!
//! If the mesh is not instanced multiple times, the object will not be explicitly stored as a primitive in the BVH,
//! rather the bare triangles are directly primitives in the BVH with world space locations applied, and the object ID is
//! looked up afterwards.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// Object attributes, for now a fixed size and contents
pub type ObjectTransform = i32;
pub const OBJECT_TRANSFORM: ObjectTransform = 0;
pub const OBJECT_INVERSE_TRANSFORM: ObjectTransform = 1;

pub type ObjectVectorTransform = i32;
pub const OBJECT_PASS_MOTION_PRE: ObjectVectorTransform = 0;
pub const OBJECT_PASS_MOTION_POST: ObjectVectorTransform = 1;

/// Object to world space transformation
#[inline(always)]
pub fn object_fetch_transform(kg: &KernelGlobals, object: i32, type_: ObjectTransform) -> Transform {
    if type_ == OBJECT_INVERSE_TRANSFORM {
        return kernel_data_fetch!(kg, objects, object).itfm;
    }
    kernel_data_fetch!(kg, objects, object).tfm
}

/// Object to world space transformation for motion vectors
#[inline(always)]
pub fn object_fetch_motion_pass_transform(kg: &KernelGlobals, object: i32, type_: ObjectVectorTransform) -> Transform {
    let offset = object * OBJECT_MOTION_PASS_SIZE + type_;
    kernel_data_fetch!(kg, object_motion_pass, offset)
}

/// Motion blurred object transformations
#[inline]
pub fn object_fetch_transform_motion(kg: &KernelGlobals, object: i32, time: f32) -> Transform {
    let motion_offset = kernel_data_fetch!(kg, objects, object).motion_offset;
    let motion = &kg.object_motion[motion_offset as usize..];
    let num_steps = kernel_data_fetch!(kg, objects, object).num_tfm_steps as i32;

    let mut tfm = Transform::default();
    transform_motion_array_interpolate(&mut tfm, motion, num_steps, time);

    tfm
}

#[inline]
pub fn object_fetch_transform_motion_test(
    kg: &KernelGlobals,
    object: i32,
    time: f32,
    itfm: Option<&mut Transform>,
) -> Transform {
    let object_flag = kernel_data_fetch!(kg, object_flag, object);
    if (object_flag & SD_OBJECT_MOTION) != 0 {
        /* if we do motion blur */
        let tfm = object_fetch_transform_motion(kg, object, time);

        if let Some(itfm) = itfm {
            *itfm = transform_inverse(tfm);
        }

        return tfm;
    }

    let tfm = object_fetch_transform(kg, object, OBJECT_TRANSFORM);
    if let Some(itfm) = itfm {
        *itfm = object_fetch_transform(kg, object, OBJECT_INVERSE_TRANSFORM);
    }

    tfm
}

/// Get transform matrix for shading point.
#[inline(always)]
pub fn object_get_transform(kg: &KernelGlobals, sd: &ShaderData) -> Transform {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        sd.ob_tfm_motion
    } else {
        object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM)
    }
}

#[inline(always)]
pub fn object_get_inverse_transform(kg: &KernelGlobals, sd: &ShaderData) -> Transform {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        sd.ob_itfm_motion
    } else {
        object_fetch_transform(kg, sd.object, OBJECT_INVERSE_TRANSFORM)
    }
}

#[inline(always)]
pub fn lamp_get_inverse_transform(kg: &KernelGlobals, klight: &KernelLight) -> Transform {
    object_fetch_transform(kg, klight.object_id, OBJECT_INVERSE_TRANSFORM)
}

/* `T` is `Float3` or `Dual3` (the original's functions are templates or exist twice). `transform_point_auto` and its
 * relatives are the plain functions on the processor. */

/// Transform position from object to world space
#[inline(always)]
pub fn object_position_transform<T: Transformable>(kg: &KernelGlobals, sd: &ShaderData, P: &mut T) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        *P = transform_point(&sd.ob_tfm_motion, *P);
        return;
    }

    let tfm = object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM);
    *P = transform_point(&tfm, *P);
}

/// Transform position from world to object space
#[inline(always)]
pub fn object_inverse_position_transform<T: Transformable>(kg: &KernelGlobals, sd: &ShaderData, P: &mut T) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        *P = transform_point(&sd.ob_itfm_motion, *P);
        return;
    }

    let tfm = object_fetch_transform(kg, sd.object, OBJECT_INVERSE_TRANSFORM);
    *P = transform_point(&tfm, *P);
}

/// Convenience wrapper that checks for OBJECT_NONE before transforming.
#[inline(always)]
pub fn object_inverse_position_transform_if_object<T: Transformable>(kg: &KernelGlobals, sd: &ShaderData, P: &mut T) {
    if sd.object != OBJECT_NONE {
        object_inverse_position_transform(kg, sd, P);
    }
}

/// Transform normal from world to object space
#[inline(always)]
pub fn object_inverse_normal_transform(kg: &KernelGlobals, sd: &ShaderData, N: &mut Float3) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        if sd.object != OBJECT_NONE {
            *N = safe_normalize(transform_direction_transposed(&sd.ob_tfm_motion, *N));
        }
        return;
    }

    if sd.object != OBJECT_NONE {
        let tfm = object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM);
        *N = safe_normalize(transform_direction_transposed(&tfm, *N));
    }
}

/// Transform normal from object to world space
#[inline(always)]
pub fn object_normal_transform<T: Transformable + SafeNormalize<Output = T> + Normalize<Output = T>>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    N: &mut T,
) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        *N = normalize(transform_direction_transposed(&sd.ob_itfm_motion, *N));
        return;
    }

    if sd.object != OBJECT_NONE {
        let tfm = object_fetch_transform(kg, sd.object, OBJECT_INVERSE_TRANSFORM);
        *N = normalize(transform_direction_transposed(&tfm, *N));
    }
}

#[inline(always)]
pub fn object_negative_scale_applied(object_flag: u32) -> bool {
    (object_flag & SD_OBJECT_NEGATIVE_SCALE) != 0 && (object_flag & SD_OBJECT_TRANSFORM_APPLIED) != 0
}

/// Transform direction vector from object to world space
#[inline(always)]
pub fn object_dir_transform(kg: &KernelGlobals, sd: &ShaderData, D: &mut Float3) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        *D = transform_direction(&sd.ob_tfm_motion, *D);
        return;
    }

    let tfm = object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM);
    *D = transform_direction(&tfm, *D);
}

/// Transform direction vector from world to object space
#[inline(always)]
pub fn object_inverse_dir_transform(kg: &KernelGlobals, sd: &ShaderData, D: &mut Float3) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        *D = transform_direction(&sd.ob_itfm_motion, *D);
        return;
    }

    let tfm = object_fetch_transform(kg, sd.object, OBJECT_INVERSE_TRANSFORM);
    *D = transform_direction(&tfm, *D);
}

/// Object center position
#[inline]
pub fn object_location(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
    if sd.object == OBJECT_NONE {
        return make_float3(0.0, 0.0, 0.0);
    }

    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        return make_float3(sd.ob_tfm_motion.x.w, sd.ob_tfm_motion.y.w, sd.ob_tfm_motion.z.w);
    }

    let tfm = object_fetch_transform(kg, sd.object, OBJECT_TRANSFORM);
    make_float3(tfm.x.w, tfm.y.w, tfm.z.w)
}

/// Color of the object
#[inline]
pub fn object_color(kg: &KernelGlobals, object: i32) -> Float3 {
    if object == OBJECT_NONE {
        return make_float3(0.0, 0.0, 0.0);
    }

    let kobject = &kernel_data_fetch!(kg, objects, object);
    make_float3(kobject.color[0], kobject.color[1], kobject.color[2])
}

/// Alpha of the object
#[inline]
pub fn object_alpha(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 0.0;
    }

    kernel_data_fetch!(kg, objects, object).alpha
}

/// Pass ID number of object
#[inline]
pub fn object_pass_id(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 0.0;
    }

    kernel_data_fetch!(kg, objects, object).pass_id
}

/// Light-group of object.
#[inline]
pub fn object_lightgroup(kg: &KernelGlobals, object: i32) -> i32 {
    if object == OBJECT_NONE {
        return LIGHTGROUP_NONE;
    }

    kernel_data_fetch!(kg, objects, object).lightgroup
}

/// Per object random number for shader variation
#[inline]
pub fn object_random_number(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 0.0;
    }

    kernel_data_fetch!(kg, objects, object).random_number
}

/// Particle ID from which this object was generated
#[inline]
pub fn object_particle_id(kg: &KernelGlobals, object: i32) -> i32 {
    if object == OBJECT_NONE {
        return 0;
    }

    kernel_data_fetch!(kg, objects, object).particle_index
}

/// Generated texture coordinate on surface from where object was instanced
#[inline]
pub fn object_dupli_generated(kg: &KernelGlobals, object: i32) -> Float3 {
    if object == OBJECT_NONE {
        return make_float3(0.0, 0.0, 0.0);
    }

    let kobject = &kernel_data_fetch!(kg, objects, object);
    make_float3(kobject.dupli_generated[0], kobject.dupli_generated[1], kobject.dupli_generated[2])
}

/// UV texture coordinate on surface from where object was instanced
#[inline]
pub fn object_dupli_uv(kg: &KernelGlobals, object: i32) -> Float3 {
    if object == OBJECT_NONE {
        return make_float3(0.0, 0.0, 0.0);
    }

    let kobject = &kernel_data_fetch!(kg, objects, object);
    make_float3(kobject.dupli_uv[0], kobject.dupli_uv[1], 0.0)
}

/// Volume density
#[inline]
pub fn object_volume_density(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 1.0;
    }

    let kobject = &kernel_data_fetch!(kg, objects, object);
    if (kobject.primitive_type & PRIMITIVE_TRIANGLE) != 0 {
        return kobject.mesh_volume().volume_density;
    }

    1.0
}

/// Pass ID for shader
#[inline]
pub fn shader_pass_id(kg: &KernelGlobals, sd: &ShaderData) -> i32 {
    kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).pass_id
}

/// Cryptomatte ID
#[inline]
pub fn object_cryptomatte_id(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 0.0;
    }

    kernel_data_fetch!(kg, objects, object).cryptomatte_object
}

#[inline]
pub fn object_cryptomatte_asset_id(kg: &KernelGlobals, object: i32) -> f32 {
    if object == OBJECT_NONE {
        return 0.0;
    }

    kernel_data_fetch!(kg, objects, object).cryptomatte_asset
}

/* Particle data from which object was instanced */

#[inline]
pub fn particle_index(kg: &KernelGlobals, particle: i32) -> u32 {
    kernel_data_fetch!(kg, particles, particle).index as u32
}

#[inline]
pub fn particle_age(kg: &KernelGlobals, particle: i32) -> f32 {
    kernel_data_fetch!(kg, particles, particle).age
}

#[inline]
pub fn particle_lifetime(kg: &KernelGlobals, particle: i32) -> f32 {
    kernel_data_fetch!(kg, particles, particle).lifetime
}

#[inline]
pub fn particle_size(kg: &KernelGlobals, particle: i32) -> f32 {
    kernel_data_fetch!(kg, particles, particle).size
}

#[inline]
pub fn particle_rotation(kg: &KernelGlobals, particle: i32) -> Float4 {
    kernel_data_fetch!(kg, particles, particle).rotation
}

#[inline]
pub fn particle_location(kg: &KernelGlobals, particle: i32) -> Float3 {
    kernel_data_fetch!(kg, particles, particle).location.into()
}

#[inline]
pub fn particle_velocity(kg: &KernelGlobals, particle: i32) -> Float3 {
    kernel_data_fetch!(kg, particles, particle).velocity.into()
}

#[inline]
pub fn particle_angular_velocity(kg: &KernelGlobals, particle: i32) -> Float3 {
    kernel_data_fetch!(kg, particles, particle).angular_velocity.into()
}

/* Object intersection in BVH */

#[inline(always)]
pub fn bvh_clamp_direction(dir: Float3) -> Float3 {
    let ooeps = 8.271806E-25;
    make_float3(
        if fabsf(dir.x) > ooeps { dir.x } else { copysignf(ooeps, dir.x) },
        if fabsf(dir.y) > ooeps { dir.y } else { copysignf(ooeps, dir.y) },
        if fabsf(dir.z) > ooeps { dir.z } else { copysignf(ooeps, dir.z) },
    )
}

#[inline(always)]
pub fn bvh_inverse_direction(dir: Float3) -> Float3 {
    reciprocal(dir)
}

/// Transform ray into object space to enter static object in BVH
#[inline(always)]
pub fn bvh_instance_push(
    kg: &KernelGlobals,
    object: i32,
    ray: &Ray,
    P: &mut Float3,
    dir: &mut Float3,
    idir: &mut Float3,
) {
    let tfm = &kernel_data_fetch!(kg, objects, object).itfm;

    *P = transform_point(tfm, ray.P);

    *dir = bvh_clamp_direction(transform_direction(tfm, ray.D));
    *idir = bvh_inverse_direction(*dir);
}

/// Transform ray into object space to enter motion blurred object in BVH
#[inline(always)]
pub fn bvh_instance_motion_push(
    kg: &KernelGlobals,
    object: i32,
    ray: &Ray,
    P: &mut Float3,
    dir: &mut Float3,
    idir: &mut Float3,
) {
    let mut tfm = Transform::default();
    object_fetch_transform_motion_test(kg, object, ray.time, Some(&mut tfm));

    *P = transform_point(&tfm, ray.P);

    *dir = bvh_clamp_direction(transform_direction(&tfm, ray.D));
    *idir = bvh_inverse_direction(*dir);
}

/// Transform ray to exit static object in BVH.
#[inline(always)]
pub fn bvh_instance_pop(ray: &Ray, P: &mut Float3, dir: &mut Float3, idir: &mut Float3) {
    *P = ray.P;
    *dir = bvh_clamp_direction(ray.D);
    *idir = bvh_inverse_direction(*dir);
}
