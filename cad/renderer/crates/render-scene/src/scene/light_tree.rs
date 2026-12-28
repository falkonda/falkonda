/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/light_tree.h` and `scene/light_tree.cpp`: the tree of all lights and emissive triangles that tells how
//! likely each of them is chosen.
//!
//! In place of pointers from an emitter to the tree of its mesh there is a number, [`LightTreeEmitter::mesh`], and a list
//! of these trees, [`LightTree::subtrees`].

use std::collections::HashMap;

use render_kernel::types::*;
use render_math::*;

use super::geometry::{GeometryId, GeometryNode};
use super::mesh::Mesh;
use super::object::Object;
use super::scene::Scene;
use super::shader::Shader;
use crate::util::algorithm::{nth_element, sort_unstable_by_less};
use crate::util::task::parallel_map;

const FLT_MIN: f32 = f32::MIN_POSITIVE;

/// Orientation Bounds
///
/// Bounds the normal axis of the lights,
/// along with their emission profiles
#[derive(Clone, Copy, Debug)]
pub struct OrientationBounds {
    /// normal axis of the light
    pub axis: Float3,
    /// angle bounding the normals
    pub theta_o: f32,
    /// angle bounding the light emissions
    pub theta_e: f32,
}

impl OrientationBounds {
    /// If the orientation bound is set to empty, the values are set to minimums
    /// so that merging it with another non-empty orientation bound guarantees that
    /// the return value is equal to non-empty orientation bound.
    pub const fn empty() -> Self {
        OrientationBounds { axis: make_float3(0.0, 0.0, 0.0), theta_o: FLT_MIN, theta_e: FLT_MIN }
    }

    pub fn is_empty(&self) -> bool {
        is_zero(self.axis)
    }

    pub fn calculate_measure(&self) -> f32 {
        if self.is_empty() {
            return 0.0;
        }

        let theta_w = fminf(M_PI_F, self.theta_o + self.theta_e);
        let cos_theta_o = cosf(self.theta_o);
        let sin_theta_o = sinf(self.theta_o);

        M_2PI_F * (1.0 - cos_theta_o)
            + M_PI_2_F
                * (2.0 * theta_w * sin_theta_o - cosf(self.theta_o - 2.0 * theta_w) - 2.0 * self.theta_o * sin_theta_o
                    + cos_theta_o)
    }

    pub fn merge(cone_a: &OrientationBounds, cone_b: &OrientationBounds) -> OrientationBounds {
        if cone_a.is_empty() {
            return *cone_b;
        }
        if cone_b.is_empty() {
            return *cone_a;
        }

        /* Set cone `a` to always have the greater `theta_o`. */
        let (a, b) = if cone_b.theta_o > cone_a.theta_o { (cone_b, cone_a) } else { (cone_a, cone_b) };

        let cos_a_b = dot(a.axis, b.axis);
        let theta_d = safe_acosf(cos_a_b);
        let theta_e = fmaxf(a.theta_e, b.theta_e);

        /* Return axis and `theta_o` of `a` if it already contains `b`. */
        /* This should also be called when `b` is empty. */
        if a.theta_o + 5e-4 >= fminf(M_PI_F, theta_d + b.theta_o) {
            return OrientationBounds { axis: a.axis, theta_o: a.theta_o, theta_e };
        }

        /* Compute new `theta_o` that contains both `a` and `b`. */
        let theta_o = (theta_d + a.theta_o + b.theta_o) * 0.5;

        if theta_o >= M_PI_F {
            return OrientationBounds { axis: a.axis, theta_o: M_PI_F, theta_e };
        }

        /* Slerp between `a` and `b`. */
        let mut new_axis = zero_float3();
        if cos_a_b < -0.9995 {
            /* Opposite direction, any orthogonal vector is fine. */
            let mut unused = zero_float3();
            make_orthonormals(a.axis, &mut new_axis, &mut unused);
        } else {
            let theta_r = theta_o - a.theta_o;
            let ortho = safe_normalize(b.axis - a.axis * cos_a_b);
            new_axis = a.axis * cosf(theta_r) + ortho * sinf(theta_r);
        }

        OrientationBounds { axis: new_axis, theta_o, theta_e }
    }
}

/* --------------------------------------------------------------------
 * Light Tree Construction
 *
 * The light tree construction is based on PBRT's BVH construction.
 */

/// Light Tree uses the bounding box, the orientation bounding cone, and the energy of a cluster to
/// compute the Surface Area Orientation Heuristic (SAOH).
#[derive(Clone, Copy, Debug)]
pub struct LightTreeMeasure {
    pub bbox: BoundBox,
    pub bcone: OrientationBounds,
    pub energy: f32,
}

impl LightTreeMeasure {
    pub const fn empty() -> Self {
        LightTreeMeasure { bbox: BoundBox::empty(), bcone: OrientationBounds::empty(), energy: 0.0 }
    }

    pub fn is_zero(&self) -> bool {
        self.energy == 0.0
    }

    pub fn add(&mut self, measure: &LightTreeMeasure) {
        if !measure.is_zero() {
            self.bbox.grow_box(&measure.bbox);
            self.bcone = OrientationBounds::merge(&self.bcone, &measure.bcone);
            self.energy += measure.energy;
        }
    }

    /// `operator+`
    fn plus(mut self, other: &LightTreeMeasure) -> Self {
        self.add(other);
        self
    }

    /// Taken from Eq. 2 in the paper.
    pub fn calculate(&self) -> f32 {
        if self.is_zero() {
            return 0.0;
        }

        let area = self.bbox.area();
        let area_measure = if area == 0.0 { len(self.bbox.size()) } else { area };
        self.energy * area_measure * self.bcone.calculate_measure()
    }

    /// Returns false, and does nothing, if the transformation does not have uniform scaling.
    pub fn transform(&mut self, tfm: &Transform) -> bool {
        let mut scale_squared = 0.0;
        if transform_uniform_scale(tfm, &mut scale_squared) {
            self.bbox = self.bbox.transformed(tfm);
            self.bcone.axis = transform_direction(tfm, self.bcone.axis) * inversesqrtf(scale_squared);
            self.energy *= scale_squared;
            return true;
        }
        false
    }
}

/// Light Linking.
#[derive(Clone, Copy, Debug)]
pub struct LightTreeLightLink {
    /// Bitmask for membership of primitives in this node.
    pub set_membership: u64,

    /// When all primitives below this node have identical light set membership, this
    /// part of the light tree can be shared between specialized trees.
    pub shareable: bool,
    pub shared_node_index: i32,
}

impl LightTreeLightLink {
    const fn new(set_membership: u64) -> Self {
        LightTreeLightLink { set_membership, shareable: true, shared_node_index: -1 }
    }

    /// `add(uint64_t)`
    fn add_set(&mut self, prim_set_membership: u64) {
        if self.set_membership == 0 {
            self.set_membership = prim_set_membership;
        } else if prim_set_membership != self.set_membership {
            self.set_membership |= prim_set_membership;
            self.shareable = false;
        }
    }

    fn add(&mut self, other: &LightTreeLightLink) {
        /* other.set_membership is zero when expanding with an empty bucket: in this case there is no
         * need to mark node as not shareable. */
        if other.set_membership == 0 {
            return;
        }

        if self.set_membership == 0 {
            self.set_membership = other.set_membership;
            self.shareable = other.shareable;
        } else if other.set_membership != self.set_membership {
            self.set_membership |= other.set_membership;
            self.shareable = false;
        } else if !other.shareable {
            self.shareable = false;
        }
    }

    /// `operator+`
    fn plus(mut self, other: &LightTreeLightLink) -> Self {
        self.add(other);
        self
    }
}

/// Light Tree Emitter
/// An emitter is a built-in light, an emissive mesh, or an emissive triangle.
#[derive(Clone, Copy, Debug)]
pub struct LightTreeEmitter {
    /// If the emitter is a mesh, the number of its subtree in [`LightTree::subtrees`].
    pub mesh: Option<u32>,

    /// Primitive index. Not used for meshes.
    pub prim_id: i32,
    /// Object index.
    pub object_id: i32,
    pub centroid: Float3,
    pub light_set_membership: u64,

    pub measure: LightTreeMeasure,
}

impl LightTreeEmitter {
    /// Mesh emitter.
    fn new_mesh(object: &Object, object_id: i32, mesh: u32) -> Self {
        LightTreeEmitter {
            mesh: Some(mesh),
            prim_id: 0,
            object_id,
            centroid: object.bounds.center(),
            light_set_membership: object.light_set_membership,
            measure: LightTreeMeasure::empty(),
        }
    }

    fn new_triangle(
        scene: &Scene,
        object: &Object,
        mesh: &Mesh,
        prim_id: usize,
        object_id: i32,
        need_transformation: bool,
    ) -> Self {
        let mut measure = LightTreeMeasure::empty();
        let triangle = mesh.get_triangle(prim_id);
        let shader = &scene.shaders[mesh.geometry.used_shaders[mesh.shader[prim_id] as usize]];

        let mesh_positions = mesh.get_position();
        let mut vertices = triangle.map(|v| Float3::from(mesh_positions[v as usize]));

        if need_transformation {
            debug_assert!(!mesh.geometry.transform_applied);
            vertices = vertices.map(|v| transform_point(&object.tfm, v));
        }

        /* TODO: need a better way to handle this when textures are used. */
        let area = triangle_area(vertices[0], vertices[1], vertices[2]);
        /* Use absolute value of emission_estimate so lights with negative strength are properly
         * supported in the light tree. */
        measure.energy = area * average(fabs(shader.emission_estimate));

        /* NOTE: the original implementation used the bounding box centroid, but triangle centroid
         * seems to work fine. */
        let centroid = (vertices[0] + vertices[1] + vertices[2]) * (1.0 / 3.0);

        let is_front_only = shader.emission_sampling == EMISSION_SAMPLING_FRONT;
        let is_back_only = shader.emission_sampling == EMISSION_SAMPLING_BACK;
        if is_front_only || is_back_only {
            /* One-sided. */
            measure.bcone.axis = safe_normalize(cross(vertices[1] - vertices[0], vertices[2] - vertices[0]));
            if is_back_only {
                measure.bcone.axis = -measure.bcone.axis;
            }
            if (need_transformation || mesh.geometry.transform_applied) && transform_negative_scale(&object.tfm) {
                measure.bcone.axis = -measure.bcone.axis;
            }
            measure.bcone.theta_o = 0.0;
        } else {
            /* Double sided: any vector in the plane. */
            measure.bcone.axis = safe_normalize(vertices[0] - vertices[1]);
            measure.bcone.theta_o = M_PI_2_F;
        }
        measure.bcone.theta_e = M_PI_2_F;

        for vertex in vertices {
            measure.bbox.grow(vertex);
        }

        LightTreeEmitter {
            mesh: None,
            prim_id: prim_id as i32,
            object_id,
            centroid,
            light_set_membership: object.light_set_membership,
            measure,
        }
    }

    /// A light. `prim_id` is `~index` of its place among the lights of the kernel.
    fn new_light(scene: &Scene, object: &Object, prim_id: i32, object_id: i32) -> Self {
        let mut measure = LightTreeMeasure::empty();
        let geometry = &scene.geometry[object.geometry_id()];
        let lamp = geometry.as_light().expect("called for lights");
        let tfm = &object.tfm;
        let mut strength = lamp.strength;

        if !lamp.normalize {
            strength *= geometry.light_area(tfm);
        }

        let centroid = transform_get_column(tfm, 3);
        measure.bcone.axis = -safe_normalize(transform_get_column(tfm, 2));

        match geometry {
            GeometryNode::Mesh(_) => unreachable!("a mesh is no light"),
            GeometryNode::AreaLight(light) => {
                measure.bcone.theta_o = 0.0;
                measure.bcone.theta_e = light.spread * 0.5;

                /* For an area light, sizeu and sizev determine the 2 dimensions of the area light,
                 * while axisu and axisv determine the orientation of the 2 dimensions.
                 * We want to add all 4 corners to our bounding box. */
                let axisu = transform_get_column(tfm, 0);
                let axisv = transform_get_column(tfm, 1);
                let half_extentu = 0.5 * light.sizeu * axisu;
                let half_extentv = 0.5 * light.sizev * axisv;
                measure.bbox.grow(centroid + half_extentu + half_extentv);
                measure.bbox.grow(centroid + half_extentu - half_extentv);
                measure.bbox.grow(centroid - half_extentu + half_extentv);
                measure.bbox.grow(centroid - half_extentu - half_extentv);

                /* Convert irradiance to radiance. */
                strength *= M_1_PI_F;
            }
            GeometryNode::PointLight(_) => {
                measure.bcone.theta_o = M_PI_F;
                measure.bcone.theta_e = M_PI_2_F;
            }
            GeometryNode::SpotLight(light) => {
                measure.bcone.theta_o = 0.0;

                let mut theta_e = min(light.angle * 0.5, M_PI_2_F);
                let len_u = len(transform_get_column(tfm, 0));
                let len_v = len(transform_get_column(tfm, 1));
                let len_w = len(transform_get_column(tfm, 2));

                /* As `theta_e` approaches `pi/2`, the behavior of `atan(tan(theta_e))` can become quite
                 * unpredictable as `tan(x)` has an asymptote at `x = pi/2`. To avoid this, we skip the back
                 * and forward conversion.
                 * The conversion is required to deal with scaled lights, but near `pi/2` the scaling does
                 * not make a big difference in the angle, so we can skip the conversion without worrying
                 * about overestimation. */
                if fabsf(M_PI_2_F - theta_e) < 1e-6 {
                    theta_e = M_PI_2_F;
                } else {
                    theta_e = fast_atanf(fast_tanf(theta_e) * fmaxf(len_u, len_v) / len_w);
                }
                measure.bcone.theta_e = theta_e;
            }
            GeometryNode::BackgroundLight(light) => {
                /* Set an arbitrary direction for the background light. */
                measure.bcone.axis = make_float3(0.0, 0.0, 1.0);
                /* TODO: this may depend on portal lights as well. */
                measure.bcone.theta_o = M_PI_F;
                measure.bcone.theta_e = 0.0;

                /* integrate over cosine-weighted hemisphere */
                strength *= light.average_radiance * M_PI_F;
            }
            GeometryNode::SunLight(light) => {
                measure.bcone.theta_o = 0.0;
                measure.bcone.theta_e = 0.5 * light.angle;
            }
        }

        let point_light = match geometry {
            GeometryNode::PointLight(light) => Some(light),
            GeometryNode::SpotLight(light) => Some(&light.point),
            _ => None,
        };
        if let Some(point_light) = point_light {
            /* Point and spot lights can emit light from any point within its radius. */
            let radius = make_float3(point_light.radius, point_light.radius, point_light.radius);
            measure.bbox.grow(centroid - radius);
            measure.bbox.grow(centroid + radius);

            strength *= 0.25 * M_1_PI_F; /* eval_fac scaling in `spot.h` and `point.h` */
        }

        if let Some(shader) = lamp.get_shader() {
            strength *= scene.shaders[shader].emission_estimate;
        }

        /* Use absolute value of energy so lights with negative strength are properly supported in the
         * light tree. */
        measure.energy = average(fabs(strength));

        LightTreeEmitter {
            mesh: None,
            prim_id,
            object_id,
            centroid,
            light_set_membership: object.light_set_membership,
            measure,
        }
    }

    pub fn is_mesh(&self) -> bool {
        self.mesh.is_some()
    }

    pub fn is_triangle(&self) -> bool {
        !self.is_mesh() && self.prim_id >= 0
    }

    pub fn is_light(&self) -> bool {
        !self.is_mesh() && self.prim_id < 0
    }
}

/// Light Tree Bucket
/// Struct used to determine splitting costs in the light BVH.
#[derive(Clone, Copy)]
struct LightTreeBucket {
    measure: LightTreeMeasure,
    light_link: LightTreeLightLink,
    count: usize,
}

impl LightTreeBucket {
    const NUM_BUCKETS: usize = 12;

    const fn empty() -> Self {
        LightTreeBucket { measure: LightTreeMeasure::empty(), light_link: LightTreeLightLink::new(0), count: 0 }
    }

    fn add(&mut self, emitter: &LightTreeEmitter) {
        self.measure.add(&emitter.measure);
        self.light_link.add_set(emitter.light_set_membership);
        self.count += 1;
    }

    /// `operator+`
    fn plus(&self, other: &LightTreeBucket) -> Self {
        LightTreeBucket {
            measure: self.measure.plus(&other.measure),
            light_link: self.light_link.plus(&other.light_link),
            count: self.count + other.count,
        }
    }
}

/// What a node of the light tree is, besides an instance.
#[derive(Clone, Debug)]
pub enum LightTreeNodeKind {
    Leaf {
        /// Index to first emitter.
        first_emitter_index: i32,
        /// The number of emitters a leaf node stores.
        num_emitters: i32,
        /// The emitters are far away.
        distant: bool,
    },
    /// Left and right child.
    Inner(Box<[LightTreeNode; 2]>),
}

/// Light Tree Node
#[derive(Clone, Debug)]
pub struct LightTreeNode {
    pub measure: LightTreeMeasure,
    pub light_link: LightTreeLightLink,
    pub bit_trail: u32,
    pub kind: LightTreeNodeKind,
}

impl LightTreeNode {
    pub fn is_distant(&self) -> bool {
        matches!(self.kind, LightTreeNodeKind::Leaf { distant: true, .. })
    }

    fn count(&self) -> usize {
        match &self.kind {
            LightTreeNodeKind::Leaf { .. } => 1,
            LightTreeNodeKind::Inner(children) => 1 + children[0].count() + children[1].count(),
        }
    }
}

/// The tree of the emissive triangles of one mesh.
#[derive(Clone, Debug)]
pub struct LightTreeMesh {
    pub root: LightTreeNode,
}

/// Light BVH
///
/// BVH-like data structure that keeps track of lights
/// and considers additional orientation and energy information
pub struct LightTree {
    pub root: Option<LightTreeNode>,
    pub subtrees: Vec<LightTreeMesh>,

    /// All lights: triangles of the meshes, then local lights and meshes, then distant lights.
    pub emitters: Vec<LightTreeEmitter>,

    max_lights_in_leaf: usize,
    /// How many nodes there are, with one for every object that is an emissive mesh.
    pub num_nodes: usize,
    /// All triangles of all meshes that have emissive ones.
    pub num_triangles: usize,
    /// For every object the place of its first triangle in `KernelGlobals::triangle_to_tree`; 0 for others.
    pub object_offsets: Vec<u32>,

    /// Bitmask of receiver light sets used. Default set is always used.
    pub light_link_receiver_used: u64,
}

/// `sort_leaf`
fn sort_leaf(emitters: &mut [LightTreeEmitter]) {
    /* Sort primitive by light link mask so that specialized trees can use a subset of these. */
    sort_unstable_by_less(emitters, |a, b| a.light_set_membership < b.light_set_membership);
}

/// Check whether the light tree can use this triangle as light-emissive.
fn triangle_usable_as_light(scene: &Scene, mesh: &Mesh, prim_id: usize) -> bool {
    mesh.triangle_shader(prim_id)
        .is_some_and(|shader: &super::NodeId<Shader>| scene.shaders[*shader].emission_sampling != EMISSION_SAMPLING_NONE)
}

impl LightTree {
    /// Do not start a thread if less than this amount of emitters are to be processed.
    const MIN_EMITTERS_PER_THREAD: usize = 4096;

    /// `LightTree::LightTree` and `LightTree::build`
    pub fn build(scene: &Scene, max_lights_in_leaf: usize) -> Self {
        let mut tree = LightTree {
            root: None,
            subtrees: Vec::new(),
            emitters: Vec::new(),
            max_lights_in_leaf,
            num_nodes: 0,
            num_triangles: 0,
            object_offsets: Vec::new(),
            light_link_receiver_used: 1,
        };

        /* Local lights, distant lights and mesh lights are added to separate vectors for light tree
         * construction. */
        let mut local_lights = Vec::new();
        let mut distant_lights = Vec::new();
        let mut mesh_lights = Vec::new();
        /* Unique mesh lights: the object that came first, and where the triangles start. */
        let mut unique_mesh: Vec<(&Mesh, i32, usize)> = Vec::new();
        let mut mesh_numbers: HashMap<GeometryId, u32> = HashMap::new();

        /* When we keep track of the light index, only contributing lights will be added to the device.
         * Therefore, we want to keep track of the light's index on the device.
         * However, we also need the light's index in the scene when we're constructing the tree. */
        let mut device_light_index = 0;
        let mut object_offsets = vec![0; scene.objects.len()];
        for (object_id, object) in scene.objects.iter().enumerate() {
            let object_id = object_id as i32;
            let geometry = &scene.geometry[object.geometry_id()];
            if let Some(light) = geometry.as_light() {
                /* Regular lights. */
                if light.is_enabled {
                    let emitter = LightTreeEmitter::new_light(scene, object, !device_light_index, object_id);
                    if light.is_distant_light() {
                        distant_lights.push(emitter);
                    } else {
                        local_lights.push(emitter);
                    }

                    device_light_index += 1;
                }
            } else {
                /* Emissive triangles. */
                tree.light_link_receiver_used |= 1u64.wrapping_shl(object.receiver_light_set);

                let Some(mesh) = geometry.as_mesh().filter(|_| object.usable_as_light(geometry, &scene.shaders)) else {
                    continue;
                };

                /* Only count unique meshes. */
                let number = *mesh_numbers.entry(object.geometry_id()).or_insert_with(|| {
                    unique_mesh.push((mesh, object_id, tree.num_triangles));
                    tree.num_triangles += mesh.num_triangles();
                    unique_mesh.len() as u32 - 1
                });
                mesh_lights.push(LightTreeEmitter::new_mesh(object, object_id, number));
                object_offsets[object_id as usize] = unique_mesh[number as usize].2 as u32;
            }
        }

        if local_lights.is_empty() && distant_lights.is_empty() && mesh_lights.is_empty() {
            return tree;
        }
        tree.object_offsets = object_offsets;

        /* Build a subtree for each unique mesh light. */
        let triangles_of = |i: usize| {
            let (mesh, object_id, _) = unique_mesh[i];
            let object = &scene.objects[scene.objects.id_at(object_id as usize)];
            let emitters: Vec<LightTreeEmitter> = (0..mesh.num_triangles())
                .filter(|prim| triangle_usable_as_light(scene, mesh, *prim))
                .map(|prim| LightTreeEmitter::new_triangle(scene, object, mesh, prim, object_id, false))
                .collect();
            emitters
        };
        let mut triangles = parallel_map(unique_mesh.len(), triangles_of);
        let mut start = 0;
        for emitters in &mut triangles {
            let root = tree.recursive_build(emitters, start, 0, 0, Self::threads());
            tree.subtrees.push(LightTreeMesh { root });
            start += emitters.len();
        }
        tree.emitters = triangles.concat();
        drop(triangles);

        /* Update measure. */
        let measures = parallel_map(mesh_lights.len(), |i| {
            let emitter = &mesh_lights[i];
            let number = emitter.mesh.expect("a mesh") as usize;
            let mesh = unique_mesh[number].0;
            let object = &scene.objects[scene.objects.id_at(emitter.object_id as usize)];

            let mut measure = tree.subtrees[number].root.measure;

            /* Transform measure. The measure is only directly transformable if the transformation has
             * uniform scaling, otherwise recount all the triangles in the mesh with transformation. */
            /* NOTE: in theory only energy needs recalculating: #bbox is available via `object->bounds`,
             * transformation of #bcone is possible. However, the computation involves eigendecomposition
             * and solving a cubic equation (https://doi.org/10.1016/j.nima.2009.11.075 section 3.4), then
             * the angle is derived from the major axis of the resulted right elliptic cone's base, which
             * can be an overestimation. */
            if !mesh.geometry.transform_applied && !measure.transform(&object.tfm) {
                measure = LightTreeMeasure::empty();
                for prim in (0..mesh.num_triangles()).filter(|prim| triangle_usable_as_light(scene, mesh, *prim)) {
                    let emitter = LightTreeEmitter::new_triangle(scene, object, mesh, prim, emitter.object_id, true);
                    measure.add(&emitter.measure);
                }
            }
            measure
        });
        for (emitter, measure) in mesh_lights.iter_mut().zip(measures) {
            emitter.measure = measure;
        }

        /* Build the top level tree. */

        /* All local lights and mesh lights are grouped to the left child as an inner node. */
        let num_emissive_triangles = tree.emitters.len();
        let mut local = local_lights;
        local.extend_from_slice(&mesh_lights);
        let left = tree.recursive_build(&mut local, num_emissive_triangles, 0, 1, Self::threads());
        tree.emitters.append(&mut local);

        /* All distant lights are grouped to the right child as a leaf node. */
        let mut right = LightTreeNode {
            measure: LightTreeMeasure::empty(),
            light_link: LightTreeLightLink::new(0),
            bit_trail: 1,
            kind: LightTreeNodeKind::Leaf {
                first_emitter_index: tree.emitters.len() as i32,
                num_emitters: distant_lights.len() as i32,
                distant: true,
            },
        };
        for emitter in &distant_lights {
            right.measure.add(&emitter.measure);
            right.light_link.add_set(emitter.light_set_membership);
        }
        sort_leaf(&mut distant_lights);
        tree.emitters.append(&mut distant_lights);

        let mut root = LightTreeNode {
            measure: left.measure.plus(&right.measure),
            light_link: left.light_link.plus(&right.light_link),
            bit_trail: 0,
            kind: LightTreeNodeKind::Inner(Box::new([left, right])),
        };

        /* Root nodes are never meant to be shared, even if the local and distant lights are from the
         * same light linking set. Attempting to sharing it will make it so the specialized tree will
         * try to use the same root as the default tree. */
        root.light_link.shareable = false;

        /* One node for each instance; the first of a mesh is the root of its tree. */
        tree.num_nodes = root.count() + mesh_lights.len()
            + tree.subtrees.iter().map(|subtree| subtree.root.count() - 1).sum::<usize>();
        tree.root = Some(root);
        tree
    }

    fn threads() -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }

    /// Builds the node of `emitters`, which are at `start` in the list of all, and those below it.
    fn recursive_build(
        &self,
        emitters: &mut [LightTreeEmitter],
        start: usize,
        bit_trail: u32,
        depth: u32,
        threads: usize,
    ) -> LightTreeNode {
        let mut node = LightTreeNode {
            measure: LightTreeMeasure::empty(),
            light_link: LightTreeLightLink::new(0),
            bit_trail,
            kind: LightTreeNodeKind::Leaf { first_emitter_index: 0, num_emitters: 0, distant: false },
        };

        /* Find the best place to split the emitters into 2 nodes.
         * If the best split cost is no better than making a leaf node, make a leaf instead. */
        let Some((split_dim, middle)) = self.should_split(emitters, start, &mut node.measure, &mut node.light_link)
        else {
            sort_leaf(emitters);
            node.kind = LightTreeNodeKind::Leaf {
                first_emitter_index: start as i32,
                num_emitters: emitters.len() as i32,
                distant: false,
            };
            return node;
        };

        /* All on one side would never end: numbers of the lights that are no numbers can do that. */
        let (split_dim, middle) = match middle {
            middle if middle == 0 || middle >= emitters.len() => (None, emitters.len() / 2),
            middle => (split_dim, middle),
        };

        if let Some(split_dim) = split_dim {
            /* Partition the emitters between start and end based on the centroids. */
            nth_element(emitters, middle, |l, r| l.centroid[split_dim] < r.centroid[split_dim]);
        }

        /* Recursively build the left and the right branch. */
        let parallel = threads > 1 && emitters.len() > 2 * Self::MIN_EMITTERS_PER_THREAD;
        let (left, right) = emitters.split_at_mut(middle);
        let threads = threads / 2;
        /* The original shifts too far below 32 levels, which on its processors starts again with the lowest bit. */
        let right_trail = bit_trail | 1u32.wrapping_shl(depth);
        let mut build_left = || self.recursive_build(left, start, bit_trail, depth + 1, threads);
        let mut build_right = || self.recursive_build(right, start + middle, right_trail, depth + 1, threads);
        let children = if parallel {
            std::thread::scope(|scope| {
                let left = scope.spawn(&mut build_left);
                let right = build_right();
                [left.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)), right]
            })
        } else {
            [build_left(), build_right()]
        };
        node.kind = LightTreeNodeKind::Inner(Box::new(children));
        node
    }

    /// Where to split: the dimension, if the emitters have to be put in order for it, and how many go to the left. Always
    /// gives the measure and light link of all `emitters`. `start` is their place in the list of all.
    fn should_split(
        &self,
        emitters: &[LightTreeEmitter],
        start: usize,
        measure: &mut LightTreeMeasure,
        light_link: &mut LightTreeLightLink,
    ) -> Option<(Option<usize>, usize)> {
        const NUM_BUCKETS: usize = LightTreeBucket::NUM_BUCKETS;
        let num_emitters = emitters.len();
        if num_emitters < 2 {
            if let Some(emitter) = emitters.first() {
                /* Do not try to split if there is only one emitter. */
                *measure = emitter.measure;
                *light_link = LightTreeLightLink::new(emitter.light_set_membership);
            }
            return None;
        }

        /* (start + end) / 2, counted from the start. */
        let mut middle = (2 * start + num_emitters) / 2 - start;
        let mut split_dim = None;

        let mut centroid_bbox = BoundBox::empty();
        for emitter in emitters {
            centroid_bbox.grow(emitter.centroid);
        }

        let extent = centroid_bbox.size();
        let max_extent = max4(extent.x, extent.y, extent.z, 0.0);

        /* Check each dimension to find the minimum splitting cost. */
        let mut total_cost = 0.0;
        let mut min_cost = FLT_MAX;
        for dim in 0..3 {
            let mut buckets = [LightTreeBucket::empty(); NUM_BUCKETS];
            let inv_extent;

            if extent[dim] == 0.0 {
                /* If the centroid bounding box is 0 along a given dimension and the node measure is
                 * already computed, skip it. */
                if dim != 0 {
                    continue;
                }

                /* Degenerate case, everything in the same bucket. */
                inv_extent = FLT_MAX;
                for emitter in emitters {
                    buckets[0].add(emitter);
                }
            } else {
                /* Fill in buckets with emitters. */
                inv_extent = 1.0 / extent[dim];
                for emitter in emitters {
                    /* Place emitter into the appropriate bucket, where the centroid box is split into equal
                     * partitions. */
                    let bucket_idx = float_to_int(
                        NUM_BUCKETS as f32 * (emitter.centroid[dim] - centroid_bbox.min[dim]) * inv_extent,
                    );
                    let bucket_idx = Ord::clamp(bucket_idx, 0, NUM_BUCKETS as i32 - 1);

                    buckets[bucket_idx as usize].add(emitter);
                }
            }

            /* Precompute the left bucket measure cumulatively. */
            let mut left_buckets = [LightTreeBucket::empty(); NUM_BUCKETS - 1];
            left_buckets[0] = buckets[0];
            for i in 1..NUM_BUCKETS - 1 {
                left_buckets[i] = left_buckets[i - 1].plus(&buckets[i]);
            }

            if dim == 0 {
                /* Calculate node measure by summing up the bucket measure. */
                *measure = left_buckets[NUM_BUCKETS - 2].measure.plus(&buckets[NUM_BUCKETS - 1].measure);
                *light_link = left_buckets[NUM_BUCKETS - 2].light_link.plus(&buckets[NUM_BUCKETS - 1].light_link);

                /* Degenerate case with co-located emitters. */
                if is_zero(extent) {
                    break;
                }

                /* If the centroid bounding box is 0 along a given dimension, skip it. */
                if extent[dim] == 0.0 {
                    continue;
                }

                total_cost = measure.calculate();
                if total_cost == 0.0 {
                    break;
                }
            }

            /* Precompute the right bucket measure cumulatively. */
            let mut right_buckets = [LightTreeBucket::empty(); NUM_BUCKETS - 1];
            right_buckets[NUM_BUCKETS - 2] = buckets[NUM_BUCKETS - 1];
            for i in (0..NUM_BUCKETS - 2).rev() {
                right_buckets[i] = right_buckets[i + 1].plus(&buckets[i + 1]);
            }

            /* Calculate the cost of splitting at each point between partitions. */
            let regularization = max_extent * inv_extent;
            for split in 0..NUM_BUCKETS - 1 {
                let left_cost = left_buckets[split].measure.calculate();
                let right_cost = right_buckets[split].measure.calculate();
                let cost = regularization * (left_cost + right_cost);

                if cost < total_cost && cost < min_cost {
                    min_cost = cost;
                    split_dim = Some(dim);
                    middle = left_buckets[split].count;
                }
            }
        }
        (min_cost < total_cost || num_emitters > self.max_lights_in_leaf).then_some((split_dim, middle))
    }
}
