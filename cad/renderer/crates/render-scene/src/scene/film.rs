/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/film.h` and `scene/film.cpp`: which passes there are, where they stand in the buffer, and the filter of
//! the pixels.

use std::collections::BTreeMap;

use render_kernel::features::*;
use render_kernel::types::*;
use render_math::*;

use super::devicescene::DeviceScene;
use super::geometry::GeometryManager;
use super::integrator::*;
use super::pass::*;
use super::scene::{MotionType, Scene};
use super::tables::{LookupTables, TABLE_OFFSET_INVALID};
use crate::graph::{Node, UString, node_define};
use crate::node_enum;

pub type FilterType = i32;
pub const FILTER_BOX: FilterType = 0;
pub const FILTER_GAUSSIAN: FilterType = 1;
pub const FILTER_BLACKMAN_HARRIS: FilterType = 2;

/* Pixel Filter */

fn filter_func_box(_v: f32, _width: f32) -> f32 {
    1.0
}

fn filter_func_gaussian(v: f32, width: f32) -> f32 {
    let v = v * (6.0 / width);
    expf(-2.0 * v * v)
}

fn filter_func_blackman_harris(v: f32, width: f32) -> f32 {
    let v = M_2PI_F * (v / width + 0.5);
    0.35875 - 0.48829 * cosf(v) + 0.14128 * cosf(2.0 * v) - 0.01168 * cosf(3.0 * v)
}

pub fn filter_table(type_: FilterType, width: f32) -> Vec<f32> {
    let (filter_func, width): (fn(f32, f32) -> f32, f32) = match type_ {
        FILTER_GAUSSIAN => (filter_func_gaussian, width * 3.0),
        FILTER_BLACKMAN_HARRIS => (filter_func_blackman_harris, width * 2.0),
        _ => (filter_func_box, width),
    };

    /* Create importance sampling table. */

    /* TODO(sergey): With the even filter table size resolution we can not
     * really make it nice symmetric importance map without sampling full range
     * (meaning, we would need to sample full filter range and not use the
     * make_symmetric argument).
     *
     * Current code matches exactly initial filter table code, but we should
     * consider either making FILTER_TABLE_SIZE odd value or sample full filter.
     */

    let mut filter_table = Vec::new();
    util_cdf_inverted(FILTER_TABLE_SIZE as i32, 0.0, width * 0.5, |x| filter_func(x, width), true, &mut filter_table);
    filter_table
}

/* Film */

node_enum! {
    static FILTER_TYPE:
        "box" => FILTER_BOX, "gaussian" => FILTER_GAUSSIAN, "blackman_harris" => FILTER_BLACKMAN_HARRIS
}
node_enum! {
    static CRYPTOMATTE_PASSES:
        "none" => CRYPT_NONE, "object" => CRYPT_OBJECT, "material" => CRYPT_MATERIAL, "asset" => CRYPT_ASSET,
        "accurate" => CRYPT_ACCURATE
}

node_define! {
    /// What is done with the light that arrives at the pixels.
    pub struct Film: "film" {
        SOCKET_FLOAT(exposure, "Exposure", 1.0);
        SOCKET_FLOAT(pass_alpha_threshold, "Pass Alpha Threshold", 0.5);

        SOCKET_ENUM(filter_type: FilterType, "Filter Type", FILTER_TYPE, FILTER_BOX);
        SOCKET_FLOAT(filter_width, "Filter Width", 1.0);

        SOCKET_FLOAT(mist_start, "Mist Start", 0.0);
        SOCKET_FLOAT(mist_depth, "Mist Depth", 100.0);
        SOCKET_FLOAT(mist_falloff, "Mist Falloff", 1.0);

        SOCKET_ENUM(display_pass: PassType, "Display Pass", PASS_TYPE, PASS_COMBINED);

        SOCKET_BOOLEAN(show_active_pixels, "Show Active Pixels", false);

        SOCKET_ENUM(cryptomatte_passes: CryptomatteType, "Cryptomatte Passes", CRYPTOMATTE_PASSES, CRYPT_NONE);
        SOCKET_INT(cryptomatte_depth, "Cryptomatte Depth", 0);

        /// Approximate shadow catcher pass into its matte pass, so that both artificial objects and
        /// shadows can be alpha-overed onto a backdrop.
        SOCKET_BOOLEAN(use_approximate_shadow_catcher, "Use Approximate Shadow Catcher", false);

        SOCKET_BOOLEAN(use_sample_count, "Use Sample Count Pass", false);

        SOCKET_BOOLEAN(denoising_pass_follow_reflections, "Denoising Pass Reflections", true);
        SOCKET_BOOLEAN(denoising_pass_use_albedo_roughness_weighting, "Denoising Pass Albedo Roughness Weighting", true);
    }
    fields {
        filter_table_offset: usize = TABLE_OFFSET_INVALID,
        prev_have_uv_pass: bool = false,
        prev_have_motion_pass: bool = false,
        prev_have_ao_pass: bool = false,
    }
}

impl Film {
    pub fn device_update(
        &mut self,
        dscene: &mut DeviceScene,
        lookup_tables: &mut LookupTables,
        passes: &[Pass],
        need_motion: MotionType,
    ) {
        if !self.is_modified() {
            return;
        }

        lookup_tables.remove_table(&mut self.filter_table_offset);

        let kfilm = &mut dscene.data.film;

        /* update data */
        kfilm.exposure = self.exposure;
        kfilm.pass_alpha_threshold = self.pass_alpha_threshold;
        kfilm.pass_flag = 0;
        kfilm.denoising_pass_flag = 0;

        kfilm.use_approximate_shadow_catcher = self.use_approximate_shadow_catcher as i32;

        kfilm.light_pass_flag = 0;
        kfilm.pass_stride = 0;

        /* Mark with PASS_UNUSED to avoid mask test in the kernel. */
        kfilm.pass_combined = PASS_UNUSED;
        kfilm.pass_depth = PASS_UNUSED;
        kfilm.pass_position = PASS_UNUSED;
        kfilm.pass_normal = PASS_UNUSED;
        kfilm.pass_roughness = PASS_UNUSED;
        kfilm.pass_motion = PASS_UNUSED;
        kfilm.pass_motion_weight = PASS_UNUSED;
        kfilm.pass_uv = PASS_UNUSED;
        kfilm.pass_object_id = PASS_UNUSED;
        kfilm.pass_material_id = PASS_UNUSED;
        kfilm.pass_diffuse_color = PASS_UNUSED;
        kfilm.pass_glossy_color = PASS_UNUSED;
        kfilm.pass_transmission_color = PASS_UNUSED;
        kfilm.pass_background = PASS_UNUSED;
        kfilm.pass_emission = PASS_UNUSED;
        kfilm.pass_ao = PASS_UNUSED;
        kfilm.pass_diffuse_direct = PASS_UNUSED;
        kfilm.pass_diffuse_indirect = PASS_UNUSED;
        kfilm.pass_glossy_direct = PASS_UNUSED;
        kfilm.pass_glossy_indirect = PASS_UNUSED;
        kfilm.pass_transmission_direct = PASS_UNUSED;
        kfilm.pass_transmission_indirect = PASS_UNUSED;
        kfilm.pass_volume_direct = PASS_UNUSED;
        kfilm.pass_volume_indirect = PASS_UNUSED;
        kfilm.pass_volume_scatter = PASS_UNUSED;
        kfilm.pass_volume_transmit = PASS_UNUSED;
        kfilm.pass_volume_scatter_denoised = PASS_UNUSED;
        kfilm.pass_volume_transmit_denoised = PASS_UNUSED;
        kfilm.pass_volume_majorant = PASS_UNUSED;
        kfilm.pass_lightgroup = PASS_UNUSED;

        /* Mark passes as unused so that the kernel knows the pass is inaccessible. */
        kfilm.pass_denoising_albedo = PASS_UNUSED;
        kfilm.pass_denoising_specular_albedo = PASS_UNUSED;
        kfilm.pass_denoising_normal = PASS_UNUSED;
        kfilm.pass_denoising_roughness = PASS_UNUSED;
        kfilm.pass_denoising_depth = PASS_UNUSED;
        kfilm.pass_denoising_backward_motion = PASS_UNUSED;
        kfilm.pass_denoising_specular_motion = PASS_UNUSED;
        kfilm.pass_sample_count = PASS_UNUSED;
        kfilm.pass_render_time = PASS_UNUSED;
        kfilm.pass_adaptive_aux_buffer = PASS_UNUSED;
        kfilm.pass_shadow_catcher = PASS_UNUSED;
        kfilm.pass_shadow_catcher_sample_count = PASS_UNUSED;
        kfilm.pass_shadow_catcher_matte = PASS_UNUSED;

        kfilm.pass_guiding_color = PASS_UNUSED;
        kfilm.pass_guiding_probability = PASS_UNUSED;
        kfilm.pass_guiding_avg_roughness = PASS_UNUSED;

        /* Not in the original, where they keep the place of a pass that is gone. */
        for offset in [
            &mut kfilm.pass_volume_majorant_sample_count,
            &mut kfilm.pass_mist,
            &mut kfilm.pass_cryptomatte,
            &mut kfilm.pass_aov_color,
            &mut kfilm.pass_aov_value,
        ] {
            *offset = 0;
        }

        let mut have_cryptomatte = false;
        let mut have_aov_color = false;
        let mut have_aov_value = false;
        let mut have_lightgroup = false;

        for pass in passes {
            let info = pass.info();
            if pass.r#type == PASS_NONE || !info.is_written {
                continue;
            }
            let offset = kfilm.pass_stride;
            kfilm.pass_stride += info.num_components;

            if pass.mode == PASS_MODE_DENOISED {
                /* Generally we only storing offsets of the noisy passes. The display pass is an exception
                 * since it is a read operation and not a write. */
                if pass.r#type == PASS_VOLUME_TRANSMIT {
                    kfilm.pass_volume_transmit_denoised = offset;
                } else if pass.r#type == PASS_VOLUME_SCATTER {
                    kfilm.pass_volume_scatter_denoised = offset;
                }
                continue;
            }

            /* Can't do motion pass if no motion vectors are available. */
            if matches!(
                pass.r#type,
                PASS_MOTION | PASS_MOTION_WEIGHT | PASS_DENOISING_BACKWARD_MOTION | PASS_DENOISING_SPECULAR_MOTION
            ) && !matches!(need_motion, MotionType::MOTION_PASS | MotionType::MOTION_PASS_INTERACTIVE)
            {
                continue;
            }

            let pass_flag = 1 << (pass.r#type % 32);
            if pass.r#type <= PASS_CATEGORY_LIGHT_END {
                kfilm.light_pass_flag |= pass_flag;
            } else if pass.r#type <= PASS_CATEGORY_DATA_END {
                kfilm.pass_flag |= pass_flag;
            } else if pass.r#type <= PASS_CATEGORY_DENOISING_END {
                kfilm.denoising_pass_flag |= pass_flag;
            } else {
                debug_assert!(pass.r#type <= PASS_CATEGORY_BAKE_END);
            }

            if !pass.lightgroup.empty() {
                if !have_lightgroup {
                    kfilm.pass_lightgroup = offset;
                    have_lightgroup = true;
                }
                continue;
            }

            match pass.r#type {
                PASS_COMBINED => kfilm.pass_combined = offset,
                PASS_DEPTH => kfilm.pass_depth = offset,
                PASS_NORMAL => kfilm.pass_normal = offset,
                PASS_POSITION => kfilm.pass_position = offset,
                PASS_ROUGHNESS => kfilm.pass_roughness = offset,
                PASS_UV => kfilm.pass_uv = offset,
                PASS_MOTION => kfilm.pass_motion = offset,
                PASS_MOTION_WEIGHT => kfilm.pass_motion_weight = offset,
                PASS_OBJECT_ID => kfilm.pass_object_id = offset,
                PASS_MATERIAL_ID => kfilm.pass_material_id = offset,

                PASS_MIST => kfilm.pass_mist = offset,
                PASS_EMISSION => kfilm.pass_emission = offset,
                PASS_BACKGROUND => kfilm.pass_background = offset,
                PASS_AO => kfilm.pass_ao = offset,

                PASS_DIFFUSE_COLOR => kfilm.pass_diffuse_color = offset,
                PASS_GLOSSY_COLOR => kfilm.pass_glossy_color = offset,
                PASS_TRANSMISSION_COLOR => kfilm.pass_transmission_color = offset,
                PASS_DIFFUSE_INDIRECT => kfilm.pass_diffuse_indirect = offset,
                PASS_GLOSSY_INDIRECT => kfilm.pass_glossy_indirect = offset,
                PASS_TRANSMISSION_INDIRECT => kfilm.pass_transmission_indirect = offset,
                PASS_VOLUME_INDIRECT => kfilm.pass_volume_indirect = offset,
                PASS_DIFFUSE_DIRECT => kfilm.pass_diffuse_direct = offset,
                PASS_GLOSSY_DIRECT => kfilm.pass_glossy_direct = offset,
                PASS_TRANSMISSION_DIRECT => kfilm.pass_transmission_direct = offset,
                PASS_VOLUME_DIRECT => kfilm.pass_volume_direct = offset,
                PASS_VOLUME_SCATTER => kfilm.pass_volume_scatter = offset,
                PASS_VOLUME_TRANSMIT => kfilm.pass_volume_transmit = offset,
                PASS_VOLUME_MAJORANT => kfilm.pass_volume_majorant = offset,
                PASS_VOLUME_MAJORANT_SAMPLE_COUNT => kfilm.pass_volume_majorant_sample_count = offset,

                PASS_BAKE_PRIMITIVE => kfilm.pass_bake_primitive = offset,
                PASS_BAKE_SEED => kfilm.pass_bake_seed = offset,
                PASS_BAKE_DIFFERENTIAL => kfilm.pass_bake_differential = offset,

                PASS_CRYPTOMATTE => {
                    kfilm.pass_cryptomatte =
                        if have_cryptomatte { kfilm.pass_cryptomatte.min(offset) } else { offset };
                    have_cryptomatte = true;
                }

                PASS_DENOISING_ALBEDO => kfilm.pass_denoising_albedo = offset,
                PASS_DENOISING_SPECULAR_ALBEDO => kfilm.pass_denoising_specular_albedo = offset,
                PASS_DENOISING_NORMAL => kfilm.pass_denoising_normal = offset,
                PASS_DENOISING_ROUGHNESS => kfilm.pass_denoising_roughness = offset,
                PASS_DENOISING_DEPTH => kfilm.pass_denoising_depth = offset,
                PASS_DENOISING_BACKWARD_MOTION => kfilm.pass_denoising_backward_motion = offset,
                PASS_DENOISING_SPECULAR_MOTION => kfilm.pass_denoising_specular_motion = offset,

                PASS_SHADOW_CATCHER => kfilm.pass_shadow_catcher = offset,
                PASS_SHADOW_CATCHER_SAMPLE_COUNT => kfilm.pass_shadow_catcher_sample_count = offset,
                PASS_SHADOW_CATCHER_MATTE => kfilm.pass_shadow_catcher_matte = offset,

                PASS_ADAPTIVE_AUX_BUFFER => kfilm.pass_adaptive_aux_buffer = offset,
                PASS_SAMPLE_COUNT => kfilm.pass_sample_count = offset,

                PASS_RENDER_TIME => kfilm.pass_render_time = offset,

                PASS_AOV_COLOR => {
                    if !have_aov_color {
                        kfilm.pass_aov_color = offset;
                        have_aov_color = true;
                    }
                }
                PASS_AOV_VALUE => {
                    if !have_aov_value {
                        kfilm.pass_aov_value = offset;
                        have_aov_value = true;
                    }
                }
                PASS_GUIDING_COLOR => kfilm.pass_guiding_color = offset,
                PASS_GUIDING_PROBABILITY => kfilm.pass_guiding_probability = offset,
                PASS_GUIDING_AVG_ROUGHNESS => kfilm.pass_guiding_avg_roughness = offset,
                _ => debug_assert!(false),
            }
        }

        /* mist pass parameters */
        kfilm.mist_start = self.mist_start;
        kfilm.mist_inv_depth = if self.mist_depth > 0.0 { 1.0 / self.mist_depth } else { 0.0 };
        kfilm.mist_falloff = self.mist_falloff;

        kfilm.cryptomatte_passes = self.cryptomatte_passes;
        kfilm.cryptomatte_depth = self.cryptomatte_depth;

        /* denoiser pass parameters */
        kfilm.denoising_pass_options_flag = 0;
        if self.denoising_pass_follow_reflections {
            kfilm.denoising_pass_options_flag |= DENOISING_PASS_FOLLOW_REFLECTIONS as i32;
        }
        if self.denoising_pass_use_albedo_roughness_weighting {
            kfilm.denoising_pass_options_flag |= DENOISING_PASS_USE_ALBEDO_ROUGHNESS_WEIGHTING as i32;
        }

        /* update filter table */
        let table = filter_table(self.filter_type, self.filter_width);
        self.filter_table_offset = lookup_tables.add_table(dscene, &table);
        dscene.data.tables.filter_table_offset = self.filter_table_offset as i32;

        self.clear_modified();
    }

    /// Place of the pass with this name among those of its kind, and whether it is a colour.
    pub fn get_aov_offset(passes: &[Pass], name: &str) -> Option<(i32, bool)> {
        let mut offset_color = 0;
        let mut offset_value = 0;
        for pass in passes {
            if pass.name == name {
                if pass.r#type == PASS_AOV_VALUE {
                    return Some((offset_value, false));
                }
                if pass.r#type == PASS_AOV_COLOR {
                    return Some((offset_color, true));
                }
            }
            if pass.r#type == PASS_AOV_VALUE {
                offset_value += pass.info().num_components;
            } else if pass.r#type == PASS_AOV_COLOR {
                offset_color += pass.info().num_components;
            }
        }
        None
    }

    /// The numbers of the light groups, in the order of the passes. The kernel writes a group to the place with its number,
    /// counted from the first pass of a group.
    ///
    /// The original counts all groups, before passes of one type become one: then a group that lost its pass, or has two,
    /// moves the light of the groups after it to the places of other passes, or behind the end of the pixel.
    pub fn lightgroups(passes: &[Pass], use_denoise: bool) -> BTreeMap<UString, i32> {
        let mut lightgroups = BTreeMap::new();
        let final_passes = finalize_passes(passes.iter().filter(|pass| !pass.is_auto).cloned().collect(), use_denoise);
        let of_group = |pass: &&Pass| !pass.lightgroup.empty() && pass.mode == PASS_MODE_NOISY;
        for (place, pass) in final_passes.iter().filter(of_group).enumerate() {
            lightgroups.entry(pass.lightgroup.clone()).or_insert(place as i32);
        }
        if !lightgroups.is_empty() {
            return lightgroups;
        }
        /* No pass is left that these numbers could be the place of. */
        for pass in passes {
            if !pass.lightgroup.empty() {
                let next = lightgroups.len() as i32;
                lightgroups.entry(pass.lightgroup.clone()).or_insert(next);
            }
        }
        lightgroups
    }

    /// Update passes so that they contain all passes required for the configured functionality.
    pub fn update_passes(scene: &mut Scene) {
        let has_volume_modified = scene.has_volume_modified();
        if !scene.film.is_modified()
            && !scene.object_manager.need_update()
            && !scene.integrator.need_update()
            && !scene.background.is_modified()
            && !has_volume_modified
        {
            return;
        }

        let has_shadow_catcher = scene.has_shadow_catcher();
        let has_volume = scene.has_volume();
        let mut passes = std::mem::take(&mut scene.passes);
        let film = &scene.film;
        let integrator = &scene.integrator;

        /* Remove auto generated passes and recreate them. */
        passes.retain(|pass| !pass.is_auto);

        /* Display pass for viewport. */
        let display_pass = film.display_pass;
        add_auto_pass(&mut passes, display_pass);

        /* Assumption is that a combined pass always exists for now, for example
         * adaptive sampling is always based on a combined pass. But we should
         * try to lift this limitation in the future for faster rendering of
         * individual passes. */
        if display_pass != PASS_COMBINED {
            add_auto_pass(&mut passes, PASS_COMBINED);
        }

        /* Create passes needed for adaptive sampling. */
        if integrator.get_adaptive_sampling().use_ {
            add_auto_pass(&mut passes, PASS_SAMPLE_COUNT);
            add_auto_pass(&mut passes, PASS_ADAPTIVE_AUX_BUFFER);
        }

        /* Create passes needed for denoising. */
        let use_denoise = integrator.use_denoise;
        if use_denoise {
            for (flag, type_) in [
                (DENOISER_PASS_ALBEDO, PASS_DENOISING_ALBEDO),
                (DENOISER_PASS_SPECULAR_ALBEDO, PASS_DENOISING_SPECULAR_ALBEDO),
                (DENOISER_PASS_NORMAL, PASS_DENOISING_NORMAL),
                (DENOISER_PASS_ROUGHNESS, PASS_DENOISING_ROUGHNESS),
                (DENOISER_PASS_DEPTH, PASS_DENOISING_DEPTH),
                (DENOISER_PASS_BACKWARD_MOTION, PASS_DENOISING_BACKWARD_MOTION),
                (DENOISER_PASS_SPECULAR_MOTION, PASS_DENOISING_SPECULAR_MOTION),
            ] {
                if integrator.denoiser_passes & flag != 0 {
                    add_auto_pass(&mut passes, type_);
                }
            }
        }

        /* Create passes for shadow catcher. */
        if has_shadow_catcher {
            let need_background = film.use_approximate_shadow_catcher && !scene.background.transparent;

            add_auto_pass(&mut passes, PASS_SHADOW_CATCHER);
            add_auto_pass(&mut passes, PASS_SHADOW_CATCHER_SAMPLE_COUNT);
            add_auto_pass(&mut passes, PASS_SHADOW_CATCHER_MATTE);

            if need_background {
                add_auto_pass(&mut passes, PASS_BACKGROUND);
            }
        } else if Pass::contains(&passes, PASS_SHADOW_CATCHER) {
            add_auto_pass(&mut passes, PASS_SHADOW_CATCHER);
            add_auto_pass(&mut passes, PASS_SHADOW_CATCHER_SAMPLE_COUNT);
        }

        for i in 0..passes.len() {
            let info = passes[i].info();
            /* Add utility passes needed to generate some light passes. */
            for type_ in [info.divide_type, info.direct_type, info.indirect_type] {
                if type_ != PASS_NONE {
                    add_auto_pass(&mut passes, type_);
                }
            }

            /* NOTE: Enable all denoised passes when storage is requested.
             * This way it is possible to tweak denoiser parameters later on. */
            if info.support_denoise && use_denoise {
                let type_ = passes[i].r#type;
                add_auto_pass_named(&mut passes, type_, PASS_MODE_DENOISED, "");
            }
        }

        /* Add sample count pass for tiled rendering. */
        if film.use_sample_count && !Pass::contains(&passes, PASS_SAMPLE_COUNT) {
            add_auto_pass(&mut passes, PASS_SAMPLE_COUNT);
        }

        if has_volume {
            add_auto_pass(&mut passes, PASS_VOLUME_SCATTER);
            add_auto_pass_named(&mut passes, PASS_VOLUME_SCATTER, PASS_MODE_DENOISED, "Volume Scatter");
            add_auto_pass(&mut passes, PASS_VOLUME_TRANSMIT);
            add_auto_pass_named(&mut passes, PASS_VOLUME_TRANSMIT, PASS_MODE_DENOISED, "Volume Transmit");
            if !Pass::contains(&passes, PASS_SAMPLE_COUNT) {
                add_auto_pass(&mut passes, PASS_SAMPLE_COUNT);
            }
            if !Pass::contains(&passes, PASS_VOLUME_MAJORANT) {
                add_auto_pass_named(&mut passes, PASS_VOLUME_MAJORANT, PASS_MODE_NOISY, "Volume Majorant");
            }
            add_auto_pass(&mut passes, PASS_VOLUME_MAJORANT_SAMPLE_COUNT);
        }

        /* Remove duplicates and initialize internal pass info. */
        scene.passes = finalize_passes(passes, use_denoise);
        let passes = &scene.passes;

        /* Flush scene updates. */
        let have_uv_pass = Pass::contains(passes, PASS_UV);
        let have_motion_pass = Pass::contains(passes, PASS_MOTION)
            || Pass::contains(passes, PASS_DENOISING_BACKWARD_MOTION)
            || Pass::contains(passes, PASS_DENOISING_SPECULAR_MOTION);
        let have_ao_pass = Pass::contains(passes, PASS_AO);

        if have_uv_pass != scene.film.prev_have_uv_pass {
            GeometryManager::tag_update(scene, GeometryManager::UV_PASS_NEEDED);
            for shader in scene.shaders.iter_mut() {
                shader.need_update_uvs = true;
            }
        }
        if have_motion_pass != scene.film.prev_have_motion_pass {
            GeometryManager::tag_update(scene, GeometryManager::MOTION_PASS_NEEDED);
        }
        if have_ao_pass != scene.film.prev_have_ao_pass {
            Integrator::tag_update(scene, Integrator::AO_PASS_MODIFIED);
        }

        scene.film.prev_have_uv_pass = have_uv_pass;
        scene.film.prev_have_motion_pass = have_motion_pass;
        scene.film.prev_have_ao_pass = have_ao_pass;

        scene.film.tag_modified();
    }

    pub fn get_kernel_features(passes: &[Pass]) -> u64 {
        let mut kernel_features = 0;

        for pass in passes {
            if !pass.is_written() {
                continue;
            }

            let pass_type = pass.r#type;
            let has_denoise_pass = pass.mode == PASS_MODE_DENOISED && !is_volume_guiding_pass(pass_type);
            if has_denoise_pass || (PASS_DENOISING_ALBEDO..=PASS_DENOISING_SPECULAR_MOTION).contains(&pass_type) {
                kernel_features |= KERNEL_FEATURE_DENOISING;
            }

            if (PASS_DIFFUSE..=PASS_VOLUME_TRANSMIT).contains(&pass_type) {
                kernel_features |= KERNEL_FEATURE_LIGHT_PASSES;
            }

            if pass_type == PASS_AO {
                kernel_features |= KERNEL_FEATURE_AO_PASS;
            }
        }

        kernel_features
    }
}

fn add_auto_pass(passes: &mut Vec<Pass>, type_: PassType) {
    add_auto_pass_named(passes, type_, PASS_MODE_NOISY, "");
}

fn add_auto_pass_named(passes: &mut Vec<Pass>, type_: PassType, mode: PassMode, name: &str) {
    passes.push(Pass { r#type: type_, mode, name: name.into(), is_auto: true, ..Pass::default() });
}

fn finalize_passes(passes: Vec<Pass>, use_denoise: bool) -> Vec<Pass> {
    /* Remove duplicate passes. */
    let mut new_passes: Vec<Pass> = Vec::new();

    for mut pass in passes {
        /* Disable denoising on passes if denoising is disabled, or if the
         * pass does not support it. */
        let need_denoise = pass.info().support_denoise && (use_denoise || is_volume_guiding_pass(pass.r#type));
        if !need_denoise {
            pass.mode = PASS_MODE_NOISY;
        }

        /* Merge duplicate passes.
         * If different type or denoising, don't merge.
         * If both passes have a name and the names are different, don't merge.
         * If either pass has a name, we'll use that name. */
        let duplicate = new_passes.iter_mut().find(|new_pass| {
            new_pass.r#type == pass.r#type
                && new_pass.mode == pass.mode
                && (pass.name.empty() || new_pass.name.empty() || pass.name == new_pass.name)
        });
        match duplicate {
            Some(new_pass) => {
                if !pass.name.empty() && new_pass.name.empty() {
                    new_pass.name = pass.name;
                }
                new_pass.is_auto &= pass.is_auto;
            }
            None => new_passes.push(pass),
        }
    }

    /* Order from by components and type, This is required for AOVs and cryptomatte passes,
     * which the kernel assumes to be in order. Note this must use stable sort so cryptomatte
     * passes remain in the right order.
     *
     * On the highest level, sort by number of components.
     * Within passes of the same component count, sort so that all non-lightgroup passes come first.
     * Within that group, sort by type. */
    new_passes.sort_by_key(|pass| (-pass.info().num_components, !pass.lightgroup.empty(), pass.r#type));
    new_passes
}
