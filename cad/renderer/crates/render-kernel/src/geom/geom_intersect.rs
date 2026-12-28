/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/geom_intersect.h`.
//!
//! Common utilities for various geometry type intersections.

use crate::sample::lcg::lcg_step_uint;
use crate::types::*;

/// For an intersection with the given distance isect_t from the ray origin, increase the number
/// of hits (when needed) and return an index within local_isect->hits where the intersection is to
/// be stored. If the return value -1, then the intersection is to be ignored (nothing is to be
/// written to the local_isect->hits, and the intersection test function is to return false.
#[inline(always)]
pub fn local_intersect_get_record_index(
    local_isect: &mut LocalIntersection,
    isect_t: f32,
    lcg_state: Option<&mut u32>,
    max_hits: i32,
) -> i32 {
    if let Some(lcg_state) = lcg_state {
        /* Record up to max_hits intersections. */
        let recorded = max_hits.min(local_isect.num_hits);
        for i in (0..recorded).rev() {
            if local_isect.hits[i as usize].t == isect_t {
                return -1;
            }
        }

        local_isect.num_hits += 1;

        let hit;
        if local_isect.num_hits <= max_hits {
            hit = local_isect.num_hits - 1;
        } else {
            /* Reservoir sampling: if we are at the maximum number of hits, randomly replace element or
             * skip it. */
            hit = (lcg_step_uint(lcg_state) % local_isect.num_hits as u32) as i32;
            if hit >= max_hits {
                return -1;
            }
        }
        return hit;
    }

    /* Record closest intersection only. */
    if local_isect.num_hits != 0 && isect_t > local_isect.hits[0].t {
        return -1;
    }
    local_isect.num_hits = 1;
    0
}
