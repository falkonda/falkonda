/* SPDX-FileCopyrightText: 2018-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/cryptomatte_passes.h`.
//!
//! An element of the ID pass is two numbers one after the other: the ID and its weight.

use crate::globals::KernelGlobals;
use crate::types::*;

#[inline]
pub fn film_write_cryptomatte_slots(buffer: &mut [f32], num_slots: i32, id: f32, weight: f32) {
    debug_assert!(id != ID_NONE);
    if weight == 0.0 {
        return;
    }

    for slot in 0..num_slots {
        let [id_buffer_x, id_buffer_y] = &mut buffer.as_chunks_mut::<2>().0[slot as usize];
        /* If the loop reaches an empty slot, the ID isn't in any slot yet - so add it! */
        if *id_buffer_x == ID_NONE {
            *id_buffer_x = id;
            *id_buffer_y = weight;
            break;
        }
        /* If there already is a slot for that ID, add the weight.
         * If no slot was found, add it to the last. */
        if *id_buffer_x == id || slot == num_slots - 1 {
            *id_buffer_y += weight;
            break;
        }
    }
}

#[inline]
pub fn film_sort_cryptomatte_slots(buffer: &mut [f32], num_slots: i32) {
    let id_buffer = buffer.as_chunks_mut::<2>().0;
    for slot in 1..num_slots as usize {
        if id_buffer[slot][0] == ID_NONE {
            return;
        }
        /* Since we're dealing with a tiny number of elements, insertion sort should be fine. */
        let mut i = slot;
        while i > 0 && id_buffer[i][1] > id_buffer[i - 1][1] {
            id_buffer.swap(i, i - 1);
            i -= 1;
        }
    }
}

/// post-sorting for Cryptomatte
#[inline]
pub fn film_cryptomatte_post(kg: &KernelGlobals, render_buffer: &mut [f32], pixel_index: i32) {
    let pass_stride = kg.data.film.pass_stride;
    let render_buffer_offset = pixel_index as usize * pass_stride as usize;
    let cryptomatte_buffer = &mut render_buffer[render_buffer_offset + kg.data.film.pass_cryptomatte as usize..];
    film_sort_cryptomatte_slots(cryptomatte_buffer, 2 * kg.data.film.cryptomatte_depth);
}
