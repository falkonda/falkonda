/* SPDX-FileCopyrightText: 2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/constants.h`.

/* Constant defines for the resolutions of the albedo look up tables. */

pub const GGX_E_RES_ROUGH: i32 = 32;
pub const GGX_E_RES_MU: i32 = 32;

pub const GGX_GLASS_E_RES_ROUGH: i32 = 32;
pub const GGX_GLASS_E_RES_MU: i32 = 32;
pub const GGX_GLASS_E_RES_IOR: i32 = 32;

pub const GGX_GEN_SCHLICK_S_RES_ROUGH: i32 = 32;
pub const GGX_GEN_SCHLICK_S_RES_MU: i32 = 32;
pub const GGX_GEN_SCHLICK_S_RES_IOR: i32 = 32;

pub const GGX_GEN_SCHLICK_IOR_S_RES_ROUGH: i32 = 32;
pub const GGX_GEN_SCHLICK_IOR_S_RES_MU: i32 = 32;
pub const GGX_GEN_SCHLICK_IOR_S_RES_IOR: i32 = 32;

pub const SHEEN_RES_ROUGH: i32 = 32;
pub const SHEEN_RES_MU: i32 = 32;

/// A very small number, used to cut off IORs, Abbe numbers, etc. to prevent numerical issues.
pub const CLOSURE_EPS: f32 = 1e-5;
