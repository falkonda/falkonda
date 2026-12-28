/* SPDX-License-Identifier: Apache-2.0 */

//! The scene as the user of the renderer describes it (`src/scene` of the original), and how it becomes the arrays the
//! kernel reads.

pub mod attribute;
pub mod background;
pub mod camera;
pub mod constant_fold;
pub mod devicescene;
pub mod film;
pub mod geometry;
mod geometry_attributes;
mod geometry_mesh;
pub mod image;
pub mod integrator;
pub mod light;
pub mod light_tree;
pub mod mesh;
mod mesh_displace;
pub mod node_list;
pub mod object;
pub mod particles;
pub mod pass;
pub mod scene;
pub mod scene_attributes;
pub mod shader;
pub mod shader_graph;
mod shader_node_types;
pub mod shader_nodes;
mod shader_reads;
pub mod shader_tables;
pub mod svm;
pub mod tables;
pub mod tabulated_sobol;
pub mod volume;

pub use node_list::{NodeId, NodeList};
pub use scene::{MotionType, Scene, SceneError, SceneParams};
