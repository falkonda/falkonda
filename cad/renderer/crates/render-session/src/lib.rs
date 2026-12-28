//! Threads, buffers, adaptive sampling and passes of Cycles (src/session, src/integrator), ported to Rust.
//!
//! `PathTrace` renders a scene: `setup`, then `run`, then `get_pass_pixels`. A program with a window calls
//! `render_scheduler.get_render_work` and `render` itself, and sets the camera to `camera_resolution` before each step.

#![deny(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types)]

pub mod adaptive_sampling;
pub mod buffers;
pub mod pass_accessor;
pub mod path_trace;
pub mod path_trace_work_cpu;
pub mod render_scheduler;
