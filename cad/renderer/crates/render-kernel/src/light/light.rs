/* SPDX-FileCopyrightText: 2010-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/light.h`.

use render_math::*;

use crate::features::*;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::kernel_data_fetch;
use crate::light::area::*;
use crate::light::background::*;
use crate::light::common::*;
use crate::light::point::*;
use crate::light::spot::*;
use crate::light::sun::*;
use crate::light::triangle::*;
use crate::sample::lcg::*;
use crate::types::*;

/* Light info. */

#[inline(always)]
pub fn light_select_reached_max_bounces(kg: &KernelGlobals, index: i32, bounce: i32) -> bool {
    bounce as f32 > kernel_data_fetch!(kg, lights, index).max_bounces
}

/* Light linking. */

#[inline(always)]
pub fn light_link_receiver_nee(kg: &KernelGlobals, sd: &ShaderData) -> i32 {
    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) == 0 {
        return OBJECT_NONE;
    }

    sd.object
}

#[inline(always)]
pub fn light_link_receiver_forward(kg: &KernelGlobals, state: &IntegratorState) -> i32 {
    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) == 0 {
        return OBJECT_NONE;
    }

    state.path.mis_ray_object
}

#[inline(always)]
pub fn light_link_object_match(kg: &KernelGlobals, receiver: i32, emitter: i32) -> bool {
    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) == 0 {
        return true;
    }

    debug_assert!(emitter != OBJECT_NONE);
    debug_assert!(receiver != OBJECT_NONE);

    let set_membership = kernel_data_fetch!(kg, objects, emitter).light_set_membership;
    let receiver_set = kernel_data_fetch!(kg, objects, receiver).receiver_light_set;
    (1_u64.wrapping_shl(receiver_set as u32) & set_membership) != 0
}

/// Sample point on an individual light.
/// `light_sample<in_volume_segment>(kg, lamp, rand, P, N, runtime_flags, path_flag, ls)`
#[inline(always)]
pub fn light_sample<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    lamp: i32,
    rand: Float2,
    P: Float3,
    N: Float3,
    runtime_flags: i32,
    path_flag: u32,
    ls: &mut LightSample,
) -> bool {
    let klight = &kernel_data_fetch!(kg, lights, lamp);
    if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 && (klight.shader_id & SHADER_EXCLUDE_SHADOW_CATCHER) != 0 {
        return false;
    }

    let type_: LightType = klight.type_;
    ls.type_ = type_;
    ls.shader = klight.shader_id;
    ls.object = klight.object_id;
    ls.prim = lamp;
    ls.group = object_lightgroup(kg, ls.object);

    if IN_VOLUME_SEGMENT && (type_ == LIGHT_SUN || type_ == LIGHT_BACKGROUND) {
        /* Distant lights in a volume get a dummy sample, position will not actually
         * be used in that case. Only when sampling from a specific scatter position
         * do we actually need to evaluate these. */
        ls.P = zero_float3();
        ls.Ng = zero_float3().into();
        ls.D = zero_float3();
        ls.pdf = 1.0;
        ls.eval_fac = 0.0;
        ls.t = FLT_MAX;
        return true;
    }

    if type_ == LIGHT_SUN {
        if !sun_light_sample(klight, rand, ls) {
            return false;
        }
    } else if type_ == LIGHT_BACKGROUND {
        /* infinite area light (e.g. light dome or env light) */
        let D = -background_light_sample(kg, P, rand, &mut ls.pdf);

        ls.P = D;
        ls.Ng = D.into();
        ls.D = -D;
        ls.t = FLT_MAX;
        ls.eval_fac = 1.0;
    } else if type_ == LIGHT_SPOT {
        if !spot_light_sample::<IN_VOLUME_SEGMENT>(kg, klight, rand, P, N, runtime_flags, ls) {
            return false;
        }
    } else if type_ == LIGHT_POINT {
        if !point_light_sample(klight, rand, P, N, runtime_flags, ls) {
            return false;
        }
    } else {
        /* area light */
        if !area_light_sample::<IN_VOLUME_SEGMENT>(klight, rand, P, ls) {
            return false;
        }
    }

    IN_VOLUME_SEGMENT || (ls.pdf > 0.0)
}

