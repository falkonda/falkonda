/* SPDX-License-Identifier: Apache-2.0 */

//! Closures: the surface and volume scattering functions (`kernel/closure`).
//!
//! The original casts a `ShaderClosure` to the struct of its type. Here the fields all types share (`weight`, `type_`,
//! `sample_weight`, `N`) are used on the `ShaderClosure` itself, and the rest is a struct that is read from and written
//! back to `data` by value:
//!
//! ```ignore
//! let mut bsdf: MicrofacetBsdf = sc.get();
//! bsdf.alpha_y = bsdf.alpha_x;
//! sc.set(&bsdf);
//! ```
//!
//! Where the original keeps a pointer to extra data (`closure_alloc_extra`), the struct has the index of the closure
//! slot that holds it: `sd.extra::<FresnelConductor>(bsdf.fresnel)`.

use render_math::*;

use crate::types::*;

pub mod alloc;
pub mod array;
pub mod bsdf;
pub mod bsdf_ashikhmin_shirley;
pub mod bsdf_ashikhmin_velvet;
pub mod bsdf_burley;
pub mod bsdf_diffuse;
pub mod bsdf_microfacet;
pub mod bsdf_oren_nayar;
pub mod bsdf_ray_portal;
pub mod bsdf_sheen;
pub mod bsdf_toon;
pub mod bsdf_transparent;
pub mod bsdf_util;
pub mod bssrdf;
pub mod emissive;
pub mod openpbr_util;
pub mod volume;
pub mod volume_draine;
pub mod volume_fournier_forand;
pub mod volume_henyey_greenstein;
pub mod volume_rayleigh;
pub mod volume_util;

/// Something that is stored in closure data: a few words of 32 bits.
pub trait ClosureWords: Copy {
    const WORDS: usize;
    fn from_words(words: &[f32]) -> Self;
    fn to_words(&self, words: &mut [f32]);
}

impl ClosureWords for f32 {
    const WORDS: usize = 1;
    #[inline(always)]
    fn from_words(words: &[f32]) -> Self {
        words[0]
    }
    #[inline(always)]
    fn to_words(&self, words: &mut [f32]) {
        words[0] = *self;
    }
}

impl ClosureWords for i32 {
    const WORDS: usize = 1;
    #[inline(always)]
    fn from_words(words: &[f32]) -> Self {
        words[0].to_bits() as i32
    }
    #[inline(always)]
    fn to_words(&self, words: &mut [f32]) {
        words[0] = f32::from_bits(*self as u32);
    }
}

/// The fourth lane, which has no meaning, is not kept.
impl ClosureWords for Float3 {
    const WORDS: usize = 3;
    #[inline(always)]
    fn from_words(words: &[f32]) -> Self {
        make_float3(words[0], words[1], words[2])
    }
    #[inline(always)]
    fn to_words(&self, words: &mut [f32]) {
        words[0] = self.x;
        words[1] = self.y;
        words[2] = self.z;
    }
}

/// Data that fits into a closure (12 words).
pub trait ClosureData: ClosureWords {}

/// Data that fits into a closure slot used as extra space (18 words).
pub trait ClosureExtra: ClosureWords {}

/// Data that fits into a volume closure (3 words).
pub trait VolumeClosureData: ClosureData {}

