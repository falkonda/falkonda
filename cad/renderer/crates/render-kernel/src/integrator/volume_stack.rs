/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/volume_stack.h`.
//!
//! The functions that the original has for a path and a shadow path (`template<bool shadow, ..>`) take either here.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_util::*;
use crate::kernel_data_fetch;
use crate::types::*;

/* Volume Stack
 *
 * This is an array of object/shared ID's that the current segment of the path
 * is inside of. */

#[inline(always)]
pub fn volume_stack_read<State: IntegratorGenericState>(state: &State, i: i32) -> VolumeStack {
    state.volume_stack()[i as usize]
}

#[inline(always)]
pub fn volume_stack_write<State: IntegratorGenericState>(state: &mut State, i: i32, entry: VolumeStack) {
    state.volume_stack_mut()[i as usize] = entry;
}

#[inline]
pub fn volume_stack_exit<State: IntegratorGenericState>(state: &mut State, exit_i: i32) {
    /* Get size of the volume stack. */
    let mut i = exit_i;
    loop {
        if volume_stack_read(state, i + 1).shader == SHADER_NONE {
            break;
        }
        i += 1;
    }

    if exit_i != i {
        /* Swap the last entry and the exit entry. */
        let entry = volume_stack_read(state, i);
        volume_stack_write(state, exit_i, entry);
    }

    /* Write sentinel value. */
    volume_stack_write(state, i, VolumeStack { object: OBJECT_NONE, shader: SHADER_NONE });
}

pub fn volume_stack_enter_exit<State: IntegratorGenericState>(kg: &KernelGlobals, state: &mut State, sd: &ShaderData) {
    /* todo: we should have some way for objects to indicate if they want the
     * world shader to work inside them. excluding it by default is problematic
     * because non-volume objects can't be assumed to be closed manifolds */
    if (sd.shader_flag & SD_HAS_VOLUME) == 0 {
        return;
    }

    let mut i = 0;
    if (sd.runtime_flag & SR_BACKFACING) != 0 {
        /* Exit volume object: remove from stack. */
        loop {
            let entry = volume_stack_read(state, i);
            if entry.shader == SHADER_NONE {
                break;
            }

            if entry.object == sd.object && entry.shader == sd.shader {
                volume_stack_exit(state, i);
                return;
            }
            i += 1;
        }
    } else {
        /* Enter volume object: add to stack. */
        loop {
            let entry = volume_stack_read(state, i);
            if entry.shader == SHADER_NONE {
                break;
            }

            /* Already in the stack? then we have nothing to do. */
            if entry.object == sd.object && entry.shader == sd.shader {
                return;
            }
            i += 1;
        }

        /* If we exceed the stack limit, ignore. */
        if i as u32 >= kg.data.volume_stack_size.wrapping_sub(1) {
            return;
        }

        /* Add to the end of the stack. */
        volume_stack_write(state, i, VolumeStack { object: sd.object, shader: sd.shader });
        volume_stack_write(state, i + 1, VolumeStack { object: OBJECT_NONE, shader: SHADER_NONE });
    }
}

/// Clean stack after the last bounce.
///
/// It is expected that all volumes are closed manifolds, so at the time when ray
/// hits nothing (for example, it is a last bounce which goes to environment) the
/// only expected volume in the stack is the world's one. All the rest volume
/// entries should have been exited already.
///
/// This isn't always true because of ray intersection precision issues, which
/// could lead us to an infinite non-world volume in the stack, causing render
/// artifacts.
///
/// Use this function after the last bounce to get rid of all volumes apart from
/// the world's one after the last bounce to avoid render artifacts.
#[inline]
pub fn volume_stack_clean(kg: &KernelGlobals, state: &mut IntegratorState) {
    if kg.data.background.volume_shader != SHADER_NONE {
        /* Keep the world's volume in stack. */
        state.volume_stack[1].shader = SHADER_NONE;
    } else {
        state.volume_stack[0].shader = SHADER_NONE;
    }
}

/// `volume_is_homogeneous(kg, entry)`: Check if the volume is homogeneous by checking if the shader flag is set or if
/// volume attributes are needed.
#[inline]
pub fn volume_is_homogeneous(kg: &KernelGlobals, entry: &VolumeStack) -> bool {
    let shader_flag = kernel_data_fetch!(kg, shaders, entry.shader & SHADER_MASK).flags;

    if (shader_flag & SD_HETEROGENEOUS_VOLUME) != 0 {
        return false;
    }

    if (shader_flag & SD_NEED_VOLUME_ATTRIBUTES) != 0 {
        let object = entry.object;
        if object == kg.data.background.object_index {
            /* Volume attributes for world is not supported. */
            return true;
        }

        let object_flag = kernel_data_fetch!(kg, object_flag, object);
        if (object_flag & SD_OBJECT_HAS_VOLUME_ATTRIBUTES) != 0 {
            /* If both the shader and the object needs volume attributes, the volume is heterogeneous. */
            return false;
        }
    }

    true
}

/// `volume_is_homogeneous<shadow>(kg, state)`: whether all volumes of the stack are.
#[inline]
pub fn volume_stack_is_homogeneous<State: IntegratorGenericState>(kg: &KernelGlobals, state: &State) -> bool {
    state
        .volume_stack()
        .iter()
        .take_while(|entry| entry.shader != SHADER_NONE)
        .all(|entry| volume_is_homogeneous(kg, entry))
}

pub fn volume_stack_step_size<State: IntegratorGenericState>(kg: &KernelGlobals, state: &State) -> f32 {
    debug_assert!(kg.data.integrator.volume_ray_marching != 0);

    let mut step_size = FLT_MAX;

    for entry in state.volume_stack().iter().take_while(|entry| entry.shader != SHADER_NONE) {
        if !volume_is_homogeneous(kg, entry) {
            let object_step_size = kernel_data_fetch!(kg, volume_step_size, entry.object);
            step_size = fminf(object_step_size, step_size);
        }
    }

    step_size
}

pub type VolumeSampleMethod = i32;
pub const VOLUME_SAMPLE_NONE: VolumeSampleMethod = 0;
pub const VOLUME_SAMPLE_DISTANCE: VolumeSampleMethod = 1 << 0;
pub const VOLUME_SAMPLE_EQUIANGULAR: VolumeSampleMethod = 1 << 1;
pub const VOLUME_SAMPLE_MIS: VolumeSampleMethod = VOLUME_SAMPLE_DISTANCE | VOLUME_SAMPLE_EQUIANGULAR;

pub fn volume_stack_sample_method(kg: &KernelGlobals, state: &IntegratorState) -> VolumeSampleMethod {
    let mut method = VOLUME_SAMPLE_NONE;

    for entry in state.volume_stack.iter().take_while(|entry| entry.shader != SHADER_NONE) {
        let shader_flag = kernel_data_fetch!(kg, shaders, entry.shader & SHADER_MASK).flags;

        if (shader_flag & SD_VOLUME_MIS) != 0 {
            /* Multiple importance sampling. */
            return VOLUME_SAMPLE_MIS;
        } else if (shader_flag & SD_VOLUME_EQUIANGULAR) != 0 {
            /* Distance + equiangular sampling -> multiple importance sampling. */
            if method == VOLUME_SAMPLE_DISTANCE {
                return VOLUME_SAMPLE_MIS;
            }

            /* Only equiangular sampling. */
            method = VOLUME_SAMPLE_EQUIANGULAR;
        } else {
            /* Distance + equiangular sampling -> multiple importance sampling. */
            if method == VOLUME_SAMPLE_EQUIANGULAR {
                return VOLUME_SAMPLE_MIS;
            }

            /* Distance sampling only. */
            method = VOLUME_SAMPLE_DISTANCE;
        }
    }

    method
}
