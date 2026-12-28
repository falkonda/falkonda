/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_cdf.h` and `util/math_cdf.cpp`.

use crate::math_base::fabsf;

/// Evaluate CDF of a given functor with given range and resolution.
pub fn util_cdf_evaluate(resolution: i32, from: f32, to: f32, functor: impl Fn(f32) -> f32, cdf: &mut Vec<f32>) {
    let cdf_count = resolution + 1;
    let range = to - from;
    cdf.clear();
    cdf.resize(cdf_count as usize, 0.0);
    /* Actual CDF evaluation. */
    for i in 0..resolution {
        let x = from + range * i as f32 / (resolution - 1) as f32;
        let y = functor(x);
        cdf[i as usize + 1] = cdf[i as usize] + fabsf(y);
    }
    /* Normalize the CDF. */
    let last = cdf[resolution as usize];
    let fac = if last == 0.0 { 0.0 } else { 1.0 / last };
    for v in cdf.iter_mut() {
        *v *= fac;
    }
    cdf[resolution as usize] = 1.0;
}

/// Invert pre-calculated CDF function.
pub fn util_cdf_invert(resolution: i32, from: f32, to: f32, cdf: &[f32], make_symmetric: bool, inv_cdf: &mut Vec<f32>) {
    let cdf_size = cdf.len() as i32;
    debug_assert!(cdf[0] == 0.0 && cdf[cdf.len() - 1] == 1.0);

    /* std::upper_bound */
    let upper_bound = |x: f32| cdf.partition_point(|&v| !(x < v)) as i32;
    let at = |i: i32| cdf[i as usize];

    let inv_resolution = 1.0 / resolution as f32;
    let range = to - from;
    inv_cdf.clear();
    inv_cdf.resize(resolution as usize, 0.0);
    if make_symmetric {
        let half_size = (resolution - 1) / 2;
        for i in 0..=half_size {
            let x = i as f32 / half_size as f32;
            let mut index = upper_bound(x);
            let t;
            if index < cdf_size - 1 {
                t = (x - at(index)) / (at(index + 1) - at(index));
            } else {
                t = 0.0;
                index = cdf_size - 1;
            }
            let y = ((index as f32 + t) / (resolution - 1) as f32) * (2.0 * range);
            inv_cdf[(half_size + i) as usize] = 0.5 * (1.0 + y);
            inv_cdf[(half_size - i) as usize] = 0.5 * (1.0 - y);
        }
    } else {
        for i in 0..resolution {
            let x = (i as f32 + 0.5) * inv_resolution;
            let mut index = upper_bound(x) - 1;
            let t;
            if index < cdf_size - 1 {
                t = (x - at(index)) / (at(index + 1) - at(index));
            } else {
                t = 0.0;
                index = resolution;
            }
            inv_cdf[i as usize] = from + range * (index as f32 + t) * inv_resolution;
        }
    }
}

/// Evaluate inverted CDF of a given functor with given range and resolution.
pub fn util_cdf_inverted(
    resolution: i32,
    from: f32,
    to: f32,
    functor: impl Fn(f32) -> f32,
    make_symmetric: bool,
    inv_cdf: &mut Vec<f32>,
) {
    let mut cdf = Vec::new();
    /* There is no much smartness going around lower resolution for the CDF table,
     * this just to match the old code from pixel filter so it all stays exactly
     * the same and no regression tests are failed.
     */
    util_cdf_evaluate(resolution - 1, from, to, functor, &mut cdf);
    util_cdf_invert(resolution, from, to, &cdf, make_symmetric, inv_cdf);
}
