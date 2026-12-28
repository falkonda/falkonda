/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/math_util.h`.

use render_math::*;

use crate::closure::volume_util::*;
use crate::generic::{Float3Type, ScalarType};
use crate::svm::types::*;
use crate::tables::*;

/// `svm_vector_math<Float3Type, FloatType>`: `Float3` or `Dual3`.
pub trait VectorMath: Float3Type {
    fn svm_vector_math(
        value: &mut Self::Scalar,
        vector: &mut Self,
        type_: NodeVectorMathType,
        a: Self,
        b: Self,
        c: Self,
        param1: Self::Scalar,
    );
}

#[inline(always)]
pub fn svm_vector_math<T: VectorMath>(
    value: &mut T::Scalar,
    vector: &mut T,
    type_: NodeVectorMathType,
    a: T,
    b: T,
    c: T,
    param1: T::Scalar,
) {
    T::svm_vector_math(value, vector, type_, a, b, c, param1);
}

macro_rules! vector_math {
    ($($T:ty)+) => {$(
        impl VectorMath for $T {
            fn svm_vector_math(
                value: &mut Self::Scalar,
                vector: &mut Self,
                type_: NodeVectorMathType,
                a: Self,
                b: Self,
                c: Self,
                param1: Self::Scalar,
            ) {
                match type_ {
                    NODE_VECTOR_MATH_ADD => *vector = a + b,
                    NODE_VECTOR_MATH_SUBTRACT => *vector = a - b,
                    NODE_VECTOR_MATH_MULTIPLY => *vector = a * b,
                    NODE_VECTOR_MATH_DIVIDE => *vector = safe_divide(a, b),
                    NODE_VECTOR_MATH_CROSS_PRODUCT => *vector = cross(a, b),
                    NODE_VECTOR_MATH_PROJECT => *vector = project(a, b),
                    NODE_VECTOR_MATH_REFLECT => *vector = reflect(a, safe_normalize(b)),
                    NODE_VECTOR_MATH_REFRACT => *vector = refract(a, safe_normalize(b), param1),
                    NODE_VECTOR_MATH_FACEFORWARD => *vector = faceforward(a, b, c),
                    NODE_VECTOR_MATH_MULTIPLY_ADD => *vector = a * b + c,
                    NODE_VECTOR_MATH_DOT_PRODUCT => *value = dot(a, b),
                    NODE_VECTOR_MATH_DISTANCE => *value = distance(a, b),
                    NODE_VECTOR_MATH_LENGTH => *value = len(a),
                    NODE_VECTOR_MATH_SCALE => *vector = a * param1,
                    NODE_VECTOR_MATH_NORMALIZE => *vector = safe_normalize(a),
                    NODE_VECTOR_MATH_SNAP => *vector = floor(safe_divide(a, b)) * b,
                    NODE_VECTOR_MATH_ROUND => *vector = floor(a + 0.5f32),
                    NODE_VECTOR_MATH_FLOOR => *vector = floor(a),
                    NODE_VECTOR_MATH_CEIL => *vector = ceil(a),
                    NODE_VECTOR_MATH_MODULO => *vector = safe_fmod(a, b),
                    NODE_VECTOR_MATH_WRAP => *vector = wrap(a, b, c),
                    NODE_VECTOR_MATH_FRACTION => *vector = a - floor(a),
                    NODE_VECTOR_MATH_ABSOLUTE => *vector = fabs(a),
                    NODE_VECTOR_MATH_POWER => *vector = safe_pow(a, b),
                    NODE_VECTOR_MATH_SIGN => *vector = compatible_sign(a),
                    NODE_VECTOR_MATH_MINIMUM => *vector = min(a, b),
                    NODE_VECTOR_MATH_MAXIMUM => *vector = max(a, b),
                    NODE_VECTOR_MATH_SINE => *vector = sin(a),
                    NODE_VECTOR_MATH_COSINE => *vector = cos(a),
                    NODE_VECTOR_MATH_TANGENT => *vector = tan(a),
                    NODE_VECTOR_MATH_INTERIOR_VOLUME_SCATTER => *vector = interior_volume_scatter(a, param1),
                    NODE_VECTOR_MATH_INTERIOR_VOLUME_ABSORPTION => *vector = interior_volume_absorption(a, b, param1),
                    _ => {
                        *vector = <$T as Float3Type>::from_val(zero_float3());
                        *value = <Self::Scalar as ScalarType>::from_val(0.0);
                    }
                }
            }
        }
    )+};
}
vector_math! { Float3 Dual3 }

pub fn svm_math(type_: NodeMathType, a: f32, b: f32, c: f32) -> f32 {
    match type_ {
        NODE_MATH_ADD => a + b,
        NODE_MATH_SUBTRACT => a - b,
        NODE_MATH_MULTIPLY => a * b,
        NODE_MATH_DIVIDE => safe_divide(a, b),
        NODE_MATH_POWER => safe_powf(a, b),
        NODE_MATH_LOGARITHM => safe_logf(a, b),
        NODE_MATH_SQRT => safe_sqrtf(a),
        NODE_MATH_INV_SQRT => inversesqrtf(a),
        NODE_MATH_ABSOLUTE => fabsf(a),
        NODE_MATH_RADIANS => a * (M_PI_F / 180.0),
        NODE_MATH_DEGREES => a * (180.0 / M_PI_F),
        NODE_MATH_MINIMUM => fminf(a, b),
        NODE_MATH_MAXIMUM => fmaxf(a, b),
        NODE_MATH_LESS_THAN => (a < b) as i32 as f32,
        NODE_MATH_GREATER_THAN => (a > b) as i32 as f32,
        NODE_MATH_ROUND => floorf(a + 0.5),
        NODE_MATH_FLOOR => floorf(a),
        NODE_MATH_CEIL => ceilf(a),
        NODE_MATH_FRACTION => a - floorf(a),
        NODE_MATH_MODULO => safe_modulo(a, b),
        NODE_MATH_FLOORED_MODULO => safe_floored_modulo(a, b),
        NODE_MATH_TRUNC => {
            if a >= 0.0 {
                floorf(a)
            } else {
                ceilf(a)
            }
        }
        NODE_MATH_SNAP => floorf(safe_divide(a, b)) * b,
        NODE_MATH_WRAP => wrapf(a, b, c),
        NODE_MATH_PINGPONG => pingpongf(a, b),
        NODE_MATH_SINE => sinf(a),
        NODE_MATH_COSINE => cosf(a),
        NODE_MATH_TANGENT => tanf(a),
        NODE_MATH_SINH => sinhf(a),
        NODE_MATH_COSH => coshf(a),
        NODE_MATH_TANH => tanhf(a),
        NODE_MATH_ARCSINE => safe_asinf(a),
        NODE_MATH_ARCCOSINE => safe_acosf(a),
        NODE_MATH_ARCTANGENT => atanf(a),
        NODE_MATH_ARCTAN2 => compatible_atan2(a, b),
        NODE_MATH_SIGN => compatible_signf(a),
        NODE_MATH_EXPONENT => expf(a),
        NODE_MATH_COMPARE => {
            if (a == b) || (fabsf(a - b) <= fmaxf(c, FLT_EPSILON)) {
                1.0
            } else {
                0.0
            }
        }
        NODE_MATH_MULTIPLY_ADD => a * b + c,
        NODE_MATH_SMOOTH_MIN => smoothminf(a, b, c),
        NODE_MATH_SMOOTH_MAX => -smoothminf(-a, -b, c),
        _ => 0.0,
    }
}

pub fn svm_math_blackbody_color_rec709(t: f32) -> Float3 {
    /* Calculate color in range 800..12000 using an approximation
     * a/x+bx+c for R and G and ((at + b)t + c)t + d) for B.
     *
     * The result of this can be negative to support gamut wider than
     * than rec.709, just needs to be clamped. */

    if t >= 12000.0 {
        return make_float3(0.8262954810464208, 0.9945080501520986, 1.566307710274283);
    }
    if t < 800.0 {
        /* Arbitrary lower limit where light is very dim, matching OSL. */
        return make_float3(5.413294490189271, -0.20319390035873933, -0.0822535242887164);
    }

    let i = if t >= 6365.0 {
        6
    } else if t >= 3315.0 {
        5
    } else if t >= 1902.0 {
        4
    } else if t >= 1449.0 {
        3
    } else if t >= 1167.0 {
        2
    } else if t >= 965.0 {
        1
    } else {
        0
    };

    let r = &blackbody_table_r[i];
    let g = &blackbody_table_g[i];
    let b = &blackbody_table_b[i];

    let t_inv = 1.0 / t;
    make_float3(
        r[0] * t_inv + r[1] * t + r[2],
        g[0] * t_inv + g[1] * t + g[2],
        ((b[0] * t + b[1]) * t + b[2]) * t + b[3],
    )
}

pub fn svm_math_gamma_color(mut color: Float3, gamma: f32) -> Float3 {
    if gamma == 0.0 {
        return make_float3(1.0, 1.0, 1.0);
    }

    if color.x > 0.0 {
        color.x = powf(color.x, gamma);
    }
    if color.y > 0.0 {
        color.y = powf(color.y, gamma);
    }
    if color.z > 0.0 {
        color.z = powf(color.z, gamma);
    }

    color
}

pub fn svm_math_wavelength_color_xyz(lambda_nm: f32) -> Float3 {
    let mut ii = (lambda_nm - 380.0) * (1.0 / 5.0); // scaled 0..80
    let i = float_to_int(ii);

    if i < 0 || i >= WAVELENGTH_RESOLUTION as i32 {
        make_float3(0.0, 0.0, 0.0)
    } else {
        ii -= i as f32;
        /* The original reads three values past the end of row i, which are row i + 1. */
        let c = &cie_color_match[i as usize];
        let d = &cie_color_match[i as usize + 1];
        interp(make_float3(c[0], c[1], c[2]), make_float3(d[0], d[1], d[2]), ii)
    }
}
