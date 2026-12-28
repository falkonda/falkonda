/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/bvh2.h` and `bvh/bvh2.cpp`: BVH2, a typical BVH with each node having two children, and its arrays.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use render_kernel::types::*;
use render_math::*;

use super::build::BVHBuild;
use super::node::{BVHNode, NodeKind};
use super::params::*;

const BVH_NODE_SIZE: usize = 4;

/// Packed BVH
///
/// BVH stored as it will be used for traversal on the rendering device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackedBVH {
    /// BVH nodes storage, one node is 4x four numbers (the bits of ints or floats), and contains two bounding boxes,
    /// and child, triangle or object indexes depending on the node type
    pub nodes: Vec<Float4>,
    /// BVH leaf nodes storage.
    pub leaf_nodes: Vec<Float4>,
    /// object index to BVH node index mapping for instances
    pub object_node: Vec<i32>,
    /// primitive type - triangle or strand
    pub prim_type: Vec<i32>,
    /// Visibility visibilities for primitives.
    pub prim_visibility: Vec<u32>,
    /// mapping from BVH primitive index to true primitive index, as primitives
    /// may be duplicated due to spatial splits. -1 for instances.
    pub prim_index: Vec<i32>,
    /// mapping from BVH primitive index, to the object id of that primitive.
    pub prim_object: Vec<i32>,
    /// Time range of BVH primitive.
    pub prim_time: Vec<Float2>,

    /// index of the root node.
    pub root_index: i32,
}

/// Pack Utility
struct BVHStackEntry<'n> {
    node: &'n BVHNode,
    idx: i32,
}

impl BVHStackEntry<'_> {
    fn encodeIdx(&self) -> i32 {
        if self.node.is_leaf() { !self.idx } else { self.idx }
    }
}

pub struct BVH2 {
    pub params: BVHParams,
    pub pack: PackedBVH,
}

impl BVH2 {
    pub fn new(params: BVHParams) -> Self {
        BVH2 { params, pack: PackedBVH::default() }
    }

    /// Builds the tree. For that of the scene the geometries have to carry theirs if they are instanced. Returns false
    /// when it was canceled; then `pack` is empty.
    pub fn build(&mut self, geometry: &[BVHGeometry], objects: &[BVHObject], cancel: &AtomicBool) -> bool {
        self.pack = PackedBVH::default();

        /* build nodes */
        let Some((root, prims)) = BVHBuild::new(geometry, objects, &self.params, cancel).run() else {
            return false;
        };
        self.pack.prim_type = prims.prim_type;
        self.pack.prim_index = prims.prim_index;
        self.pack.prim_object = prims.prim_object;
        self.pack.prim_time = prims.prim_time;

        /* pack triangles */
        self.pack_primitives(objects);

        /* pack nodes */
        self.pack_nodes(&root, geometry, objects);
        true
    }

    /// Fits the boxes to vertices that have moved, without building the tree again. Only for the tree of a geometry.
    pub fn refit(&mut self, geometry: &[BVHGeometry], objects: &[BVHObject]) {
        assert!(!self.params.top_level, "the tree of the scene is always built again");
        self.pack_primitives(objects);
        self.refit_node(0, self.pack.root_index == -1, geometry, objects);
    }

    fn pack_leaf(&mut self, e: &BVHStackEntry, lo: usize, hi: usize) {
        let mut data = zero_int4();
        if hi - lo == 1 && self.pack.prim_index[lo] == -1 {
            /* object */
            data.x = !(lo as i32);
            data.y = 0;
        } else {
            /* triangle */
            data.x = lo as i32;
            data.y = hi as i32;
        }
        data.z = e.node.visibility as i32;
        if hi != lo {
            data.w = self.pack.prim_type[lo];
        }

        self.pack.leaf_nodes[e.idx as usize] = __int4_as_float4(data);
    }

    fn pack_aligned_inner(&mut self, e: &BVHStackEntry, e0: &BVHStackEntry, e1: &BVHStackEntry) {
        self.pack_aligned_node(
            e.idx as usize,
            &e0.node.bounds,
            &e1.node.bounds,
            e0.encodeIdx(),
            e1.encodeIdx(),
            e0.node.visibility,
            e1.node.visibility,
        );
    }

    fn pack_aligned_node(
        &mut self,
        idx: usize,
        b0: &BoundBox,
        b1: &BoundBox,
        c0: i32,
        c1: i32,
        visibility0: u32,
        visibility1: u32,
    ) {
        let bounds = |dim: usize| {
            make_int4(
                __float_as_int(b0.min[dim]),
                __float_as_int(b1.min[dim]),
                __float_as_int(b0.max[dim]),
                __float_as_int(b1.max[dim]),
            )
        };
        let data = [
            make_int4(
                (visibility0 & !PATH_RAY_VISIBILITY_NODE_UNALIGNED) as i32,
                (visibility1 & !PATH_RAY_VISIBILITY_NODE_UNALIGNED) as i32,
                c0,
                c1,
            ),
            bounds(0),
            bounds(1),
            bounds(2),
        ];

        self.pack.nodes[idx..idx + BVH_NODE_SIZE].copy_from_slice(&data.map(__int4_as_float4));
    }

    fn pack_nodes(&mut self, root: &BVHNode, geometry: &[BVHGeometry], objects: &[BVHObject]) {
        let (num_nodes, num_leaf_nodes) = root.count();
        let num_inner_nodes = num_nodes - num_leaf_nodes;
        let node_size = num_inner_nodes * BVH_NODE_SIZE;
        /* For top level BVH, first merge existing BVH's so we know the offsets. */
        if self.params.top_level {
            self.pack_instances(node_size, num_leaf_nodes, geometry, objects);
        } else {
            self.pack.nodes = vec![zero_float4(); node_size];
            self.pack.leaf_nodes = vec![zero_float4(); num_leaf_nodes];
        }

        let mut nextNodeIdx = 0;
        let mut nextLeafNodeIdx = 0;
        let mut next_idx = |node: &BVHNode| {
            let (next, size) =
                if node.is_leaf() { (&mut nextLeafNodeIdx, 1) } else { (&mut nextNodeIdx, BVH_NODE_SIZE as i32) };
            let idx = *next;
            *next += size;
            idx
        };

        let mut stack = Vec::with_capacity(MAX_DEPTH * 2);
        stack.push(BVHStackEntry { node: root, idx: next_idx(root) });

        while let Some(e) = stack.pop() {
            match &e.node.kind {
                /* leaf node */
                &NodeKind::Leaf { lo, hi } => self.pack_leaf(&e, lo, hi),
                /* inner node */
                NodeKind::Inner(children) => {
                    let e0 = BVHStackEntry { node: &children[0], idx: next_idx(&children[0]) };
                    let e1 = BVHStackEntry { node: &children[1], idx: next_idx(&children[1]) };
                    self.pack_aligned_inner(&e, &e0, &e1);
                    stack.push(e0);
                    stack.push(e1);
                }
            }
        }
        debug_assert!(node_size == nextNodeIdx as usize);
        /* root index to start traversal at, to handle case of single leaf node */
        self.pack.root_index = if root.is_leaf() { -1 } else { 0 };
    }

    fn refit_node(
        &mut self,
        idx: usize,
        leaf: bool,
        geometry: &[BVHGeometry],
        objects: &[BVHObject],
    ) -> (BoundBox, u32) {
        if leaf {
            /* refit leaf node */
            let mut data = __float4_as_int4(self.pack.leaf_nodes[idx]);
            let (bbox, visibility) = self.refit_primitives(data.x as usize, data.y as usize, geometry, objects);
            data.z = visibility as i32;
            self.pack.leaf_nodes[idx] = __int4_as_float4(data);
            return (bbox, visibility);
        }

        let data = __float4_as_int4(self.pack.nodes[idx]);
        let (c0, c1) = (data.z, data.w);
        /* refit inner node, set bbox from children */
        let mut child = |c: i32| self.refit_node((if c < 0 { !c } else { c }) as usize, c < 0, geometry, objects);
        let (bbox0, visibility0) = child(c0);
        let (bbox1, visibility1) = child(c1);

        self.pack_aligned_node(idx, &bbox0, &bbox1, c0, c1, visibility0, visibility1);

        let mut bbox = BoundBox::empty();
        bbox.grow_box(&bbox0);
        bbox.grow_box(&bbox1);
        (bbox, visibility0 | visibility1)
    }

    /// Refit range of primitives.
    fn refit_primitives(
        &self,
        start: usize,
        end: usize,
        geometry: &[BVHGeometry],
        objects: &[BVHObject],
    ) -> (BoundBox, u32) {
        let mut bbox = BoundBox::empty();
        let mut visibility = 0;
        for prim in start..end {
            let ob = &objects[self.pack.prim_object[prim] as usize];
            let mesh = &geometry[ob.geometry];

            /* Triangles, and motion triangles. */
            let num_steps = if mesh.use_motion_blur { mesh.position.len() } else { 1 };
            for attr_step in 0..num_steps {
                let verts = mesh.verts(self.pack.prim_index[prim] as usize, attr_step);
                verts.into_iter().for_each(|v| bbox.grow(v));
            }
            visibility |= ob.visibility_for_tracing;
        }
        (bbox, visibility)
    }

    /* Triangles */

    fn pack_primitives(&mut self, objects: &[BVHObject]) {
        let prims = self.pack.prim_index.iter().zip(&self.pack.prim_object);
        self.pack.prim_visibility = prims
            .map(|(&prim, &tob)| if prim != -1 { objects[tob as usize].visibility_for_tracing } else { 0 })
            .collect();
    }

    /* Pack Instances */

    fn pack_instances(
        &mut self,
        nodes_size: usize,
        leaf_nodes_size: usize,
        geometry: &[BVHGeometry],
        objects: &[BVHObject],
    ) {
        let pack = &mut self.pack;

        /* Adjust primitive index to point to the triangle in the global array, for
         * geometry with transform applied and already in the top level BVH. */
        for (prim_index, &tob) in pack.prim_index.iter_mut().zip(&pack.prim_object) {
            if *prim_index != -1 {
                *prim_index += geometry[objects[tob as usize].geometry].prim_offset;
            }
        }

        /* reserve */
        let mut prim_index_size = pack.prim_index.len();
        let mut total_nodes = nodes_size;
        let mut total_leaf_nodes = leaf_nodes_size;
        for geom in geometry.iter().filter(|geom| geom.is_instanced) {
            let bvh = geom.bvh.expect("an instanced geometry has its own tree");
            prim_index_size += bvh.prim_index.len();
            total_nodes += bvh.nodes.len();
            total_leaf_nodes += bvh.leaf_nodes.len();
        }

        let need_prim_time = self.params.num_motion_triangle_steps > 0;
        pack.prim_index.reserve_exact(prim_index_size - pack.prim_index.len());
        pack.prim_type.reserve_exact(prim_index_size - pack.prim_type.len());
        pack.prim_object.reserve_exact(prim_index_size - pack.prim_object.len());
        pack.prim_visibility.reserve_exact(prim_index_size - pack.prim_visibility.len());
        /* The first ones are for the nodes of the scene, which are written afterwards. */
        pack.nodes = Vec::with_capacity(total_nodes);
        pack.nodes.resize(nodes_size, zero_float4());
        pack.leaf_nodes = Vec::with_capacity(total_leaf_nodes);
        pack.leaf_nodes.resize(leaf_nodes_size, zero_float4());
        pack.object_node = Vec::with_capacity(objects.len());

        let mut geometry_map = HashMap::new();

        /* merge */
        for ob in objects {
            let geom = &geometry[ob.geometry];

            /* We assume that if mesh doesn't need own BVH it was already included
             * into a top-level BVH and no packing here is needed. */
            if !geom.is_instanced {
                pack.object_node.push(0);
                continue;
            }

            /* if mesh already added once, don't add it again, but used set
             * node offset for this object */
            if let Some(&noffset) = geometry_map.get(&ob.geometry) {
                pack.object_node.push(noffset);
                continue;
            }

            let bvh = geom.bvh.expect("an instanced geometry has its own tree");

            /* offsets of instanced BVH data in global array */
            let prim_offset = pack.prim_index.len() as i32;
            let noffset = pack.nodes.len() as i32;
            let noffset_leaf = pack.leaf_nodes.len() as i32;

            /* fill in node indexes for instances */
            let object_node = if bvh.root_index == -1 { -noffset_leaf - 1 } else { noffset };
            pack.object_node.push(object_node);
            geometry_map.insert(ob.geometry, object_node);

            /* merge primitive, object and triangle indexes */
            pack.prim_index.extend(bvh.prim_index.iter().map(|prim| prim + geom.prim_offset));
            pack.prim_type.extend_from_slice(&bvh.prim_type);
            pack.prim_visibility.extend_from_slice(&bvh.prim_visibility);
            pack.prim_object.resize(pack.prim_index.len(), 0); // unused for instances
            if need_prim_time {
                /* Kept as long as the others, also where a tree has no times. */
                pack.prim_time.resize(prim_offset as usize, Float2::default());
                pack.prim_time.extend_from_slice(&bvh.prim_time);
            }

            /* merge nodes */
            pack.leaf_nodes.extend(bvh.leaf_nodes.iter().map(|&data| {
                let data = __float4_as_int4(data);
                __int4_as_float4(make_int4(data.x + prim_offset, data.y + prim_offset, data.z, data.w))
            }));

            for node in bvh.nodes.chunks_exact(BVH_NODE_SIZE) {
                /* Modify offsets into arrays */
                let mut data = __float4_as_int4(node[0]);
                data.z += if data.z < 0 { -noffset_leaf } else { noffset };
                data.w += if data.w < 0 { -noffset_leaf } else { noffset };
                pack.nodes.push(__int4_as_float4(data));
                pack.nodes.extend_from_slice(&node[1..]);
            }
        }

        /* The original also keeps room for trees that no object uses. */
        pack.prim_index.resize(prim_index_size, 0);
        pack.prim_type.resize(prim_index_size, 0);
        pack.prim_object.resize(prim_index_size, 0);
        pack.prim_visibility.resize(prim_index_size, 0);
        if need_prim_time {
            pack.prim_time.resize(prim_index_size, Float2::default());
        }
        pack.nodes.resize(total_nodes, zero_float4());
        pack.leaf_nodes.resize(total_leaf_nodes, zero_float4());
    }
}
