/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `bvh/octree.h` and `bvh/octree.cpp`.
//!
//! The volume octree is used to determine the necessary step size when rendering the volume. One volume per object per
//! shader is built, and a node splits in eight when the density difference inside the node exceeds a certain threshold.
//!
//! Left out: the grid that tells which voxels lie inside a mesh (it needs OpenVDB; without it the original evaluates the
//! whole box as well), and `visualize`.

use render_kernel::bake::bake::kernel_volume_density_evaluate;
use render_kernel::globals::KernelGlobals;
use render_kernel::types::*;
use render_math::*;

use crate::util::task::parallel_map;

struct OctreeNode {
    /// Bounding box of the node.
    bbox: BoundBox,
    /// Depth of the node in the octree.
    depth: i32,
    /// Minimal and maximal volume density inside the node.
    sigma: Extrema<f32>,
    /// None, or eight.
    children: Vec<OctreeNode>,
}

impl OctreeNode {
    fn new(bbox: BoundBox, depth: i32) -> Self {
        OctreeNode { bbox, depth, sigma: Extrema::new(0.0, 0.0), children: Vec::new() }
    }
}

/// What the octree has to know about its volume.
#[derive(Clone, Copy, Debug)]
pub struct OctreeVolume {
    /// Number of the object in the kernel.
    pub object: i32,
    /// Number of the shader, without flags.
    pub shader: i32,
    /// `VolumeManager::is_homogeneous_volume`
    pub is_homogeneous: bool,
    /// `Octree::volume_scale`
    pub scale: f32,
}

pub struct Octree {
    /// Root node.
    root: OctreeNode,
    /// Number of nodes in the octree.
    num_nodes: usize,
}

/// The densities the tree is made of.
struct DensityGrid {
    /// The bounding box of the octree is divided into a regular grid with the same resolution in each
    /// dimension.
    resolution: i32,
    /// Extrema of volume densities in the grid.
    sigmas: Vec<Extrema<f32>>,
    /* Convert from position in object space to grid index space. */
    position_to_index_scale: Float3,
    index_to_position_scale: Float3,
    /// Bounding box min of the octree, used for computing the indices.
    bbox_min: Float3,
    /// Scale the node size so that the octree has the similar subdivision levels in viewport and
    /// final render.
    scale: f32,
}

impl DensityGrid {
    /// Flatten a 3D coordinate in the grid to a 1D index.
    fn flatten_index(&self, x: i32, y: i32, z: i32) -> i32 {
        x + self.resolution * (y + z * self.resolution)
    }

    /// Compute the extrema of all the `sigmas` in a coordinate bounding box defined by `index_min`
    /// and `index_max`.
    fn get_extrema(&self, index_min: Int3, index_max: Int3) -> Extrema<f32> {
        let mut extrema = Extrema::new(FLT_MAX, -FLT_MAX);
        for z in index_min.z..index_max.z {
            for y in index_min.y..index_max.y {
                let row = self.flatten_index(index_min.x, y, z) as usize;
                for sigma in &self.sigmas[row..][..(index_max.x - index_min.x).max(0) as usize] {
                    extrema = merge_extrema(&extrema, sigma);
                }
            }
        }
        extrema
    }

    fn position_to_index(&self, p: Float3) -> Float3 {
        (p - self.bbox_min) * self.position_to_index_scale
    }

    fn position_to_floor_index(&self, p: Float3) -> Int3 {
        let index = round(self.position_to_index(p));
        clamp(make_int3(float_to_int(index.x), float_to_int(index.y), float_to_int(index.z)), 0, self.resolution - 1)
    }

    fn position_to_ceil_index(&self, p: Float3) -> Int3 {
        if any_zero(self.position_to_index_scale) {
            /* Octree with degenerate shape, force max index. */
            return make_int3(self.resolution, self.resolution, self.resolution);
        }
        let index = round(self.position_to_index(p));
        clamp(make_int3(float_to_int(index.x), float_to_int(index.y), float_to_int(index.z)), 1, self.resolution)
    }

    /// Convert from index to the position of the lower left corner of the voxel.
    fn index_to_position(&self, x: i32, y: i32, z: i32) -> Float3 {
        self.bbox_min + make_float3(x as f32, y as f32, z as f32) * self.index_to_position_scale
    }

