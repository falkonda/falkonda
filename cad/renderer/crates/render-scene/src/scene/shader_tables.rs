/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. The numbers are in files, made by `examples/shader_tables.rs`. */

//! Port of `scene/shader.tables`.

macro_rules! tables {
    ($($(#[$m:meta])* $function:ident $file:literal [$size:expr];)+) => {
        $($(#[$m])*
        pub fn $function() -> Vec<f32> {
            static BYTES: &[u8; 4 * $size] = include_bytes!(concat!("shader_tables/", $file, ".f32"));
            BYTES.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
        })+
    };
}

/* Precomputed BSDF albedo tables for various microfacet distributions. */
tables! {
    table_ggx_E "ggx_E" [1024];
    table_ggx_Eavg "ggx_Eavg" [32];
    table_ggx_glass_E "ggx_glass_E" [32768];
    table_ggx_glass_Eavg "ggx_glass_Eavg" [1024];
    table_ggx_glass_inv_E "ggx_glass_inv_E" [32768];
    table_ggx_glass_inv_Eavg "ggx_glass_inv_Eavg" [1024];
    table_sheen_ltc "sheen_ltc" [3072];
    table_ggx_gen_schlick_ior_s "ggx_gen_schlick_ior_s" [32768];
    table_ggx_gen_schlick_s "ggx_gen_schlick_s" [32768];
    /// Precomputed color matching functions for the Thin Film Fresnel logic.
    /// Computed by intern/cycles/doc/precompute/thin_film_table.py. Six numbers for each of the 512 rows.
    table_thin_film_cmf "thin_film_cmf" [512 * 6];
}

/// The tables in the order in which the original asks for their place among the lookup tables
/// (`ShaderManager::device_update_common`), with the names of the fields of `KernelTables`. The table for thin films
/// (`ShaderManager::thin_film_table`) comes after them.
pub fn bsdf_tables() -> [(&'static str, Vec<f32>); 9] {
    [
        ("ggx_E", table_ggx_E()),
        ("ggx_Eavg", table_ggx_Eavg()),
        ("ggx_glass_E", table_ggx_glass_E()),
        ("ggx_glass_Eavg", table_ggx_glass_Eavg()),
        ("ggx_glass_inv_E", table_ggx_glass_inv_E()),
        ("ggx_glass_inv_Eavg", table_ggx_glass_inv_Eavg()),
        ("sheen_ltc", table_sheen_ltc()),
        ("ggx_gen_schlick_ior_s", table_ggx_gen_schlick_ior_s()),
        ("ggx_gen_schlick_s", table_ggx_gen_schlick_s()),
    ]
}
