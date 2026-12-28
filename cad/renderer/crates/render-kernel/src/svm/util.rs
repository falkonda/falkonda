/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/util.h`.
//!
//! `stack_load` and `stack_store` are overloaded in the original. Here the wanted type picks the function:
//! `stack_load::<Dual3, _>(stack, node.vector)` or `let v: Dual3 = stack_load(stack, node.vector);`.

use render_math::*;

use crate::generic::Float3Type;
use crate::globals::KernelGlobals;
use crate::pod::{Pod, cast_ref};
use crate::svm::types::*;
use crate::types::*;

pub use crate::svm::stack::SVMStack;

#[inline(always)]
pub fn stack_load_float(stack: &SVMStack, a: impl Into<u32>) -> f32 {
    let [f] = stack.load(a.into());
    f
}

#[inline(always)]
pub fn stack_load_float_default(stack: &SVMStack, a: impl Into<u32>, value: f32) -> f32 {
    let a = a.into();
    if a == SVM_STACK_INVALID as u32 { value } else { stack_load_float(stack, a) }
}

#[inline(always)]
pub fn stack_load_float3(stack: &SVMStack, a: impl Into<u32>) -> Float3 {
    let [x, y, z] = stack.load(a.into());
    make_float3(x, y, z)
}

#[inline(always)]
pub fn stack_load_float3_default(stack: &SVMStack, a: impl Into<u32>, value: Float3) -> Float3 {
    let a = a.into();
    if a == SVM_STACK_INVALID as u32 { value } else { stack_load_float3(stack, a) }
}

#[inline(always)]
pub fn stack_load_int(stack: &SVMStack, a: impl Into<u32>) -> i32 {
    __float_as_int(stack_load_float(stack, a))
}

/// Something of type `Self` that is found on the stack through `V`: an offset (`u32` or `u8`) or an input of a node, which is
/// an offset or a constant.
pub trait StackLoad<V>: Copy {
    fn load(stack: &SVMStack, v: V) -> Self;
}

#[inline(always)]
pub fn stack_load<T: StackLoad<V>, V>(stack: &SVMStack, v: V) -> T {
    T::load(stack, v)
}

impl StackLoad<u32> for f32 {
    #[inline(always)]
    fn load(stack: &SVMStack, a: u32) -> Self {
        stack_load_float(stack, a)
    }
}

impl StackLoad<u32> for Float3 {
    #[inline(always)]
    fn load(stack: &SVMStack, a: u32) -> Self {
        stack_load_float3(stack, a)
    }
}

impl StackLoad<u32> for Dual1 {
    #[inline(always)]
    fn load(stack: &SVMStack, a: u32) -> Self {
        Dual1::new(stack_load_float(stack, a), stack_load_float(stack, a + 1), stack_load_float(stack, a + 2))
    }
}

impl StackLoad<u32> for Dual3 {
    #[inline(always)]
    fn load(stack: &SVMStack, a: u32) -> Self {
        Dual3::new(stack_load_float3(stack, a), stack_load_float3(stack, a + 3), stack_load_float3(stack, a + 6))
    }
}

/// Offsets in nodes are bytes.
impl<T: StackLoad<u32>> StackLoad<SVMStackOffset> for T {
    #[inline(always)]
    fn load(stack: &SVMStack, a: SVMStackOffset) -> Self {
        stack_load(stack, a as u32)
    }
}

/* Load SVMInputFloat, SVMInputFloat3 and SVMInputInt: Either from stack or constant. */

#[inline(always)]
fn is_stack_offset(bits: u32) -> bool {
    (bits >> 8) == (SVM_INPUT_STACK_OFFSET_MASK >> 8)
}

impl StackLoad<SVMInputFloat> for f32 {
    #[inline(always)]
    fn load(stack: &SVMStack, v: SVMInputFloat) -> Self {
        if is_stack_offset(v.bits) {
            return stack_load_float(stack, v.bits & 0xFF);
        }
        __uint_as_float(v.bits)
    }
}

impl StackLoad<SVMInputFloat3> for Float3 {
    #[inline(always)]
    fn load(stack: &SVMStack, v: SVMInputFloat3) -> Self {
        if is_stack_offset(v.x.bits) {
            return stack_load_float3(stack, v.x.bits & 0xFF);
        }
        make_float3(__uint_as_float(v.x.bits), __uint_as_float(v.y.bits), __uint_as_float(v.z.bits))
    }
}

impl StackLoad<SVMInputInt> for i32 {
    #[inline(always)]
    fn load(stack: &SVMStack, v: SVMInputInt) -> Self {
        if v.offset == SVM_STACK_INVALID {
            return v.value;
        }
        stack_load_int(stack, v.offset as u32)
    }
}

impl StackLoad<SVMInputFloat> for Dual1 {
    #[inline(always)]
    fn load(stack: &SVMStack, v: SVMInputFloat) -> Self {
        if is_stack_offset(v.bits) {
            return stack_load(stack, v.bits & 0xFF);
        }
        Dual1::from_val(__uint_as_float(v.bits))
    }
}

impl StackLoad<SVMInputFloat3> for Dual3 {
    #[inline(always)]
    fn load(stack: &SVMStack, v: SVMInputFloat3) -> Self {
        if is_stack_offset(v.x.bits) {
            return stack_load(stack, v.x.bits & 0xFF);
        }
        Dual3::from_val(make_float3(__uint_as_float(v.x.bits), __uint_as_float(v.y.bits), __uint_as_float(v.z.bits)))
    }
}

#[inline(always)]
pub fn stack_store_float(stack: &mut SVMStack, a: impl Into<u32>, f: f32) {
    stack.store(a.into(), [f]);
}

#[inline(always)]
pub fn stack_store_float3(stack: &mut SVMStack, a: impl Into<u32>, f: Float3) {
    stack.store(a.into(), [f.x, f.y, f.z]);
}

#[inline(always)]
pub fn stack_store_int(stack: &mut SVMStack, a: impl Into<u32>, i: i32) {
    stack.store(a.into(), [__int_as_float(i)]);
}

pub trait StackStore: Copy {
    fn store(self, stack: &mut SVMStack, a: u32);
}

#[inline(always)]
pub fn stack_store<T: StackStore>(stack: &mut SVMStack, a: impl Into<u32>, f: T) {
    f.store(stack, a.into());
}

impl StackStore for f32 {
    #[inline(always)]
    fn store(self, stack: &mut SVMStack, a: u32) {
        stack_store_float(stack, a, self);
    }
}

impl StackStore for Float3 {
    #[inline(always)]
    fn store(self, stack: &mut SVMStack, a: u32) {
        stack_store_float3(stack, a, self);
    }
}

impl StackStore for Dual1 {
    #[inline(always)]
    fn store(self, stack: &mut SVMStack, a: u32) {
        stack_store_float(stack, a, self.val);
        stack_store_float(stack, a + 1, self.dx);
        stack_store_float(stack, a + 2, self.dy);
    }
}

impl StackStore for Dual3 {
    #[inline(always)]
    fn store(self, stack: &mut SVMStack, a: u32) {
        stack_store_float3(stack, a, self.val);
        stack_store_float3(stack, a + 3, self.dx);
        stack_store_float3(stack, a + 6, self.dy);
    }
}

#[inline(always)]
pub fn stack_valid(a: impl Into<u32>) -> bool {
    a.into() != SVM_STACK_INVALID as u32
}

/* Reading nodes: the nodes of a shader lie one after the other in `svm_nodes`, each as large as its struct. */

/// Reads the node at `offset` in place and moves `offset` behind it.
#[inline(always)]
pub fn svm_node_get<'a, T: Pod>(kg: &KernelGlobals<'a>, offset: &mut i32) -> &'a T {
    const { assert!(size_of::<T>().is_multiple_of(size_of::<u32>())) };
    let nodes: &'a [u32] = kg.svm_nodes;
    let node = cast_ref(&nodes[*offset as usize..]);
    *offset += (size_of::<T>() / size_of::<u32>()) as i32;
    node
}

#[inline(always)]
pub fn svm_node_get_data_float4(kg: &KernelGlobals, offset: i32) -> Float4 {
    let data = &kg.svm_nodes[offset as usize..offset as usize + 4];
    make_float4(__uint_as_float(data[0]), __uint_as_float(data[1]), __uint_as_float(data[2]), __uint_as_float(data[3]))
}

/* Derivatives of the shading position and the incoming direction. */

#[inline(always)]
pub fn dPdx(sd: &ShaderData) -> Float3 {
    sd.dPdu * sd.du.dx + sd.dPdv * sd.dv.dx
}

#[inline(always)]
pub fn dPdy(sd: &ShaderData) -> Float3 {
    sd.dPdu * sd.du.dy + sd.dPdv * sd.dv.dy
}

#[inline(always)]
pub fn shading_position<T: Float3Type>(sd: &ShaderData) -> T {
    if T::IS_DUAL { T::new(sd.P, dPdx(sd), dPdy(sd)) } else { T::from_val(sd.P) }
}

#[inline(always)]
pub fn shading_incoming<T: Float3Type>(sd: &ShaderData) -> T {
    if T::IS_DUAL {
        let mut dIdx = zero_float3();
        let mut dIdy = zero_float3();
        make_orthonormals(sd.wi, &mut dIdx, &mut dIdy);
        T::new(sd.wi, sd.dI * dIdx, sd.dI * dIdy)
    } else {
        T::from_val(sd.wi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_are_offsets_or_constants() {
        let mut stack = SVMStack::new();
        stack_store(
            &mut stack,
            4u32,
            Dual3::new(make_float3(1.0, 2.0, 3.0), make_float3(4.0, 5.0, 6.0), make_float3(7.0, 8.0, 9.0)),
        );
        assert_eq!(stack.to_array()[4..13], [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);

        let offset = SVMInputFloat { bits: SVM_INPUT_STACK_OFFSET_MASK | 5 };
        let constant = SVMInputFloat { bits: 0.5f32.to_bits() };
        assert_eq!(stack_load::<f32, _>(&stack, offset), 2.0);
        assert_eq!(stack_load::<f32, _>(&stack, constant), 0.5);
        assert_eq!(stack_load::<Dual1, _>(&stack, offset), Dual1::new(2.0, 3.0, 4.0));
        assert_eq!(stack_load::<Dual1, _>(&stack, constant), Dual1::new(0.5, 0.0, 0.0));

        let v = SVMInputFloat3 { x: offset, y: constant, z: constant };
        assert_eq!(stack_load::<Float3, _>(&stack, v).x, 2.0);
        assert_eq!(stack_load::<Dual3, _>(&stack, v).dy.z, 10.0 - 10.0);
        let v = SVMInputFloat3 { x: constant, y: constant, z: constant };
        assert_eq!(stack_load::<Dual3, _>(&stack, v).val.y, 0.5);

        stack_store_int(&mut stack, 200u32, -3);
        assert_eq!(stack_load_int(&stack, 200u32), -3);
        assert_eq!(stack_load_float_default(&stack, SVM_STACK_INVALID as u32, 8.0), 8.0);
        assert!(!stack_valid(SVM_STACK_INVALID as u32) && stack_valid(0u32));
    }

    #[test]
    fn nodes_are_read_one_after_the_other() {
        let nodes = [1, 2, 3, 1.5f32.to_bits(), 9];
        let kg = KernelGlobals { svm_nodes: &nodes, ..KernelGlobals::new() };
        let mut offset = 1;
        assert_eq!(svm_node_get::<Uint3>(&kg, &mut offset).z, 1.5f32.to_bits());
        assert_eq!(offset, 4);
        assert_eq!(*svm_node_get::<u32>(&kg, &mut offset), 9);
        assert_eq!(offset, 5);
    }
}
