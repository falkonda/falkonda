/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/geometry_mesh.cpp`.

use super::geometry::{GeometryManager, GeometryNode};
use super::scene::Scene;

impl GeometryManager {
    pub(super) fn device_update_mesh(scene: &mut Scene) {
        /* Count. */
        let tri_size = scene.geometry.iter().filter_map(|geom| geom.as_mesh()).map(|mesh| mesh.num_triangles()).sum();

        /* Fill in all the arrays. */
        if tri_size != 0 {
            let tri_shader = scene.dscene.tri_shader.alloc(tri_size);
            let tri_vindex = scene.dscene.tri_vindex.alloc(tri_size);

            for geom in scene.geometry.iter() {
                if let GeometryNode::Mesh(mesh) = geom {
                    let prims = mesh.geometry.prim_offset..mesh.geometry.prim_offset + mesh.num_triangles();
                    mesh.pack_shaders(&scene.shaders, scene.default_surface, &mut tri_shader[prims.clone()]);
                    mesh.pack_triangles(&mut tri_vindex[prims]);
                }
            }
        }
    }
}
