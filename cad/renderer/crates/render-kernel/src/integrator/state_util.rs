/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/state_util.h`.
//!
//! `IntegratorGenericState` stands for the original's functions that exist for a path, a shadow path and "no path"
//! (`IntegratorBakeState`), and for its templates over the state's type.

use render_math::*;

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::RNGState;
use crate::integrator::state::*;
use crate::light::common::LightSample;
use crate::sample::lcg::lcg_state_init;
use crate::types::*;

/* Ray */

#[inline(always)]
pub fn integrator_state_write_ray(state: &mut IntegratorState, ray: &Ray) {
    state.ray.P = ray.P.into();
    state.ray.D = ray.D.into();
    state.ray.tmin = ray.tmin;
    state.ray.tmax = ray.tmax;
    state.ray.time = ray.time;
    state.ray.dP = ray.dP;
    state.ray.dD = ray.dD;
}

/// `ray.self_` is not part of the state, it stays as it is.
#[inline(always)]
pub fn integrator_state_read_ray(state: &IntegratorState, ray: &mut Ray) {
    ray.P = state.ray.P.into();
    ray.D = state.ray.D.into();
    ray.tmin = state.ray.tmin;
    ray.tmax = state.ray.tmax;
    ray.time = state.ray.time;
    ray.dP = state.ray.dP;
    ray.dD = state.ray.dD;
}

/* Shadow Ray */

#[inline(always)]
pub fn integrator_state_write_shadow_ray(state: &mut IntegratorShadowState, ray: &Ray) {
    state.shadow_ray.P = ray.P.into();
    state.shadow_ray.D = ray.D.into();
    state.shadow_ray.tmin = ray.tmin;
    state.shadow_ray.tmax = ray.tmax;
    state.shadow_ray.time = ray.time;
    state.shadow_ray.dP = ray.dP;
    state.shadow_ray.dD = ray.dD;
}

/// `ray.self_` is read by `integrator_state_read_shadow_ray_self`.
#[inline(always)]
pub fn integrator_state_read_shadow_ray(state: &IntegratorShadowState, ray: &mut Ray) {
    ray.P = state.shadow_ray.P.into();
    ray.D = state.shadow_ray.D.into();
    ray.tmin = state.shadow_ray.tmin;
    ray.tmax = state.shadow_ray.tmax;
    ray.time = state.shadow_ray.time;
    ray.dP = state.shadow_ray.dP;
    ray.dD = state.shadow_ray.dD;
}

/// There is a bit of implicit knowledge about the way how the kernels are invoked and what the
/// state is actually storing. Special logic here is needed because the intersect_shadow kernel
/// might be called multiple times. This happens when the total number of intersections by the
/// ray (shadow_path.packed_num_hits) exceeds INTEGRATOR_SHADOW_ISECT_SIZE.
///
/// Writing of the shadow_ray.self to the state happens only during the shadow ray setup, and
/// the shadow_isect array gets overwritten by the intersect_shadow kernel. It is important to
/// preserve the exact values of the light_object and light_prim for all invocations of the
/// intersect_shadow kernel. Hence they are written to dedicated fields in the state.
///
/// The self.object and self.prim are kept at the latest handled intersection: during shadow path
/// branch-off it matches the main ray.self. For the consecutive calls of the intersect_shadow
/// kernels it comes from the furthest intersection (the last element of the shadow_isect). So we
/// use INTEGRATOR_SHADOW_ISECT_SIZE - 1 index for both writing and reading. This utilizes
/// knowledge that intersect_shadow kernel is only called for either initial intersection, or when
/// the number of ray intersections exceeds the shadow_isect size.
#[inline(always)]
pub fn integrator_state_write_shadow_ray_self(state: &mut IntegratorShadowState, ray: &Ray) {
    state.shadow_isect[INTEGRATOR_SHADOW_ISECT_SIZE - 1].object = ray.self_.object;
    state.shadow_isect[INTEGRATOR_SHADOW_ISECT_SIZE - 1].prim = ray.self_.prim;
    state.shadow_ray.self_light_object = ray.self_.light_object;
    state.shadow_ray.self_light_prim = ray.self_.light_prim;
}

#[inline(always)]
pub fn integrator_state_read_shadow_ray_self(state: &IntegratorShadowState, ray: &mut Ray) {
    ray.self_.object = state.shadow_isect[INTEGRATOR_SHADOW_ISECT_SIZE - 1].object;
    ray.self_.prim = state.shadow_isect[INTEGRATOR_SHADOW_ISECT_SIZE - 1].prim;
    ray.self_.light_object = state.shadow_ray.self_light_object;
    ray.self_.light_prim = state.shadow_ray.self_light_prim;
}

/* Intersection */

#[inline(always)]
pub fn integrator_state_write_isect(state: &mut IntegratorState, isect: &Intersection) {
    state.isect = *isect;
}

#[inline(always)]
pub fn integrator_state_read_isect(state: &IntegratorState, isect: &mut Intersection) {
    *isect = state.isect;
}

/* Volume stack */

#[inline(always)]
pub fn integrator_state_read_volume_stack(state: &IntegratorState, i: i32) -> VolumeStack {
    state.volume_stack[i as usize]
}

#[inline(always)]
pub fn integrator_state_write_volume_stack(state: &mut IntegratorState, i: i32, entry: VolumeStack) {
    state.volume_stack[i as usize] = entry;
}

#[inline(always)]
pub fn integrator_state_volume_stack_is_empty(kg: &KernelGlobals, state: &IntegratorState) -> bool {
    if (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0 {
        state.volume_stack[0].shader == SHADER_NONE
    } else {
        true
    }
}

/// Copies up to and including the entry with SHADER_NONE that ends the stack.
#[inline(always)]
fn copy_volume_stack(to: &mut [VolumeStack], from: &[VolumeStack]) {
    let mut index = 0;
    loop {
        to[index] = from[index];
        if from[index].shader == SHADER_NONE {
            break;
        }
        index += 1;
    }
}

/// The original's parameters are `(kg, shadow_state, state)`. `shadow_state` is always a part of a state here, so the
/// two are given as their parts: `integrator_state_copy_volume_stack_to_shadow(kg, &mut state.shadow, &state.volume_stack)`.
#[inline(always)]
pub fn integrator_state_copy_volume_stack_to_shadow(
    kg: &KernelGlobals,
    shadow_state: &mut IntegratorShadowState,
    volume_stack: &[VolumeStack; INTEGRATOR_VOLUME_STACK_SIZE],
) {
    if (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0 {
        copy_volume_stack(&mut shadow_state.shadow_volume_stack, volume_stack);
    }
}

#[inline(always)]
pub fn integrator_state_copy_volume_stack(kg: &KernelGlobals, to_state: &mut IntegratorState, state: &IntegratorState) {
    if (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0 {
        copy_volume_stack(&mut to_state.volume_stack, &state.volume_stack);
    }
}

#[inline(always)]
pub fn integrator_state_read_shadow_volume_stack(state: &IntegratorShadowState, i: i32) -> VolumeStack {
    state.shadow_volume_stack[i as usize]
}

#[inline(always)]
pub fn integrator_state_shadow_volume_stack_is_empty(kg: &KernelGlobals, state: &IntegratorShadowState) -> bool {
    if (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0 {
        state.shadow_volume_stack[0].shader == SHADER_NONE
    } else {
        true
    }
}

#[inline(always)]
pub fn integrator_state_write_shadow_volume_stack(state: &mut IntegratorShadowState, i: i32, entry: VolumeStack) {
    state.shadow_volume_stack[i as usize] = entry;
}

/* Shadow Intersection */

#[inline(always)]
pub fn integrator_state_write_shadow_isect(state: &mut IntegratorShadowState, isect: &Intersection, index: i32) {
    state.shadow_isect[index as usize] = *isect;
}

#[inline(always)]
pub fn integrator_state_read_shadow_isect(state: &IntegratorShadowState, isect: &mut Intersection, index: i32) {
    *isect = state.shadow_isect[index as usize];
}

const _: () = assert!(INTEGRATOR_SHADOW_ISECT_SIZE > 1, "Light and self intersection must not overlap");

/// Intersection with a light, for shadow rays traced towards a light.
#[inline(always)]
pub fn integrator_state_write_shadow_light_isect(state: &mut IntegratorShadowState, isect: &Intersection) {
    integrator_state_write_shadow_isect(state, isect, 0);
}

#[inline(always)]
pub fn integrator_state_read_shadow_light_isect(state: &IntegratorShadowState, isect: &mut Intersection) {
    integrator_state_read_shadow_isect(state, isect, 0);
}

/* MNEE. The shadow state that holds the light sample is always `state.shadow` on the processor. */

const _: () = assert!(INTEGRATOR_SHADOW_ISECT_SIZE >= 3);

pub fn integrator_state_write_mnee(
    state: &mut IntegratorState,
    ls: &LightSample,
    ray: &Ray,
    mnee_vertex_count: i32,
    mnee_throughput: Spectrum,
    mnee_wo: Float3,
) {
    let shadow_state = &mut state.shadow;

    shadow_state.shadow_isect[0].t = ls.P.x;
    shadow_state.shadow_isect[0].u = ls.P.y;
    shadow_state.shadow_isect[0].v = ls.P.z;
    shadow_state.shadow_isect[1].t = mnee_wo.x;
    shadow_state.shadow_isect[1].u = mnee_wo.y;
    shadow_state.shadow_isect[1].v = mnee_wo.z;
    shadow_state.shadow_ray.tmin = ls.t;
    shadow_state.shadow_ray.tmax = ls.pdf;
    shadow_state.shadow_isect[2].t = ls.eval_fac;
    shadow_state.shadow_ray.self_light_object = ls.object;
    shadow_state.shadow_ray.self_light_prim = ls.prim;
    shadow_state.shadow_isect[0].object = ls.shader;
    shadow_state.shadow_isect[0].prim = ls.group + 1;
    shadow_state.shadow_isect[0].type_ = ls.type_;
    shadow_state.shadow_isect[1].prim = mnee_vertex_count;
    shadow_state.shadow_path.throughput = mnee_throughput.into();

    shadow_state.shadow_ray.D = ls.D.into();
    shadow_state.shadow_ray.P = ray.P.into();
    shadow_state.shadow_ray.dP = ray.dP;
    shadow_state.shadow_ray.dD = ray.dD;
    shadow_state.shadow_isect[1].object = ray.self_.object;
    shadow_state.shadow_isect[1].type_ = ray.self_.prim;

    state.path.mnee |= PATH_MNEE_SAMPLED;
}

pub fn integrator_state_read_mnee(state: &IntegratorState, ls: &mut LightSample, mnee_vertex_count: &mut i32) {
    let shadow_state = &state.shadow;

    ls.P = make_float3(shadow_state.shadow_isect[0].t, shadow_state.shadow_isect[0].u, shadow_state.shadow_isect[0].v);
    ls.D = make_float3(shadow_state.shadow_isect[1].t, shadow_state.shadow_isect[1].u, shadow_state.shadow_isect[1].v);
    ls.t = shadow_state.shadow_ray.tmin;
    ls.pdf = shadow_state.shadow_ray.tmax;
    ls.eval_fac = shadow_state.shadow_isect[2].t;
    ls.object = shadow_state.shadow_ray.self_light_object;
    ls.prim = shadow_state.shadow_ray.self_light_prim;
    ls.shader = shadow_state.shadow_isect[0].object;
    ls.group = shadow_state.shadow_isect[0].prim - 1;
    ls.type_ = shadow_state.shadow_isect[0].type_;
    ls.pdf_selection = 0.0;
    ls.emitter_id = EMITTER_NONE;
    *mnee_vertex_count = shadow_state.shadow_isect[1].prim;
}

pub fn integrator_state_read_mnee_ray(state: &IntegratorState, ls: &LightSample, ray: &mut Ray) {
    let shadow_state = &state.shadow;

    ray.P = shadow_state.shadow_ray.P.into();
    if ls.t == FLT_MAX {
        ray.D = shadow_state.shadow_ray.D.into();
        ray.tmax = ls.t;
    } else {
        ray.D = ls.P - ray.P;
        ray.D = safe_normalize_len(ray.D, &mut ray.tmax);
    }
    ray.tmin = if (ls.shader & SHADER_CAST_SHADOW) == 0 { ray.tmax } else { 0.0 };
    ray.time = state.ray.time;
    ray.dP = shadow_state.shadow_ray.dP;
    ray.dD = shadow_state.shadow_ray.dD;
    ray.self_.object = shadow_state.shadow_isect[1].object;
    ray.self_.prim = shadow_state.shadow_isect[1].type_;
    ray.self_.light_object = ls.object;
    ray.self_.light_prim = ls.prim;
}

#[inline(always)]
pub fn integrator_state_read_mnee_throughput(state: &IntegratorState) -> Spectrum {
    state.shadow.shadow_path.throughput.into()
}

/// Copies the path to the state of its other half: the shadow catcher's matte and object pass are traced separately.
/// `to_state` is `state + 1` of the original.
#[inline(always)]
pub fn integrator_state_shadow_catcher_split(
    kg: &KernelGlobals,
    state: &IntegratorState,
    to_state: &mut IntegratorState,
) {
    /* Only copy the required subset, since shadow intersections are big and irrelevant here. */
    to_state.path = state.path;
    to_state.ray = state.ray;
    to_state.isect = state.isect;
    integrator_state_copy_volume_stack(kg, to_state, state);
}

/// `ConstIntegratorGenericState` and `IntegratorGenericState`: a path, a shadow path, or none.
pub trait IntegratorGenericState {
    /// The original asks this with `std::is_same`.
    const IS_SHADOW: bool;
    const IS_BAKE: bool;

    /// The path, for functions that only a shader on a path can reach (nodes that trace rays).
    fn as_path(&self) -> Option<&IntegratorState>;
    fn render_pixel_index(&self) -> u32;

    /// `INTEGRATOR_STATE_ARRAY(state, volume_stack, ..)` or `shadow_volume_stack`.
    fn volume_stack(&self) -> &[VolumeStack];
    fn volume_stack_mut(&mut self) -> &mut [VolumeStack];

    fn path_state_rng_load(&self, rng_state: &mut RNGState);

    fn integrator_state_bounce(&self, path_flag: u32) -> i32;
    fn integrator_state_diffuse_bounce(&self, path_flag: u32) -> i32;
    fn integrator_state_glossy_bounce(&self, path_flag: u32) -> i32;
    fn integrator_state_transmission_bounce(&self, path_flag: u32) -> i32;
    fn integrator_state_transparent_bounce(&self, path_flag: u32) -> i32;
    fn integrator_state_portal_bounce(&self, kg: &KernelGlobals, path_flag: u32) -> i32;
    fn integrator_state_lcg_init(&self, hash: u32) -> u32;
}

macro_rules! generic_state {
    ($path:ident) => {
        #[inline(always)]
        fn render_pixel_index(&self) -> u32 {
            self.$path.render_pixel_index
        }
        #[inline(always)]
        fn path_state_rng_load(&self, rng_state: &mut RNGState) {
            rng_state.rng_pixel = self.$path.rng_pixel;
            rng_state.rng_offset = self.$path.rng_offset as u32;
            rng_state.sample = self.$path.sample as i32;
        }
        #[inline(always)]
        fn integrator_state_bounce(&self, _path_flag: u32) -> i32 {
            self.$path.bounce as i32
        }
        #[inline(always)]
        fn integrator_state_diffuse_bounce(&self, _path_flag: u32) -> i32 {
            self.$path.diffuse_bounce as i32
        }
        #[inline(always)]
        fn integrator_state_glossy_bounce(&self, _path_flag: u32) -> i32 {
            self.$path.glossy_bounce as i32
        }
        #[inline(always)]
        fn integrator_state_transmission_bounce(&self, _path_flag: u32) -> i32 {
            self.$path.transmission_bounce as i32
        }
        #[inline(always)]
        fn integrator_state_transparent_bounce(&self, _path_flag: u32) -> i32 {
            self.$path.transparent_bounce as i32
        }
        #[inline(always)]
        fn integrator_state_portal_bounce(&self, kg: &KernelGlobals, _path_flag: u32) -> i32 {
            if (kg.data.kernel_features & KERNEL_FEATURE_NODE_PORTAL) != 0 {
                self.$path.portal_bounce as i32
            } else {
                0
            }
        }
        #[inline(always)]
        fn integrator_state_lcg_init(&self, hash: u32) -> u32 {
            lcg_state_init(self.$path.rng_pixel, self.$path.rng_offset as u32, self.$path.sample, hash)
        }
    };
}

impl IntegratorGenericState for IntegratorState {
    const IS_SHADOW: bool = false;
    const IS_BAKE: bool = false;

    #[inline(always)]
    fn as_path(&self) -> Option<&IntegratorState> {
        Some(self)
    }
    #[inline(always)]
    fn volume_stack(&self) -> &[VolumeStack] {
        &self.volume_stack
    }
    #[inline(always)]
    fn volume_stack_mut(&mut self) -> &mut [VolumeStack] {
        &mut self.volume_stack
    }
    generic_state!(path);
}

impl IntegratorGenericState for IntegratorShadowState {
    const IS_SHADOW: bool = true;
    const IS_BAKE: bool = false;

    #[inline(always)]
    fn as_path(&self) -> Option<&IntegratorState> {
        None
    }
    #[inline(always)]
    fn volume_stack(&self) -> &[VolumeStack] {
        &self.shadow_volume_stack
    }
    #[inline(always)]
    fn volume_stack_mut(&mut self) -> &mut [VolumeStack] {
        &mut self.shadow_volume_stack
    }
    generic_state!(shadow_path);
}

/// A shader that is evaluated without a path has bounce 0 of everything, no pixel, and no volume around it.
impl IntegratorGenericState for IntegratorBakeState {
    const IS_SHADOW: bool = false;
    const IS_BAKE: bool = true;

    #[inline(always)]
    fn as_path(&self) -> Option<&IntegratorState> {
        None
    }
    #[inline(always)]
    fn render_pixel_index(&self) -> u32 {
        0
    }
    #[inline(always)]
    fn volume_stack(&self) -> &[VolumeStack] {
        &[]
    }
    #[inline(always)]
    fn volume_stack_mut(&mut self) -> &mut [VolumeStack] {
        &mut []
    }
    #[inline(always)]
    fn path_state_rng_load(&self, rng_state: &mut RNGState) {
        *rng_state = RNGState::default();
    }
    #[inline(always)]
    fn integrator_state_bounce(&self, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_diffuse_bounce(&self, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_glossy_bounce(&self, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_transmission_bounce(&self, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_transparent_bounce(&self, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_portal_bounce(&self, _kg: &KernelGlobals, _path_flag: u32) -> i32 {
        0
    }
    #[inline(always)]
    fn integrator_state_lcg_init(&self, _hash: u32) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ray() -> Ray {
        Ray {
            P: make_float3(1.0, 2.0, 3.0),
            D: make_float3(4.0, 5.0, 6.0),
            tmin: 7.0,
            tmax: 8.0,
            time: 9.0,
            dP: 10.0,
            dD: 11.0,
            self_: RaySelfPrimitives { prim: 12, object: 13, light_prim: 14, light_object: 15 },
            ..Default::default()
        }
    }

    #[test]
    fn shadow_ray_comes_back() {
        let mut state = IntegratorShadowState::new();
        integrator_state_write_shadow_ray(&mut state, &ray());
        integrator_state_write_shadow_ray_self(&mut state, &ray());
        let mut back = Ray::default();
        integrator_state_read_shadow_ray(&state, &mut back);
        integrator_state_read_shadow_ray_self(&state, &mut back);
        assert_eq!(format!("{back:?}"), format!("{:?}", ray()));
    }

    #[test]
    fn mnee_light_sample_comes_back() {
        let mut state = IntegratorState::new();
        let ls = LightSample {
            P: make_float3(1.0, 2.0, 5.0),
            D: make_float3(0.0, 0.0, 1.0),
            t: 2.0,
            pdf: 0.25,
            eval_fac: 3.0,
            object: 4,
            prim: 5,
            shader: SHADER_CAST_SHADOW | 6,
            group: -1,
            type_: LIGHT_AREA,
            emitter_id: EMITTER_NONE,
            ..Default::default()
        };
        let throughput = make_float3(0.5, 0.25, 0.125);
        integrator_state_write_mnee(&mut state, &ls, &ray(), 3, throughput, ls.D);
        let (mut back, mut count) = (LightSample::default(), 0);
        integrator_state_read_mnee(&state, &mut back, &mut count);
        assert_eq!((format!("{back:?}"), count), (format!("{ls:?}"), 3));
        assert_eq!(integrator_state_read_mnee_throughput(&state).z, 0.125);
        assert_eq!(state.path.mnee, PATH_MNEE_SAMPLED);
        state.ray.time = 9.0;
        integrator_state_read_mnee_ray(&state, &ls, &mut back_ray());
        let mut r = back_ray();
        integrator_state_read_mnee_ray(&state, &ls, &mut r);
        assert_eq!((r.tmin, r.tmax, r.D.z), (0.0, 2.0, 1.0));
        assert_eq!((r.self_.prim, r.self_.object, r.self_.light_prim, r.self_.light_object), (12, 13, 5, 4));
    }

    fn back_ray() -> Ray {
        Ray::default()
    }

    #[test]
    fn volume_stack_is_copied_to_its_end() {
        let mut kg = KernelGlobals::new();
        let mut state = IntegratorState::new();
        for (i, shader) in [7, 8, SHADER_NONE, 9].into_iter().enumerate() {
            state.volume_stack[i] = VolumeStack { object: i as i32, shader };
        }
        let mut to = IntegratorState::new();
        integrator_state_copy_volume_stack(&kg, &mut to, &state);
        assert_eq!(to.volume_stack[0].shader, 0, "no volumes in the scene: nothing to copy");
        assert!(integrator_state_volume_stack_is_empty(&kg, &state));
        kg.data.kernel_features = KERNEL_FEATURE_VOLUME;
        integrator_state_copy_volume_stack(&kg, &mut to, &state);
        integrator_state_copy_volume_stack_to_shadow(&kg, &mut to.shadow, &state.volume_stack);
        assert_eq!([0, 1, 2, 3].map(|i| to.volume_stack[i].shader), [7, 8, SHADER_NONE, 0]);
        assert_eq!([0, 1, 2, 3].map(|i| to.shadow.shadow_volume_stack[i].shader), [7, 8, SHADER_NONE, 0]);
        assert!(!integrator_state_volume_stack_is_empty(&kg, &state));
    }
}
