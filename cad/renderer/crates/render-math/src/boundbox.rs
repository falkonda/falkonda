/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/boundbox.h`.

use crate::math_base::{FLT_MAX, fabsf};
use crate::overload::{clamp, isfinite_safe, max, min};
use crate::transform::{Transform, transform_point};
use crate::types_float2::Float2;
use crate::types_float3::{Float3, make_float3};
use core::ops::Mul;

/// 3D BoundBox
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BoundBox {
    pub min: Float3,
    pub max: Float3,
}

#[inline(always)]
fn isfinite(p: Float3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

impl From<Float3> for BoundBox {
    #[inline(always)]
    fn from(pt: Float3) -> Self {
        BoundBox { min: pt, max: pt }
    }
}

impl BoundBox {
    #[inline(always)]
    pub const fn new(min: Float3, max: Float3) -> Self {
        BoundBox { min, max }
    }

    /// `BoundBox::empty`
    #[inline(always)]
    pub const fn empty() -> Self {
        BoundBox { min: make_float3(FLT_MAX, FLT_MAX, FLT_MAX), max: make_float3(-FLT_MAX, -FLT_MAX, -FLT_MAX) }
    }

    /// `grow(float3)`
    #[inline(always)]
    pub fn grow(&mut self, pt: Float3) {
        /* the order of arguments to min is such that if pt is nan, it will not
         * influence the resulting bounding box */
        self.min = min(pt, self.min);
        self.max = max(pt, self.max);
    }

    /// `grow(float3, float)`
    #[inline(always)]
    pub fn grow_border(&mut self, pt: Float3, border: f32) {
        let shift = make_float3(border, border, border);
        self.min = min(pt - shift, self.min);
        self.max = max(pt + shift, self.max);
    }

    /// `grow(BoundBox)`
    #[inline(always)]
    pub fn grow_box(&mut self, bbox: &BoundBox) {
        self.min = min(bbox.min, self.min);
        self.max = max(bbox.max, self.max);
    }

    /// `grow_safe(float3)`
    #[inline(always)]
    pub fn grow_safe(&mut self, pt: Float3) {
        if isfinite(pt) {
            self.grow(pt);
        }
    }

    /// `grow_safe(float3, float)`
    #[inline(always)]
    pub fn grow_safe_border(&mut self, pt: Float3, border: f32) {
        if isfinite(pt) && border.is_finite() {
            self.grow_border(pt, border);
        }
    }

    /// `grow_safe(BoundBox)`
    #[inline(always)]
    pub fn grow_safe_box(&mut self, bbox: &BoundBox) {
        if isfinite_safe(bbox.min) {
            self.min = min(bbox.min, self.min);
        }
        if isfinite_safe(bbox.max) {
            self.max = max(bbox.max, self.max);
        }
    }

    #[inline(always)]
    pub fn intersect(&mut self, bbox: &BoundBox) {
        self.min = max(self.min, bbox.min);
        self.max = min(self.max, bbox.max);
    }

    #[inline(always)]
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn safe_area(&self) -> f32 {
        if !((self.min.x <= self.max.x) && (self.min.y <= self.max.y) && (self.min.z <= self.max.z)) {
            return 0.0;
        }

        self.area()
    }

    #[inline(always)]
    pub fn area(&self) -> f32 {
        self.half_area() * 2.0
    }

    #[inline(always)]
    pub fn half_area(&self) -> f32 {
        let d = self.max - self.min;
        d.x * d.z + d.y * d.z + d.x * d.y
    }

    #[inline(always)]
    pub fn center(&self) -> Float3 {
        0.5 * (self.min + self.max)
    }

    #[inline(always)]
    pub fn center2(&self) -> Float3 {
        self.min + self.max
    }

    #[inline(always)]
    pub fn size(&self) -> Float3 {
        self.max - self.min
    }

    #[inline(always)]
    pub fn valid(&self) -> bool {
        (self.min.x <= self.max.x)
            && (self.min.y <= self.max.y)
            && (self.min.z <= self.max.z)
            && isfinite(self.min)
            && isfinite(self.max)
    }

    pub fn transformed(&self, tfm: &Transform) -> BoundBox {
        let mut result = BoundBox::empty();

        /* Avoid transforming empty bounding box since the code below performs per-corner transform
         * which will convert non-valid bounds to valid. */
        if !self.valid() {
            return result;
        }

        for i in 0..8 {
            let p = make_float3(
                if i & 1 != 0 { self.min.x } else { self.max.x },
                if i & 2 != 0 { self.min.y } else { self.max.y },
                if i & 4 != 0 { self.min.z } else { self.max.z },
            );

            result.grow(transform_point(tfm, p));
        }

        result
    }

    #[inline(always)]
    pub fn intersects(&self, other: &BoundBox) -> bool {
        let center_diff = self.center() - other.center();
        let total_size = (self.size() + other.size()) * 0.5;
        fabsf(center_diff.x) <= total_size.x
            && fabsf(center_diff.y) <= total_size.y
            && fabsf(center_diff.z) <= total_size.z
    }
}

/// `merge(BoundBox, float3)`
#[inline(always)]
pub fn merge_point(bbox: &BoundBox, pt: Float3) -> BoundBox {
    BoundBox::new(min(bbox.min, pt), max(bbox.max, pt))
}

/// `merge(BoundBox, BoundBox)`
#[inline(always)]
pub fn merge(a: &BoundBox, b: &BoundBox) -> BoundBox {
    BoundBox::new(min(a.min, b.min), max(a.max, b.max))
}

/// `merge(BoundBox, BoundBox, BoundBox, BoundBox)`
#[inline(always)]
pub fn merge4(a: &BoundBox, b: &BoundBox, c: &BoundBox, d: &BoundBox) -> BoundBox {
    merge(&merge(a, b), &merge(c, d))
}

/// `intersect(BoundBox, BoundBox)`
#[inline(always)]
pub fn intersect(a: &BoundBox, b: &BoundBox) -> BoundBox {
    BoundBox::new(max(a.min, b.min), min(a.max, b.max))
}

/// `intersect(BoundBox, BoundBox, BoundBox)`
#[inline(always)]
pub fn intersect3(a: &BoundBox, b: &BoundBox, c: &BoundBox) -> BoundBox {
    intersect(a, &intersect(b, c))
}

/// 2D BoundBox
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundBox2D {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}

/// `BoundBox2D(radius)`
impl From<Float2> for BoundBox2D {
    #[inline(always)]
    fn from(radius: Float2) -> Self {
        BoundBox2D { left: -radius.x, right: radius.x, bottom: -radius.y, top: radius.y }
    }
}

impl Mul<f32> for BoundBox2D {
    type Output = BoundBox2D;
    #[inline(always)]
    fn mul(self, f: f32) -> BoundBox2D {
        BoundBox2D { left: self.left * f, right: self.right * f, bottom: self.bottom * f, top: self.top * f }
    }
}

impl BoundBox2D {
    /// `BoundBox2D::full`
    pub const fn full() -> Self {
        BoundBox2D { left: 0.0, right: 1.0, bottom: 0.0, top: 1.0 }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.top - self.bottom
    }

    pub fn is_empty(&self) -> bool {
        self.width() == 0.0 && self.height() == 0.0
    }

    pub fn subset(&self, other: &BoundBox2D) -> BoundBox2D {
        BoundBox2D {
            left: self.left + other.left * (self.right - self.left),
            right: self.left + other.right * (self.right - self.left),
            bottom: self.bottom + other.bottom * (self.top - self.bottom),
            top: self.bottom + other.top * (self.top - self.bottom),
        }
    }

    pub fn make_relative_to(&self, other: &BoundBox2D) -> BoundBox2D {
        BoundBox2D {
            left: (self.left - other.left) / (other.right - other.left),
            right: (self.right - other.left) / (other.right - other.left),
            bottom: (self.bottom - other.bottom) / (other.top - other.bottom),
            top: (self.top - other.bottom) / (other.top - other.bottom),
        }
    }

    /// The original's defaults are 0 and 1.
    pub fn clamp(&self, mn: f32, mx: f32) -> BoundBox2D {
        BoundBox2D {
            left: clamp(self.left, mn, mx),
            right: clamp(self.right, mn, mx),
            bottom: clamp(self.bottom, mn, mx),
            top: clamp(self.top, mn, mx),
        }
    }

    pub fn offset(&self, offset: Float2) -> BoundBox2D {
        BoundBox2D {
            left: self.left + offset.x,
            right: self.right + offset.x,
            bottom: self.bottom + offset.y,
            top: self.top + offset.y,
        }
    }
}
