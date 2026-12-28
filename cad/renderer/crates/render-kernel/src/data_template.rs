/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/data_template.h`.

use render_math::*;

pod_struct! {
    #[repr(align(16))]
    pub struct KernelBackground {
        /// xyz store direction, w the angle. float4 instead of float3 is used
        /// to ensure consistent padding/alignment across devices.
        pub sun: Float4,
        pub use_sun_guiding: i32,
        /// Only shader index.
        pub surface_shader: i32,
        pub volume_shader: i32,
        pub transparent: i32,
        pub transparent_roughness_squared_threshold: f32,
        /// Sun sampling.
        pub sun_weight: f32,
        /// Importance map sampling.
        pub map_weight: f32,
        pub portal_weight: f32,
        pub map_res_x: i32,
        pub map_res_y: i32,
        /// Ray differential used for generating the importance map.
        pub map_dD: f32,
        /// Multiple importance sampling.
        pub use_mis: i32,
        /// Light-group.
        pub lightgroup: i32,
        /// Object Index.
        pub object_index: i32,
        /// Padding.
        pub pad1: i32,
        pub _pad: u32,
    }
}

pod_struct! {
    /// BVH: own BVH2 if no native device acceleration struct used.
    #[repr(align(16))]
    pub struct KernelBVH {
        pub root: i32,
        pub have_motion: i32,
        pub have_curves: i32,
        pub have_points: i32,
        pub have_volumes: i32,
        pub bvh_layout: i32,
        pub use_bvh_steps: i32,
        pub curve_subdivisions: i32,
    }
}

pod_struct! {
    /// Film.
    #[repr(align(16))]
    pub struct KernelFilm {
        /// XYZ to rendering color space transform. float4 instead of float3 to
        /// ensure consistent padding/alignment across devices.
        pub xyz_to_r: Float4,
        pub xyz_to_g: Float4,
        pub xyz_to_b: Float4,
        pub rgb_to_y: Float4,
        pub white_xyz: Float4,
        /// Rec709 to rendering color space.
        pub rec709_to_r: Float4,
        pub rec709_to_g: Float4,
        pub rec709_to_b: Float4,
        pub is_rec709: i32,
        /// Exposure.
        pub exposure: f32,
        /// Passed used.
        pub pass_flag: i32,
        pub denoising_pass_flag: i32,
        pub light_pass_flag: i32,
        /// Pass offsets.
        pub pass_stride: i32,
        pub pass_combined: i32,
        pub pass_depth: i32,
        pub pass_position: i32,
        pub pass_normal: i32,
        pub pass_roughness: i32,
        pub pass_motion: i32,
        pub pass_motion_weight: i32,
        pub pass_uv: i32,
        pub pass_object_id: i32,
        pub pass_material_id: i32,
        pub pass_diffuse_color: i32,
        pub pass_glossy_color: i32,
        pub pass_transmission_color: i32,
        pub pass_diffuse_indirect: i32,
        pub pass_glossy_indirect: i32,
        pub pass_transmission_indirect: i32,
        pub pass_volume_indirect: i32,
        pub pass_diffuse_direct: i32,
        pub pass_glossy_direct: i32,
        pub pass_transmission_direct: i32,
        pub pass_volume_direct: i32,
        pub pass_volume_scatter: i32,
        pub pass_volume_scatter_denoised: i32,
        pub pass_volume_transmit: i32,
        pub pass_volume_transmit_denoised: i32,
        pub pass_volume_majorant: i32,
        pub pass_volume_majorant_sample_count: i32,
        pub pass_emission: i32,
        pub pass_background: i32,
        pub pass_ao: i32,
        pub pass_alpha_threshold: f32,
        pub pass_shadow_catcher: i32,
        pub pass_shadow_catcher_sample_count: i32,
        pub pass_shadow_catcher_matte: i32,
        pub pass_render_time: i32,
        /// Cryptomatte.
        pub cryptomatte_passes: i32,
        pub cryptomatte_depth: i32,
        pub pass_cryptomatte: i32,
        /// Adaptive sampling.
        pub pass_adaptive_aux_buffer: i32,
        pub pass_sample_count: i32,
        /// Mist.
        pub pass_mist: i32,
        pub mist_start: f32,
        pub mist_inv_depth: f32,
        pub mist_falloff: f32,
        /// Denoising.
        pub pass_denoising_albedo: i32,
        pub pass_denoising_specular_albedo: i32,
        pub pass_denoising_normal: i32,
        pub pass_denoising_roughness: i32,
        pub pass_denoising_depth: i32,
        pub pass_denoising_backward_motion: i32,
        pub pass_denoising_specular_motion: i32,
        pub denoising_pass_options_flag: i32,
        /// AOVs.
        pub pass_aov_color: i32,
        pub pass_aov_value: i32,
        /// Light groups.
        pub pass_lightgroup: i32,
        /// Baking.
        pub pass_bake_primitive: i32,
        pub pass_bake_seed: i32,
        pub pass_bake_differential: i32,
        /// Shadow catcher.
        pub use_approximate_shadow_catcher: i32,
        /// Path Guiding
        pub pass_guiding_color: i32,
        pub pass_guiding_probability: i32,
        pub pass_guiding_avg_roughness: i32,
        /// Padding.
        pub pad1: i32,
        pub _pad: [u32; 3],
    }
}

pod_struct! {
    /// Integrator.
    #[repr(align(16))]
    pub struct KernelIntegrator {
        /// Emission.
        pub use_direct_light: i32,
        pub use_light_mis: i32,
        pub use_light_tree: i32,
        pub num_lights: i32,
        pub num_distant_lights: i32,
        pub num_background_lights: i32,
        /// Portal sampling.
        pub num_portals: i32,
        pub portal_offset: i32,
        /// Flat light distribution.
        pub num_distribution: i32,
        pub distribution_pdf_triangles: f32,
        pub distribution_pdf_lights: f32,
        pub light_inv_rr_threshold: f32,
        /// Bounces.
        pub min_bounce: i32,
        pub max_bounce: i32,
        pub max_diffuse_bounce: i32,
        pub max_glossy_bounce: i32,
        pub max_transmission_bounce: i32,
        pub max_volume_bounce: i32,
        /// AO bounces.
        pub ao_bounces: i32,
        pub ao_bounces_distance: f32,
        pub ao_bounces_factor: f32,
        pub ao_additive_factor: f32,
        /// Transparency.
        pub transparent_min_bounce: i32,
        pub transparent_max_bounce: i32,
        pub transparent_shadows: i32,
        /// Caustics.
        pub caustics_reflective: i32,
        pub caustics_refractive: i32,
        pub filter_glossy: f32,
        pub differential_widen_scale: f32,
        /// Seed.
        pub seed: i32,
        /// Clamp.
        pub sample_clamp_direct: f32,
        pub sample_clamp_indirect: f32,
        /// Caustics.
        pub use_caustics: i32,
        /// Sampling pattern.
        pub sampling_pattern: i32,
        pub scrambling_distance: f32,
        /// Sobol pattern.
        pub tabulated_sobol_sequence_size: i32,
        pub sobol_index_mask: i32,
        pub blue_noise_sequence_length: i32,
        /// Volume render.
        pub use_volumes: i32,
        pub volume_ray_marching: i32,
        pub volume_max_steps: i32,
        /// Shadow catcher.
        pub has_shadow_catcher: i32,
        /// Closure filter.
        pub filter_closures: i32,
        /// MIS debugging.
        pub direct_light_sampling_type: i32,
        /// Path Guiding
        pub surface_guiding_probability: f32,
        pub volume_guiding_probability: f32,
        pub guiding_distribution_type: i32,
        pub guiding_directional_sampling_type: i32,
        pub guiding_roughness_threshold: f32,
        pub use_guiding: i32,
        pub train_guiding: i32,
        pub use_surface_guiding: i32,
        pub use_volume_guiding: i32,
        pub use_guiding_direct_light: i32,
        pub use_guiding_mis_weights: i32,
        pub pad1: i32,
        pub pixel_jitter: Float2,
        pub _pad: [u32; 2],
    }
}

pod_struct! {
    /// Image.
    #[repr(align(16))]
    pub struct KernelImage {
        pub mip_bias: f32,
        /// Padding.
        pub pad1: i32,
        pub pad2: i32,
        pub pad3: i32,
    }
}

pod_struct! {
    /// SVM. For shader specialization.
    #[repr(align(16))]
    pub struct KernelSVMUsage {
        pub NODE_END: i32,
        pub NODE_SHADER_JUMP: i32,
        pub NODE_CLOSURE_BSDF: i32,
        pub NODE_CLOSURE_EMISSION: i32,
        pub NODE_CLOSURE_BACKGROUND: i32,
        pub NODE_CLOSURE_SET_WEIGHT: i32,
        pub NODE_CLOSURE_WEIGHT: i32,
        pub NODE_EMISSION_WEIGHT: i32,
        pub NODE_MIX_CLOSURE: i32,
        pub NODE_JUMP_IF_ZERO: i32,
        pub NODE_JUMP_IF_ONE: i32,
        pub NODE_GEOMETRY: i32,
        pub NODE_GEOMETRY_DERIVATIVE: i32,
        pub NODE_CONVERT: i32,
        pub NODE_CONVERT_DERIVATIVE: i32,
        pub NODE_TEX_COORD: i32,
        pub NODE_TEX_COORD_DERIVATIVE: i32,
        pub NODE_VALUE_F: i32,
        pub NODE_VALUE_F_DERIVATIVE: i32,
        pub NODE_VALUE_V: i32,
        pub NODE_VALUE_V_DERIVATIVE: i32,
        pub NODE_ATTR: i32,
        pub NODE_ATTR_DERIVATIVE: i32,
        pub NODE_SET_DISPLACEMENT: i32,
        pub NODE_DISPLACEMENT: i32,
        pub NODE_VECTOR_DISPLACEMENT: i32,
        pub NODE_TEX_IMAGE: i32,
        pub NODE_TEX_IMAGE_DERIVATIVE: i32,
        pub NODE_TEX_IMAGE_BOX: i32,
        pub NODE_TEX_IMAGE_BOX_DERIVATIVE: i32,
        pub NODE_TEX_NOISE: i32,
        pub NODE_SET_BUMP: i32,
        pub NODE_CLOSURE_SET_NORMAL: i32,
        pub NODE_ENTER_BUMP_EVAL: i32,
        pub NODE_LEAVE_BUMP_EVAL: i32,
        pub NODE_HSV: i32,
        pub NODE_CLOSURE_HOLDOUT: i32,
        pub NODE_FRESNEL: i32,
        pub NODE_LAYER_WEIGHT: i32,
        pub NODE_CLOSURE_VOLUME: i32,
        pub NODE_VOLUME_COEFFICIENTS: i32,
        pub NODE_PRINCIPLED_VOLUME: i32,
        pub NODE_MATH: i32,
        pub NODE_BOOLEAN_MATH: i32,
        pub NODE_INTEGER_MATH: i32,
        pub NODE_VECTOR_MATH: i32,
        pub NODE_VECTOR_MATH_DERIVATIVE: i32,
        pub NODE_RGB_RAMP: i32,
        pub NODE_GAMMA: i32,
        pub NODE_BRIGHTCONTRAST: i32,
        pub NODE_LIGHT_PATH: i32,
        pub NODE_OBJECT_INFO: i32,
        pub NODE_PARTICLE_INFO: i32,
        pub NODE_HAIR_INFO: i32,
        pub NODE_POINT_INFO: i32,
        pub NODE_TEXTURE_MAPPING: i32,
        pub NODE_TEXTURE_MAPPING_DERIVATIVE: i32,
        pub NODE_MAPPING: i32,
        pub NODE_MAPPING_DERIVATIVE: i32,
        pub NODE_MIN_MAX: i32,
        pub NODE_CAMERA: i32,
        pub NODE_TEX_ENVIRONMENT: i32,
        pub NODE_TEX_ENVIRONMENT_DERIVATIVE: i32,
        pub NODE_TEX_SKY: i32,
        pub NODE_TEX_GRADIENT: i32,
        pub NODE_TEX_VORONOI: i32,
        pub NODE_TEX_GABOR: i32,
        pub NODE_TEX_WAVE: i32,
        pub NODE_TEX_MAGIC: i32,
        pub NODE_TEX_CHECKER: i32,
        pub NODE_TEX_BRICK: i32,
        pub NODE_TEX_WHITE_NOISE: i32,
        pub NODE_NORMAL: i32,
        pub NODE_LIGHT_FALLOFF: i32,
        pub NODE_IES: i32,
        pub NODE_CURVES: i32,
        pub NODE_TANGENT: i32,
        pub NODE_TANGENT_DERIVATIVE: i32,
        pub NODE_NORMAL_MAP: i32,
        pub NODE_RADIAL_TILING: i32,
        pub NODE_INVERT: i32,
        pub NODE_MIX: i32,
        pub NODE_SEPARATE_COLOR: i32,
        pub NODE_COMBINE_COLOR: i32,
        pub NODE_SEPARATE_VECTOR: i32,
        pub NODE_SEPARATE_VECTOR_DERIVATIVE: i32,
        pub NODE_COMBINE_VECTOR: i32,
        pub NODE_COMBINE_VECTOR_DERIVATIVE: i32,
        pub NODE_GET_VECTOR_COMPONENT: i32,
        pub NODE_GET_VECTOR_COMPONENT_DERIVATIVE: i32,
        pub NODE_VECTOR_ROTATE: i32,
        pub NODE_VECTOR_TRANSFORM: i32,
        pub NODE_WIREFRAME: i32,
        pub NODE_WAVELENGTH: i32,
        pub NODE_BLACKBODY: i32,
        pub NODE_MAP_RANGE: i32,
        pub NODE_VECTOR_MAP_RANGE: i32,
        pub NODE_CLAMP: i32,
        pub NODE_BEVEL: i32,
        pub NODE_AMBIENT_OCCLUSION: i32,
        pub NODE_RAYCAST: i32,
        pub NODE_AOV_START: i32,
        pub NODE_AOV_COLOR: i32,
        pub NODE_AOV_VALUE: i32,
        pub NODE_FLOAT_CURVE: i32,
        pub NODE_MIX_COLOR: i32,
        pub NODE_MIX_FLOAT: i32,
        pub NODE_MIX_VECTOR: i32,
        pub NODE_MIX_VECTOR_NON_UNIFORM: i32,
        pub NODE_SCENE_TIME: i32,
        pub NODE_NONE: i32,
        pub NODE_PAD1: i32,
    }
}
