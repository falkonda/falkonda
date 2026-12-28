/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/megakernel.h`.
//!
//! With a shadow catcher the original runs this for `state` and then for `state + 1`. Here the caller owns both:
//!
//! ```ignore
//! integrator_megakernel(kg, &mut state, Some(&mut state_split), render_buffer);
//! integrator_megakernel(kg, &mut state_split, None, render_buffer);
//! ```

use crate::globals::KernelGlobals;
use crate::integrator::intersect_closest::integrator_intersect_closest;
use crate::integrator::intersect_dedicated_light::integrator_intersect_dedicated_light;
use crate::integrator::intersect_mnee::integrator_intersect_mnee;
use crate::integrator::intersect_shadow::integrator_intersect_shadow;
use crate::integrator::intersect_subsurface::integrator_intersect_subsurface;
use crate::integrator::intersect_volume_stack::integrator_intersect_volume_stack;
use crate::integrator::shade_background::integrator_shade_background;
use crate::integrator::shade_dedicated_light::integrator_shade_dedicated_light;
use crate::integrator::shade_light::{integrator_shade_light_forward, integrator_shade_light_nee};
use crate::integrator::shade_shadow::integrator_shade_shadow;
use crate::integrator::shade_surface::{integrator_shade_surface, integrator_shade_surface_raytrace};
use crate::integrator::shade_volume::{integrator_shade_volume, integrator_shade_volume_ray_marching};
use crate::integrator::state::*;
use crate::types::*;

pub fn integrator_megakernel(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    mut state_split: Option<&mut IntegratorState>,
    render_buffer: &mut [f32],
) {
    /* Each kernel indicates the next kernel to execute, so here we simply
     * have to check what that kernel is and execute it. */
    loop {
        /* Handle any shadow paths before we potentially create more shadow paths. */
        let shadow_queued_kernel = state.shadow.shadow_path.queued_kernel as DeviceKernel;
        if shadow_queued_kernel != 0 {
            match shadow_queued_kernel {
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW => {
                    integrator_intersect_shadow(kg, &mut state.shadow);
                    continue;
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW => {
                    integrator_shade_shadow(kg, &mut state.shadow, render_buffer);
                    continue;
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE => {
                    integrator_shade_light_nee(kg, &mut state.shadow, render_buffer);
                    continue;
                }
                /* The main path goes on first, it finishes the shadow path. */
                DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING => {}
                _ => unreachable!("shadow path queued kernel {shadow_queued_kernel}"),
            }
        }

        /* Handle any AO paths before we potentially create more AO paths. */
        let ao_queued_kernel = state.ao.shadow_path.queued_kernel as DeviceKernel;
        if ao_queued_kernel != 0 {
            match ao_queued_kernel {
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW => integrator_intersect_shadow(kg, &mut state.ao),
                DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW => integrator_shade_shadow(kg, &mut state.ao, render_buffer),
                _ => unreachable!("ambient occlusion path queued kernel {ao_queued_kernel}"),
            }
            continue;
        }

        /* Then handle regular path kernels. */
        let queued_kernel = state.path.queued_kernel as DeviceKernel;
        if queued_kernel != 0 {
            match queued_kernel {
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST => {
                    integrator_intersect_closest(kg, state, state_split.as_deref_mut(), render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND => integrator_shade_background(kg, state, render_buffer),
                DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE => integrator_shade_surface(kg, state, render_buffer),
                DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME => {
                    integrator_shade_volume(kg, state, state_split.as_deref_mut(), render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME_RAY_MARCHING => {
                    integrator_shade_volume_ray_marching(kg, state, state_split.as_deref_mut(), render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE => {
                    integrator_shade_surface_raytrace(kg, state, render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD => {
                    integrator_shade_light_forward(kg, state, render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_SHADE_DEDICATED_LIGHT => {
                    integrator_shade_dedicated_light(kg, state, render_buffer)
                }
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE => integrator_intersect_subsurface(kg, state),
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK => integrator_intersect_volume_stack(kg, state),
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT => integrator_intersect_dedicated_light(kg, state),
                DEVICE_KERNEL_INTEGRATOR_INTERSECT_MNEE => integrator_intersect_mnee(kg, state),
                _ => unreachable!("path queued kernel {queued_kernel}"),
            }
            continue;
        }

        break;
    }
}

/// The same as `integrator_megakernel`, cut into passes for the graphics card: each kernel is called at one place and at
/// most once per pass. On a card many paths go through this in lockstep, and those that want the same kernel do it
/// together, while with the loop above each path would drag the others through its own order of kernels. For one path the
/// order stays the same, and so do all numbers.
///
/// Returns whether there is more to do. The split path follows when the main path is done.
pub fn integrator_megakernel_pass(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    mut state_split: Option<&mut IntegratorState>,
    render_buffer: &mut [f32],
) -> bool {
    let (state, mut state_split) = if is_busy(state) {
        (state, state_split)
    } else if let Some(split) = state_split.take_if(|split| is_busy(split)) {
        (split, None)
    } else {
        return false;
    };

    macro_rules! main {
        ($($kernel:ident)|+ => $run:expr) => {
            if ($(state.path.queued_kernel as DeviceKernel == $kernel)||+) && !has_shadow_work(state) {
                $run
            }
        };
    }
    main!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK => integrator_intersect_volume_stack(kg, state));
    main!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE => integrator_intersect_subsurface(kg, state));
    main!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST =>
        integrator_intersect_closest(kg, state, state_split.as_deref_mut(), render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT => integrator_intersect_dedicated_light(kg, state));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME =>
        integrator_shade_volume(kg, state, state_split.as_deref_mut(), render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME_RAY_MARCHING =>
        integrator_shade_volume_ray_marching(kg, state, state_split.as_deref_mut(), render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_DEDICATED_LIGHT => integrator_shade_dedicated_light(kg, state, render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD => integrator_shade_light_forward(kg, state, render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE => integrator_shade_surface(kg, state, render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE => integrator_shade_surface_raytrace(kg, state, render_buffer));
    main!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_MNEE => integrator_intersect_mnee(kg, state));
    main!(DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND => integrator_shade_background(kg, state, render_buffer));

    /* The ambient occlusion path waits for the shadow path. */
    macro_rules! shadow {
        ($kernel:ident => $run:expr) => {
            let shadow = if shadow_queued(state) != 0 { &mut state.shadow } else { &mut state.ao };
            if shadow.shadow_path.queued_kernel as DeviceKernel == $kernel {
                $run(shadow)
            }
        };
    }
    shadow!(DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW => |shadow| integrator_intersect_shadow(kg, shadow));
    shadow!(DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW => |shadow| integrator_shade_shadow(kg, shadow, render_buffer));
    shadow!(DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE => |shadow| integrator_shade_light_nee(kg, shadow, render_buffer));

    is_busy(state) || state_split.is_some_and(|split| is_busy(split))
}

/// The kernel the shadow path waits for. While it waits for the main path, none.
#[inline(always)]
fn shadow_queued(state: &IntegratorState) -> DeviceKernel {
    match state.shadow.shadow_path.queued_kernel as DeviceKernel {
        DEVICE_KERNEL_INTEGRATOR_SHADOW_PATH_MNEE_PENDING => 0,
        kernel => kernel,
    }
}

#[inline(always)]
fn has_shadow_work(state: &IntegratorState) -> bool {
    shadow_queued(state) != 0 || state.ao.shadow_path.queued_kernel != 0
}

#[inline(always)]
fn is_busy(state: &IntegratorState) -> bool {
    state.path.queued_kernel != 0 || has_shadow_work(state)
}
