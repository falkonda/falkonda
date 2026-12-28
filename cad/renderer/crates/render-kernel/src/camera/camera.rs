/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/camera/camera.h`.
//!
//! CAMERA_CUSTOM is a camera written as an OSL shader. `support::unsupported` refuses it; like the original without
//! OSL, `camera_sample` gives black for it.

use render_math::*;

use crate::camera::projection::*;
use crate::globals::KernelGlobals;
use crate::sample::mapping::*;
use crate::types::*;
use crate::util::differential::*;
use crate::util::lookup_table::lookup_table_read;

/* Perspective Camera */

pub fn camera_sample_aperture(cam: &KernelCamera, rand: Float2) -> Float2 {
    let blades = cam.blades;
    let mut bokeh;

    if blades == 0.0 {
        /* sample disk */
        bokeh = sample_uniform_disk(rand);
    } else {
        /* sample polygon */
        let rotation = cam.bladesrotation;
        bokeh = regular_polygon_sample(blades, rotation, rand);
    }

    /* anamorphic lens bokeh */
    bokeh.x *= cam.inv_aperture_ratio;

    bokeh
}

/// The camera's place at the time of the ray.
#[inline]
fn camera_to_world(cam: &KernelCamera, cam_motion: &[DecomposedTransform], time: f32) -> Transform {
    let mut cameratoworld = cam.cameratoworld;

    if cam.num_motion_steps != 0 {
        transform_motion_array_interpolate(&mut cameratoworld, cam_motion, cam.num_motion_steps, time);
    }

    cameratoworld
}

pub fn camera_sample_perspective(kg: &KernelGlobals, raster_xy: Float2, rand_lens: Float2, ray: &mut Ray) -> Spectrum {
    let cam = &kg.data.cam;

    /* create ray form raster position */
    let rastertocamera = cam.rastertocamera;
    let raster = Float3::from(raster_xy);
    let mut Pcamera = transform_perspective(&rastertocamera, raster);

    if cam.have_perspective_motion != 0 {
        /* TODO(sergey): Currently we interpolate projected coordinate which
         * gives nice looking result and which is simple, but is in fact a bit
         * different comparing to constructing projective matrix from an
         * interpolated field of view.
         */
        if ray.time < 0.5 {
            let rastertocamera_pre = cam.perspective_pre;
            let Pcamera_pre = transform_perspective(&rastertocamera_pre, raster);
            Pcamera = interp(Pcamera_pre, Pcamera, ray.time * 2.0);
        } else {
            let rastertocamera_post = cam.perspective_post;
            let Pcamera_post = transform_perspective(&rastertocamera_post, raster);
            Pcamera = interp(Pcamera, Pcamera_post, (ray.time - 0.5) * 2.0);
        }
    }

    let mut P = zero_float3();
    let mut D = Pcamera;

    /* modify ray for depth of field */
    let aperturesize = cam.aperturesize;

    if aperturesize > 0.0 {
        /* sample point on aperture */
        let lens_uv = camera_sample_aperture(cam, rand_lens) * aperturesize;

        /* compute point on plane of focus */
        let ft = cam.focaldistance / D.z;
        let Pfocus = D * ft;

        /* update ray for effect of lens */
        P = Float3::from(lens_uv);
        D = normalize(Pfocus - P);
    }

    /* transform ray from camera to world */
    let cameratoworld = camera_to_world(cam, kg.camera_motion, ray.time);

    P = transform_point(&cameratoworld, P);
    D = normalize(transform_direction(&cameratoworld, D));

    let use_stereo = cam.interocular_offset != 0.0;
    if !use_stereo {
        /* No stereo */
        ray.P = P;
        ray.D = D;

        let Dcenter = transform_direction(&cameratoworld, Pcamera);
        let Dcenter_normalized = normalize(Dcenter);

        /* TODO: can this be optimized to give compact differentials directly? */
        ray.dP = differential_zero_compact();
        let dD = differential3 {
            dx: normalize(Dcenter + Float3::from(cam.dx)) - Dcenter_normalized,
            dy: normalize(Dcenter + Float3::from(cam.dy)) - Dcenter_normalized,
        };
        ray.dD = differential_make_compact(dD) * cam.differential_scale;
    } else {
        /* Spherical stereo */
        spherical_stereo_transform(cam, &mut P, &mut D);
        ray.P = P;
        ray.D = D;

        /* Ray differentials, computed from scratch using the raster coordinates
         * because we don't want to be affected by depth of field. We compute
         * ray origin and direction for the center and two neighboring pixels
         * and simply take their differences. */
        let Pnostereo = transform_point(&cameratoworld, zero_float3());

        let mut Pcenter = Pnostereo;
        let mut Dcenter = Pcamera;
        Dcenter = normalize(transform_direction(&cameratoworld, Dcenter));
        spherical_stereo_transform(cam, &mut Pcenter, &mut Dcenter);

        let mut Px = Pnostereo;
        let mut Dx = transform_perspective(&rastertocamera, make_float3(raster.x + 1.0, raster.y, 0.0));
        Dx = normalize(transform_direction(&cameratoworld, Dx));
        spherical_stereo_transform(cam, &mut Px, &mut Dx);

        let mut Py = Pnostereo;
        let mut Dy = transform_perspective(&rastertocamera, make_float3(raster.x, raster.y + 1.0, 0.0));
        Dy = normalize(transform_direction(&cameratoworld, Dy));
        spherical_stereo_transform(cam, &mut Py, &mut Dy);

        let dP = differential3 { dx: Px - Pcenter, dy: Py - Pcenter };
        let dD = differential3 { dx: Dx - Dcenter, dy: Dy - Dcenter };
        ray.dD = differential_make_compact(dD) * cam.differential_scale;
        ray.dP = differential_make_compact(dP) * cam.differential_scale;
    }

    /* clipping */
    let z_inv = 1.0 / normalize(Pcamera).z;
    let nearclip = cam.nearclip * z_inv;
    ray.P += nearclip * ray.D;
    ray.dP += nearclip * ray.dD;
    ray.tmin = 0.0;
    ray.tmax = cam.cliplength * z_inv;

    one_spectrum()
}

/* Orthographic Camera */
pub fn camera_sample_orthographic(kg: &KernelGlobals, raster_xy: Float2, rand_lens: Float2, ray: &mut Ray) -> Spectrum {
    let cam = &kg.data.cam;

    /* create ray form raster position */
    let rastertocamera = cam.rastertocamera;
    let Pcamera = transform_perspective(&rastertocamera, Float3::from(raster_xy));

    let P;
    let mut D = make_float3(0.0, 0.0, 1.0);

    /* modify ray for depth of field */
    let aperturesize = cam.aperturesize;

    if aperturesize > 0.0 {
        /* sample point on aperture */
        let lens_uv = camera_sample_aperture(cam, rand_lens) * aperturesize;

        /* compute point on plane of focus */
        let Pfocus = D * cam.focaldistance;

        /* Update ray for effect of lens */
        let lens_uvw = Float3::from(lens_uv);

        D = normalize(Pfocus - lens_uvw);
        /* Compute position the ray will be if it traveled until it intersected the near clip plane.
         * This allows for correct DOF while allowing near clipping. */
        P = Pcamera + lens_uvw + (D * (cam.nearclip / D.z));
    } else {
        P = Pcamera + make_float3(0.0, 0.0, cam.nearclip);
    }
    /* transform ray from camera to world */
    let cameratoworld = camera_to_world(cam, kg.camera_motion, ray.time);

    ray.P = transform_point(&cameratoworld, P);
    ray.D = normalize(transform_direction(&cameratoworld, D));

    /* ray differential */
    let dP = differential3 { dx: cam.dx.into(), dy: cam.dy.into() };

    ray.dP = differential_make_compact(dP) * cam.differential_scale;
    ray.dD = differential_zero_compact();

    /* clipping */
    ray.tmin = 0.0;
    ray.tmax = cam.cliplength;

    one_spectrum()
}

/* Custom Camera */

#[inline]
pub fn camera_sample_to_ray(
    cam: &KernelCamera,
    cam_motion: &[DecomposedTransform],
    mut P: Float3,
    mut D: Float3,
    mut Pcenter: Float3,
    mut Dcenter: Float3,
    mut Px: Float3,
    mut Dx: Float3,
    mut Py: Float3,
    mut Dy: Float3,
    ray: &mut Ray,
) {
    /* Transform the ray from camera to world. */
    let cameratoworld = camera_to_world(cam, cam_motion, ray.time);

    /* Stereo transform */
    let use_stereo = cam.interocular_offset != 0.0;
    if use_stereo {
        spherical_stereo_transform(cam, &mut P, &mut D);
    }

    P = transform_point(&cameratoworld, P);
    D = normalize(transform_direction(&cameratoworld, D));

    ray.P = P;
    ray.D = D;

    if use_stereo {
        spherical_stereo_transform(cam, &mut Pcenter, &mut Dcenter);
        spherical_stereo_transform(cam, &mut Px, &mut Dx);
        spherical_stereo_transform(cam, &mut Py, &mut Dy);

        Pcenter = transform_point(&cameratoworld, Pcenter);
        let dP = differential3 {
            dx: transform_point(&cameratoworld, Px) - Pcenter,
            dy: transform_point(&cameratoworld, Py) - Pcenter,
        };
        ray.dP = differential_make_compact(dP) * cam.differential_scale;
    } else {
        ray.dP = differential_zero_compact();
    }

    Dcenter = normalize(transform_direction(&cameratoworld, Dcenter));
    let dD = differential3 {
        dx: normalize(transform_direction(&cameratoworld, Dx)) - Dcenter,
        dy: normalize(transform_direction(&cameratoworld, Dy)) - Dcenter,
    };
    ray.dD = differential_make_compact(dD) * cam.differential_scale;

    /* clipping */
    let nearclip = cam.nearclip;
    ray.P += nearclip * ray.D;
    ray.dP += nearclip * ray.dD;
    ray.tmin = 0.0;
    ray.tmax = cam.cliplength;
}

/* Panorama Camera */

#[inline]
pub fn camera_panorama_direction(cam: &KernelCamera, x: f32, y: f32) -> Float3 {
    let rastertocamera = cam.rastertocamera;
    let Pcamera = transform_perspective(&rastertocamera, make_float3(x, y, 0.0));
    panorama_to_direction(cam, Pcamera.x, Pcamera.y)
}

#[inline]
pub fn camera_sample_panorama(
    cam: &KernelCamera,
    cam_motion: &[DecomposedTransform],
    raster: Float2,
    rand_lens: Float2,
    ray: &mut Ray,
) -> Spectrum {
    /* Create ray from raster position. */
    let mut P = zero_float3();
    let mut D = camera_panorama_direction(cam, raster.x, raster.y);

    /* Ray differentials, computed from scratch using the raster coordinates
     * because we don't want to be affected by depth of field. We compute
     * ray origin and direction for the center and two neighboring pixels
     * and simply take their differences. */
    let Dcenter = D;
    let Dx = camera_panorama_direction(cam, raster.x + 1.0, raster.y);
    let Dy = camera_panorama_direction(cam, raster.x, raster.y + 1.0);

    /* Here, zero indicates failed sampling, e.g. when the raster position is outside
     * the fisheye lens. */
    if is_zero(D) {
        return zero_spectrum();
    }

    /* Perform depth-of-field sampling. */
    let aperturesize = cam.aperturesize;

    if aperturesize > 0.0 {
        /* Sample a point on the aperture. */
        let lens_uv = camera_sample_aperture(cam, rand_lens) * aperturesize;

        /* Compute the intersection of the original ray with the focal plane. */
        let Dfocus = normalize(D);
        let Pfocus = Dfocus * cam.focaldistance;

        /* Calculate orthonormal coordinate system perpendicular to Dfocus. */
        let U = normalize(make_float3(1.0, 0.0, 0.0) - Dfocus.x * Dfocus);
        let V = normalize(cross(Dfocus, U));

        /* Compute new ray by shifting its origin (to account for aperture position) and
         * setting its direction to meet the original ray at the focal plane. */
        P = U * lens_uv.x + V * lens_uv.y;
        D = normalize(Pfocus - P);
    }

    camera_sample_to_ray(
        cam,
        cam_motion,
        P,
        D,
        zero_float3(),
        Dcenter,
        zero_float3(),
        Dx,
        zero_float3(),
        Dy,
        ray,
    );

    one_spectrum()
}

/* Common */

/// Generates an outgoing camera ray for the given raster position and random inputs.
/// Returns camera sensitivity (used to initialize path throughput): black when the lens lets no light through there.
pub fn camera_sample(
    kg: &KernelGlobals,
    x: i32,
    y: i32,
    filter_uv: Float2,
    time: f32,
    lens_uv: Float2,
    ray: &mut Ray,
    r_cache_miss: &mut i32,
) -> Spectrum {
    let mut raster = make_float2(x as f32, y as f32);

    /* pixel filter */
    if kg.data.integrator.pixel_jitter.x == FLT_MAX {
        let filter_table_offset = kg.data.tables.filter_table_offset;
        raster.x += lookup_table_read(kg, filter_uv.x, filter_table_offset, FILTER_TABLE_SIZE as i32);
        raster.y += lookup_table_read(kg, filter_uv.y, filter_table_offset, FILTER_TABLE_SIZE as i32);
    } else {
        raster += -kg.data.integrator.pixel_jitter;
    }

    /* motion blur */
    if kg.data.cam.shuttertime == -1.0 {
        ray.time = 0.5;
    } else {
        /* TODO(sergey): Such lookup is unneeded when there's rolling shutter
         * effect in use but rolling shutter duration is set to 0.0.
         */
        let shutter_table_offset = kg.data.cam.shutter_table_offset;
        ray.time = lookup_table_read(kg, time, shutter_table_offset, SHUTTER_TABLE_SIZE as i32);
        /* TODO(sergey): Currently single rolling shutter effect type only
         * where scan-lines are acquired from top to bottom and whole scan-line
         * is acquired at once (no delay in acquisition happens between pixels
         * of single scan-line).
         *
         * Might want to support more models in the future.
         */
        if kg.data.cam.rolling_shutter_type != 0 {
            /* Time corresponding to a fully rolling shutter only effect:
             * top of the frame is time 0.0, bottom of the frame is time 1.0.
             */
            let time = 1.0 - y as f32 / kg.data.cam.height;
            let duration = kg.data.cam.rolling_shutter_duration;
            if duration != 0.0 {
                /* This isn't fully physical correct, but lets us to have simple
                 * controls in the interface. The idea here is basically sort of
                 * linear interpolation between how much rolling shutter effect
                 * exist on the frame and how much of it is a motion blur effect.
                 */
                ray.time = (ray.time - 0.5) * duration;
                ray.time += (time - 0.5) * (1.0 - duration) + 0.5;
            } else {
                ray.time = time;
            }
        }
    }

    /* sample */
    *r_cache_miss = 0;
    match kg.data.cam.type_ {
        CAMERA_PERSPECTIVE => camera_sample_perspective(kg, raster, lens_uv, ray),
        CAMERA_ORTHOGRAPHIC => camera_sample_orthographic(kg, raster, lens_uv, ray),
        CAMERA_PANORAMA if cfg!(target_arch = "nvptx64") => panic!(), /* See `card_cannot`. */
        CAMERA_PANORAMA => camera_sample_panorama(&kg.data.cam, kg.camera_motion, raster, lens_uv, ray),
        _ => zero_spectrum(),
    }
}

/* Utilities */

/// The last column of `cameratoworld`.
#[inline]
pub fn camera_position(kg: &KernelGlobals) -> Float3 {
    let cameratoworld = &kg.data.cam.cameratoworld;
    make_float3(cameratoworld.x.w, cameratoworld.y.w, cameratoworld.z.w)
}

/// The third column of `cameratoworld`: where the camera looks.
#[inline]
fn camera_axis(kg: &KernelGlobals) -> Float3 {
    let cameratoworld = &kg.data.cam.cameratoworld;
    make_float3(cameratoworld.x.z, cameratoworld.y.z, cameratoworld.z.z)
}

#[inline]
pub fn camera_distance(kg: &KernelGlobals, P: Float3) -> f32 {
    let camP = camera_position(kg);

    if kg.data.cam.type_ == CAMERA_ORTHOGRAPHIC {
        let camD = camera_axis(kg);
        return fabsf(dot(P - camP, camD));
    }
    len(P - camP)
}

#[inline]
pub fn camera_z_depth(kg: &KernelGlobals, P: Float3) -> f32 {
    if kg.data.cam.type_ == CAMERA_PERSPECTIVE || kg.data.cam.type_ == CAMERA_ORTHOGRAPHIC {
        let worldtocamera = &kg.data.cam.worldtocamera;
        return transform_point(worldtocamera, P).z;
    }
    let camP = camera_position(kg);
    len(P - camP)
}

#[inline]
pub fn camera_direction_from_point(kg: &KernelGlobals, P: Float3) -> Float3 {
    if kg.data.cam.type_ == CAMERA_ORTHOGRAPHIC {
        let camD = camera_axis(kg);
        return -camD;
    }
    let camP = camera_position(kg);
    normalize(camP - P)
}

#[inline]
pub fn camera_world_to_ndc(kg: &KernelGlobals, sd: &ShaderData, mut P: Float3) -> Float3 {
    if kg.data.cam.type_ == CAMERA_PERSPECTIVE || kg.data.cam.type_ == CAMERA_ORTHOGRAPHIC {
        /* perspective / ortho */
        if sd.object == PRIM_NONE && kg.data.cam.type_ == CAMERA_PERSPECTIVE {
            P += camera_position(kg);
        }

        let tfm = &kg.data.cam.worldtondc;
        return transform_perspective(tfm, P);
    }
    /* panorama or custom */
    let tfm = &kg.data.cam.worldtocamera;

    if sd.object != OBJECT_NONE {
        P = normalize(transform_point(tfm, P));
    } else {
        P = normalize(transform_direction(tfm, P));
    }

    if kg.data.cam.type_ == CAMERA_PANORAMA {
        return Float3::from(direction_to_panorama(&kg.data.cam, P));
    }
    /* TODO: Fall back to camera coordinates until we have inverse mappings for custom cameras. */
    P
}

/* Motion vector for motion pass */

/// A direction as seen by the camera to the pixel where a panorama camera shows it.
#[inline(always)]
fn panorama_raster(kg: &KernelGlobals, dir: Float3) -> Float3 {
    let mut motion = Float3::from(direction_to_panorama(&kg.data.cam, dir));
    motion.x *= kg.data.cam.width;
    motion.y *= kg.data.cam.height;
    motion
}

#[inline(always)]
fn motion_difference(motion_center: Float3, mut motion_pre: Float3, mut motion_post: Float3) -> Float4 {
    motion_pre = motion_pre - motion_center;
    motion_post = motion_center - motion_post;

    make_float4(motion_pre.x, motion_pre.y, motion_post.x, motion_post.y)
}

pub fn camera_motion_vector(
    kg: &KernelGlobals,
    mut motion_center: Float3,
    mut motion_pre: Float3,
    mut motion_post: Float3,
) -> Float4 {
    let cam = &kg.data.cam;

    /* camera motion, for perspective/orthographic motion.pre/post will be a
     * world-to-raster matrix, for panorama it's world-to-camera, for custom
     * we fall back to the world position until we have inverse mapping for it */
    if cam.type_ == CAMERA_CUSTOM {
        /* TODO: Custom cameras don't have inverse mappings yet, so we fall back to
         * camera-space vectors here for now. */
        motion_center = normalize(transform_point(&cam.worldtocamera, motion_center));
        motion_pre = normalize(transform_point(&cam.motion_pass_pre, motion_pre));
        motion_post = normalize(transform_point(&cam.motion_pass_post, motion_post));
    } else if cam.type_ != CAMERA_PANORAMA {
        /* Perspective and orthographics camera use the world-to-raster matrix. */
        motion_center = transform_perspective(&cam.worldtoraster, motion_center);
        motion_pre = transform_perspective(&cam.perspective_pre, motion_pre);
        motion_post = transform_perspective(&cam.perspective_post, motion_post);
    } else {
        /* Panorama cameras have their own inverse mappings. */
        motion_center = panorama_raster(kg, normalize(transform_point(&cam.worldtocamera, motion_center)));
        motion_pre = panorama_raster(kg, normalize(transform_point(&cam.motion_pass_pre, motion_pre)));
        motion_post = panorama_raster(kg, normalize(transform_point(&cam.motion_pass_post, motion_post)));
    }

    motion_difference(motion_center, motion_pre, motion_post)
}

pub fn camera_motion_vector_direction(kg: &KernelGlobals, P: Float3, D: Float3) -> Float4 {
    let cam = &kg.data.cam;
    let motion_center;
    let motion_pre;
    let motion_post;

    /* Camera motion, for perspective/orthographic motion.pre/post will be a
     * world-to-raster matrix, for panorama it's world-to-camera, for custom
     * we fall back to the world position until we have inverse mapping for it */
    if cam.type_ == CAMERA_CUSTOM {
        /* TODO: Custom cameras don't have inverse mappings yet, so we fall back to
         * camera-space vectors here for now. */
        motion_center = normalize(transform_direction(&cam.worldtocamera, D));
        motion_pre = normalize(transform_direction(&cam.motion_pass_pre, D));
        motion_post = normalize(transform_direction(&cam.motion_pass_post, D));
    } else if cam.type_ == CAMERA_ORTHOGRAPHIC {
        /* For one orthographic camera matrix, all rays meet at the same point at infinity. When
         * rotating the camera, the motion vectors become infinite. To get reasonable values for both
         * translation/zoom and rotation, we use points far away:
         * - Rotation produces very large motion vectors pointing to outside the image, leading to
         * rejection of the history.
         * - Translation/zoom produce valid background motion vectors. */
        let point_far = P + D * 1e4;

        motion_center = transform_perspective(&cam.worldtoraster, point_far);
        motion_pre = transform_perspective(&cam.perspective_pre, point_far);
        motion_post = transform_perspective(&cam.perspective_post, point_far);
    } else if cam.type_ != CAMERA_PANORAMA {
        /* Perspective and orthographics camera use the world-to-raster matrix. */
        motion_center = transform_perspective_direction(&cam.worldtoraster, D);
        motion_pre = transform_perspective_direction(&cam.perspective_pre, D);
        motion_post = transform_perspective_direction(&cam.perspective_post, D);
    } else {
        /* Panorama cameras have their own inverse mappings. */
        motion_center = panorama_raster(kg, normalize(transform_direction(&cam.worldtocamera, D)));
        motion_pre = panorama_raster(kg, normalize(transform_direction(&cam.motion_pass_pre, D)));
        motion_post = panorama_raster(kg, normalize(transform_direction(&cam.motion_pass_post, D)));
    }

    motion_difference(motion_center, motion_pre, motion_post)
}