    /// Whether a node should be split into child nodes.
    fn should_split(&self, node: &mut OctreeNode) -> bool {
        let index_min = self.position_to_floor_index(node.bbox.min);
        let index_max = self.position_to_ceil_index(node.bbox.max);
        node.sigma = self.get_extrema(index_min, index_max);

        let bbox_size = node.bbox.size();
        if any_zero(bbox_size) {
            /* Octree with degenerate shape, can happen for implicit volume. */
            return false;
        }

        /* The threshold is set so that ideally only one sample needs to be taken per node. Value taken
         * from "Volume Rendering for Pixar's Elemental". */
        node.sigma.range() * len(bbox_size) * self.scale > 1.442 && node.depth < VOLUME_OCTREE_MAX_DEPTH
    }

    /// Sample positions inside the grid to evaluate the shader for the density.
    fn evaluate_volume_density(kg: &KernelGlobals, bbox: &BoundBox, volume: &OctreeVolume) -> Self {
        /* For heterogeneous volume, the grid resolution is 2^max_depth in each 3D dimension;
         * for homogeneous volume, only one grid is needed. */
        let resolution = if volume.is_homogeneous { 1 } else { 1 << VOLUME_OCTREE_MAX_DEPTH };
        let index_to_position_scale = bbox.size() / resolution as f32;
        let mut grid = DensityGrid {
            resolution,
            sigmas: Vec::new(),
            position_to_index_scale: safe_divide(one_float3(), index_to_position_scale),
            index_to_position_scale,
            bbox_min: bbox.min,
            scale: volume.scale,
        };

        let voxel_size = grid.index_to_position_scale;
        /* Dilate the voxel in case we miss features at the boundary. */
        let pad = 0.2 * voxel_size;
        let padded_size = voxel_size + pad * 2.0;

        let rows = parallel_map((resolution * resolution) as usize, |row| {
            let (y, z) = (row as i32 % resolution, row as i32 / resolution);
            let voxel = |x| {
                let p = grid.index_to_position(x, y, z);
                let input = [
                    KernelShaderEvalInput {
                        object: volume.object,
                        prim: __float_as_int(p.x - pad.x),
                        u: p.y - pad.y,
                        v: p.z - pad.z,
                    },
                    KernelShaderEvalInput {
                        object: volume.shader,
                        prim: __float_as_int(padded_size.x),
                        u: padded_size.y,
                        v: padded_size.z,
                    },
                ];
                kernel_volume_density_evaluate(kg, &input, grid.flatten_index(x, y, z))
            };
            (0..resolution).map(voxel).collect::<Vec<_>>()
        });
        grid.sigmas = rows.concat();
        grid
    }

    /// Recursively build a node and its child nodes.
    fn recursive_build(&self, node: &mut OctreeNode, num_nodes: &mut usize) {
        if !self.should_split(node) {
            return;
        }

        /* Make the current node an internal node: create bounding boxes for children. */
        *num_nodes += 8;
        let BoundBox { min, max } = node.bbox;
        let center = node.bbox.center();
        node.children = (0..8)
            .map(|i| {
                let t = make_float3((i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32);
                OctreeNode::new(BoundBox::new(mix(min, center, t), mix(center, max, t)), node.depth + 1)
            })
            .collect();

        for child in &mut node.children {
            self.recursive_build(child, num_nodes);
        }
    }
}

impl Octree {
    /// Build the octree according to the volume density.
    pub fn build(kg: &KernelGlobals, bbox: BoundBox, volume: &OctreeVolume) -> Self {
        let grid = DensityGrid::evaluate_volume_density(kg, &bbox, volume);
        Self::build_from(&grid, bbox)
    }

    fn build_from(grid: &DensityGrid, bbox: BoundBox) -> Self {
        let mut root = OctreeNode::new(bbox, 0);
        let mut num_nodes = 1;
        grid.recursive_build(&mut root, &mut num_nodes);
        Octree { root, num_nodes }
    }

    pub fn bbox(&self) -> BoundBox {
        self.root.bbox
    }

    /// Also takes in the density of an instance, for volumes that have the same density everywhere inside.
    pub fn merge_instance(&mut self, instance: &Octree) {
        debug_assert!(self.num_nodes == 1 && instance.num_nodes == 1);
        self.root.sigma = merge_extrema(&self.root.sigma, &instance.root.sigma);
    }

