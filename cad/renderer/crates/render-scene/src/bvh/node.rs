/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `bvh/node.h` and `bvh/node.cpp`: the tree while it is built. The times of the nodes are left out, only
//! wider trees than BVH2 use them.

use render_math::BoundBox;

pub(super) struct BVHNode {
    pub bounds: BoundBox,
    pub visibility: u32,
    pub kind: NodeKind,
}

pub(super) enum NodeKind {
    Inner(Box<[BVHNode; 2]>),
    /// Primitives from `lo` up to but without `hi`.
    Leaf {
        lo: usize,
        hi: usize,
    },
}

impl BVHNode {
    /// `InnerNode`; its visibility is that of both children together (`update_visibility`).
    pub fn inner(bounds: BoundBox, child0: BVHNode, child1: BVHNode) -> Self {
        BVHNode {
            bounds,
            visibility: child0.visibility | child1.visibility,
            kind: NodeKind::Inner(Box::new([child0, child1])),
        }
    }

    /// `LeafNode`
    pub fn leaf(bounds: BoundBox, visibility: u32, lo: usize, hi: usize) -> Self {
        BVHNode { bounds, visibility, kind: NodeKind::Leaf { lo, hi } }
    }

    pub fn is_leaf(&self) -> bool {
        matches!(self.kind, NodeKind::Leaf { .. })
    }

    /// `getSubtreeSize(BVH_STAT_NODE_COUNT)` and `(BVH_STAT_LEAF_COUNT)`
    pub fn count(&self) -> (usize, usize) {
        match &self.kind {
            NodeKind::Leaf { .. } => (1, 1),
            NodeKind::Inner(children) => {
                let ((nodes0, leaves0), (nodes1, leaves1)) = (children[0].count(), children[1].count());
                (nodes0 + nodes1 + 1, leaves0 + leaves1)
            }
        }
    }

    /// Moves the primitives of all leaves by `offset`.
    pub fn shift(&mut self, offset: usize) {
        match &mut self.kind {
            NodeKind::Leaf { lo, hi } => {
                *lo += offset;
                *hi += offset;
            }
            NodeKind::Inner(children) => children.iter_mut().for_each(|child| child.shift(offset)),
        }
    }
}
