/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/integrator.h` and `scene/integrator.cpp`, and of `integrator/adaptive_sampling.h`. Path guiding is left
//! out: the plain kernel does not have it.

use render_kernel::features::*;
use render_kernel::types::*;
use render_math::*;

use super::devicescene::DeviceScene;
use super::object::ObjectManager;
use super::scene::{Scene, SceneError};
use super::tabulated_sobol::tabulated_sobol_generate_4D;
use crate::graph::{Node, node_define};
use crate::node_enum;
use crate::util::task::parallel_for_rows;

pub type DenoiserType = i32;
pub const DENOISER_NONE: DenoiserType = 0;
pub const DENOISER_OPTIX: DenoiserType = 2;
pub const DENOISER_OPENIMAGEDENOISE: DenoiserType = 4;
pub const DENOISER_DLSS: DenoiserType = 8;

pub type DenoiserPassMask = i32;
pub const DENOISER_PASS_NONE: DenoiserPassMask = 0;
pub const DENOISER_PASS_ALBEDO: DenoiserPassMask = 1 << 0;
pub const DENOISER_PASS_SPECULAR_ALBEDO: DenoiserPassMask = 1 << 1;
pub const DENOISER_PASS_NORMAL: DenoiserPassMask = 1 << 2;
pub const DENOISER_PASS_ROUGHNESS: DenoiserPassMask = 1 << 3;
pub const DENOISER_PASS_DEPTH: DenoiserPassMask = 1 << 4;
pub const DENOISER_PASS_BACKWARD_MOTION: DenoiserPassMask = 1 << 5;
pub const DENOISER_PASS_SPECULAR_MOTION: DenoiserPassMask = 1 << 6;

pub type DenoiserPrefilter = i32;
/// Best quality of the result without extra processing time, but requires guiding passes to be
/// noise-free.
pub const DENOISER_PREFILTER_NONE: DenoiserPrefilter = 1;
/// Denoise color and guiding passes together.
/// Improves quality when guiding passes are noisy using least amount of extra processing time.
pub const DENOISER_PREFILTER_FAST: DenoiserPrefilter = 2;
/// Prefilter noisy guiding passes before denoising color.
/// Improves quality when guiding passes are noisy using extra processing time.
pub const DENOISER_PREFILTER_ACCURATE: DenoiserPrefilter = 3;

pub type DenoiserQuality = i32;
pub const DENOISER_QUALITY_HIGH: DenoiserQuality = 1;
pub const DENOISER_QUALITY_BALANCED: DenoiserQuality = 2;
pub const DENOISER_QUALITY_FAST: DenoiserQuality = 3;

/// Halton sequence generator using only integer numbers.
/// See https://doi.org/10.1016/0010-4655(91)90064-R for details.
fn halton(a: &mut i32, b: &mut i32, base: i32) -> f32 {
    let x = *b - *a;
    if x == 1 {
        *a = 1;
        *b *= base;
    } else {
        let mut y = *b / base;
        while x <= y {
            y /= base;
        }
        *a = (1 + base) * y - x;
    }
    *a as f32 / *b as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HaltonSequence {
    a2: i32,
    b2: i32,
    a3: i32,
    b3: i32,
}

impl Default for HaltonSequence {
    fn default() -> Self {
        HaltonSequence { a2: 0, b2: 1, a3: 0, b3: 1 }
    }
}

impl HaltonSequence {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn next(&mut self) -> Float2 {
        make_float2(halton(&mut self.a2, &mut self.b2, 2) - 0.5, halton(&mut self.a3, &mut self.b3, 3) - 0.5)
    }
}

node_enum! {
    static DIRECT_LIGHT_SAMPLING_TYPE:
        "multiple_importance_sampling" => DIRECT_LIGHT_SAMPLING_MIS,
        "forward_path_tracing" => DIRECT_LIGHT_SAMPLING_FORWARD,
        "next_event_estimation" => DIRECT_LIGHT_SAMPLING_NEE
}
node_enum! {
    static GUIDING_DISTRIBUTION:
        "PARALLAX_AWARE_VMM" => GUIDING_TYPE_PARALLAX_AWARE_VMM,
        "DIRECTIONAL_QUAD_TREE" => GUIDING_TYPE_DIRECTIONAL_QUAD_TREE,
        "VMM" => GUIDING_TYPE_VMM
}
node_enum! {
    static GUIDING_DIRECTIONAL_SAMPLING_TYPE:
        "MIS" => GUIDING_DIRECTIONAL_SAMPLING_TYPE_PRODUCT_MIS,
        "RIS" => GUIDING_DIRECTIONAL_SAMPLING_TYPE_RIS,
        "ROUGHNESS" => GUIDING_DIRECTIONAL_SAMPLING_TYPE_ROUGHNESS
}
node_enum! {
    static SAMPLING_PATTERN:
        "sobol_burley" => SAMPLING_PATTERN_SOBOL_BURLEY,
        "tabulated_sobol" => SAMPLING_PATTERN_TABULATED_SOBOL,
        "blue_noise_pure" => SAMPLING_PATTERN_BLUE_NOISE_PURE,
        "blue_noise_round" => SAMPLING_PATTERN_BLUE_NOISE_ROUND,
        "blue_noise_first" => SAMPLING_PATTERN_BLUE_NOISE_FIRST
}
node_enum! {
    static DENOISER_TYPE:
        "none" => DENOISER_NONE,
        "optix" => DENOISER_OPTIX,
        "openimagedenoise" => DENOISER_OPENIMAGEDENOISE,
        "dlss" => DENOISER_DLSS
}
node_enum! {
    static DENOISER_PREFILTER:
        "none" => DENOISER_PREFILTER_NONE,
        "fast" => DENOISER_PREFILTER_FAST,
        "accurate" => DENOISER_PREFILTER_ACCURATE
}
node_enum! {
    static DENOISER_QUALITY:
        "high" => DENOISER_QUALITY_HIGH,
        "balanced" => DENOISER_QUALITY_BALANCED,
        "fast" => DENOISER_QUALITY_FAST
}

/// Maximum number of samples, beyond which we are likely to run into
/// precision issues for sampling patterns.
pub const MAX_SAMPLES: i32 = 1 << 24;

node_define! {
    /// How paths are followed, and how many.
    pub struct Integrator: "integrator" {
        SOCKET_INT(min_bounce, "Min Bounce", 0);
        SOCKET_INT(max_bounce, "Max Bounce", 7);

        SOCKET_INT(max_diffuse_bounce, "Max Diffuse Bounce", 7);
        SOCKET_INT(max_glossy_bounce, "Max Glossy Bounce", 7);
        SOCKET_INT(max_transmission_bounce, "Max Transmission Bounce", 7);
        SOCKET_INT(max_volume_bounce, "Max Volume Bounce", 7);

        SOCKET_INT(transparent_min_bounce, "Transparent Min Bounce", 0);
        SOCKET_INT(transparent_max_bounce, "Transparent Max Bounce", 7);

        SOCKET_ENUM(direct_light_sampling_type: DirectLightSamplingType, "Direct Light Sampling Type",
            DIRECT_LIGHT_SAMPLING_TYPE, DIRECT_LIGHT_SAMPLING_MIS);

        SOCKET_INT(ao_bounces, "AO Bounces", 0);
        SOCKET_FLOAT(ao_factor, "AO Factor", 0.0);
        SOCKET_FLOAT(ao_distance, "AO Distance", FLT_MAX);
        SOCKET_FLOAT(ao_additive_factor, "AO Additive Factor", 0.0);

        SOCKET_BOOLEAN(volume_ray_marching, "Biased", false);
        SOCKET_INT(volume_max_steps, "Volume Max Steps", 1024);
        SOCKET_FLOAT(volume_step_rate, "Volume Step Rate", 1.0);

        SOCKET_BOOLEAN(use_guiding, "Guiding", false);
        SOCKET_BOOLEAN(deterministic_guiding, "Deterministic Guiding", true);
        SOCKET_BOOLEAN(use_surface_guiding, "Surface Guiding", true);
        SOCKET_FLOAT(surface_guiding_probability, "Surface Guiding Probability", 0.5);
        SOCKET_BOOLEAN(use_volume_guiding, "Volume Guiding", true);
        SOCKET_FLOAT(volume_guiding_probability, "Volume Guiding Probability", 0.5);
        SOCKET_INT(guiding_training_samples, "Training Samples", 128);
        SOCKET_BOOLEAN(use_guiding_direct_light, "Guide Direct Light", true);
        SOCKET_BOOLEAN(use_guiding_mis_weights, "Use MIS Weights", true);
        SOCKET_ENUM(guiding_distribution_type: GuidingDistributionType, "Guiding Distribution Type",
            GUIDING_DISTRIBUTION, GUIDING_TYPE_PARALLAX_AWARE_VMM);
        SOCKET_ENUM(guiding_directional_sampling_type: GuidingDirectionalSamplingType,
            "Guiding Directional Sampling Type", GUIDING_DIRECTIONAL_SAMPLING_TYPE,
            GUIDING_DIRECTIONAL_SAMPLING_TYPE_RIS);
        SOCKET_FLOAT(guiding_roughness_threshold, "Guiding Roughness Threshold", 0.05);

        SOCKET_BOOLEAN(caustics_reflective, "Reflective Caustics", true);
        SOCKET_BOOLEAN(caustics_refractive, "Refractive Caustics", true);
        SOCKET_FLOAT(filter_glossy, "Filter Glossy", 1.0);

        SOCKET_BOOLEAN(use_direct_light, "Use Direct Light", true);
        SOCKET_BOOLEAN(use_indirect_light, "Use Indirect Light", true);
        SOCKET_BOOLEAN(use_diffuse, "Use Diffuse", true);
        SOCKET_BOOLEAN(use_glossy, "Use Glossy", true);
        SOCKET_BOOLEAN(use_transmission, "Use Transmission", true);
        SOCKET_BOOLEAN(use_emission, "Use Emission", true);

        SOCKET_INT(seed, "Seed", 0);
        SOCKET_FLOAT(sample_clamp_direct, "Sample Clamp Direct", 0.0);
        SOCKET_FLOAT(sample_clamp_indirect, "Sample Clamp Indirect", 10.0);
        SOCKET_BOOLEAN(motion_blur, "Motion Blur", false);

        SOCKET_INT(aa_samples, "AA Samples", 0);
        SOCKET_BOOLEAN(use_sample_subset, "Use Sample Subset", false);
        SOCKET_INT(sample_subset_offset, "Sample Subset Offset", 0);
        SOCKET_INT(sample_subset_length, "Sample Subset Length", MAX_SAMPLES);

        SOCKET_BOOLEAN(use_adaptive_sampling, "Use Adaptive Sampling", true);
        SOCKET_FLOAT(adaptive_threshold, "Adaptive Threshold", 0.01);
        SOCKET_INT(adaptive_min_samples, "Adaptive Min Samples", 0);

        SOCKET_BOOLEAN(use_light_tree, "Use light tree to optimize many light sampling", true);
        SOCKET_FLOAT(light_sampling_threshold, "Light Sampling Threshold", 0.0);

        SOCKET_ENUM(sampling_pattern: SamplingPattern, "Sampling Pattern", SAMPLING_PATTERN,
            SAMPLING_PATTERN_TABULATED_SOBOL);
        SOCKET_FLOAT(scrambling_distance, "Scrambling Distance", 1.0);
        SOCKET_BOOLEAN(use_pixel_jitter, "Use Pixel Jitter", false);
        SOCKET_BOOLEAN(use_custom_pixel_jitter_sample, "Use custom pixel jitter sample value", false);
        SOCKET_FLOAT_ARRAY(custom_pixel_jitter_sample, "Custom pixel jitter sample overwrite value", Vec::new());

        /* Default to accurate denoising with OpenImageDenoise. For interactive viewport
         * it's best use OptiX and disable the normal pass since it does not always have
         * the desired effect for that denoiser. */
        SOCKET_BOOLEAN(use_denoise, "Use Denoiser", false);
        SOCKET_ENUM(denoiser_type: DenoiserType, "Denoiser Type", DENOISER_TYPE, DENOISER_OPENIMAGEDENOISE);
        SOCKET_INT(denoise_start_sample, "Start Sample to Denoise", 0);
        SOCKET_INT(denoiser_passes, "Denoiser Passes", DENOISER_PASS_ALBEDO | DENOISER_PASS_NORMAL);
        SOCKET_ENUM(denoiser_prefilter: DenoiserPrefilter, "Denoiser Prefilter", DENOISER_PREFILTER,
            DENOISER_PREFILTER_ACCURATE);
        SOCKET_BOOLEAN(denoise_use_gpu, "Denoise on GPU", true);
        SOCKET_ENUM(denoiser_quality: DenoiserQuality, "Denoiser Quality", DENOISER_QUALITY, DENOISER_QUALITY_HIGH);
        SOCKET_FLOAT(denoiser_upscale_factor, "Denoiser Upscale Factor", 1.0);
    }
    fields {
        pixel_jitter_state: HaltonSequence = HaltonSequence::default(),
        pixel_jitter_frame: i32 = 0,
        scene_has_shadow_catcher: bool = false,
        /// Shadow catcher status might have to be recalculated after a change of the objects.
        shadow_catcher_needs_recalc: bool = false,
    }
}

/// `AdaptiveSampling` of `integrator/adaptive_sampling.h`: pixels without noise get no more samples.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AdaptiveSampling {
    pub use_: bool,
    /// Rate at which filtering is performed. Must be a power of two.
    pub adaptive_step: i32,
    pub min_samples: i32,
    pub threshold: f32,
}

impl AdaptiveSampling {
    /// Align number of samples so that they align with the adaptive filtering.
    ///
    /// Returns the new value for the `num_samples` so that after rendering so many samples on top
    /// of `start_sample` filtering is required.
    pub fn align_samples(&self, start_sample: i32, num_samples: i32) -> i32 {
        if !self.use_ {
            return num_samples;
        }

        /* 0-based sample index at which first filtering will happen. */
        let first_filter_sample = (self.min_samples + 1) | (self.adaptive_step - 1);

        /* Allow as many samples as possible until the first filter sample. */
        if start_sample + num_samples <= first_filter_sample {
            return num_samples;
        }

        let next_filter_sample = first_filter_sample.max(start_sample | (self.adaptive_step - 1));
        let num_samples_until_filter = next_filter_sample - start_sample + 1;
        num_samples_until_filter.min(num_samples)
    }

    /// Check whether adaptive sampling filter should happen at this sample, counted from 0.
    /// Returns false if the adaptive sampling is not use.
    pub fn need_filter(&self, sample: i32) -> bool {
        self.use_ && sample > self.min_samples && (sample & (self.adaptive_step - 1)) == (self.adaptive_step - 1)
    }
}

/// `DenoiseParams` of `device/denoise.h`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DenoiseParams {
    /// Apply denoiser to image.
    pub use_: bool,
    pub type_: DenoiserType,
    /// Viewport start sample.
    pub start_sample: i32,
    /// Auxiliary passes.
    pub passes: DenoiserPassMask,
    pub use_gpu: bool,
    pub prefilter: DenoiserPrefilter,
    pub quality: DenoiserQuality,
    pub upscale_factor: f32,
}

/// `next_power_of_two` of `util/math_int.h`: the first one that is larger. 1 for negative numbers.
fn next_power_of_two(x: i32) -> i32 {
    if x == 0 { 1 } else { 1i32.wrapping_shl(32 - x.leading_zeros()) }
}

/// What the integrator needs to know of the rest of the scene.
#[derive(Clone, Copy, Debug)]
pub struct IntegratorScene {
    /// Whether a shader that is used lets shadows through.
    pub transparent_shadows: bool,
    pub has_shadow_catcher: bool,
    pub exposure: f32,
}

impl Integrator {
    pub const AO_PASS_MODIFIED: u32 = 1 << 0;
    pub const OBJECT_MANAGER: u32 = 1 << 1;
    /// tag everything in the manager for an update
    pub const UPDATE_ALL: u32 = !0;
    pub const UPDATE_NONE: u32 = 0;

    pub fn device_update(&mut self, dscene: &mut DeviceScene, scene: IntegratorScene) -> Result<(), SceneError> {
        if !self.need_update() {
            return Ok(());
        }
        if self.use_guiding {
            return Err(SceneError::unsupported("path guiding"));
        }

        if self.use_denoise && self.denoiser_type == DENOISER_DLSS {
            self.use_pixel_jitter = true;
        }

        dscene.sample_pattern_lut.free_if_need_realloc(false);

        let kintegrator = &mut dscene.data.integrator;

        /* integrator parameters */

        /* Plus one so that a bounce of 0 indicates no global illumination, only direct illumination. */
        kintegrator.min_bounce = self.min_bounce + 1;
        kintegrator.max_bounce = self.max_bounce + 1;

        kintegrator.max_diffuse_bounce = self.max_diffuse_bounce + 1;
        kintegrator.max_glossy_bounce = self.max_glossy_bounce + 1;
        kintegrator.max_transmission_bounce = self.max_transmission_bounce + 1;
        kintegrator.max_volume_bounce = self.max_volume_bounce + 1;

        kintegrator.transparent_min_bounce = self.transparent_min_bounce + 1;

        /* Unlike other type of bounces, 0 transparent bounce means there is no transparent bounce in the
         * scene. */
        kintegrator.transparent_max_bounce = self.transparent_max_bounce;

        kintegrator.ao_bounces = if self.ao_factor != 0.0 { self.ao_bounces } else { 0 };
        kintegrator.ao_bounces_distance = self.ao_distance;
        kintegrator.ao_bounces_factor = self.ao_factor;
        kintegrator.ao_additive_factor = self.ao_additive_factor;

        kintegrator.direct_light_sampling_type = self.direct_light_sampling_type;

        /* Transparent Shadows
         * We only need to enable transparent shadows, if we actually have
         * transparent shaders in the scene. Otherwise we can disable it
         * to improve performance a bit. */
        kintegrator.transparent_shadows = scene.transparent_shadows as i32;

        kintegrator.volume_ray_marching = self.volume_ray_marching as i32;
        kintegrator.volume_max_steps = self.volume_max_steps;

        kintegrator.caustics_reflective = self.caustics_reflective as i32;
        kintegrator.caustics_refractive = self.caustics_refractive as i32;
        kintegrator.filter_glossy = if self.filter_glossy == 0.0 { FLT_MAX } else { 1.0 / self.filter_glossy };
        kintegrator.differential_widen_scale = min(1.0, self.filter_glossy);

        kintegrator.filter_closures = 0;
        if !self.use_direct_light {
            kintegrator.filter_closures |= FILTER_CLOSURE_DIRECT_LIGHT as i32;
        }
        if !self.use_indirect_light {
            kintegrator.min_bounce = 1;
            kintegrator.max_bounce = 1;
        }
        if !self.use_diffuse {
            kintegrator.filter_closures |= FILTER_CLOSURE_DIFFUSE as i32;
        }
        if !self.use_glossy {
            kintegrator.filter_closures |= FILTER_CLOSURE_GLOSSY as i32;
        }
        if !self.use_transmission {
            kintegrator.filter_closures |= FILTER_CLOSURE_TRANSMISSION as i32;
        }
        if !self.use_emission {
            kintegrator.filter_closures |= FILTER_CLOSURE_EMISSION as i32;
        }

        kintegrator.use_guiding = 0;
        kintegrator.train_guiding = 0;
        kintegrator.use_surface_guiding = 0;
        kintegrator.use_volume_guiding = 0;
        kintegrator.surface_guiding_probability = self.surface_guiding_probability;
        kintegrator.volume_guiding_probability = self.volume_guiding_probability;
        kintegrator.use_guiding_direct_light = self.use_guiding_direct_light as i32;
        kintegrator.use_guiding_mis_weights = self.use_guiding_mis_weights as i32;
        kintegrator.guiding_distribution_type = self.guiding_distribution_type;
        kintegrator.guiding_directional_sampling_type = self.guiding_directional_sampling_type;
        /* In Blender/Cycles the user set roughness is squared to behave more linear. */
        kintegrator.guiding_roughness_threshold = self.guiding_roughness_threshold * self.guiding_roughness_threshold;

        let clamp_limit = |limit: f32| if limit == 0.0 { FLT_MAX } else { limit * 3.0 };
        kintegrator.sample_clamp_direct = clamp_limit(self.sample_clamp_direct);
        kintegrator.sample_clamp_indirect = clamp_limit(self.sample_clamp_indirect);

        let clamped_aa_samples = self.aa_samples.min(MAX_SAMPLES);

        kintegrator.sampling_pattern = self.sampling_pattern;
        kintegrator.scrambling_distance = self.scrambling_distance;
        kintegrator.sobol_index_mask =
            (next_power_of_two(clamped_aa_samples - 1).wrapping_sub(1) as u32).reverse_bits() as i32;
        kintegrator.blue_noise_sequence_length = clamped_aa_samples;
        if kintegrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_ROUND {
            if clamped_aa_samples & clamped_aa_samples.wrapping_sub(1) != 0 {
                kintegrator.blue_noise_sequence_length = next_power_of_two(clamped_aa_samples);
            }
            kintegrator.sampling_pattern = SAMPLING_PATTERN_BLUE_NOISE_PURE;
        }
        if kintegrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_FIRST {
            kintegrator.blue_noise_sequence_length -= 1;
        }

        /* Randomize the seed every frame when applying pixel jitter. */
        if self.use_pixel_jitter {
            if self.use_custom_pixel_jitter_sample {
                kintegrator.seed = hash_uint2(self.seed as u32, self.pixel_jitter_frame as u32) as i32;
            } else {
                let state = self.pixel_jitter_state;
                kintegrator.seed = hash_uint3(self.seed as u32, state.a2 as u32, state.a3 as u32) as i32;
            }
        }
        /* The blue-noise sampler needs a randomized seed to scramble properly, providing e.g. 0 won't
         * work properly. Therefore, hash the seed in those cases. */
        else if kintegrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_FIRST
            || kintegrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_PURE
        {
            kintegrator.seed = hash_uint(self.seed as u32) as i32;
        } else {
            kintegrator.seed = self.seed;
        }

        /* NOTE: The kintegrator->use_light_tree is assigned to the efficient value in the light manager,
         * and the synchronization code is expected to tag the light manager for update when the
         * `use_light_tree` is changed. */
        if self.light_sampling_threshold > 0.0 && kintegrator.use_light_tree == 0 {
            kintegrator.light_inv_rr_threshold = scene.exposure / self.light_sampling_threshold;
        } else {
            kintegrator.light_inv_rr_threshold = 0.0;
        }

        self.scene_has_shadow_catcher = scene.has_shadow_catcher;
        kintegrator.has_shadow_catcher = scene.has_shadow_catcher as i32;

        if self.use_pixel_jitter {
            if self.use_custom_pixel_jitter_sample {
                let [x, y, ..] = self.custom_pixel_jitter_sample[..] else {
                    return Err(SceneError::new("the own pixel jitter needs two numbers"));
                };
                kintegrator.pixel_jitter = make_float2(x, y);
                self.pixel_jitter_frame += 1;
            } else {
                kintegrator.pixel_jitter = self.pixel_jitter_state.next();
            }
        } else {
            kintegrator.pixel_jitter = make_float2(FLT_MAX, FLT_MAX);
            self.pixel_jitter_state.reset();
        }

        /* Build pre-tabulated Sobol samples if needed. */
        let sequence_size =
            Ord::clamp(next_power_of_two(clamped_aa_samples - 1), MIN_TAB_SOBOL_SAMPLES, MAX_TAB_SOBOL_SAMPLES);
        let table_size = (sequence_size * NUM_TAB_SOBOL_PATTERNS * NUM_TAB_SOBOL_DIMENSIONS) as usize;
        if kintegrator.sampling_pattern == SAMPLING_PATTERN_TABULATED_SOBOL
            && dscene.sample_pattern_lut.len() != table_size
        {
            kintegrator.tabulated_sobol_sequence_size = sequence_size;

            let mut directions = vec![[0.0f32; NUM_TAB_SOBOL_DIMENSIONS as usize]; table_size / 4];
            parallel_for_rows(&mut directions, sequence_size as usize, 1, |j, sequence| {
                tabulated_sobol_generate_4D(sequence, j as i32);
            });
            dscene.sample_pattern_lut.alloc(table_size).copy_from_slice(directions.as_flattened());
        }

        dscene.sample_pattern_lut.clear_modified();
        self.clear_modified();
        self.shadow_catcher_needs_recalc = false;
        Ok(())
    }

    /// `is_modified` of the original.
    pub fn need_update(&self) -> bool {
        self.is_modified() || self.shadow_catcher_needs_recalc
    }

    pub fn tag_update(scene: &mut Scene, flag: u32) {
        let integrator = &mut scene.integrator;
        if flag == Self::UPDATE_ALL {
            integrator.tag_modified();
        }

        if flag & Self::AO_PASS_MODIFIED != 0 {
            /* tag only the ao_bounces socket as modified so we avoid updating sample_pattern_lut
             * unnecessarily */
            integrator.tag_ao_bounces_modified();
        }

        if flag & Self::OBJECT_MANAGER != 0 {
            integrator.shadow_catcher_needs_recalc = true;
        }

        if integrator.motion_blur_is_modified() {
            ObjectManager::tag_update(scene, ObjectManager::MOTION_BLUR_MODIFIED);
            scene.camera.tag_modified();
        }
    }

    pub fn get_kernel_features(&self) -> u64 {
        let mut kernel_features = 0;
        if self.ao_additive_factor != 0.0 {
            kernel_features |= KERNEL_FEATURE_AO_ADDITIVE;
        }
        if self.use_light_tree {
            kernel_features |= KERNEL_FEATURE_LIGHT_TREE;
        }
        kernel_features
    }

    pub fn get_adaptive_sampling(&self) -> AdaptiveSampling {
        let mut adaptive_sampling = AdaptiveSampling { use_: self.use_adaptive_sampling, ..Default::default() };

        /* Disable sample count pass with upscaling. */
        if self.use_denoise && (self.denoiser_upscale_factor != 1.0 || self.denoiser_type == DENOISER_DLSS) {
            adaptive_sampling.use_ = false;
        }

        if !adaptive_sampling.use_ {
            return adaptive_sampling;
        }

        let clamped_aa_samples = self.aa_samples.min(MAX_SAMPLES);

        adaptive_sampling.threshold = if clamped_aa_samples > 0 && self.adaptive_threshold == 0.0 {
            max(0.001, 1.0 / self.aa_samples as f32)
        } else {
            self.adaptive_threshold
        };

        if self.use_sample_subset && clamped_aa_samples > 0 {
            let end = self.sample_subset_offset.saturating_add(self.sample_subset_length).min(clamped_aa_samples);
            let subset_samples = (end - self.sample_subset_offset).max(0);
            adaptive_sampling.threshold *= sqrtf(subset_samples as f32 / clamped_aa_samples as f32);
        }

        if adaptive_sampling.threshold > 0.0 && self.adaptive_min_samples == 0 {
            /* Threshold 0.1 -> 32, 0.01 -> 64, 0.001 -> 128.
             * This is highly scene dependent, we make a guess that seemed to work well
             * in various test scenes. */
            let min_samples = ceilf(16.0 / powf(adaptive_sampling.threshold, 0.3)) as i32;
            adaptive_sampling.min_samples = min_samples.max(4);
        } else {
            adaptive_sampling.min_samples = self.adaptive_min_samples.max(4);
        }

        /* Arbitrary factor that makes the threshold more similar to what is was before,
         * and gives arguably more intuitive values. */
        adaptive_sampling.threshold *= 5.0;

        adaptive_sampling.adaptive_step = 16;

        adaptive_sampling
    }

    pub fn get_denoise_params(&self) -> DenoiseParams {
        DenoiseParams {
            use_: self.use_denoise,
            type_: self.denoiser_type,
            use_gpu: self.denoise_use_gpu,
            start_sample: self.denoise_start_sample,
            passes: self.denoiser_passes,
            prefilter: self.denoiser_prefilter,
            quality: self.denoiser_quality,
            /* Disable upscaling with shadow catcher, since not all passes required for shadow catcher
             * compositing can be upscaled currently. */
            upscale_factor: if self.scene_has_shadow_catcher { 1.0 } else { self.denoiser_upscale_factor },
        }
    }
}
