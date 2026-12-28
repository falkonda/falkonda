/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/displacement_shader.h`.

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::svm::svm::svm_eval_nodes;
use crate::svm::types::SHADER_TYPE_DISPLACEMENT;
use crate::types::*;

pub fn displacement_shader_eval<State: IntegratorGenericState>(kg: &KernelGlobals, state: &State, sd: &mut ShaderData) {
    sd.lcg_state = 0;
    sd.num_closure = 0;
    sd.num_closure_left = 0;

    /* this will modify sd->P */
    svm_eval_nodes::<KERNEL_FEATURE_NODE_MASK_DISPLACEMENT, SHADER_TYPE_DISPLACEMENT, _>(
        kg,
        state,
        sd,
        &mut [],
        PATH_RAY_VISIBILITY_NONE,
        PATH_RAY_FLAG_NONE,
    );
}
