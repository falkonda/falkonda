/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/state.h`.
//!
//! Also `state_template.h` and `shadow_state_template.h`, whose fields the original turns into one struct per state on
//! the processor. There `INTEGRATOR_STATE(state, path, flag)` is a field access; here it is written as one:
//! `state.path.flag`, `state.shadow_isect[i].t`.
//!
//! `state` and `state + 1` of the original (the second one follows a shadow catcher's split path) are two structs the
//! caller owns. The fields for path guiding are left out.

use render_math::*;

use crate::types::*;

/// Path State
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorPathState {
    /// Index of a pixel within the device render buffer where this path will write its result.
    /// To get an actual offset within the buffer the value needs to be multiplied by the
    /// `kernel_data.film.pass_stride`.
    ///
    /// The multiplication is delayed for later, so that state can use 32bit integer.
    pub render_pixel_index: u32,
    /// Current sample number.
    pub sample: u32,
    /// Current ray bounce depth.
    pub bounce: u16,
    /// Current transparent ray bounce depth.
    pub transparent_bounce: u16,
    /// Current diffuse ray bounce depth.
    pub diffuse_bounce: u16,
    /// Current glossy ray bounce depth.
    pub glossy_bounce: u16,
    /// Current transmission ray bounce depth.
    pub transmission_bounce: u16,
    /// Current volume ray bounce depth.
    pub volume_bounce: u16,
    /// Current volume bounds ray bounce depth.
    pub volume_bounds_bounce: u16,
    /// Current portal ray bounce depth.
    pub portal_bounce: u16,
    /// DeviceKernel bit indicating queued kernels.
    pub queued_kernel: u16,
    /// Random number dimension offset.
    pub rng_offset: u16,
    /// Random number generator per-pixel info.
    pub rng_pixel: u32,
    /// enum PathRayFlag
    pub flag: u32,
    /// enum PathRayVisibilityFlag, limited to bits from PATH_RAY_VISIBILITY_ALL
    pub visibility: u8,
    /// enum PathRayMNEE
    pub mnee: u8,
    /// Index of shadow state path used for storing MNEE state.
    pub mnee_shadow_state: i32,
    /// Majorant volume optical depth.
    pub optical_depth: f32,
    /// Multiple importance sampling
    /// The PDF of BSDF sampling at the last scatter point, which is at ray distance
    /// zero and distance. Note that transparency and volume attenuation increase
    /// the ray tmin but keep P unmodified so that this works.
    pub mis_ray_pdf: f32,
    /// Object at last scatter point for light linking.
    pub mis_ray_object: i32,
    /// Normal at last scatter point for light tree.
    pub mis_origin_n: PackedFloat3,
    /// Filter glossy.
    pub min_ray_pdf: f32,
    /// Continuation probability for path termination.
    pub continuation_probability: f32,
    /// Throughput.
    pub throughput: PackedSpectrum,
    /// Ratio of throughput to distinguish diffuse / glossy / transmission render passes.
    pub pass_diffuse_weight: Spectrum,
    pub pass_glossy_weight: Spectrum,
    /// Denoising.
    pub denoising_feature_throughput: Spectrum,
    /// Shader sorting.
    pub shader_sort_key: u32,
}

/// Ray
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorRayState {
    pub P: PackedFloat3,
    pub D: PackedFloat3,
    pub tmin: f32,
    pub tmax: f32,
    pub dP: f32,
    pub dD: f32,
    pub time: f32,
    pub previous_dt: f32,
}

/// Subsurface closure state for subsurface kernel
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorSubsurfaceState {
    pub radius: PackedSpectrum,
    pub N: PackedFloat3,
    pub albedo: Spectrum,
    pub anisotropy: f32,
}

/// Shadow linking.
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorShadowLinkState {
    /// Number of dedicated light hits along the shadow ray.
    pub dedicated_light_weight: u16,
    /// Copy of primitive and object from the last main path intersection.
    pub last_isect_prim: i32,
    pub last_isect_object: i32,
}

/// Shadow Path State
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorShadowPathState {
    /// Index of a pixel within the device render buffer.
    pub render_pixel_index: u32,
    /// Current sample number.
    pub sample: u32,
    /// Random number generator per-pixel info.
    pub rng_pixel: u32,
    /// Random number dimension offset.
    pub rng_offset: u16,
    /// Current ray bounce depth.
    pub bounce: u16,
    /// Current transparent ray bounce depth.
    pub transparent_bounce: u16,
    /// Current diffuse ray bounce depth.
    pub diffuse_bounce: u16,
    /// Current glossy ray bounce depth.
    pub glossy_bounce: u16,
    /// Current transmission ray bounce depth.
    pub transmission_bounce: u16,
    /// Current volume bounds ray bounce depth.
    pub volume_bounds_bounce: u16,
    /// Current portal ray bounce depth.
    pub portal_bounce: u16,
    /// DeviceKernel bit indicating queued kernels.
    pub queued_kernel: u16,
    /// enum PathRayVisibilityFlag, limited to bits from PATH_RAY_VISIBILITY_ALL
    pub visibility: u8,
    /// Light group.
    pub lightgroup: u8,
    /// enum PathRayFlag
    pub flag: u32,
    /// Throughput.
    pub throughput: PackedSpectrum,
    /// Throughput for shadow pass.
    pub unshadowed_throughput: PackedSpectrum,
    /// Ratio of throughput to distinguish diffuse / glossy / transmission render passes.
    pub pass_diffuse_weight: Spectrum,
    pub pass_glossy_weight: Spectrum,
    /// Packed number of intersections found by ray-tracing.
    /// Note that this is the total number of intersections for the shadow ray.
    /// The number of recorded intersections in the shadow_isect array might be different as it contains
    /// up INTEGRATOR_SHADOW_ISECT_SIZE closest intersections.
    pub packed_num_hits: u16,
    /// Only need when path tracing without the light tree. Stored as a single float to save
    /// space, as we do not expect to make it a big difference.
    pub bsdf_eval_average: f32,
}

/// Shadow Ray
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorShadowRayState {
    pub P: PackedFloat3,
    pub D: PackedFloat3,
    pub tmin: f32,
    pub tmax: f32,
    pub dP: f32,
    pub self_light_object: i32,
    pub self_light_prim: i32,
    pub time: f32,
    pub dD: f32,
}

pub const INTEGRATOR_VOLUME_STACK_SIZE: usize = MAX_VOLUME_STACK_SIZE;

/// `IntegratorShadowStateCPU`: the state of a shadow or ambient occlusion ray.
#[derive(Clone, Copy, Debug)]
pub struct IntegratorShadowState {
    pub shadow_path: IntegratorShadowPathState,
    pub shadow_ray: IntegratorShadowRayState,
    /// Result from scene intersection.
    /// It contains INTEGRATOR_SHADOW_ISECT_SIZE closest intersections of the shadow ray.
    pub shadow_isect: [Intersection; INTEGRATOR_SHADOW_ISECT_SIZE],
    pub shadow_volume_stack: [VolumeStack; INTEGRATOR_VOLUME_STACK_SIZE],
}

/// `IntegratorStateCPU`: the state of a path. It is large; keep one per thread and use it again.
#[derive(Clone, Copy, Debug)]
pub struct IntegratorState {
    pub path: IntegratorPathState,
    pub ray: IntegratorRayState,
    /// Result from scene intersection.
    pub isect: Intersection,
    pub subsurface: IntegratorSubsurfaceState,
    pub volume_stack: [VolumeStack; INTEGRATOR_VOLUME_STACK_SIZE],
    pub shadow_link: IntegratorShadowLinkState,

    pub shadow: IntegratorShadowState,
    pub ao: IntegratorShadowState,
}

impl IntegratorShadowState {
    #[inline]
    pub fn new() -> Self {
        IntegratorShadowState {
            shadow_path: Default::default(),
            shadow_ray: Default::default(),
            shadow_isect: [Intersection::default(); INTEGRATOR_SHADOW_ISECT_SIZE],
            shadow_volume_stack: [VolumeStack::default(); INTEGRATOR_VOLUME_STACK_SIZE],
        }
    }
}

impl IntegratorState {
    #[inline]
    pub fn new() -> Self {
        IntegratorState {
            path: Default::default(),
            ray: Default::default(),
            isect: Default::default(),
            subsurface: Default::default(),
            volume_stack: [VolumeStack::default(); INTEGRATOR_VOLUME_STACK_SIZE],
            shadow_link: Default::default(),
            shadow: IntegratorShadowState::new(),
            ao: IntegratorShadowState::new(),
        }
    }
}

impl Default for IntegratorShadowState {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for IntegratorState {
    fn default() -> Self {
        Self::new()
    }
}

/// The state of a shader evaluation that belongs to no path: displacement, background, light tables.
#[derive(Clone, Copy, Debug, Default)]
pub struct IntegratorBakeState;
