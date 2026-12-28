//! Eight 32-bit floats at once. All calculations are written once with `Lanes`; `Machine` says which kind runs.

/// The operations that the calculations need. `max` and `min` give `b` when one of the two is NaN, as the processor does.
pub trait Lanes: Copy {
    type V: Copy;
    type Mask: Copy;
    fn splat(self, x: f32) -> Self::V;
    fn load(self, x: &[f32; 8]) -> Self::V;
    fn store(self, x: Self::V, to: &mut [f32; 8]);
    fn add(self, a: Self::V, b: Self::V) -> Self::V;
    fn sub(self, a: Self::V, b: Self::V) -> Self::V;
    fn mul(self, a: Self::V, b: Self::V) -> Self::V;
    fn div(self, a: Self::V, b: Self::V) -> Self::V;
    /// `a * b + c`, rounded once where the machine can do that.
    fn mul_add(self, a: Self::V, b: Self::V, c: Self::V) -> Self::V;
    /// `a * b - c`, rounded once where the machine can do that.
    fn mul_sub(self, a: Self::V, b: Self::V, c: Self::V) -> Self::V;
    fn max(self, a: Self::V, b: Self::V) -> Self::V;
    fn min(self, a: Self::V, b: Self::V) -> Self::V;
    fn floor(self, a: Self::V) -> Self::V;
    fn less(self, a: Self::V, b: Self::V) -> Self::Mask;
    fn less_equal(self, a: Self::V, b: Self::V) -> Self::Mask;
    fn select(self, mask: Self::Mask, yes: Self::V, no: Self::V) -> Self::V;
    /// Takes a number apart into `m * 2^e` with `m` from 0.5 to 1; gives `(m, e)`. Good for normal positive numbers.
    fn fraction_exponent(self, a: Self::V) -> (Self::V, Self::V);
    /// `2^k` for whole `k` from -126 to 127.
    fn power_of_two(self, k: Self::V) -> Self::V;
}

/// Which instructions the calculations use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    /// Intel and AMD processors since 2013: eight lanes, multiply and add rounded once.
    #[cfg(target_arch = "x86_64")]
    Avx2(Avx2),
    /// What every processor of the platform can do. Without a fused multiply-add the last bits differ.
    Plain,
}

impl Machine {
    pub fn detect() -> Machine {
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = Avx2::new() {
            return Machine::Avx2(avx2);
        }
        Machine::Plain
    }

    /// Whether `a * b + c` is rounded once, as in the library with AVX2.
    pub fn is_fused(self) -> bool {
        !matches!(self, Machine::Plain) || Plain::FUSED
    }
}

/// Runs a function that is written with `Lanes` on a machine: `run!(machine, function(arguments))`. The function gets the
/// lanes as its first argument and has to be `#[inline(always)]`, so that it is compiled for the instructions of the machine.
macro_rules! run {
    ($machine:expr, $function:ident($($name:ident: $type:ty = $value:expr),* $(,)?) $(-> $result:ty)?) => {{
        #[cfg(target_arch = "x86_64")]
        #[target_feature(enable = "avx2,fma")]
        fn with_avx2(lanes: $crate::lanes::Avx2, $($name: $type),*) $(-> $result)? {
            $function(lanes, $($name),*)
        }
        match $machine {
            #[cfg(target_arch = "x86_64")]
            /* SAFETY: an `Avx2` only exists where the processor has these instructions. */
            $crate::lanes::Machine::Avx2(lanes) => unsafe { with_avx2(lanes, $($value),*) },
            $crate::lanes::Machine::Plain => $function($crate::lanes::Plain, $($value),*),
        }
    }};
}
pub(crate) use run;

/// Plain Rust; the compiler makes of it what the platform has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plain;

impl Plain {
    /// Without the instruction `f32::mul_add` would be a very slow function call.
    pub const FUSED: bool = cfg!(any(target_feature = "fma", target_arch = "aarch64"));
}

#[inline(always)]
fn each(f: impl FnMut(usize) -> f32) -> [f32; 8] {
    std::array::from_fn(f)
}

