//! Maths, transforms, colour, hashes and small number formats of Cycles (`src/util`), ported to Rust.
//!
//! One file per C++ file. Everything is also reachable from the top: `use render_math::*;`.
//!
//! Where C++ has one function name for several argument types, see [`overload`].

#![cfg_attr(target_arch = "nvptx64", no_std, feature(core_float_math))]

#[cfg(any(test, target_arch = "nvptx64"))]
mod card_trig;
#[cfg(target_arch = "nvptx64")]
pub mod no_std;

pub mod boundbox;
pub mod color;
pub mod half;
pub mod hash;
#[cfg(not(target_arch = "nvptx64"))]
pub mod ies;
pub mod lanes;
pub mod math_base;
#[cfg(not(target_arch = "nvptx64"))]
pub mod math_cdf;
pub mod math_dual;
pub mod math_fast;
pub mod math_float2;
pub mod math_float3;
pub mod math_float4;
pub mod math_int2;
pub mod math_int3;
pub mod math_int4;
pub mod math_intersect;
pub mod math_quaternion;
#[cfg(not(target_arch = "nvptx64"))]
pub mod md5;
pub mod murmurhash;
pub mod overload;
pub mod projection_inverse;
pub mod projection;
pub mod transform;
pub mod types_base;
pub mod types_dual;
pub mod types_float2;
pub mod types_float3;
pub mod types_float4;
pub mod types_int2;
pub mod types_int3;
pub mod types_int4;
pub mod types_normal;
pub mod types_quaternion;
pub mod types_rgbe;
pub mod types_spectrum;
pub mod types_uchar2;
pub mod types_uchar3;
pub mod types_uchar4;
pub mod types_uint2;
pub mod types_uint3;
pub mod types_uint4;
pub mod types_ushort4;

/// `x.sin()` and the like, also where there is no `std`. Everything that uses this crate with `*` has them.
#[cfg(target_arch = "nvptx64")]
pub use no_std::{f32::Real as _, f64::Real as _};
pub use boundbox::*;
pub use color::*;
pub use half::*;
pub use hash::*;
#[cfg(not(target_arch = "nvptx64"))]
pub use ies::*;
pub use lanes::*;
pub use math_base::*;
#[cfg(not(target_arch = "nvptx64"))]
pub use math_cdf::*;
pub use math_dual::*;
pub use math_fast::*;
pub use math_float2::*;
pub use math_float3::*;
pub use math_float4::*;
pub use math_int3::*;
pub use math_int4::*;
pub use math_intersect::*;
pub use math_quaternion::*;
#[cfg(not(target_arch = "nvptx64"))]
pub use md5::*;
pub use murmurhash::*;
pub use overload::*;
pub use projection::*;
pub use transform::*;
pub use types_base::*;
pub use types_dual::*;
pub use types_float2::*;
pub use types_float3::*;
pub use types_float4::*;
pub use types_int2::*;
pub use types_int3::*;
pub use types_int4::*;
pub use types_normal::*;
pub use types_quaternion::*;
pub use types_rgbe::*;
pub use types_spectrum::*;
pub use types_uchar2::*;
pub use types_uchar3::*;
pub use types_uchar4::*;
pub use types_uint2::*;
pub use types_uint3::*;
pub use types_uint4::*;
pub use types_ushort4::*;
