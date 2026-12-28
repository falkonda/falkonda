/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/geometry.h`, `scene/geometry.cpp` and `scene/geometry_bvh.cpp`.
//!
//! The original writes only those arrays again whose contents changed. Here there are three cases: a geometry changed, came
//! or went, or a shader wants other attributes (all arrays of geometry are written again); only objects moved (the tree of
//! the scene is built again); nothing of this (nothing is done).

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use render_kernel::types::*;
use render_math::*;

use super::attribute::*;
use super::light::*;
use super::mesh::Mesh;
use super::node_list::{NodeClass, NodeId, NodeList};
use super::object::ObjectManager;
use super::pass::Pass;
use super::scene::{MotionType, Scene, SceneError};
use super::shader::{DISPLACE_BUMP, Shader};
use crate::bvh::{BVH2, BVHGeometry, BVHObject, BVHParams, PackedBVH};
use crate::graph::{Node, NodeType, node_define};
use crate::util::task::{parallel_for_rows, parallel_map};

node_define! {
    /// Geometry
    ///
    /// Base class for geometric types like Mesh.
    pub struct Geometry: "geometry_base" {
        SOCKET_UINT(motion_steps, "Motion Steps", 0);
        SOCKET_BOOLEAN(use_motion_blur, "Use Motion Blur", false);
        SOCKET_NODE_ARRAY(used_shaders: NodeId<Shader>, "Shaders");
    }
    fields {
        geometry_type: GeometryType = GeometryType::MESH,

        /// Attributes
        attributes: AttributeSet = AttributeSet::new(GeometryType::MESH, ATTR_PRIM_GEOMETRY),

        /* Transform */
        bounds: BoundBox = BoundBox::empty(),
        transform_applied: bool = false,
        transform_negative_scaled: bool = false,
        transform_normal: Transform = transform_identity(),

        /// The tree of an instanced geometry.
        bvh: Option<Arc<PackedBVH>> = None,
        attr_map_offset: usize = 0,
        prim_offset: usize = 0,

        /* Shader Properties */
        /// Set in the device_update_flags().
        has_volume: bool = false,
        /// Set in the device_update_flags().
        has_surface_bssrdf: bool = false,

        /* Update Flags */
        need_update_rebuild: bool = false,
        /// The sockets are tagged because of a shader, the points and triangles are as before. Only valid during update. (Not
        /// in the original, which builds the tree again.)
        only_shaders_changed: bool = false,
        need_update_bvh_for_offset: bool = false,

        /// Place in the list of all geometry (only valid during update).
        index: usize = 0,
    }
}

impl Geometry {
    /// A base for the given kind.
    pub fn new(geometry_type: GeometryType, node_type: &'static NodeType) -> Self {
        let mut geometry = Geometry {
            geometry_type,
            attributes: AttributeSet::new(geometry_type, ATTR_PRIM_GEOMETRY),
            ..Default::default()
        };
        geometry.node = crate::graph::NodeBase::new(node_type);
        geometry
    }

    pub fn clear(&mut self, preserve_shaders: bool) {
        if !preserve_shaders {
            self.used_shaders.clear();
        }

        self.transform_applied = false;
        self.transform_negative_scaled = false;
        self.transform_normal = transform_identity();
        self.tag_modified();
    }

    pub fn position_is_modified(&self) -> bool {
        self.attributes.find(ATTR_STD_POSITION).is_some_and(|attr| attr.modified)
    }

    /// Convert between normalized -1..1 motion time and index in the motion steps.
    pub fn motion_time(&self, step: u32) -> f32 {
        if self.motion_steps > 1 { 2.0 * step as f32 / (self.motion_steps - 1) as f32 - 1.0 } else { 0.0 }
    }

    pub fn motion_step(&self, time: f32) -> Option<usize> {
        if self.motion_steps > 1 {
            let mut attr_step = 0;

            for step in 0..self.motion_steps {
                let step_time = self.motion_time(step);
                if step_time == time {
                    return Some(attr_step);
                }

                /* Center step is stored in a separate attribute. */
                if step != self.motion_steps / 2 {
                    attr_step += 1;
                }
            }
        }
        None
    }

    /// Test if the geometry should be treated as instanced. Then it gets a tree of its own.
    pub fn is_instanced(&self) -> bool {
        /* Currently we treat subsurface objects as instanced.
         *
         * While it might be not very optimal for ray traversal, it avoids having
         * duplicated BVH in the memory, saving quite some space.
         */
        !self.transform_applied || self.has_surface_bssrdf
    }

    pub fn has_true_displacement(&self, shaders: &NodeList<Shader>) -> bool {
        self.used_shaders.iter().any(|shader| {
            let shader = &shaders[*shader];
            shader.has_displacement && shader.displacement_method != DISPLACE_BUMP
        })
    }

    pub fn has_motion_blur(&self) -> bool {
        self.use_motion_blur && self.attributes.find(ATTR_STD_POSITION).is_some_and(Attribute::has_motion)
    }

    pub fn has_voxel_attributes(&self) -> bool {
        self.attributes.attributes.iter().any(|attr| attr.element & ATTR_ELEMENT_VOXEL != 0)
    }

    pub fn needed_attributes(&self, shaders: &NodeList<Shader>) -> AttributeRequestSet {
        let mut result = AttributeRequestSet::new();
        for shader in &self.used_shaders {
            result.add_set(&shaders[*shader].attributes);
        }
        result
    }

    pub fn is_mesh(&self) -> bool {
        self.geometry_type == GeometryType::MESH
    }

    pub fn is_volume(&self) -> bool {
        self.geometry_type == GeometryType::VOLUME
    }

    pub fn is_light(&self) -> bool {
        !self.is_mesh() && !self.is_volume()
    }
}

/// What the scene asks of the geometry besides its own shaders: decides which attributes are needed.
#[derive(Clone, Copy)]
pub struct AttributeNeeds<'a> {
    pub shaders: &'a NodeList<Shader>,
    pub uv_pass: bool,
    pub motion: bool,
}

impl AttributeNeeds<'_> {
    /// `Scene::need_global_attribute`
    pub fn need_global_attribute(&self, std: AttributeStandard) -> bool {
        match std {
            ATTR_STD_UV => self.uv_pass,
            ATTR_STD_VOLUME_VELOCITY
            | ATTR_STD_VOLUME_VELOCITY_X
            | ATTR_STD_VOLUME_VELOCITY_Y
            | ATTR_STD_VOLUME_VELOCITY_Z => self.motion,
            _ => false,
        }
    }

    /// `Scene::need_global_attributes`
    pub fn need_global_attributes(&self, attributes: &mut AttributeRequestSet) {
        for std in ATTR_STD_NONE..ATTR_STD_NUM {
            if self.need_global_attribute(std) {
                attributes.add(std);
            }
        }

        for shader in self.shaders.iter() {
            attributes.add_set(&shader.global_attributes);
        }
    }

    /// `Geometry::need_attribute(scene, std)`
    pub fn need_attribute(&self, geometry: &Geometry, std: AttributeStandard) -> bool {
        std != ATTR_STD_NONE
            && (self.need_global_attribute(std)
                || geometry.used_shaders.iter().any(|shader| self.shaders[*shader].attributes.find(std)))
    }

    /// `Geometry::need_attribute(scene, name)`
    pub fn need_attribute_name(&self, geometry: &Geometry, name: &str) -> bool {
        !name.is_empty()
            && (self.shaders.iter().any(|shader| shader.global_attributes.find_name(name))
                || geometry.used_shaders.iter().any(|shader| self.shaders[*shader].attributes.find_name(name)))
    }
}

/// Any geometry of the scene. In place of the classes derived from `Geometry`.
#[derive(Clone)]
pub enum GeometryNode {
    Mesh(Mesh),
    PointLight(PointLight),
    SpotLight(SpotLight),
    AreaLight(AreaLight),
    SunLight(SunLight),
    BackgroundLight(BackgroundLight),
}

pub type GeometryId = NodeId<GeometryNode>;

impl NodeClass for GeometryNode {
    fn class() -> &'static NodeType {
        Geometry::get_node_type()
    }
}

impl Deref for GeometryNode {
    type Target = Geometry;
    fn deref(&self) -> &Geometry {
        match self {
            GeometryNode::Mesh(mesh) => &mesh.geometry,
            GeometryNode::PointLight(light) => &light.light.geometry,
            GeometryNode::SpotLight(light) => &light.point.light.geometry,
            GeometryNode::AreaLight(light) => &light.light.geometry,
            GeometryNode::SunLight(light) => &light.light.geometry,
            GeometryNode::BackgroundLight(light) => &light.light.geometry,
        }
    }
}

impl DerefMut for GeometryNode {
    fn deref_mut(&mut self) -> &mut Geometry {
        match self {
            GeometryNode::Mesh(mesh) => &mut mesh.geometry,
            GeometryNode::PointLight(light) => &mut light.light.geometry,
            GeometryNode::SpotLight(light) => &mut light.point.light.geometry,
            GeometryNode::AreaLight(light) => &mut light.light.geometry,
            GeometryNode::SunLight(light) => &mut light.light.geometry,
            GeometryNode::BackgroundLight(light) => &mut light.light.geometry,
        }
    }
}

macro_rules! geometry_node_from {
    ($($class:ident)*) => {$(
        impl From<$class> for GeometryNode {
            fn from(node: $class) -> Self {
                GeometryNode::$class(node)
            }
        }
    )*};
}
geometry_node_from! { Mesh PointLight SpotLight AreaLight SunLight BackgroundLight }

impl GeometryNode {
    /// The node with all its sockets.
    pub fn node(&self) -> &dyn Node {
        match self {
            GeometryNode::Mesh(node) => node,
            GeometryNode::PointLight(node) => node,
            GeometryNode::SpotLight(node) => node,
            GeometryNode::AreaLight(node) => node,
            GeometryNode::SunLight(node) => node,
            GeometryNode::BackgroundLight(node) => node,
        }
    }

    pub fn node_mut(&mut self) -> &mut dyn Node {
        match self {
            GeometryNode::Mesh(node) => node,
            GeometryNode::PointLight(node) => node,
            GeometryNode::SpotLight(node) => node,
            GeometryNode::AreaLight(node) => node,
            GeometryNode::SunLight(node) => node,
            GeometryNode::BackgroundLight(node) => node,
        }
    }

    pub fn as_mesh(&self) -> Option<&Mesh> {
        match self {
            GeometryNode::Mesh(mesh) => Some(mesh),
            _ => None,
        }
    }

    pub fn as_mesh_mut(&mut self) -> Option<&mut Mesh> {
        match self {
            GeometryNode::Mesh(mesh) => Some(mesh),
            _ => None,
        }
    }

    pub fn as_light(&self) -> Option<&Light> {
        match self {
            GeometryNode::Mesh(_) => None,
            GeometryNode::PointLight(light) => Some(&light.light),
            GeometryNode::SpotLight(light) => Some(&light.point.light),
            GeometryNode::AreaLight(light) => Some(&light.light),
            GeometryNode::SunLight(light) => Some(&light.light),
            GeometryNode::BackgroundLight(light) => Some(&light.light),
        }
    }

    pub fn as_light_mut(&mut self) -> Option<&mut Light> {
        match self {
            GeometryNode::Mesh(_) => None,
            GeometryNode::PointLight(light) => Some(&mut light.light),
            GeometryNode::SpotLight(light) => Some(&mut light.point.light),
            GeometryNode::AreaLight(light) => Some(&mut light.light),
            GeometryNode::SunLight(light) => Some(&mut light.light),
            GeometryNode::BackgroundLight(light) => Some(&mut light.light),
        }
    }

    pub fn primitive_type(&self) -> PrimitiveType {
        match self {
            GeometryNode::Mesh(mesh) => mesh.primitive_type(),
            _ => PRIMITIVE_LAMP,
        }
    }

    pub fn element_sizes(&self) -> ElementSizes {
        match self {
            GeometryNode::Mesh(mesh) => mesh.element_sizes(),
            _ => ElementSizes { motion_steps: self.motion_steps, ..Default::default() },
        }
    }

    fn compute_bounds(&mut self) {
        /* Lights have none yet. */
        if let GeometryNode::Mesh(mesh) = self {
            mesh.compute_bounds();
        }
    }
}

/// The parts of a geometry that the tree is made of.
struct GeometryForBVH<'a> {
    geometry: &'a GeometryNode,
    triangles: &'a [[i32; 3]],
    position: Vec<&'a [PackedFloat3]>,
}

impl<'a> GeometryForBVH<'a> {
    fn new(geometry: &'a GeometryNode) -> Self {
        let mesh = geometry.as_mesh();
        let position = geometry.attributes.find(ATTR_STD_POSITION).filter(|_| mesh.is_some());
        GeometryForBVH {
            geometry,
            triangles: mesh.map_or(&[], Mesh::get_triangles_v),
            position: position.map_or(Vec::new(), |attr| {
                (0..attr.num_motion_steps()).map(|step| attr.data::<PackedFloat3>(step)).collect()
            }),
        }
    }

    fn get(&'a self) -> BVHGeometry<'a> {
        BVHGeometry {
            triangles: self.triangles,
            position: &self.position,
            use_motion_blur: self.geometry.use_motion_blur,
            motion_steps: self.geometry.motion_steps as usize,
            prim_offset: self.geometry.prim_offset as i32,
            is_instanced: self.geometry.is_instanced(),
            bvh: self.geometry.bvh.as_deref(),
        }
    }
}

/// Geometry Manager
#[derive(Clone, Debug)]
pub struct GeometryManager {
    update_flags: u32,
    /// All arrays of geometry have to be written again. Decided in `device_update_preprocess`.
    rebuild: bool,
    /// The scene has a tree that fits its geometry.
    has_scene_bvh: bool,
    pub need_flags_update: bool,
}

impl Default for GeometryManager {
    fn default() -> Self {
        GeometryManager {
            update_flags: Self::UPDATE_ALL,
            rebuild: true,
            has_scene_bvh: false,
            need_flags_update: true,
        }
    }
}

impl GeometryManager {
    pub const UV_PASS_NEEDED: u32 = 1 << 0;
    pub const MOTION_PASS_NEEDED: u32 = 1 << 1;
    pub const GEOMETRY_MODIFIED: u32 = 1 << 2;
    pub const OBJECT_MANAGER: u32 = 1 << 3;
    pub const GEOMETRY_ADDED: u32 = 1 << 4;
    pub const GEOMETRY_REMOVED: u32 = 1 << 5;
    pub const SHADER_ATTRIBUTE_MODIFIED: u32 = 1 << 8;
    pub const SHADER_DISPLACEMENT_MODIFIED: u32 = 1 << 9;
    pub const TRANSFORM_MODIFIED: u32 = 1 << 10;
    pub const VISIBILITY_MODIFIED: u32 = 1 << 11;
    /// tag everything in the manager for an update
    pub const UPDATE_ALL: u32 = !0;
    pub const UPDATE_NONE: u32 = 0;

    pub fn tag_update(scene: &mut Scene, flag: u32) {
        scene.geometry_manager.update_flags |= flag;

        /* do not tag the object manager for an update if it is the one who tagged us */
        if flag & Self::OBJECT_MANAGER == 0 {
            ObjectManager::tag_update(scene, ObjectManager::GEOMETRY_MANAGER);
        }
    }

    pub fn need_update(&self) -> bool {
        self.update_flags != Self::UPDATE_NONE
    }

    pub fn device_update_preprocess(scene: &mut Scene) {
        let manager = &scene.geometry_manager;
        if !manager.need_update() && !manager.need_flags_update {
            return;
        }

        const REBUILD: u32 = GeometryManager::GEOMETRY_ADDED
            | GeometryManager::GEOMETRY_REMOVED
            | GeometryManager::UV_PASS_NEEDED
            | GeometryManager::MOTION_PASS_NEEDED
            | GeometryManager::SHADER_ATTRIBUTE_MODIFIED
            | GeometryManager::SHADER_DISPLACEMENT_MODIFIED;
        let mut rebuild = manager.rebuild || manager.update_flags & REBUILD != 0;

        /* Update flags. */
        for (id, geom) in scene.geometry.iter_ids_mut() {
            let prev_has_volume = geom.has_volume;
            geom.has_volume = false;
            geom.only_shaders_changed = false;
            /* Is or was: then the points change. */
            let displaced = geom.has_true_displacement(&scene.shaders)
                || geom.as_mesh().is_some_and(|mesh| mesh.is_displaced());

            for i in 0..geom.used_shaders.len() {
                let shader = &scene.shaders[geom.used_shaders[i]];
                geom.has_volume |= shader.has_volume;
                geom.has_surface_bssrdf |= shader.has_surface_bssrdf;

                rebuild |= shader.need_update_uvs || shader.need_update_attribute;

                if shader.need_update_attribute && geom.is_mesh() {
                    /* The mesh may need generated coordinates or tangents now. (In the original the program that changes the scene
                     * has to give the mesh again.) */
                    let same_tree = geom.only_shaders_changed || !Self::bvh_is_modified(geom);
                    geom.tag_modified();
                    geom.only_shaders_changed = same_tree;
                }

                if shader.need_update_displacement && geom.is_mesh() {
                    /* tag displacement related sockets as modified */
                    let same_tree = !displaced && (geom.only_shaders_changed || !Self::bvh_is_modified(geom));
                    geom.tag_modified();
                    geom.only_shaders_changed = same_tree;
                }
            }

            if geom.has_volume && geom.is_modified() || geom.has_volume != prev_has_volume {
                scene.volume_manager.tag_update_geometry(id, &scene.objects);
            }

            if geom.has_volume != prev_has_volume {
                /* Camera inside volume detection depends on which geometry has volumes. */
                scene.camera.need_flags_update = true;
            }

            rebuild |= !geom.is_light() && (geom.is_modified() || geom.need_update_rebuild);
        }

        /* Attributes of objects are stored together with those of geometry. */
        rebuild |= scene.objects.iter().any(|object| object.is_modified() && !object.attributes.is_empty());

        /* tag the device arrays for reallocation */
        if rebuild {
            let dscene = &mut scene.dscene;
            dscene.bvh_nodes.tag_realloc();
            dscene.bvh_leaf_nodes.tag_realloc();
            dscene.object_node.tag_realloc();
            dscene.prim_type.tag_realloc();
            dscene.prim_visibility.tag_realloc();
            dscene.prim_index.tag_realloc();
            dscene.prim_object.tag_realloc();
            dscene.prim_time.tag_realloc();

            dscene.tri_vindex.tag_realloc();
            dscene.tri_shader.tag_realloc();
            dscene.tri_verts.tag_realloc();

            dscene.attributes_map.tag_realloc();
            dscene.attributes_float.tag_realloc();
            dscene.attributes_float2.tag_realloc();
            dscene.attributes_float3.tag_realloc();
            dscene.attributes_float4.tag_realloc();
            dscene.attributes_uchar4.tag_realloc();
            dscene.attributes_normal.tag_realloc();
        }

        scene.geometry_manager.rebuild = rebuild;
        scene.geometry_manager.has_scene_bvh &= !rebuild;
        scene.geometry_manager.need_flags_update = false;
    }

    fn geom_calc_offset(scene: &mut Scene) {
        let mut tri_size = 0;
        for geom in scene.geometry.iter_mut() {
            if let GeometryNode::Mesh(mesh) = geom {
                let prim_offset_changed = mesh.geometry.prim_offset != tri_size;
                mesh.geometry.prim_offset = tri_size;
                tri_size += mesh.num_triangles();
                mesh.geometry.need_update_bvh_for_offset |= prim_offset_changed;
            }
        }
    }

    pub fn device_update(scene: &mut Scene) -> Result<(), SceneError> {
        if !scene.geometry_manager.need_update() {
            return Ok(());
        }

        let motion = scene.need_motion();
        let mut true_displacement_used = false;
        {
            let needs = AttributeNeeds {
                shaders: &scene.shaders,
                uv_pass: Pass::contains(&scene.passes, PASS_UV),
                motion: motion != MotionType::MOTION_NONE,
            };

            let mut meshes: Vec<&mut Mesh> = scene
                .geometry
                .iter_mut()
                .filter_map(|geom| geom.as_mesh_mut())
                .filter(|mesh| mesh.is_modified())
                .collect();
            for mesh in &mut meshes {
                /* Displacement begins with the points that were given, not with those it has moved already. */
                mesh.restore_undisplaced();
                if mesh.smooth_is_modified() || mesh.triangles_is_modified() || mesh.geometry.has_true_displacement(&scene.shaders) {
                    mesh.remove_own_tangents();
                }
                mesh.check(&scene.shaders)?;
                /* Test if we need displacement. */
                true_displacement_used |= mesh.geometry.has_true_displacement(&scene.shaders);
            }

            parallel_for_rows(&mut meshes, 1, 1, |_, mesh| {
                let mesh = &mut *mesh[0];
                mesh.add_vertex_normals();

                /* Apply generated attribute if needed or remove if not needed */
                mesh.update_generated(&needs);

                /* Apply tangents for generated and UVs (if any need them) or remove if not needed */
                mesh.update_tangents(&needs, true);
                if !mesh.geometry.has_true_displacement(needs.shaders) {
                    mesh.update_tangents(&needs, false);
                }
            });
        }

        /* Update images needed for true displacement. */
        if true_displacement_used {
            Self::device_update_displacement_images(scene)?;
            ObjectManager::device_update_flags(scene, false);
        }

        /* Device update. */
        Self::device_free(scene, false);
        Self::geom_calc_offset(scene);
        if true_displacement_used {
            Self::device_update_mesh(scene);
        }

        /* Apply transforms, to prepare for static BVH building. */
        if scene.params.bvh_static {
            ObjectManager::apply_static_transforms(scene);
        }

        /* Update displacement. */
        if true_displacement_used {
            /* Attributes must be there before displacement, which runs shader evaluation. */
            Self::device_update_attributes(scene)?;

            let mut displacement_done = false;
            for id in scene.geometry.ids() {
                if scene.geometry[id].is_modified() && scene.geometry[id].is_mesh() && Self::displace(scene, id)? {
                    displacement_done = true;
                    scene.geometry_manager.need_flags_update = true;
                }
            }
            if displacement_done {
                Self::device_free(scene, false);
            }
        }

        /* Update the BVH even when there is no geometry so the kernel's BVH data is still valid,
         * especially when removing all of the objects during interactive renders.
         * Also update the BVH if the transformations change, we cannot rely on tagging the Geometry
         * as modified in this case, as we may accumulate displacement if the vertices do not also
         * change. */
        let manager = &scene.geometry_manager;
        let mut need_update_scene_bvh = !manager.has_scene_bvh
            || manager.update_flags & (Self::TRANSFORM_MODIFIED | Self::VISIBILITY_MODIFIED) != 0;
        need_update_scene_bvh |= Self::compute_bvh(scene)?;

        for shader in scene.shaders.iter_mut() {
            shader.need_update_uvs = false;
            shader.need_update_attribute = false;
            shader.need_update_displacement = false;
            shader.need_update_shadow_transparency = false;
            shader.shadow_transparency_needs_realloc = false;
        }

        let motion_blur = motion == MotionType::MOTION_BLUR;

        /* Update objects. */
        for object in scene.objects.iter_mut() {
            object.compute_bounds(&scene.geometry, motion_blur);
        }
        /* The camera may be in the box of a volume now, or no longer. (Not in the original.) */
        scene.camera.need_flags_update = true;

        if need_update_scene_bvh {
            Self::device_update_bvh(scene)?;
        }

        /* Always set BVH layout again after displacement where it was set to none,
         * to avoid ray-tracing at that stage. */
        scene.dscene.data.bvh.bvh_layout = BVH_LAYOUT_BVH2;

        if scene.geometry_manager.rebuild {
            Self::device_update_attributes(scene)?;
            Self::device_update_mesh(scene);
        } else {
            /* The objects may have been written again. */
            ObjectManager::device_update_geom_offsets(scene);
        }

        /* unset flags */
        for geom in scene.geometry.iter_mut() {
            geom.clear_modified();
            geom.attributes.clear_modified();
        }

        scene.geometry_manager.update_flags = Self::UPDATE_NONE;
        scene.geometry_manager.rebuild = false;

        let dscene = &mut scene.dscene;
        dscene.bvh_nodes.clear_modified();
        dscene.bvh_leaf_nodes.clear_modified();
        dscene.object_node.clear_modified();
        dscene.prim_type.clear_modified();
        dscene.prim_visibility.clear_modified();
        dscene.prim_index.clear_modified();
        dscene.prim_object.clear_modified();
        dscene.prim_time.clear_modified();
        dscene.tri_shader.clear_modified();
        dscene.tri_vindex.clear_modified();
        dscene.tri_verts.clear_modified();
        dscene.attributes_map.clear_modified();
        dscene.attributes_float.clear_modified();
        dscene.attributes_float2.clear_modified();
        dscene.attributes_float3.clear_modified();
        dscene.attributes_float4.clear_modified();
        dscene.attributes_uchar4.clear_modified();
        dscene.attributes_normal.clear_modified();
        Ok(())
    }

    fn device_update_displacement_images(scene: &mut Scene) -> Result<(), SceneError> {
        let mut images = std::collections::BTreeSet::new();
        for geom in scene.geometry.iter().filter(|geom| geom.is_modified()) {
            for id in &geom.used_shaders {
                let shader = &scene.shaders[*id];
                if shader.has_displacement && shader.displacement_method != DISPLACE_BUMP {
                    for handle in scene.shader_images(*id) {
                        handle.add_to_set(&mut images);
                    }
                }
            }
        }
        scene.image_manager.device_load_images(&mut scene.dscene, &scene.params, &images)
    }

    /// Builds the trees of geometry that needs its own. Says whether there was something to do.
    fn compute_bvh(scene: &mut Scene) -> Result<bool, SceneError> {
        let mut geometry: Vec<&mut GeometryNode> = scene
            .geometry
            .iter_mut()
            .filter(|geom| geom.is_modified() || geom.need_update_bvh_for_offset)
            .collect();
        let params = Self::bvh_params(scene.params.use_bvh_spatial_split, scene.params.num_bvh_time_steps, false);
        let cancel = AtomicBool::new(false);

        let bvhs = {
            parallel_for_rows(&mut geometry, 1, 1, |_, geom| geom[0].compute_bounds());
            /* The tree of a mesh knows its points and triangles only. The original also builds it again when the mesh got
             * other shaders, or another place among the triangles of all meshes. */
            let keeps_bvh: Vec<bool> = geometry.iter().map(|geom| !Self::bvh_is_modified(geom)).collect();
            let geometry: Vec<GeometryForBVH> = geometry.iter().map(|geom| GeometryForBVH::new(geom)).collect();
            parallel_map(geometry.len(), |i| {
                let geom = geometry[i].geometry;
                if keeps_bvh[i] && geom.bvh.is_some() && geom.is_instanced() {
                    return geom.bvh.clone();
                }
                geom.is_instanced().then(|| {
                    let mut bvh = BVH2::new(params.clone());
                    bvh.build(&[geometry[i].get()], &[BVHObject::for_geometry()], &cancel);
                    Arc::new(bvh.pack)
                })
            })
        };

        let any = !geometry.is_empty();
        for (geom, bvh) in geometry.into_iter().zip(bvhs) {
            geom.bvh = bvh;
            geom.need_update_rebuild = false;
            geom.need_update_bvh_for_offset = false;
        }
        Ok(any)
    }

    /// Whether the tree of the geometry does not fit it any more.
    fn bvh_is_modified(geom: &GeometryNode) -> bool {
        let position = geom.attributes.find(ATTR_STD_POSITION);
        if geom.need_update_rebuild || position.is_some_and(|attr| attr.modified) {
            return true;
        }
        !geom.only_shaders_changed
            && (geom.motion_steps_is_modified()
                || geom.use_motion_blur_is_modified()
                || geom.as_mesh().is_none_or(|mesh| mesh.triangles_is_modified()))
    }

    fn bvh_params(use_spatial_split: bool, num_time_steps: i32, top_level: bool) -> BVHParams {
        BVHParams { use_spatial_split, top_level, num_motion_triangle_steps: num_time_steps as usize, ..Default::default() }
    }

    fn device_update_bvh(scene: &mut Scene) -> Result<(), SceneError> {
        for (index, geom) in scene.geometry.iter_mut().enumerate() {
            geom.index = index;
        }
        let geometry: Vec<GeometryForBVH> = scene.geometry.iter().map(GeometryForBVH::new).collect();
        let geometry: Vec<BVHGeometry> = geometry.iter().map(|geom| geom.get()).collect();
        let objects: Vec<BVHObject> = scene
            .objects
            .iter()
            .map(|object| {
                let geom = &scene.geometry[object.geometry_id()];
                BVHObject {
                    geometry: geom.index,
                    bounds: object.bounds,
                    visibility_for_tracing: object.visibility_for_tracing(),
                    is_traceable: object.is_traceable(geom),
                }
            })
            .collect();

        /* bvh build */
        let params = &scene.params;
        let mut bvh = BVH2::new(Self::bvh_params(params.use_bvh_spatial_split, params.num_bvh_time_steps, true));
        bvh.build(&geometry, &objects, &AtomicBool::new(false));
        let pack = bvh.pack;

        let dscene = &mut scene.dscene;
        dscene.bvh_nodes.steal_data(pack.nodes);
        dscene.bvh_leaf_nodes.steal_data(pack.leaf_nodes);
        dscene.object_node.steal_data(pack.object_node.iter().map(|i| *i as u32).collect());
        dscene.prim_type.steal_data(pack.prim_type.iter().map(|i| *i as u32).collect());
        dscene.prim_visibility.steal_data(pack.prim_visibility);
        dscene.prim_index.steal_data(pack.prim_index.iter().map(|i| *i as u32).collect());
        dscene.prim_object.steal_data(pack.prim_object.iter().map(|i| *i as u32).collect());
        dscene.prim_time.steal_data(pack.prim_time);

        dscene.data.bvh.root = pack.root_index;
        dscene.data.bvh.use_bvh_steps = (params.num_bvh_time_steps != 0) as i32;
        /* `curve_subdivisions()` of the scene, whose default is 3, though there are no curves. */
        dscene.data.bvh.curve_subdivisions = 1 << 3;
        scene.geometry_manager.has_scene_bvh = true;
        Ok(())
    }

    fn device_free(scene: &mut Scene, force_free: bool) {
        let dscene = &mut scene.dscene;
        dscene.bvh_nodes.free_if_need_realloc(force_free);
        dscene.bvh_leaf_nodes.free_if_need_realloc(force_free);
        dscene.object_node.free_if_need_realloc(force_free);
        dscene.prim_type.free_if_need_realloc(force_free);
        dscene.prim_visibility.free_if_need_realloc(force_free);
        dscene.prim_index.free_if_need_realloc(force_free);
        dscene.prim_object.free_if_need_realloc(force_free);
        dscene.prim_time.free_if_need_realloc(force_free);
        dscene.tri_shader.free_if_need_realloc(force_free);
        dscene.tri_vindex.free_if_need_realloc(force_free);
        dscene.tri_verts.free_if_need_realloc(force_free);
        dscene.attributes_map.free_if_need_realloc(force_free);
        dscene.attributes_float.free_if_need_realloc(force_free);
        dscene.attributes_float2.free_if_need_realloc(force_free);
        dscene.attributes_float3.free_if_need_realloc(force_free);
        dscene.attributes_float4.free_if_need_realloc(force_free);
        dscene.attributes_uchar4.free_if_need_realloc(force_free);
        dscene.attributes_normal.free_if_need_realloc(force_free);

        /* Signal for shaders like displacement not to do ray tracing. */
        dscene.data.bvh.bvh_layout = BVH_LAYOUT_NONE;
    }

    /// Keeps the positions of this picture as those before, for the motion in the next one.
    pub fn update_interactive_motion(scene: &mut Scene) {
        let mut update = false;
        for geom in scene.geometry.iter_mut() {
            let GeometryNode::Mesh(mesh) = geom else { continue };
            let Some(attr_P) = mesh.geometry.attributes.find_mut(ATTR_STD_POSITION) else { continue };
            if !attr_P.has_motion() {
                continue;
            }
            let bits = |step| -> &[u32] { render_kernel::pod::cast_slice(attr_P.data::<PackedFloat3>(step)) };
            if bits(0) == bits(1) {
                continue;
            }
            mesh.copy_center_to_motion_step(0);
            if let Some(attr_P) = mesh.geometry.attributes.find_mut(ATTR_STD_POSITION) {
                attr_P.modified = true;
            }
            /* The arrays are only written again for geometry that is marked. */
            mesh.geometry.tag_modified();
            update = true;
        }

        if update {
            Self::tag_update(scene, Self::TRANSFORM_MODIFIED);
        }
    }
}

/// `Geometry::tag_update`: to be called after changing a geometry.
pub fn geometry_tag_update(scene: &mut Scene, id: GeometryId, rebuild: bool) {
    let geom = &mut scene.geometry[id];
    if geom.attributes.is_modified() {
        /* Normals, tangents and displacement can depend on them. (The original leaves this to the program that changes them.) */
        geom.tag_modified();
    }
    if rebuild {
        geom.need_update_rebuild = true;
        scene.light_manager.tag_update(LightManager::MESH_NEED_REBUILD);
    } else if geom
        .used_shaders
        .iter()
        .any(|shader| scene.shaders[*shader].emission_sampling != EMISSION_SAMPLING_NONE)
    {
        scene.light_manager.tag_update(LightManager::EMISSIVE_MESH_MODIFIED);
    }

    GeometryManager::tag_update(scene, GeometryManager::GEOMETRY_MODIFIED);
}