/// Sample a point on the chosen emitter.
/// `light_sample<in_volume_segment>(kg, rand_light, time, P, N, object_receiver, runtime_flags, bounce, path_flag, ls)`
pub fn light_sample_emitter<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    rand_light: Float3,
    time: f32,
    P: Float3,
    N: Float3,
    object_receiver: i32,
    runtime_flags: i32,
    bounce: i32,
    path_flag: u32,
    ls: &mut LightSample,
) -> bool {
    /* The first two dimensions of the Sobol sequence have better stratification, use them to sample
     * position on the light. */
    let rand = make_float2(rand_light.x, rand_light.y);

    let prim;
    let visibility_flag;
    let object_id;
    if kg.data.integrator.use_light_tree != 0 {
        let kemitter = &kernel_data_fetch!(kg, light_tree_emitters, ls.emitter_id);
        prim = kemitter.light().id;
        visibility_flag = kemitter.visibility_flag;
        object_id = if prim >= 0 { ls.object } else { kemitter.object_id };
    } else {
        let kdistribution = &kernel_data_fetch!(kg, light_distribution, ls.emitter_id);
        prim = kdistribution.prim;
        object_id = kdistribution.object_id;
        visibility_flag = kdistribution.visibility_flag;
    }

    if !light_link_object_match(kg, object_receiver, object_id) {
        return false;
    }

    if prim >= 0 {
        /* Mesh light. */

        /* Exclude synthetic meshes from shadow catcher pass. */
        if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0
            && (kernel_data_fetch!(kg, object_flag, object_id) & SD_OBJECT_SHADOW_CATCHER) == 0
        {
            return false;
        }

        if !triangle_light_sample::<IN_VOLUME_SEGMENT>(kg, prim, object_id, rand, time, ls, P) {
            return false;
        }
        ls.shader |= visibility_flag;
    } else {
        let light = !prim;

        if light_select_reached_max_bounces(kg, light, bounce) {
            return false;
        }

        if !light_sample::<IN_VOLUME_SEGMENT>(kg, light, rand, P, N, runtime_flags, path_flag, ls) {
            return false;
        }
    }

    ls.pdf *= ls.pdf_selection;
    IN_VOLUME_SEGMENT || (ls.pdf > 0.0)
}

/* Intersect ray with individual light. */

