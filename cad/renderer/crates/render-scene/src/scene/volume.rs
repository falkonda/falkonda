/* SPDX-FileCopyrightText: 2020-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/volume.h` and `scene/volume.cpp`, without voxel grids (`Volume`, OpenVDB): volumes are the inside of
//! meshes and the whole world, with a density that shaders calculate.
//!
//! The original keeps octrees in the order of the memory addresses of objects and shaders. Here the order is that of the
//! geometry, then octrees that instances share before those of one object, then that of the objects and shaders. So the
//! search of the kernel, which goes backwards from the last octree of an object to that of the shader, always comes to an
//! octree of the right object. (In the original it can come to that of another object that has the same shader.)

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;

use render_kernel::types::*;
use render_math::*;

use super::attribute::GeometryType;
use super::devicescene::DeviceScene;
use super::geometry::{GeometryId, GeometryNode};
use super::node_list::{NodeId, NodeList};
use super::object::Object;
use super::scene::Scene;
use super::shader::Shader;
use crate::bvh::{Octree, OctreeVolume};

#[derive(Default)]
pub struct VolumeManager {
    /// One octree per object per shader.
    object_octrees: BTreeMap<(NodeId<Object>, NodeId<Shader>), Arc<Octree>>,
    /// Every volume has its octree, and the arrays of the kernel hold them.
    is_built: bool,
    /// The arrays of the kernel belong to ray marching.
    is_ray_marching: bool,
}

impl VolumeManager {
    /// Tag for update when the scene changes. Only octrees that are missing are built, but the arrays are all written again,
    /// because the numbers of objects might be others.
    pub fn tag_update(&mut self) {
        self.is_built = false;
    }

    /// Remove a changed or deleted object from the list of octrees and tag for rebuild.
    ///
    /// (The original keeps the octree of a density that is the same everywhere, and of an object that did not move but for
    /// example has another colour.)
    pub fn tag_update_object(&mut self, id: NodeId<Object>) {
        let count = self.object_octrees.len();
        self.object_octrees.retain(|(object, _), _| *object != id);
        if self.object_octrees.len() != count {
            self.tag_update();
        }
    }

    /// Remove octrees with a changed shader from the list and tag for rebuild.
    pub fn tag_update_shader(&mut self, id: NodeId<Shader>) {
        self.tag_update();
        self.object_octrees.retain(|(_, shader), _| *shader != id);
    }

    /// Remove objects with changed geometry from the list of octrees and tag for rebuild.
    pub fn tag_update_geometry(&mut self, id: GeometryId, objects: &NodeList<Object>) {
        self.tag_update();
        self.object_octrees.retain(|(object, _), _| objects.get(*object).is_some_and(|object| object.geometry != Some(id)));
    }

    /// Check whether the shader is a homogeneous volume.
    pub fn is_homogeneous_volume(geometry: &GeometryNode, shader: &Shader) -> bool {
        if !shader.has_volume || shader.has_volume_spatial_varying {
            return false;
        }
        /* If both the shader and the object needs volume attributes, the volume is heterogeneous. */
        !(shader.has_volume_attribute_dependency
            && geometry.attributes.attributes.iter().any(|attr| attr.element == ATTR_ELEMENT_VOXEL))
    }

    /// `Octree::volume_scale`
    fn volume_scale(object: &Object, geometry: &GeometryNode) -> f32 {
        /* TODO(weizhen): use the maximal scale of all instances. */
        if geometry.transform_applied {
            return 1.0;
        }
        let unit = normalize(one_float3());
        len(transform_direction(&object.tfm, unit))
    }

    /// `initialize_octree` and `build_octree`: makes the octrees that are not there yet.
    fn build_octrees(scene: &mut Scene) {
        /* Shaders, geometry and objects that went, and the octrees that are made in no time. */
        let mut octrees = std::mem::take(&mut scene.volume_manager.object_octrees);
        octrees.retain(|(object, shader), _| {
            let object = scene.objects.get(*object);
            object.is_some_and(|object| scene.geometry[object.geometry_id()].used_shaders.contains(shader))
                && scene.shaders[*shader].has_volume
                && scene.shaders[*shader].has_volume_spatial_varying
        });

        /* Instanced objects without spatial variation can share one octree. It holds the densities of all of them, as a shader
         * can ask for the colour or the random number of the object. (The original only takes the object with the lowest
         * address in memory.) */
        let mut geometry_octrees: BTreeMap<_, (Octree, Vec<_>)> = BTreeMap::new();

        let images = scene.dscene.image_bytes();
        let kg = scene.dscene.kernel_globals(&images);

        for (object_id, object) in scene.objects.iter_ids() {
            let geom = &scene.geometry[object.geometry_id()];
            if !geom.has_volume {
                continue;
            }

            for shader_id in &geom.used_shaders {
                let shader = &scene.shaders[*shader_id];
                if !shader.has_volume || octrees.contains_key(&(object_id, *shader_id)) {
                    continue;
                }

                let is_background = geom.geometry_type == GeometryType::BACKGROUND_LIGHT;
                let bounds = if is_background {
                    /* World volume is unbounded, use some practical large number instead. */
                    let size = make_float3(10000.0, 10000.0, 10000.0);
                    BoundBox::new(-size, size)
                } else {
                    geom.bounds
                };
                /* Other lights have no inside. */
                if geom.is_light() && !is_background || is_zero(bounds.size()) {
                    continue;
                }

                /* TODO(weizhen): we can still share the octree if the spatial variation is in object
                 * space, but that might be tricky to determine. */
                let can_share = !is_background && !shader.has_volume_spatial_varying;
                let volume = OctreeVolume {
                    object: object.index as i32,
                    shader: shader.id as i32,
                    is_homogeneous: Self::is_homogeneous_volume(geom, shader),
                    scale: Self::volume_scale(object, geom),
                };
                let octree = Octree::build(&kg, bounds, &volume);
                if !can_share {
                    octrees.insert((object_id, *shader_id), Arc::new(octree));
                    continue;
                }
                match geometry_octrees.entry((object.geometry_id(), *shader_id)) {
                    Entry::Vacant(entry) => {
                        entry.insert((octree, vec![object_id]));
                    }
                    Entry::Occupied(mut entry) => {
                        let (shared, objects) = entry.get_mut();
                        shared.merge_instance(&octree);
                        objects.push(object_id);
                    }
                }
            }
        }
        for ((_, shader_id), (octree, objects)) in geometry_octrees {
            let octree = Arc::new(octree);
            octrees.extend(objects.into_iter().map(|object_id| ((object_id, shader_id), octree.clone())));
        }

        scene.volume_manager.object_octrees = octrees;
    }

    /// Update the object index of octree root nodes, and convert the octrees into an array for the kernel.
    fn flatten_octree(scene: &mut Scene) {
        let octrees = &scene.volume_manager.object_octrees;
        if octrees.is_empty() {
            Self::free_octrees(&mut scene.dscene);
            return;
        }

        let mut order: Vec<_> = octrees
            .iter()
            .map(|((object, shader), octree)| {
                let object = &scene.objects[*object];
                let shader = &scene.shaders[*shader];
                let is_shared = !shader.has_volume_spatial_varying;
                ((object.geometry_id(), !is_shared, object.index, shader.id), octree)
            })
            .collect();
        order.sort_unstable_by_key(|(key, _)| *key);

        /* Keep track of the root index of the unique octrees. */
        let mut octree_root_indices = BTreeMap::new();
        let mut kroots: Vec<KernelOctreeRoot> = Vec::new();
        let mut knodes: Vec<KernelOctreeNode> = Vec::new();
        let roots = scene.dscene.volume_tree_root_ids.alloc(scene.objects.len());
        roots.fill(0);

        for ((_, _, object_index, shader_index), octree) in order {
            /* Instances share the same octree. */
            let root_index = *octree_root_indices.entry(Arc::as_ptr(octree)).or_insert_with(|| {
                /* Transform from object space into octree space. */
                let bbox = octree.bbox();
                let scale = 1.0 / bbox.size();
                let translation = -bbox.min * scale + 1.0;
                kroots.push(KernelOctreeRoot {
                    scale: scale.into(),
                    id: knodes.len() as i32,
                    translation: translation.into(),
                    shader: shader_index as i32,
                });

                let mut node_index = knodes.len();
                knodes.resize(node_index + octree.get_num_nodes(), render_kernel::pod::Pod::zeroed());
                octree.flatten(&mut knodes, &mut node_index);
                kroots.len() as i32 - 1
            });
            /* If an object has multiple shaders, the root index is overwritten, so we also write the
             * shader id, and perform a linear search in the kernel to find the correct octree. */
            roots[object_index] = root_index;
        }

        scene.dscene.volume_tree_nodes.steal_data(knodes);
        scene.dscene.volume_tree_roots.steal_data(kroots);
    }

    fn free_octrees(dscene: &mut DeviceScene) {
        dscene.volume_tree_nodes.free();
        dscene.volume_tree_roots.free();
        dscene.volume_tree_root_ids.free();
    }

    /// Step size for ray marching. (Always calculated again: the original does not notice when an object gets larger.)
    fn update_step_size(scene: &mut Scene) {
        let volume_step_size = scene.dscene.volume_step_size.alloc(scene.objects.len());
        volume_step_size.fill(0.0);
        for object in scene.objects.iter() {
            let geom = &scene.geometry[object.geometry_id()];
            if geom.has_volume {
                volume_step_size[object.index] =
                    scene.integrator.volume_step_rate * object.compute_volume_step_size(geom, &scene.shaders);
            }
        }
        scene.dscene.volume_step_size.clear_modified();
    }

    pub fn device_update(scene: &mut Scene) {
        let algorithm_modified = scene.volume_manager.is_ray_marching != scene.integrator.volume_ray_marching;
        scene.volume_manager.is_ray_marching = scene.integrator.volume_ray_marching;

        if scene.integrator.volume_ray_marching {
            /* No need to update octree for ray marching. */
            if algorithm_modified {
                Self::free_octrees(&mut scene.dscene);
            }
            Self::update_step_size(scene);
            return;
        }

        if algorithm_modified {
            scene.dscene.volume_step_size.free();
            scene.volume_manager.tag_update();
        }

        if !scene.volume_manager.is_built {
            Self::build_octrees(scene);
            Self::flatten_octree(scene);
            scene.volume_manager.is_built = true;
        }
    }

    /// The world is filled with a volume, and there is no light of the background to hold its octree. (The original reads
    /// outside of its arrays.)
    pub fn lacks_background_light(scene: &Scene) -> bool {
        let background = scene.background_shader();
        let is_background_light =
            |geom: &&GeometryNode| geom.geometry_type == GeometryType::BACKGROUND_LIGHT;
        let mut lights = scene.objects.iter().map(|object| &scene.geometry[object.geometry_id()]);
        /* The kernel takes the last one. */
        scene.shaders[background].has_volume
            && !lights.rfind(is_background_light).is_some_and(|geom| geom.used_shaders.contains(&background))
    }
}
