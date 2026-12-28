/* SPDX-License-Identifier: Apache-2.0 */

//! Finding what a ray hits: traversal of the BVH2 tree (`kernel/bvh`).
//!
//! `scene_intersect` and its relatives live in `bvh.rs`, as in the original's `bvh.h`.

pub mod bvh;
pub mod intersect_filter;
pub mod local;
pub mod nodes;
pub mod shadow_all;
pub mod stack;
pub mod traversal;
pub mod types;
pub mod util;
pub mod volume_all;
