/* SPDX-FileCopyrightText: 2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/scene_attributes.h` and `scene/scene_attributes.cpp`.

use crate::graph::{Node, node_define};

use super::devicescene::DeviceScene;

node_define! {
    /// Time of the scene, for shaders.
    pub struct SceneAttributes: "scene_attributes" {
        SOCKET_FLOAT(time, "Time", 0.0);
        SOCKET_FLOAT(frame, "Frame", 1.0);
    }
}

impl SceneAttributes {
    pub fn device_update(&mut self, dscene: &mut DeviceScene) {
        if !self.is_modified() {
            return;
        }
        dscene.data.scene_time.time = self.time;
        dscene.data.scene_time.frame = self.frame;
        self.clear_modified();
    }
}
