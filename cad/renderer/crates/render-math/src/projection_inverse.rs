/* SPDX-FileCopyrightText: 2002 Industrial Light & Magic, a division of Lucas Digital Ltd. LLC. All rights reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0 AND BSD-3-Clause
 *
 * Changed: ported to Rust. */

//! Port of `util/projection_inverse.h`.

/// Gauss elimination with pivots: M becomes the identity, R (the identity before) the inverse. False if there is none.
#[inline]
#[allow(non_snake_case, clippy::needless_range_loop)]
pub fn projection_inverse_impl(R: &mut [[f32; 4]; 4], M: &mut [[f32; 4]; 4]) -> bool {
    /* forward elimination */
    for i in 0..4 {
        let mut pivot = i;
        let mut pivotsize = M[i][i];

        if pivotsize < 0.0 {
            pivotsize = -pivotsize;
        }

        for j in i + 1..4 {
            let mut tmp = M[j][i];

            if tmp < 0.0 {
                tmp = -tmp;
            }

            if tmp > pivotsize {
                pivot = j;
                pivotsize = tmp;
            }
        }

        if pivotsize == 0.0 {
            return false;
        }

        if pivot != i {
            M.swap(i, pivot);
            R.swap(i, pivot);
        }

        for j in i + 1..4 {
            let f = M[j][i] / M[i][i];

            for k in 0..4 {
                M[j][k] -= f * M[i][k];
                R[j][k] -= f * R[i][k];
            }
        }
    }

    /* backward substitution */
    for i in (0..4).rev() {
        let f = M[i][i];

        if f == 0.0 {
            return false;
        }

        for j in 0..4 {
            M[i][j] /= f;
            R[i][j] /= f;
        }

        for j in 0..i {
            let f = M[j][i];

            for k in 0..4 {
                M[j][k] -= f * M[i][k];
                R[j][k] -= f * R[i][k];
            }
        }
    }

    true
}
