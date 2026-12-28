//! The weights of Open Image Denoise 2.5 that Cycles uses, and which of them belongs to which input.
//!
//! The files are taken byte by byte from the library (`examples/take_weights.rs`): Copyright 2018 Intel Corporation, Apache
//! License 2.0. The library's other weights (pictures with 8-bit colours, light maps) are never asked for by Cycles.

use crate::filter::{Error, Main, Quality};

macro_rules! weights {
    ($($name:ident $file:literal $($extra:ident)?,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Weights { $($name,)* }

        impl Weights {
            pub const ALL: &[Weights] = &[$(Weights::$name,)*];

            /// The name that the library has for these weights.
            pub fn name(self) -> &'static str {
                match self { $(Weights::$name => $file,)* }
            }

            /// The archive, see `tza`. Nothing for those that are left out without the feature `all-weights`.
            pub fn archive(self) -> &'static [u8] {
                match self { $(Weights::$name => archive!($file $($extra)?),)* }
            }
        }
    };
}

macro_rules! archive {
    ($file:literal) => {
        include_bytes!(concat!("../weights/", $file, ".tza"))
    };
    ($file:literal extra) => {{
        #[cfg(feature = "all-weights")]
        let archive: &[u8] = include_bytes!(concat!("../weights/", $file, ".tza"));
        #[cfg(not(feature = "all-weights"))]
        let archive: &[u8] = &[];
        archive
    }};
}

/* `extra`: `render-studio` does not ask for them, and a program that only uses that is 12 MB smaller without. */
weights! {
    Hdr "rt_hdr" extra,
    HdrSmall "rt_hdr_small" extra,
    HdrAlb "rt_hdr_alb" extra,
    HdrAlbSmall "rt_hdr_alb_small" extra,
    HdrAlbNrm "rt_hdr_alb_nrm" extra,
    HdrAlbNrmSmall "rt_hdr_alb_nrm_small",
    HdrCalbCnrm "rt_hdr_calb_cnrm" extra,
    HdrCalbCnrmSmall "rt_hdr_calb_cnrm_small" extra,
    HdrCalbCnrmLarge "rt_hdr_calb_cnrm_large",
    Alb "rt_alb" extra,
    AlbLarge "rt_alb_large",
    Nrm "rt_nrm" extra,
    NrmLarge "rt_nrm_large",
}

impl Weights {
    /// The choice of the library, seen with a debugger for every combination.
    pub fn choose(
        main: Main,
        albedo: bool,
        normal: bool,
        clean_guides: bool,
        quality: Quality,
    ) -> Result<Weights, Error> {
        use Quality::*;
        Ok(match (main, albedo, normal) {
            (Main::Color, false, false) => match quality {
                Fast => Weights::HdrSmall,
                _ => Weights::Hdr,
            },
            /* There are no weights for a clean albedo without a normal. */
            (Main::Color, true, false) => match quality {
                Fast => Weights::HdrAlbSmall,
                _ => Weights::HdrAlb,
            },
            (Main::Color, true, true) => match (clean_guides, quality) {
                (false, Fast) => Weights::HdrAlbNrmSmall,
                (false, _) => Weights::HdrAlbNrm,
                (true, Fast) => Weights::HdrCalbCnrmSmall,
                (true, Balanced) => Weights::HdrCalbCnrm,
                (true, High) => Weights::HdrCalbCnrmLarge,
            },
            (Main::Albedo, false, false) => match quality {
                High => Weights::AlbLarge,
                _ => Weights::Alb,
            },
            (Main::Normal, false, false) => match quality {
                High => Weights::NrmLarge,
                _ => Weights::Nrm,
            },
            _ => return Err(Error::Combination),
        })
    }
}
