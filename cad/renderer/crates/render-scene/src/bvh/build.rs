/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/build.h` and `bvh/build.cpp`. The tree rotations of the original are left out, it does not call them.

use std::sync::atomic::{AtomicBool, Ordering};

use render_kernel::types::*;
use render_math::*;

use super::binning::BVHObjectBinning;
use super::node::BVHNode;
use super::params::*;
use super::split::BVHMixedSplit;
use super::threads::join;

/// Ranges this large are built by two threads.
const THREAD_TASK_SIZE: usize = 4096;

/// Output primitive indexes and objects.
#[derive(Default)]
pub(super) struct Prims {
    pub prim_type: Vec<i32>,
    pub prim_index: Vec<i32>,
    pub prim_object: Vec<i32>,
    /// Empty when there are no motion steps.
    pub prim_time: Vec<Float2>,
}

/// The part of `Prims` that belongs to a range.
struct PrimsMut<'a> {
    prim_type: &'a mut [i32],
    prim_index: &'a mut [i32],
    prim_object: &'a mut [i32],
    prim_time: &'a mut [Float2],
}

impl Prims {
    fn len(&self) -> usize {
        self.prim_type.len()
    }

    fn resize(&mut self, size: usize, need_prim_time: bool) {
        self.prim_type.resize(size, 0);
        self.prim_index.resize(size, 0);
        self.prim_object.resize(size, 0);
        self.prim_time.resize(if need_prim_time { size } else { 0 }, Float2::default());
    }

    fn append(&mut self, other: &mut Prims) {
        self.prim_type.append(&mut other.prim_type);
        self.prim_index.append(&mut other.prim_index);
        self.prim_object.append(&mut other.prim_object);
        self.prim_time.append(&mut other.prim_time);
    }

    fn from(&mut self, start: usize) -> PrimsMut<'_> {
        let time_start = min(start, self.prim_time.len());
        PrimsMut {
            prim_type: &mut self.prim_type[start..],
            prim_index: &mut self.prim_index[start..],
            prim_object: &mut self.prim_object[start..],
            prim_time: &mut self.prim_time[time_start..],
        }
    }
}

impl<'a> PrimsMut<'a> {
    fn split_at(self, mid: usize) -> (PrimsMut<'a>, PrimsMut<'a>) {
        let (type0, type1) = self.prim_type.split_at_mut(mid);
        let (index0, index1) = self.prim_index.split_at_mut(mid);
        let (object0, object1) = self.prim_object.split_at_mut(mid);
        let time_mid = min(mid, self.prim_time.len());
        let (time0, time1) = self.prim_time.split_at_mut(time_mid);
        (
            PrimsMut { prim_type: type0, prim_index: index0, prim_object: object0, prim_time: time0 },
            PrimsMut { prim_type: type1, prim_index: index1, prim_object: object1, prim_time: time1 },
        )
    }

    fn set(&mut self, i: usize, ref_: &BVHReference) {
        self.prim_type[i] = ref_.prim_type();
        self.prim_index[i] = ref_.prim_index();
        self.prim_object[i] = ref_.prim_object();
        if let Some(time) = self.prim_time.get_mut(i) {
            *time = make_float2(ref_.time_from(), ref_.time_to());
        }
    }
}

/// BVH Builder
pub(super) struct BVHBuild<'a> {
    /// Objects and their geometry.
    pub geometry: &'a [BVHGeometry<'a>],
    pub objects: &'a [BVHObject],

    /// Build parameters.
    pub params: BVHParams,

    /// Spatial splitting.
    pub spatial_min_overlap: f32,

    need_prim_time: bool,
    cancel: &'a AtomicBool,
}

impl<'a> BVHBuild<'a> {
    pub fn new(
        geometry: &'a [BVHGeometry<'a>],
        objects: &'a [BVHObject],
        params: &BVHParams,
        cancel: &'a AtomicBool,
    ) -> Self {
        BVHBuild {
            geometry,
            objects,
            params: params.clone(),
            spatial_min_overlap: 0.0,
            need_prim_time: false,
            cancel,
        }
    }

    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /* Adding References */

    fn add_reference_triangles(
        &self,
        references: &mut Vec<BVHReference>,
        root: &mut BoundBox,
        center: &mut BoundBox,
        mesh: &BVHGeometry,
        object_index: i32,
    ) {
        let primitive_type = mesh.primitive_type();
        let has_motion = mesh.has_motion_blur();
        let bounds_of = |verts: [Float3; 3]| {
            let mut bounds = BoundBox::empty();
            verts.into_iter().for_each(|v| bounds.grow(v));
            bounds
        };
        let mut add = |bounds: BoundBox, reference: BVHReference| {
            references.push(reference);
            root.grow_box(&bounds);
            center.grow(bounds.center2());
        };
        for j in 0..mesh.triangles.len() {
            if !has_motion {
                let verts = mesh.verts(j, 0);
                let bounds = bounds_of(verts);
                if bounds.valid() && verts.into_iter().all(isfinite_safe) {
                    add(bounds, BVHReference::new(bounds, j as i32, object_index, primitive_type));
                }
            } else if self.params.num_motion_triangle_steps == 0 || self.params.use_spatial_split {
                /* Motion triangles, simple case: single node for the whole
                 * primitive. Lowest memory footprint and faster BVH build but
                 * least optimal ray-tracing. */
                let mut bounds = BoundBox::empty();
                for attr_step in 0..mesh.position.len() {
                    mesh.verts(j, attr_step).into_iter().for_each(|v| bounds.grow(v));
                }
                if bounds.valid() {
                    add(bounds, BVHReference::new(bounds, j as i32, object_index, primitive_type));
                }
            } else {
                /* Motion triangles, trace optimized case:  we split triangle
                 * primitives into separate nodes for each of the time steps.
                 * This way we minimize overlap of neighbor triangle primitives. */
                let num_bvh_steps = self.params.num_motion_triangle_steps * 2 + 1;
                let num_bvh_steps_inv_1 = 1.0 / (num_bvh_steps - 1) as f32;
                /* Calculate bounding box of the previous time step.
                 * Will be reused later to avoid duplicated work on
                 * calculating BVH time step boundbox. */
                let mut prev_bounds = bounds_of(mesh.motion_verts(j, 0.0));
                /* Create all primitive time steps, */
                for bvh_step in 1..num_bvh_steps {
                    let curr_time = bvh_step as f32 * num_bvh_steps_inv_1;
                    let curr_bounds = bounds_of(mesh.motion_verts(j, curr_time));
                    let mut bounds = prev_bounds;
                    bounds.grow_box(&curr_bounds);
                    if bounds.valid() {
                        let prev_time = (bvh_step - 1) as f32 * num_bvh_steps_inv_1;
                        add(
                            bounds,
                            BVHReference::with_time(
                                bounds,
                                j as i32,
                                object_index,
                                primitive_type,
                                prev_time,
                                curr_time,
                            ),
                        );
                    }
                    /* Current time boundbox becomes previous one for the
                     * next time step. */
                    prev_bounds = curr_bounds;
                }
            }
        }
    }

    fn add_references(&self) -> (BVHRange, Vec<BVHReference>) {
        let mut references = Vec::new();
        let mut bounds = BoundBox::empty();
        let mut center = BoundBox::empty();

        for (i, ob) in self.objects.iter().enumerate() {
            let geometry = &self.geometry[ob.geometry];
            if self.params.top_level && !ob.is_traceable {
                continue;
            }
            if self.params.top_level && geometry.is_instanced {
                references.push(BVHReference::new(ob.bounds, -1, i as i32, 0));
                bounds.grow_box(&ob.bounds);
                center.grow(ob.bounds.center2());
            } else {
                references.reserve(geometry.triangles.len());
                self.add_reference_triangles(&mut references, &mut bounds, &mut center, geometry, i as i32);
            }

            if self.canceled() {
                break;
            }
        }

        /* happens mostly on empty meshes */
        if !bounds.valid() {
            bounds.grow(zero_float3());
        }

        (BVHRange { bounds, cent_bounds: center, start: 0, size: references.len() }, references)
    }

    /* Build */

    /// `None` when canceled.
    pub fn run(&mut self) -> Option<(BVHNode, Prims)> {
        /* Spatial splits do not work correctly for motion blur: BVHSpatialSplit::split_*_primitive()
         * methods do not handle motion blur positions. */
        if !self.params.top_level && self.objects.iter().any(|ob| self.geometry[ob.geometry].has_motion_blur()) {
            self.params.use_spatial_split = false;
        }

        /* add references */
        let (root, mut references) = self.add_references();

        if self.canceled() {
            return None;
        }

        /* init spatial splits */
        if self.params.top_level {
            self.params.use_spatial_split = false;
        }

        self.spatial_min_overlap = root.bounds.safe_area() * self.params.spatial_split_alpha;

        self.need_prim_time = self.params.use_motion_steps();

        /* build recursively */
        let mut prims = Prims::default();
        let rootnode = if self.params.use_spatial_split {
            /* Perform multithreaded spatial split build. */
            let mut storage = BVHSpatialStorage::default();
            self.build_node_spatial(&root, &mut references, 0, &mut storage, &mut prims)
        } else {
            /* Perform multithreaded binning build. */
            prims.resize(references.len(), self.need_prim_time);
            let rootbin = BVHObjectBinning::new(root, &references);
            self.build_node(&rootbin, &mut references, 0, prims.from(0))
        };

        if self.canceled() {
            return None;
        }
        Some((rootnode, prims))
    }

    /// `references` are those of the range.
    pub fn range_within_max_leaf_size(&self, references: &[BVHReference]) -> bool {
        let size = references.len();
        /* The original takes the largest of the sizes for triangles, curves (1) and points (8). */
        let max_leaf_size = max(self.params.max_triangle_leaf_size, 8);

        if size > max_leaf_size {
            return false;
        }

        let mut num_triangles = 0;
        let mut num_motion_triangles = 0;

        for ref_ in references {
            if (ref_.prim_type() & PRIMITIVE_TRIANGLE) != 0 {
                if (ref_.prim_type() & PRIMITIVE_MOTION) != 0 {
                    num_motion_triangles += 1;
                } else {
                    num_triangles += 1;
                }
            }
        }

        num_triangles <= self.params.max_triangle_leaf_size
            && num_motion_triangles <= self.params.max_motion_triangle_leaf_size
    }

    /// A node that stands for nothing: the tree is thrown away.
    fn canceled_node() -> BVHNode {
        BVHNode::leaf(BoundBox::empty(), 0, 0, 0)
    }

    /// multithreaded binning builder. `references` and `prims` are those of the range.
    fn build_node(
        &self,
        range: &BVHObjectBinning,
        references: &mut [BVHReference],
        level: usize,
        prims: PrimsMut,
    ) -> BVHNode {
        let size = range.range.size;
        if size >= THREAD_TASK_SIZE && self.canceled() {
            return Self::canceled_node();
        }

        let bounds = range.range.bounds;
        let leafSAH = self.params.sah_primitive_cost * range.leafSAH;
        let splitSAH =
            self.params.sah_node_cost * bounds.half_area() + self.params.sah_primitive_cost * range.splitSAH;

        /* Have at least one inner node on top level, for performance and correct
         * visibility tests, since object instances do not check visibility flag. */
        if !(size > 0 && self.params.top_level && level == 0) {
            /* Make leaf node when threshold reached or SAH tells us. */
            if self.params.small_enough_for_leaf(size, level)
                || (self.range_within_max_leaf_size(references) && leafSAH < splitSAH)
            {
                return self.create_leaf_node(&bounds, references, range.range.start, prims);
            }
        }

        /* Perform split. */
        let (left, right) = range.split(references);
        let (left_references, right_references) = references.split_at_mut(left.range.size);
        let (left_prims, right_prims) = prims.split_at(left.range.size);
        let build_left = || self.build_node(&left, left_references, level + 1, left_prims);
        let build_right = || self.build_node(&right, right_references, level + 1, right_prims);

        /* Create inner node. */
        let (leftnode, rightnode) = if size < THREAD_TASK_SIZE {
            /* local build */
            (build_left(), build_right())
        } else {
            /* Threaded build */
            join(build_left, build_right)
        };
        BVHNode::inner(bounds, leftnode, rightnode)
    }

    /// multithreaded spatial split builder. The leaves add their primitives to `prims`, always in the order from left to
    /// right. In the original large ranges add them in the order in which its threads finish.
    fn build_node_spatial(
        &self,
        range: &BVHRange,
        references: &mut Vec<BVHReference>,
        level: usize,
        storage: &mut BVHSpatialStorage,
        prims: &mut Prims,
    ) -> BVHNode {
        if self.canceled() {
            return Self::canceled_node();
        }

        /* Small enough or too deep => create leaf. */
        if self.params.small_enough_for_leaf(range.size, level) {
            return self.create_leaf_node_spatial(range, references, prims);
        }

        /* Perform splitting test. */
        let split = BVHMixedSplit::new(self, storage, range, references, level);

        if split.no_split {
            return self.create_leaf_node_spatial(range, references, prims);
        }

        /* Do split. */
        let (left, mut right) = split.split(self, storage, references, range);

        /* Create inner node. */
        let mut right_references = references[right.start..right.end()].to_vec();
        right.start = 0;
        let (leftnode, rightnode) = if range.size < THREAD_TASK_SIZE {
            /* Local build. */
            let leftnode = self.build_node_spatial(&left, references, level + 1, storage, prims);
            let rightnode = self.build_node_spatial(&right, &mut right_references, level + 1, storage, prims);
            (leftnode, rightnode)
        } else {
            /* Threaded build. */
            let mut right_prims = Prims::default();
            let (leftnode, mut rightnode) = join(
                || self.build_node_spatial(&left, references, level + 1, storage, prims),
                || {
                    let mut storage = BVHSpatialStorage::default();
                    self.build_node_spatial(&right, &mut right_references, level + 1, &mut storage, &mut right_prims)
                },
            );
            rightnode.shift(prims.len());
            prims.append(&mut right_prims);
            (leftnode, rightnode)
        };
        BVHNode::inner(range.bounds, leftnode, rightnode)
    }

    /* Create Nodes */

    fn create_object_leaf_nodes(&self, refs: &[BVHReference], start: usize, i: usize, prims: &mut PrimsMut) -> BVHNode {
        let num = refs.len();
        if num == 0 {
            return BVHNode::leaf(BoundBox::empty(), 0, 0, 0);
        }
        if num == 1 {
            prims.set(i, &refs[0]);
            let visibility = self.objects[refs[0].prim_object() as usize].visibility_for_tracing;
            return BVHNode::leaf(*refs[0].bounds(), visibility, start + i, start + i + 1);
        }

        let mid = num / 2;
        let leaf0 = self.create_object_leaf_nodes(&refs[..mid], start, i, prims);
        let leaf1 = self.create_object_leaf_nodes(&refs[mid..], start, i + mid, prims);

        let mut bounds = BoundBox::empty();
        bounds.grow_box(&leaf0.bounds);
        bounds.grow_box(&leaf1.bounds);

        BVHNode::inner(bounds, leaf0, leaf1)
    }

    fn create_leaf_node_spatial(&self, range: &BVHRange, references: &[BVHReference], prims: &mut Prims) -> BVHNode {
        let start = prims.len();
        prims.resize(start + range.size, self.need_prim_time);
        self.create_leaf_node(&range.bounds, &references[range.start..range.end()], start, prims.from(start))
    }

    /// `references` and `prims` are those of the range, `start` is where they begin in the arrays of the tree.
    fn create_leaf_node(
        &self,
        range_bounds: &BoundBox,
        references: &[BVHReference],
        start: usize,
        mut prims: PrimsMut,
    ) -> BVHNode {
        /* Create leaf nodes for every existing primitive: triangles, then triangles in motion, as `PRIMITIVE_INDEX`
         * orders them. */
        let mut leaves = Vec::with_capacity(3);
        let mut next = 0;
        for primitive_type in [PRIMITIVE_TRIANGLE, PRIMITIVE_MOTION_TRIANGLE] {
            let mut bounds = BoundBox::empty();
            let mut visibility = 0;
            let first = next;
            for ref_ in references.iter().filter(|r| r.prim_index() != -1 && r.prim_type() == primitive_type) {
                prims.set(next, ref_);
                bounds.grow_box(ref_.bounds());
                visibility |= self.objects[ref_.prim_object() as usize].visibility_for_tracing;
                next += 1;
            }
            if next != first {
                leaves.push(BVHNode::leaf(bounds, visibility, start + first, start + next));
            }
        }

        /* Create leaf node for object. */
        if next != references.len() || leaves.is_empty() {
            /* Only create object leaf nodes if there are objects or no other
             * nodes created. */
            let object_references: Vec<_> = references.iter().filter(|r| r.prim_index() == -1).copied().collect();
            debug_assert!(next + object_references.len() == references.len());
            leaves.push(self.create_object_leaf_nodes(&object_references, start, next, &mut prims));
        }

        let mut leaves = leaves.into_iter();
        match (leaves.next(), leaves.next(), leaves.next()) {
            /* Simplest case: single leaf, just return it.
             * In all the rest cases we'll be creating intermediate inner node with
             * an appropriate bounding box. */
            (Some(leaf), None, _) => leaf,
            (Some(leaf0), Some(leaf1), None) => BVHNode::inner(*range_bounds, leaf0, leaf1),
            (Some(leaf0), Some(leaf1), Some(leaf2)) => {
                let inner_bounds = merge(&leaf1.bounds, &leaf2.bounds);
                BVHNode::inner(*range_bounds, leaf0, BVHNode::inner(inner_bounds, leaf1, leaf2))
            }
            (None, ..) => unreachable!("there is always a leaf"),
        }
    }
}
