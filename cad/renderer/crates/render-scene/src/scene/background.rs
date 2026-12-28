/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/background.h` and `scene/background.cpp`. The importance map of the background is made in `light.rs`.

use std::collections::BTreeMap;

use render_kernel::types::*;
use render_math::*;

use super::devicescene::DeviceScene;
use super::node_list::NodeId;
use super::shader::Shader;
use crate::graph::{Node, UString, node_define};

node_define! {
    /// What is seen where there is nothing.
    pub struct Background: "background" {
        SOCKET_BOOLEAN(use_shader, "Use Shader", true);
        SOCKET_UINT(visibility, "Visibility", PATH_RAY_VISIBILITY_ALL);
        SOCKET_BOOLEAN(transparent, "Transparent", false);
        SOCKET_BOOLEAN(transparent_glass, "Transparent Glass", false);
        SOCKET_FLOAT(transparent_roughness_threshold, "Transparent Roughness Threshold", 0.0);
        SOCKET_NODE(shader: NodeId<Shader>, "Shader");
        SOCKET_STRING(lightgroup, "Light Group", UString::new());
    }
}

/// What the background needs to know of its shader.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundShader {
    /// `ShaderManager::get_shader_id`
    pub shader_id: u32,
    pub has_volume: bool,
    /// The graph has only its output.
    pub is_empty: bool,
}

impl Background {
    pub fn device_update(
        &mut self,
        dscene: &mut DeviceScene,
        shader: BackgroundShader,
        lightgroups: &BTreeMap<UString, i32>,
    ) {
        if !self.is_modified() {
            return;
        }

        /* set shader index and transparent option */
        let kbackground = &mut dscene.data.background;

        kbackground.transparent = self.transparent as i32;
        kbackground.surface_shader = shader.shader_id as i32;

        if self.transparent && self.transparent_glass {
            /* Square twice, once for principled BSDF convention, and once for
             * faster comparison in kernel with anisotropic roughness. */
            kbackground.transparent_roughness_squared_threshold = sqr(sqr(self.transparent_roughness_threshold));
        } else {
            kbackground.transparent_roughness_squared_threshold = -1.0;
        }

        kbackground.volume_shader = if shader.has_volume { kbackground.surface_shader } else { SHADER_NONE as i32 };

        let mut exclude = 0;
        if shader.is_empty {
            /* No background node, make world shader invisible to all rays, to skip evaluation in kernel. */
            exclude = SHADER_EXCLUDE_ANY;
        } else {
            /* Background present, check visibilities */
            for (visible, flag) in [
                (PATH_RAY_VISIBILITY_DIFFUSE, SHADER_EXCLUDE_DIFFUSE),
                (PATH_RAY_VISIBILITY_GLOSSY, SHADER_EXCLUDE_GLOSSY),
                (PATH_RAY_VISIBILITY_TRANSMIT, SHADER_EXCLUDE_TRANSMIT),
                (PATH_RAY_VISIBILITY_VOLUME_SCATTER, SHADER_EXCLUDE_SCATTER),
                (PATH_RAY_VISIBILITY_CAMERA, SHADER_EXCLUDE_CAMERA),
            ] {
                if self.visibility & visible == 0 {
                    exclude |= flag;
                }
            }
        }
        kbackground.surface_shader |= exclude as i32;

        /* Light group. */
        kbackground.lightgroup = lightgroups.get(&self.lightgroup).copied().unwrap_or(LIGHTGROUP_NONE);

        self.clear_modified();
    }
}
