/* SPDX-License-Identifier: Apache-2.0 */

//! Building the trees of densities for volumes (`Octree`), and the tree that rays are traced through (`src/bvh`): BVH2 with object binning or with spatial splits.
//!
//! ```ignore
//! let mut bvh = BVH2::new(BVHParams { top_level: true, ..Default::default() });
//! bvh.build(&geometry, &objects, &cancel);     // bvh.pack holds the arrays of the kernel
//! ```
//!
//! Each geometry that is instanced gets a tree of its own first, then the scene gets one over all objects, which takes
//! those in. What the builder needs to know about geometry and objects stands in `BVHGeometry` and `BVHObject`.
//!
//! Left out: Embree and the trees of graphics cards, and everything for curves and points. Oriented boxes
//! (`unaligned.cpp`) exist for curves only: for triangles the original always takes the identity as their space, and it
//! only asks when the scene has curves.

mod binning;
mod build;
mod bvh2;
mod node;
mod octree;
mod params;
mod sort;
mod split;
mod threads;

pub use bvh2::{BVH2, PackedBVH};
pub use octree::{Octree, OctreeVolume};
pub use params::{BVHGeometry, BVHObject, BVHParams};