impl Lanes for Plain {
    type V = [f32; 8];
    type Mask = [bool; 8];
    #[inline(always)]
    fn splat(self, x: f32) -> [f32; 8] {
        [x; 8]
    }
    #[inline(always)]
    fn load(self, x: &[f32; 8]) -> [f32; 8] {
        *x
    }
    #[inline(always)]
    fn store(self, x: [f32; 8], to: &mut [f32; 8]) {
        *to = x;
    }
    #[inline(always)]
    fn add(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| a[i] + b[i])
    }
    #[inline(always)]
    fn sub(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| a[i] - b[i])
    }
    #[inline(always)]
    fn mul(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| a[i] * b[i])
    }
    #[inline(always)]
    fn div(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| a[i] / b[i])
    }
    #[inline(always)]
    fn mul_add(self, a: [f32; 8], b: [f32; 8], c: [f32; 8]) -> [f32; 8] {
        each(|i| if Self::FUSED { a[i].mul_add(b[i], c[i]) } else { a[i] * b[i] + c[i] })
    }
    #[inline(always)]
    fn mul_sub(self, a: [f32; 8], b: [f32; 8], c: [f32; 8]) -> [f32; 8] {
        each(|i| if Self::FUSED { a[i].mul_add(b[i], -c[i]) } else { a[i] * b[i] - c[i] })
    }
    #[inline(always)]
    fn max(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| if a[i] > b[i] { a[i] } else { b[i] })
    }
    #[inline(always)]
    fn min(self, a: [f32; 8], b: [f32; 8]) -> [f32; 8] {
        each(|i| if a[i] < b[i] { a[i] } else { b[i] })
    }
    #[inline(always)]
    fn floor(self, a: [f32; 8]) -> [f32; 8] {
        each(|i| a[i].floor())
    }
    #[inline(always)]
    fn less(self, a: [f32; 8], b: [f32; 8]) -> [bool; 8] {
        std::array::from_fn(|i| a[i] < b[i])
    }
    #[inline(always)]
    fn less_equal(self, a: [f32; 8], b: [f32; 8]) -> [bool; 8] {
        std::array::from_fn(|i| a[i] <= b[i])
    }
    #[inline(always)]
    fn select(self, mask: [bool; 8], yes: [f32; 8], no: [f32; 8]) -> [f32; 8] {
        each(|i| if mask[i] { yes[i] } else { no[i] })
    }
    #[inline(always)]
    fn fraction_exponent(self, a: [f32; 8]) -> ([f32; 8], [f32; 8]) {
        (
            each(|i| f32::from_bits(a[i].to_bits() & 0x807f_ffff | 0x3f00_0000)),
            each(|i| ((a[i].to_bits() as i32 >> 23) - 126) as f32),
        )
    }
    #[inline(always)]
    fn power_of_two(self, k: [f32; 8]) -> [f32; 8] {
        each(|i| f32::from_bits(((k[i] as i32) << 23).wrapping_add(0x3f80_0000) as u32))
    }
}

/// Lanes of processors with AVX2 and FMA. Having one is the proof that the processor can do it.
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Avx2(());

#[cfg(target_arch = "x86_64")]
impl Avx2 {
    pub fn new() -> Option<Avx2> {
        (is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")).then_some(Avx2(()))
    }
}

/// `std::arch` instead of plain loops: the compiler does not keep twelve sums of eight lanes in registers by itself, and the
/// fused multiply-add, which the equal bits need, is not to be had otherwise on a program built for every processor.
#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::{Avx2, Lanes};
    use std::arch::x86_64::*;

    /* SAFETY, for every `unsafe` below: an `Avx2` only exists where the processor has AVX2 and FMA. `load` and `store` go
     * through references to eight floats, which are valid for 32 bytes; they do not need an alignment. */
    impl Lanes for Avx2 {
        type V = __m256;
        type Mask = __m256;
        #[inline(always)]
        fn splat(self, x: f32) -> __m256 {
            unsafe { _mm256_set1_ps(x) }
        }
        #[inline(always)]
        fn load(self, x: &[f32; 8]) -> __m256 {
            unsafe { _mm256_loadu_ps(x.as_ptr()) }
        }
        #[inline(always)]
        fn store(self, x: __m256, to: &mut [f32; 8]) {
            unsafe { _mm256_storeu_ps(to.as_mut_ptr(), x) }
        }
        #[inline(always)]
        fn add(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_add_ps(a, b) }
        }
        #[inline(always)]
        fn sub(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_sub_ps(a, b) }
        }
        #[inline(always)]
        fn mul(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_mul_ps(a, b) }
        }
        #[inline(always)]
        fn div(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_div_ps(a, b) }
        }
        #[inline(always)]
        fn mul_add(self, a: __m256, b: __m256, c: __m256) -> __m256 {
            unsafe { _mm256_fmadd_ps(a, b, c) }
        }
        #[inline(always)]
        fn mul_sub(self, a: __m256, b: __m256, c: __m256) -> __m256 {
            unsafe { _mm256_fmsub_ps(a, b, c) }
        }
        #[inline(always)]
        fn max(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_max_ps(a, b) }
        }
        #[inline(always)]
        fn min(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_min_ps(a, b) }
        }
        #[inline(always)]
        fn floor(self, a: __m256) -> __m256 {
            unsafe { _mm256_floor_ps(a) }
        }
        #[inline(always)]
        fn less(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_cmp_ps::<_CMP_LT_OQ>(a, b) }
        }
        #[inline(always)]
        fn less_equal(self, a: __m256, b: __m256) -> __m256 {
            unsafe { _mm256_cmp_ps::<_CMP_LE_OQ>(a, b) }
        }
        #[inline(always)]
        fn select(self, mask: __m256, yes: __m256, no: __m256) -> __m256 {
            unsafe { _mm256_blendv_ps(no, yes, mask) }
        }
        #[inline(always)]
        fn fraction_exponent(self, a: __m256) -> (__m256, __m256) {
            unsafe {
                let bits = _mm256_castps_si256(a);
                let exponent = _mm256_add_epi32(_mm256_srai_epi32::<23>(bits), _mm256_set1_epi32(-126));
                let fraction = _mm256_or_si256(
                    _mm256_and_si256(bits, _mm256_set1_epi32(0x807f_ffffu32 as i32)),
                    _mm256_set1_epi32(0x3f00_0000),
                );
                (_mm256_castsi256_ps(fraction), _mm256_cvtepi32_ps(exponent))
            }
        }
        #[inline(always)]
        fn power_of_two(self, k: __m256) -> __m256 {
            unsafe {
                let shifted = _mm256_slli_epi32::<23>(_mm256_cvttps_epi32(k));
                _mm256_castsi256_ps(_mm256_add_epi32(shifted, _mm256_set1_epi32(0x3f80_0000)))
            }
        }
    }
}
