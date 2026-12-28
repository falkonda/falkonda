/* SPDX-FileCopyrightText: 2024-2025 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/radial_tiling_shared.h`.
//!
//! The branch for the shader machine (`ADAPT_TO_SVM`). There the original computes all four results even when they are not
//! asked for, so the two flags for that are gone.

use render_math::*;

/* No code adaption necessary for the SVM implementation as it is the base shared version. */
/* The geometry nodes has optional specialized functions for certain combinations of input values.
 * These specialized functions output the same values as the general functions, but are faster when
 * they can be used. To reduce the complexity on the GPU kernel while also keeping all rendering
 * implementations the same, they are only enabled in the geometry nodes implementation. */
/* Naming convention for the Radial Tiling node code:
 * Let x and y be 2D vectors.
 * The length of X is expressed as l_x, which is an abbreviation of length_x.
 * The counterclockwise unsigned angle in [0.0, M_TAU] from X to Y is expressed as x_A_y, which
 * is an abbreviation of x_Angle_y. The singed angle in [-M_PI, M_PI] from x to y is expressed
 * as x_SA_y, which is an abbreviation of x_SingedAngle_y. Counterclockwise angles are positive,
 * clockwise angles are negative. A signed angle from x to y of which the output is mirrored along
 * a certain vector is expressed as x_MSA_y, which is an abbreviation of x_MirroredSingedAngle_y.
 *
 * Let z and w be scalars.
 * The ratio z/w is expressed as z_R_w, which is an abbreviation of z_Ratio_y. */

/// `float(condition)`
#[inline(always)]
fn cond_f32(condition: bool) -> f32 {
    if condition { 1.0 } else { 0.0 }
}

