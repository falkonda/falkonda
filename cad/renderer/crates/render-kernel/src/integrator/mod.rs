/* SPDX-License-Identifier: Apache-2.0 */

//! The steps of a path (`kernel/integrator`).
//!
//! Left out: `guiding.h` (path guiding), `init_from_bake.h`.

pub mod displacement_shader;
pub mod init_from_camera;
pub mod intersect_closest;
pub mod intersect_dedicated_light;
pub mod intersect_mnee;
pub mod intersect_shadow;
pub mod intersect_subsurface;
pub mod intersect_volume_stack;
pub mod megakernel;
pub mod mnee;
pub mod path_state;
pub mod shade_background;
pub mod shade_dedicated_light;
pub mod shade_light;
pub mod shade_shadow;
pub mod shade_surface;
pub mod shade_volume;
pub mod shadow_catcher;
pub mod shadow_linking;
pub mod state;
pub mod state_flow;
pub mod state_util;
pub mod subsurface;
pub mod subsurface_disk;
pub mod subsurface_random_walk;
pub mod surface_shader;
pub mod volume_shader;
pub mod volume_stack;
