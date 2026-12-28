/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_surface.h`.
//!
//! The shadow path that belongs to a path is `state.shadow`, the one for ambient occlusion `state.ao`; the functions
//! that branch them off fill them in place.

use render_math::*;

use crate::bvh::util::*;
use crate::closure::bsdf::*;
use crate::closure::bsdf_ray_portal::*;
use crate::features::*;
use crate::film::data_passes::*;
use crate::film::denoising_passes::*;
use crate::film::light_passes::*;
use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::shader_data::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::shadow_linking::*;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::integrator::subsurface::*;
use crate::integrator::surface_shader::*;
use crate::integrator::volume_stack::*;
use crate::kernel_data_fetch;
use crate::light::common::*;
use crate::light::light::*;
use crate::light::sample::*;
use crate::sample::mapping::*;
use crate::svm::types::*;
use crate::types::*;
use crate::util::differential::*;

#[inline(always)]
pub fn integrate_surface_shader_setup(kg: &KernelGlobals, state: &IntegratorState, sd: &mut ShaderData) {
    let mut isect = Intersection::default();
    integrator_state_read_isect(state, &mut isect);

    let mut ray = Ray::default();
    integrator_state_read_ray(state, &mut ray);

    shader_setup_from_ray(kg, sd, &ray, &isect);

    shader_setup_wavelength(kg, sd, state);
}

#[inline(always)]
pub fn integrate_surface_ray_offset(kg: &KernelGlobals, sd: &ShaderData, ray_P: Float3, ray_D: Float3) -> Float3 {
    /* No ray offset needed for other primitive types. */
    if (sd.type_ & PRIMITIVE_TRIANGLE) == 0 {
        return ray_P;
    }

    /* Self intersection tests already account for the case where a ray hits the
     * same primitive. However precision issues can still cause neighboring
     * triangles to be hit. Here we test if the ray-triangle intersection with
     * the same primitive would miss, implying that a neighboring triangle would
     * be hit instead.
     *
     * This relies on triangle intersection to be watertight, and the object inverse
     * object transform to match the one used by ray intersection exactly.
     *
     * Potential improvements:
     * - It appears this happens when either barycentric coordinates are small,
     *   or dot(sd->Ng, ray_D)  is small. Detect such cases and skip test?
     * - Instead of ray offset, can we tweak P to lie within the triangle?
     */

    let mut verts = [zero_float3(); 3];
    if sd.type_ == PRIMITIVE_TRIANGLE {
        triangle_vertices(kg, sd.object, sd.prim, &mut verts);
    } else {
        debug_assert!(sd.type_ == PRIMITIVE_MOTION_TRIANGLE);
        motion_triangle_vertices(kg, sd.object, sd.prim, sd.time, &mut verts);
    }

    let mut local_ray_P = ray_P;
    let mut local_ray_D = ray_D;

    if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        let itfm = object_get_inverse_transform(kg, sd);
        local_ray_P = transform_point(&itfm, local_ray_P);
        local_ray_D = transform_direction(&itfm, local_ray_D);
    }

    if ray_triangle_intersect_self(local_ray_P, local_ray_D, &verts) {
        return ray_P;
    }
    ray_offset(ray_P, sd.Ng)
}

#[inline(always)]
fn integrate_surface_holdout(
    kg: &KernelGlobals,
    state: &IntegratorState,
    sd: &mut ShaderData,
    render_buffer: &mut [f32],
) -> bool {
    /* Write holdout transparency to render buffer and stop if fully holdout. */
    let path_flag = state.path.flag;

    if ((sd.runtime_flag & SR_HOLDOUT) != 0 || (sd.object_flag & SD_OBJECT_HOLDOUT_MASK) != 0)
        && (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) != 0
    {
        let holdout_weight = surface_shader_apply_holdout(sd);
        let throughput: Spectrum = state.path.throughput.into();
        let transparent = average(holdout_weight * throughput);
        film_write_holdout(kg, state, path_flag, transparent, render_buffer);
        if isequal(holdout_weight, one_spectrum()) {
            return false;
        }
    }

    true
}

#[inline(always)]
fn integrate_surface_emission(kg: &KernelGlobals, state: &IntegratorState, sd: &ShaderData, render_buffer: &mut [f32]) {
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0
        && !light_link_object_match(kg, light_link_receiver_forward(kg, state), sd.object)
    {
        return;
    }

    /* Indirect emission of shadow-linked emissive surfaces is done via shadow rays to dedicated
     * light sources. */
    if (kg.data.kernel_features & KERNEL_FEATURE_SHADOW_LINKING) != 0
        && (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0
        && kernel_data_fetch!(kg, objects, sd.object).shadow_set_membership != LIGHT_LINK_MASK_ALL
    {
        return;
    }

    /* Evaluate emissive closure. */
    let L = surface_shader_emission(sd);

    let mis_weight = light_sample_mis_weight_forward_surface(kg, state, path_visibility, path_flag, sd);

    film_write_surface_emission(kg, state, L, mis_weight, render_buffer, object_lightgroup(kg, sd.object));
}

/// `sc` is the place of the closure in `sd`. Returns a `ClosureLabel`.
fn integrate_surface_ray_portal(kg: &KernelGlobals, state: &mut IntegratorState, sd: &ShaderData, sc: usize) -> i32 {
    let portal = &sd.closure[sc];
    let pc: RayPortalClosure = portal.get();

    let mut sum_sample_weight = 0.0;
    for sc in &sd.closure[..sd.num_closure as usize] {
        if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
            sum_sample_weight += sc.sample_weight;
        }
    }
    if sum_sample_weight <= 0.0 {
        return LABEL_NONE;
    }

    if len_squared(sd.P - pc.P) > 1e-9 {
        /* if the ray origin is changed, unset the current object,
         * so we can potentially hit the same polygon again */
        state.isect.object = OBJECT_NONE;
        state.ray.P = pc.P.into();
    } else {
        state.ray.P = integrate_surface_ray_offset(kg, sd, pc.P, pc.D).into();
    }
    state.ray.D = pc.D.into();
    state.ray.tmin = 0.0;
    state.ray.tmax = FLT_MAX;
    state.ray.dP = differential_make_compact(sd.dP);

    let pick_pdf = portal.sample_weight / sum_sample_weight;
    state.path.throughput *= portal.weight / pick_pdf;

    let label = LABEL_TRANSMIT | LABEL_RAY_PORTAL;
    path_state_next(kg, state, label, sd.runtime_flag);

    label
}

/// Branch off a shadow path (`state.shadow`) and initialize common part of it.
/// THe common is between the surface shading and configuration of a special shadow ray for the
/// shadow linking.
#[inline]
pub fn integrate_direct_light_shadow_init_common(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    ray: &Ray,
    bsdf_spectrum: Spectrum,
    light_group: i32,
    mnee_vertex_count: i32,
    constant_light_shader: bool,
) {
    let next_kernel = if constant_light_shader {
        DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW
    } else {
        DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE
    };

    /* Branch off shadow kernel. */
    if mnee_vertex_count > 0 {
        /* Reuse shadow path that was already allocated by intersect_mnee. */
        integrator_shadow_path_next(&mut state.shadow, DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING, next_kernel);
    } else {
        integrator_shadow_path_init(kg, state, next_kernel, false);
    }
    let IntegratorState { path, volume_stack, shadow: shadow_state, .. } = state;

    /* Copy volume stack and enter/exit volume. */
    integrator_state_copy_volume_stack_to_shadow(kg, shadow_state, volume_stack);

    /* Write shadow ray and associated state to global memory. */
    integrator_state_write_shadow_ray(shadow_state, ray);
    integrator_state_write_shadow_ray_self(shadow_state, ray);

    /* Copy state from main path to shadow path. */
    let unlit_throughput: Spectrum = path.throughput.into();
    let shadow_path = &mut shadow_state.shadow_path;
    shadow_path.throughput = (unlit_throughput * bsdf_spectrum).into();

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_TREE) == 0 {
        shadow_path.bsdf_eval_average = average(bsdf_spectrum);
    }

    let mut transmission_bounce = path.transmission_bounce;
    let mut diffuse_bounce = path.diffuse_bounce;
    let mut bounce = path.bounce;
    if mnee_vertex_count > 0 {
        transmission_bounce = transmission_bounce.wrapping_add((mnee_vertex_count - 1) as u16);
        diffuse_bounce = diffuse_bounce.wrapping_add(1);
        bounce = bounce.wrapping_add(mnee_vertex_count as u16);
    }

    shadow_path.render_pixel_index = path.render_pixel_index;
    shadow_path.rng_offset = path.rng_offset;
    shadow_path.rng_pixel = path.rng_pixel;
    shadow_path.sample = path.sample;

    shadow_path.transparent_bounce = path.transparent_bounce;
    shadow_path.volume_bounds_bounce = path.volume_bounds_bounce;
    shadow_path.glossy_bounce = path.glossy_bounce;
    shadow_path.transmission_bounce = transmission_bounce;
    shadow_path.diffuse_bounce = diffuse_bounce;
    shadow_path.bounce = bounce;

    if (kg.data.kernel_features & KERNEL_FEATURE_NODE_PORTAL) != 0 {
        shadow_path.portal_bounce = path.portal_bounce;
    }

    /* Write Light-group, +1 as light-group is int but we need to encode into a uint8_t. */
    shadow_path.lightgroup = (light_group + 1) as u8;
}

/// Path tracing: sample point on light and evaluate light shader, then
/// queue shadow ray to be traced.
fn integrate_surface_direct_light(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    sd: &ShaderData,
    rng_state: &RNGState,
) -> ShaderEvalResult {
    /* Test if there is a light or BSDF that needs direct light. */
    if !(kg.data.integrator.use_direct_light != 0 && (sd.runtime_flag & SR_BSDF_HAS_EVAL) != 0) {
        return SHADER_EVAL_EMPTY;
    }

    let mut ls = LightSample::default();
    let mut mnee_vertex_count = 0;

    if (kg.data.kernel_features & KERNEL_FEATURE_MNEE) != 0 && (state.path.mnee & PATH_MNEE_SAMPLED) != 0 {
        /* MNEE already sampled a light and caustics casters. */
        integrator_state_read_mnee(state, &mut ls, &mut mnee_vertex_count);
    } else {
        /* Sample position on a light. */
        let path_flag = state.path.flag;
        let bounce = state.path.bounce as i32;
        let rand_light = path_state_rng_3D(kg, rng_state, PRNG_LIGHT);

        if !light_sample_from_position(
            kg,
            rand_light,
            sd.time,
            sd.P,
            sd.N,
            light_link_receiver_nee(kg, sd),
            sd.runtime_flag,
            bounce,
            path_flag,
            &mut ls,
        ) {
            return SHADER_EVAL_EMPTY;
        }
    }

    debug_assert!(ls.pdf != 0.0);

    let is_transmission = dot(ls.D, sd.N) < 0.0;

    if ls.prim != PRIM_NONE && ls.prim == sd.prim && ls.object == sd.object {
        /* Skip self intersection if light direction lies in the same hemisphere as the geometric
         * normal. */
        if dot(ls.D, if is_transmission { -sd.Ng } else { sd.Ng }) > 0.0 {
            return SHADER_EVAL_EMPTY;
        }
    }

    /* On a caustic caster, a caustic light's contribution is delivered to receivers by
     * MNEE and does not need to be computed again here. */
    if (kg.data.kernel_features & KERNEL_FEATURE_MNEE) != 0
        && mnee_vertex_count == 0
        && is_transmission
        && (sd.object_flag & SD_OBJECT_CAUSTICS_CASTER) != 0
        && ls.type_ != LIGHT_TRIANGLE
        && kernel_data_fetch!(kg, lights, ls.prim).use_caustics != 0
    {
        return SHADER_EVAL_EMPTY;
    }

    /* Evaluate constant part of light shader, rest will optionally be done in another kernel. */
    let mut light_shader_eval = zero_spectrum();
    let is_constant_light_shader = light_sample_shader_eval_nee_constant(
        kg,
        ls.shader,
        ls.prim,
        ls.type_ != LIGHT_TRIANGLE,
        &mut light_shader_eval,
    );

    /* Evaluate BSDF. */
    let mut bsdf_eval = BsdfEval::default();
    let mut avg_roughness_squared = 0.0;
    let bsdf_pdf = surface_shader_bsdf_eval(kg, sd, ls.D, &mut bsdf_eval, ls.shader as u32, &mut avg_roughness_squared);

    let mut ray = Ray::default();

    if mnee_vertex_count > 0 {
        light_shader_eval *= integrator_state_read_mnee_throughput(state);
        bsdf_eval_mul(&mut bsdf_eval, light_shader_eval);

        if bsdf_eval_is_zero(&bsdf_eval) {
            return SHADER_EVAL_EMPTY;
        }

        integrator_state_read_mnee_ray(state, &ls, &mut ray);
    } else {
        let mis_weight = light_sample_mis_weight_nee(kg, ls.pdf, bsdf_pdf);
        bsdf_eval_mul(&mut bsdf_eval, light_shader_eval * ls.eval_fac / ls.pdf * mis_weight);

        /* Path termination for constant light shader. */
        if is_constant_light_shader && (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_TREE) == 0 {
            let terminate = path_state_rng_light_termination(kg, rng_state);
            if light_sample_terminate(kg, &mut bsdf_eval, terminate) {
                return SHADER_EVAL_EMPTY;
            }
        }
        /* For non-constant light shader, probabilistic termination happens in
         * SHADE_LIGHT_NEE when the full contribution is known. */
        else if bsdf_eval_is_zero(&bsdf_eval) {
            return SHADER_EVAL_EMPTY;
        }

        /* Create shadow ray. */
        light_sample_to_surface_shadow_ray(kg, sd, &ls, &mut ray);

        /* Widen ray differences, with same logic as forward sampling to ensure
         * both MIS strategies converge to the same result. */
        ray.dD = bsdf_widen_dD(kg, state.ray.dD, avg_roughness_squared);
    }

    if ray.self_.object != OBJECT_NONE {
        ray.P = integrate_surface_ray_offset(kg, sd, ray.P, ray.D);
    }

    /* Branch off shadow kernel. */
    integrate_direct_light_shadow_init_common(
        kg,
        state,
        &ray,
        bsdf_eval_sum(&bsdf_eval),
        ls.group,
        mnee_vertex_count,
        is_constant_light_shader,
    );
    let IntegratorState { path, shadow: shadow_state, .. } = state;

    if is_transmission {
        volume_stack_enter_exit(kg, shadow_state, sd);
    }

    let mut shadow_flag = path.flag;

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 {
        let pass_diffuse_weight;
        let pass_glossy_weight;

        if (shadow_flag & PATH_RAY_ANY_PASS) != 0 {
            /* Indirect bounce, use weights from earlier surface or volume bounce. */
            pass_diffuse_weight = path.pass_diffuse_weight;
            pass_glossy_weight = path.pass_glossy_weight;
        } else {
            /* Direct light, use BSDFs at this bounce. */
            shadow_flag |= PATH_RAY_SURFACE_PASS;
            pass_diffuse_weight = bsdf_eval_pass_diffuse_weight(&bsdf_eval);
            pass_glossy_weight = bsdf_eval_pass_glossy_weight(&bsdf_eval);
        }

        shadow_state.shadow_path.pass_diffuse_weight = pass_diffuse_weight;
        shadow_state.shadow_path.pass_glossy_weight = pass_glossy_weight;
    }

    shadow_state.shadow_path.visibility = path.visibility;
    shadow_state.shadow_path.flag = shadow_flag;

    SHADER_EVAL_OK
}

/// Path tracing: bounce off or through surface with new direction. Returns a `ClosureLabel`.
#[inline(always)]
fn integrate_surface_bsdf_bssrdf_bounce(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    sd: &ShaderData,
    rng_state: &RNGState,
) -> i32 {
    /* Sample BSDF or BSSRDF. */
    if (sd.runtime_flag & (SR_BSDF | SR_BSSRDF)) == 0 {
        return LABEL_NONE;
    }

    let mut rand_bsdf = path_state_rng_3D(kg, rng_state, PRNG_SURFACE_BSDF);
    let sc = surface_shader_bsdf_bssrdf_pick(sd, &mut rand_bsdf);
    let sc_type = sd.closure[sc].type_;

    /* BSSRDF closure, we schedule subsurface intersection kernel. */
    if CLOSURE_IS_BSSRDF(sc_type) {
        return subsurface_bounce(kg, state, sd, sc);
    }
    if CLOSURE_IS_RAY_PORTAL(sc_type) {
        return integrate_surface_ray_portal(kg, state, sd, sc);
    }

    /* BSDF closure, sample direction. */
    let mut bsdf_pdf = 0.0;
    let mut bsdf_eval = BsdfEval::default();
    let mut bsdf_wo = zero_float3();

    let mut bsdf_sampled_roughness = make_float2(1.0, 1.0);
    let mut bsdf_eta = 1.0;

    let mut bsdf_avg_roughness_squared = 0.0;

    let label = surface_shader_bsdf_sample_closure(
        kg,
        sd,
        sc,
        rand_bsdf,
        &mut bsdf_eval,
        &mut bsdf_wo,
        &mut bsdf_pdf,
        &mut bsdf_sampled_roughness,
        &mut bsdf_eta,
        &mut bsdf_avg_roughness_squared,
    );

    if bsdf_pdf == 0.0 || bsdf_eval_is_zero(&bsdf_eval) {
        return LABEL_NONE;
    }
    let mis_pdf = bsdf_pdf;
    let unguided_bsdf_pdf = bsdf_pdf;

    if (label & LABEL_TRANSPARENT) != 0 {
        /* Only need to modify start distance for transparent. */
        state.ray.tmin = intersection_t_offset(sd.ray_length);
    } else {
        /* Setup ray with changed origin and direction. */
        let D = normalize(bsdf_wo);
        state.ray.P = integrate_surface_ray_offset(kg, sd, sd.P, D).into();
        state.ray.D = D.into();
        state.ray.tmin = 0.0;
        state.ray.tmax = FLT_MAX;
        state.ray.dP = differential_make_compact(sd.dP);

        /* Widen ray differences, with same logic as NEE sampling to ensure
         * both MIS strategies converge to the same result. */
        state.ray.dD = bsdf_widen_dD(kg, state.ray.dD, bsdf_avg_roughness_squared);
    }

    /* Update throughput. */
    let bsdf_weight = bsdf_eval_sum(&bsdf_eval) / bsdf_pdf;
    state.path.throughput *= bsdf_weight;

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 && state.path.bounce == 0 {
        state.path.pass_diffuse_weight = bsdf_eval_pass_diffuse_weight(&bsdf_eval);
        state.path.pass_glossy_weight = bsdf_eval_pass_glossy_weight(&bsdf_eval);
    }

    /* Update path state */
    if (label & LABEL_TRANSPARENT) == 0 {
        let min_ray_pdf = state.path.min_ray_pdf;
        state.path.mis_ray_pdf = mis_pdf;
        state.path.mis_origin_n = sd.N.into();
        state.path.min_ray_pdf = fminf(unguided_bsdf_pdf, min_ray_pdf);

        if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) != 0 {
            state.path.mis_ray_object = sd.object;
        }
    }

    path_state_next(kg, state, label, sd.runtime_flag);

    label
}

#[inline(always)]
fn integrate_surface_volume_only_bounce(state: &mut IntegratorState, sd: &ShaderData) -> i32 {
    if !path_state_volume_next(state) {
        return LABEL_NONE;
    }

    /* Only modify start distance. */
    state.ray.tmin = intersection_t_offset(sd.ray_length);

    LABEL_TRANSMIT | LABEL_TRANSPARENT
}

#[inline(always)]
fn integrate_surface_terminate(state: &mut IntegratorState, path_flag: u32) -> bool {
    let continuation_probability =
        if (path_flag & PATH_RAY_TERMINATE_ON_NEXT_SURFACE) != 0 { 0.0 } else { state.path.continuation_probability };
    if continuation_probability == 0.0 {
        return true;
    }
    if continuation_probability != 1.0 {
        state.path.throughput /= continuation_probability;
    }

    false
}

#[inline(always)]
fn integrate_surface_ao(kg: &KernelGlobals, state: &mut IntegratorState, sd: &ShaderData, rng_state: &RNGState) {
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    if (kg.data.kernel_features & KERNEL_FEATURE_AO_ADDITIVE) == 0
        && (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0
    {
        return;
    }

    /* Skip AO for paths that were split off for shadow catchers to avoid double-counting. */
    if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    let rand_bsdf = path_state_rng_2D(kg, rng_state, PRNG_SURFACE_BSDF);

    let mut ao_N = zero_float3();
    let ao_weight = surface_shader_ao(sd, kg.data.integrator.ao_additive_factor, &mut ao_N);

    let mut ao_D = zero_float3();
    let mut ao_pdf = 0.0;
    sample_cos_hemisphere(ao_N, rand_bsdf, &mut ao_D, &mut ao_pdf);

    let mut skip_self = true;

    let mut ray = Ray { P: shadow_ray_offset(kg, sd, ao_D, &mut skip_self), D: ao_D, ..Default::default() };
    if skip_self {
        ray.P = integrate_surface_ray_offset(kg, sd, ray.P, ray.D);
    }
    ray.tmin = 0.0;
    ray.tmax = kg.data.integrator.ao_bounces_distance;
    ray.time = sd.time;
    ray.self_.object = if skip_self { sd.object } else { OBJECT_NONE };
    ray.self_.prim = if skip_self { sd.prim } else { PRIM_NONE };
    ray.self_.light_object = OBJECT_NONE;
    ray.self_.light_prim = PRIM_NONE;
    ray.dP = differential_zero_compact();
    ray.dD = differential_zero_compact();

    /* Branch off shadow kernel. */
    integrator_shadow_path_init(kg, state, DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW, true);
    let IntegratorState { path, volume_stack, ao: shadow_state, .. } = state;

    /* Copy volume stack and enter/exit volume. */
    integrator_state_copy_volume_stack_to_shadow(kg, shadow_state, volume_stack);

    /* Write shadow ray and associated state to global memory. */
    integrator_state_write_shadow_ray(shadow_state, &ray);
    integrator_state_write_shadow_ray_self(shadow_state, &ray);

    /* Copy state from main path to shadow path. */
    let throughput = Spectrum::from(path.throughput) * surface_shader_alpha(sd);
    let shadow_path = &mut shadow_state.shadow_path;
    shadow_path.throughput = throughput.into();

    shadow_path.render_pixel_index = path.render_pixel_index;
    shadow_path.rng_offset = path.rng_offset;
    shadow_path.rng_pixel = path.rng_pixel;
    shadow_path.sample = path.sample;
    shadow_path.visibility = path.visibility;
    shadow_path.flag = path.flag | PATH_RAY_SHADOW_FOR_AO;
    shadow_path.bounce = path.bounce;
    shadow_path.transparent_bounce = path.transparent_bounce;
    shadow_path.volume_bounds_bounce = path.volume_bounds_bounce;

    if (kg.data.kernel_features & KERNEL_FEATURE_AO_ADDITIVE) != 0 {
        shadow_path.unshadowed_throughput = ao_weight.into();
    }
}

/// Returns a `ClosureLabel`.
fn integrate_surface<const NODE_FEATURE_MASK: u64>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    render_buffer: &mut [f32],
) -> i32 {
    /* Setup shader data. */
    let mut sd = ShaderData::new();
    integrate_surface_shader_setup(kg, state, &mut sd);

    let continue_path_label;

    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    /* Skip most work for volume bounding surface. */
    if (sd.shader_flag & SD_HAS_ONLY_VOLUME) == 0 {
        /* Can skip shader evaluation for BSSRDF exit point without bump mapping. */
        if (path_flag & PATH_RAY_SUBSURFACE) == 0 || (sd.shader_flag & SD_HAS_BSSRDF_BUMP) != 0 {
            /* Evaluate shader. */
            surface_shader_eval::<NODE_FEATURE_MASK, IntegratorState>(
                kg,
                state,
                &mut sd,
                render_buffer,
                path_visibility,
                path_flag,
                false,
            );
        }

        if (sd.runtime_flag & SR_CACHE_MISS) != 0 {
            return LABEL_CACHE_MISS;
        }

        if (sd.runtime_flag & SR_BSDF_HAS_DISPERSION) != 0 {
            update_path_throughput_for_dispersion(kg, state, sd.rand_wavelength);
        }

        if (path_flag & PATH_RAY_SUBSURFACE) != 0 {
            /* When coming from inside subsurface scattering, setup a diffuse
             * closure to perform lighting at the exit point. */
            subsurface_shader_data_setup(kg, &mut sd);
            state.path.flag &= !PATH_RAY_SUBSURFACE;
        } else {
            /* Filter closures. */
            surface_shader_prepare_closures(kg, state, &mut sd, path_visibility);

            /* Evaluate holdout. */
            if !integrate_surface_holdout(kg, state, &mut sd, render_buffer) {
                return LABEL_NONE;
            }

            /* Write emission. */
            if (sd.runtime_flag & SR_EMISSION) != 0 {
                integrate_surface_emission(kg, state, &sd, render_buffer);
            }

            /* Perform path termination. Most paths have already been terminated in
             * the intersect_closest kernel, this is just for emission and for dividing
             * throughput by the probability at the right moment.
             *
             * Also ensure we don't do it twice for SSS at both the entry and exit point. */
            if integrate_surface_terminate(state, path_flag) {
                return LABEL_NONE;
            }

            /* Write render passes. */
            film_write_data_passes(kg, state, path_flag, &sd, render_buffer);

            film_write_denoising_features_surface(kg, state, path_flag, &sd, render_buffer);
        }

        /* Load random number state. */
        let mut rng_state = RNGState::default();
        path_state_rng_load(state, &mut rng_state);

        /* Direct light. */
        let result = integrate_surface_direct_light(kg, state, &sd, &rng_state);
        if result == SHADER_EVAL_CACHE_MISS {
            return LABEL_CACHE_MISS;
        }

        /* Ambient occlusion pass. */
        if (kg.data.kernel_features & KERNEL_FEATURE_AO) != 0 {
            integrate_surface_ao(kg, state, &sd, &rng_state);
        }

        continue_path_label = integrate_surface_bsdf_bssrdf_bounce(kg, state, &sd, &rng_state);
    } else {
        if integrate_surface_terminate(state, path_flag) {
            return LABEL_NONE;
        }

        film_write_denoising_features_surface_volume(kg, state, path_flag, &sd, render_buffer);

        continue_path_label = integrate_surface_volume_only_bounce(state, &sd);
    }

    if (continue_path_label & LABEL_TRANSMIT) != 0 {
        /* Enter/Exit volume. */
        volume_stack_enter_exit(kg, state, &sd);
    }

    continue_path_label
}

#[inline(always)]
pub fn integrator_shade_surface_next_kernel<const CURRENT_KERNEL: DeviceKernel>(state: &mut IntegratorState) {
    if (state.path.flag & PATH_RAY_SUBSURFACE) != 0 {
        integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE);
    } else {
        debug_assert!(state.ray.tmax != 0.0);
        integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST);
    }
}

/// The original's template `integrator_shade_surface<node_feature_mask, current_kernel>`.
#[inline(always)]
fn integrator_shade_surface_impl<const NODE_FEATURE_MASK: u64, const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    render_buffer: &mut [f32],
) {
    let continue_path_label = integrate_surface::<NODE_FEATURE_MASK>(kg, state, render_buffer);
    /* The processor loads images before it renders. */
    debug_assert!(continue_path_label != LABEL_CACHE_MISS);

    /* Cleanup MNEE flag and shadow path if it was not reused for shadow trace. */
    if (kg.data.kernel_features & KERNEL_FEATURE_MNEE) != 0 && (state.path.mnee & PATH_MNEE_SAMPLED) != 0 {
        state.path.mnee &= !PATH_MNEE_SAMPLED;

        let shadow_state = &mut state.shadow;
        if shadow_state.shadow_path.queued_kernel as DeviceKernel == DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING {
            integrator_shadow_path_terminate(shadow_state, DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING);
        }
    }

    if continue_path_label == LABEL_NONE {
        integrator_path_terminate(kg, state, render_buffer, CURRENT_KERNEL);
        return;
    }

    /* No need to cast shadow linking rays at a transparent bounce: the lights will be accumulated
     * via the main path in this case. BSSRDF bounces continue with intersect_subsurface. */
    if (continue_path_label & (LABEL_TRANSPARENT | LABEL_SUBSURFACE_SCATTER)) == 0
        && shadow_linking_schedule_intersection_kernel::<CURRENT_KERNEL>(kg, state)
    {
        return;
    }

    integrator_shade_surface_next_kernel::<CURRENT_KERNEL>(state);
}

/// `integrator_shade_surface` with the original's default template arguments: no nodes that trace rays.
pub fn integrator_shade_surface(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    integrator_shade_surface_impl::<
        { KERNEL_FEATURE_NODE_MASK_SURFACE & !KERNEL_FEATURE_NODE_RAYTRACE },
        DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE,
    >(kg, state, render_buffer);
}

pub fn integrator_shade_surface_raytrace(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    integrator_shade_surface_impl::<KERNEL_FEATURE_NODE_MASK_SURFACE, DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE>(
        kg,
        state,
        render_buffer,
    );
}
