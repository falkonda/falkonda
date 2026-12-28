/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/types.h`.

use render_math::*;

use crate::closure::array::ShaderClosures;
use crate::data_template::*;
use crate::pod::{Pod, cast_mut, cast_ref};
use crate::svm::types::*;
/// Several structs of the original contain a union. Here its memory is a field `u` of plain words, and each member of
/// the union has a function that shows these words as that member.
macro_rules! union_access {
    ($name:ident.$u:ident { $($f:ident $f_mut:ident: $t:ty;)+ }) => {
        impl $name {$(
            #[inline(always)]
            pub fn $f(&self) -> &$t {
                cast_ref(&self.$u)
            }
            #[inline(always)]
            pub fn $f_mut(&mut self) -> &mut $t {
                cast_mut(&mut self.$u)
            }
        )+}
    };
}

/* Constants */

pub const OBJECT_MOTION_PASS_SIZE: i32 = 2;
pub const FILTER_TABLE_SIZE: usize = 1024;
pub const RAMP_TABLE_SIZE: usize = 256;
pub const SHUTTER_TABLE_SIZE: usize = 256;
pub const THIN_FILM_TABLE_SIZE: usize = 512;

pub const BSSRDF_MIN_RADIUS: f32 = 1e-8;
pub const BSSRDF_MAX_HITS: usize = 4;
pub const BSSRDF_MAX_BOUNCES: i32 = 256;
pub const LOCAL_MAX_HITS: usize = 4;

pub const VOLUME_BOUNDS_MAX: u32 = 1024;

pub const SHADER_NONE: i32 = !0;
pub const OBJECT_NONE: i32 = !0;
pub const PRIM_NONE: i32 = !0;
pub const LAMP_NONE: i32 = !0;
pub const EMITTER_NONE: i32 = !0;
pub const ID_NONE: f32 = 0.0;
pub const PASS_UNUSED: i32 = !0;
pub const LIGHTGROUP_NONE: i32 = !0;

pub const LIGHT_LINK_SET_MAX: usize = 64;
pub const LIGHT_LINK_MASK_ALL: u64 = !0;

pub const INTEGRATOR_SHADOW_ISECT_SIZE: usize = if cfg!(target_arch = "nvptx64") { 4 } else { 1024 };

pub const MAX_CLOSURE: usize = 64;
pub const CAUSTICS_MAX_CLOSURE: usize = 4;
pub const MAX_VOLUME_STACK_SIZE: usize = 32;
pub const MAX_VOLUME_CLOSURE: usize = 8;

/// The maximal depth of the volume octree.
pub const VOLUME_OCTREE_MAX_DEPTH: i32 = 7;

/* Sobol tables */

pub const MIN_TAB_SOBOL_SAMPLES: i32 = 256;
pub const MAX_TAB_SOBOL_SAMPLES: i32 = 8192;
pub const NUM_TAB_SOBOL_DIMENSIONS: i32 = 4;
pub const NUM_TAB_SOBOL_PATTERNS: i32 = 256;

/// Unique numbers for sampling patterns in each bounce.
pub type PathTraceDimension = i32;
/// Init bounce
pub const PRNG_FILTER: PathTraceDimension = 0;
pub const PRNG_LENS_TIME: PathTraceDimension = 1;
/// Shade bounce
pub const PRNG_TERMINATE: PathTraceDimension = 0;
pub const PRNG_LIGHT: PathTraceDimension = 1;
pub const PRNG_LIGHT_TERMINATE: PathTraceDimension = 2;
/// Surface
pub const PRNG_SURFACE_BSDF: PathTraceDimension = 3;
pub const PRNG_SURFACE_AO: PathTraceDimension = 4;
pub const PRNG_SURFACE_BEVEL: PathTraceDimension = 5;
pub const PRNG_SURFACE_BSDF_GUIDING: PathTraceDimension = 6;
/// Guiding RIS
pub const PRNG_SURFACE_RIS_GUIDING_0: PathTraceDimension = 10;
pub const PRNG_SURFACE_RIS_GUIDING_1: PathTraceDimension = 11;
/// Volume
pub const PRNG_VOLUME_PHASE: PathTraceDimension = 3;
pub const PRNG_VOLUME_RESERVOIR: PathTraceDimension = 4;
pub const PRNG_VOLUME_SCATTER_DISTANCE: PathTraceDimension = 5;
pub const PRNG_VOLUME_EXPANSION_ORDER: PathTraceDimension = 6;
pub const PRNG_VOLUME_SHADE_OFFSET: PathTraceDimension = 7;
pub const PRNG_VOLUME_PHASE_GUIDING_DISTANCE: PathTraceDimension = 8;
pub const PRNG_VOLUME_PHASE_GUIDING_EQUIANGULAR: PathTraceDimension = 9;
pub const PRNG_VOLUME_COLOR_CHANNEL: PathTraceDimension = 4;
pub const PRNG_VOLUME_OFFSET: PathTraceDimension = 6;
/// Subsurface random walk bounces
pub const PRNG_SUBSURFACE_BSDF: PathTraceDimension = 0;
pub const PRNG_SUBSURFACE_COLOR_CHANNEL: PathTraceDimension = 1;
pub const PRNG_SUBSURFACE_SCATTER_DISTANCE: PathTraceDimension = 2;
pub const PRNG_SUBSURFACE_GUIDE_STRATEGY: PathTraceDimension = 3;
pub const PRNG_SUBSURFACE_GUIDE_DIRECTION: PathTraceDimension = 4;
/// Subsurface disk bounce
pub const PRNG_SUBSURFACE_DISK: PathTraceDimension = 0;
pub const PRNG_SUBSURFACE_DISK_RESAMPLE: PathTraceDimension = 1;
/// Volume density baking.
pub const PRNG_BAKE_VOLUME_DENSITY_EVAL: PathTraceDimension = 0;
/// Sample wavelength for dispersion.
pub const PRNG_WAVELENGTH: PathTraceDimension = 12;
/// High enough number so we don't need to change it when adding new dimensions,
/// low enough so there is no uint16_t overflow with many bounces.
pub const PRNG_BOUNCE_NUM: PathTraceDimension = 16;

pub type SamplingPattern = i32;
pub const SAMPLING_PATTERN_SOBOL_BURLEY: SamplingPattern = 0;
pub const SAMPLING_PATTERN_TABULATED_SOBOL: SamplingPattern = 1;
pub const SAMPLING_PATTERN_BLUE_NOISE_PURE: SamplingPattern = 2;
pub const SAMPLING_PATTERN_BLUE_NOISE_FIRST: SamplingPattern = 3;
pub const SAMPLING_PATTERN_BLUE_NOISE_ROUND: SamplingPattern = 4;
/// Never used in kernel.
pub const SAMPLING_PATTERN_AUTOMATIC: SamplingPattern = 5;
pub const SAMPLING_NUM_PATTERNS: SamplingPattern = 6;

/// --------------------------------------------------------------------
/// Path and ray visibility.
///
/// Path visibility is essentially ray visibility when it comes to ray tracing, but it carries a bit
/// of extra semantic information in the wavefront state. For example, a path that has visibility
/// set to PATH_RAY_VISIBILITY_CAMERA means that this is a primary path (comes directly from the
/// camera or only went through transparency).
///
/// The underlying storage matches PathRayVisibility, to avoid possible narrowing when applying bit
/// shifts when calculating ray visibility from a path.
///
/// NOTE: State (both main and shadow) stores a limited subset of this enum, limited to bits in
/// the PATH_RAY_VISIBILITY_ALL (but it is not checked at compile time).
///
/// NOTE: Both PathRayVisibilityFlag and PathRayFlag flags are packed into ShaderGlobals::raytype.
/// Keep in sync with the raytype mapping in the osl.cpp OSLManager::shading_system_init().
///
/// NOTE: Recalculated after a surface bounce.
pub type PathRayVisibilityFlag = u32;
pub const PATH_RAY_VISIBILITY_NONE: PathRayVisibilityFlag = 0;
pub const PATH_RAY_VISIBILITY_CAMERA: PathRayVisibilityFlag = 1 << 0;
pub const PATH_RAY_VISIBILITY_TRANSMIT: PathRayVisibilityFlag = 1 << 1;
pub const PATH_RAY_VISIBILITY_DIFFUSE: PathRayVisibilityFlag = 1 << 2;
pub const PATH_RAY_VISIBILITY_GLOSSY: PathRayVisibilityFlag = 1 << 3;
pub const PATH_RAY_VISIBILITY_VOLUME_SCATTER: PathRayVisibilityFlag = 1 << 4;
/// Shadow ray visibility.
pub const PATH_RAY_VISIBILITY_SHADOW_OPAQUE: PathRayVisibilityFlag = 1 << 5;
pub const PATH_RAY_VISIBILITY_SHADOW_TRANSPARENT: PathRayVisibilityFlag = 1 << 6;
pub const PATH_RAY_VISIBILITY_SHADOW: PathRayVisibilityFlag =
    PATH_RAY_VISIBILITY_SHADOW_OPAQUE | PATH_RAY_VISIBILITY_SHADOW_TRANSPARENT;
/// Set of flags used for path ray visibility.
pub const PATH_RAY_VISIBILITY_ALL: PathRayVisibilityFlag = (1 << 7) - 1;
/// Raycast shader node rays, not part of the path.
pub const PATH_RAY_VISIBILITY_RAYCAST: PathRayVisibilityFlag = 1 << 7;
/// Set of all flags an object can be visible to.
///
/// NOTE: SHADOW_CATCHER and OSL macros below assume there are no more than 16 visibility bits.
pub const PATH_RAY_VISIBILITY_OBJECT_ALL: PathRayVisibilityFlag = PATH_RAY_VISIBILITY_ALL | PATH_RAY_VISIBILITY_RAYCAST;
/// Special flag to tag unaligned BVH nodes.
/// Only set and used in BVH nodes to distinguish how to interpret bounding box information stored
/// in the node (either it should be intersected as AABB or as OBB).
pub const PATH_RAY_VISIBILITY_NODE_UNALIGNED: PathRayVisibilityFlag = 1 << 15;

pub type PathRayVisibility = u32;

/// --------------------------------------------------------------------
/// Path flags.
pub type PathRayFlag = u32;
pub const PATH_RAY_FLAG_NONE: PathRayFlag = 0;
/// NOTE: These are the bits that have to be packed into the high word of OSL's raytype and that
/// are actually checked by the OSL integration.
pub const PATH_RAY_REFLECT: PathRayFlag = 1 << 0;
pub const PATH_RAY_SINGULAR: PathRayFlag = 1 << 1;
pub const PATH_RAY_TRANSPARENT: PathRayFlag = 1 << 2;
pub const PATH_RAY_IMPORTANCE_BAKE: PathRayFlag = 1 << 3;
/// Diffuse bounce earlier in the path, skip SSS to improve performance
/// and avoid branching twice with disk sampling SSS.
pub const PATH_RAY_DIFFUSE_ANCESTOR: PathRayFlag = 1 << 4;
/// Path and shader is being evaluated for direct lighting emission.
pub const PATH_RAY_EMISSION: PathRayFlag = 1 << 5;
/// NOTE: Some of these bits might be packed into the OSL's raytype (up to 16 bit in total for the
/// path flag), but their presence is not important as it is not checked.
/// Surface had transmission component at previous bounce. Used for light tree
/// traversal and culling to be consistent with MIS PDF at the next bounce.
pub const PATH_RAY_MIS_HAD_TRANSMISSION: PathRayFlag = 1 << 6;
/// Don't apply multiple importance sampling weights to emission from
/// lamp or surface hits, because they were not direct light sampled.
pub const PATH_RAY_MIS_SKIP: PathRayFlag = 1 << 7;
/// Single pass has been written.
pub const PATH_RAY_SINGLE_PASS_DONE: PathRayFlag = 1 << 8;
/// Zero background alpha, for camera or transparent glass rays.
pub const PATH_RAY_TRANSPARENT_BACKGROUND: PathRayFlag = 1 << 9;
/// Terminate ray immediately at next bounce.
pub const PATH_RAY_TERMINATE_ON_NEXT_SURFACE: PathRayFlag = 1 << 10;
pub const PATH_RAY_TERMINATE_IN_NEXT_VOLUME: PathRayFlag = 1 << 11;
/// Ray is to be terminated, but continue with transparent bounces and emission as long as we
/// encounter them. This is required to make the MIS between direct and indirect light rays match,
/// as shadow rays go through transparent surfaces to reach emission too.
pub const PATH_RAY_TERMINATE_AFTER_TRANSPARENT: PathRayFlag = 1 << 12;
/// Terminate ray immediately after volume shading.
pub const PATH_RAY_TERMINATE_AFTER_VOLUME: PathRayFlag = 1 << 13;
/// Ray is to be terminated.
pub const PATH_RAY_TERMINATE: PathRayFlag = PATH_RAY_TERMINATE_ON_NEXT_SURFACE
    | PATH_RAY_TERMINATE_IN_NEXT_VOLUME
    | PATH_RAY_TERMINATE_AFTER_TRANSPARENT
    | PATH_RAY_TERMINATE_AFTER_VOLUME;
/// Perform subsurface scattering.
pub const PATH_RAY_SUBSURFACE_RANDOM_WALK: PathRayFlag = 1 << 14;
pub const PATH_RAY_SUBSURFACE_DISK: PathRayFlag = 1 << 15;
pub const PATH_RAY_SUBSURFACE_BACKFACING: PathRayFlag = 1 << 16;
pub const PATH_RAY_SUBSURFACE: PathRayFlag =
    PATH_RAY_SUBSURFACE_RANDOM_WALK | PATH_RAY_SUBSURFACE_DISK | PATH_RAY_SUBSURFACE_BACKFACING;
/// Contribute to denoising features.
pub const PATH_RAY_DENOISING_FEATURES: PathRayFlag = 1 << 17;
/// Render pass categories.
pub const PATH_RAY_SURFACE_PASS: PathRayFlag = 1 << 18;
pub const PATH_RAY_VOLUME_PASS: PathRayFlag = 1 << 19;
pub const PATH_RAY_ANY_PASS: PathRayFlag = PATH_RAY_SURFACE_PASS | PATH_RAY_VOLUME_PASS;
/// Shadow ray is for AO.
pub const PATH_RAY_SHADOW_FOR_AO: PathRayFlag = 1 << 20;
/// A shadow catcher object was hit and the path was split into two.
pub const PATH_RAY_SHADOW_CATCHER_HIT: PathRayFlag = 1 << 21;
/// A shadow catcher object was hit and this path traces only shadow catchers, writing them into
/// their dedicated pass for later division.
///
/// NOTE: Is not covered with `PATH_RAY_ANY_PASS` because shadow catcher does special handling
/// which is separate from the light passes.
pub const PATH_RAY_SHADOW_CATCHER_PASS: PathRayFlag = 1 << 22;
/// Path is evaluating background for an approximate shadow catcher with non-transparent film.
pub const PATH_RAY_SHADOW_CATCHER_BACKGROUND: PathRayFlag = 1 << 23;
/// TODO(weizhen): should add another flag to record only the primary scatter, but then we need to
/// change the flag to 64 bits or split path_flags in two. Right now we also write volume scatter
/// if the primary hit is surface, but that seems fine.
/// Volume scattering probability guiding. This flag is added to path where the primary ray passed
/// through the volume without scattering.
pub const PATH_RAY_VOLUME_PRIMARY_TRANSMIT: PathRayFlag = 1 << 24;
/// The current shadow ray is a light linking (forward) and not next-event shadow ray.
pub const PATH_RAY_SHADOW_FOR_LIGHT_LINKING: PathRayFlag = 1 << 25;
/// Path and shader is being evaluated for volume extinction.
pub const PATH_RAY_EXTINCTION: PathRayFlag = 1 << 26;
/// Path has associated wavelength.
pub const PATH_RAY_SPECTRAL: PathRayFlag = 1 << 27;

pub type PathRayMNEE = u8;
pub const PATH_MNEE_NONE: PathRayMNEE = 0;
pub const PATH_MNEE_VALID: PathRayMNEE = 1 << 0;
pub const PATH_MNEE_RECEIVER_ANCESTOR: PathRayMNEE = 1 << 1;
pub const PATH_MNEE_CULL_LIGHT_CONNECTION: PathRayMNEE = 1 << 2;
/// MNEE path was successfully sampled in intersect_mnee.
pub const PATH_MNEE_SAMPLED: PathRayMNEE = 1 << 3;

/// Visibility of a path or ray that only sees shadow catchers.
#[inline(always)]
pub const fn SHADOW_CATCHER_VISIBILITY_SHIFT(visibility: PathRayVisibility) -> PathRayVisibility {
    visibility << 16
}

#[inline(always)]
pub const fn SHADOW_CATCHER_PATH_VISIBILITY(path_flag: u32, visibility: PathRayVisibility) -> PathRayVisibility {
    if path_flag & PATH_RAY_SHADOW_CATCHER_PASS != 0 { SHADOW_CATCHER_VISIBILITY_SHIFT(visibility) } else { visibility }
}

#[inline(always)]
pub const fn SHADOW_CATCHER_OBJECT_VISIBILITY(
    is_shadow_catcher: bool,
    visibility: PathRayVisibility,
) -> PathRayVisibility {
    (if is_shadow_catcher { SHADOW_CATCHER_VISIBILITY_SHIFT(visibility) } else { 0 }) | visibility
}

/// Closure Label
pub type ClosureLabel = i32;
pub const LABEL_NONE: ClosureLabel = 0;
pub const LABEL_TRANSMIT: ClosureLabel = 1;
pub const LABEL_REFLECT: ClosureLabel = 2;
pub const LABEL_DIFFUSE: ClosureLabel = 4;
pub const LABEL_GLOSSY: ClosureLabel = 8;
pub const LABEL_SINGULAR: ClosureLabel = 16;
pub const LABEL_TRANSPARENT: ClosureLabel = 32;
pub const LABEL_VOLUME_SCATTER: ClosureLabel = 64;
pub const LABEL_TRANSMIT_TRANSPARENT: ClosureLabel = 128;
pub const LABEL_SUBSURFACE_SCATTER: ClosureLabel = 256;
pub const LABEL_RAY_PORTAL: ClosureLabel = 512;
pub const LABEL_CACHE_MISS: ClosureLabel = 1024;

/// `PASSMASK(DEPTH)` of the original is `PASSMASK(PASS_DEPTH)` here.
#[inline(always)]
pub const fn PASSMASK(pass: PassType) -> i32 {
    1 << (pass % 32)
}

pub type PassType = i32;
pub const PASS_NONE: PassType = 0;
/// Light Passes
pub const PASS_COMBINED: PassType = 1;
pub const PASS_EMISSION: PassType = 2;
pub const PASS_BACKGROUND: PassType = 3;
pub const PASS_AO: PassType = 4;
pub const PASS_DIFFUSE: PassType = 5;
pub const PASS_DIFFUSE_DIRECT: PassType = 6;
pub const PASS_DIFFUSE_INDIRECT: PassType = 7;
pub const PASS_GLOSSY: PassType = 8;
pub const PASS_GLOSSY_DIRECT: PassType = 9;
pub const PASS_GLOSSY_INDIRECT: PassType = 10;
pub const PASS_TRANSMISSION: PassType = 11;
pub const PASS_TRANSMISSION_DIRECT: PassType = 12;
pub const PASS_TRANSMISSION_INDIRECT: PassType = 13;
pub const PASS_VOLUME: PassType = 14;
pub const PASS_VOLUME_DIRECT: PassType = 15;
pub const PASS_VOLUME_INDIRECT: PassType = 16;
pub const PASS_VOLUME_SCATTER: PassType = 17;
pub const PASS_VOLUME_TRANSMIT: PassType = 18;
pub const PASS_CATEGORY_LIGHT_END: PassType = 31;
/// Data passes
pub const PASS_DEPTH: PassType = 32;
pub const PASS_POSITION: PassType = 33;
pub const PASS_NORMAL: PassType = 34;
pub const PASS_ROUGHNESS: PassType = 35;
pub const PASS_UV: PassType = 36;
pub const PASS_OBJECT_ID: PassType = 37;
pub const PASS_MATERIAL_ID: PassType = 38;
pub const PASS_MOTION: PassType = 39;
pub const PASS_MOTION_WEIGHT: PassType = 40;
pub const PASS_CRYPTOMATTE: PassType = 41;
pub const PASS_AOV_COLOR: PassType = 42;
pub const PASS_AOV_VALUE: PassType = 43;
pub const PASS_ADAPTIVE_AUX_BUFFER: PassType = 44;
pub const PASS_SAMPLE_COUNT: PassType = 45;
pub const PASS_DIFFUSE_COLOR: PassType = 46;
pub const PASS_GLOSSY_COLOR: PassType = 47;
pub const PASS_TRANSMISSION_COLOR: PassType = 48;
/// No Scatter color since it's tricky to define what it would even mean.
pub const PASS_MIST: PassType = 49;
pub const PASS_RENDER_TIME: PassType = 50;
/// PASS_SHADOW_CATCHER accumulates contribution of shadow catcher object which is not affected by
/// any other object. The pass accessor will divide the combined pass by the shadow catcher. The
/// result of this division is then to be multiplied with the backdrop. The alpha channel of this
/// pass contains number of samples which contributed to the color components of the pass.
///
/// PASS_SHADOW_CATCHER_SAMPLE_COUNT contains number of samples for which the path split
/// happened.
///
/// PASS_SHADOW_CATCHER_MATTE contains pass which contains non-catcher objects. This pass is to be
/// alpha-overed onto the backdrop (after multiplication).
pub const PASS_SHADOW_CATCHER: PassType = 51;
pub const PASS_SHADOW_CATCHER_SAMPLE_COUNT: PassType = 52;
pub const PASS_SHADOW_CATCHER_MATTE: PassType = 53;
/// Guiding related debug rendering passes
/// The estimated sample color from the PathSegmentStorage. If everything is integrated correctly
/// the output should be similar to PASS_COMBINED.
pub const PASS_GUIDING_COLOR: PassType = 54;
/// The guiding probability at the first bounce.
pub const PASS_GUIDING_PROBABILITY: PassType = 55;
/// The avg. roughness at the first bounce.
pub const PASS_GUIDING_AVG_ROUGHNESS: PassType = 56;
/// The majorant optical depth along the ray, for volume scattering probability guiding.
/// When reading this pass, it is converted to majorant transmittance
pub const PASS_VOLUME_MAJORANT: PassType = 57;
pub const PASS_VOLUME_MAJORANT_SAMPLE_COUNT: PassType = 58;
pub const PASS_CATEGORY_DATA_END: PassType = 63;
/// Denoising passes
pub const PASS_DENOISING_ALBEDO: PassType = 64;
pub const PASS_DENOISING_SPECULAR_ALBEDO: PassType = 65;
pub const PASS_DENOISING_NORMAL: PassType = 66;
pub const PASS_DENOISING_ROUGHNESS: PassType = 67;
pub const PASS_DENOISING_DEPTH: PassType = 68;
pub const PASS_DENOISING_BACKWARD_MOTION: PassType = 69;
pub const PASS_DENOISING_SPECULAR_MOTION: PassType = 70;
pub const PASS_CATEGORY_DENOISING_END: PassType = 95;
pub const PASS_BAKE_PRIMITIVE: PassType = 96;
pub const PASS_BAKE_SEED: PassType = 97;
pub const PASS_BAKE_DIFFERENTIAL: PassType = 98;
pub const PASS_CATEGORY_BAKE_END: PassType = 127;
pub const PASS_DENOISING_PREVIOUS: PassType = 128;
pub const PASS_NUM: PassType = 129;

pub const PASS_ANY: i32 = !0;

pub type CryptomatteType = i32;
pub const CRYPT_NONE: CryptomatteType = 0;
pub const CRYPT_OBJECT: CryptomatteType = 1 << 0;
pub const CRYPT_MATERIAL: CryptomatteType = 1 << 1;
pub const CRYPT_ASSET: CryptomatteType = 1 << 2;
pub const CRYPT_ACCURATE: CryptomatteType = 1 << 3;

pod_struct! {
    pub struct BsdfEval {
        pub diffuse: Spectrum,
        pub glossy: Spectrum,
        pub sum: Spectrum,
    }
}

pub type DenoisingPassFlag = i32;
/// Whether to follow reflections for the denoising passes.
pub const DENOISING_PASS_FOLLOW_REFLECTIONS: DenoisingPassFlag = 1 << 0;
/// Whether to use roughness-based weighting for the albedo or split by the BSDF type.
pub const DENOISING_PASS_USE_ALBEDO_ROUGHNESS_WEIGHTING: DenoisingPassFlag = 1 << 1;

/// Closure Filter
pub type FilterClosures = i32;
pub const FILTER_CLOSURE_EMISSION: FilterClosures = 1 << 0;
pub const FILTER_CLOSURE_DIFFUSE: FilterClosures = 1 << 1;
pub const FILTER_CLOSURE_GLOSSY: FilterClosures = 1 << 2;
pub const FILTER_CLOSURE_TRANSMISSION: FilterClosures = 1 << 3;
pub const FILTER_CLOSURE_TRANSPARENT: FilterClosures = 1 << 4;
pub const FILTER_CLOSURE_DIRECT_LIGHT: FilterClosures = 1 << 5;

/// Shader Flag
pub type ShaderFlag = i32;
pub const SHADER_SMOOTH_NORMAL: ShaderFlag = 1 << 31;
pub const SHADER_CAST_SHADOW: ShaderFlag = 1 << 30;
pub const SHADER_USE_MIS: ShaderFlag = 1 << 28;
pub const SHADER_EXCLUDE_DIFFUSE: ShaderFlag = 1 << 27;
pub const SHADER_EXCLUDE_GLOSSY: ShaderFlag = 1 << 26;
pub const SHADER_EXCLUDE_TRANSMIT: ShaderFlag = 1 << 25;
pub const SHADER_EXCLUDE_CAMERA: ShaderFlag = 1 << 24;
pub const SHADER_EXCLUDE_SCATTER: ShaderFlag = 1 << 23;
pub const SHADER_EXCLUDE_SHADOW_CATCHER: ShaderFlag = 1 << 22;
pub const SHADER_EXCLUDE_ANY: ShaderFlag = SHADER_EXCLUDE_DIFFUSE
    | SHADER_EXCLUDE_GLOSSY
    | SHADER_EXCLUDE_TRANSMIT
    | SHADER_EXCLUDE_CAMERA
    | SHADER_EXCLUDE_SCATTER
    | SHADER_EXCLUDE_SHADOW_CATCHER;
pub const SHADER_MASK: ShaderFlag = !(SHADER_SMOOTH_NORMAL | SHADER_CAST_SHADOW | SHADER_USE_MIS | SHADER_EXCLUDE_ANY);

pub type EmissionSampling = i32;
pub const EMISSION_SAMPLING_NONE: EmissionSampling = 0;
pub const EMISSION_SAMPLING_AUTO: EmissionSampling = 1;
pub const EMISSION_SAMPLING_FRONT: EmissionSampling = 2;
pub const EMISSION_SAMPLING_BACK: EmissionSampling = 3;
pub const EMISSION_SAMPLING_FRONT_BACK: EmissionSampling = 4;
pub const EMISSION_SAMPLING_NUM: EmissionSampling = 5;

/// Light Type
pub type LightType = i32;
pub const LIGHT_POINT: LightType = 0;
pub const LIGHT_SUN: LightType = 1;
pub const LIGHT_BACKGROUND: LightType = 2;
pub const LIGHT_AREA: LightType = 3;
pub const LIGHT_SPOT: LightType = 4;
pub const LIGHT_TRIANGLE: LightType = 5;

/// Guiding Distribution Type
pub type GuidingDistributionType = i32;
pub const GUIDING_TYPE_PARALLAX_AWARE_VMM: GuidingDistributionType = 0;
pub const GUIDING_TYPE_DIRECTIONAL_QUAD_TREE: GuidingDistributionType = 1;
pub const GUIDING_TYPE_VMM: GuidingDistributionType = 2;
pub const GUIDING_NUM_TYPES: GuidingDistributionType = 3;

/// Guiding Directional Sampling Type
pub type GuidingDirectionalSamplingType = i32;
pub const GUIDING_DIRECTIONAL_SAMPLING_TYPE_PRODUCT_MIS: GuidingDirectionalSamplingType = 0;
pub const GUIDING_DIRECTIONAL_SAMPLING_TYPE_RIS: GuidingDirectionalSamplingType = 1;
pub const GUIDING_DIRECTIONAL_SAMPLING_TYPE_ROUGHNESS: GuidingDirectionalSamplingType = 2;
pub const GUIDING_DIRECTIONAL_SAMPLING_NUM_TYPES: GuidingDirectionalSamplingType = 3;

/// Camera Type
pub type CameraType = i32;
pub const CAMERA_PERSPECTIVE: CameraType = 0;
pub const CAMERA_ORTHOGRAPHIC: CameraType = 1;
pub const CAMERA_PANORAMA: CameraType = 2;
pub const CAMERA_CUSTOM: CameraType = 3;

/// Panorama Type
pub type PanoramaType = i32;
pub const PANORAMA_EQUIRECTANGULAR: PanoramaType = 0;
pub const PANORAMA_FISHEYE_EQUIDISTANT: PanoramaType = 1;
pub const PANORAMA_FISHEYE_EQUISOLID: PanoramaType = 2;
pub const PANORAMA_MIRRORBALL: PanoramaType = 3;
pub const PANORAMA_FISHEYE_LENS_POLYNOMIAL: PanoramaType = 4;
pub const PANORAMA_EQUIANGULAR_CUBEMAP_FACE: PanoramaType = 5;
pub const PANORAMA_CENTRAL_CYLINDRICAL: PanoramaType = 6;
pub const PANORAMA_NUM_TYPES: PanoramaType = 7;

/// Specifies an offset for the shutter's time interval.
pub type MotionPosition = i32;
/// Shutter opens at the current frame.
pub const MOTION_POSITION_START: MotionPosition = 0;
/// Shutter is fully open at the current frame.
pub const MOTION_POSITION_CENTER: MotionPosition = 1;
/// Shutter closes at the current frame.
pub const MOTION_POSITION_END: MotionPosition = 2;
pub const MOTION_NUM_POSITIONS: MotionPosition = 3;

/// Direct Light Sampling
pub type DirectLightSamplingType = i32;
pub const DIRECT_LIGHT_SAMPLING_MIS: DirectLightSamplingType = 0;
pub const DIRECT_LIGHT_SAMPLING_FORWARD: DirectLightSamplingType = 1;
pub const DIRECT_LIGHT_SAMPLING_NEE: DirectLightSamplingType = 2;
pub const DIRECT_LIGHT_SAMPLING_NUM: DirectLightSamplingType = 3;

pod_struct! {
    /// Differential
    pub struct differential3 {
        pub dx: Float3,
        pub dy: Float3,
    }
}

pod_struct! {
    pub struct differential {
        pub dx: f32,
        pub dy: f32,
    }
}

pod_struct! {
    /// Ray
    pub struct RaySelfPrimitives {
        /// Primitive the ray is starting from
        pub prim: i32,
        /// Instance prim is a part of
        pub object: i32,
        /// Light primitive
        pub light_prim: i32,
        /// Light object
        pub light_object: i32,
    }
}

pod_struct! {
    pub struct Ray {
        /// origin
        pub P: Float3,
        /// direction
        pub D: Float3,
        /// start distance
        pub tmin: f32,
        /// end distance
        pub tmax: f32,
        /// time (for motion blur)
        pub time: f32,
        pub dP: f32,
        pub dD: f32,
        pub self_: RaySelfPrimitives,
        pub _pad: [u32; 3],
    }
}

pod_struct! {
    /// Intersection
    pub struct Intersection {
        pub t: f32,
        pub u: f32,
        pub v: f32,
        pub prim: i32,
        pub object: i32,
        pub type_: i32,
    }
}

/// Primitives
pub type PrimitiveType = i32;
pub const PRIMITIVE_NONE: PrimitiveType = 0;
pub const PRIMITIVE_TRIANGLE: PrimitiveType = 1 << 0;
pub const PRIMITIVE_CURVE_THICK: PrimitiveType = 1 << 1;
pub const PRIMITIVE_CURVE_RIBBON: PrimitiveType = 1 << 2;
pub const PRIMITIVE_CURVE_THICK_LINEAR: PrimitiveType = PRIMITIVE_CURVE_THICK | PRIMITIVE_CURVE_RIBBON;
pub const PRIMITIVE_POINT: PrimitiveType = 1 << 3;
pub const PRIMITIVE_VOLUME: PrimitiveType = 1 << 4;
pub const PRIMITIVE_LAMP: PrimitiveType = 1 << 5;
pub const PRIMITIVE_GSPLAT: PrimitiveType = 1 << 6;
pub const PRIMITIVE_MOTION: PrimitiveType = 1 << 7;
pub const PRIMITIVE_MOTION_TRIANGLE: PrimitiveType = PRIMITIVE_TRIANGLE | PRIMITIVE_MOTION;
pub const PRIMITIVE_MOTION_CURVE_THICK: PrimitiveType = PRIMITIVE_CURVE_THICK | PRIMITIVE_MOTION;
pub const PRIMITIVE_MOTION_CURVE_RIBBON: PrimitiveType = PRIMITIVE_CURVE_RIBBON | PRIMITIVE_MOTION;
pub const PRIMITIVE_MOTION_CURVE_THICK_LINEAR: PrimitiveType = PRIMITIVE_CURVE_THICK_LINEAR | PRIMITIVE_MOTION;
pub const PRIMITIVE_MOTION_POINT: PrimitiveType = PRIMITIVE_POINT | PRIMITIVE_MOTION;
pub const PRIMITIVE_MOTION_GSPLAT: PrimitiveType = PRIMITIVE_GSPLAT | PRIMITIVE_MOTION;
pub const PRIMITIVE_CURVE: PrimitiveType = PRIMITIVE_CURVE_THICK | PRIMITIVE_CURVE_RIBBON;
pub const PRIMITIVE_ALL: PrimitiveType = PRIMITIVE_TRIANGLE
    | PRIMITIVE_CURVE
    | PRIMITIVE_POINT
    | PRIMITIVE_VOLUME
    | PRIMITIVE_LAMP
    | PRIMITIVE_GSPLAT
    | PRIMITIVE_MOTION;
pub const PRIMITIVE_ANY_POINT: PrimitiveType = PRIMITIVE_POINT | PRIMITIVE_GSPLAT;
pub const PRIMITIVE_NUM_SHAPES: PrimitiveType = 7;
/// All shapes + motion bit.
pub const PRIMITIVE_NUM_BITS: PrimitiveType = PRIMITIVE_NUM_SHAPES + 1;
/// With and without motion.
pub const PRIMITIVE_NUM: PrimitiveType = PRIMITIVE_NUM_SHAPES * 2;

#[inline(always)]
pub const fn PRIMITIVE_INDEX(type_: i32) -> i32 {
    /* `bitscan`: place of the lowest set bit. */
    (type_ as u32).trailing_zeros() as i32 * 2 + if type_ & PRIMITIVE_MOTION != 0 { 1 } else { 0 }
}

#[inline(always)]
pub const fn PRIMITIVE_PACK_SEGMENT(type_: i32, segment: i32) -> i32 {
    (segment << PRIMITIVE_NUM_BITS) | type_
}

#[inline(always)]
pub const fn PRIMITIVE_UNPACK_SEGMENT(type_: i32) -> i32 {
    type_ >> PRIMITIVE_NUM_BITS
}

pub type CurveShapeType = i32;
pub const CURVE_RIBBON: CurveShapeType = 0;
pub const CURVE_THICK: CurveShapeType = 1;
pub const CURVE_THICK_LINEAR: CurveShapeType = 2;
pub const CURVE_NUM_SHAPE_TYPES: CurveShapeType = 3;

/// Attributes
pub type AttributePrimitive = i32;
pub const ATTR_PRIM_GEOMETRY: AttributePrimitive = 0;
pub const ATTR_PRIM_SUBD: AttributePrimitive = 1;
pub const ATTR_PRIM_TYPES: AttributePrimitive = 2;

pub type AttributeElement = i32;
/// Elements for regular domains.
pub const ATTR_ELEMENT_NONE: AttributeElement = 0;
pub const ATTR_ELEMENT_OBJECT: AttributeElement = 1 << 0;
pub const ATTR_ELEMENT_MESH: AttributeElement = 1 << 1;
pub const ATTR_ELEMENT_FACE: AttributeElement = 1 << 2;
pub const ATTR_ELEMENT_VERTEX: AttributeElement = 1 << 3;
pub const ATTR_ELEMENT_CORNER: AttributeElement = 1 << 4;
pub const ATTR_ELEMENT_CURVE: AttributeElement = 1 << 5;
pub const ATTR_ELEMENT_CURVE_KEY: AttributeElement = 1 << 6;
pub const ATTR_ELEMENT_VOXEL: AttributeElement = 1 << 7;
/// Elements with special encoding where the data type for storage does not
/// match the data type returned when reading the attribute and needs a
/// conversion or interpolation when reading.
pub const ATTR_ELEMENT_IS_MOTION: AttributeElement = 1 << 8;
pub const ATTR_ELEMENT_IS_NORMAL: AttributeElement = 1 << 9;
pub const ATTR_ELEMENT_IS_BYTE: AttributeElement = 1 << 10;
/// Only these combinations are supported by the kernel and can be
/// created on geometry.
pub const ATTR_ELEMENT_VERTEX_NORMAL: AttributeElement = ATTR_ELEMENT_VERTEX | ATTR_ELEMENT_IS_NORMAL;
pub const ATTR_ELEMENT_CORNER_BYTE: AttributeElement = ATTR_ELEMENT_CORNER | ATTR_ELEMENT_IS_BYTE;
pub const ATTR_ELEMENT_CORNER_NORMAL: AttributeElement = ATTR_ELEMENT_CORNER | ATTR_ELEMENT_IS_NORMAL;
pub const ATTR_ELEMENT_CURVE_KEY_NORMAL: AttributeElement = ATTR_ELEMENT_CURVE_KEY | ATTR_ELEMENT_IS_NORMAL;

pub type AttributeStandard = i32;
pub const ATTR_STD_NONE: AttributeStandard = 0;
pub const ATTR_STD_POSITION: AttributeStandard = 1;
pub const ATTR_STD_RADIUS: AttributeStandard = 2;
pub const ATTR_STD_VERTEX_NORMAL: AttributeStandard = 3;
pub const ATTR_STD_CORNER_NORMAL: AttributeStandard = 4;
pub const ATTR_STD_UV: AttributeStandard = 5;
pub const ATTR_STD_UV_TANGENT: AttributeStandard = 6;
pub const ATTR_STD_UV_TANGENT_SIGN: AttributeStandard = 7;
pub const ATTR_STD_UV_TANGENT_UNDISPLACED: AttributeStandard = 8;
pub const ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED: AttributeStandard = 9;
pub const ATTR_STD_VERTEX_COLOR: AttributeStandard = 10;
pub const ATTR_STD_GENERATED: AttributeStandard = 11;
pub const ATTR_STD_GENERATED_TRANSFORM: AttributeStandard = 12;
pub const ATTR_STD_POSITION_UNDEFORMED: AttributeStandard = 13;
pub const ATTR_STD_POSITION_UNDISPLACED: AttributeStandard = 14;
pub const ATTR_STD_NORMAL_UNDISPLACED: AttributeStandard = 15;
pub const ATTR_STD_PARTICLE: AttributeStandard = 16;
pub const ATTR_STD_CURVE_INTERCEPT: AttributeStandard = 17;
pub const ATTR_STD_CURVE_LENGTH: AttributeStandard = 18;
pub const ATTR_STD_CURVE_RANDOM: AttributeStandard = 19;
pub const ATTR_STD_POINT_RANDOM: AttributeStandard = 20;
pub const ATTR_STD_PTEX_FACE_ID: AttributeStandard = 21;
pub const ATTR_STD_PTEX_UV: AttributeStandard = 22;
pub const ATTR_STD_VOLUME_DENSITY: AttributeStandard = 23;
pub const ATTR_STD_VOLUME_COLOR: AttributeStandard = 24;
pub const ATTR_STD_VOLUME_FLAME: AttributeStandard = 25;
pub const ATTR_STD_VOLUME_HEAT: AttributeStandard = 26;
pub const ATTR_STD_VOLUME_TEMPERATURE: AttributeStandard = 27;
pub const ATTR_STD_VOLUME_VELOCITY: AttributeStandard = 28;
pub const ATTR_STD_VOLUME_VELOCITY_X: AttributeStandard = 29;
pub const ATTR_STD_VOLUME_VELOCITY_Y: AttributeStandard = 30;
pub const ATTR_STD_VOLUME_VELOCITY_Z: AttributeStandard = 31;
pub const ATTR_STD_POINTINESS: AttributeStandard = 32;
pub const ATTR_STD_RANDOM_PER_ISLAND: AttributeStandard = 33;
pub const ATTR_STD_SHADOW_TRANSPARENCY: AttributeStandard = 34;
pub const ATTR_STD_GSPLAT_RADIANCE_BASE: AttributeStandard = 35;
pub const ATTR_STD_GSPLAT_RADIANCE_SPHERICAL_HARMONICS_REST: AttributeStandard = 36;
pub const ATTR_STD_GSPLAT_RADIANCE: AttributeStandard = 37;
pub const ATTR_STD_GSPLAT_ROTATION: AttributeStandard = 38;
pub const ATTR_STD_GSPLAT_SCALE: AttributeStandard = 39;
pub const ATTR_STD_NUM: AttributeStandard = 40;
pub const ATTR_STD_NOT_FOUND: AttributeStandard = -0x7fffffff;

pub type AttributeFlag = i32;
/// This attribute is face-varying and requires smooth subdivision (typically UV map).
pub const ATTR_SUBDIVIDE_SMOOTH_FVAR: AttributeFlag = 1 << 0;
/// Preserve linear interpolation when converting UVs from other domains to face-varying.
pub const ATTR_SUBDIVIDE_LINEAR_FVAR: AttributeFlag = 1 << 1;

pod_struct! {
    pub struct AttributeDescriptor {
        pub element: AttributeElement,
        pub type_: NodeAttributeType,
        pub _pad: [u8; 3],
        pub offset: i32,
    }
}

pod_struct! {
    /// For looking up attributes on objects and geometry.
    pub struct AttributeMap {
        /// Global unique identifier.
        pub id: u64,
        /// Offset into __attributes global arrays.
        pub offset: i32,
        /// AttributeElement.
        pub element: u16,
        /// NodeAttributeType.
        pub type_: u8,
        pub pad: u8,
    }
}

pod_struct! {
    /// Shader Closure
    ///
    /// This struct holds data for a single BSDF, BSSRDF, volume or other
    /// closure. We always allocate a fixed number of these.
    ///
    /// The original casts it to the struct of the closure type. Here each closure type has a struct with its own fields
    /// that is read from and written back to `data`, see `closure/mod.rs`.
    #[repr(align(16))]
    pub struct ShaderClosure {
        pub weight: Spectrum,
        pub type_: ClosureType,
        pub sample_weight: f32,
        pub _pad: [u32; 2],
        pub N: Float3,
        /// Space for closures to store data.
        pub data: [f32; 12],
    }
}

/// Shader runtime flags, determined during rendering.
pub type ShaderRuntimeFlag = i32;
/// Set when ray hits backside of surface.
pub const SR_BACKFACING: ShaderRuntimeFlag = 1 << 0;
/// Shader evaluation needs to be redone, because of texture cache miss
pub const SR_CACHE_MISS: ShaderRuntimeFlag = 1 << 1;
/// Shader has non-zero emission.
pub const SR_EMISSION: ShaderRuntimeFlag = 1 << 2;
/// Shader has BSDF closure.
pub const SR_BSDF: ShaderRuntimeFlag = 1 << 3;
/// Shader has non-singular BSDF closure.
pub const SR_BSDF_HAS_EVAL: ShaderRuntimeFlag = 1 << 4;
/// Shader has BSSRDF closure.
pub const SR_BSSRDF: ShaderRuntimeFlag = 1 << 5;
/// Shader has holdout closure.
pub const SR_HOLDOUT: ShaderRuntimeFlag = 1 << 6;
/// Shader has non-zero volume extinction.
pub const SR_EXTINCTION: ShaderRuntimeFlag = 1 << 7;
/// Shader has a volume phase (scatter) closure.
pub const SR_SCATTER: ShaderRuntimeFlag = 1 << 8;
/// Shader is being evaluated in a volume.
pub const SR_IS_VOLUME_SHADER_EVAL: ShaderRuntimeFlag = 1 << 9;
/// Shader has transparent closure.
pub const SR_TRANSPARENT: ShaderRuntimeFlag = 1 << 10;
/// BSDF has a transmissive component.
pub const SR_BSDF_HAS_TRANSMISSION: ShaderRuntimeFlag = 1 << 11;
/// Shader has ray portal closure.
pub const SR_RAY_PORTAL: ShaderRuntimeFlag = 1 << 12;
/// BSDF has dispersion.
pub const SR_BSDF_HAS_DISPERSION: ShaderRuntimeFlag = 1 << 13;
/// Flags that indicate the presence of closures.
pub const SR_CLOSURE_FLAG: ShaderRuntimeFlag = SR_EMISSION
    | SR_BSDF
    | SR_BSDF_HAS_EVAL
    | SR_BSSRDF
    | SR_HOLDOUT
    | SR_EXTINCTION
    | SR_SCATTER
    | SR_IS_VOLUME_SHADER_EVAL
    | SR_TRANSPARENT
    | SR_BSDF_HAS_TRANSMISSION
    | SR_RAY_PORTAL
    | SR_BSDF_HAS_DISPERSION;

/// Shader flags that are set after compiling the shaders.
pub type ShaderDataFlag = i32;
/// If the shader is wavelength-dependent.
pub const SD_REQUIRES_WAVELENGTH: ShaderDataFlag = 1 << 12;
/// If Light Path Node is present in the shader graph.
pub const SD_HAS_LIGHT_PATH_NODE: ShaderDataFlag = 1 << 13;
/// Has bump mapping from BSDF connected to surface socket.
pub const SD_HAS_BUMP_FROM_SURFACE: ShaderDataFlag = 1 << 14;
/// Apply a correction term to smooth illumination on grazing angles when using bump mapping.
pub const SD_USE_BUMP_MAP_CORRECTION: ShaderDataFlag = 1 << 15;
/// Use front side for direct light sampling.
pub const SD_MIS_FRONT: ShaderDataFlag = 1 << 16;
/// Has transparent shadow.
pub const SD_HAS_TRANSPARENT_SHADOW: ShaderDataFlag = 1 << 17;
/// Has volume shader.
pub const SD_HAS_VOLUME: ShaderDataFlag = 1 << 18;
/// Has only volume shader, no surface.
pub const SD_HAS_ONLY_VOLUME: ShaderDataFlag = 1 << 19;
/// Has heterogeneous volume.
pub const SD_HETEROGENEOUS_VOLUME: ShaderDataFlag = 1 << 20;
/// BSSRDF normal uses bump.
pub const SD_HAS_BSSRDF_BUMP: ShaderDataFlag = 1 << 21;
/// Use equiangular volume sampling
pub const SD_VOLUME_EQUIANGULAR: ShaderDataFlag = 1 << 22;
/// Use multiple importance volume sampling.
pub const SD_VOLUME_MIS: ShaderDataFlag = 1 << 23;
/// Use cubic interpolation for voxels.
pub const SD_VOLUME_CUBIC: ShaderDataFlag = 1 << 24;
/// Has bump mapping from the displacement socket.
pub const SD_HAS_BUMP_FROM_DISPLACEMENT: ShaderDataFlag = 1 << 25;
pub const SD_HAS_BUMP: ShaderDataFlag = SD_HAS_BUMP_FROM_DISPLACEMENT | SD_HAS_BUMP_FROM_SURFACE;
/// Has true displacement.
pub const SD_HAS_DISPLACEMENT: ShaderDataFlag = 1 << 26;
/// Has constant emission (value stored in __shaders)
pub const SD_HAS_CONSTANT_EMISSION: ShaderDataFlag = 1 << 27;
/// Needs to access attributes for volume rendering
pub const SD_NEED_VOLUME_ATTRIBUTES: ShaderDataFlag = 1 << 28;
/// Shader has emission
pub const SD_HAS_EMISSION: ShaderDataFlag = 1 << 29;
/// Shader has ray-tracing.
pub const SD_HAS_RAYTRACE: ShaderDataFlag = 1 << 30;
/// Use back side for direct light sampling.
pub const SD_MIS_BACK: ShaderDataFlag = 1 << 31;

/// Object flags.
pub type ShaderDataObjectFlag = u32;
/// Holdout for camera rays.
pub const SD_OBJECT_HOLDOUT_MASK: ShaderDataObjectFlag = 1 << 0;
/// Has object motion blur.
pub const SD_OBJECT_MOTION: ShaderDataObjectFlag = 1 << 1;
/// Vertices have transform applied.
pub const SD_OBJECT_TRANSFORM_APPLIED: ShaderDataObjectFlag = 1 << 2;
/// The object's transform applies a negative scale.
pub const SD_OBJECT_NEGATIVE_SCALE: ShaderDataObjectFlag = 1 << 3;
/// Object has a volume shader.
pub const SD_OBJECT_HAS_VOLUME: ShaderDataObjectFlag = 1 << 4;
/// Object intersects AABB of an object with volume shader.
pub const SD_OBJECT_INTERSECTS_VOLUME: ShaderDataObjectFlag = 1 << 5;
/// Has position for motion vertices.
pub const SD_OBJECT_HAS_VERTEX_MOTION: ShaderDataObjectFlag = 1 << 6;
/// object is used to catch shadows
pub const SD_OBJECT_SHADOW_CATCHER: ShaderDataObjectFlag = 1 << 7;
/// object has volume attributes
pub const SD_OBJECT_HAS_VOLUME_ATTRIBUTES: ShaderDataObjectFlag = 1 << 8;
/// object is caustics caster
pub const SD_OBJECT_CAUSTICS_CASTER: ShaderDataObjectFlag = 1 << 9;
/// object is caustics receiver
pub const SD_OBJECT_CAUSTICS_RECEIVER: ShaderDataObjectFlag = 1 << 10;
/// object has attribute for volume motion
pub const SD_OBJECT_HAS_VOLUME_MOTION: ShaderDataObjectFlag = 1 << 11;
/// Geometry has per-corner normals instead of per-vertex.
pub const SD_OBJECT_HAS_CORNER_NORMALS: ShaderDataObjectFlag = 1 << 12;
/// object is using caustics
pub const SD_OBJECT_CAUSTICS: ShaderDataObjectFlag = SD_OBJECT_CAUSTICS_CASTER | SD_OBJECT_CAUSTICS_RECEIVER;
pub const SD_OBJECT_FLAGS: ShaderDataObjectFlag = SD_OBJECT_HOLDOUT_MASK
    | SD_OBJECT_MOTION
    | SD_OBJECT_TRANSFORM_APPLIED
    | SD_OBJECT_NEGATIVE_SCALE
    | SD_OBJECT_HAS_VOLUME
    | SD_OBJECT_INTERSECTS_VOLUME
    | SD_OBJECT_SHADOW_CATCHER
    | SD_OBJECT_HAS_VOLUME_ATTRIBUTES
    | SD_OBJECT_CAUSTICS
    | SD_OBJECT_HAS_VOLUME_MOTION
    | SD_OBJECT_HAS_CORNER_NORMALS;

/// Main shader state at a point on the surface or in a volume. All coordinates
/// are in world space.
///
/// Not the layout of the original: it never leaves the kernel.
#[derive(Clone, Copy, Debug)]
pub struct ShaderData {
    /// position
    pub P: Float3,
    /// smooth normal for shading
    pub N: Float3,
    /// true geometric normal
    pub Ng: Float3,
    /// view/incoming direction
    pub wi: Float3,

    /// combined type and curve segment for hair
    pub type_: i32,

    /// shader id
    pub shader: i32,
    /// booleans describing shader, see ShaderRuntimeFlag
    pub runtime_flag: i32,
    /// booleans describing shader, see ShaderDataFlag
    pub shader_flag: i32,
    /// booleans describing object of the shader, see ShaderDataObjectFlag
    pub object_flag: u32,

    /// Closure data, we store a fixed array of closures
    pub num_closure: i32,
    pub num_closure_left: i32,

    /// primitive id if there is one, ~0 otherwise
    pub prim: i32,

    /// parametric coordinates: barycentric weights for triangles
    pub u: f32,
    pub v: f32,
    /// object id if there is one, ~0 otherwise
    pub object: i32,

    /// motion blur sample time
    pub time: f32,

    /// length of the ray being shaded
    pub ray_length: f32,

    /// Radius of differential of P.
    pub dP: f32,
    /// Radius of differential of wi.
    pub dI: f32,
    /// differential of u, v
    pub du: differential,
    pub dv: differential,

    /// differential of P w.r.t. parametric coordinates. note that dPdu is
    /// not readily suitable as a tangent for shading on triangles.
    pub dPdu: Float3,
    pub dPdv: Float3,

    /// Object <-> world space transformations for motion blur, cached to avoid
    /// re-interpolating them constantly for shading.
    pub ob_tfm_motion: Transform,
    pub ob_itfm_motion: Transform,

    /// ray start position, only set for backgrounds
    pub ray_P: Float3,
    pub ray_dP: f32,

    /// LCG state for closures that require additional random numbers.
    pub lcg_state: u32,
    /// Random number for sampling the wavelength.
    pub rand_wavelength: f32,

    /// Closure weights summed directly, so we can evaluate
    /// emission and shadow transparency with MAX_CLOSURE 0.
    pub closure_emission_background: Spectrum,
    pub closure_transparent_extinction: Spectrum,

    /// `MAX_CLOSURE` closures and one more: `bsdf_alloc_maybe_emission` hands out the last one as a place for a closure
    /// that only has to exist until the function ends (a local variable in the original).
    pub closure: ShaderClosures,
}

impl ShaderData {
    /// The original leaves a new `ShaderData` uninitialised. Here only the closures are, see `ShaderClosures`.
    #[inline(always)]
    pub fn new() -> Self {
        let zero = Float3::zeroed();
        ShaderData {
            P: zero,
            N: zero,
            Ng: zero,
            wi: zero,
            type_: 0,
            shader: 0,
            runtime_flag: 0,
            shader_flag: 0,
            object_flag: 0,
            num_closure: 0,
            num_closure_left: 0,
            prim: 0,
            u: 0.0,
            v: 0.0,
            object: 0,
            time: 0.0,
            ray_length: 0.0,
            dP: 0.0,
            dI: 0.0,
            du: differential::zeroed(),
            dv: differential::zeroed(),
            dPdu: zero,
            dPdv: zero,
            ob_tfm_motion: Transform::zeroed(),
            ob_itfm_motion: Transform::zeroed(),
            ray_P: zero,
            ray_dP: 0.0,
            lcg_state: 0,
            rand_wavelength: 0.0,
            closure_emission_background: zero,
            closure_transparent_extinction: zero,
            closure: ShaderClosures::new(),
        }
    }
}

impl Default for ShaderData {
    fn default() -> Self {
        Self::new()
    }
}

pod_struct! {
    /// Compact volume closures storage.
    ///
    /// Used for decoupled direct/indirect light closure storage.
    ///
    /// This shares its basic layout with SHADER_CLOSURE_VOLUME_BASE and ShaderClosure,
    /// just without the normal and with less space for closure-specific parameters.
    /// That way, we can just cast ShaderClosure* to ShaderVolumeClosure* and assign it.
    pub struct ShaderVolumeClosure {
        pub weight: Spectrum,
        pub type_: ClosureType,
        pub sample_weight: f32,
        /// Space for closure-specific parameters.
        pub param: [f32; 3],
        pub _pad: [u32; 3],
    }
}

pod_struct! {
    pub struct ShaderVolumePhases {
        pub closure: [ShaderVolumeClosure; MAX_VOLUME_CLOSURE],
        pub num_closure: i32,
        pub _pad: [u32; 3],
    }
}

pod_struct! {
    pub struct VolumeStack {
        pub object: i32,
        pub shader: i32,
    }
}

pod_struct! {
    /// Struct to gather multiple nearby intersections.
    pub struct LocalIntersection {
        pub num_hits: i32,
        pub hits: [Intersection; LOCAL_MAX_HITS],
        pub _pad: [u32; 3],
        pub Ng: [Float3; LOCAL_MAX_HITS],
    }
}

pod_struct! {
    /// Constant Kernel Data
    ///
    /// These structs are passed from CPU to various devices, and the struct layout
    /// must match exactly. Structs are padded to ensure 16 byte alignment, and we
    /// do not use float3 because its size may not be the same on all devices.
    pub struct KernelCamera {
        /// type
        pub type_: i32,
        pub use_dof_or_motion_blur: i32,
        /// depth of field
        pub aperturesize: f32,
        pub blades: f32,
        pub bladesrotation: f32,
        pub focaldistance: f32,
        /// motion blur
        pub shuttertime: f32,
        pub num_motion_steps: i32,
        pub have_perspective_motion: i32,
        pub pad1: i32,
        pub pad2: i32,
        pub pad3: i32,
        /// panorama
        pub panorama_type: i32,
        pub fisheye_fov: f32,
        pub fisheye_lens: f32,
        pub fisheye_lens_polynomial_bias: f32,
        pub equirectangular_range: Float4,
        pub fisheye_lens_polynomial_coefficients: Float4,
        pub central_cylindrical_range: Float4,
        /// stereo
        pub interocular_offset: f32,
        pub convergence_distance: f32,
        pub pole_merge_angle_from: f32,
        pub pole_merge_angle_to: f32,
        /// matrices
        pub cameratoworld: Transform,
        pub rastertocamera: ProjectionTransform,
        /// differentials
        pub dx: Float4,
        pub dy: Float4,
        /// Scale up differentials for progressive rendering, so that mip levels for the
        /// full resolution are used rather than loading unnecessary lower levels.
        pub differential_scale: f32,
        /// clipping
        pub nearclip: f32,
        pub cliplength: f32,
        /// sensor size
        pub sensorwidth: f32,
        pub sensorheight: f32,
        /// render size
        pub width: f32,
        pub height: f32,
        /// anamorphic lens bokeh
        pub inv_aperture_ratio: f32,
        pub is_inside_volume: i32,
        pub _pad: [u32; 3],
        /// more matrices
        pub screentoworld: ProjectionTransform,
        pub rastertoworld: ProjectionTransform,
        pub ndctoworld: ProjectionTransform,
        pub worldtoscreen: ProjectionTransform,
        pub worldtoraster: ProjectionTransform,
        pub worldtondc: ProjectionTransform,
        pub worldtocamera: Transform,
        /// Stores changes in the projection matrix. Use for camera zoom motion
        /// blur and motion pass output for perspective camera.
        pub perspective_pre: ProjectionTransform,
        pub perspective_post: ProjectionTransform,
        /// Transforms for motion pass.
        pub motion_pass_pre: Transform,
        pub motion_pass_post: Transform,
        pub shutter_table_offset: i32,
        /// Rolling shutter
        pub rolling_shutter_type: i32,
        pub rolling_shutter_duration: f32,
        pub motion_position: i32,
    }
}

pod_struct! {
    pub struct KernelFilmConvert {
        pub pass_offset: i32,
        pub pass_stride: i32,
        pub pass_use_exposure: i32,
        pub pass_use_filter: i32,
        pub pass_divide: i32,
        pub pass_indirect: i32,
        pub pass_combined: i32,
        pub pass_sample_count: i32,
        pub pass_adaptive_aux_buffer: i32,
        pub pass_motion_weight: i32,
        pub pass_shadow_catcher: i32,
        pub pass_shadow_catcher_sample_count: i32,
        pub pass_shadow_catcher_matte: i32,
        pub pass_background: i32,
        pub scale: f32,
        pub exposure: f32,
        pub scale_exposure: f32,
        pub use_approximate_shadow_catcher: i32,
        pub use_approximate_shadow_catcher_background: i32,
        pub show_active_pixels: i32,
        /// Number of components to write to.
        pub num_components: i32,
        /// Number of floats per pixel. When zero is the same as `num_components`.
        /// NOTE: Is ignored for half4 destination.
        pub pixel_stride: i32,
        pub is_denoised: i32,
        /// Padding.
        pub pad1: i32,
    }
}

pub type KernelBVHLayout = i32;
pub const BVH_LAYOUT_NONE: KernelBVHLayout = 0;
pub const BVH_LAYOUT_BVH2: KernelBVHLayout = 1 << 0;
pub const BVH_LAYOUT_EMBREE: KernelBVHLayout = 1 << 1;
pub const BVH_LAYOUT_OPTIX: KernelBVHLayout = 1 << 2;
pub const BVH_LAYOUT_MULTI_OPTIX: KernelBVHLayout = 1 << 3;
pub const BVH_LAYOUT_MULTI_OPTIX_EMBREE: KernelBVHLayout = 1 << 4;
pub const BVH_LAYOUT_METAL: KernelBVHLayout = 1 << 5;
pub const BVH_LAYOUT_MULTI_METAL: KernelBVHLayout = 1 << 6;
pub const BVH_LAYOUT_MULTI_METAL_EMBREE: KernelBVHLayout = 1 << 7;
pub const BVH_LAYOUT_HIPRT: KernelBVHLayout = 1 << 8;
pub const BVH_LAYOUT_MULTI_HIPRT: KernelBVHLayout = 1 << 9;
pub const BVH_LAYOUT_MULTI_HIPRT_EMBREE: KernelBVHLayout = 1 << 10;
pub const BVH_LAYOUT_EMBREEGPU: KernelBVHLayout = 1 << 11;
pub const BVH_LAYOUT_MULTI_EMBREEGPU: KernelBVHLayout = 1 << 12;
pub const BVH_LAYOUT_MULTI_EMBREEGPU_EMBREE: KernelBVHLayout = 1 << 13;
/// Default BVH layout to use for CPU.
pub const BVH_LAYOUT_AUTO: KernelBVHLayout = BVH_LAYOUT_EMBREE;
pub const BVH_LAYOUT_ALL: KernelBVHLayout = BVH_LAYOUT_BVH2
    | BVH_LAYOUT_EMBREE
    | BVH_LAYOUT_OPTIX
    | BVH_LAYOUT_METAL
    | BVH_LAYOUT_HIPRT
    | BVH_LAYOUT_MULTI_HIPRT
    | BVH_LAYOUT_MULTI_HIPRT_EMBREE
    | BVH_LAYOUT_EMBREEGPU
    | BVH_LAYOUT_MULTI_EMBREEGPU
    | BVH_LAYOUT_MULTI_EMBREEGPU_EMBREE;

pod_struct! {
    pub struct KernelTables {
        pub filter_table_offset: i32,
        pub ggx_E: i32,
        pub ggx_Eavg: i32,
        pub ggx_glass_E: i32,
        pub ggx_glass_Eavg: i32,
        pub ggx_glass_inv_E: i32,
        pub ggx_glass_inv_Eavg: i32,
        pub sheen_ltc: i32,
        pub ggx_gen_schlick_ior_s: i32,
        pub ggx_gen_schlick_s: i32,
        pub thin_film_table: i32,
        pub pad2: i32,
    }
}

pod_struct! {
    pub struct KernelBake {
        pub use_: i32,
        pub object_index: i32,
        pub tri_offset: i32,
        pub use_camera: i32,
    }
}

pod_struct! {
    pub struct KernelLightLinkSet {
        pub light_tree_root: u32,
    }
}

pod_struct! {
    pub struct KernelSceneTime {
        pub time: f32,
        pub frame: f32,
    }
}

pod_struct! {
    #[repr(align(16))]
    pub struct KernelData {
        /// Features and limits.
        pub kernel_features: u64,
        pub max_closures: u32,
        pub max_shaders: u32,
        pub volume_stack_size: u32,
        pub _pad: [u32; 3],

        /// Always dynamic data members.
        pub cam: KernelCamera,
        pub bake: KernelBake,
        pub tables: KernelTables,
        pub light_link_sets: [KernelLightLinkSet; LIGHT_LINK_SET_MAX],
        pub scene_time: KernelSceneTime,
        pub _pad_scene_time: [u32; 2],

        /// Potentially specialized data members.
        pub background: KernelBackground,
        pub bvh: KernelBVH,
        pub film: KernelFilm,
        pub integrator: KernelIntegrator,
        pub image: KernelImage,
        pub svm_usage: KernelSVMUsage,

        /// Device specific BVH. In the original an Embree pointer or `int device_bvh, pad1`; never used here.
        pub device_bvh: u64,
        pub pad2: i32,
        pub pad3: i32,
    }
}

pod_struct! {
    /// Kernel data structures.
    pub struct KernelObject {
        pub tfm: Transform,
        pub itfm: Transform,
        pub pass_id: f32,
        pub random_number: f32,
        pub color: [f32; 3],
        pub alpha: f32,
        pub particle_index: i32,
        pub dupli_generated: [f32; 3],
        pub dupli_uv: [f32; 2],
        pub num_geom_steps: u16,
        pub num_tfm_steps: u16,
        pub numverts: i32,
        pub attribute_map_offset: u32,
        pub motion_offset: u32,
        /// Cached offset into attribute arrays, as these are accessed often.
        pub position_offset: i32,
        /// Union of `mesh_volume` and `gsplat`, see the functions of these names.
        pub u: [u32; 4],
        pub cryptomatte_object: f32,
        pub cryptomatte_asset: f32,
        pub shadow_terminator_shading_offset: f32,
        pub shadow_terminator_geometry_offset: f32,
        pub ao_distance: f32,
        pub lightgroup: i32,
        pub visibility: u32,
        pub primitive_type: i32,
        pub _pad: u32,
        /// TODO: separate array to avoid memory overhead when not used.
        pub light_set_membership: u64,
        pub receiver_light_set: u32,
        pub _pad1: u32,
        pub shadow_set_membership: u64,
        pub blocker_shadow_set: u32,
        pub _pad2: [u32; 3],
    }
}

pod_struct! {
    /// Information about mesh and volume objects.
    pub struct KernelObjectMeshVolume {
        pub num_prims: i32,
        pub volume_density: f32,
        pub volume_velocity_scale: f32,
        pub normal_offset: i32,
    }
}

pod_struct! {
    /// Information about Gaussian splat objects.
    pub struct KernelObjectGsplat {
        /// Offset for the attributes.
        /// The least significant bit denotes whether the attribute has motion.
        pub scale_offset_and_flag: i32,
        pub rotation_offset_and_flag: i32,
        pub radiance_base_offset_and_flag: i32,
        pub radiance_spherical_harmonics_rest_offset: i32,
    }
}

union_access! {
    KernelObject.u {
        mesh_volume mesh_volume_mut: KernelObjectMeshVolume;
        gsplat gsplat_mut: KernelObjectGsplat;
    }
}

pod_struct! {
    pub struct KernelCurve {
        pub shader_id: i32,
        pub first_key: i32,
        pub num_keys: i32,
        pub type_: i32,
    }
}

pod_struct! {
    pub struct KernelCurveSegment {
        pub prim: i32,
        pub type_: i32,
    }
}

pod_struct! {
    pub struct KernelSpotLight {
        pub dir: PackedFloat3,
        pub radius: f32,
        pub eval_fac: f32,
        pub cos_half_spot_angle: f32,
        pub half_cot_half_spot_angle: f32,
        pub spot_smooth: f32,
        pub is_sphere: i32,
        /// For non-uniform object scaling, the actual spread might be different.
        pub cos_half_larger_spread: f32,
        /// Distance from the apex of the smallest enclosing cone of the light spread to light center.
        pub ray_segment_dp: f32,
    }
}

pod_struct! {
    /// PointLight is SpotLight with only radius and invarea being used.
    pub struct KernelAreaLight {
        pub axis_u: PackedFloat3,
        pub len_u: f32,
        pub axis_v: PackedFloat3,
        pub len_v: f32,
        pub dir: PackedFloat3,
        pub invarea: f32,
        pub tan_half_spread: f32,
        pub normalize_spread: f32,
        pub pad: [f32; 2],
    }
}

pod_struct! {
    pub struct KernelSunLight {
        pub angle: f32,
        pub one_minus_cosangle: f32,
        pub half_inv_sin_half_angle: f32,
        pub pdf: f32,
        pub eval_fac: f32,
        pub pad: [f32; 3],
    }
}

pod_struct! {
    pub struct KernelLight {
        pub type_: i32,
        pub co: PackedFloat3,
        pub shader_id: i32,
        pub object_id: i32,
        pub max_bounces: f32,
        pub strength: [f32; 3],
        pub use_caustics: i32,
        pub pad: i32,
        /// Union of `spot`, `area` and `sun`, see the functions of these names.
        pub u: [u32; 16],
    }
}

union_access! {
    KernelLight.u {
        spot spot_mut: KernelSpotLight;
        area area_mut: KernelAreaLight;
        sun sun_mut: KernelSunLight;
    }
}

pod_struct! {
    pub struct KernelLightDistribution {
        pub totarea: f32,
        pub prim: i32,
        pub visibility_flag: i32,
        pub object_id: i32,
    }
}

pod_struct! {
    /// Bounding box.
    pub struct KernelBoundingBox {
        pub min: PackedFloat3,
        pub max: PackedFloat3,
    }
}

pod_struct! {
    pub struct KernelBoundingCone {
        pub axis: PackedFloat3,
        pub theta_o: f32,
        pub theta_e: f32,
    }
}

pub type LightTreeNodeType = u8;
pub const LIGHT_TREE_INSTANCE: LightTreeNodeType = 1 << 0;
pub const LIGHT_TREE_INNER: LightTreeNodeType = 1 << 1;
pub const LIGHT_TREE_LEAF: LightTreeNodeType = 1 << 2;
pub const LIGHT_TREE_DISTANT: LightTreeNodeType = 1 << 3;

pod_struct! {
    pub struct KernelLightTreeNode {
        /// Bounding box.
        pub bbox: KernelBoundingBox,
        /// Bounding cone.
        pub bcone: KernelBoundingCone,
        /// Energy.
        pub energy: f32,
        pub type_: LightTreeNodeType,
        pub _pad1: [u8; 3],
        /// Leaf nodes need to know the number of emitters stored.
        pub num_emitters: i32,
        /// Union of `leaf`, `inner` and `instance`, see the functions of these names.
        pub u: [u32; 2],
        /// Bit trail.
        pub bit_trail: u32,
        /// Bits to skip in the bit trail, to skip nodes in for specialized trees.
        pub bit_skip: u8,
        /// Padding.
        pub pad: [u8; 11],
    }
}

pod_struct! {
    pub struct KernelLightTreeNodeLeaf {
        /// The index of the first emitter.
        pub first_emitter: i32,
    }
}

pod_struct! {
    /// Indices of the children.
    pub struct KernelLightTreeNodeInner {
        pub left_child: i32,
        pub right_child: i32,
    }
}

pod_struct! {
    pub struct KernelLightTreeNodeInstance {
        /// A reference to the node with the subtree.
        pub reference: i32,
    }
}

union_access! {
    KernelLightTreeNode.u {
        leaf leaf_mut: KernelLightTreeNodeLeaf;
        inner inner_mut: KernelLightTreeNodeInner;
        instance instance_mut: KernelLightTreeNodeInstance;
    }
}

pod_struct! {
    pub struct KernelOctreeRoot {
        pub scale: PackedFloat3,
        pub id: i32,
        pub translation: PackedFloat3,
        pub shader: i32,
    }
}

pod_struct! {
    pub struct KernelOctreeNode {
        /// Index of the parent node in device vector `volume_tree_nodes`.
        pub parent: i32,
        /// Index of the first child node in device vector `volume_tree_nodes`. All children of the same
        /// node are stored in contiguous memory.
        pub first_child: i32,
        /// Minimal and maximal volume density inside the node.
        /// TODO(weizhen): we can make sigma Spectral for better accuracy. Since only root and leaf nodes
        /// need sigma, we can introduce `KernelOctreeInnerNode` to reduce the size of the struct.
        pub sigma: Extrema<f32>,
    }
}

pod_struct! {
    pub struct KernelLightTreeEmitter {
        /// Bounding cone.
        pub theta_o: f32,
        pub theta_e: f32,
        /// Energy.
        pub energy: f32,
        /// Union of `triangle`, `light` and `mesh`, see the functions of these names.
        pub u: [u32; 2],
        /// Object and shader.
        pub object_id: i32,
        pub visibility_flag: i32,
        /// Bit trail from root node to leaf node containing emitter.
        pub bit_trail: i32,
    }
}

pod_struct! {
    pub struct KernelLightTreeEmitterTriangle {
        /// The location in the triangles array.
        pub id: i32,
        pub emission_sampling: EmissionSampling,
    }
}

pod_struct! {
    pub struct KernelLightTreeEmitterLight {
        /// The location in the lights array.
        pub id: i32,
    }
}

pod_struct! {
    pub struct KernelLightTreeEmitterMesh {
        pub object_id: i32,
        pub node_id: i32,
    }
}

union_access! {
    KernelLightTreeEmitter.u {
        triangle triangle_mut: KernelLightTreeEmitterTriangle;
        light light_mut: KernelLightTreeEmitterLight;
        mesh mesh_mut: KernelLightTreeEmitterMesh;
    }
}

pod_struct! {
    pub struct KernelParticle {
        pub index: i32,
        pub age: f32,
        pub lifetime: f32,
        pub size: f32,
        pub rotation: Float4,
        /// Only XYZ are used of the following. float4 instead of float3 are used
        /// to ensure consistent padding/alignment across devices.
        pub location: Float4,
        pub velocity: Float4,
        pub angular_velocity: Float4,
    }
}

pod_struct! {
    pub struct KernelShader {
        pub constant_emission: [f32; 3],
        pub cryptomatte_id: f32,
        pub flags: i32,
        pub pass_id: i32,
        pub pad2: i32,
        pub pad3: i32,
    }
}

pod_struct! {
    /// Work Tiles
    pub struct KernelWorkTile {
        pub x: u32,
        pub y: u32,
        pub w: u32,
        pub h: u32,
        pub start_sample: u32,
        pub num_samples: u32,
        pub sample_offset: u32,
        pub offset: i32,
        pub stride: u32,
        /// Precalculated parameters used by init_from_camera kernel on GPU.
        pub path_index_offset: i32,
        pub work_size: i32,
    }
}

pod_struct! {
    /// Shader Evaluation.
    ///
    /// Position on a primitive on an object at which we want to evaluate the
    /// shader for example mesh displacement or light importance map.
    pub struct KernelShaderEvalInput {
        pub object: i32,
        pub prim: i32,
        pub u: f32,
        pub v: f32,
    }
}

pub type ShaderEvalResult = i32;
/// Shader evaluation is empty (e.g. no volume density, no emission from light, ..).
pub const SHADER_EVAL_EMPTY: ShaderEvalResult = 0;
/// Shader evaluation succeeded.
pub const SHADER_EVAL_OK: ShaderEvalResult = 1;
/// Cache miss means shader evaluation can not be used.
pub const SHADER_EVAL_CACHE_MISS: ShaderEvalResult = 2;

/// Device kernels.
///
/// Identifier for kernels that can be executed in device queues.
///
/// Some implementation details.
///
/// If the kernel uses shared CUDA memory, `CUDADeviceQueue::enqueue` is to be modified.
/// The path iteration kernels are handled in `PathTraceWorkGPU::enqueue_path_iteration`.
pub type DeviceKernel = i32;
pub const DEVICE_KERNEL_INTEGRATOR_INIT_FROM_CAMERA: DeviceKernel = 0;
pub const DEVICE_KERNEL_INTEGRATOR_INIT_FROM_BAKE: DeviceKernel = 1;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST: DeviceKernel = 2;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW: DeviceKernel = 3;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE: DeviceKernel = 4;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK: DeviceKernel = 5;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT: DeviceKernel = 6;
pub const DEVICE_KERNEL_INTEGRATOR_INTERSECT_MNEE: DeviceKernel = 7;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND: DeviceKernel = 8;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE: DeviceKernel = 9;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD: DeviceKernel = 10;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE: DeviceKernel = 11;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE: DeviceKernel = 12;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME: DeviceKernel = 13;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME_RAY_MARCHING: DeviceKernel = 14;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW: DeviceKernel = 15;
pub const DEVICE_KERNEL_INTEGRATOR_SHADE_DEDICATED_LIGHT: DeviceKernel = 16;
pub const DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING: DeviceKernel = 17;
pub const DEVICE_KERNEL_INTEGRATOR_MEGAKERNEL: DeviceKernel = 18;
pub const DEVICE_KERNEL_INTEGRATOR_QUEUED_PATHS_ARRAY: DeviceKernel = 19;
pub const DEVICE_KERNEL_INTEGRATOR_QUEUED_SHADOW_PATHS_ARRAY: DeviceKernel = 20;
pub const DEVICE_KERNEL_INTEGRATOR_ACTIVE_PATHS_ARRAY: DeviceKernel = 21;
pub const DEVICE_KERNEL_INTEGRATOR_TERMINATED_PATHS_ARRAY: DeviceKernel = 22;
pub const DEVICE_KERNEL_INTEGRATOR_SORTED_PATHS_ARRAY: DeviceKernel = 23;
pub const DEVICE_KERNEL_INTEGRATOR_SORT_BUCKET_PASS: DeviceKernel = 24;
pub const DEVICE_KERNEL_INTEGRATOR_SORT_WRITE_PASS: DeviceKernel = 25;
pub const DEVICE_KERNEL_INTEGRATOR_COMPACT_PATHS_ARRAY: DeviceKernel = 26;
pub const DEVICE_KERNEL_INTEGRATOR_COMPACT_STATES: DeviceKernel = 27;
pub const DEVICE_KERNEL_INTEGRATOR_TERMINATED_SHADOW_PATHS_ARRAY: DeviceKernel = 28;
pub const DEVICE_KERNEL_INTEGRATOR_COMPACT_SHADOW_PATHS_ARRAY: DeviceKernel = 29;
pub const DEVICE_KERNEL_INTEGRATOR_COMPACT_SHADOW_STATES: DeviceKernel = 30;
pub const DEVICE_KERNEL_INTEGRATOR_RESET: DeviceKernel = 31;
pub const DEVICE_KERNEL_INTEGRATOR_SHADOW_CATCHER_COUNT_POSSIBLE_SPLITS: DeviceKernel = 32;
pub const DEVICE_KERNEL_SHADER_EVAL_DISPLACE: DeviceKernel = 33;
pub const DEVICE_KERNEL_SHADER_EVAL_BACKGROUND: DeviceKernel = 34;
pub const DEVICE_KERNEL_SHADER_EVAL_CURVE_SHADOW_TRANSPARENCY: DeviceKernel = 35;
pub const DEVICE_KERNEL_SHADER_EVAL_VOLUME_DENSITY: DeviceKernel = 36;
pub const DEVICE_KERNEL_FILM_CONVERT_DEPTH: DeviceKernel = 37;
pub const DEVICE_KERNEL_FILM_CONVERT_DEPTH_HALF_RGBA: DeviceKernel = 38;
pub const DEVICE_KERNEL_FILM_CONVERT_MIST: DeviceKernel = 39;
pub const DEVICE_KERNEL_FILM_CONVERT_MIST_HALF_RGBA: DeviceKernel = 40;
pub const DEVICE_KERNEL_FILM_CONVERT_VOLUME_MAJORANT: DeviceKernel = 41;
pub const DEVICE_KERNEL_FILM_CONVERT_VOLUME_MAJORANT_HALF_RGBA: DeviceKernel = 42;
pub const DEVICE_KERNEL_FILM_CONVERT_SAMPLE_COUNT: DeviceKernel = 43;
pub const DEVICE_KERNEL_FILM_CONVERT_SAMPLE_COUNT_HALF_RGBA: DeviceKernel = 44;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT: DeviceKernel = 45;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT_HALF_RGBA: DeviceKernel = 46;
pub const DEVICE_KERNEL_FILM_CONVERT_LIGHT_PATH: DeviceKernel = 47;
pub const DEVICE_KERNEL_FILM_CONVERT_LIGHT_PATH_HALF_RGBA: DeviceKernel = 48;
pub const DEVICE_KERNEL_FILM_CONVERT_RGBE: DeviceKernel = 49;
pub const DEVICE_KERNEL_FILM_CONVERT_RGBE_HALF_RGBA: DeviceKernel = 50;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT3: DeviceKernel = 51;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT3_HALF_RGBA: DeviceKernel = 52;
pub const DEVICE_KERNEL_FILM_CONVERT_MOTION: DeviceKernel = 53;
pub const DEVICE_KERNEL_FILM_CONVERT_MOTION_HALF_RGBA: DeviceKernel = 54;
pub const DEVICE_KERNEL_FILM_CONVERT_CRYPTOMATTE: DeviceKernel = 55;
pub const DEVICE_KERNEL_FILM_CONVERT_CRYPTOMATTE_HALF_RGBA: DeviceKernel = 56;
pub const DEVICE_KERNEL_FILM_CONVERT_SHADOW_CATCHER: DeviceKernel = 57;
pub const DEVICE_KERNEL_FILM_CONVERT_SHADOW_CATCHER_HALF_RGBA: DeviceKernel = 58;
pub const DEVICE_KERNEL_FILM_CONVERT_SHADOW_CATCHER_MATTE_WITH_SHADOW: DeviceKernel = 59;
pub const DEVICE_KERNEL_FILM_CONVERT_SHADOW_CATCHER_MATTE_WITH_SHADOW_HALF_RGBA: DeviceKernel = 60;
pub const DEVICE_KERNEL_FILM_CONVERT_COMBINED: DeviceKernel = 61;
pub const DEVICE_KERNEL_FILM_CONVERT_COMBINED_HALF_RGBA: DeviceKernel = 62;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT4: DeviceKernel = 63;
pub const DEVICE_KERNEL_FILM_CONVERT_FLOAT4_HALF_RGBA: DeviceKernel = 64;
pub const DEVICE_KERNEL_ADAPTIVE_SAMPLING_CONVERGENCE_CHECK: DeviceKernel = 65;
pub const DEVICE_KERNEL_ADAPTIVE_SAMPLING_CONVERGENCE_FILTER_X: DeviceKernel = 66;
pub const DEVICE_KERNEL_ADAPTIVE_SAMPLING_CONVERGENCE_FILTER_Y: DeviceKernel = 67;
pub const DEVICE_KERNEL_FILTER_GUIDING_PREPROCESS: DeviceKernel = 68;
pub const DEVICE_KERNEL_FILTER_GUIDING_PREPROCESS_TO_SURFACE: DeviceKernel = 69;
pub const DEVICE_KERNEL_FILTER_GUIDING_SET_FAKE_ALBEDO: DeviceKernel = 70;
pub const DEVICE_KERNEL_FILTER_COLOR_PREPROCESS: DeviceKernel = 71;
pub const DEVICE_KERNEL_FILTER_COLOR_PREPROCESS_TO_SURFACE: DeviceKernel = 72;
pub const DEVICE_KERNEL_FILTER_COLOR_POSTPROCESS: DeviceKernel = 73;
pub const DEVICE_KERNEL_FILTER_COLOR_POSTPROCESS_FROM_SURFACE: DeviceKernel = 74;
pub const DEVICE_KERNEL_FILTER_COLOR_FLIP_Y: DeviceKernel = 75;
pub const DEVICE_KERNEL_VOLUME_GUIDING_FILTER_X: DeviceKernel = 76;
pub const DEVICE_KERNEL_VOLUME_GUIDING_FILTER_Y: DeviceKernel = 77;
pub const DEVICE_KERNEL_CRYPTOMATTE_POSTPROCESS: DeviceKernel = 78;
pub const DEVICE_KERNEL_PREFIX_SUM: DeviceKernel = 79;
pub const DEVICE_KERNEL_NUM: DeviceKernel = 80;
