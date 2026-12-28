/* SPDX-FileCopyrightText: 2011-2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_normal.h`.

use crate::math_base::{copysignf, fabsf, float_to_uint};
use crate::math_float4::{one_float4, zero_float4};
use crate::overload::{clamp, fabs, max, normalize, select, sqrt};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, make_float4_f};
use crate::types_int4::{Int4, make_int4_i};

/// Packed normal using octahedral encoding into 2 x 16-bit signed integers.
///
/// References:
/// "A Survey of Efficient Representations for Independent Unit Vectors"
/// JCGT 2014.
/// "Octahedron normal vector encoding"
/// <https://knarkowicz.wordpress.com/2014/04/16/octahedron-normal-vector-encoding/>
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedNormal {
    pub value: u32,
}

impl From<Float3> for PackedNormal {
    #[inline(always)]
    fn from(v: Float3) -> Self {
        const MU: u32 = (1 << 16) - 1;
        const HMU: f32 = MU as f32 / 2.0;
        let inv_l1 = 1.0 / (fabsf(v.x) + fabsf(v.y) + fabsf(v.z) + 1e-6);
        let mut vx = v.x * inv_l1;
        let mut vy = v.y * inv_l1;
        let wrapx = (1.0 - fabsf(vy)) * copysignf(1.0, vx);
        let wrapy = (1.0 - fabsf(vx)) * copysignf(1.0, vy);
        vx = if v.z >= 0.0 { vx } else { wrapx };
        vy = if v.z >= 0.0 { vy } else { wrapy };
        let dx = float_to_uint(clamp(vx * HMU + (HMU + 0.5), 0.0, MU as f32));
        let dy = float_to_uint(clamp(vy * HMU + (HMU + 0.5), 0.0, MU as f32));
        PackedNormal { value: dx | (dy << 16) }
    }
}

impl PackedNormal {
    #[inline(always)]
    pub fn decode(self) -> Float3 {
        const MU: u32 = (1 << 16) - 1;
        const INV_HMU: f32 = 2.0 / MU as f32;
        let mut nx = (self.value & MU) as f32 * INV_HMU - 1.0;
        let mut ny = ((self.value >> 16) & MU) as f32 * INV_HMU - 1.0;
        let nz = 1.0 - fabsf(nx) - fabsf(ny);
        let t = max(-nz, 0.0);
        nx += copysignf(t, -nx);
        ny += copysignf(t, -ny);
        normalize(make_float3(nx, ny, nz))
    }
}

/// SIMD version of octahedral normal decoding. Decodes 4 normals at once.
#[inline(always)]
pub fn packed_normal_decode_simd(value: Int4, nx: &mut Float4, ny: &mut Float4, nz: &mut Float4) {
    let mu = make_int4_i(0xFFFF);
    let inv_hmu = make_float4_f(2.0 / 65535.0);
    let one = one_float4();

    *nx = Float4::from(value & mu) * inv_hmu - one;
    *ny = Float4::from((value >> 16) & mu) * inv_hmu - one;
    *nz = one - fabs(*nx) - fabs(*ny);

    let t = max(-*nz, zero_float4());

    let nx_pos = nx.cmpgt(zero_float4());
    let ny_pos = ny.cmpgt(zero_float4());

    *nx += select(nx_pos, -t, t);
    *ny += select(ny_pos, -t, t);

    let inv_len = one / sqrt(*nx * *nx + *ny * *ny + *nz * *nz);
    *nx *= inv_len;
    *ny *= inv_len;
    *nz *= inv_len;
}