    pub fn get_num_nodes(&self) -> usize {
        self.num_nodes
    }

    /// Convert the octree into an array of nodes for the kernel. The root goes to `child_index`, which is afterwards the
    /// place behind the last node.
    pub fn flatten(&self, knodes: &mut [KernelOctreeNode], child_index: &mut usize) {
        let root_index = *child_index;
        *child_index += 1;
        knodes[root_index].parent = -1;
        Self::flatten_node(knodes, root_index, &self.root, child_index);
    }

    fn flatten_node(
        knodes: &mut [KernelOctreeNode],
        current_index: usize,
        node: &OctreeNode,
        child_index: &mut usize,
    ) {
        knodes[current_index].sigma = node.sigma;

        if node.children.is_empty() {
            knodes[current_index].first_child = -1;
            return;
        }

        let first_child = *child_index;
        knodes[current_index].first_child = first_child as i32;
        *child_index += 8;
        /* Loop through all the children and flatten in breadth-first manner, so that children are
         * stored in contiguous indices. */
        for (i, child) in node.children.iter().enumerate() {
            knodes[first_child + i].parent = current_index as i32;
            Self::flatten_node(knodes, first_child + i, child, child_index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_kernel::pod::Pod;

    /// A tree over densities that are given for a grid of 128 voxels to each side.
    fn tree(density: impl Fn(i32, i32, i32) -> f32, size: f32) -> (Octree, Vec<KernelOctreeNode>) {
        let resolution = 1 << VOLUME_OCTREE_MAX_DEPTH;
        let bbox = BoundBox::new(make_float3(-1.0, 2.0, 0.0), make_float3(size - 1.0, 2.0 + size, size));
        let index_to_position_scale = bbox.size() / resolution as f32;
        let mut sigmas = Vec::new();
        for z in 0..resolution {
            for y in 0..resolution {
                for x in 0..resolution {
                    sigmas.push(Extrema::from_value(density(x, y, z)));
                }
            }
        }
        let grid = DensityGrid {
            resolution,
            sigmas,
            position_to_index_scale: safe_divide(one_float3(), index_to_position_scale),
            index_to_position_scale,
            bbox_min: bbox.min,
            scale: 1.0,
        };
        let octree = Octree::build_from(&grid, bbox);
        let mut nodes = vec![KernelOctreeNode::zeroed(); octree.get_num_nodes()];
        let mut end = 0;
        octree.flatten(&mut nodes, &mut end);
        assert_eq!(end, nodes.len());
        (octree, nodes)
    }

    #[test]
    fn even_density_is_one_node() {
        let (octree, nodes) = tree(|_, _, _| 3.0, 100.0);
        assert_eq!(octree.get_num_nodes(), 1);
        assert_eq!((nodes[0].parent, nodes[0].first_child), (-1, -1));
        assert_eq!((nodes[0].sigma.min, nodes[0].sigma.max), (3.0, 3.0));
    }

    /// Only one voxel is dense: the tree goes down to it along one path, and the density of each node on it holds it.
    #[test]
    fn one_dense_voxel() {
        let dense = (77, 3, 126);
        let (octree, nodes) = tree(|x, y, z| if (x, y, z) == dense { 1000.0 } else { 1.0 }, 10.0);
        assert_eq!(octree.get_num_nodes(), 1 + 8 * VOLUME_OCTREE_MAX_DEPTH as usize);

        let mut node = 0;
        for level in (0..VOLUME_OCTREE_MAX_DEPTH).rev() {
            assert_eq!((nodes[node].sigma.min, nodes[node].sigma.max), (1.0, 1000.0));
            let first_child = nodes[node].first_child as usize;
            let i = (dense.0 >> level & 1) + 2 * (dense.1 >> level & 1) + 4 * (dense.2 >> level & 1);
            for child in 0..8 {
                assert_eq!(nodes[first_child + child].parent, node as i32);
                if child != i as usize {
                    assert_eq!(nodes[first_child + child].first_child, -1);
                    assert_eq!(nodes[first_child + child].sigma.max, 1.0);
                }
            }
            node = first_child + i as usize;
        }
        assert_eq!((nodes[node].first_child, nodes[node].sigma.min), (-1, 1000.0));
    }
}
