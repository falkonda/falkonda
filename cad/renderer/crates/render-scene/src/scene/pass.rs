/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/pass.h` and `scene/pass.cpp`: the pictures that are rendered at the same time.

use render_kernel::types::*;

use crate::graph::{UString, node_define};
use crate::node_enum;
use crate::pass;
pub use crate::pass::{PassInfo, is_volume_guiding_pass};

/// `PassMode`
pub type PassMode = i32;
pub const PASS_MODE_NOISY: PassMode = 0;
pub const PASS_MODE_DENOISED: PassMode = 1;

node_enum! {
    pub static PASS_TYPE:
        /* Light Passes. */
        "combined" => PASS_COMBINED,
        "emission" => PASS_EMISSION,
        "background" => PASS_BACKGROUND,
        "ao" => PASS_AO,
        "diffuse" => PASS_DIFFUSE,
        "diffuse_direct" => PASS_DIFFUSE_DIRECT,
        "diffuse_indirect" => PASS_DIFFUSE_INDIRECT,
        "glossy" => PASS_GLOSSY,
        "glossy_direct" => PASS_GLOSSY_DIRECT,
        "glossy_indirect" => PASS_GLOSSY_INDIRECT,
        "transmission" => PASS_TRANSMISSION,
        "transmission_direct" => PASS_TRANSMISSION_DIRECT,
        "transmission_indirect" => PASS_TRANSMISSION_INDIRECT,
        "volume" => PASS_VOLUME,
        "volume_direct" => PASS_VOLUME_DIRECT,
        "volume_indirect" => PASS_VOLUME_INDIRECT,
        "volume_scatter" => PASS_VOLUME_SCATTER,
        "volume_transmit" => PASS_VOLUME_TRANSMIT,

        /* Data passes. */
        "depth" => PASS_DEPTH,
        "position" => PASS_POSITION,
        "normal" => PASS_NORMAL,
        "roughness" => PASS_ROUGHNESS,
        "uv" => PASS_UV,
        "object_id" => PASS_OBJECT_ID,
        "material_id" => PASS_MATERIAL_ID,
        "motion" => PASS_MOTION,
        "motion_weight" => PASS_MOTION_WEIGHT,
        "cryptomatte" => PASS_CRYPTOMATTE,
        "aov_color" => PASS_AOV_COLOR,
        "aov_value" => PASS_AOV_VALUE,
        "adaptive_aux_buffer" => PASS_ADAPTIVE_AUX_BUFFER,
        "sample_count" => PASS_SAMPLE_COUNT,
        "diffuse_color" => PASS_DIFFUSE_COLOR,
        "glossy_color" => PASS_GLOSSY_COLOR,
        "transmission_color" => PASS_TRANSMISSION_COLOR,
        "mist" => PASS_MIST,
        "denoising_albedo" => PASS_DENOISING_ALBEDO,
        "denoising_specular_albedo" => PASS_DENOISING_SPECULAR_ALBEDO,
        "denoising_normal" => PASS_DENOISING_NORMAL,
        "denoising_roughness" => PASS_DENOISING_ROUGHNESS,
        "denoising_depth" => PASS_DENOISING_DEPTH,
        "denoising_backward_motion" => PASS_DENOISING_BACKWARD_MOTION,
        "denoising_specular_motion" => PASS_DENOISING_SPECULAR_MOTION,
        "denoising_previous" => PASS_DENOISING_PREVIOUS,
        "volume_majorant" => PASS_VOLUME_MAJORANT,
        "volume_majorant_sample_count" => PASS_VOLUME_MAJORANT_SAMPLE_COUNT,
        "render_time" => PASS_RENDER_TIME,

        "shadow_catcher" => PASS_SHADOW_CATCHER,
        "shadow_catcher_sample_count" => PASS_SHADOW_CATCHER_SAMPLE_COUNT,
        "shadow_catcher_matte" => PASS_SHADOW_CATCHER_MATTE,

        "bake_primitive" => PASS_BAKE_PRIMITIVE,
        "bake_seed" => PASS_BAKE_SEED,
        "bake_differential" => PASS_BAKE_DIFFERENTIAL
}
node_enum! { static PASS_MODE: "noisy" => PASS_MODE_NOISY, "denoised" => PASS_MODE_DENOISED }

node_define! {
    /// One of the pictures that are wanted, or needed for another one.
    pub struct Pass: "pass" {
        SOCKET_ENUM(r#type: PassType, "Type", PASS_TYPE, PASS_COMBINED);
        SOCKET_ENUM(mode: PassMode, "Mode", PASS_MODE, PASS_MODE_DENOISED);
        SOCKET_STRING(name, "Name", UString::new());
        SOCKET_BOOLEAN(include_albedo, "Include Albedo", false);
        SOCKET_STRING(lightgroup, "Light Group", UString::new());
    }
    fields {
        /// This has been created automatically as a requirement to various rendering functionality
        /// (such as adaptive sampling).
        is_auto: bool = false,
    }
}

impl Pass {
    pub fn new(type_: PassType, name: &str) -> Self {
        Pass { r#type: type_, name: name.into(), ..Pass::default() }
    }

    pub fn info(&self) -> PassInfo {
        Self::get_info(self.r#type, self.mode, self.include_albedo, !self.lightgroup.empty())
    }

    /// The pass is written by the render pipeline (kernel or denoiser). If the pass is written it
    /// will have pixels allocated in a RenderBuffer. Passes which are not written do not have their
    /// pixels allocated to save memory.
    pub fn is_written(&self) -> bool {
        self.info().is_written
    }

    pub fn get_info(type_: PassType, mode: PassMode, include_albedo: bool, is_lightgroup: bool) -> PassInfo {
        let mode = if mode == PASS_MODE_NOISY { pass::PassMode::NOISY } else { pass::PassMode::DENOISED };
        PassInfo::new(type_, mode, include_albedo, is_lightgroup)
    }

    pub fn contains(passes: &[Pass], type_: PassType) -> bool {
        passes.iter().any(|pass| pass.r#type == type_)
    }

    pub fn find_name<'a>(passes: &'a [Pass], name: &str) -> Option<&'a Pass> {
        passes.iter().find(|pass| pass.name == name)
    }

    pub fn find<'a>(passes: &'a [Pass], type_: PassType, mode: PassMode, lightgroup: &str) -> Option<&'a Pass> {
        passes.iter().find(|pass| pass.r#type == type_ && pass.mode == mode && pass.lightgroup == lightgroup)
    }

    /// Returns PASS_UNUSED if there is no corresponding pass.
    pub fn get_offset(passes: &[Pass], pass: &Pass) -> i32 {
        let mut pass_offset = 0;
        for current_pass in passes {
            let written = current_pass.is_written();
            /* Note that pass name is allowed to be empty. This is why we check for type and mode. */
            if current_pass.r#type == pass.r#type && current_pass.mode == pass.mode && current_pass.name == pass.name {
                return if written { pass_offset } else { PASS_UNUSED };
            }
            if written {
                pass_offset += current_pass.info().num_components;
            }
        }
        PASS_UNUSED
    }
}
