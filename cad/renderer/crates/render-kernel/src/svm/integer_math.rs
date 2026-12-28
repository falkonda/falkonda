/* SPDX-FileCopyrightText: 2026 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/integer_math.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Whole numbers that overflow wrap around, as they do on the original's processor. */

pub fn svm_integer_math_divide_floor(a: i32, b: i32) -> i32 {
    let d = a.wrapping_div(b);
    let r = a.wrapping_rem(b);
    if r != 0 { d - ((a < 0) != (b < 0)) as i32 } else { d }
}

pub fn svm_integer_math_gcd(mut a: i32, mut b: i32) -> i32 {
    a = abs(a);
    b = abs(b);
    while b != 0 {
        let t = b;
        b = a.wrapping_rem(b);
        a = t;
    }
    a
}

pub fn svm_integer_math_power(mut base: i32, mut exponent: i32) -> i32 {
    if exponent < 0 {
        if base == 1 || base == -1 {
            return if base < 0 && (exponent & 1) != 0 { -1 } else { 1 };
        }
        return 0;
    }

    let mut result = 1i32;
    while exponent != 0 {
        if (exponent & 1) != 0 {
            result = result.wrapping_mul(base);
        }
        exponent >>= 1;
        base = base.wrapping_mul(base);
    }

    result
}

pub fn svm_integer_math(type_: NodeIntegerMathType, a: i32, b: i32, c: i32) -> i32 {
    match type_ {
        NODE_INTEGER_MATH_ADD => a.wrapping_add(b),
        NODE_INTEGER_MATH_SUBTRACT => a.wrapping_sub(b),
        NODE_INTEGER_MATH_MULTIPLY => a.wrapping_mul(b),
        NODE_INTEGER_MATH_DIVIDE => {
            if b != 0 {
                a.wrapping_div(b)
            } else {
                0
            }
        }
        NODE_INTEGER_MATH_MULTIPLY_ADD => a.wrapping_mul(b).wrapping_add(c),
        NODE_INTEGER_MATH_POWER => svm_integer_math_power(a, b),
        NODE_INTEGER_MATH_FLOORED_MODULO => {
            if b != 0 {
                a.wrapping_rem(b).wrapping_add(b).wrapping_rem(b)
            } else {
                0
            }
        }
        NODE_INTEGER_MATH_ABSOLUTE => abs(a),
        NODE_INTEGER_MATH_MINIMUM => min(a, b),
        NODE_INTEGER_MATH_MAXIMUM => max(a, b),
        NODE_INTEGER_MATH_GCD => svm_integer_math_gcd(a, b),
        NODE_INTEGER_MATH_LCM => {
            let gcd = svm_integer_math_gcd(a, b);
            if gcd != 0 { abs(a.wrapping_div(gcd).wrapping_mul(b)) } else { 0 }
        }
        NODE_INTEGER_MATH_NEGATE => a.wrapping_neg(),
        NODE_INTEGER_MATH_SIGN => (0 < a) as i32 - (a < 0) as i32,
        NODE_INTEGER_MATH_DIVIDE_FLOOR => {
            if b != 0 {
                svm_integer_math_divide_floor(a, b)
            } else {
                0
            }
        }
        NODE_INTEGER_MATH_DIVIDE_CEIL => {
            if b != 0 {
                svm_integer_math_divide_floor(a, b.wrapping_neg()).wrapping_neg()
            } else {
                0
            }
        }
        NODE_INTEGER_MATH_DIVIDE_ROUND => {
            let abs_b = abs(b);
            let sign_b = (0 < b) as i32 - (b < 0) as i32;
            let divide = |a: i32| {
                /* `2 * abs_b` can only be 0 for b = 0 and for the smallest whole number, where the original stops. */
                let twice = abs_b.wrapping_mul(2);
                if twice != 0 { a.wrapping_mul(2).wrapping_add(abs_b).wrapping_div(twice) } else { 0 }
            };
            if a >= 0 {
                return divide(a).wrapping_mul(sign_b);
            }
            divide(a.wrapping_neg()).wrapping_neg().wrapping_mul(sign_b)
        }
        NODE_INTEGER_MATH_MODULO => {
            if b != 0 {
                a.wrapping_rem(b)
            } else {
                0
            }
        }
        _ => 0,
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_integer_math(stack: &mut SVMStack, node: &SVMNodeIntegerMath) {
    let a: i32 = stack_load(stack, node.value1);
    let b: i32 = stack_load(stack, node.value2);
    let c: i32 = stack_load(stack, node.value3);
    let result = svm_integer_math(node.math_type, a, b, c);

    if stack_valid(node.result_offset) {
        stack_store_int(stack, node.result_offset, result);
    }
}
