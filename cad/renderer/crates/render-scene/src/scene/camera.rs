/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/camera.h` and `scene/camera.cpp`. Custom cameras (OSL) are left out.

use render_kernel::camera::camera::camera_sample_panorama;
use render_kernel::pod::Pod;
use render_kernel::types::*;
use render_kernel::util::differential::differential_transfer_compact;
use render_math::*;

use crate::graph::{Node, node_define};
use crate::node_enum;

use super::devicescene::DeviceScene;
use super::scene::{MotionType, SceneError};
use super::tables::{LookupTables, TABLE_OFFSET_INVALID};

/// Specifies rolling shutter effect.
pub type RollingShutterType = i32;
/// No rolling shutter effect.
pub const ROLLING_SHUTTER_NONE: RollingShutterType = 0;
/// Sensor is being scanned vertically from top to bottom.
pub const ROLLING_SHUTTER_TOP: RollingShutterType = 1;

/// Stereo Type
pub type StereoEye = i32;
pub const STEREO_NONE: StereoEye = 0;
pub const STEREO_LEFT: StereoEye = 1;
pub const STEREO_RIGHT: StereoEye = 2;

node_enum! { static MOTION_POSITION: "start" => MOTION_POSITION_START, "center" => MOTION_POSITION_CENTER, "end" => MOTION_POSITION_END }
node_enum! { static ROLLING_SHUTTER_TYPE: "none" => ROLLING_SHUTTER_NONE, "top" => ROLLING_SHUTTER_TOP }
node_enum! {
    static CAMERA_TYPE:
        "perspective" => CAMERA_PERSPECTIVE, "orthograph" => CAMERA_ORTHOGRAPHIC, "panorama" => CAMERA_PANORAMA,
        "custom" => CAMERA_CUSTOM
}
node_enum! {
    static PANORAMA_TYPE:
        "equirectangular" => PANORAMA_EQUIRECTANGULAR,
        "equiangular_cubemap_face" => PANORAMA_EQUIANGULAR_CUBEMAP_FACE,
        "mirrorball" => PANORAMA_MIRRORBALL,
        "fisheye_equidistant" => PANORAMA_FISHEYE_EQUIDISTANT,
        "fisheye_equisolid" => PANORAMA_FISHEYE_EQUISOLID,
        "fisheye_lens_polynomial" => PANORAMA_FISHEYE_LENS_POLYNOMIAL,
        "panorama_central_cylindrical" => PANORAMA_CENTRAL_CYLINDRICAL
}
node_enum! { static STEREO_EYE: "none" => STEREO_NONE, "left" => STEREO_LEFT, "right" => STEREO_RIGHT }

macro_rules! rectangle {
    ($(#[$m:meta])* $name:ident, $full:literal) => {
        node_define! {
            $(#[$m])*
            #[derive(Copy, Debug)]
            pub struct $name {
                SOCKET_FLOAT(left, "Left", 0.0);
                SOCKET_FLOAT(right, "Right", $full);
                SOCKET_FLOAT(bottom, "Bottom", 0.0);
                SOCKET_FLOAT(top, "Top", $full);
            }
        }
        impl From<BoundBox2D> for $name {
            fn from(b: BoundBox2D) -> Self {
                $name { left: b.left, right: b.right, bottom: b.bottom, top: b.top }
            }
        }
        impl From<$name> for BoundBox2D {
            fn from(b: $name) -> Self {
                BoundBox2D { left: b.left, right: b.right, bottom: b.bottom, top: b.top }
            }
        }
    };
}
rectangle! { /** Part of the picture; from 0 to 1 is everything. */ Rectangle, 1.0 }
rectangle! { /** Same, empty from the start. */ EmptyRectangle, 0.0 }

node_define! {
    /// Camera
    ///
    /// The camera parameters are quite standard, tested to be both compatible with
    /// RenderMan, and Blender after remapping.
    pub struct Camera: "camera" {
        /* motion blur */
        SOCKET_FLOAT(shuttertime, "Shutter Time", 1.0);
        SOCKET_ENUM(motion_position: MotionPosition, "Motion Position", MOTION_POSITION, MOTION_POSITION_CENTER);

        /* ** Rolling shutter effect. ** */
        SOCKET_ENUM(rolling_shutter_type: RollingShutterType, "Rolling Shutter Type", ROLLING_SHUTTER_TYPE, ROLLING_SHUTTER_NONE);
        SOCKET_FLOAT(rolling_shutter_duration, "Rolling Shutter Duration", 0.1);

        SOCKET_FLOAT_ARRAY(shutter_curve, "Shutter Curve", vec![1.0; RAMP_TABLE_SIZE]);

        /* depth of field */
        SOCKET_FLOAT(aperturesize, "Aperture Size", 0.0);
        SOCKET_FLOAT(focaldistance, "Focal Distance", 10.0);
        SOCKET_UINT(blades, "Blades", 0);
        SOCKET_FLOAT(bladesrotation, "Blades Rotation", 0.0);

        /* transformation */
        SOCKET_TRANSFORM(matrix, "Matrix", transform_identity());
        SOCKET_TRANSFORM_ARRAY(motion, "Motion", Vec::new());

        SOCKET_FLOAT(aperture_ratio, "Aperture Ratio", 1.0);

        SOCKET_ENUM(camera_type: CameraType, "Type", CAMERA_TYPE, CAMERA_PERSPECTIVE);
        SOCKET_ENUM(panorama_type: PanoramaType, "Panorama Type", PANORAMA_TYPE, PANORAMA_EQUIRECTANGULAR);

        SOCKET_FLOAT(fisheye_fov, "Fisheye FOV", M_PI_F);
        SOCKET_FLOAT(fisheye_lens, "Fisheye Lens", 10.5);
        SOCKET_FLOAT(latitude_min, "Latitude Min", -M_PI_2_F);
        SOCKET_FLOAT(latitude_max, "Latitude Max", M_PI_2_F);
        SOCKET_FLOAT(longitude_min, "Longitude Min", -M_PI_F);
        SOCKET_FLOAT(longitude_max, "Longitude Max", M_PI_F);
        SOCKET_FLOAT(fov, "FOV", M_PI_4_F);
        SOCKET_FLOAT(fov_pre, "FOV Pre", M_PI_4_F);
        SOCKET_FLOAT(fov_post, "FOV Post", M_PI_4_F);

        SOCKET_FLOAT(fisheye_polynomial_k0, "Fisheye Polynomial K0", 0.0);
        SOCKET_FLOAT(fisheye_polynomial_k1, "Fisheye Polynomial K1", 0.0);
        SOCKET_FLOAT(fisheye_polynomial_k2, "Fisheye Polynomial K2", 0.0);
        SOCKET_FLOAT(fisheye_polynomial_k3, "Fisheye Polynomial K3", 0.0);
        SOCKET_FLOAT(fisheye_polynomial_k4, "Fisheye Polynomial K4", 0.0);

        SOCKET_FLOAT(central_cylindrical_range_u_min, "Central Cylindrical Range U Min", -M_PI_F);
        SOCKET_FLOAT(central_cylindrical_range_u_max, "Central Cylindrical Range U Max", M_PI_F);
        SOCKET_FLOAT(central_cylindrical_range_v_min, "Central Cylindrical Range V Min", -1.0);
        SOCKET_FLOAT(central_cylindrical_range_v_max, "Central Cylindrical Range V Max", 1.0);

        /* panorama stereo */
        SOCKET_ENUM(stereo_eye: StereoEye, "Stereo Eye", STEREO_EYE, STEREO_NONE);
        SOCKET_BOOLEAN(use_spherical_stereo, "Use Spherical Stereo", false);
        SOCKET_FLOAT(interocular_distance, "Interocular Distance", 0.065);
        SOCKET_FLOAT(convergence_distance, "Convergence Distance", 30.0 * 0.065);
        SOCKET_BOOLEAN(use_pole_merge, "Use Pole Merge", false);
        SOCKET_FLOAT(pole_merge_angle_from, "Pole Merge Angle From", 60.0 * M_PI_F / 180.0);
        SOCKET_FLOAT(pole_merge_angle_to, "Pole Merge Angle To", 75.0 * M_PI_F / 180.0);

        /* sensor */
        SOCKET_FLOAT(sensorwidth, "Sensor Width", 0.036);
        SOCKET_FLOAT(sensorheight, "Sensor Height", 0.024);

        /* clipping */
        SOCKET_FLOAT(nearclip, "Near Clip", 1e-5);
        SOCKET_FLOAT(farclip, "Far Clip", 1e5);

        /* screen */
        GROUP(viewplane: Rectangle);
        GROUP(viewplane_pre: EmptyRectangle);
        GROUP(viewplane_post: EmptyRectangle);

        /* border */
        GROUP(border: Rectangle);
        SOCKET_FLOAT(border_pre_left, "Border Pre Left", -1.0);
        SOCKET_FLOAT(border_pre_bottom, "Border Pre Bottom", -1.0);
        GROUP(viewport_camera_border: Rectangle);

        /* controls how fast the dicing rate falls off for geometry out side of view */
        SOCKET_FLOAT(offscreen_dicing_scale, "Offscreen Dicing Scale", 1.0);

        /* width and height change during preview, so we need these for calculating dice rates. */
        SOCKET_INT(full_width, "Full Width", 1024);
        SOCKET_INT(full_height, "Full Height", 512);

        SOCKET_BOOLEAN(use_perspective_motion, "Use Perspective Motion", false);
    }
    fields {
        shutter_table_offset: usize = TABLE_OFFSET_INVALID,

        /* computed camera parameters */
        screentoworld: ProjectionTransform = projection_identity(),
        rastertoworld: ProjectionTransform = projection_identity(),
        ndctoworld: ProjectionTransform = projection_identity(),
        cameratoworld: Transform = transform_identity(),

        worldtoraster: ProjectionTransform = projection_identity(),
        worldtoscreen: ProjectionTransform = projection_identity(),
        worldtondc: ProjectionTransform = projection_identity(),
        worldtocamera: Transform = transform_identity(),

        rastertocamera: ProjectionTransform = projection_identity(),
        full_rastertocamera: ProjectionTransform = projection_identity(),

        dx: Float3 = zero_float3(),
        dy: Float3 = zero_float3(),
        full_dx: Float3 = zero_float3(),
        full_dy: Float3 = zero_float3(),

        frustum_right_normal: Float3 = zero_float3(),
        frustum_top_normal: Float3 = zero_float3(),
        frustum_left_normal: Float3 = zero_float3(),
        frustum_bottom_normal: Float3 = zero_float3(),

        /* update */
        need_device_update: bool = true,
        need_flags_update: bool = true,
        previous_need_motion: Option<MotionType> = None,

        /// Kernel camera data, copied here for dicing.
        kernel_camera: KernelCamera = KernelCamera::zeroed(),
        kernel_camera_motion: Vec<DecomposedTransform> = Vec::new(),

        width: i32 = 1024,
        height: i32 = 512,
    }
}

fn shutter_curve_eval(x: f32, shutter_curve: &[f32]) -> f32 {
    if shutter_curve.is_empty() {
        return 1.0;
    }

    let x = saturatef(x) * shutter_curve.len() as f32 - 1.0;
    let index = x as i32;
    let frac = x - index as f32;
    /* The original compares with a number without sign, so that -1 is the largest. */
    if (index as usize) < shutter_curve.len() - 1 {
        return mix(shutter_curve[index as usize], shutter_curve[index as usize + 1], frac);
    }
    shutter_curve[shutter_curve.len() - 1]
}

fn scale_picture(width: i32, height: i32) -> Transform {
    transform_scale(make_float3(width as f32, height as f32, 1.0))
}

impl Camera {
    pub fn new() -> Self {
        let mut camera = Camera::default();
        camera.compute_auto_viewplane();
        camera
    }

    pub fn compute_auto_viewplane(&mut self) {
        if self.camera_type == CAMERA_PANORAMA || self.camera_type == CAMERA_CUSTOM {
            self.viewplane = BoundBox2D::full().into();
        } else {
            let aspect = self.full_width as f32 / self.full_height as f32;
            if self.full_width >= self.full_height {
                self.viewplane = BoundBox2D::from(make_float2(aspect, 1.0)).into();
            } else {
                self.viewplane = BoundBox2D::from(make_float2(1.0, 1.0 / aspect)).into();
            }
        }
    }

    /// `need_motion`: `scene.need_motion()`.
    pub fn update(&mut self, need_motion: MotionType) {
        if self.previous_need_motion != Some(need_motion) {
            /* scene's motion model could have been changed since previous device
             * camera update this could happen for example in case when one render
             * layer has got motion pass and another not */
            self.need_device_update = true;
        }

        if !self.is_modified() {
            return;
        }

        let viewplane: BoundBox2D = self.viewplane.into();
        let (nearclip, farclip) = (self.nearclip, self.farclip);

        /* Full viewport to camera border in the viewport. */
        let fulltoborder = transform_from_viewplane(&self.viewport_camera_border.into());
        let bordertofull = transform_inverse(fulltoborder);

        /* NDC to raster. */
        let ndctoraster = scale_picture(self.width, self.height) * bordertofull;
        let full_ndctoraster = scale_picture(self.full_width, self.full_height) * bordertofull;

        /* Raster to screen. */
        let screentondc = fulltoborder * transform_from_viewplane(&viewplane);

        let screentoraster = ndctoraster * screentondc;
        let rastertoscreen = transform_inverse(screentoraster);
        let full_screentoraster = full_ndctoraster * screentondc;
        let full_rastertoscreen = transform_inverse(full_screentoraster);

        /* Screen to camera. */
        let cameratoscreen = match self.camera_type {
            CAMERA_PERSPECTIVE => projection_perspective(self.fov, nearclip, farclip),
            CAMERA_ORTHOGRAPHIC => projection_orthographic(nearclip, farclip),
            _ => projection_identity(),
        };

        let screentocamera = projection_inverse(cameratoscreen);

        self.rastertocamera = screentocamera * rastertoscreen;
        self.full_rastertocamera = screentocamera * full_rastertoscreen;

        self.cameratoworld = self.matrix;
        self.screentoworld = self.cameratoworld * screentocamera;
        self.rastertoworld = self.cameratoworld * self.rastertocamera;
        self.ndctoworld = self.rastertoworld * ndctoraster;

        /* note we recompose matrices instead of taking inverses of the above, this
         * is needed to avoid inverting near degenerate matrices that happen due to
         * precision issues with large scenes */
        self.worldtocamera = transform_inverse(self.matrix);
        self.worldtoscreen = cameratoscreen * self.worldtocamera;
        self.worldtondc = screentondc * self.worldtoscreen;
        self.worldtoraster = ndctoraster * self.worldtondc;

        /* differentials */
        let x = make_float3(1.0, 0.0, 0.0);
        let y = make_float3(0.0, 1.0, 0.0);
        let zero = make_float3(0.0, 0.0, 0.0);
        let (mut dx, mut dy, mut full_dx, mut full_dy) = (zero_float3(), zero_float3(), self.full_dx, self.full_dy);
        if self.camera_type == CAMERA_ORTHOGRAPHIC {
            dx = transform_perspective_direction(&self.rastertocamera, x);
            dy = transform_perspective_direction(&self.rastertocamera, y);
            full_dx = transform_perspective_direction(&self.full_rastertocamera, x);
            full_dy = transform_perspective_direction(&self.full_rastertocamera, y);
        } else if self.camera_type == CAMERA_PERSPECTIVE {
            let difference =
                |t: &ProjectionTransform, d: Float3| transform_perspective(t, d) - transform_perspective(t, zero);
            dx = difference(&self.rastertocamera, x);
            dy = difference(&self.rastertocamera, y);
            full_dx = difference(&self.full_rastertocamera, x);
            full_dy = difference(&self.full_rastertocamera, y);
        }

        self.dx = transform_direction(&self.cameratoworld, dx);
        self.dy = transform_direction(&self.cameratoworld, dy);
        self.full_dx = transform_direction(&self.cameratoworld, full_dx);
        self.full_dy = transform_direction(&self.cameratoworld, full_dy);

        if self.camera_type == CAMERA_PERSPECTIVE {
            let corner = make_float3(self.full_width as f32, self.full_height as f32, 0.0);
            let v = transform_perspective(&self.full_rastertocamera, corner);
            self.frustum_right_normal = normalize(make_float3(v.z, 0.0, -v.x));
            self.frustum_top_normal = normalize(make_float3(0.0, v.z, -v.y));

            let v = transform_perspective(&self.full_rastertocamera, zero);
            self.frustum_left_normal = normalize(make_float3(-v.z, 0.0, v.x));
            self.frustum_bottom_normal = normalize(make_float3(0.0, -v.z, v.y));
        }

        /* Compute kernel camera data. */
        let kcam = &mut self.kernel_camera;

        /* store matrices */
        kcam.screentoworld = self.screentoworld;
        kcam.rastertoworld = self.rastertoworld;
        kcam.rastertocamera = self.rastertocamera;
        kcam.cameratoworld = self.cameratoworld;
        kcam.worldtocamera = self.worldtocamera;
        kcam.worldtoscreen = self.worldtoscreen;
        kcam.worldtoraster = self.worldtoraster;
        kcam.worldtondc = self.worldtondc;
        kcam.ndctoworld = self.ndctoworld;

        /* camera motion */
        kcam.num_motion_steps = 0;
        kcam.have_perspective_motion = 0;
        /* The original leaves here what another kind of camera had. Nobody reads it. */
        kcam.perspective_pre = ProjectionTransform::zeroed();
        kcam.perspective_post = ProjectionTransform::zeroed();
        kcam.motion_pass_pre = Transform::zeroed();
        kcam.motion_pass_post = Transform::zeroed();
        self.kernel_camera_motion.clear();

        /* Test if any of the transforms are actually different. */
        let motion = &self.motion;
        let have_motion = motion.iter().any(|tfm| *tfm != self.matrix);

        if matches!(need_motion, MotionType::MOTION_PASS | MotionType::MOTION_PASS_INTERACTIVE) {
            if have_motion {
                kcam.motion_pass_pre = transform_inverse(motion[0]);
                kcam.motion_pass_post = transform_inverse(motion[motion.len() - 1]);
            } else {
                kcam.motion_pass_pre = kcam.worldtocamera;
                kcam.motion_pass_post = kcam.worldtocamera;
            }
            if self.camera_type != CAMERA_PANORAMA && self.camera_type != CAMERA_CUSTOM {
                let viewplane_pre: BoundBox2D = self.viewplane_pre.into();
                let viewplane_post: BoundBox2D = self.viewplane_post.into();
                let mut motion_viewplane_pre = if viewplane_pre.is_empty() { viewplane } else { viewplane_pre };
                let motion_viewplane_post = if viewplane_post.is_empty() { viewplane } else { viewplane_post };
                if self.border_pre_left >= 0.0 && self.border_pre_bottom >= 0.0 {
                    /* Filter out panning movements of the border, since they do not result in pixels moving in
                     * the render buffer. */
                    motion_viewplane_pre = motion_viewplane_pre.offset(make_float2(
                        -(self.border.left - self.border_pre_left) * motion_viewplane_pre.width(),
                        -(self.border.bottom - self.border_pre_bottom) * motion_viewplane_pre.height(),
                    ));
                }

                if have_motion
                    || self.fov != self.fov_pre
                    || self.fov != self.fov_post
                    || viewplane != motion_viewplane_pre
                    || viewplane != motion_viewplane_post
                {
                    /* Note the values for perspective_pre/perspective_post calculated for MOTION_PASS are
                     * different to those calculated for MOTION_BLUR below, so the code has not been combined.
                     */
                    let (mut cameratoscreen_pre, mut cameratoscreen_post) = (cameratoscreen, cameratoscreen);
                    if self.camera_type == CAMERA_PERSPECTIVE {
                        cameratoscreen_pre = projection_perspective(self.fov_pre, nearclip, farclip);
                        cameratoscreen_post = projection_perspective(self.fov_post, nearclip, farclip);
                    }

                    let screentoraster_pre =
                        ndctoraster * fulltoborder * transform_from_viewplane(&motion_viewplane_pre);
                    let screentoraster_post =
                        ndctoraster * fulltoborder * transform_from_viewplane(&motion_viewplane_post);

                    let cameratoraster_pre = screentoraster_pre * cameratoscreen_pre;
                    let cameratoraster_post = screentoraster_post * cameratoscreen_post;
                    if have_motion {
                        kcam.perspective_pre = cameratoraster_pre * transform_inverse(motion[0]);
                        kcam.perspective_post = cameratoraster_post * transform_inverse(motion[motion.len() - 1]);
                    } else {
                        kcam.perspective_pre = cameratoraster_pre * self.worldtocamera;
                        kcam.perspective_post = cameratoraster_post * self.worldtocamera;
                    }
                } else {
                    kcam.perspective_pre = self.worldtoraster;
                    kcam.perspective_post = self.worldtoraster;
                }
            }
        } else if need_motion == MotionType::MOTION_BLUR {
            if have_motion {
                self.kernel_camera_motion.resize(motion.len(), DecomposedTransform::zeroed());
                transform_motion_decompose(&mut self.kernel_camera_motion, motion);
                kcam.num_motion_steps = motion.len() as i32;
            }

            /* TODO(sergey): Support other types of camera. */
            if self.use_perspective_motion && self.camera_type == CAMERA_PERSPECTIVE {
                let screentocamera_pre =
                    projection_inverse(projection_perspective(self.fov_pre, nearclip, farclip));
                let screentocamera_post =
                    projection_inverse(projection_perspective(self.fov_post, nearclip, farclip));

                kcam.perspective_pre = screentocamera_pre * rastertoscreen;
                kcam.perspective_post = screentocamera_post * rastertoscreen;
                kcam.have_perspective_motion = 1;
            }
        }

        /* depth of field */
        kcam.aperturesize = self.aperturesize;
        kcam.focaldistance = max(self.focaldistance, 1e-5);
        kcam.blades = if self.blades < 3 { 0.0 } else { self.blades as f32 };
        kcam.bladesrotation = self.bladesrotation;

        /* motion blur */
        kcam.shuttertime = if need_motion == MotionType::MOTION_BLUR { self.shuttertime } else { -1.0 };
        kcam.motion_position = self.motion_position;

        /* type */
        kcam.type_ = self.camera_type;

        /* anamorphic lens bokeh */
        kcam.inv_aperture_ratio = 1.0 / self.aperture_ratio;

        /* panorama */
        kcam.panorama_type = self.panorama_type;
        kcam.fisheye_fov = self.fisheye_fov;
        kcam.fisheye_lens = self.fisheye_lens;
        kcam.equirectangular_range = make_float4(
            self.longitude_min - self.longitude_max,
            -self.longitude_min,
            self.latitude_min - self.latitude_max,
            -self.latitude_min + M_PI_2_F,
        );
        kcam.fisheye_lens_polynomial_bias = self.fisheye_polynomial_k0;
        kcam.fisheye_lens_polynomial_coefficients = make_float4(
            self.fisheye_polynomial_k1,
            self.fisheye_polynomial_k2,
            self.fisheye_polynomial_k3,
            self.fisheye_polynomial_k4,
        );
        kcam.central_cylindrical_range = make_float4(
            -self.central_cylindrical_range_u_min,
            -self.central_cylindrical_range_u_max,
            self.central_cylindrical_range_v_min,
            self.central_cylindrical_range_v_max,
        );

        kcam.interocular_offset = match self.stereo_eye {
            STEREO_LEFT => -self.interocular_distance * 0.5,
            STEREO_RIGHT => self.interocular_distance * 0.5,
            _ => 0.0,
        };

        kcam.convergence_distance = self.convergence_distance;
        if self.use_pole_merge {
            kcam.pole_merge_angle_from = self.pole_merge_angle_from;
            kcam.pole_merge_angle_to = self.pole_merge_angle_to;
        } else {
            kcam.pole_merge_angle_from = -1.0;
            kcam.pole_merge_angle_to = -1.0;
        }

        /* sensor size */
        kcam.sensorwidth = self.sensorwidth;
        kcam.sensorheight = self.sensorheight;

        /* render size */
        kcam.width = self.width as f32;
        kcam.height = self.height as f32;

        /* store differentials */
        kcam.dx = make_float4_3(self.dx, 1.0);
        kcam.dy = make_float4_3(self.dy, 1.0);

        /* Compensation for progressive rendering, so we use the same texture cache tiles
         * as for the full render resolution rather. */
        kcam.differential_scale = 0.5
            * (self.width as f32 / self.full_width as f32 + self.height as f32 / self.full_height as f32);

        /* clipping */
        kcam.nearclip = nearclip;
        kcam.cliplength = if farclip == FLT_MAX { FLT_MAX } else { farclip - nearclip };

        /* Rolling shutter effect */
        kcam.rolling_shutter_type = self.rolling_shutter_type;
        kcam.rolling_shutter_duration = self.rolling_shutter_duration;

        /* Set further update flags */
        self.clear_modified();
        self.need_device_update = true;
        self.need_flags_update = true;
        self.previous_need_motion = Some(need_motion);
    }

    pub fn update_interactive_motion(&mut self) {
        if !self.motion.is_empty() {
            let mut motion = self.motion.clone();
            motion[0] = self.matrix;

            /* Trigger another update if there was motion compared to previous frame, so that last viewport
             * camera movement does not stick around. */
            self.set_motion(motion);
        }

        self.set_fov_pre(self.fov);
        self.set_border_pre_left(self.border.left);
        self.set_border_pre_bottom(self.border.bottom);
        let viewplane = BoundBox2D::from(self.viewplane);
        if BoundBox2D::from(self.viewplane_pre) != viewplane {
            self.viewplane_pre = viewplane.into();
            self.tag_modified();
        }
    }

    pub fn device_update(
        &mut self,
        need_motion: MotionType,
        dscene: &mut DeviceScene,
        lookup_tables: &mut LookupTables,
    ) -> Result<(), SceneError> {
        if self.camera_type == CAMERA_CUSTOM {
            return Err(SceneError::unsupported("custom cameras (OSL)"));
        }

        self.update(need_motion);

        if !self.need_device_update {
            return Ok(());
        }

        lookup_tables.remove_table(&mut self.shutter_table_offset);
        if self.kernel_camera.shuttertime != -1.0 {
            let mut shutter_table = Vec::new();
            util_cdf_inverted(
                SHUTTER_TABLE_SIZE as i32,
                0.0,
                1.0,
                |x| shutter_curve_eval(x, &self.shutter_curve),
                false,
                &mut shutter_table,
            );
            self.shutter_table_offset = lookup_tables.add_table(dscene, &shutter_table);
            self.kernel_camera.shutter_table_offset = self.shutter_table_offset as i32;
        }

        dscene.data.cam = self.kernel_camera;

        if self.kernel_camera_motion.is_empty() {
            dscene.camera_motion.free();
        } else {
            dscene.camera_motion.alloc(self.kernel_camera_motion.len()).copy_from_slice(&self.kernel_camera_motion);
            dscene.camera_motion.copy_to_device();
        }
        Ok(())
    }

    /// `volume_bounds`: the bounds of all objects with volumes.
    pub fn device_update_volume(&mut self, volume_bounds: impl Iterator<Item = BoundBox>, dscene: &mut DeviceScene) {
        if !self.need_device_update && !self.need_flags_update {
            return;
        }

        self.kernel_camera.is_inside_volume = 0;

        if dscene.data.integrator.use_volumes != 0 {
            let viewplane_boundbox = self.viewplane_bounds_get();
            for bounds in volume_bounds {
                if viewplane_boundbox.intersects(&bounds) {
                    /* TODO(sergey): Consider adding more grained check. */
                    self.kernel_camera.is_inside_volume = 1;
                    break;
                }
            }
        }

        dscene.data.cam.is_inside_volume = self.kernel_camera.is_inside_volume;

        self.need_device_update = false;
        self.need_flags_update = false;
    }

    fn transform_full_raster_to_world(&self, raster_x: f32, raster_y: f32) -> Float3 {
        if self.camera_type == CAMERA_PERSPECTIVE {
            let D = transform_perspective(&self.full_rastertocamera, make_float3(raster_x, raster_y, 0.0));
            let Pclip = normalize(D);
            /* TODO(sergey): Aperture support? */
            let mut P = transform_point(&self.cameratoworld, zero_float3());
            let D = normalize(transform_direction(&self.cameratoworld, D));
            /* TODO(sergey): Clipping is conditional in kernel, and hence it could
             * be mistakes in here, currently leading to wrong camera-in-volume
             * detection.
             */
            P += self.nearclip * D / Pclip.z;
            P
        } else {
            debug_assert!(self.camera_type == CAMERA_ORTHOGRAPHIC, "unsupported camera type");
            /* TODO(sergey): Aperture support? */
            let P = transform_perspective(&self.full_rastertocamera, make_float3(raster_x, raster_y, 0.0));
            transform_point(&self.cameratoworld, P)
        }
    }

    pub fn viewplane_bounds_get(&self) -> BoundBox {
        /* TODO(sergey): This is all rather stupid, but is there a way to perform
         * checks we need in a more clear and smart fashion? */
        let mut bounds = BoundBox::empty();

        let max_aperture_size =
            if self.aperture_ratio < 1.0 { self.aperturesize / self.aperture_ratio } else { self.aperturesize };

        if self.camera_type == CAMERA_PANORAMA || self.camera_type == CAMERA_CUSTOM {
            let extend = max_aperture_size + self.nearclip;
            let c = &self.cameratoworld;
            if !self.use_spherical_stereo {
                bounds.grow_border(make_float3(c.x.w, c.y.w, c.z.w), extend);
            } else {
                let half_eye_distance = self.interocular_distance * 0.5;

                bounds.grow_border(make_float3(c.x.w + half_eye_distance, c.y.w, c.z.w), extend);
                /* The first `z` is one of the original. */
                bounds.grow_border(make_float3(c.z.w, c.y.w + half_eye_distance, c.z.w), extend);
                bounds.grow_border(make_float3(c.x.w - half_eye_distance, c.y.w, c.z.w), extend);
                bounds.grow_border(make_float3(c.x.w, c.y.w - half_eye_distance, c.z.w), extend);
            }
        } else {
            /* max_aperture_size = Max horizontal distance a ray travels from aperture edge to focus point.
             * Scale that value based on the ratio between focaldistance and nearclip to figure out the
             * horizontal distance the DOF ray will travel before reaching the nearclip plane, where it
             * will start rendering from.
             * In some cases (focus distance is close to camera, and nearclip plane is far from camera),
             * this scaled value is larger than nearclip, in which case we add it to `extend` to extend the
             * bounding box to account for these rays. */
            let scaled_horz_dof_ray = if max_aperture_size > 0.0 {
                max_aperture_size * (self.nearclip / self.focaldistance)
            } else {
                0.0
            };
            let extend = max_aperture_size + max(self.nearclip, scaled_horz_dof_ray);

            let (width, height) = (self.full_width as f32, self.full_height as f32);
            bounds.grow_border(self.transform_full_raster_to_world(0.0, 0.0), extend);
            bounds.grow_border(self.transform_full_raster_to_world(0.0, height), extend);
            bounds.grow_border(self.transform_full_raster_to_world(width, height), extend);
            bounds.grow_border(self.transform_full_raster_to_world(width, 0.0), extend);
            if self.camera_type == CAMERA_PERSPECTIVE {
                /* Center point has the most distance in local Z axis,
                 * use it to construct bounding box/
                 */
                bounds.grow_border(self.transform_full_raster_to_world(0.5 * width, 0.5 * height), extend);
            }
        }
        bounds
    }

    /// Calculates the width of a pixel at point in world space.
    pub fn world_to_raster_size(&self, P: Float3) -> f32 {
        let (width, height) = (self.full_width as f32, self.full_height as f32);
        let mut res = 1.0;

        if self.camera_type == CAMERA_ORTHOGRAPHIC {
            res = min(len(self.full_dx), len(self.full_dy));

            if self.offscreen_dicing_scale > 1.0 {
                let p = transform_point(&self.worldtocamera, P);
                let v1 = transform_perspective(&self.full_rastertocamera, make_float3(width, height, 0.0));
                let v2 = transform_perspective(&self.full_rastertocamera, zero_float3());

                /* Create point clamped to frustum */
                let c =
                    make_float3(max(v2.x, min(v1.x, p.x)), max(v2.y, min(v1.y, p.y)), max(0.0, p.z));

                /* Check right side */
                let mut f_dist = len(p - c) / sqrtf((v1.x * v1.x + v1.y * v1.y) * 0.5);
                if f_dist < 0.0 {
                    /* Check left side */
                    f_dist = len(p - c) / sqrtf((v2.x * v2.x + v2.y * v2.y) * 0.5);
                }
                if f_dist > 0.0 {
                    res += res * f_dist * (self.offscreen_dicing_scale - 1.0);
                }
            }
        } else if self.camera_type == CAMERA_PERSPECTIVE {
            /* Calculate as if point is directly ahead of the camera. */
            let raster = make_float3(0.5 * width, 0.5 * height, 0.0);
            let Pcamera = transform_perspective(&self.full_rastertocamera, raster);

            /* dDdx */
            let Ddiff = transform_direction(&self.cameratoworld, Pcamera);
            let dx = if len_squared(self.full_dx) < len_squared(self.full_dy) { self.full_dx } else { self.full_dy };
            let dDdx = normalize(Ddiff + dx) - normalize(Ddiff);

            /* dPdx */
            let dist = len(transform_point(&self.worldtocamera, P));
            let D = normalize(Ddiff);
            res = len(dist * dDdx - dot(dist * dDdx, D) * D);

            /* Decent approx distance to frustum
             * (doesn't handle corners correctly, but not that big of a deal) */
            let mut f_dist = 0.0;

            if self.offscreen_dicing_scale > 1.0 {
                let p = transform_point(&self.worldtocamera, P);

                /* Distance from the four planes */
                let r = dot(p, self.frustum_right_normal);
                let t = dot(p, self.frustum_top_normal);
                let l = dot(p, self.frustum_left_normal);
                let b = dot(p, self.frustum_bottom_normal);

                if r <= 0.0 && l <= 0.0 && t <= 0.0 && b <= 0.0 {
                    /* Point is inside frustum */
                    f_dist = 0.0;
                } else if r > 0.0 && l > 0.0 && t > 0.0 && b > 0.0 {
                    /* Point is behind frustum */
                    f_dist = len(p);
                } else {
                    /* Point may be behind or off to the side, need to check */
                    let right = self.frustum_right_normal;
                    let left = self.frustum_left_normal;
                    let top = self.frustum_top_normal;
                    let bottom = self.frustum_bottom_normal;
                    let sides = [
                        (r, make_float3(-right.z, 0.0, right.x)),
                        (l, make_float3(left.z, 0.0, -left.x)),
                        (t, make_float3(0.0, -top.z, top.y)),
                        (b, make_float3(0.0, bottom.z, -bottom.y)),
                    ];

                    let mut test_o = false;

                    for (d, a) in sides {
                        /* Test if we should check this side at all */
                        if d > 0.0 {
                            if dot(p, a) >= 0.0 {
                                /* We are in front of the back edge of this side of the frustum */
                                f_dist = max(f_dist, d);
                            } else {
                                /* Possibly far enough behind the frustum to use distance to origin instead of edge
                                 */
                                test_o = true;
                            }
                        }
                    }

                    if test_o {
                        f_dist = if f_dist > 0.0 { min(f_dist, len(p)) } else { len(p) };
                    }
                }

                if f_dist > 0.0 {
                    res += len(dDdx - dot(dDdx, D) * D) * f_dist * (self.offscreen_dicing_scale - 1.0);
                }
            }
        } else if self.camera_type == CAMERA_PANORAMA {
            let D = transform_point(&self.worldtocamera, P);
            let dist = len(D);

            let mut ray = Ray::zeroed();

            /* Distortion can become so great that the results become meaningless, there
             * may be a better way to do this, but calculating differentials from the
             * point directly ahead seems to produce good enough results. */
            camera_sample_panorama(
                &self.kernel_camera,
                &self.kernel_camera_motion,
                0.5 * make_float2(width, height),
                zero_float2(),
                &mut ray,
            );

            /* TODO: would it help to use more accurate differentials here? */
            return differential_transfer_compact(ray.dP, ray.D, ray.dD, dist);
        }

        res
    }

    pub fn use_motion(&self) -> bool {
        self.motion.len() > 1
    }

    pub fn set_screen_size(&mut self, width: i32, height: i32) -> bool {
        if width != self.width || height != self.height {
            self.width = width;
            self.height = height;
            self.tag_modified();
            return true;
        }
        false
    }

    pub fn motion_time(&self, step: usize) -> f32 {
        if self.use_motion() { 2.0 * step as f32 / (self.motion.len() - 1) as f32 - 1.0 } else { 0.0 }
    }

    pub fn motion_step(&self, time: f32) -> Option<usize> {
        if !self.use_motion() {
            return None;
        }
        (0..self.motion.len()).find(|step| time == self.motion_time(*step))
    }
}
