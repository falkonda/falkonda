/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! What the passes of a picture are: port of `scene/pass.h` and `scene/pass.cpp`, without the scene node `Pass`.

use render_kernel::types::*;

/// Ticks of the clock for `PASS_RENDER_TIME` per second: the renderer adds nanoseconds to that pass.
pub const TIME_FAST_FREQUENCY: f32 = 1_000_000_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PassMode {
    #[default]
    NOISY,
    DENOISED,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassInfo {
    pub num_components: i32,
    pub use_filter: bool,
    pub use_exposure: bool,
    pub is_written: bool,
    pub scale: f32,
    pub divide_type: PassType,
    pub direct_type: PassType,
    pub indirect_type: PassType,

    /// Pass access for read can not happen directly and needs some sort of compositing (for example,
    /// light passes due to divide_type, or shadow catcher pass.
    pub use_compositing: bool,

    /// Used to disable albedo pass for denoising.
    /// Light and shadow catcher passes should not have discontinuity in the denoised result based on
    /// the underlying albedo.
    pub use_denoising_albedo: bool,

    /// Pass supports denoising.
    pub support_denoise: bool,
}

impl PassInfo {
    /// `Pass::get_info`. A pass that does not exist has 0 components.
    pub fn new(type_: PassType, mode: PassMode, include_albedo: bool, is_lightgroup: bool) -> PassInfo {
        let mut pass_info = PassInfo {
            num_components: 0,
            use_filter: true,
            use_exposure: false,
            is_written: true,
            scale: 1.0,
            divide_type: PASS_NONE,
            direct_type: PASS_NONE,
            indirect_type: PASS_NONE,
            use_compositing: false,
            use_denoising_albedo: true,
            support_denoise: false,
        };
        let p = &mut pass_info;
        let unless_albedo = |color: PassType| if !include_albedo { color } else { PASS_NONE };

        /* A light pass that is the sum of two others. */
        let sum = |p: &mut PassInfo, direct: PassType, indirect: PassType, divide: PassType| {
            p.num_components = 3;
            p.use_exposure = true;
            p.direct_type = direct;
            p.indirect_type = indirect;
            p.divide_type = divide;
            p.use_compositing = true;
            p.is_written = false;
        };
        let part = |p: &mut PassInfo, divide: PassType| {
            p.num_components = 3;
            p.use_exposure = true;
            p.divide_type = divide;
            p.use_compositing = true;
        };

        match type_ {
            PASS_NONE => p.num_components = 0,
            PASS_COMBINED => {
                p.num_components = if is_lightgroup { 3 } else { 4 };
                p.use_exposure = true;
                p.support_denoise = !is_lightgroup;
            }
            PASS_DEPTH => {
                p.num_components = 1;
                p.use_filter = false;
            }
            PASS_MIST => p.num_components = 1,
            PASS_POSITION => {
                p.num_components = 3;
                p.use_filter = false;
            }
            PASS_NORMAL => p.num_components = 3,
            PASS_ROUGHNESS => p.num_components = 1,
            PASS_UV => p.num_components = 3,
            PASS_MOTION => {
                p.num_components = 4;
                p.divide_type = PASS_MOTION_WEIGHT;
            }
            PASS_MOTION_WEIGHT => p.num_components = 1,
            PASS_OBJECT_ID | PASS_MATERIAL_ID => {
                p.num_components = 1;
                p.use_filter = false;
            }

            PASS_EMISSION | PASS_BACKGROUND => {
                p.num_components = 3;
                p.use_exposure = true;
            }
            PASS_AO => p.num_components = 3,

            PASS_DIFFUSE_COLOR | PASS_GLOSSY_COLOR | PASS_TRANSMISSION_COLOR => p.num_components = 3,
            PASS_DIFFUSE => {
                sum(p, PASS_DIFFUSE_DIRECT, PASS_DIFFUSE_INDIRECT, unless_albedo(PASS_DIFFUSE_COLOR));
            }
            PASS_DIFFUSE_DIRECT | PASS_DIFFUSE_INDIRECT => part(p, unless_albedo(PASS_DIFFUSE_COLOR)),
            PASS_GLOSSY => sum(p, PASS_GLOSSY_DIRECT, PASS_GLOSSY_INDIRECT, unless_albedo(PASS_GLOSSY_COLOR)),
            PASS_GLOSSY_DIRECT | PASS_GLOSSY_INDIRECT => part(p, unless_albedo(PASS_GLOSSY_COLOR)),
            PASS_TRANSMISSION => sum(
                p,
                PASS_TRANSMISSION_DIRECT,
                PASS_TRANSMISSION_INDIRECT,
                unless_albedo(PASS_TRANSMISSION_COLOR),
            ),
            PASS_TRANSMISSION_DIRECT | PASS_TRANSMISSION_INDIRECT => part(p, unless_albedo(PASS_TRANSMISSION_COLOR)),
            PASS_VOLUME => sum(p, PASS_VOLUME_DIRECT, PASS_VOLUME_INDIRECT, PASS_NONE),
            PASS_VOLUME_DIRECT | PASS_VOLUME_INDIRECT => {
                p.num_components = 3;
                p.use_exposure = true;
            }
            PASS_VOLUME_SCATTER | PASS_VOLUME_TRANSMIT => {
                /* Noisy buffer needs higher precision for accumulating the contribution, denoised buffer is
                 * used directly and thus can have lower resolution. */
                p.num_components = if mode == PassMode::NOISY { 3 } else { 1 };
                p.use_exposure = true;
                p.use_filter = false;
                p.support_denoise = true;
            }
            PASS_VOLUME_MAJORANT => {
                p.num_components = 1;
                p.use_filter = false;
                p.divide_type = PASS_VOLUME_MAJORANT_SAMPLE_COUNT;
            }
            PASS_VOLUME_MAJORANT_SAMPLE_COUNT => {
                p.num_components = 1;
                p.use_filter = false;
            }

            PASS_CRYPTOMATTE => p.num_components = 4,

            PASS_DENOISING_ALBEDO
            | PASS_DENOISING_SPECULAR_ALBEDO
            | PASS_DENOISING_NORMAL
            | PASS_DENOISING_BACKWARD_MOTION
            | PASS_DENOISING_SPECULAR_MOTION => p.num_components = 3,
            PASS_DENOISING_ROUGHNESS | PASS_DENOISING_DEPTH => p.num_components = 1,
            PASS_DENOISING_PREVIOUS => {
                p.num_components = 3;
                p.use_exposure = true;
            }

            PASS_SHADOW_CATCHER => {
                p.num_components = 3;
                p.use_exposure = false;
                p.use_compositing = true;
                p.use_denoising_albedo = false;
                p.support_denoise = true;
            }
            PASS_SHADOW_CATCHER_SAMPLE_COUNT => p.num_components = 1,
            PASS_SHADOW_CATCHER_MATTE => {
                p.num_components = 4;
                p.use_exposure = true;
                p.support_denoise = true;
                /* Without shadow catcher approximation compositing is not needed.
                 * Since we don't know here whether approximation is used or not, leave the decision up to
                 * the caller which will know that. */
            }

            PASS_ADAPTIVE_AUX_BUFFER => p.num_components = 4,
            PASS_SAMPLE_COUNT => {
                p.num_components = 1;
                p.use_exposure = false;
            }
            PASS_RENDER_TIME => {
                p.num_components = 1;
                p.use_exposure = false;
                p.use_filter = false;
                p.scale = 1000.0 / TIME_FAST_FREQUENCY;
            }

            PASS_AOV_COLOR => p.num_components = 4,
            PASS_AOV_VALUE => p.num_components = 1,

            PASS_BAKE_PRIMITIVE => {
                p.num_components = 3;
                p.use_exposure = false;
                p.use_filter = false;
            }
            PASS_BAKE_SEED => {
                p.num_components = 1;
                p.use_exposure = false;
                p.use_filter = false;
            }
            PASS_BAKE_DIFFERENTIAL => {
                p.num_components = 4;
                p.use_exposure = false;
                p.use_filter = false;
            }

            PASS_GUIDING_COLOR => p.num_components = 3,
            PASS_GUIDING_PROBABILITY => p.num_components = 1,
            PASS_GUIDING_AVG_ROUGHNESS => p.num_components = 1,

            _ => p.num_components = 0,
        }

        pass_info
    }
}

pub fn is_volume_guiding_pass(pass_type: PassType) -> bool {
    pass_type == PASS_VOLUME_SCATTER || pass_type == PASS_VOLUME_TRANSMIT
}

/// `Pass::get_type_enum`: the names of the passes in scene files.
pub const PASS_NAMES: &[(&str, PassType)] = &[
    /* Light Passes. */
    ("combined", PASS_COMBINED),
    ("emission", PASS_EMISSION),
    ("background", PASS_BACKGROUND),
    ("ao", PASS_AO),
    ("diffuse", PASS_DIFFUSE),
    ("diffuse_direct", PASS_DIFFUSE_DIRECT),
    ("diffuse_indirect", PASS_DIFFUSE_INDIRECT),
    ("glossy", PASS_GLOSSY),
    ("glossy_direct", PASS_GLOSSY_DIRECT),
    ("glossy_indirect", PASS_GLOSSY_INDIRECT),
    ("transmission", PASS_TRANSMISSION),
    ("transmission_direct", PASS_TRANSMISSION_DIRECT),
    ("transmission_indirect", PASS_TRANSMISSION_INDIRECT),
    ("volume", PASS_VOLUME),
    ("volume_direct", PASS_VOLUME_DIRECT),
    ("volume_indirect", PASS_VOLUME_INDIRECT),
    ("volume_scatter", PASS_VOLUME_SCATTER),
    ("volume_transmit", PASS_VOLUME_TRANSMIT),
    /* Data passes. */
    ("depth", PASS_DEPTH),
    ("position", PASS_POSITION),
    ("normal", PASS_NORMAL),
    ("roughness", PASS_ROUGHNESS),
    ("uv", PASS_UV),
    ("object_id", PASS_OBJECT_ID),
    ("material_id", PASS_MATERIAL_ID),
    ("motion", PASS_MOTION),
    ("motion_weight", PASS_MOTION_WEIGHT),
    ("cryptomatte", PASS_CRYPTOMATTE),
    ("aov_color", PASS_AOV_COLOR),
    ("aov_value", PASS_AOV_VALUE),
    ("adaptive_aux_buffer", PASS_ADAPTIVE_AUX_BUFFER),
    ("sample_count", PASS_SAMPLE_COUNT),
    ("diffuse_color", PASS_DIFFUSE_COLOR),
    ("glossy_color", PASS_GLOSSY_COLOR),
    ("transmission_color", PASS_TRANSMISSION_COLOR),
    ("mist", PASS_MIST),
    ("denoising_albedo", PASS_DENOISING_ALBEDO),
    ("denoising_specular_albedo", PASS_DENOISING_SPECULAR_ALBEDO),
    ("denoising_normal", PASS_DENOISING_NORMAL),
    ("denoising_roughness", PASS_DENOISING_ROUGHNESS),
    ("denoising_depth", PASS_DENOISING_DEPTH),
    ("denoising_backward_motion", PASS_DENOISING_BACKWARD_MOTION),
    ("denoising_specular_motion", PASS_DENOISING_SPECULAR_MOTION),
    ("denoising_previous", PASS_DENOISING_PREVIOUS),
    ("volume_majorant", PASS_VOLUME_MAJORANT),
    ("volume_majorant_sample_count", PASS_VOLUME_MAJORANT_SAMPLE_COUNT),
    ("render_time", PASS_RENDER_TIME),
    ("shadow_catcher", PASS_SHADOW_CATCHER),
    ("shadow_catcher_sample_count", PASS_SHADOW_CATCHER_SAMPLE_COUNT),
    ("shadow_catcher_matte", PASS_SHADOW_CATCHER_MATTE),
    ("bake_primitive", PASS_BAKE_PRIMITIVE),
    ("bake_seed", PASS_BAKE_SEED),
    ("bake_differential", PASS_BAKE_DIFFERENTIAL),
];

pub fn pass_type_as_string(type_: PassType) -> &'static str {
    PASS_NAMES.iter().find(|(_, t)| *t == type_).map_or("UNKNOWN", |(name, _)| name)
}