fn calculate_out_variables_irregular_circular(
    normalize_r_gon_parameter: bool,
    r_gon_sides: f32,
    r_gon_roundness: f32,
    coord: Float2,
    l_coord: f32,
) -> Float4 {
    let x_axis_A_coord = atan2f(coord.y, coord.x) + cond_f32(coord.y < 0.0) * M_2PI_F;
    let segment_divider_A_angle_bisector = M_PI_F / r_gon_sides;
    let segment_divider_A_next_segment_divider = 2.0 * segment_divider_A_angle_bisector;
    let segment_id = floorf(x_axis_A_coord / segment_divider_A_next_segment_divider);
    let segment_divider_A_coord = x_axis_A_coord - segment_id * segment_divider_A_next_segment_divider;
    let segment_divider_A_bevel_start =
        segment_divider_A_angle_bisector - atanf((1.0 - r_gon_roundness) * tanf(segment_divider_A_angle_bisector));
    let last_angle_bisector_A_x_axis = M_PI_F - floorf(r_gon_sides) * segment_divider_A_angle_bisector;
    let last_segment_divider_A_x_axis = 2.0 * last_angle_bisector_A_x_axis;
    let inner_last_bevel_start_A_x_axis =
        last_angle_bisector_A_x_axis - atanf((1.0 - r_gon_roundness) * tanf(last_angle_bisector_A_x_axis));
    let l_last_circle_radius = r_gon_roundness * tanf(last_angle_bisector_A_x_axis)
        / tanf(0.5 * (segment_divider_A_angle_bisector + last_angle_bisector_A_x_axis));
    let last_circle_center = make_float2(
        (cosf(inner_last_bevel_start_A_x_axis) / cosf(last_angle_bisector_A_x_axis - inner_last_bevel_start_A_x_axis))
            - l_last_circle_radius * cosf(last_angle_bisector_A_x_axis),
        l_last_circle_radius * sinf(last_angle_bisector_A_x_axis)
            - (sinf(inner_last_bevel_start_A_x_axis)
                / cosf(last_angle_bisector_A_x_axis - inner_last_bevel_start_A_x_axis)),
    );
    let outer_last_bevel_start = last_circle_center
        + l_last_circle_radius
            * make_float2(cosf(segment_divider_A_angle_bisector), sinf(segment_divider_A_angle_bisector));
    let x_axis_A_outer_last_bevel_start = atanf(outer_last_bevel_start.y / outer_last_bevel_start.x);
    let outer_last_bevel_start_A_angle_bisector = segment_divider_A_angle_bisector - x_axis_A_outer_last_bevel_start;
    if (x_axis_A_coord >= x_axis_A_outer_last_bevel_start)
        && (x_axis_A_coord < M_2PI_F - last_segment_divider_A_x_axis - x_axis_A_outer_last_bevel_start)
    {
        let bevel_start_A_angle_bisector = segment_divider_A_angle_bisector - segment_divider_A_bevel_start;
        if ((segment_divider_A_coord >= segment_divider_A_bevel_start)
            && (segment_divider_A_coord < segment_divider_A_next_segment_divider - segment_divider_A_bevel_start))
            || (x_axis_A_coord >= M_2PI_F - last_segment_divider_A_x_axis - segment_divider_A_bevel_start)
            || (x_axis_A_coord < segment_divider_A_bevel_start)
        {
            /* Regular straight part. */
            let mut r_gon_parameter;
            let max_unit_parameter;
            let l_angle_bisector = l_coord * cosf(segment_divider_A_angle_bisector - segment_divider_A_coord);
            let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
            {
                r_gon_parameter =
                    l_angle_bisector * tanf(fabsf(segment_divider_A_angle_bisector - segment_divider_A_coord));
                if segment_divider_A_coord < segment_divider_A_angle_bisector {
                    r_gon_parameter *= -1.0;
                }
                if normalize_r_gon_parameter {
                    if (x_axis_A_coord >= M_2PI_F - last_segment_divider_A_x_axis - segment_divider_A_angle_bisector)
                        || (x_axis_A_coord < segment_divider_A_angle_bisector)
                    {
                        /* Irregular rounded outer part. */
                        let effective_roundness = 1.0
                            - tanf(segment_divider_A_angle_bisector - x_axis_A_outer_last_bevel_start)
                                / tanf(segment_divider_A_angle_bisector);
                        let spline_start_outer_last_bevel_start =
                            (1.0 - effective_roundness) * x_axis_A_outer_last_bevel_start;
                        let normalize_based_on_l_angle_bisector = l_angle_bisector
                            * tanf(outer_last_bevel_start_A_angle_bisector)
                            + spline_start_outer_last_bevel_start * (0.5 * l_angle_bisector + 0.5)
                            + effective_roundness * x_axis_A_outer_last_bevel_start;
                        r_gon_parameter /= normalize_based_on_l_angle_bisector;
                    } else {
                        /* Regular straight part. */
                        let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
                        let normalize_based_on_l_angle_bisector = l_angle_bisector * tanf(bevel_start_A_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_angle_bisector + 0.5)
                            + r_gon_roundness * segment_divider_A_bevel_start;
                        r_gon_parameter /= normalize_based_on_l_angle_bisector;
                    }
                }
            }
            max_unit_parameter = tanf(bevel_start_A_angle_bisector)
                + spline_start_A_bevel_start
                + r_gon_roundness * segment_divider_A_bevel_start;
            return make_float4(
                l_angle_bisector,
                r_gon_parameter,
                max_unit_parameter,
                segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
            );
        } else {
            /* Regular rounded part. */
            /* SA == Signed Angle in [-M_PI, M_PI]. Counterclockwise angles are positive, clockwise
             * angles are negative.*/
            let nearest_segment_divider_SA_coord = segment_divider_A_coord
                - cond_f32(segment_divider_A_coord > segment_divider_A_angle_bisector)
                    * segment_divider_A_next_segment_divider;
            let mut r_gon_parameter;
            let max_unit_parameter;
            let l_circle_center = (1.0 - r_gon_roundness) / cosf(segment_divider_A_angle_bisector);
            let l_coord_R_l_bevel_start = cosf(nearest_segment_divider_SA_coord) * l_circle_center
                + sqrtf(
                    sqr(cosf(nearest_segment_divider_SA_coord) * l_circle_center) + sqr(r_gon_roundness)
                        - sqr(l_circle_center),
                );
            let l_angle_bisector = l_coord / l_coord_R_l_bevel_start;
            let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
            {
                let coord_A_bevel_start = segment_divider_A_bevel_start - fabsf(nearest_segment_divider_SA_coord);
                r_gon_parameter = l_coord * sinf(bevel_start_A_angle_bisector);
                if coord_A_bevel_start < spline_start_A_bevel_start {
                    r_gon_parameter += l_coord * cosf(bevel_start_A_angle_bisector) * coord_A_bevel_start
                        + 0.5 * (1.0 - l_coord * cosf(bevel_start_A_angle_bisector)) * sqr(coord_A_bevel_start)
                            / spline_start_A_bevel_start;
                } else {
                    r_gon_parameter += spline_start_A_bevel_start
                        * (0.5 * l_coord * cosf(bevel_start_A_angle_bisector) - 0.5)
                        + coord_A_bevel_start;
                }
                if segment_divider_A_coord < segment_divider_A_angle_bisector {
                    r_gon_parameter *= -1.0;
                }
                if normalize_r_gon_parameter {
                    let normalize_based_on_l_angle_bisector = l_angle_bisector * tanf(bevel_start_A_angle_bisector)
                        + spline_start_A_bevel_start * (0.5 * l_angle_bisector + 0.5)
                        + r_gon_roundness * segment_divider_A_bevel_start;
                    let normalize_based_on_l_coord = l_coord * sinf(bevel_start_A_angle_bisector)
                        + spline_start_A_bevel_start * (0.5 * l_coord * cosf(bevel_start_A_angle_bisector) + 0.5)
                        + r_gon_roundness * segment_divider_A_bevel_start;
                    /* For r_gon_roundness -> 1.0 the normalize_based_on_l_angle_bisector field and
                     * normalize_based_on_l_coord field converge against the same scalar field. */
                    r_gon_parameter /= mix(
                        normalize_based_on_l_angle_bisector,
                        normalize_based_on_l_coord,
                        coord_A_bevel_start / segment_divider_A_bevel_start,
                    );
                }
            }
            max_unit_parameter = tanf(bevel_start_A_angle_bisector)
                + spline_start_A_bevel_start
                + r_gon_roundness * segment_divider_A_bevel_start;
            return make_float4(
                l_angle_bisector,
                r_gon_parameter,
                max_unit_parameter,
                segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
            );
        }
    } else {
        let inner_last_bevel_start_A_last_angle_bisector =
            last_angle_bisector_A_x_axis - inner_last_bevel_start_A_x_axis;
        if (x_axis_A_coord >= M_2PI_F - last_segment_divider_A_x_axis + inner_last_bevel_start_A_x_axis)
            && (x_axis_A_coord < M_2PI_F - inner_last_bevel_start_A_x_axis)
        {
            /* Irregular straight part. */
            let mut r_gon_parameter;
            let max_unit_parameter;
            let l_angle_bisector_R_l_last_angle_bisector =
                cosf(segment_divider_A_angle_bisector) / cosf(last_angle_bisector_A_x_axis);
            let l_last_angle_bisector = l_coord * cosf(last_angle_bisector_A_x_axis - segment_divider_A_coord);
            let l_angle_bisector = l_angle_bisector_R_l_last_angle_bisector * l_last_angle_bisector;
            let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * inner_last_bevel_start_A_x_axis;
            {
                r_gon_parameter = l_angle_bisector_R_l_last_angle_bisector
                    * l_last_angle_bisector
                    * tanf(fabsf(last_angle_bisector_A_x_axis - segment_divider_A_coord));
                if segment_divider_A_coord < last_angle_bisector_A_x_axis {
                    r_gon_parameter *= -1.0;
                }
                if normalize_r_gon_parameter {
                    let normalize_based_on_l_l_angle_bisector = l_angle_bisector_R_l_last_angle_bisector
                        * (l_last_angle_bisector * tanf(inner_last_bevel_start_A_last_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_last_angle_bisector + 0.5)
                            + r_gon_roundness * inner_last_bevel_start_A_x_axis);
                    r_gon_parameter /= normalize_based_on_l_l_angle_bisector;
                }
            }
            max_unit_parameter = tanf(inner_last_bevel_start_A_last_angle_bisector)
                + l_angle_bisector_R_l_last_angle_bisector
                    * (spline_start_A_bevel_start * ((0.5 / l_angle_bisector_R_l_last_angle_bisector) + 0.5)
                        + r_gon_roundness * inner_last_bevel_start_A_x_axis);
            return make_float4(
                l_angle_bisector,
                r_gon_parameter,
                max_unit_parameter,
                segment_id * segment_divider_A_next_segment_divider + last_angle_bisector_A_x_axis,
            );
        } else {
            /* Irregular rounded part. */
            /* MSA == Mirrored Signed Angle. The values are mirrored around the last angle bisector
             * to avoid a case distinction. */
            let mut nearest_segment_divider_MSA_coord = atan2f(coord.y, coord.x);
            if (x_axis_A_coord >= M_2PI_F - last_segment_divider_A_x_axis - x_axis_A_outer_last_bevel_start)
                && (x_axis_A_coord < M_2PI_F - last_angle_bisector_A_x_axis)
            {
                nearest_segment_divider_MSA_coord += last_segment_divider_A_x_axis;
                nearest_segment_divider_MSA_coord *= -1.0;
            }
            let mut r_gon_parameter;
            let max_unit_parameter;
            let x_axis_A_angle_bisector;
            let l_coord_R_l_last_angle_bisector = sinf(nearest_segment_divider_MSA_coord) * last_circle_center.y
                + cosf(nearest_segment_divider_MSA_coord) * last_circle_center.x
                + sqrtf(
                    sqr(sinf(nearest_segment_divider_MSA_coord) * last_circle_center.y
                        + cosf(nearest_segment_divider_MSA_coord) * last_circle_center.x)
                        + sqr(l_last_circle_radius)
                        - sqr(last_circle_center.x)
                        - sqr(last_circle_center.y),
                );
            let l_angle_bisector_R_l_last_angle_bisector =
                cosf(segment_divider_A_angle_bisector) / cosf(last_angle_bisector_A_x_axis);
            let l_last_angle_bisector = l_coord / l_coord_R_l_last_angle_bisector;
            let l_angle_bisector = l_angle_bisector_R_l_last_angle_bisector * l_last_angle_bisector;
            if nearest_segment_divider_MSA_coord < 0.0 {
                /* Irregular rounded inner part. */
                let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * inner_last_bevel_start_A_x_axis;
                {
                    let coord_A_bevel_start =
                        inner_last_bevel_start_A_x_axis - fabsf(nearest_segment_divider_MSA_coord);
                    r_gon_parameter = l_angle_bisector_R_l_last_angle_bisector
                        * l_coord
                        * sinf(inner_last_bevel_start_A_last_angle_bisector);
                    if coord_A_bevel_start < spline_start_A_bevel_start {
                        r_gon_parameter += l_angle_bisector_R_l_last_angle_bisector
                            * (l_coord * cosf(inner_last_bevel_start_A_last_angle_bisector) * coord_A_bevel_start
                                + 0.5
                                    * (1.0 - l_coord * cosf(inner_last_bevel_start_A_last_angle_bisector))
                                    * sqr(coord_A_bevel_start)
                                    / spline_start_A_bevel_start);
                    } else {
                        r_gon_parameter += l_angle_bisector_R_l_last_angle_bisector
                            * (spline_start_A_bevel_start
                                * (0.5 * l_coord * cosf(inner_last_bevel_start_A_last_angle_bisector) - 0.5)
                                + coord_A_bevel_start);
                    }
                    if segment_divider_A_coord < last_angle_bisector_A_x_axis {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter {
                        let normalize_based_on_l_l_angle_bisector = l_last_angle_bisector
                            * tanf(inner_last_bevel_start_A_last_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_last_angle_bisector + 0.5)
                            + r_gon_roundness * inner_last_bevel_start_A_x_axis;
                        let normalize_based_on_l_coord = l_coord * sinf(inner_last_bevel_start_A_last_angle_bisector)
                            + spline_start_A_bevel_start
                                * (0.5 * l_coord * cosf(inner_last_bevel_start_A_last_angle_bisector) + 0.5)
                            + r_gon_roundness * inner_last_bevel_start_A_x_axis;
                        /* For r_gon_roundness -> 1.0 the normalize_based_on_l_l_angle_bisector field and
                         * normalize_based_on_l_coord field converge against the same scalar field. */
                        r_gon_parameter /= l_angle_bisector_R_l_last_angle_bisector
                            * mix(
                                normalize_based_on_l_l_angle_bisector,
                                normalize_based_on_l_coord,
                                coord_A_bevel_start / inner_last_bevel_start_A_x_axis,
                            );
                    }
                }
                max_unit_parameter = tanf(inner_last_bevel_start_A_last_angle_bisector)
                    + l_angle_bisector_R_l_last_angle_bisector
                        * (spline_start_A_bevel_start * ((0.5 / l_angle_bisector_R_l_last_angle_bisector) + 0.5)
                            + r_gon_roundness * inner_last_bevel_start_A_x_axis);
                x_axis_A_angle_bisector =
                    segment_id * segment_divider_A_next_segment_divider + last_angle_bisector_A_x_axis;
            } else {
                /* Irregular rounded outer part. */
                let effective_roundness = 1.0
                    - tanf(segment_divider_A_angle_bisector - x_axis_A_outer_last_bevel_start)
                        / tanf(segment_divider_A_angle_bisector);
                let spline_start_outer_last_bevel_start = (1.0 - effective_roundness) * x_axis_A_outer_last_bevel_start;
                {
                    let coord_A_bevel_start =
                        x_axis_A_outer_last_bevel_start - fabsf(nearest_segment_divider_MSA_coord);
                    r_gon_parameter = l_coord * sinf(outer_last_bevel_start_A_angle_bisector);
                    if coord_A_bevel_start < spline_start_outer_last_bevel_start {
                        r_gon_parameter +=
                            l_coord * cosf(outer_last_bevel_start_A_angle_bisector) * coord_A_bevel_start
                                + 0.5
                                    * (1.0 - l_coord * cosf(outer_last_bevel_start_A_angle_bisector))
                                    * sqr(coord_A_bevel_start)
                                    / spline_start_outer_last_bevel_start;
                    } else {
                        r_gon_parameter += spline_start_outer_last_bevel_start
                            * (0.5 * l_coord * cosf(outer_last_bevel_start_A_angle_bisector) - 0.5)
                            + coord_A_bevel_start;
                    }
                    if segment_divider_A_coord < segment_divider_A_angle_bisector {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter {
                        let normalize_based_on_l_angle_bisector = l_angle_bisector
                            * tanf(outer_last_bevel_start_A_angle_bisector)
                            + spline_start_outer_last_bevel_start * (0.5 * l_angle_bisector + 0.5)
                            + effective_roundness * x_axis_A_outer_last_bevel_start;
                        let normalize_based_on_l_coord = l_coord * sinf(outer_last_bevel_start_A_angle_bisector)
                            + spline_start_outer_last_bevel_start
                                * (0.5 * l_coord * cosf(outer_last_bevel_start_A_angle_bisector) + 0.5)
                            + effective_roundness * x_axis_A_outer_last_bevel_start;
                        /* For effective_roundness -> 1.0 the normalize_based_on_l_angle_bisector field and
                         * normalize_based_on_l_coord field converge against the same scalar field. */
                        r_gon_parameter /= mix(
                            normalize_based_on_l_angle_bisector,
                            normalize_based_on_l_coord,
                            coord_A_bevel_start / x_axis_A_outer_last_bevel_start,
                        );
                    }
                }
                {
                    let bevel_start_A_angle_bisector = segment_divider_A_angle_bisector - segment_divider_A_bevel_start;
                    let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
                    max_unit_parameter = tanf(bevel_start_A_angle_bisector)
                        + spline_start_A_bevel_start
                        + r_gon_roundness * segment_divider_A_bevel_start;
                }
                x_axis_A_angle_bisector =
                    segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector;
            }
            return make_float4(l_angle_bisector, r_gon_parameter, max_unit_parameter, x_axis_A_angle_bisector);
        }
    }
}

pub fn calculate_out_variables(
    normalize_r_gon_parameter: bool,
    r_gon_sides: f32,
    r_gon_roundness: f32,
    coord: Float2,
) -> Float4 {
    let l_coord = sqrtf(sqr(coord.x) + sqr(coord.y));
    let mut out_variables: Float4;
    if fractf(r_gon_sides) == 0.0 {
        let x_axis_A_coord = atan2f(coord.y, coord.x) + cond_f32(coord.y < 0.0) * M_2PI_F;
        let segment_divider_A_angle_bisector = M_PI_F / r_gon_sides;
        let segment_divider_A_next_segment_divider = 2.0 * segment_divider_A_angle_bisector;
        let segment_id = floorf(x_axis_A_coord / segment_divider_A_next_segment_divider);
        let segment_divider_A_coord = x_axis_A_coord - segment_id * segment_divider_A_next_segment_divider;
        if r_gon_roundness == 0.0 {
            /* Regular straight part. */
            let mut r_gon_parameter;
            let max_unit_parameter;
            let l_angle_bisector = l_coord * cosf(segment_divider_A_angle_bisector - segment_divider_A_coord);
            {
                r_gon_parameter =
                    l_angle_bisector * tanf(fabsf(segment_divider_A_angle_bisector - segment_divider_A_coord));
                if segment_divider_A_coord < segment_divider_A_angle_bisector {
                    r_gon_parameter *= -1.0;
                }
                if normalize_r_gon_parameter && (r_gon_sides != 2.0) && (l_angle_bisector != 0.0) {
                    r_gon_parameter /= l_angle_bisector * tanf(segment_divider_A_angle_bisector);
                }
            }
            max_unit_parameter = if r_gon_sides != 2.0 { tanf(segment_divider_A_angle_bisector) } else { 0.0 };
            out_variables = make_float4(
                l_angle_bisector,
                r_gon_parameter,
                max_unit_parameter,
                segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
            );
        } else if r_gon_roundness == 1.0 {
            /* Regular rounded part. */
            let mut r_gon_parameter;
            {
                r_gon_parameter = fabsf(segment_divider_A_angle_bisector - segment_divider_A_coord);
                if segment_divider_A_coord < segment_divider_A_angle_bisector {
                    r_gon_parameter *= -1.0;
                }
                if normalize_r_gon_parameter {
                    r_gon_parameter /= segment_divider_A_angle_bisector;
                }
            }
            out_variables = make_float4(
                l_coord,
                r_gon_parameter,
                segment_divider_A_angle_bisector,
                segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
            );
        } else {
            let segment_divider_A_bevel_start = segment_divider_A_angle_bisector
                - atanf((1.0 - r_gon_roundness) * tanf(segment_divider_A_angle_bisector));
            let bevel_start_A_angle_bisector = segment_divider_A_angle_bisector - segment_divider_A_bevel_start;
            if (segment_divider_A_coord >= segment_divider_A_next_segment_divider - segment_divider_A_bevel_start)
                || (segment_divider_A_coord < segment_divider_A_bevel_start)
            {
                /* Regular rounded part. */
                /* SA == Signed Angle in [-M_PI, M_PI]. Counterclockwise angles are positive, clockwise
                 * angles are negative.*/
                let nearest_segment_divider_SA_coord = segment_divider_A_coord
                    - cond_f32(segment_divider_A_coord > segment_divider_A_angle_bisector)
                        * segment_divider_A_next_segment_divider;
                let mut r_gon_parameter;
                let max_unit_parameter;
                let l_circle_center = (1.0 - r_gon_roundness) / cosf(segment_divider_A_angle_bisector);
                let l_coord_R_l_bevel_start = cosf(nearest_segment_divider_SA_coord) * l_circle_center
                    + sqrtf(
                        sqr(cosf(nearest_segment_divider_SA_coord) * l_circle_center) + sqr(r_gon_roundness)
                            - sqr(l_circle_center),
                    );
                let l_angle_bisector = l_coord / l_coord_R_l_bevel_start;
                let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
                {
                    let coord_A_bevel_start = segment_divider_A_bevel_start - fabsf(nearest_segment_divider_SA_coord);
                    r_gon_parameter = l_coord * sinf(bevel_start_A_angle_bisector);
                    if coord_A_bevel_start < spline_start_A_bevel_start {
                        r_gon_parameter += l_coord * cosf(bevel_start_A_angle_bisector) * coord_A_bevel_start
                            + 0.5 * (1.0 - l_coord * cosf(bevel_start_A_angle_bisector)) * sqr(coord_A_bevel_start)
                                / spline_start_A_bevel_start;
                    } else {
                        r_gon_parameter += spline_start_A_bevel_start
                            * (0.5 * l_coord * cosf(bevel_start_A_angle_bisector) - 0.5)
                            + coord_A_bevel_start;
                    }
                    if segment_divider_A_coord < segment_divider_A_angle_bisector {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter {
                        let normalize_based_on_l_angle_bisector = l_angle_bisector * tanf(bevel_start_A_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_angle_bisector + 0.5)
                            + r_gon_roundness * segment_divider_A_bevel_start;
                        let normalize_based_on_l_coord = l_coord * sinf(bevel_start_A_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_coord * cosf(bevel_start_A_angle_bisector) + 0.5)
                            + r_gon_roundness * segment_divider_A_bevel_start;
                        /* For r_gon_roundness -> 1.0 the normalize_based_on_l_angle_bisector field and
                         * normalize_based_on_l_coord field converge against the same scalar field. */
                        r_gon_parameter /= mix(
                            normalize_based_on_l_angle_bisector,
                            normalize_based_on_l_coord,
                            coord_A_bevel_start / segment_divider_A_bevel_start,
                        );
                    }
                }
                max_unit_parameter = tanf(bevel_start_A_angle_bisector)
                    + spline_start_A_bevel_start
                    + r_gon_roundness * segment_divider_A_bevel_start;
                out_variables = make_float4(
                    l_angle_bisector,
                    r_gon_parameter,
                    max_unit_parameter,
                    segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
                );
            } else {
                /* Regular straight part. */
                let mut r_gon_parameter;
                let max_unit_parameter;
                let l_angle_bisector = l_coord * cosf(segment_divider_A_angle_bisector - segment_divider_A_coord);
                let spline_start_A_bevel_start = (1.0 - r_gon_roundness) * segment_divider_A_bevel_start;
                {
                    r_gon_parameter =
                        l_angle_bisector * tanf(fabsf(segment_divider_A_angle_bisector - segment_divider_A_coord));
                    if segment_divider_A_coord < segment_divider_A_angle_bisector {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter {
                        let normalize_based_on_l_angle_bisector = l_angle_bisector * tanf(bevel_start_A_angle_bisector)
                            + spline_start_A_bevel_start * (0.5 * l_angle_bisector + 0.5)
                            + r_gon_roundness * segment_divider_A_bevel_start;
                        r_gon_parameter /= normalize_based_on_l_angle_bisector;
                    }
                }
                max_unit_parameter = tanf(bevel_start_A_angle_bisector)
                    + spline_start_A_bevel_start
                    + r_gon_roundness * segment_divider_A_bevel_start;
                out_variables = make_float4(
                    l_angle_bisector,
                    r_gon_parameter,
                    max_unit_parameter,
                    segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
                );
            }
        }
    } else {
        if r_gon_roundness == 0.0 {
            let x_axis_A_coord = atan2f(coord.y, coord.x) + cond_f32(coord.y < 0.0) * M_2PI_F;
            let segment_divider_A_angle_bisector = M_PI_F / r_gon_sides;
            let segment_divider_A_next_segment_divider = 2.0 * segment_divider_A_angle_bisector;
            let segment_id = floorf(x_axis_A_coord / segment_divider_A_next_segment_divider);
            let segment_divider_A_coord = x_axis_A_coord - segment_id * segment_divider_A_next_segment_divider;
            let last_angle_bisector_A_x_axis = M_PI_F - floorf(r_gon_sides) * segment_divider_A_angle_bisector;
            let last_segment_divider_A_x_axis = 2.0 * last_angle_bisector_A_x_axis;
            if x_axis_A_coord < M_2PI_F - last_segment_divider_A_x_axis {
                /* Regular straight part. */
                let mut r_gon_parameter;
                let max_unit_parameter;
                let l_angle_bisector = l_coord * cosf(segment_divider_A_angle_bisector - segment_divider_A_coord);
                {
                    r_gon_parameter =
                        l_angle_bisector * tanf(fabsf(segment_divider_A_angle_bisector - segment_divider_A_coord));
                    if segment_divider_A_coord < segment_divider_A_angle_bisector {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter && (l_angle_bisector != 0.0) {
                        r_gon_parameter /= l_angle_bisector * tanf(segment_divider_A_angle_bisector);
                    }
                }
                max_unit_parameter = tanf(segment_divider_A_angle_bisector);
                out_variables = make_float4(
                    l_angle_bisector,
                    r_gon_parameter,
                    max_unit_parameter,
                    segment_id * segment_divider_A_next_segment_divider + segment_divider_A_angle_bisector,
                );
            } else {
                /* Irregular straight part. */
                let mut r_gon_parameter;
                let max_unit_parameter;
                let l_angle_bisector_R_l_last_angle_bisector =
                    cosf(segment_divider_A_angle_bisector) / cosf(last_angle_bisector_A_x_axis);
                let l_last_angle_bisector = l_coord * cosf(last_angle_bisector_A_x_axis - segment_divider_A_coord);
                let l_angle_bisector = l_angle_bisector_R_l_last_angle_bisector * l_last_angle_bisector;
                {
                    r_gon_parameter = l_angle_bisector_R_l_last_angle_bisector
                        * l_last_angle_bisector
                        * tanf(fabsf(last_angle_bisector_A_x_axis - segment_divider_A_coord));
                    if segment_divider_A_coord < last_angle_bisector_A_x_axis {
                        r_gon_parameter *= -1.0;
                    }
                    if normalize_r_gon_parameter {
                        r_gon_parameter /= l_angle_bisector_R_l_last_angle_bisector
                            * l_last_angle_bisector
                            * tanf(last_angle_bisector_A_x_axis);
                    }
                }
                max_unit_parameter = tanf(last_angle_bisector_A_x_axis);
                out_variables = make_float4(
                    l_angle_bisector,
                    r_gon_parameter,
                    max_unit_parameter,
                    segment_id * segment_divider_A_next_segment_divider + last_angle_bisector_A_x_axis,
                );
            }
        } else {
            out_variables = calculate_out_variables_irregular_circular(
                normalize_r_gon_parameter,
                r_gon_sides,
                r_gon_roundness,
                coord,
                l_coord,
            );
        }
    }
    if (coord.x == 0.0) && (coord.y == 0.0) {
        /* The r_gon_parameter is defined to 0 when it is not normalized and the input coordinate is
         * the zero vector. */
        out_variables.y = 0.0;
    }
    if normalize_r_gon_parameter {
        /* Normalize r_gon_parameter from a [-1, 1] interval to a [0, 1] interval. */
        out_variables.y = 0.5 * out_variables.y + 0.5;
    } else {
        out_variables.x -= 1.0;
    }
    out_variables
}

pub fn calculate_out_segment_id(r_gon_sides: f32, coord: Float2) -> f32 {
    floorf(r_gon_sides * ((atan2f(coord.y, coord.x) / M_2PI_F) + cond_f32(coord.y < 0.0)))
}
