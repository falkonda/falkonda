/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/voronoi.h`.
//!
//! The original writes every function four times, for one to four dimensions. The versions for two, three and four
//! dimensions differ only in the types and in the number of loops, so there is one here for a [`VoronoiPoint`].

use core::ops::{Add, Div, Mul, Sub};

use render_math::*;

use crate::features::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/*
 * SPDX-License-Identifier: MIT
 * Original code is copyright (c) 2013 Inigo Quilez.
 *
 * Smooth Voronoi:
 *
 * - https://wiki.blender.org/wiki/User:OmarSquircleArt/GSoC2019/Documentation/Smooth_Voronoi
 *
 * Distance To Edge based on:
 *
 * - https://www.iquilezles.org/www/articles/voronoilines/voronoilines.htm
 * - https://www.shadertoy.com/view/ldl3W8
 *
 * With optimization to change -2..2 scan window to -1..1 for better performance,
 * as explained in https://www.shadertoy.com/view/llG3zy.
 */

#[derive(Clone, Copy)]
pub struct VoronoiParams {
    pub scale: f32,
    pub detail: f32,
    pub roughness: f32,
    pub lacunarity: f32,
    pub smoothness: f32,
    pub exponent: f32,
    pub randomness: f32,
    pub max_distance: f32,
    pub normalize: bool,
    pub feature: NodeVoronoiFeature,
    pub metric: NodeVoronoiDistanceMetric,
}

#[derive(Clone, Copy)]
pub struct VoronoiOutput {
    pub distance: f32,
    pub color: Float3,
    pub position: Float4,
}

impl Default for VoronoiOutput {
    fn default() -> Self {
        VoronoiOutput { distance: 0.0, color: zero_float3(), position: zero_float4() }
    }
}

/// `Float2`, `Float3` or `Float4`: a point in a grid of cells with whole coordinates.
pub trait VoronoiPoint:
    Copy
    + Add<Output = Self>
    + Sub<Output = Self>
    + Sub<f32, Output = Self>
    + Mul<f32, Output = Self>
    + Div<f32, Output = Self>
    + MakeZero
    + Dot<Output = f32>
    + Floor<Output = Self>
    + Fabs<Output = Self>
    + Normalize<Output = Self>
    + Distance<Output = f32>
    + LenSquared<Output = f32>
    + ReduceAdd<Output = f32>
    + ReduceMax<Output = f32>
    + Power
{
    type Cell: Copy + Add<Output = Self::Cell>;
    const DIMENSIONS: usize;
    /// The first components of (i, j, k, u).
    fn cell(i: i32, j: i32, k: i32, u: i32) -> Self::Cell;
    fn to_cell(self) -> Self::Cell;
    fn from_cell(cell: Self::Cell) -> Self;
    fn hash(cell: Self::Cell) -> Self;
    fn hash_to_float3(cell: Self::Cell) -> Float3;
    fn voronoi_position(self) -> Float4;
    /// `mix`
    fn mix(self, b: Self, t: f32) -> Self;
}

macro_rules! voronoi_point {
    ($($T:ident $C:ident $dimensions:literal, |$i:ident $j:ident $k:ident $u:ident| $cell:expr, $hash:ident $hash3:ident $position:expr;)+) => {$(
        impl VoronoiPoint for $T {
            type Cell = $C;
            const DIMENSIONS: usize = $dimensions;
            #[inline(always)]
            #[allow(unused_variables)]
            fn cell($i: i32, $j: i32, $k: i32, $u: i32) -> $C {
                $cell
            }
            #[inline(always)]
            fn to_cell(self) -> $C {
                self.into()
            }
            #[inline(always)]
            fn from_cell(cell: $C) -> $T {
                cell.into()
            }
            #[inline(always)]
            fn hash(cell: $C) -> $T {
                $hash(cell)
            }
            #[inline(always)]
            fn hash_to_float3(cell: $C) -> Float3 {
                $hash3(cell)
            }
            #[inline(always)]
            fn voronoi_position(self) -> Float4 {
                let position: fn($T) -> Float4 = $position;
                position(self)
            }
            #[inline(always)]
            fn mix(self, b: $T, t: f32) -> $T {
                mix(self, b, t)
            }
        }
    )+};
}
voronoi_point! {
    Float2 Int2 2, |i j k u| make_int2(i, j), hash_int2_to_float2 hash_int2_to_float3 |p| make_float4(p.x, p.y, 0.0, 0.0);
    Float3 Int3 3, |i j k u| make_int3(i, j, k), hash_int3_to_float3 hash_int3_to_float3 |p| p.into();
    Float4 Int4 4, |i j k u| make_int4(i, j, k, u), hash_int4_to_float4 hash_int4_to_float3 |p| p;
}

/// The nested loops over the cells with offsets from `-reach` to `reach`; the first coordinate runs fastest.
#[inline(always)]
fn for_cells<T: VoronoiPoint>(reach: i32, mut f: impl FnMut(T::Cell, bool)) {
    let reach_u = if T::DIMENSIONS > 3 { reach } else { 0 };
    let reach_k = if T::DIMENSIONS > 2 { reach } else { 0 };
    for u in -reach_u..=reach_u {
        for k in -reach_k..=reach_k {
            for j in -reach..=reach {
                for i in -reach..=reach {
                    f(T::cell(i, j, k, u), i == 0 && j == 0 && k == 0 && u == 0);
                }
            }
        }
    }
}

/* ***** Distances ***** */

/// `voronoi_distance(float a, float b)`
#[inline(always)]
pub fn voronoi_distance_1d(a: f32, b: f32) -> f32 {
    fabsf(b - a)
}

pub fn voronoi_distance<T: VoronoiPoint>(a: T, b: T, params: &VoronoiParams) -> f32 {
    if params.metric == NODE_VORONOI_EUCLIDEAN {
        return distance(a, b);
    }
    if params.metric == NODE_VORONOI_MANHATTAN {
        return reduce_add(fabs(a - b));
    }
    if params.metric == NODE_VORONOI_CHEBYCHEV {
        return reduce_max(fabs(a - b));
    }
    if params.metric == NODE_VORONOI_MINKOWSKI {
        return powf(reduce_add(power(fabs(a - b), params.exponent)), 1.0 / params.exponent);
    }
    0.0
}

/* Possibly cheaper/faster version of Voronoi distance, in a way that does not change
 * logic of "which distance is the closest?". */
pub fn voronoi_distance_bound<T: VoronoiPoint>(a: T, b: T, params: &VoronoiParams) -> f32 {
    if params.metric == NODE_VORONOI_EUCLIDEAN {
        return len_squared(a - b);
    }
    if params.metric == NODE_VORONOI_MANHATTAN {
        return reduce_add(fabs(a - b));
    }
    if params.metric == NODE_VORONOI_CHEBYCHEV {
        return reduce_max(fabs(a - b));
    }
    if params.metric == NODE_VORONOI_MINKOWSKI {
        return reduce_add(power(fabs(a - b), params.exponent));
    }
    0.0
}

/// What the fractal functions need: the functions for one point, in any number of dimensions.
pub trait VoronoiInput: Copy + Mul<f32, Output = Self> {
    fn voronoi_f1(params: &VoronoiParams, coord: Self) -> VoronoiOutput;
    fn voronoi_smooth_f1(params: &VoronoiParams, coord: Self) -> VoronoiOutput;
    fn voronoi_f2(params: &VoronoiParams, coord: Self) -> VoronoiOutput;
    fn voronoi_distance_to_edge(params: &VoronoiParams, coord: Self) -> f32;
    fn voronoi_n_sphere_radius(params: &VoronoiParams, coord: Self) -> f32;
}

/* **** 1D Voronoi **** */

fn voronoi_position_1d(coord: f32) -> Float4 {
    make_float4(0.0, 0.0, 0.0, coord)
}

impl VoronoiInput for f32 {
    fn voronoi_f1(params: &VoronoiParams, coord: f32) -> VoronoiOutput {
        let cellPosition = floorf(coord);
        let localPosition = coord - cellPosition;

        let mut minDistance = FLT_MAX;
        let mut targetOffset = 0.0;
        let mut targetPosition = 0.0;
        for i in -1..=1 {
            let cellOffset = i as f32;
            let pointPosition = cellOffset + hash_float_to_float(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance_1d(pointPosition, localPosition);
            if distanceToPoint < minDistance {
                targetOffset = cellOffset;
                minDistance = distanceToPoint;
                targetPosition = pointPosition;
            }
        }

        VoronoiOutput {
            distance: minDistance,
            color: hash_float_to_float3(cellPosition + targetOffset),
            position: voronoi_position_1d(targetPosition + cellPosition),
        }
    }

    fn voronoi_smooth_f1(params: &VoronoiParams, coord: f32) -> VoronoiOutput {
        let cellPosition = floorf(coord);
        let localPosition = coord - cellPosition;

        let mut smoothDistance = 0.0;
        let mut smoothPosition = 0.0;
        let mut smoothColor = make_float3(0.0, 0.0, 0.0);
        let mut h = -1.0;
        for i in -2..=2 {
            let cellOffset = i as f32;
            let pointPosition = cellOffset + hash_float_to_float(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance_1d(pointPosition, localPosition);
            h = if h == -1.0 {
                1.0
            } else {
                smoothstep(0.0, 1.0, 0.5 + 0.5 * (smoothDistance - distanceToPoint) / params.smoothness)
            };
            let mut correctionFactor = params.smoothness * h * (1.0 - h);
            smoothDistance = mix(smoothDistance, distanceToPoint, h) - correctionFactor;
            correctionFactor /= 1.0 + 3.0 * params.smoothness;
            let cellColor = hash_float_to_float3(cellPosition + cellOffset);
            smoothColor = mix(smoothColor, cellColor, h) - correctionFactor;
            smoothPosition = mix(smoothPosition, pointPosition, h) - correctionFactor;
        }

        VoronoiOutput {
            distance: smoothDistance,
            color: smoothColor,
            position: voronoi_position_1d(cellPosition + smoothPosition),
        }
    }

    fn voronoi_f2(params: &VoronoiParams, coord: f32) -> VoronoiOutput {
        let cellPosition = floorf(coord);
        let localPosition = coord - cellPosition;

        let mut distanceF1 = FLT_MAX;
        let mut distanceF2 = FLT_MAX;
        let mut offsetF1 = 0.0;
        let mut positionF1 = 0.0;
        let mut offsetF2 = 0.0;
        let mut positionF2 = 0.0;
        for i in -1..=1 {
            let cellOffset = i as f32;
            let pointPosition = cellOffset + hash_float_to_float(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance_1d(pointPosition, localPosition);
            if distanceToPoint < distanceF1 {
                distanceF2 = distanceF1;
                distanceF1 = distanceToPoint;
                offsetF2 = offsetF1;
                offsetF1 = cellOffset;
                positionF2 = positionF1;
                positionF1 = pointPosition;
            } else if distanceToPoint < distanceF2 {
                distanceF2 = distanceToPoint;
                offsetF2 = cellOffset;
                positionF2 = pointPosition;
            }
        }

        VoronoiOutput {
            distance: distanceF2,
            color: hash_float_to_float3(cellPosition + offsetF2),
            position: voronoi_position_1d(positionF2 + cellPosition),
        }
    }

    fn voronoi_distance_to_edge(params: &VoronoiParams, coord: f32) -> f32 {
        let cellPosition = floorf(coord);
        let localPosition = coord - cellPosition;

        let midPointPosition = hash_float_to_float(cellPosition) * params.randomness;
        let leftPointPosition = -1.0 + hash_float_to_float(cellPosition - 1.0) * params.randomness;
        let rightPointPosition = 1.0 + hash_float_to_float(cellPosition + 1.0) * params.randomness;
        let distanceToMidLeft = fabsf((midPointPosition + leftPointPosition) / 2.0 - localPosition);
        let distanceToMidRight = fabsf((midPointPosition + rightPointPosition) / 2.0 - localPosition);

        min(distanceToMidLeft, distanceToMidRight)
    }

    fn voronoi_n_sphere_radius(params: &VoronoiParams, coord: f32) -> f32 {
        let cellPosition = floorf(coord);
        let localPosition = coord - cellPosition;

        let mut closestPoint = 0.0;
        let mut closestPointOffset = 0.0;
        let mut minDistance = FLT_MAX;
        for i in -1..=1 {
            let cellOffset = i as f32;
            let pointPosition = cellOffset + hash_float_to_float(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = fabsf(pointPosition - localPosition);
            if distanceToPoint < minDistance {
                minDistance = distanceToPoint;
                closestPoint = pointPosition;
                closestPointOffset = cellOffset;
            }
        }

        minDistance = FLT_MAX;
        let mut closestPointToClosestPoint = 0.0;
        for i in -1..=1 {
            if i == 0 {
                continue;
            }
            let cellOffset = i as f32 + closestPointOffset;
            let pointPosition = cellOffset + hash_float_to_float(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = fabsf(closestPoint - pointPosition);
            if distanceToPoint < minDistance {
                minDistance = distanceToPoint;
                closestPointToClosestPoint = pointPosition;
            }
        }

        fabsf(closestPointToClosestPoint - closestPoint) / 2.0
    }
}

/* **** 2D, 3D and 4D Voronoi **** */

impl<T: VoronoiPoint> VoronoiInput for T {
    fn voronoi_f1(params: &VoronoiParams, coord: T) -> VoronoiOutput {
        let cellPosition_f = floor(coord);
        let localPosition = coord - cellPosition_f;
        let cellPosition = cellPosition_f.to_cell();

        let mut minDistance = FLT_MAX;
        let mut targetOffset = T::cell(0, 0, 0, 0);
        let mut targetPosition: T = make_zero();
        for_cells::<T>(1, |cellOffset, _| {
            let pointPosition = T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance_bound(pointPosition, localPosition, params);
            if distanceToPoint < minDistance {
                targetOffset = cellOffset;
                minDistance = distanceToPoint;
                targetPosition = pointPosition;
            }
        });

        VoronoiOutput {
            distance: voronoi_distance(targetPosition, localPosition, params),
            color: T::hash_to_float3(cellPosition + targetOffset),
            position: (targetPosition + cellPosition_f).voronoi_position(),
        }
    }

    fn voronoi_smooth_f1(params: &VoronoiParams, coord: T) -> VoronoiOutput {
        let cellPosition_f = floor(coord);
        let localPosition = coord - cellPosition_f;
        let cellPosition = cellPosition_f.to_cell();

        let mut smoothDistance = 0.0;
        let mut smoothColor = make_float3(0.0, 0.0, 0.0);
        let mut smoothPosition: T = make_zero();
        let mut h = -1.0;
        for_cells::<T>(2, |cellOffset, _| {
            let pointPosition = T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance(pointPosition, localPosition, params);
            h = if h == -1.0 {
                1.0
            } else {
                smoothstep(0.0, 1.0, 0.5 + 0.5 * (smoothDistance - distanceToPoint) / params.smoothness)
            };
            let mut correctionFactor = params.smoothness * h * (1.0 - h);
            smoothDistance = mix(smoothDistance, distanceToPoint, h) - correctionFactor;
            correctionFactor /= 1.0 + 3.0 * params.smoothness;
            let cellColor = T::hash_to_float3(cellPosition + cellOffset);
            smoothColor = mix(smoothColor, cellColor, h) - correctionFactor;
            smoothPosition = smoothPosition.mix(pointPosition, h) - correctionFactor;
        });

        VoronoiOutput {
            distance: smoothDistance,
            color: smoothColor,
            position: (cellPosition_f + smoothPosition).voronoi_position(),
        }
    }

    fn voronoi_f2(params: &VoronoiParams, coord: T) -> VoronoiOutput {
        let cellPosition_f = floor(coord);
        let localPosition = coord - cellPosition_f;
        let cellPosition = cellPosition_f.to_cell();

        let mut distanceF1 = FLT_MAX;
        let mut distanceF2 = FLT_MAX;
        let mut offsetF1 = T::cell(0, 0, 0, 0);
        let mut positionF1: T = make_zero();
        let mut offsetF2 = T::cell(0, 0, 0, 0);
        let mut positionF2: T = make_zero();
        for_cells::<T>(1, |cellOffset, _| {
            let pointPosition = T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness;
            let distanceToPoint = voronoi_distance(pointPosition, localPosition, params);
            if distanceToPoint < distanceF1 {
                distanceF2 = distanceF1;
                distanceF1 = distanceToPoint;
                offsetF2 = offsetF1;
                offsetF1 = cellOffset;
                positionF2 = positionF1;
                positionF1 = pointPosition;
            } else if distanceToPoint < distanceF2 {
                distanceF2 = distanceToPoint;
                offsetF2 = cellOffset;
                positionF2 = pointPosition;
            }
        });

        VoronoiOutput {
            distance: distanceF2,
            color: T::hash_to_float3(cellPosition + offsetF2),
            position: (positionF2 + cellPosition_f).voronoi_position(),
        }
    }

    fn voronoi_distance_to_edge(params: &VoronoiParams, coord: T) -> f32 {
        let cellPosition_f = floor(coord);
        let localPosition = coord - cellPosition_f;
        let cellPosition = cellPosition_f.to_cell();

        let mut vectorToClosest: T = make_zero();
        let mut minDistance = FLT_MAX;
        for_cells::<T>(1, |cellOffset, _| {
            let vectorToPoint =
                T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness - localPosition;
            let distanceToPoint = dot(vectorToPoint, vectorToPoint);
            if distanceToPoint < minDistance {
                minDistance = distanceToPoint;
                vectorToClosest = vectorToPoint;
            }
        });

        minDistance = FLT_MAX;
        for_cells::<T>(1, |cellOffset, _| {
            let vectorToPoint =
                T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness - localPosition;
            let perpendicularToEdge = vectorToPoint - vectorToClosest;
            if dot(perpendicularToEdge, perpendicularToEdge) > 0.0001 {
                let distanceToEdge = dot((vectorToClosest + vectorToPoint) / 2.0, normalize(perpendicularToEdge));
                minDistance = min(minDistance, distanceToEdge);
            }
        });

        minDistance
    }

    fn voronoi_n_sphere_radius(params: &VoronoiParams, coord: T) -> f32 {
        let cellPosition_f = floor(coord);
        let localPosition = coord - cellPosition_f;
        let cellPosition = cellPosition_f.to_cell();

        let mut closestPoint: T = make_zero();
        let mut closestPointOffset = T::cell(0, 0, 0, 0);
        let mut minDistanceSq = FLT_MAX;
        for_cells::<T>(1, |cellOffset, _| {
            let pointPosition = T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness;
            let distanceToPointSq = len_squared(pointPosition - localPosition);
            if distanceToPointSq < minDistanceSq {
                minDistanceSq = distanceToPointSq;
                closestPoint = pointPosition;
                closestPointOffset = cellOffset;
            }
        });

        minDistanceSq = FLT_MAX;
        let mut closestPointToClosestPoint: T = make_zero();
        for_cells::<T>(1, |cell, is_center| {
            if is_center {
                return;
            }
            let cellOffset = cell + closestPointOffset;
            let pointPosition = T::from_cell(cellOffset) + T::hash(cellPosition + cellOffset) * params.randomness;
            let distanceToPointSq = len_squared(closestPoint - pointPosition);
            if distanceToPointSq < minDistanceSq {
                minDistanceSq = distanceToPointSq;
                closestPointToClosestPoint = pointPosition;
            }
        });

        distance(closestPointToClosestPoint, closestPoint) / 2.0
    }
}

/* **** Fractal Voronoi **** */

/* The fractalization logic is the same as for fBM Noise, except that some additions are replaced
 * by lerps. */
pub fn fractal_voronoi_x_fx<T: VoronoiInput>(params: &VoronoiParams, coord: T) -> VoronoiOutput {
    let mut amplitude = 1.0;
    let mut max_amplitude = 0.0;
    let mut scale = 1.0;

    let mut output = VoronoiOutput::default();
    let zero_input = params.detail == 0.0 || params.roughness == 0.0;

    let mut i = 0;
    while i as f32 <= ceilf(params.detail) {
        let octave = if params.feature == NODE_VORONOI_F2 {
            T::voronoi_f2(params, coord * scale)
        } else if params.feature == NODE_VORONOI_SMOOTH_F1 && params.smoothness != 0.0 {
            T::voronoi_smooth_f1(params, coord * scale)
        } else {
            T::voronoi_f1(params, coord * scale)
        };

        if zero_input {
            max_amplitude = 1.0;
            output = octave;
            break;
        }
        if i as f32 <= params.detail {
            max_amplitude += amplitude;
            output.distance += octave.distance * amplitude;
            output.color += octave.color * amplitude;
            output.position = mix(output.position, octave.position / scale, amplitude);
            scale *= params.lacunarity;
            amplitude *= params.roughness;
        } else {
            let remainder = params.detail - floorf(params.detail);
            if remainder != 0.0 {
                max_amplitude = mix(max_amplitude, max_amplitude + amplitude, remainder);
                output.distance = mix(output.distance, output.distance + octave.distance * amplitude, remainder);
                output.color = mix(output.color, output.color + octave.color * amplitude, remainder);
                output.position =
                    mix(output.position, mix(output.position, octave.position / scale, amplitude), remainder);
            }
        }
        i += 1;
    }

    if params.normalize {
        output.distance /= max_amplitude * params.max_distance;
        output.color /= max_amplitude;
    }

    output.position = safe_divide(output.position, params.scale);

    output
}

/* The fractalization logic is the same as for fBM Noise, except that some additions are replaced
 * by lerps. */
pub fn fractal_voronoi_distance_to_edge<T: VoronoiInput>(params: &VoronoiParams, coord: T) -> f32 {
    let mut amplitude = 1.0;
    let mut max_amplitude = params.max_distance;
    let mut scale = 1.0;
    let mut distance = 8.0;

    let zero_input = params.detail == 0.0 || params.roughness == 0.0;

    let mut i = 0;
    while i as f32 <= ceilf(params.detail) {
        let octave_distance = T::voronoi_distance_to_edge(params, coord * scale);

        if zero_input {
            distance = octave_distance;
            break;
        }
        if i as f32 <= params.detail {
            max_amplitude = mix(max_amplitude, params.max_distance / scale, amplitude);
            distance = mix(distance, min(distance, octave_distance / scale), amplitude);
            scale *= params.lacunarity;
            amplitude *= params.roughness;
        } else {
            let remainder = params.detail - floorf(params.detail);
            if remainder != 0.0 {
                let lerp_amplitude = mix(max_amplitude, params.max_distance / scale, amplitude);
                max_amplitude = mix(max_amplitude, lerp_amplitude, remainder);
                let lerp_distance = mix(distance, min(distance, octave_distance / scale), amplitude);
                distance = mix(distance, min(distance, lerp_distance), remainder);
            }
        }
        i += 1;
    }

    if params.normalize {
        distance /= max_amplitude;
    }

    distance
}

fn svm_voronoi_output(
    stack: &mut SVMStack,
    node: &SVMNodeTexVoronoi,
    distance: f32,
    color: Float3,
    position: Float3,
    w: f32,
    radius: f32,
) {
    if stack_valid(node.distance_offset) {
        stack_store_float(stack, node.distance_offset, distance);
    }
    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color);
    }
    if stack_valid(node.position_offset) {
        stack_store_float3(stack, node.position_offset, position);
    }
    if stack_valid(node.w_out_offset) {
        stack_store_float(stack, node.w_out_offset, w);
    }
    if stack_valid(node.radius_offset) {
        stack_store_float(stack, node.radius_offset, radius);
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_voronoi<const NODE_FEATURE_MASK: u64>(stack: &mut SVMStack, node: &SVMNodeTexVoronoi) {
    /* Read from stack. */
    let mut coord = stack_load_float3(stack, node.coord);
    let mut w: f32 = stack_load(stack, node.w);

    let mut params = VoronoiParams {
        feature: node.feature,
        metric: node.metric,
        scale: stack_load(stack, node.scale),
        detail: stack_load(stack, node.detail),
        roughness: stack_load(stack, node.roughness),
        lacunarity: stack_load(stack, node.lacunarity),
        smoothness: stack_load(stack, node.smoothness),
        exponent: stack_load(stack, node.exponent),
        randomness: stack_load(stack, node.randomness),
        max_distance: 0.0,
        normalize: node.normalize != 0,
    };

    params.detail = clamp(params.detail, 0.0, 15.0);
    params.roughness = clamp(params.roughness, 0.0, 1.0);
    params.randomness = clamp(params.randomness, 0.0, 1.0);
    params.smoothness = clamp(params.smoothness / 2.0, 0.0, 0.5);

    coord *= params.scale;
    w *= params.scale;

    /* Compute output, specialized for each dimension. */
    match params.feature {
        NODE_VORONOI_DISTANCE_TO_EDGE => {
            let mut distance = 0.0;
            params.max_distance = 0.5 + 0.5 * params.randomness;
            match node.dimensions {
                1 => distance = fractal_voronoi_distance_to_edge(&params, w),
                2 => distance = fractal_voronoi_distance_to_edge(&params, Float2::from(coord)),
                3 => distance = fractal_voronoi_distance_to_edge(&params, coord),
                4 => distance = fractal_voronoi_distance_to_edge(&params, make_float4_3(coord, w)),
                _ => debug_assert!(false),
            }

            svm_voronoi_output(stack, node, distance, zero_float3(), zero_float3(), 0.0, 0.0);
        }
        NODE_VORONOI_N_SPHERE_RADIUS => {
            let mut radius = 0.0;
            match node.dimensions {
                1 => radius = VoronoiInput::voronoi_n_sphere_radius(&params, w),
                2 => radius = VoronoiInput::voronoi_n_sphere_radius(&params, Float2::from(coord)),
                3 => radius = VoronoiInput::voronoi_n_sphere_radius(&params, coord),
                4 => radius = VoronoiInput::voronoi_n_sphere_radius(&params, make_float4_3(coord, w)),
                _ => debug_assert!(false),
            }

            svm_voronoi_output(stack, node, 0.0, zero_float3(), zero_float3(), 0.0, radius);
        }
        _ => {
            let mut output = VoronoiOutput::default();
            let extra = node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_VORONOI_EXTRA);
            let half = 0.5 + 0.5 * params.randomness;
            let f2_scale = if params.feature == NODE_VORONOI_F2 { 2.0 } else { 1.0 };
            match node.dimensions {
                1 => {
                    params.max_distance = half * f2_scale;
                    output = fractal_voronoi_x_fx(&params, w);
                }
                2 => {
                    if extra {
                        params.max_distance =
                            voronoi_distance(zero_float2(), make_float2(half, half), &params) * f2_scale;
                        output = fractal_voronoi_x_fx(&params, Float2::from(coord));
                    }
                }
                3 => {
                    if extra {
                        params.max_distance =
                            voronoi_distance(zero_float3(), make_float3(half, half, half), &params) * f2_scale;
                        output = fractal_voronoi_x_fx(&params, coord);
                    }
                }
                4 => {
                    if extra {
                        params.max_distance =
                            voronoi_distance(zero_float4(), make_float4(half, half, half, half), &params) * f2_scale;
                        output = fractal_voronoi_x_fx(&params, make_float4_3(coord, w));
                    }
                }
                _ => debug_assert!(false),
            }
            svm_voronoi_output(
                stack,
                node,
                output.distance,
                output.color,
                output.position.into(),
                output.position.w,
                0.0,
            );
        }
    }
}
