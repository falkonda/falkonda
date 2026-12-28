/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/params.h`, and the view of the scene that the builder needs (`Geometry`, `Mesh` and `Object` there).

use render_kernel::types::*;
use render_math::*;

use super::bvh2::PackedBVH;

/// BVH Parameters
#[derive(Clone, Debug)]
pub struct BVHParams {
    /// spatial split area threshold
    pub use_spatial_split: bool,
    pub spatial_split_alpha: f32,

    /* SAH costs */
    pub sah_node_cost: f32,
    pub sah_primitive_cost: f32,

    /* number of primitives in leaf */
    pub min_leaf_size: usize,
    pub max_triangle_leaf_size: usize,
    pub max_motion_triangle_leaf_size: usize,

    /// object or mesh level bvh
    pub top_level: bool,

    /// Split time range to this number of steps and create leaf node for each
    /// of this time steps.
    ///
    /// Speeds up rendering of motion primitives at the cost of higher memory usage.
    pub num_motion_triangle_steps: usize,
}

/* fixed parameters */
pub(super) const MAX_DEPTH: usize = 64;
pub(super) const MAX_SPATIAL_DEPTH: usize = 48;
pub(super) const NUM_SPATIAL_BINS: usize = 32;

impl Default for BVHParams {
    /// Attention: here `use_spatial_split` is true, but `SceneParams::use_bvh_spatial_split` of the original is false.
    fn default() -> Self {
        BVHParams {
            use_spatial_split: true,
            spatial_split_alpha: 1e-5,
            sah_node_cost: 1.0,
            sah_primitive_cost: 1.0,
            min_leaf_size: 1,
            max_triangle_leaf_size: 8,
            max_motion_triangle_leaf_size: 8,
            top_level: false,
            num_motion_triangle_steps: 0,
        }
    }
}

impl BVHParams {
    /* SAH costs */
    #[inline(always)]
    pub(super) fn primitive_cost(&self, n: usize) -> f32 {
        n as i32 as f32 * self.sah_primitive_cost
    }

    #[inline(always)]
    pub(super) fn node_cost(&self, n: usize) -> f32 {
        n as i32 as f32 * self.sah_node_cost
    }

    #[inline(always)]
    pub(super) fn small_enough_for_leaf(&self, size: usize, level: usize) -> bool {
        size <= self.min_leaf_size || level >= MAX_DEPTH
    }

    pub(super) fn use_motion_steps(&self) -> bool {
        self.num_motion_triangle_steps > 0
    }
}

/// A geometry of the scene. A light has no triangles, but takes part like any other: it needs its place in
/// `BVHObject::geometry`, and as it is instanced also an (empty) tree of its own.
#[derive(Clone, Copy, Debug)]
pub struct BVHGeometry<'a> {
    pub triangles: &'a [[i32; 3]],
    /// `ATTR_STD_POSITION`: the vertices, then those of the other motion steps, as `Attribute::data(step)` counts them.
    /// Without motion there is one entry (none for a light).
    pub position: &'a [&'a [PackedFloat3]],
    pub use_motion_blur: bool,
    /// `Geometry::motion_steps`
    pub motion_steps: usize,
    /// Where its triangles start among those of the scene.
    pub prim_offset: i32,
    /// `Geometry::is_instanced()`, which decides `need_build_bvh` too: the objects of this geometry refer to its own tree.
    pub is_instanced: bool,
    /// The tree of an instanced geometry; only read when building that of the scene.
    pub bvh: Option<&'a PackedBVH>,
}

impl BVHGeometry<'_> {
    pub(super) fn has_motion_blur(&self) -> bool {
        self.use_motion_blur && self.position.len() > 1
    }

    pub(super) fn primitive_type(&self) -> i32 {
        if self.has_motion_blur() { PRIMITIVE_MOTION_TRIANGLE } else { PRIMITIVE_TRIANGLE }
    }

    /// The corners of a triangle at an attribute step.
    #[inline(always)]
    pub(super) fn verts(&self, triangle: usize, attr_step: usize) -> [Float3; 3] {
        let position = self.position[attr_step];
        self.triangles[triangle].map(|v| position[v as usize].into())
    }

    /// `Mesh::Triangle::motion_verts`
    pub(super) fn motion_verts(&self, triangle: usize, time: f32) -> [Float3; 3] {
        /* Figure out which steps we need to fetch and their interpolation factor. */
        let max_step = self.motion_steps - 1;
        let step = min((time * max_step as f32) as usize, max_step - 1);
        let t = time * max_step as f32 - step as f32;
        /* Fetch vertex coordinates. */
        let center = (self.position.len() - 1) / 2;
        let attr_step = |step: usize| if step == center { 0 } else { step + (step < center) as usize };
        let curr_verts = self.verts(triangle, attr_step(step));
        let next_verts = self.verts(triangle, attr_step(step + 1));
        /* Interpolate between steps. */
        [0, 1, 2].map(|i| (1.0 - t) * curr_verts[i] + t * next_verts[i])
    }
}

/// An object of the scene.
#[derive(Clone, Copy, Debug)]
pub struct BVHObject {
    /// Index of its geometry.
    pub geometry: usize,
    pub bounds: BoundBox,
    /// `Object::visibility_for_tracing()`
    pub visibility_for_tracing: u32,
    /// `Object::is_traceable()`
    pub is_traceable: bool,
}

impl BVHObject {
    /// `Geometry::compute_bvh` builds the tree of a geometry around an object that is visible to everything.
    pub fn for_geometry() -> Self {
        BVHObject {
            geometry: 0,
            bounds: BoundBox::empty(),
            visibility_for_tracing: SHADOW_CATCHER_OBJECT_VISIBILITY(true, PATH_RAY_VISIBILITY_OBJECT_ALL),
            is_traceable: true,
        }
    }
}

/// BVH Reference
///
/// Reference to a primitive. Primitive index and object are sneakily packed
/// into BoundBox to reduce memory usage and align nicely
#[derive(Clone, Copy, Debug)]
pub(super) struct BVHReference {
    rbounds: BoundBox,
    type_: i32,
    time_from: f32,
    time_to: f32,
}

impl BVHReference {
    #[inline(always)]
    pub fn new(bounds: BoundBox, prim_index: i32, prim_object: i32, prim_type: i32) -> Self {
        Self::with_time(bounds, prim_index, prim_object, prim_type, 0.0, 1.0)
    }

    #[inline(always)]
    pub fn with_time(
        mut rbounds: BoundBox,
        prim_index: i32,
        prim_object: i32,
        type_: i32,
        time_from: f32,
        time_to: f32,
    ) -> Self {
        rbounds.min.w = __int_as_float(prim_index);
        rbounds.max.w = __int_as_float(prim_object);
        BVHReference { rbounds, type_, time_from, time_to }
    }

    /// The fourth lanes mean nothing.
    #[inline(always)]
    pub fn bounds(&self) -> &BoundBox {
        &self.rbounds
    }
    #[inline(always)]
    pub fn prim_index(&self) -> i32 {
        __float_as_int(self.rbounds.min.w)
    }
    #[inline(always)]
    pub fn prim_object(&self) -> i32 {
        __float_as_int(self.rbounds.max.w)
    }
    #[inline(always)]
    pub fn prim_type(&self) -> i32 {
        self.type_
    }
    #[inline(always)]
    pub fn time_from(&self) -> f32 {
        self.time_from
    }
    #[inline(always)]
    pub fn time_to(&self) -> f32 {
        self.time_to
    }
}

/// BVH Range
///
/// Build range used during construction, to indicate the bounds and place in
/// the reference array of a subset of primitives.
#[derive(Clone, Copy, Debug)]
pub(super) struct BVHRange {
    pub bounds: BoundBox,
    pub cent_bounds: BoundBox,
    pub start: usize,
    pub size: usize,
}

impl BVHRange {
    #[inline(always)]
    pub fn end(&self) -> usize {
        self.start + self.size
    }
}

/// BVH Spatial Bin
#[derive(Clone, Copy)]
pub(super) struct BVHSpatialBin {
    pub bounds: BoundBox,
    pub enter: usize,
    pub exit: usize,
}

impl BVHSpatialBin {
    pub const EMPTY: Self = BVHSpatialBin { bounds: BoundBox::empty(), enter: 0, exit: 0 };
}

/// BVH Spatial Storage
///
/// The idea of this storage is have thread-specific storage for the spatial
/// splitters. We can pre-allocate this storage in advance and avoid heavy memory
/// operations during split process.
pub(super) struct BVHSpatialStorage {
    /// Accumulated bounds when sweeping from right to left.
    pub right_bounds: Vec<BoundBox>,

    /// Bins used for histogram when selecting best split plane.
    pub bins: [[BVHSpatialBin; NUM_SPATIAL_BINS]; 3],

    /// Temporary storage for the new references. Used by spatial split to store
    /// new references in before they're getting inserted into actual array,
    pub new_references: Vec<BVHReference>,
}

impl Default for BVHSpatialStorage {
    fn default() -> Self {
        BVHSpatialStorage {
            right_bounds: Vec::new(),
            bins: [[BVHSpatialBin::EMPTY; NUM_SPATIAL_BINS]; 3],
            new_references: Vec::new(),
        }
    }
}
