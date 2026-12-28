/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/lookup_table.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;

/* Interpolated lookup table access */

pub fn lookup_table_read(kg: &KernelGlobals, mut x: f32, offset: i32, size: i32) -> f32 {
    x = saturatef(x) * (size - 1) as f32;

    let index = min(float_to_int(x), size - 1);
    let nindex = min(index + 1, size - 1);
    let t = x - index as f32;

    let data0 = kernel_data_fetch!(kg, lookup_table, index + offset);
    if t == 0.0 {
        return data0;
    }

    let data1 = kernel_data_fetch!(kg, lookup_table, nindex + offset);
    (1.0 - t) * data0 + t * data1
}

pub fn lookup_table_read_2D(kg: &KernelGlobals, x: f32, mut y: f32, offset: i32, xsize: i32, ysize: i32) -> f32 {
    y = saturatef(y) * (ysize - 1) as f32;

    let index = min(float_to_int(y), ysize - 1);
    let nindex = min(index + 1, ysize - 1);
    let t = y - index as f32;

    let data0 = lookup_table_read(kg, x, offset + xsize * index, xsize);
    if t == 0.0 {
        return data0;
    }

    let data1 = lookup_table_read(kg, x, offset + xsize * nindex, xsize);
    (1.0 - t) * data0 + t * data1
}

pub fn lookup_table_read_3D(
    kg: &KernelGlobals,
    x: f32,
    y: f32,
    mut z: f32,
    offset: i32,
    xsize: i32,
    ysize: i32,
    zsize: i32,
) -> f32 {
    z = saturatef(z) * (zsize - 1) as f32;

    let index = min(float_to_int(z), zsize - 1);
    let nindex = min(index + 1, zsize - 1);
    let t = z - index as f32;

    let data0 = lookup_table_read_2D(kg, x, y, offset + xsize * ysize * index, xsize, ysize);
    if t == 0.0 {
        return data0;
    }

    let data1 = lookup_table_read_2D(kg, x, y, offset + xsize * ysize * nindex, xsize, ysize);
    (1.0 - t) * data0 + t * data1
}