/// `closure_struct! { ClosureData; pub struct VelvetBsdf { pub sigma: f32, pub invsigma2: f32 } }`
macro_rules! closure_struct {
    ($($kind:ident)*; $(#[$m:meta])* pub struct $name:ident $(<$g:ident>)? { $($(#[$fm:meta])* pub $f:ident: $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug)]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        $crate::closure::closure_words!($name { $($f: $t),* });
        $($crate::closure::closure_kind!($kind $name);)*
    };
}
pub(crate) use closure_struct;

macro_rules! closure_words {
    ($name:ty { $($f:ident: $t:ty),* $(,)? }) => {
        impl $crate::closure::ClosureWords for $name {
            const WORDS: usize = 0 $(+ <$t as $crate::closure::ClosureWords>::WORDS)*;
            #[inline(always)]
            fn from_words(words: &[f32]) -> Self {
                let _rest = words;
                $(let ($f, _rest) = _rest.split_at(<$t as $crate::closure::ClosureWords>::WORDS);)*
                Self { $($f: <$t as $crate::closure::ClosureWords>::from_words($f)),* }
            }
            #[inline(always)]
            fn to_words(&self, words: &mut [f32]) {
                let _rest = words;
                $(
                    let ($f, _rest) = _rest.split_at_mut(<$t as $crate::closure::ClosureWords>::WORDS);
                    self.$f.to_words($f);
                )*
            }
        }
    };
}
pub(crate) use closure_words;

macro_rules! closure_kind {
    (ClosureData $name:ty) => {
        const _: () = assert!(<$name as $crate::closure::ClosureWords>::WORDS <= 12, "closure is too large");
        impl $crate::closure::ClosureData for $name {}
    };
    (ClosureExtra $name:ty) => {
        const _: () = assert!(<$name as $crate::closure::ClosureWords>::WORDS <= 18, "extra data is too large");
        impl $crate::closure::ClosureExtra for $name {}
    };
    (VolumeClosureData $name:ty) => {
        const _: () = assert!(<$name as $crate::closure::ClosureWords>::WORDS <= 3, "volume closure is too large");
        impl $crate::closure::VolumeClosureData for $name {}
        impl $crate::closure::ClosureData for $name {}
    };
}
pub(crate) use closure_kind;

impl ShaderClosure {
    #[inline(always)]
    pub fn get<T: ClosureData>(&self) -> T {
        T::from_words(&self.data)
    }

    #[inline(always)]
    pub fn set<T: ClosureData>(&mut self, data: &T) {
        data.to_words(&mut self.data);
    }
}

impl ShaderVolumeClosure {
    #[inline(always)]
    pub fn get<T: VolumeClosureData>(&self) -> T {
        T::from_words(&self.param)
    }
}

impl ShaderData {
    /// The extra data in closure slot `index` (from `closure_alloc_extra`).
    #[inline(always)]
    pub fn extra<T: ClosureExtra>(&self, index: i32) -> T {
        let slot = &self.closure[index as usize];
        let mut words = [0.0; 18];
        words[..12].copy_from_slice(&slot.data);
        slot.N.to_words(&mut words[12..15]);
        slot.weight.to_words(&mut words[15..18]);
        T::from_words(&words)
    }

    #[inline(always)]
    pub fn set_extra<T: ClosureExtra>(&mut self, index: i32, extra: &T) {
        let slot = &mut self.closure[index as usize];
        let mut words = [0.0; 18];
        extra.to_words(&mut words);
        slot.data.copy_from_slice(&words[..12]);
        slot.N = Float3::from_words(&words[12..15]);
        slot.weight = Float3::from_words(&words[15..18]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    closure_struct! {
        ClosureData;
        pub struct Twelve {
            pub a: f32,
            pub b: Float3,
            pub c: i32,
            pub d: Float3,
            pub e: Float3,
            pub f: f32,
        }
    }

    closure_struct! {
        ClosureExtra;
        pub struct Eighteen {
            pub a: Float3,
            pub b: Float3,
            pub c: Float3,
            pub d: Float3,
            pub e: Float3,
            pub f: Float3,
        }
    }

    fn f3(x: f32) -> Float3 {
        make_float3(x, x + 1.0, x + 2.0)
    }

    fn same(a: Float3, b: Float3) -> bool {
        (a.x, a.y, a.z) == (b.x, b.y, b.z)
    }

    #[test]
    fn data_survives() {
        let mut sc = ShaderClosure::default();
        sc.set(&Twelve { a: 1.5, b: f3(2.0), c: -7, d: f3(5.0), e: f3(8.0), f: -0.0 });
        let t: Twelve = sc.get();
        assert!(t.a == 1.5 && same(t.b, f3(2.0)) && t.c == -7 && same(t.d, f3(5.0)) && same(t.e, f3(8.0)));
        assert_eq!(t.f.to_bits(), (-0.0f32).to_bits());
        assert_eq!(sc.data[4].to_bits(), -7i32 as u32);
    }

    #[test]
    fn extra_survives() {
        let mut sd = ShaderData::new();
        sd.set_extra(3, &Eighteen { a: f3(1.0), b: f3(4.0), c: f3(7.0), d: f3(10.0), e: f3(13.0), f: f3(16.0) });
        let e: Eighteen = sd.extra(3);
        for (i, v) in [e.a, e.b, e.c, e.d, e.e, e.f].into_iter().enumerate() {
            assert!(same(v, f3(1.0 + 3.0 * i as f32)), "part {i}");
        }
        assert_eq!(sd.closure[2].data, [0.0; 12]);
        assert_eq!(sd.closure[4].data, [0.0; 12]);
    }
}
