/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/mis.h`.

/* Multiple importance sampling utilities. */

#[inline]
pub fn balance_heuristic(a: f32, b: f32) -> f32 {
    (a) / (a + b)
}

#[inline]
pub fn balance_heuristic_3(a: f32, b: f32, c: f32) -> f32 {
    (a) / (a + b + c)
}

#[inline]
pub fn power_heuristic(a: f32, b: f32) -> f32 {
    (a * a) / (a * a + b * b)
}

#[inline]
pub fn power_heuristic_3(a: f32, b: f32, c: f32) -> f32 {
    (a * a) / (a * a + b * b + c * c)
}

#[inline]
pub fn max_heuristic(a: f32, b: f32) -> f32 {
    if a > b { 1.0 } else { 0.0 }
}
