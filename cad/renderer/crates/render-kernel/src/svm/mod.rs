/* SPDX-License-Identifier: Apache-2.0 */

//! The shader machine: it runs the nodes of a material one after the other (`kernel/svm`).
//!
//! A node's function gets its struct (`svm_node_get`), the stack, and `sd`. `State` is the path the shader runs for, see
//! `IntegratorGenericState`. A node that this port does not have must be refused before the render (`support.rs`), and
//! panic in the machine.

pub mod ao;
pub mod aov;
pub mod attribute;
pub mod bevel;
pub mod blackbody;
pub mod boolean_math;
pub mod brick;
pub mod brightness;
pub mod bump;
pub mod camera;
pub mod checker;
pub mod clamp;
pub mod closure;
pub mod color_util;
pub mod convert;
pub mod displace;
pub mod fractal_noise;
pub mod fresnel;
pub mod gabor;
pub mod gamma;
pub mod geometry;
pub mod gradient;
pub mod hsv;
pub mod ies;
pub mod image;
pub mod integer_math;
pub mod invert;
pub mod light_path;
pub mod magic;
pub mod map_range;
pub mod mapping;
pub mod mapping_util;
pub mod math;
pub mod math_util;
pub mod mix;
pub mod node_types;
pub mod noise;
pub mod noisetex;
pub mod normal;
pub mod radial_tiling;
pub mod radial_tiling_shared;
pub mod ramp;
pub mod ramp_util;
pub mod raycast;
pub mod scene_time;
pub mod sepcomb_color;
pub mod sepcomb_vector;
pub mod sky;
pub mod stack;
pub mod svm;
pub mod tex_coord;
pub mod types;
pub mod util;
pub mod value;
pub mod vector_rotate;
pub mod vector_transform;
pub mod voronoi;
pub mod wave;
pub mod wavelength;
pub mod white_noise;
pub mod wireframe;
