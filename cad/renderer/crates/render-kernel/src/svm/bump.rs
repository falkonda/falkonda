/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/bump.h`.

use render_math::*;

use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

/* Bump Eval Nodes */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_enter_bump_eval(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeEnterBumpEval,
) {
    let offset = node.state_offset as u32;

    /* save state */
    stack_store_float3(stack, offset, sd.P);
    stack_store_float(stack, offset + 3, sd.dP);

    /* Set position as if undisplaced. */
    let desc = find_attribute(kg, sd, ATTR_STD_POSITION_UNDISPLACED as u64);

    if is_attribute_found(&desc) {
        let mut attr: Dual3 = primitive_surface_attribute(kg, sd, desc);
        object_position_transform(kg, sd, &mut attr);

        sd.P = attr.val;
        sd.dP = differential_make_compact(attr);

        /* Save the full differential, the compact form isn't enough for svm_node_set_bump. */
        stack_store_float3(stack, offset + 4, attr.dx);
        stack_store_float3(stack, offset + 7, attr.dy);

        /* Set normal as if undisplaced. Note this does not need to be restored,
         * because the bump evaluation will write to sd->N. */
        primitive_normal_set_undisplaced(kg, sd, desc.offset);
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_leave_bump_eval(sd: &mut ShaderData, stack: &SVMStack, node: &SVMNodeLeaveBumpEval) {
    let offset = node.state_offset as u32;

    /* restore state */
    sd.P = stack_load_float3(stack, offset);
    sd.dP = stack_load_float(stack, offset + 3);
}
