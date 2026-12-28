/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/object.h` and `scene/object.cpp`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use render_kernel::geom::attribute::find_attribute_in;
use render_kernel::types::*;
use render_math::*;

use super::attribute::*;
use super::geometry::{GeometryId, GeometryManager, GeometryNode};
use super::integrator::Integrator;
use super::light::LightManager;
use super::mesh::Mesh;
use super::node_list::{NodeId, NodeList};
use super::particles::ParticleSystem;
use super::scene::{MotionType, Scene};
use super::shader::Shader;
use crate::graph::{Node, UString, node_define};
use crate::util::task::parallel_for_rows;

node_define! {
    /// Object
    pub struct Object: "object" {
        SOCKET_NODE(geometry: GeometryId, "Geometry");
        SOCKET_TRANSFORM(tfm, "Transform", transform_identity());
        SOCKET_UINT(visibility, "Visibility", PATH_RAY_VISIBILITY_OBJECT_ALL);
        SOCKET_COLOR(color, "Color", zero_float3());
        SOCKET_FLOAT(alpha, "Alpha", 0.0);
        SOCKET_UINT(random_id, "Random ID", 0);
        SOCKET_INT(pass_id, "Pass ID", 0);
        SOCKET_BOOLEAN(use_holdout, "Use Holdout", false);
        SOCKET_BOOLEAN(hide_on_missing_motion, "Hide on Missing Motion", false);
        SOCKET_POINT(dupli_generated, "Dupli Generated", zero_float3());
        SOCKET_POINT2(dupli_uv, "Dupli UV", zero_float2());
        SOCKET_TRANSFORM_ARRAY(motion, "Motion", Vec::new());
        SOCKET_FLOAT(shadow_terminator_shading_offset, "Shadow Terminator Shading Offset", 0.0);
        SOCKET_FLOAT(shadow_terminator_geometry_offset, "Shadow Terminator Geometry Offset", 0.1);
        SOCKET_STRING(asset_name, "Asset Name", UString::new());

        SOCKET_BOOLEAN(is_shadow_catcher, "Shadow Catcher", false);

        SOCKET_BOOLEAN(is_caustics_caster, "Cast Shadow Caustics", false);
        SOCKET_BOOLEAN(is_caustics_receiver, "Receive Shadow Caustics", false);

        SOCKET_BOOLEAN(is_bake_target, "Bake Target", false);

        SOCKET_NODE(particle_system: NodeId<ParticleSystem>, "Particle System");
        SOCKET_INT(particle_index, "Particle Index", 0);

        SOCKET_FLOAT(ao_distance, "AO Distance", 0.0);

        SOCKET_STRING(lightgroup, "Light Group", UString::new());
        SOCKET_UINT(receiver_light_set, "Light Set Index", 0);
        SOCKET_UINT64(light_set_membership, "Light Set Membership", LIGHT_LINK_MASK_ALL);
        SOCKET_UINT(blocker_shadow_set, "Shadow Set Index", 0);
        SOCKET_UINT64(shadow_set_membership, "Shadow Set Membership", LIGHT_LINK_MASK_ALL);
    }
    fields {
        bounds: BoundBox = BoundBox::empty(),

        /// Values for shaders that ask for an attribute the geometry does not have. Call `tag_modified()` after a change.
        attributes: Vec<ParamValue> = Vec::new(),

        /// Set during device update.
        intersects_volume: bool = false,

        /// Specifies the position of the object in scene.objects and
        /// in the device vectors. Gets set in device_update.
        index: usize = 0,

        /// Reference to the attribute map with object attributes,
        /// or 0 if none. Set in update_svm_attributes.
        attr_map_offset: usize = 0,
    }
}

impl Object {
    /// Maximum number of motion steps supported (due to Embree).
    pub const MAX_MOTION_STEPS: usize = 129;

    /// The geometry, which every object in a scene has: `Scene::device_update` refuses others.
    pub fn geometry_id(&self) -> GeometryId {
        self.geometry.expect("an object in the scene has a geometry")
    }

    fn update_motion(&mut self, need_motion: MotionType) {
        if !self.use_motion() {
            return;
        }

        let mut have_motion = false;
        for i in 0..self.motion.len() {
            if self.motion[i] == transform_empty() {
                /* Motion passes enabled for interactive denoising should not cause
                 * objects in the current frame to become hidden. */
                if self.hide_on_missing_motion && need_motion != MotionType::MOTION_PASS_INTERACTIVE {
                    /* Hide objects that have no valid previous or next
                     * transform, for example particle that stop existing. It
                     * would be better to handle this in the kernel and make
                     * objects invisible outside certain motion steps. */
                    self.tfm = transform_empty();
                    self.motion.clear();
                    return;
                }
                if have_motion && i == self.motion.len() - 1 {
                    /* Remove last motion when it is not actually set. */
                    self.motion.pop();
                    return;
                }
                /* Otherwise just copy center motion. */
                self.motion[i] = self.tfm;
            }

            /* Test if any of the transforms are actually different. */
            have_motion = have_motion || self.motion[i] != self.tfm;
        }

        /* Clear motion array if there is no actual motion. */
        if !have_motion {
            self.motion.clear();
        }
    }

    pub fn compute_bounds(&mut self, geometry: &NodeList<GeometryNode>, motion_blur: bool) {
        let geometry = &geometry[self.geometry_id()];
        let mbounds = geometry.bounds;

        if motion_blur && self.use_motion() {
            let mut decomp = vec![DecomposedTransform::default(); self.motion.len()];
            transform_motion_decompose(&mut decomp, &self.motion);

            self.bounds = BoundBox::empty();

            /* TODO: this is really terrible. according to PBRT there is a better
             * way to find this iteratively, but did not find implementation yet
             * or try to implement myself */
            for i in 0..128 {
                let t = i as f32 * (1.0 / 128.0);
                let mut ttfm = transform_identity();
                transform_motion_array_interpolate(&mut ttfm, &decomp, self.motion.len() as i32, t);
                self.bounds.grow_box(&mbounds.transformed(&ttfm));
            }
        } else {
            /* No motion blur case. */
            self.bounds = if geometry.transform_applied { mbounds } else { mbounds.transformed(&self.tfm) };
        }
    }

    fn apply_transform(&mut self, geometry: &mut NodeList<GeometryNode>, apply_to_motion: bool) {
        if self.tfm == transform_identity() {
            return;
        }

        /* Lights keep their own place, `transform_applied` is all there is to them. */
        if let GeometryNode::Mesh(mesh) = &mut geometry[self.geometry_id()] {
            mesh.apply_transform(&self.tfm, apply_to_motion);
        }

        /* we keep normals pointing in same direction on negative scale, notify
         * geometry about this in it (re)calculates normals */
        if transform_negative_scale(&self.tfm) {
            geometry[self.geometry_id()].transform_negative_scaled = true;
        }

        if self.bounds.valid() {
            if let GeometryNode::Mesh(mesh) = &mut geometry[self.geometry_id()] {
                mesh.compute_bounds();
            }
            self.compute_bounds(geometry, false);
        }

        /* tfm is not reset to identity, all code that uses it needs to check the
         * transform_applied boolean */
    }

    /// Estimate step size for rendering volume of the object: only for volumes with a density that is not the same
    /// everywhere, as grids are not supported.
    pub fn compute_volume_step_size(&self, geometry: &GeometryNode, shaders: &NodeList<Shader>) -> f32 {
        let mut volumes = geometry.used_shaders.iter().map(|id| &shaders[*id]).filter(|shader| shader.has_volume);
        if geometry.is_light() {
            /* World volume. */
            return volumes.next().map_or(FLT_MAX, |shader| shader.volume_step_rate);
        }

        /* Compute step rate from shaders. */
        let step_rate = volumes
            .filter(|shader| shader.has_volume_spatial_varying || shader.has_volume_attribute_dependency)
            .fold(FLT_MAX, |step_rate, shader| fminf(shader.volume_step_rate, step_rate));
        if step_rate == FLT_MAX {
            return FLT_MAX;
        }

        /* Fall back to 1/10th of the bounds for procedural volumes. */
        let step_size = 0.1 * average(self.bounds.size());
        step_size * step_rate
    }

    pub fn use_motion(&self) -> bool {
        self.motion.len() > 1
    }

    /// Convert between normalized -1..1 motion time and index in the motion array.
    pub fn motion_time(&self, step: usize) -> f32 {
        if self.use_motion() { 2.0 * step as f32 / (self.motion.len() - 1) as f32 - 1.0 } else { 0.0 }
    }

    pub fn motion_step(&self, time: f32) -> Option<usize> {
        if !self.use_motion() {
            return None;
        }
        (0..self.motion.len()).find(|step| time == self.motion_time(*step))
    }

    /// Check whether object is traceable and it worth adding it to kernel scene.
    pub fn is_traceable(&self, geometry: &GeometryNode) -> bool {
        /* Not supported for lights yet. */
        if geometry.is_light() {
            return false;
        }
        /* Mesh itself can be empty,can skip all such objects. */
        self.bounds.valid() && self.bounds.size() != zero_float3()
    }

    /// Combine object's visibility with all possible internal run-time
    /// determined flags which denotes trace-time visibility.
    pub fn visibility_for_tracing(&self) -> u32 {
        debug_assert!(self.visibility & !PATH_RAY_VISIBILITY_OBJECT_ALL == 0);
        SHADOW_CATCHER_OBJECT_VISIBILITY(self.is_shadow_catcher, self.visibility)
    }

    /// Check whether this object can be used as light-emissive.
    pub fn usable_as_light(&self, geometry: &GeometryNode, shaders: &NodeList<Shader>) -> bool {
        const VISIBLE_FOR_BSDFS: u32 = PATH_RAY_VISIBILITY_DIFFUSE
            | PATH_RAY_VISIBILITY_GLOSSY
            | PATH_RAY_VISIBILITY_TRANSMIT
            | PATH_RAY_VISIBILITY_VOLUME_SCATTER;
        (geometry.is_mesh() || geometry.is_volume())
            /* Skip non-traceable objects. */
            && self.is_traceable(geometry)
            /* Skip if we are not visible for BSDFs. */
            && self.visibility & VISIBLE_FOR_BSDFS != 0
            /* Skip if we have no emission shaders. */
            && geometry.used_shaders.iter().any(|shader| shaders[*shader].emission_sampling != EMISSION_SAMPLING_NONE)
    }

    /// Check whether the object participates in light or shadow linking, either as a receiver/blocker or emitter.
    pub fn has_light_linking(&self) -> bool {
        self.receiver_light_set != 0 || self.light_set_membership != LIGHT_LINK_MASK_ALL
    }

    pub fn has_shadow_linking(&self) -> bool {
        self.blocker_shadow_set != 0 || self.shadow_set_membership != LIGHT_LINK_MASK_ALL
    }
}

/// `Object::tag_update`: to be called after changing an object.
pub fn object_tag_update(scene: &mut Scene, id: NodeId<Object>) {
    let object = &scene.objects[id];
    let mut flag = ObjectManager::UPDATE_NONE;
    let mut shadow_catcher_modified = false;

    if object.is_modified() {
        flag |= ObjectManager::OBJECT_MODIFIED;
        scene.volume_manager.tag_update_object(id);

        if object.use_holdout_is_modified() {
            flag |= ObjectManager::HOLDOUT_MODIFIED;
        }

        if object.is_shadow_catcher_is_modified() {
            shadow_catcher_modified = true;
            flag |= ObjectManager::VISIBILITY_MODIFIED;
        }
    }

    if let Some(geometry) = object.geometry {
        if object.tfm_is_modified() || object.motion_is_modified() {
            flag |= ObjectManager::TRANSFORM_MODIFIED;
        }

        if object.visibility_is_modified() {
            flag |= ObjectManager::VISIBILITY_MODIFIED;
        }

        let mut shaders = scene.geometry[geometry].used_shaders.iter();
        if shaders.any(|shader| scene.shaders[*shader].emission_sampling != EMISSION_SAMPLING_NONE) {
            scene.light_manager.tag_update(LightManager::EMISSIVE_MESH_MODIFIED);
        }
    }

    if shadow_catcher_modified {
        scene.tag_shadow_catcher_modified();
    }
    scene.camera.need_flags_update = true;
    ObjectManager::tag_update(scene, flag);
}

/// Object Manager
#[derive(Clone, Debug)]
pub struct ObjectManager {
    update_flags: u32,
    pub need_flags_update: bool,
}

impl Default for ObjectManager {
    fn default() -> Self {
        ObjectManager { update_flags: Self::UPDATE_ALL, need_flags_update: true }
    }
}

fn object_num_motion_verts(geom: &GeometryNode) -> i32 {
    geom.as_mesh().map_or(0, Mesh::num_verts) as i32
}

impl ObjectManager {
    pub const PARTICLE_MODIFIED: u32 = 1 << 0;
    pub const GEOMETRY_MANAGER: u32 = 1 << 1;
    pub const MOTION_BLUR_MODIFIED: u32 = 1 << 2;
    pub const OBJECT_ADDED: u32 = 1 << 3;
    pub const OBJECT_REMOVED: u32 = 1 << 4;
    pub const OBJECT_MODIFIED: u32 = 1 << 5;
    pub const HOLDOUT_MODIFIED: u32 = 1 << 6;
    pub const TRANSFORM_MODIFIED: u32 = 1 << 7;
    pub const VISIBILITY_MODIFIED: u32 = 1 << 8;
    /// tag everything in the manager for an update
    pub const UPDATE_ALL: u32 = !0;
    pub const UPDATE_NONE: u32 = 0;

    /// Keeps the place of every object in this picture as the one before, for the motion in the next one.
    pub fn update_interactive_motion(scene: &mut Scene) {
        let mut update = false;
        for ob in scene.objects.iter_mut() {
            let use_motion = ob.use_motion();

            let mut motion = ob.motion.clone();
            if motion.is_empty() {
                /* Can always store current matrix in motion array with a single element,
                 * since that still causes 'use_motion()' to return false. */
                motion.push(ob.tfm);
            }
            motion[0] = ob.tfm;

            /* Trigger another update if there was motion compared to previous frame, so
             * that last movement does not stick around. */
            ob.set_motion(motion);
            if use_motion && ob.motion_is_modified() {
                update = true;
            }
        }

        if update {
            Self::tag_update(scene, Self::TRANSFORM_MODIFIED);
        }
    }

    /// What the kernel knows about an object, without its flags, its motion and the places of attributes.
    fn kernel_object(
        ob: &Object,
        tfm: &Transform,
        geom: &GeometryNode,
        particle_offset: &HashMap<NodeId<ParticleSystem>, usize>,
        lightgroups: &BTreeMap<UString, i32>,
    ) -> KernelObject {
        let mut kobject = KernelObject {
            /* Compute transformations. */
            tfm: *tfm,
            itfm: transform_inverse(*tfm),
            color: [ob.color.x, ob.color.y, ob.color.z],
            alpha: ob.alpha,
            pass_id: ob.pass_id as f32,
            random_number: ob.random_id as f32 * (1.0 / 0xFFFFFFFFu32 as f32),
            particle_index: ob
                .particle_system
                .and_then(|psys| particle_offset.get(&psys))
                .map_or(0, |offset| ob.particle_index + *offset as i32),
            motion_offset: 0,
            position_offset: ATTR_STD_NOT_FOUND,
            ao_distance: ob.ao_distance,
            receiver_light_set: if ob.receiver_light_set >= LIGHT_LINK_SET_MAX as u32 {
                0
            } else {
                ob.receiver_light_set
            },
            light_set_membership: ob.light_set_membership,
            blocker_shadow_set: if ob.blocker_shadow_set >= LIGHT_LINK_SET_MAX as u32 {
                0
            } else {
                ob.blocker_shadow_set
            },
            shadow_set_membership: ob.shadow_set_membership,

            /* Dupli object coords and motion info. */
            dupli_generated: [ob.dupli_generated.x, ob.dupli_generated.y, ob.dupli_generated.z],
            dupli_uv: [ob.dupli_uv.x, ob.dupli_uv.y],
            num_geom_steps: geom.motion_steps as u16,
            num_tfm_steps: ob.motion.len() as u16,
            numverts: object_num_motion_verts(geom),
            attribute_map_offset: 0,

            cryptomatte_object: util_hash_to_float(util_murmur_hash3(ob.name().as_bytes(), 0)),
            cryptomatte_asset: util_hash_to_float(util_murmur_hash3(ob.asset_name.as_bytes(), 0)),

            shadow_terminator_shading_offset: 1.0 / (1.0 - 0.5 * ob.shadow_terminator_shading_offset),
            shadow_terminator_geometry_offset: ob.shadow_terminator_geometry_offset,

            visibility: ob.visibility_for_tracing(),
            primitive_type: geom.primitive_type(),

            /* Light group. */
            lightgroup: lightgroups.get(&ob.lightgroup).copied().unwrap_or(LIGHTGROUP_NONE),
            ..Default::default()
        };

        if let Some(mesh) = geom.as_mesh() {
            let mesh_volume = kobject.mesh_volume_mut();
            mesh_volume.volume_density = 1.0;
            mesh_volume.num_prims = mesh.num_triangles() as i32;
            mesh_volume.normal_offset = ATTR_STD_NOT_FOUND;
        }
        kobject
    }

    fn device_update_transforms(scene: &mut Scene) {
        let need_motion = scene.need_motion();
        let num_objects = scene.objects.len();

        /* Clear motion array if there is no actual motion. For motion passes this comes in the middle of the work of the
         * original, so that an object that it hides keeps its place everywhere else. */
        let place = |scene: &Scene| -> Vec<Transform> { scene.objects.iter().map(|ob| ob.tfm).collect() };
        let mut tfms = place(scene);
        if need_motion != MotionType::MOTION_NONE {
            scene.objects.iter_mut().for_each(|ob| ob.update_motion(need_motion));
        }
        if need_motion == MotionType::MOTION_BLUR {
            tfms = place(scene);
        }

        /* Particle system device offsets
         * 0 is dummy particle, index starts at 1. */
        let mut particle_offset = HashMap::new();
        let mut numparticles = 1;
        for (id, psys) in scene.particle_systems.iter_ids() {
            particle_offset.insert(id, numparticles);
            numparticles += psys.particles.len();
        }

        /* Parallel object update, with grain size to avoid too much threading overhead
         * for individual objects. */
        const OBJECTS_PER_TASK: usize = 32;
        let dscene = &mut scene.dscene;
        let objects: Vec<&Object> = scene.objects.iter().collect();
        let kobjects = dscene.objects.alloc(num_objects);
        parallel_for_rows(kobjects, 1, OBJECTS_PER_TASK, |i, kobject| {
            let geom = &scene.geometry[objects[i].geometry_id()];
            kobject[0] = Self::kernel_object(objects[i], &tfms[i], geom, &particle_offset, &scene.lightgroups);
        });

        let object_flag = dscene.object_flag.alloc(num_objects);
        let mut have_motion = false;
        let mut object_motion_pass = Vec::new();
        let mut object_motion: Vec<DecomposedTransform> = Vec::new();

        for (((ob, tfm), kobject), object_flag) in objects.iter().zip(&tfms).zip(kobjects).zip(object_flag) {
            let geom = &scene.geometry[ob.geometry_id()];
            let mut flag = 0;

            if geom.use_motion_blur {
                have_motion = true;
            }

            if transform_negative_scale(tfm) {
                flag |= SD_OBJECT_NEGATIVE_SCALE;
            }

            if geom.is_mesh() {
                if geom.attributes.find(ATTR_STD_POSITION).is_some_and(Attribute::has_motion) {
                    flag |= SD_OBJECT_HAS_VERTEX_MOTION;
                } else if geom.attributes.find(ATTR_STD_CORNER_NORMAL).is_some() {
                    flag |= SD_OBJECT_HAS_CORNER_NORMALS;
                }
            }

            match need_motion {
                MotionType::MOTION_NONE => {}
                MotionType::MOTION_PASS | MotionType::MOTION_PASS_INTERACTIVE => {
                    /* Compute motion transforms. */
                    let (mut tfm_pre, mut tfm_post) = if ob.use_motion() {
                        (ob.motion[0], ob.motion[ob.motion.len() - 1])
                    } else {
                        (*tfm, *tfm)
                    };

                    /* Motion transformations, is world/object space depending if mesh
                     * comes with deformed position in object space, or if we transform
                     * the shading point in world space. */
                    if flag & SD_OBJECT_HAS_VERTEX_MOTION == 0 {
                        if ob.use_motion() {
                            tfm_pre = tfm_pre * kobject.itfm;
                            tfm_post = tfm_post * kobject.itfm;
                        } else {
                            /* Use identity to avoid numerical inaccuracy of tfm * transform_inverse(tfm). */
                            tfm_pre = transform_identity();
                            tfm_post = transform_identity();
                        }
                    }

                    object_motion_pass.extend([tfm_pre, tfm_post]);
                }
                MotionType::MOTION_BLUR => {
                    /* Set object offsets into global object motion array. */
                    let motion_offset = object_motion.len();
                    object_motion.resize(motion_offset + ob.motion.len(), DecomposedTransform::default());
                    if ob.use_motion() {
                        kobject.motion_offset = motion_offset as u32;

                        /* Decompose transforms for interpolation. */
                        transform_motion_decompose(&mut object_motion[motion_offset..], &ob.motion);

                        flag |= SD_OBJECT_MOTION;
                        have_motion = true;
                    }
                }
            }

            /* Object shadow caustics flag */
            if ob.is_caustics_caster {
                flag |= SD_OBJECT_CAUSTICS_CASTER;
            }
            if ob.is_caustics_receiver {
                flag |= SD_OBJECT_CAUSTICS_RECEIVER;
            }

            /* Object flag. */
            if ob.use_holdout {
                flag |= SD_OBJECT_HOLDOUT_MASK;
            }
            *object_flag = flag;
        }

        dscene.object_motion_pass.steal_data(object_motion_pass);
        dscene.object_motion.steal_data(object_motion);

        dscene.data.bvh.have_motion = have_motion as i32;
        dscene.data.bvh.have_curves = false as i32;
        dscene.data.bvh.have_points = false as i32;
        dscene.data.bvh.have_volumes = false as i32;

        dscene.objects.clear_modified();
        dscene.object_motion_pass.clear_modified();
        dscene.object_motion.clear_modified();
    }

    pub fn device_update_prim_offsets(scene: &mut Scene) {
        let object_prim_offset = scene.dscene.object_prim_offset.alloc(scene.objects.len());
        for (ob, prim_offset) in scene.objects.iter().zip(object_prim_offset) {
            *prim_offset = scene.geometry[ob.geometry_id()].prim_offset as u32;
        }
        scene.dscene.object_prim_offset.clear_modified();
    }

    pub fn device_update(scene: &mut Scene) {
        if !scene.object_manager.need_update() {
            return;
        }

        let update_flags = scene.object_manager.update_flags;
        let dscene = &mut scene.dscene;
        if update_flags & (Self::OBJECT_ADDED | Self::OBJECT_REMOVED) != 0 {
            dscene.objects.tag_realloc();
            dscene.object_motion_pass.tag_realloc();
            dscene.object_motion.tag_realloc();
            dscene.object_flag.tag_realloc();
            dscene.volume_step_size.tag_realloc();

            /* The object indices might change, or a new object uses geometry that was there before. */
            scene.volume_manager.tag_update();
        }

        dscene.objects.free_if_need_realloc(false);
        dscene.object_motion_pass.free_if_need_realloc(false);
        dscene.object_motion.free_if_need_realloc(false);
        dscene.object_flag.free_if_need_realloc(false);
        dscene.object_prim_offset.free_if_need_realloc(false);

        if scene.objects.is_empty() {
            dscene.data.bvh.have_motion = false as i32;
            return;
        }

        /* Assign object IDs. */
        for (index, object) in scene.objects.iter_mut().enumerate() {
            object.index = index;

            /* Update world object index. */
            if scene.geometry[object.geometry_id()].geometry_type == GeometryType::BACKGROUND_LIGHT {
                dscene.data.background.object_index = index as i32;
            }
        }

        /* set object transform matrices, before applying static transforms */
        Self::device_update_transforms(scene);

        for object in scene.objects.iter_mut() {
            object.clear_modified();
        }
    }

    pub fn device_update_flags(scene: &mut Scene, bounds_valid: bool) {
        let manager = &mut scene.object_manager;
        if !manager.need_update() && !manager.need_flags_update {
            return;
        }

        if bounds_valid {
            /* Object flags and calculations related to volume depend on proper bounds calculated, which
             * might not be available yet when object flags are updated for displacement or hair
             * transparency calculation. In this case do not clear the need_flags_update, so that these
             * values which depend on bounds are re-calculated when the device_update process comes back
             * here from the "Updating Objects Flags" stage. */
            manager.update_flags = Self::UPDATE_NONE;
            manager.need_flags_update = false;
        }

        if scene.objects.is_empty() {
            return;
        }

        /* Object info flag. */
        let object_flag = &mut scene.dscene.object_flag;

        /* Object volume intersection. */
        let volume_objects: Vec<(usize, BoundBox)> = scene
            .objects
            .iter()
            .filter(|object| scene.geometry[object.geometry_id()].has_volume)
            .map(|object| (object.index, object.bounds))
            .collect();

        let displaced = |geometry: &GeometryNode| geometry.is_mesh() && geometry.has_true_displacement(&scene.shaders);
        let guessed = !volume_objects.is_empty() && scene.geometry.iter().any(displaced);

        for object in scene.objects.iter_mut() {
            let geometry = &scene.geometry[object.geometry_id()];
            let flag = &mut object_flag[object.index];
            let mut set = |bits: u32, on: bool| if on { *flag |= bits } else { *flag &= !bits };

            set(SD_OBJECT_HAS_VOLUME, geometry.has_volume);
            set(SD_OBJECT_HAS_VOLUME_ATTRIBUTES, geometry.has_volume && geometry.has_voxel_attributes());
            set(SD_OBJECT_SHADOW_CATCHER, object.is_shadow_catcher);

            /* Corner normals might get removed by subdivision and displacement. */
            set(SD_OBJECT_HAS_CORNER_NORMALS, geometry.attributes.find(ATTR_STD_CORNER_NORMAL).is_some());

            if bounds_valid {
                object.intersects_volume = volume_objects
                    .iter()
                    .any(|(index, bounds)| *index != object.index && object.bounds.intersects(bounds));
                /* The original only ever sets this flag. Here it goes when the volume goes, but the guess for
                 * displacement below stays, as in the original. */
                set(SD_OBJECT_INTERSECTS_VOLUME, object.intersects_volume || guessed);
            } else if !volume_objects.is_empty() {
                /* Not really valid, but can't make more reliable in the case
                 * of bounds not being up to date. */
                set(SD_OBJECT_INTERSECTS_VOLUME, true);
            }
        }

        /* Copy object flag. */
        object_flag.clear_modified();
    }

    pub fn device_update_geom_offsets(scene: &mut Scene) {
        let attributes_map = &scene.dscene.attributes_map;
        for (object, kobject) in scene.objects.iter().zip(scene.dscene.objects.iter_mut()) {
            let geom = &scene.geometry[object.geometry_id()];

            /* An object attribute map cannot have a zero offset because mesh maps come first. */
            let mut attr_map_offset = object.attr_map_offset;
            if attr_map_offset == 0 {
                attr_map_offset = geom.attr_map_offset;
            }
            kobject.attribute_map_offset = attr_map_offset as u32;

            /* Cached attribute offsets for quick lookup. */
            let mut position_offset = ATTR_STD_NOT_FOUND;
            if geom.is_mesh() || geom.is_volume() {
                let find = |std: AttributeStandard| {
                    find_attribute_in(attributes_map, attr_map_offset as u32, PRIMITIVE_TRIANGLE, std as u64).offset
                };
                position_offset = find(ATTR_STD_POSITION);
                let mut normal_offset = find(ATTR_STD_CORNER_NORMAL);
                if normal_offset == ATTR_STD_NOT_FOUND {
                    normal_offset = find(ATTR_STD_VERTEX_NORMAL);
                }
                kobject.mesh_volume_mut().normal_offset = normal_offset;
            }
            kobject.position_offset = position_offset;
            kobject.numverts = object_num_motion_verts(geom);
        }
    }

    pub fn apply_static_transforms(scene: &mut Scene) {
        /* todo: normals and displacement should be done before applying transform! */
        /* todo: create objects/geometry in right order! */

        /* counter geometry users */
        let mut geometry_users: HashMap<GeometryId, usize> = HashMap::new();
        for object in scene.objects.iter() {
            *geometry_users.entry(object.geometry_id()).or_default() += 1;
        }

        let need_motion = scene.need_motion();
        let motion_blur = need_motion == MotionType::MOTION_BLUR;
        let apply_to_motion =
            need_motion != MotionType::MOTION_PASS && need_motion != MotionType::MOTION_PASS_INTERACTIVE;

        /* apply transforms for objects with single user geometry */
        for (object, object_flag) in scene.objects.iter_mut().zip(scene.dscene.object_flag.iter_mut()) {
            /* Annoying feedback loop here: we can't use is_instanced() because
             * it'll use uninitialized transform_applied flag.
             *
             * Could be solved by moving reference counter to Geometry.
             */
            let id = object.geometry_id();
            let geom = &scene.geometry[id];
            let apply =
                geometry_users[&id] == 1 && !geom.has_surface_bssrdf && !geom.has_true_displacement(&scene.shaders);

            if apply && !(motion_blur && object.use_motion()) {
                if !geom.transform_applied {
                    object.apply_transform(&mut scene.geometry, apply_to_motion);
                    scene.geometry[id].transform_applied = true;
                }

                *object_flag |= SD_OBJECT_TRANSFORM_APPLIED;
            }
        }
    }

    pub fn tag_update(scene: &mut Scene, flag: u32) {
        scene.object_manager.update_flags |= flag;

        /* avoid infinite loops if the geometry manager tagged us for an update */
        if flag & Self::GEOMETRY_MANAGER == 0 {
            let mut geometry_flag = GeometryManager::OBJECT_MANAGER;

            /* Also notify in case added or removed objects were instances, as no Geometry might have been
             * added or removed, but the BVH still needs to updated. */
            if flag & (Self::OBJECT_ADDED | Self::OBJECT_REMOVED) != 0 {
                geometry_flag |= GeometryManager::GEOMETRY_ADDED | GeometryManager::GEOMETRY_REMOVED;
            }

            if flag & Self::TRANSFORM_MODIFIED != 0 {
                geometry_flag |= GeometryManager::TRANSFORM_MODIFIED;
            }

            if flag & Self::MOTION_BLUR_MODIFIED != 0 {
                /* The boxes of the tree hold all places of a moving object, and motion needs attributes. (The original relies
                 * on the program that changes the scene.) */
                geometry_flag |= GeometryManager::TRANSFORM_MODIFIED | GeometryManager::MOTION_PASS_NEEDED;
            }

            if flag & Self::VISIBILITY_MODIFIED != 0 {
                geometry_flag |= GeometryManager::VISIBILITY_MODIFIED;
            }

            GeometryManager::tag_update(scene, geometry_flag);
        }

        scene.light_manager.tag_update(LightManager::OBJECT_MANAGER);

        /* Integrator's shadow catcher settings depends on object visibility settings. */
        if flag & (Self::OBJECT_ADDED | Self::OBJECT_REMOVED | Self::OBJECT_MODIFIED) != 0 {
            Integrator::tag_update(scene, Integrator::OBJECT_MANAGER);
        }

        if flag & (Self::OBJECT_ADDED | Self::OBJECT_REMOVED) != 0 {
            /* Camera inside volume detection depends on the objects in the scene. */
            scene.camera.need_flags_update = true;
        }
    }

    pub fn need_update(&self) -> bool {
        self.update_flags != Self::UPDATE_NONE
    }

    /// Objects have come or gone.
    pub fn has_other_objects(&self) -> bool {
        self.update_flags & (Self::OBJECT_ADDED | Self::OBJECT_REMOVED) != 0
    }

    pub fn get_cryptomatte_objects(scene: &Scene) -> String {
        cryptomatte_manifest(scene.objects.iter().map(|object| object.name()))
    }

    pub fn get_cryptomatte_assets(scene: &Scene) -> String {
        cryptomatte_manifest(scene.objects.iter().map(|object| &object.asset_name))
    }
}

fn cryptomatte_manifest<'a>(names: impl Iterator<Item = &'a UString>) -> String {
    let mut manifest = String::from("{");
    let mut known = HashSet::new();
    for name in names {
        if known.insert(name) {
            let hash_name = util_murmur_hash3(name.as_bytes(), 0);
            let _ = write!(manifest, "\"{name}\":\"{hash_name:08x}\",");
        }
    }
    /* The last comma, or the only bracket. */
    manifest.pop();
    manifest.push('}');
    manifest
}
