/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/tree.h`.
//!
//! This code implements a modified version of the paper [Importance Sampling of Many Lights with
//! Adaptive Tree Splitting](https://fpsunflower.github.io/ckulla/data/many-lights-hpg2018.pdf)
//! by Alejandro Conty Estevez and Christopher Kulla.
//! The original paper traverses both children when the variance of a node is too high (called
//! splitting). However, Cycles does not support multiple lights per shading point. Therefore, we
//! adjust the importance computation: instead of using a conservative measure (i.e., the maximal
//! possible contribution a node could make to a shading point) as in the paper, we additionally
//! compute the minimal possible contribution and choose uniformly between these two measures. Also,
//! support for distant lights is added, which is not included in the paper.

use render_math::*;

use crate::features::*;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::light::area::*;
use crate::light::background::*;
use crate::light::common::*;
use crate::light::point::*;
use crate::light::spot::*;
use crate::light::sun::*;
use crate::light::triangle::*;
use crate::sample::mapping::*;
use crate::types::*;

/// Cosine of the angle subtended by the smallest enclosing sphere of the node bounding box.
pub fn light_tree_cos_bound_subtended_angle(bbox: &KernelBoundingBox, centroid: Float3, P: Float3) -> f32 {
    let distance_to_center_sq = len_squared(P - centroid);
    let radius_sq = len_squared(Float3::from(bbox.max) - centroid);

    /* If P is inside the bounding sphere, `theta_u` covers the whole sphere and return -1.0
     * Otherwise compute cos(theta_u) by substituting our values into the cos_from_sin() formula on
     * the basis that `sin(theta_u) = radius / distance_to_center`. */
    if distance_to_center_sq <= radius_sq { -1.0 } else { safe_sqrtf(1.0 - (radius_sq / distance_to_center_sq)) }
}

/// Compute vector v as in Fig .8. P_v is the corresponding point along the ray.
pub fn compute_v(centroid: Float3, P: Float3, D: Float3, bcone_axis: Float3, t: f32) -> Float3 {
    let unnormalized_v0 = P - centroid;
    let unnormalized_v1 = unnormalized_v0 + D * fminf(t, 1e12);
    let v0 = normalize(unnormalized_v0);
    let v1 = normalize(unnormalized_v1);

    let o0 = v0;
    let mut o1 = zero_float3();
    let mut o2 = zero_float3();
    make_orthonormals_tangent(o0, v1, &mut o1, &mut o2);

    let dot_o0_a = dot(o0, bcone_axis);
    let dot_o1_a = dot(o1, bcone_axis);
    let inv_len = inversesqrtf(sqr(dot_o0_a) + sqr(dot_o1_a));
    let cos_phi0 = dot_o0_a * inv_len;

    if dot_o1_a < 0.0 || dot(v0, v1) > cos_phi0 {
        if dot_o0_a > dot(v1, bcone_axis) { v0 } else { v1 }
    } else {
        cos_phi0 * o0 + dot_o1_a * inv_len * o1
    }
}

#[inline(always)]
pub fn is_light(kemitter: &KernelLightTreeEmitter) -> bool {
    kemitter.light().id < 0
}

#[inline(always)]
pub fn is_mesh(kemitter: &KernelLightTreeEmitter) -> bool {
    !is_light(kemitter) && kemitter.object_id == OBJECT_NONE
}

#[inline(always)]
pub fn is_triangle(kemitter: &KernelLightTreeEmitter) -> bool {
    !is_light(kemitter) && kemitter.object_id != OBJECT_NONE
}

#[inline(always)]
pub fn is_leaf(knode: &KernelLightTreeNode) -> bool {
    /* The distant node is also considered o leaf node. */
    knode.type_ >= LIGHT_TREE_LEAF
}

pub fn light_tree_to_local_space<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    object_id: i32,
    P: &mut Float3,
    N_or_D: &mut Float3,
    t: &mut f32,
) {
    let object_flag = kernel_data_fetch!(kg, object_flag, object_id);
    if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        let mut itfm = transform_empty();
        object_fetch_transform_motion_test(kg, object_id, 0.5, Some(&mut itfm));
        *P = transform_point(&itfm, *P);
        if IN_VOLUME_SEGMENT {
            /* Transform direction. */
            let D_local = transform_direction(&itfm, *N_or_D);
            let mut scale = 0.0;
            *N_or_D = normalize_len(D_local, &mut scale);

            *t *= scale;
        } else if !is_zero(*N_or_D) {
            /* Transform normal. */
            let tfm = object_fetch_transform(kg, object_id, OBJECT_TRANSFORM);
            *N_or_D = normalize(transform_direction_transposed(&tfm, *N_or_D));
        }
    }
}

/// This is the general function for calculating the importance of either a cluster or an emitter.
/// Both of the specialized functions obtain the necessary data before calling this function.
pub fn light_tree_importance<const IN_VOLUME_SEGMENT: bool>(
    N_or_D: Float3,
    has_transmission: bool,
    point_to_centroid: Float3,
    cos_theta_u: f32,
    bcone: &KernelBoundingCone,
    max_distance: f32,
    min_distance: f32,
    energy: f32,
    theta_d: f32,
    max_importance: &mut f32,
    min_importance: &mut f32,
) {
    *max_importance = 0.0;
    *min_importance = 0.0;

    let bcone_axis: Float3 = bcone.axis.into();

    let sin_theta_u = sin_from_cos(cos_theta_u);

    /* cos(theta_i') in the paper, omitted for volume. */
    let mut cos_min_incidence_angle = 1.0;
    let mut cos_max_incidence_angle = 1.0;

    if !IN_VOLUME_SEGMENT {
        let N = N_or_D;
        let cos_theta_i = if has_transmission { fabsf(dot(point_to_centroid, N)) } else { dot(point_to_centroid, N) };
        let sin_theta_i = sin_from_cos(cos_theta_i);

        /* cos_min_incidence_angle = cos(max{theta_i - theta_u, 0}) = cos(theta_i') in the paper */
        cos_min_incidence_angle =
            if cos_theta_i >= cos_theta_u { 1.0 } else { cos_theta_i * cos_theta_u + sin_theta_i * sin_theta_u };

        /* If the node is guaranteed to be behind the surface we're sampling, and the surface is
         * opaque, then we can give the node an importance of 0 as it contributes nothing to the
         * surface. This is more accurate than the bbox test if we are calculating the importance of
         * an emitter with radius. */
        if !has_transmission && cos_min_incidence_angle < 0.0 {
            return;
        }

        /* cos_max_incidence_angle = cos(min{theta_i + theta_u, pi}) */
        cos_max_incidence_angle = fmaxf(cos_theta_i * cos_theta_u - sin_theta_i * sin_theta_u, 0.0);
    }

    let cos_theta;
    let sin_theta;
    if isequal(bcone_axis, -point_to_centroid) {
        /* When `bcone.axis == -point_to_centroid`, dot(bcone.axis, -point_to_centroid) doesn't always
         * return 1 due to floating point precision issues. We account for that case here. */
        cos_theta = 1.0;
        sin_theta = 0.0;
    } else {
        cos_theta = dot(bcone_axis, -point_to_centroid);
        sin_theta = sin_from_cos(cos_theta);
    }

    /* cos(theta - theta_u) */
    let cos_theta_minus_theta_u = cos_theta * cos_theta_u + sin_theta * sin_theta_u;

    let mut cos_theta_o = 0.0;
    let mut sin_theta_o = 0.0;
    fast_sincosf(bcone.theta_o, &mut sin_theta_o, &mut cos_theta_o);

    /* Minimum angle an emitter's axis would form with the direction to the shading point,
     * cos(theta') in the paper. */
    let cos_min_outgoing_angle;
    if (cos_theta >= cos_theta_u) || (cos_theta_minus_theta_u >= cos_theta_o) {
        /* theta - theta_o - theta_u <= 0 */
        cos_min_outgoing_angle = 1.0;
    } else if (bcone.theta_o + bcone.theta_e > M_PI_F)
        || (cos_theta_minus_theta_u > cosf(bcone.theta_o + bcone.theta_e))
    {
        /* theta' = theta - theta_o - theta_u < theta_e */
        let sin_theta_minus_theta_u = sin_from_cos(cos_theta_minus_theta_u);
        cos_min_outgoing_angle = cos_theta_minus_theta_u * cos_theta_o + sin_theta_minus_theta_u * sin_theta_o;
    } else {
        /* Cluster is invisible. */
        return;
    }

    /* TODO: find a good approximation for f_a. */
    let f_a = 1.0_f32;
    /* Use `(theta_b - theta_a) / d` for volume, see Eq. (4) in the paper. */
    *max_importance = fabsf(
        f_a * cos_min_incidence_angle
            * energy
            * cos_min_outgoing_angle
            * if IN_VOLUME_SEGMENT { theta_d / min_distance } else { 1.0 / sqr(min_distance) },
    );

    /* TODO: compute proper min importance for volume. */
    if IN_VOLUME_SEGMENT {
        *min_importance = 0.0;
        return;
    }

    /* cos(theta + theta_o + theta_u) if theta + theta_o + theta_u < theta_e, 0 otherwise */
    let cos_theta_plus_theta_u = cos_theta * cos_theta_u - sin_theta * sin_theta_u;
    if bcone.theta_e - bcone.theta_o < 0.0
        || cos_theta < 0.0
        || cos_theta_u < 0.0
        || cos_theta_plus_theta_u < fast_cosf(bcone.theta_e - bcone.theta_o)
    {
        *min_importance = 0.0;
    } else {
        let sin_theta_plus_theta_u = sin_from_cos(cos_theta_plus_theta_u);
        let cos_max_outgoing_angle = cos_theta_plus_theta_u * cos_theta_o - sin_theta_plus_theta_u * sin_theta_o;
        *min_importance = fabsf(f_a * cos_max_incidence_angle * energy * cos_max_outgoing_angle / sqr(max_distance));
    }
}

pub fn compute_emitter_centroid_and_dir<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    kemitter: &KernelLightTreeEmitter,
    P: Float3,
    centroid: &mut Float3,
    dir: &mut PackedFloat3,
) -> bool {
    if is_light(kemitter) {
        let klight = &kernel_data_fetch!(kg, lights, !(kemitter.light().id));
        *centroid = klight.co.into();

        match klight.type_ {
            LIGHT_SPOT => *dir = klight.spot().dir,
            /* Disk-oriented normal. */
            LIGHT_POINT => *dir = safe_normalize(P - *centroid).into(),
            LIGHT_AREA => *dir = klight.area().dir,
            LIGHT_BACKGROUND => {
                /* Arbitrary centroid and direction. */
                *centroid = make_float3(0.0, 0.0, 1.0);
                *dir = make_float3(0.0, 0.0, -1.0).into();
            }
            LIGHT_SUN => *dir = (*centroid).into(),
            _ => return false,
        }
    } else {
        debug_assert!(is_triangle(kemitter));
        let object = kemitter.object_id;
        let mut vertices = [zero_float3(); 3];
        triangle_vertices(kg, object, kemitter.triangle().id, &mut vertices);
        *centroid = (vertices[0] + vertices[1] + vertices[2]) / 3.0;

        let is_front_only = kemitter.triangle().emission_sampling == EMISSION_SAMPLING_FRONT;
        let is_back_only = kemitter.triangle().emission_sampling == EMISSION_SAMPLING_BACK;
        if is_front_only || is_back_only {
            let mut d = safe_normalize(cross(vertices[1] - vertices[0], vertices[2] - vertices[0]));
            if is_back_only {
                d = -d;
            }
            let object_flag = kernel_data_fetch!(kg, object_flag, object);
            if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) != 0 && (object_flag & SD_OBJECT_NEGATIVE_SCALE) != 0 {
                d = -d;
            }
            *dir = d.into();
        } else {
            /* Double-sided: any vector in the plane. */
            *dir = safe_normalize(vertices[0] - vertices[1]).into();
        }
    }
    true
}

pub fn light_tree_node_importance<const IN_VOLUME_SEGMENT: bool>(
    P: Float3,
    N_or_D: Float3,
    t: f32,
    has_transmission: bool,
    knode: &KernelLightTreeNode,
    max_importance: &mut f32,
    min_importance: &mut f32,
) {
    let bcone = &knode.bcone;
    let bbox = &knode.bbox;
    let bcone_axis: Float3 = bcone.axis.into();

    let point_to_centroid;
    let cos_theta_u;
    let mut distance;
    let theta_d;
    if knode.type_ == LIGHT_TREE_DISTANT {
        point_to_centroid = -bcone_axis;
        cos_theta_u = fast_cosf(bcone.theta_o + bcone.theta_e);
        distance = 1.0;
        /* For distant lights, the integral in Eq. (4) gives the ray length. */
        if t == FLT_MAX {
            /* In world volumes, distant lights can contribute to the lighting of the volume with
             * specific configurations of procedurally generated volumes. Use a ray length of 1.0 in this
             * case to give the distant light some weight, but one that isn't too high for a typical
             * world volume use case. */
            theta_d = 1.0;
        } else {
            theta_d = t;
        }
    } else {
        let bbox_max: Float3 = bbox.max.into();
        let centroid = 0.5 * (Float3::from(bbox.min) + bbox_max);

        if IN_VOLUME_SEGMENT {
            let D = N_or_D;
            let closest_t = dot(centroid - P, D);
            let closest_point = P + D * clamp(closest_t, 0.0, t);
            /* Minimal distance of the ray to the cluster. */
            distance = len(centroid - P - D * closest_t);

            /* Estimate `theta_b - theta_a` using the centroid of the cluster and the complete ray
             * segment in volume. */
            if t == FLT_MAX {
                theta_d = fast_atan2f(closest_t, distance) + M_PI_2_F;
            } else {
                /* Original equation is `theta_d = atan((t - closest) /d) + atan(closest / d)`, convert to
                 * the below equation using the equality `atan(a) + atan(b) = atan2(a + b, 1 - a*b)` for
                 * better precision at small angles. */
                theta_d = atan2f(t, distance - closest_t * safe_divide(t - closest_t, distance));
            }

            /* Vector that forms a minimal angle with the emitter centroid. */
            point_to_centroid = -compute_v(centroid, P, D, bcone_axis, t);
            cos_theta_u = light_tree_cos_bound_subtended_angle(bbox, centroid, closest_point);
        } else {
            let N = N_or_D;
            let bbox_extent = bbox_max - centroid;
            let bbox_is_visible = has_transmission | (dot(N, centroid - P) + dot(fabs(N), fabs(bbox_extent)) > 0.0);

            /* If the node is guaranteed to be behind the surface we're sampling, and the surface is
             * opaque, then we can give the node an importance of 0 as it contributes nothing to the
             * surface. */
            if !bbox_is_visible {
                return;
            }

            distance = 0.0;
            point_to_centroid = normalize_len(centroid - P, &mut distance);
            cos_theta_u = light_tree_cos_bound_subtended_angle(bbox, centroid, P);
            theta_d = 1.0;
        }
        /* Clamp distance to half the radius of the cluster when splitting is disabled. */
        distance = fmaxf(0.5 * len(centroid - bbox_max), distance);
    }
    /* TODO: currently max_distance = min_distance, max_importance = min_importance for the
     * nodes. Do we need better weights for complex scenes? */
    light_tree_importance::<IN_VOLUME_SEGMENT>(
        N_or_D,
        has_transmission,
        point_to_centroid,
        cos_theta_u,
        bcone,
        distance,
        distance,
        knode.energy,
        theta_d,
        max_importance,
        min_importance,
    );
}

pub fn light_tree_emitter_importance<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    P: Float3,
    N_or_D: Float3,
    t: f32,
    has_transmission: bool,
    emitter_index: i32,
    max_importance: &mut f32,
    min_importance: &mut f32,
) {
    *max_importance = 0.0;
    *min_importance = 0.0;

    let kemitter = &kernel_data_fetch!(kg, light_tree_emitters, emitter_index);

    if is_mesh(kemitter) {
        let knode = &kernel_data_fetch!(kg, light_tree_nodes, kemitter.mesh().node_id);

        light_tree_node_importance::<IN_VOLUME_SEGMENT>(
            P,
            N_or_D,
            t,
            has_transmission,
            knode,
            max_importance,
            min_importance,
        );
        return;
    }

    let mut bcone =
        KernelBoundingCone { axis: zero_float3().into(), theta_o: kemitter.theta_o, theta_e: kemitter.theta_e };
    let mut cos_theta_u = 0.0;
    let mut theta_d = 1.0;
    let mut distance = zero_float2(); /* distance.x = max_distance, distance.y = min_distance */
    let mut centroid = zero_float3();
    let mut point_to_centroid = zero_float3();
    let mut P_c = P;

    if !compute_emitter_centroid_and_dir::<IN_VOLUME_SEGMENT>(kg, kemitter, P, &mut centroid, &mut bcone.axis) {
        return;
    }

    if IN_VOLUME_SEGMENT {
        let D = N_or_D;
        /* Closest point from ray to the emitter centroid. */
        let closest_t = dot(centroid - P, D);
        P_c += D * clamp(closest_t, 0.0, t);
        let d = len(centroid - P - D * closest_t);
        if t == FLT_MAX {
            theta_d = fast_atan2f(closest_t, d) + M_PI_2_F;
        } else {
            theta_d = atan2f(t, d - closest_t * safe_divide(t - closest_t, d));
        }
    }

    /* Early out if the emitter is guaranteed to be invisible. */
    let mut is_visible;
    let mut energy = kemitter.energy;
    if is_triangle(kemitter) {
        is_visible = triangle_light_tree_parameters::<IN_VOLUME_SEGMENT>(
            kg,
            kemitter,
            centroid,
            P_c,
            N_or_D,
            &bcone,
            &mut cos_theta_u,
            &mut distance,
            &mut point_to_centroid,
        );
    } else {
        debug_assert!(is_light(kemitter));
        let klight = &kernel_data_fetch!(kg, lights, !(kemitter.light().id));
        match klight.type_ {
            /* Function templates only modifies cos_theta_u when in_volume_segment = true. */
            LIGHT_SPOT => {
                is_visible = spot_light_tree_parameters::<IN_VOLUME_SEGMENT>(
                    klight,
                    centroid,
                    P_c,
                    &bcone,
                    &mut cos_theta_u,
                    &mut distance,
                    &mut point_to_centroid,
                    &mut energy,
                );
            }
            LIGHT_POINT => {
                is_visible = point_light_tree_parameters::<IN_VOLUME_SEGMENT>(
                    klight,
                    centroid,
                    P_c,
                    &mut cos_theta_u,
                    &mut distance,
                    &mut point_to_centroid,
                );
                bcone.theta_o = 0.0;
            }
            LIGHT_AREA => {
                is_visible = area_light_tree_parameters::<IN_VOLUME_SEGMENT>(
                    klight,
                    centroid,
                    P_c,
                    N_or_D,
                    bcone.axis.into(),
                    &mut cos_theta_u,
                    &mut distance,
                    &mut point_to_centroid,
                );
            }
            LIGHT_BACKGROUND => {
                is_visible = background_light_tree_parameters::<IN_VOLUME_SEGMENT>(
                    centroid,
                    t,
                    &mut cos_theta_u,
                    &mut distance,
                    &mut point_to_centroid,
                    &mut theta_d,
                );
            }
            LIGHT_SUN => {
                is_visible = sun_light_tree_parameters::<IN_VOLUME_SEGMENT>(
                    centroid,
                    bcone.theta_e,
                    t,
                    &mut cos_theta_u,
                    &mut distance,
                    &mut point_to_centroid,
                    &mut theta_d,
                );
            }
            _ => return,
        }
    }

    is_visible |= has_transmission;
    if !is_visible {
        return;
    }

    if IN_VOLUME_SEGMENT {
        /* Vector that forms a minimal angle with the emitter centroid. */
        point_to_centroid = -compute_v(centroid, P, N_or_D, bcone.axis.into(), t);

        if is_light(kemitter) {
            let klight = &kernel_data_fetch!(kg, lights, !(kemitter.light().id));
            if klight.type_ == LIGHT_SUN {
                /* For sun light `theta_min` is 0, but due to numerical issues this is not always true.
                 * Therefore explicitly assign `-bcone.axis` to `point_to_centroid` in this case. */
                point_to_centroid = -Float3::from(bcone.axis);
            }
        }
    }

    light_tree_importance::<IN_VOLUME_SEGMENT>(
        N_or_D,
        has_transmission,
        point_to_centroid,
        cos_theta_u,
        &bcone,
        distance.x,
        distance.y,
        energy,
        theta_d,
        max_importance,
        min_importance,
    );
}

pub fn light_tree_child_importance<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    P: Float3,
    N_or_D: Float3,
    t: f32,
    has_transmission: bool,
    knode: &KernelLightTreeNode,
    max_importance: &mut f32,
    min_importance: &mut f32,
) {
    *max_importance = 0.0;
    *min_importance = 0.0;

    if knode.num_emitters == 1 {
        light_tree_emitter_importance::<IN_VOLUME_SEGMENT>(
            kg,
            P,
            N_or_D,
            t,
            has_transmission,
            knode.leaf().first_emitter,
            max_importance,
            min_importance,
        );
    } else if knode.num_emitters != 0 {
        light_tree_node_importance::<IN_VOLUME_SEGMENT>(
            P,
            N_or_D,
            t,
            has_transmission,
            knode,
            max_importance,
            min_importance,
        );
    }
}

/// Select an element from the reservoir with probability proportional to its weight.
/// Expect `selected_index` to be initialized to -1, and stays -1 if all the weights are invalid.
pub fn sample_reservoir(
    current_index: i32,
    current_weight: f32,
    selected_index: &mut i32,
    selected_weight: &mut f32,
    total_weight: &mut f32,
    rand: &mut f32,
) {
    /* Written like this so that a weight that is not a number is refused too. */
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(current_weight > 0.0) {
        return;
    }
    *total_weight += current_weight;

    /* When `-ffast-math` is used it is possible that the threshold is almost 1 but not quite.
     * For this case we check the first valid element explicitly (instead of relying on the threshold
     * to be 1, giving it certain probability). */
    if *selected_index == -1 {
        *selected_index = current_index;
        *selected_weight = current_weight;
        /* The threshold is expected to be 1 in this case with strict mathematics, so no need to divide
         * the rand. In fact, division in such case could lead the rand to exceed 1 because of division
         * by something smaller than 1. */
        return;
    }

    let thresh = current_weight / *total_weight;
    if *rand <= thresh {
        *selected_index = current_index;
        *selected_weight = current_weight;
        *rand /= thresh;
    } else {
        *rand = (*rand - thresh) / (1.0 - thresh);
    }

    /* Ensure the `rand` is always within 0..1 range, which could be violated above when
     * `-ffast-math` is used. */
    *rand = saturatef(*rand);
}

/// Pick an emitter from a leaf node using reservoir sampling, keep two reservoirs for upper and
/// lower bounds.
pub fn light_tree_cluster_select_emitter<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    rand: &mut f32,
    P: &mut Float3,
    N_or_D: &mut Float3,
    t: &mut f32,
    has_transmission: bool,
    node_index: &mut i32,
    pdf_factor: &mut f32,
) -> i32 {
    let mut selected_importance = [0.0_f32; 2];
    let mut total_importance = [0.0_f32; 2];
    let mut selected_index = -1;
    let knode = &kernel_data_fetch!(kg, light_tree_nodes, *node_index);
    *node_index = -1;

    debug_assert!(knode.num_emitters <= u32::BITS as i32);
    /* Mark emitters with valid importance. Used for reservoir when total minimum importance = 0. */
    let mut has_importance: u32 = 0;

    let sample_max = *rand > 0.5; /* Sampling using the maximum importance. */
    if knode.num_emitters > 1 {
        *rand = *rand * 2.0 - sample_max as u32 as f32;
    }

    for i in 0..knode.num_emitters {
        let current_index = knode.leaf().first_emitter + i;
        /* maximum importance = importance[0], minimum importance = importance[1] */
        let mut importance = [0.0_f32; 2];
        let [max_importance, min_importance] = &mut importance;
        light_tree_emitter_importance::<IN_VOLUME_SEGMENT>(
            kg,
            *P,
            *N_or_D,
            *t,
            has_transmission,
            current_index,
            max_importance,
            min_importance,
        );

        sample_reservoir(
            current_index,
            importance[!sample_max as usize],
            &mut selected_index,
            &mut selected_importance[!sample_max as usize],
            &mut total_importance[!sample_max as usize],
            rand,
        );
        if selected_index == current_index {
            selected_importance[sample_max as usize] = importance[sample_max as usize];
        }
        total_importance[sample_max as usize] += importance[sample_max as usize];

        has_importance |= ((importance[0] > 0.0) as u32) << i;
    }

    if has_importance == 0 {
        return -1;
    }

    if total_importance[1] == 0.0 {
        /* Uniformly sample emitters with positive maximum importance. */
        if sample_max {
            selected_importance[1] = 1.0;
            total_importance[1] = popcount(has_importance) as f32;
        } else {
            selected_index = -1;
            for i in 0..knode.num_emitters {
                let current_index = knode.leaf().first_emitter + i;
                sample_reservoir(
                    current_index,
                    (has_importance & 1) as f32,
                    &mut selected_index,
                    &mut selected_importance[1],
                    &mut total_importance[1],
                    rand,
                );
                has_importance >>= 1;
            }

            let mut discard = 0.0;
            light_tree_emitter_importance::<IN_VOLUME_SEGMENT>(
                kg,
                *P,
                *N_or_D,
                *t,
                has_transmission,
                selected_index,
                &mut selected_importance[0],
                &mut discard,
            );
        }
    }

    *pdf_factor *= 0.5 * (selected_importance[0] / total_importance[0] + selected_importance[1] / total_importance[1]);

    let kemitter = &kernel_data_fetch!(kg, light_tree_emitters, selected_index);

    if is_mesh(kemitter) {
        /* Transform ray from world to local space. */
        light_tree_to_local_space::<IN_VOLUME_SEGMENT>(kg, kemitter.mesh().object_id, P, N_or_D, t);

        *node_index = kemitter.mesh().node_id;
        let knode = &kernel_data_fetch!(kg, light_tree_nodes, *node_index);
        if knode.type_ == LIGHT_TREE_INSTANCE {
            /* Switch to the node with the subtree. */
            *node_index = knode.instance().reference;
        }
    }

    selected_index
}

pub fn get_left_probability<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    P: Float3,
    N_or_D: Float3,
    t: f32,
    has_transmission: bool,
    left_index: i32,
    right_index: i32,
    left_probability: &mut f32,
) -> bool {
    let left = &kernel_data_fetch!(kg, light_tree_nodes, left_index);
    let right = &kernel_data_fetch!(kg, light_tree_nodes, right_index);

    let mut min_left_importance = 0.0;
    let mut max_left_importance = 0.0;
    let mut min_right_importance = 0.0;
    let mut max_right_importance = 0.0;
    light_tree_child_importance::<IN_VOLUME_SEGMENT>(
        kg,
        P,
        N_or_D,
        t,
        has_transmission,
        left,
        &mut max_left_importance,
        &mut min_left_importance,
    );
    light_tree_child_importance::<IN_VOLUME_SEGMENT>(
        kg,
        P,
        N_or_D,
        t,
        has_transmission,
        right,
        &mut max_right_importance,
        &mut min_right_importance,
    );

    let total_max_importance = max_left_importance + max_right_importance;
    if total_max_importance == 0.0 {
        return false;
    }
    let total_min_importance = min_left_importance + min_right_importance;

    /* Average two probabilities of picking the left child node using lower and upper bounds. */
    let probability_max = max_left_importance / total_max_importance;
    let probability_min = if total_min_importance > 0.0 {
        min_left_importance / total_min_importance
    } else {
        0.5 * ((max_left_importance > 0.0) as u32 as f32 + (max_right_importance == 0.0) as u32 as f32)
    };
    *left_probability = 0.5 * (probability_max + probability_min);
    true
}

pub fn light_tree_root_node_index(kg: &KernelGlobals, object_receiver: i32) -> i32 {
    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_LINKING) != 0 {
        let receiver_light_set = if object_receiver != OBJECT_NONE {
            kernel_data_fetch!(kg, objects, object_receiver).receiver_light_set
        } else {
            0
        };
        return kg.data.light_link_sets[receiver_light_set as usize].light_tree_root as i32;
    }

    0
}

/// Pick a random light from the light tree from a given shading point P, write to the picked light
/// index and the probability of picking the light.
pub fn light_tree_sample<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    rand: f32,
    P: Float3,
    mut N_or_D: Float3,
    mut t: f32,
    object_receiver: i32,
    runtime_flags: i32,
    ls: &mut LightSample,
) -> bool {
    if kg.data.integrator.use_direct_light == 0 {
        return false;
    }

    let has_transmission = (runtime_flags & SR_BSDF_HAS_TRANSMISSION) != 0;
    let mut pdf_leaf = 1.0;
    let mut pdf_selection = 1.0;
    let mut selected_emitter;
    let mut node_index = light_tree_root_node_index(kg, object_receiver);
    let mut rand_selection = rand;

    let mut local_P = P;

    /* Traverse the light tree until a leaf node is reached. */
    loop {
        let knode = &kernel_data_fetch!(kg, light_tree_nodes, node_index);

        if is_leaf(knode) {
            /* At a leaf node, we pick an emitter. */
            selected_emitter = light_tree_cluster_select_emitter::<IN_VOLUME_SEGMENT>(
                kg,
                &mut rand_selection,
                &mut local_P,
                &mut N_or_D,
                &mut t,
                has_transmission,
                &mut node_index,
                &mut pdf_selection,
            );

            if selected_emitter < 0 {
                return false;
            }

            if node_index < 0 {
                break;
            }

            /* Continue with the picked mesh light. */
            ls.object = kernel_data_fetch!(kg, light_tree_emitters, selected_emitter).mesh().object_id;
            continue;
        }

        /* Inner node. */
        let left_index = knode.inner().left_child;
        let right_index = knode.inner().right_child;

        let mut left_prob = 0.0;
        if !get_left_probability::<IN_VOLUME_SEGMENT>(
            kg,
            local_P,
            N_or_D,
            t,
            has_transmission,
            left_index,
            right_index,
            &mut left_prob,
        ) {
            return false; /* Both child nodes have zero importance. */
        }

        let mut discard = 0.0;
        let mut total_prob = left_prob;
        node_index = left_index;
        sample_reservoir(
            right_index,
            1.0 - left_prob,
            &mut node_index,
            &mut discard,
            &mut total_prob,
            &mut rand_selection,
        );
        pdf_leaf *= if node_index == left_index { left_prob } else { 1.0 - left_prob };
    }

    ls.emitter_id = selected_emitter;
    ls.pdf_selection = pdf_selection * pdf_leaf;

    true
}

/// We need to be able to find the probability of selecting a given light for MIS.
/// `light_tree_pdf<in_volume_segment>(kg, P, N, dt, path_flag, object_emitter, index_emitter, object_receiver)`
pub fn light_tree_pdf_segment<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    mut P: Float3,
    mut N: Float3,
    dt: f32,
    path_flag: u32,
    object_emitter: i32,
    index_emitter: u32,
    object_receiver: i32,
) -> f32 {
    let has_transmission = (path_flag & PATH_RAY_MIS_HAD_TRANSMISSION) != 0;

    let kemitter = &kernel_data_fetch!(kg, light_tree_emitters, index_emitter);
    let mut subtree_root_index;
    let mut bit_trail: u32;
    let mut target_emitter: u32;

    if is_triangle(kemitter) {
        /* If the target is an emissive triangle, first traverse the top level tree to find the mesh
         * light emitter, then traverse the subtree. */
        target_emitter = kernel_data_fetch!(kg, light_to_tree, object_emitter);
        let kmesh = &kernel_data_fetch!(kg, light_tree_emitters, target_emitter);
        subtree_root_index = kmesh.mesh().node_id;
        let kroot = &kernel_data_fetch!(kg, light_tree_nodes, subtree_root_index);
        bit_trail = kroot.bit_trail;

        if kroot.type_ == LIGHT_TREE_INSTANCE {
            subtree_root_index = kroot.instance().reference;
        }
    } else {
        subtree_root_index = -1;
        bit_trail = kemitter.bit_trail as u32;
        target_emitter = index_emitter;
    }

    let mut pdf = 1.0;
    let mut node_index = light_tree_root_node_index(kg, object_receiver);

    /* Traverse the light tree until we reach the target leaf node. */
    loop {
        let knode = &kernel_data_fetch!(kg, light_tree_nodes, node_index);

        if is_leaf(knode) {
            /* Iterate through leaf node to find the probability of sampling the target emitter. */
            let mut target_max_importance = 0.0;
            let mut target_min_importance = 0.0;
            let mut total_max_importance = 0.0;
            let mut total_min_importance = 0.0;
            let mut num_has_importance = 0;
            for i in 0..knode.num_emitters {
                let emitter = knode.leaf().first_emitter + i;
                let mut max_importance = 0.0;
                let mut min_importance = 0.0;
                light_tree_emitter_importance::<IN_VOLUME_SEGMENT>(
                    kg,
                    P,
                    N,
                    dt,
                    has_transmission,
                    emitter,
                    &mut max_importance,
                    &mut min_importance,
                );
                num_has_importance += (max_importance > 0.0) as i32;
                if emitter as u32 == target_emitter {
                    target_max_importance = max_importance;
                    target_min_importance = min_importance;
                }
                total_max_importance += max_importance;
                total_min_importance += min_importance;
            }

            if target_max_importance > 0.0 {
                pdf *= 0.5
                    * (target_max_importance / total_max_importance
                        + if total_min_importance > 0.0 {
                            target_min_importance / total_min_importance
                        } else {
                            1.0 / num_has_importance as f32
                        });
            } else {
                return 0.0;
            }

            if subtree_root_index != -1 {
                /* Arrived at the mesh light. Continue with the subtree. */
                let mut unused = 0.0;
                light_tree_to_local_space::<IN_VOLUME_SEGMENT>(kg, object_emitter, &mut P, &mut N, &mut unused);

                node_index = subtree_root_index;
                subtree_root_index = -1;
                target_emitter = index_emitter;
                bit_trail = kemitter.bit_trail as u32;
                continue;
            }
            return pdf;
        }

        /* Inner node. */
        let left_index = knode.inner().left_child;
        let right_index = knode.inner().right_child;

        let mut left_prob = 0.0;
        if !get_left_probability::<IN_VOLUME_SEGMENT>(
            kg,
            P,
            N,
            dt,
            has_transmission,
            left_index,
            right_index,
            &mut left_prob,
        ) {
            return 0.0;
        }

        bit_trail >>= knode.bit_skip;
        let go_left = (bit_trail & 1) == 0;
        bit_trail >>= 1;

        node_index = if go_left { left_index } else { right_index };
        pdf *= if go_left { left_prob } else { 1.0 - left_prob };

        if pdf == 0.0 {
            return 0.0;
        }
    }
}

/// If the function is called in volume, retrieve the previous point in volume segment, and compute
/// pdf from there. Otherwise compute from the current shading point.
/// `light_tree_pdf(kg, P, N, dt, path_visibility, path_flag, emitter_object, emitter_id, object_receiver)`
pub fn light_tree_pdf(
    kg: &KernelGlobals,
    mut P: Float3,
    N: Float3,
    dt: f32,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    emitter_object: i32,
    emitter_id: u32,
    object_receiver: i32,
) -> f32 {
    if (path_visibility & PATH_RAY_VISIBILITY_VOLUME_SCATTER) != 0 {
        let D_times_t = N;
        let D = normalize(D_times_t);
        P = P - D_times_t;
        return light_tree_pdf_segment::<true>(kg, P, D, dt, path_flag, emitter_object, emitter_id, object_receiver);
    }

    light_tree_pdf_segment::<false>(kg, P, N, 0.0, path_flag, emitter_object, emitter_id, object_receiver)
}
