/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/bevel.h`.

use render_math::*;

use crate::bvh::bvh::*;
use crate::features::*;
use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::geom::triangle_intersect::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::integrator::state_util::IntegratorGenericState;
use crate::kernel_data_fetch;
use crate::sample::lcg::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

/* Planar Cubic BSSRDF falloff, reused for bevel.
 *
 * This is basically (Rm - x)^3, with some factors to normalize it. For sampling
 * we integrate 2*pi*x * (Rm - x)^3, which gives us a quintic equation that as
 * far as I can tell has no closed form solution. So we get an iterative solution
 * instead with newton-raphson. */

pub fn svm_bevel_cubic_eval(radius: f32, r: f32) -> f32 {
    let Rm = radius;

    if r >= Rm {
        return 0.0;
    }

    /* integrate (2*pi*r * 10*(R - r)^3)/(pi * R^5) from 0 to R = 1 */
    let Rm5 = (Rm * Rm) * (Rm * Rm) * Rm;
    let f = Rm - r;
    let num = f * f * f;

    (10.0 * num) / (Rm5 * M_PI_F)
}

pub fn svm_bevel_cubic_pdf(radius: f32, r: f32) -> f32 {
    svm_bevel_cubic_eval(radius, r)
}

/* solve 10x^2 - 20x^3 + 15x^4 - 4x^5 - xi == 0 */
fn svm_bevel_cubic_quintic_root_find(xi: f32) -> f32 {
    /* newton-raphson iteration, usually succeeds in 2-4 iterations, except
     * outside 0.02 ... 0.98 where it can go up to 10, so overall performance
     * should not be too bad */
    let tolerance = 1e-6;
    let max_iteration_count = 10;
    let mut x = 0.25;

    for _ in 0..max_iteration_count {
        let x2 = x * x;
        let x3 = x2 * x;
        let nx = 1.0 - x;

        let f = 10.0 * x2 - 20.0 * x3 + 15.0 * x2 * x2 - 4.0 * x2 * x3 - xi;
        let f_ = 20.0 * (x * nx) * (nx * nx);

        if fabsf(f) < tolerance || f_ == 0.0 {
            break;
        }

        x = saturatef(x - f / f_);
    }

    x
}

pub fn svm_bevel_cubic_sample(radius: f32, xi: f32, r: &mut f32, h: &mut f32) {
    let Rm = radius;
    let mut r_ = svm_bevel_cubic_quintic_root_find(xi);

    r_ *= Rm;
    *r = r_;

    /* h^2 + r^2 = Rm^2 */
    *h = safe_sqrtf(Rm * Rm - r_ * r_);
}

/* Bevel shader averaging normals from nearby surfaces.
 *
 * Sampling strategy from: BSSRDF Importance Sampling, SIGGRAPH 2013
 * http://library.imageworks.com/pdfs/imageworks-library-BSSRDF-sampling.pdf
 */
fn svm_bevel(kg: &KernelGlobals, state: &IntegratorState, sd: &ShaderData, radius: f32, num_samples: i32) -> Float3 {
    /* Early out if no sampling needed. */
    if radius <= 0.0 || num_samples < 1 || sd.object == OBJECT_NONE {
        return sd.N;
    }

    /* Can't ray-trace from shaders like displacement, before BVH exists. */
    if kg.data.bvh.bvh_layout == BVH_LAYOUT_NONE {
        return sd.N;
    }

    /* Don't bevel for blurry indirect rays. */
    if state.path.min_ray_pdf < 8.0 {
        return sd.N;
    }

    /* Setup for multi intersection. */
    let mut isect = LocalIntersection::default();
    let mut lcg_state =
        lcg_state_init(state.path.rng_pixel, state.path.rng_offset as u32, state.path.sample, 0x64c6a40e);

    /* Sample normals from surrounding points on surface. */
    let mut sum_N = make_float3(0.0, 0.0, 0.0);

    /* TODO: support ray-tracing in shadow shader evaluation? */
    let mut rng_state = RNGState::default();
    path_state_rng_load(state, &mut rng_state);

    for sample in 0..num_samples {
        let mut rand_disk = path_branched_rng_2D(kg, &rng_state, sample, num_samples, PRNG_SURFACE_BEVEL);

        /* Pick random axis in local frame and point on disk. */
        let mut disk_N = sd.Ng;
        let mut disk_T = zero_float3();
        let mut disk_B = zero_float3();
        let pick_pdf_N;
        let pick_pdf_T;
        let pick_pdf_B;

        make_orthonormals(disk_N, &mut disk_T, &mut disk_B);

        let axisu = rand_disk.x;

        if axisu < 0.5 {
            pick_pdf_N = 0.5;
            pick_pdf_T = 0.25;
            pick_pdf_B = 0.25;
            rand_disk.x *= 2.0;
        } else if axisu < 0.75 {
            core::mem::swap(&mut disk_N, &mut disk_T);
            pick_pdf_N = 0.25;
            pick_pdf_T = 0.5;
            pick_pdf_B = 0.25;
            rand_disk.x = (rand_disk.x - 0.5) * 4.0;
        } else {
            core::mem::swap(&mut disk_N, &mut disk_B);
            pick_pdf_N = 0.25;
            pick_pdf_T = 0.25;
            pick_pdf_B = 0.5;
            rand_disk.x = (rand_disk.x - 0.75) * 4.0;
        }

        /* Sample point on disk. */
        let phi = M_2PI_F * rand_disk.x;
        let mut disk_r = rand_disk.y;
        let mut disk_height = 0.0;

        /* Perhaps find something better than Cubic BSSRDF, but happens to work well. */
        svm_bevel_cubic_sample(radius, disk_r, &mut disk_r, &mut disk_height);

        let disk_P = to_global2(polar_to_cartesian(disk_r, phi), disk_T, disk_B);

        /* Create ray. */
        let ray = Ray {
            P: sd.P + disk_N * disk_height + disk_P,
            D: -disk_N,
            tmin: 0.0,
            tmax: 2.0 * disk_height,
            dP: differential_zero_compact(),
            dD: differential_zero_compact(),
            time: sd.time,
            self_: RaySelfPrimitives {
                object: OBJECT_NONE,
                prim: PRIM_NONE,
                light_object: OBJECT_NONE,
                light_prim: PRIM_NONE,
            },
            ..Default::default()
        };

        /* Intersect with the same object. if multiple intersections are found it
         * will use at most LOCAL_MAX_HITS hits, a random subset of all hits. */
        scene_intersect_local::<false>(kg, &ray, &mut isect, sd.object, Some(&mut lcg_state), LOCAL_MAX_HITS as i32);

        let num_eval_hits = min(isect.num_hits, LOCAL_MAX_HITS as i32);

        for hit in 0..num_eval_hits as usize {
            /* Quickly retrieve P and Ng without setting up ShaderData. */
            let hit_P;
            if sd.type_ == PRIMITIVE_TRIANGLE {
                hit_P = triangle_point_from_uv(kg, sd, isect.hits[hit].prim, isect.hits[hit].u, isect.hits[hit].v);
            } else {
                /* Local intersection finds nothing but triangles. */
                debug_assert!(sd.type_ == PRIMITIVE_MOTION_TRIANGLE);
                let mut verts = [zero_float3(); 3];
                motion_triangle_vertices(kg, sd.object, isect.hits[hit].prim, sd.time, &mut verts);
                hit_P = triangle_point_from_uv_and_verts(kg, sd, isect.hits[hit].u, isect.hits[hit].v, &verts);
            }

            /* Get geometric normal. */
            let mut hit_Ng = isect.Ng[hit];
            let object = isect.hits[hit].object;
            let object_flag = kernel_data_fetch!(kg, object_flag, object);
            if object_negative_scale_applied(object_flag) {
                hit_Ng = -hit_Ng;
            }

            /* Compute smooth normal. */
            let mut N = hit_Ng;
            let prim = isect.hits[hit].prim;
            let shader = kernel_data_fetch!(kg, tri_shader, prim);

            if (shader & SHADER_SMOOTH_NORMAL as u32) != 0 {
                let u = isect.hits[hit].u;
                let v = isect.hits[hit].v;

                if sd.type_ == PRIMITIVE_TRIANGLE {
                    N = triangle_smooth_normal(kg, N, object, object_flag as i32, prim, u, v);
                } else if sd.type_ == PRIMITIVE_MOTION_TRIANGLE {
                    N = motion_triangle_smooth_normal(kg, N, object, prim, u, v, sd.time);
                }
            }

            /* Transform normals to world space. */
            if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
                object_normal_transform(kg, sd, &mut N);
                object_normal_transform(kg, sd, &mut hit_Ng);
            }

            /* Probability densities for local frame axes. */
            let pdf_N = pick_pdf_N * fabsf(dot(disk_N, hit_Ng));
            let pdf_T = pick_pdf_T * fabsf(dot(disk_T, hit_Ng));
            let pdf_B = pick_pdf_B * fabsf(dot(disk_B, hit_Ng));

            /* Multiple importance sample between 3 axes, power heuristic
             * found to be slightly better than balance heuristic. pdf_N
             * in the MIS weight and denominator canceled out. */
            let mut w = pdf_N / (sqr(pdf_N) + sqr(pdf_T) + sqr(pdf_B));
            if isect.num_hits > LOCAL_MAX_HITS as i32 {
                w *= isect.num_hits as f32 / LOCAL_MAX_HITS as f32;
            }

            /* Real distance to sampled point. */
            let r = len(hit_P - sd.P);

            /* Compute weight. */
            let pdf = svm_bevel_cubic_pdf(radius, r);
            let disk_pdf = svm_bevel_cubic_pdf(radius, disk_r);

            w *= pdf / disk_pdf;

            /* Sum normal and weight. */
            sum_N += w * N;
        }
    }

    /* Normalize. */
    let N = safe_normalize(sum_N);
    if is_zero(N) {
        sd.N
    } else if (sd.runtime_flag & SR_BACKFACING) != 0 {
        -N
    } else {
        N
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_bevel<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeBevel,
) {
    let mut bevel_N = sd.N;

    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_RAYTRACE) {
        let state = state.as_path().expect("only shaders on a path trace rays");
        let radius: f32 = stack_load(stack, node.radius);

        bevel_N = svm_bevel(kg, state, sd, radius, node.num_samples as i32);

        if stack_valid(node.normal_offset) {
            /* Preserve input normal. */
            let ref_N = stack_load_float3(stack, node.normal_offset);
            bevel_N = normalize(ref_N + (bevel_N - sd.N));
        }
    }

    stack_store_float3(stack, node.out_offset, bevel_N);
}