/// Returns the total number of hits (the input num_hits plus the number of the new intersections).
#[inline(always)]
fn lights_intersect_impl<const IS_MAIN_PATH: bool>(
    kg: &KernelGlobals,
    ray: &Ray,
    isect: &mut Intersection,
    last_prim: i32,
    last_object: i32,
    last_type: i32,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    path_mnee: u8,
    receiver_forward: i32,
    lcg_state: &mut u32,
    mut num_hits: i32,
) -> i32 {
    let is_indirect_ray = (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0;

    for lamp in 0..kg.data.integrator.num_lights {
        let klight = &kernel_data_fetch!(kg, lights, lamp);
        let object = klight.object_id;

        if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0 {
            if (klight.shader_id & SHADER_EXCLUDE_CAMERA) != 0 {
                continue;
            }
        } else {
            if (klight.shader_id & SHADER_USE_MIS) == 0 {
                continue;
            }

            /* This path should have been resolved with mnee, it will
             * generate a firefly for small lights since it is improbable. */
            if (path_mnee & PATH_MNEE_CULL_LIGHT_CONNECTION) != 0 && klight.use_caustics != 0 {
                continue;
            }
        }

        if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 && (klight.shader_id & SHADER_EXCLUDE_SHADOW_CATCHER) != 0 {
            continue;
        }

        /* For the main path exclude shadow-linked lights if intersecting with an indirect light ray.
         * Those lights are handled via dedicated light intersect and shade kernels.
         * For the shadow path used for the dedicated light shading ignore all non-shadow-linked
         * lights. */
        if (kg.data.kernel_features & KERNEL_FEATURE_SHADOW_LINKING) != 0 {
            if IS_MAIN_PATH {
                if is_indirect_ray
                    && kernel_data_fetch!(kg, objects, object).shadow_set_membership != LIGHT_LINK_MASK_ALL
                {
                    continue;
                }
            } else if kernel_data_fetch!(kg, objects, object).shadow_set_membership == LIGHT_LINK_MASK_ALL {
                continue;
            }
        }

        /* Light linking. */
        if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0 && !light_link_object_match(kg, receiver_forward, object)
        {
            continue;
        }

        let type_: LightType = klight.type_;
        let mut t = 0.0;

        if type_ == LIGHT_SPOT {
            if !spot_light_intersect(klight, ray, &mut t) {
                continue;
            }
        } else if type_ == LIGHT_POINT {
            if !point_light_intersect(klight, ray, &mut t) {
                continue;
            }
        } else if type_ == LIGHT_AREA {
            if !area_light_intersect(klight, ray, &mut t) {
                continue;
            }
        } else if type_ == LIGHT_SUN {
            if IS_MAIN_PATH || ray.tmax != FLT_MAX {
                continue;
            }
            if !sun_light_intersect(klight, ray, &mut t) {
                continue;
            }
        } else {
            continue;
        }

        /* Avoid self-intersections. */
        if last_prim == lamp && last_object == object && last_type == PRIMITIVE_LAMP {
            continue;
        }

        num_hits += 1;

        if !IS_MAIN_PATH {
            /* The non-main rays are only raced by the dedicated light kernel, after the shadow linking
             * feature check. */
            debug_assert!((kg.data.kernel_features & KERNEL_FEATURE_SHADOW_LINKING) != 0);

            if (isect.prim != PRIM_NONE) && (lcg_step_float(lcg_state) > 1.0 / num_hits as f32) {
                continue;
            }
        } else if t >= isect.t {
            continue;
        }

        isect.t = t;
        isect.u = 0.0;
        isect.v = 0.0;
        isect.type_ = PRIMITIVE_LAMP;
        isect.prim = lamp;
        isect.object = object;
    }

    num_hits
}

/// Lights intersection for the main path.
/// Intersects spot, point, and area lights. Returns whether `isect` holds a hit.
pub fn lights_intersect(
    kg: &KernelGlobals,
    state: &IntegratorState,
    ray: &Ray,
    isect: &mut Intersection,
    last_prim: i32,
    last_object: i32,
    last_type: i32,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) -> bool {
    let path_mnee = state.path.mnee;
    let receiver_forward = light_link_receiver_forward(kg, state);

    lights_intersect_impl::<true>(
        kg,
        ray,
        isect,
        last_prim,
        last_object,
        last_type,
        path_visibility,
        path_flag,
        path_mnee,
        receiver_forward,
        &mut 0,
        0,
    );

    isect.prim != PRIM_NONE
}

/// Lights intersection for the shadow linking.
/// Intersects spot, point, area, and sun lights.
///
/// Returns the total number of hits (the input num_hits plus the number of the new intersections).
pub fn lights_intersect_shadow_linked(
    kg: &KernelGlobals,
    ray: &Ray,
    isect: &mut Intersection,
    last_prim: i32,
    last_object: i32,
    last_type: i32,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    receiver_forward: i32,
    lcg_state: &mut u32,
    num_hits: i32,
) -> i32 {
    lights_intersect_impl::<false>(
        kg,
        ray,
        isect,
        last_prim,
        last_object,
        last_type,
        path_visibility,
        path_flag,
        PATH_MNEE_NONE,
        receiver_forward,
        lcg_state,
        num_hits,
    )
}

/* Setup light sample from intersection. */

/// Whether `light_eval_from_intersection()` uses the shading normal, so callers can skip
/// fetching it otherwise.
#[inline(always)]
pub fn light_eval_from_intersection_uses_normal(klight: &KernelLight) -> bool {
    let type_: LightType = klight.type_;
    (type_ == LIGHT_SPOT || type_ == LIGHT_POINT) && klight.spot().is_sphere != 0
}

pub fn light_eval_from_intersection(
    kg: &KernelGlobals,
    isect: &Intersection,
    ray_P: Float3,
    ray_D: Float3,
    N: Float3,
    path_flag: u32,
) -> LightEval {
    let klight = &kernel_data_fetch!(kg, lights, isect.prim);
    let type_: LightType = klight.type_;

    if type_ == LIGHT_SPOT {
        return spot_light_eval_from_intersection(kg, klight, ray_P, ray_D, isect.t, N, path_flag);
    }
    if type_ == LIGHT_POINT {
        return point_light_eval_from_intersection(klight, ray_P, ray_D, isect.t, N, path_flag);
    }
    if type_ == LIGHT_AREA {
        return area_light_eval_from_intersection(klight, ray_P, ray_D, isect.t);
    }

    debug_assert!(false, "Invalid lamp type in light_eval_from_intersection");
    LightEval::default()
}

/// Get light coordinates from position on light.
pub fn light_normal_uv_from_position(
    kg: &KernelGlobals,
    klight: &KernelLight,
    P: Float3,
    D: Float3,
    Ng: &mut Float3,
    uv: &mut Float2,
) {
    let type_: LightType = klight.type_;

    if type_ == LIGHT_SPOT {
        *Ng = if klight.spot().is_sphere != 0 { normalize(P - Float3::from(klight.co)) } else { -D };
        let local_ray = spot_light_to_local(kg, klight, -D);
        *uv = spot_light_uv(local_ray, klight.spot().half_cot_half_spot_angle);
    } else if type_ == LIGHT_POINT {
        *Ng = if klight.spot().is_sphere != 0 { normalize(P - Float3::from(klight.co)) } else { -D };
        *uv = point_light_uv(kg, klight, *Ng);
    } else if type_ == LIGHT_AREA {
        *Ng = klight.area().dir.into();
        *uv = area_light_uv(klight, P);
    } else if type_ == LIGHT_SUN {
        *Ng = -D;
        *uv = sun_light_uv(kg, klight, D);
    } else {
        debug_assert!(false);
    }
}
