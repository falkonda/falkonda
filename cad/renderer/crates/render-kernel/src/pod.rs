/* SPDX-License-Identifier: Apache-2.0 */

//! Plain data: types that are nothing but their bytes. The scene arrays of the original, its `KernelData` and the
//! shader programs (nodes of different sizes one after the other in `svm_nodes`) are read in place through this.
//!
//! This file and `closure/array.rs` are the only ones of the crate with `unsafe` code. Here it is needed because Rust has no checked way of its own to
//! look at the same bytes as another type, and copying every shader node or scene array instead costs time.

#![allow(unsafe_code)]

use render_math::*;

/// How a type is built up. For printing and comparing dumps field by field.
#[derive(Debug)]
pub struct PodType {
    pub name: &'static str,
    pub size: usize,
    pub kind: PodKind,
}

#[derive(Debug)]
pub enum PodKind {
    U8,
    U16,
    U32,
    U64,
    I32,
    F32,
    Array(&'static PodType, usize),
    Struct(&'static [PodField]),
}

#[derive(Debug)]
pub struct PodField {
    pub name: &'static str,
    pub offset: usize,
    pub ty: &'static PodType,
}

/// # Safety
/// Every pattern of bits must be a valid value, there must be no padding between or after the fields that is not a
/// field of its own, and no pointers. [`pod_struct!`] checks this while compiling.
pub unsafe trait Pod: Copy + 'static {
    const TYPE: PodType;

    /// All bytes zero.
    #[inline(always)]
    fn zeroed() -> Self {
        /* SAFETY: every pattern of bits is valid. */
        unsafe { core::mem::zeroed() }
    }
}

macro_rules! pod_basic {
    ($($t:ty: $k:ident;)+) => {$(
        /* SAFETY: numbers without padding. */
        unsafe impl Pod for $t {
            const TYPE: PodType = PodType { name: stringify!($t), size: size_of::<$t>(), kind: PodKind::$k };
        }
    )+};
}
pod_basic! { u8: U8; u16: U16; u32: U32; u64: U64; i32: I32; f32: F32; }
/* A half precision number is a `repr(transparent)` u16. */
pod_basic! { render_math::Half: U16; }

/* SAFETY: an array has no padding of its own. */
unsafe impl<T: Pod, const N: usize> Pod for [T; N] {
    const TYPE: PodType = PodType { name: "array", size: size_of::<[T; N]>(), kind: PodKind::Array(&T::TYPE, N) };
}

/// Checks a `repr(C)` struct while compiling: each field is plain data and their sizes add up to that of the whole.
#[doc(hidden)]
#[macro_export]
macro_rules! impl_pod {
    ($name:ty { $($f:ident: $t:ty),+ $(,)? }) => {
        const _: () = assert!(
            size_of::<$name>() == 0 $(+ size_of::<$t>())+,
            concat!(stringify!($name), " has padding that is not a field")
        );
        /* SAFETY: every field is `Pod` (the constants below need it) and there is no hidden padding (checked above). */
        #[allow(unsafe_code)]
        unsafe impl $crate::pod::Pod for $name {
            const TYPE: $crate::pod::PodType = $crate::pod::PodType {
                name: stringify!($name),
                size: size_of::<$name>(),
                kind: $crate::pod::PodKind::Struct(&[
                    $($crate::pod::PodField {
                        name: stringify!($f),
                        offset: core::mem::offset_of!($name, $f),
                        ty: &<$t as $crate::pod::Pod>::TYPE,
                    }),+
                ]),
            };
        }
    };
}

/// Makes a `repr(C)` struct that is [`Pod`]. Its default value is all zero, unless it is started with `no_default;`.
#[macro_export]
macro_rules! pod_struct {
    (no_default; $(#[$m:meta])* pub struct $name:ident { $($(#[$fm:meta])* pub $f:ident: $t:ty),+ $(,)? }) => {
        $(#[$m])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug)]
        pub struct $name { $($(#[$fm])* pub $f: $t),+ }
        $crate::impl_pod!($name { $($f: $t),+ });
    };
    ($(#[$m:meta])* pub struct $name:ident { $($body:tt)+ }) => {
        $crate::pod_struct! { no_default; $(#[$m])* pub struct $name { $($body)+ } }
        impl Default for $name {
            #[inline(always)]
            fn default() -> Self {
                <Self as $crate::pod::Pod>::zeroed()
            }
        }
    };
}

/* Types of render-math that occur in the scene. */
impl_pod!(Float2 { x: f32, y: f32 });
impl_pod!(Float3 { x: f32, y: f32, z: f32, w: f32 });
impl_pod!(Float4 { x: f32, y: f32, z: f32, w: f32 });
impl_pod!(PackedFloat3 { x: f32, y: f32, z: f32 });
impl_pod!(PackedFloat4 { x: f32, y: f32, z: f32, w: f32 });
impl_pod!(Uint3 { x: u32, y: u32, z: u32 });
impl_pod!(Uchar4 { x: u8, y: u8, z: u8, w: u8 });
impl_pod!(Ushort4 { x: u16, y: u16, z: u16, w: u16 });
impl_pod!(Quaternion { w: f32, x: f32, y: f32, z: f32 });
impl_pod!(Transform { x: Float4, y: Float4, z: Float4 });
impl_pod!(PackedTransform { x: PackedFloat4, y: PackedFloat4, z: PackedFloat4 });
impl_pod!(DecomposedTransform { x: Float4, y: Float4, z: Float4, w: Float4 });
impl_pod!(ProjectionTransform { x: Float4, y: Float4, z: Float4, w: Float4 });
impl_pod!(Extrema<f32> { min: f32, max: f32 });
impl_pod!(PackedNormal { value: u32 });

/// The same memory seen as a slice of another type. `None` if it starts at an address that is not a multiple of B's
/// alignment or if its size is not a multiple of B's size.
#[inline(always)]
pub fn try_cast_slice<A: Pod, B: Pod>(a: &[A]) -> Option<&[B]> {
    let bytes = size_of_val(a);
    if size_of::<B>() == 0
        || !(a.as_ptr() as usize).is_multiple_of(align_of::<B>())
        || !bytes.is_multiple_of(size_of::<B>())
    {
        return None;
    }
    /* SAFETY: aligned, inside the memory of `a`, borrowed as long as it, and any bytes are a valid B. */
    Some(unsafe { core::slice::from_raw_parts(a.as_ptr().cast::<B>(), bytes / size_of::<B>()) })
}

/// [`try_cast_slice`] for where it cannot fail.
#[inline(always)]
#[track_caller]
pub fn cast_slice<A: Pod, B: Pod>(a: &[A]) -> &[B] {
    try_cast_slice(a).expect("size and alignment fit")
}

#[inline(always)]
#[track_caller]
pub fn cast_slice_mut<A: Pod, B: Pod>(a: &mut [A]) -> &mut [B] {
    let bytes = size_of_val(a);
    assert!(
        size_of::<B>() != 0
            && (a.as_ptr() as usize).is_multiple_of(align_of::<B>())
            && bytes.is_multiple_of(size_of::<B>()),
        "size and alignment fit"
    );
    /* SAFETY: as above; the only borrow of `a`, and any bytes written are a valid A. */
    unsafe { core::slice::from_raw_parts_mut(a.as_mut_ptr().cast::<B>(), bytes / size_of::<B>()) }
}

/// The start of a slice as one value of another type.
#[inline(always)]
#[track_caller]
pub fn cast_ref<A: Pod, B: Pod>(a: &[A]) -> &B {
    const { assert!(align_of::<A>() >= align_of::<B>() && size_of::<B>() != 0) };
    assert!(size_of::<B>() <= size_of_val(a), "read past the end");
    /* SAFETY: size checked, alignment checked while compiling, borrowed as long as `a`, any bytes are a valid B. */
    unsafe { &*a.as_ptr().cast::<B>() }
}

#[inline(always)]
#[track_caller]
pub fn cast_mut<A: Pod, B: Pod>(a: &mut [A]) -> &mut B {
    const { assert!(align_of::<A>() >= align_of::<B>() && size_of::<B>() != 0) };
    assert!(size_of::<B>() <= size_of_val(a), "write past the end");
    /* SAFETY: as above; the only borrow of `a`, and any bytes written are a valid A. */
    unsafe { &mut *a.as_mut_ptr().cast::<B>() }
}

#[inline(always)]
pub fn bytes_of<T: Pod>(a: &T) -> &[u8] {
    cast_slice(core::slice::from_ref(a))
}

/// One value from bytes that need not be aligned. `None` if there are too few.
#[inline(always)]
pub fn read_unaligned<T: Pod>(bytes: &[u8]) -> Option<T> {
    if bytes.len() < size_of::<T>() {
        return None;
    }
    /* SAFETY: size checked, any bytes are a valid T. */
    Some(unsafe { bytes.as_ptr().cast::<T>().read_unaligned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cast_checks_size_and_alignment() {
        let a = [1u32, 2, 3, 4, 5];
        assert!(try_cast_slice::<u32, u64>(&a).is_none());
        assert_eq!(cast_slice::<u32, u8>(&a).len(), 20);
        assert_eq!(cast_slice::<u32, u8>(&a)[4], 2);
        assert!(try_cast_slice::<u8, u32>(&cast_slice::<u32, u8>(&a)[1..5]).is_none());
        assert_eq!(cast_slice::<u8, u32>(&cast_slice::<u32, u8>(&a)[4..8]), &[2]);
        assert_eq!(read_unaligned::<u32>(&[9, 1, 0, 0, 0][1..]), Some(1));
        assert_eq!(read_unaligned::<u32>(&[9, 1, 0]), None);
        assert_eq!(cast_ref::<u32, Uint3>(&a[2..]).z, 5);
    }

    #[test]
    #[should_panic(expected = "past the end")]
    fn cast_ref_past_the_end() {
        cast_ref::<u32, Uint3>(&[1, 2]);
    }

    #[test]
    fn write_through() {
        let mut a = [0u32; 4];
        *cast_mut::<u32, f32>(&mut a[2..]) = 1.0;
        cast_slice_mut::<u32, u8>(&mut a)[0] = 7;
        assert_eq!(a, [7, 0, 0x3f80_0000, 0]);
    }
}
