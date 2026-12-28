/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/light.h` and `scene/light.cpp`: lights, how they are chosen, and the importance map of the background.
//!
//! What the original asks a light for with virtual functions is here with [`GeometryNode`], which knows the kind.

use render_kernel::bake::bake::kernel_background_evaluate;
use render_kernel::types::*;
use render_math::*;

use super::geometry::{Geometry, GeometryId, GeometryManager, GeometryNode};
use super::light_tree::*;
use super::node_list::NodeId;
use super::object::Object;
use super::scene::{Scene, SceneError};
use super::shader::{Shader, ShaderManager};
use super::shader_graph::ShaderGraph;
use super::shader_nodes::{EnvironmentTextureNode, SkyTextureNode, TextureCoordinateNode};
use crate::graph::{node_define, node_enum};
use crate::scene::attribute::GeometryType;
use crate::util::task::{parallel_for_rows, parallel_map};

node_enum! {
    static LIGHT_TYPE_ENUM:
        "point" => LIGHT_POINT,
        "sun" => LIGHT_SUN,
        "background" => LIGHT_BACKGROUND,
        "area" => LIGHT_AREA,
        "spot" => LIGHT_SPOT,
}

node_define! {
    /// What all lights have in common.
    pub struct Light: "light" {
        BASE(geometry: Geometry);

        SOCKET_ENUM(light_type: LightType, "Type", LIGHT_TYPE_ENUM, LIGHT_POINT);

        SOCKET_COLOR(strength, "Strength", one_float3());

        SOCKET_BOOLEAN(cast_shadow, "Cast Shadow", true);
        SOCKET_BOOLEAN(use_mis, "Use Mis", false);
        SOCKET_BOOLEAN(use_caustics, "Shadow Caustics", false);

        SOCKET_INT(max_bounces, "Max Bounces", 1024);

        SOCKET_BOOLEAN(is_enabled, "Is Enabled", true);

        /// Normalize power by the surface area of the light.
        SOCKET_BOOLEAN(normalize, "Normalize", true);
    }
}

node_define! {
    pub struct PointLight: "pointlight" {
        BASE(light: Light);

        SOCKET_FLOAT(radius, "Radius", 0.0);
        SOCKET_BOOLEAN(is_sphere, "Is Sphere", true);
    }
}

node_define! {
    pub struct SpotLight: "spotlight" {
        BASE(point: PointLight);

        SOCKET_FLOAT(angle, "Angle", M_PI_4_F);
        SOCKET_FLOAT(smooth, "Smooth", 0.0);
    }
}

node_define! {
    pub struct AreaLight: "arealight" {
        BASE(light: Light);

        SOCKET_FLOAT(sizeu, "Size U", 1.0);
        SOCKET_FLOAT(sizev, "Size V", 1.0);
        SOCKET_BOOLEAN(ellipse, "Ellipse", false);
        SOCKET_FLOAT(spread, "Spread", M_PI_F);
        SOCKET_BOOLEAN(is_portal, "Is Portal", false);
    }
}

node_define! {
    pub struct SunLight: "sunlight" {
        BASE(light: Light);

        SOCKET_FLOAT(angle, "Angle", 0.0);
    }
}

node_define! {
    pub struct BackgroundLight: "backgroundlight" {
        BASE(light: Light);

        SOCKET_INT(map_resolution, "Map Resolution", 0);
        SOCKET_FLOAT(average_radiance, "Average Radiance", 0.0);
    }
}

fn new_light(node_type: &'static crate::graph::NodeType, geometry_type: GeometryType, light_type: LightType) -> Light {
    Light { geometry: Geometry::new(geometry_type, node_type), light_type, ..Default::default() }
}

/* In place of the constructors of the original: `Default` does not know the kind of light. */
impl PointLight {
    pub fn new() -> Self {
        let light = new_light(Self::get_node_type(), GeometryType::POINT_LIGHT, LIGHT_POINT);
        PointLight { light, ..Default::default() }
    }
}
impl SpotLight {
    pub fn new() -> Self {
        let light = new_light(Self::get_node_type(), GeometryType::SPOT_LIGHT, LIGHT_SPOT);
        SpotLight { point: PointLight { light, ..Default::default() }, ..Default::default() }
    }
}
impl AreaLight {
    pub fn new() -> Self {
        let light = new_light(Self::get_node_type(), GeometryType::AREA_LIGHT, LIGHT_AREA);
        AreaLight { light, ..Default::default() }
    }
}
impl SunLight {
    pub fn new() -> Self {
        let light = new_light(Self::get_node_type(), GeometryType::SUN_LIGHT, LIGHT_SUN);
        SunLight { light, ..Default::default() }
    }
}
impl BackgroundLight {
    pub fn new() -> Self {
        let light = new_light(Self::get_node_type(), GeometryType::BACKGROUND_LIGHT, LIGHT_BACKGROUND);
        BackgroundLight { light, ..Default::default() }
    }
}

impl Light {
    pub fn get_shader(&self) -> Option<NodeId<Shader>> {
        self.geometry.used_shaders.first().copied()
    }

    pub fn is_point_light(&self) -> bool {
        self.light_type == LIGHT_POINT
    }

    pub fn is_spot_light(&self) -> bool {
        self.light_type == LIGHT_SPOT
    }

    pub fn is_area_light(&self) -> bool {
        self.light_type == LIGHT_AREA
    }

    pub fn is_sun_light(&self) -> bool {
        self.light_type == LIGHT_SUN
    }

    pub fn is_background_light(&self) -> bool {
        self.light_type == LIGHT_BACKGROUND
    }

    pub fn is_distant_light(&self) -> bool {
        self.light_type == LIGHT_BACKGROUND || self.light_type == LIGHT_SUN
    }

    /// `Light::copy_to_kernel(klight, scene, object, shader_flags)`
    fn copy_to_kernel(
        &self,
        klight: &mut KernelLight,
        scene: &Scene,
        object: &Object,
        object_id: usize,
        shader_flags: u32,
    ) {
        klight.type_ = self.light_type;

        let shader = &scene.shaders[self.get_shader().unwrap_or(scene.default_light)];
        let mut shader_id = ShaderManager::get_shader_id(shader, false);

        if !self.cast_shadow {
            shader_id &= !(SHADER_CAST_SHADOW as u32);
        }

        shader_id |= light_object_visibility_flags(object);

        klight.shader_id = (shader_id | shader_flags) as i32;
        klight.object_id = object_id as i32;
        klight.max_bounces = self.max_bounces as f32;
        copy_v3_v3(&mut klight.strength, self.strength);
        klight.use_caustics = self.use_caustics as i32;
    }
}

impl PointLight {
    fn copy_to_kernel(
        &self,
        klight: &mut KernelLight,
        scene: &Scene,
        object: &Object,
        object_id: usize,
        area: f32,
    ) {
        let light = &self.light;
        let invarea = if light.normalize { 1.0 / area } else { 1.0 };

        /* Convert radiant flux to radiance or radiant intensity. */
        let eval_fac = invarea * M_1_PI_F;

        let mut shader_flags = 0;
        if light.use_mis && self.radius > 0.0 {
            shader_flags |= SHADER_USE_MIS;
        }

        klight.co = transform_get_translation(&object.tfm).into();
        let spot = klight.spot_mut();
        spot.radius = self.radius;
        spot.eval_fac = eval_fac;
        spot.is_sphere = (self.is_sphere && self.radius != 0.0) as i32;

        light.copy_to_kernel(klight, scene, object, object_id, shader_flags as u32);
    }
}

/// What the kinds of lights do differently.
impl GeometryNode {
    /// `Light::area`
    pub fn light_area(&self, tfm: &Transform) -> f32 {
        let point_area = |radius: f32| {
            /* Sphere area. */
            let area = 4.0 * M_PI_F * sqr(radius);
            if area == 0.0 { 4.0 } else { area }
        };
        match self {
            GeometryNode::Mesh(_) => panic!("a mesh is no light"),
            GeometryNode::PointLight(light) => point_area(light.radius),
            GeometryNode::SpotLight(light) => point_area(light.point.radius),
            GeometryNode::AreaLight(light) => {
                let axisu = transform_get_column(tfm, 0);
                let axisv = transform_get_column(tfm, 1);

                /* Rectangle area. */
                let area = len(axisu * light.sizeu) * len(axisv * light.sizev);
                if light.ellipse { area * M_PI_4_F } else { area }
            }
            /* Sun disk area. */
            GeometryNode::SunLight(light) => {
                if light.angle > 0.0 { M_PI_F * sqr(sinf(light.angle * 0.5)) } else { 1.0 }
            }
            GeometryNode::BackgroundLight(_) => 1.0,
        }
    }

    pub fn is_portal_light(&self) -> bool {
        matches!(self, GeometryNode::AreaLight(light) if light.is_portal)
    }

    /// `Light::is_traceable`
    pub fn is_traceable_light(&self) -> bool {
        match self {
            GeometryNode::PointLight(light) => light.radius > 0.0,
            GeometryNode::SpotLight(light) => light.point.radius > 0.0,
            GeometryNode::AreaLight(light) => light.sizeu * light.sizev > 0.0,
            _ => false,
        }
    }

    /// Check whether the light has contribution the scene.
    fn has_contribution(&self, scene: &Scene, object: &Object) -> bool {
        let light = self.as_light().expect("called for lights");
        if light.strength == zero_float3() {
            return false;
        }
        if self.is_portal_light() {
            return false;
        }
        if light.is_background_light() {
            /* Will be determined after finishing processing all the lights. */
            return true;
        }
        if let GeometryNode::AreaLight(light) = self {
            if (light.sizeu * light.sizev == 0.0)
                || is_zero(transform_get_column(&object.tfm, 0))
                || is_zero(transform_get_column(&object.tfm, 1))
            {
                /* Area light with a size of zero does not contribute to the scene. */
                return false;
            }
        }

        let effective_shader = &scene.shaders[light.get_shader().unwrap_or(scene.default_light)];
        !is_zero(effective_shader.emission_estimate)
    }

    /// `Light::copy_to_kernel(klight, scene, object)`
    fn light_to_kernel(&self, scene: &Scene, object: &Object, object_id: usize) -> KernelLight {
        let mut klight = KernelLight::default();
        let tfm = &object.tfm;
        match self {
            GeometryNode::Mesh(_) => panic!("a mesh is no light"),
            GeometryNode::PointLight(light) => {
                light.copy_to_kernel(&mut klight, scene, object, object_id, self.light_area(tfm));
            }
            GeometryNode::SpotLight(light) => {
                let cos_half_spot_angle = cosf(light.angle * 0.5);
                let spot_smooth = 1.0 / ((1.0 - cos_half_spot_angle) * light.smooth);
                let tan_half_spot_angle = tanf(light.angle * 0.5);

                let dir = -transform_get_column(tfm, 2);
                let len_w_sq = len_squared(dir);
                let len_u_sq = len_squared(transform_get_column(tfm, 0));
                let len_v_sq = len_squared(transform_get_column(tfm, 1));
                let tan_sq = sqr(tan_half_spot_angle);

                let spot = klight.spot_mut();
                spot.dir = safe_normalize(dir).into();
                spot.cos_half_spot_angle = cos_half_spot_angle;
                spot.half_cot_half_spot_angle = 0.5 / tan_half_spot_angle;
                spot.spot_smooth = spot_smooth;
                /* Choose the angle which spans a larger cone. */
                spot.cos_half_larger_spread = inversesqrtf(1.0 + tan_sq * fmaxf(len_u_sq, len_v_sq) / len_w_sq);
                /* radius / sin(half_angle_small) */
                spot.ray_segment_dp =
                    light.point.radius * sqrtf(1.0 + len_w_sq / (tan_sq * fminf(len_u_sq, len_v_sq)));
                light.point.copy_to_kernel(&mut klight, scene, object, object_id, self.light_area(tfm));
            }
            GeometryNode::AreaLight(light) => {
                let extentu = transform_get_column(tfm, 0) * light.sizeu;
                let extentv = transform_get_column(tfm, 1) * light.sizev;

                let (mut len_u, mut len_v) = (0.0, 0.0);
                let axis_u = normalize_len(extentu, &mut len_u);
                let axis_v = normalize_len(extentv, &mut len_v);
                let area_ = self.light_area(tfm);
                let mut invarea =
                    if (light.light.normalize || light.is_portal) && area_ != 0.0 { 1.0 / area_ } else { 1.0 };

                if light.ellipse {
                    /* Negative inverse area indicates ellipse. */
                    invarea = -invarea;
                }

                klight.co = transform_get_translation(tfm).into();
                let area = klight.area_mut();
                area.axis_u = axis_u.into();
                area.len_u = len_u;
                area.axis_v = axis_v.into();
                area.len_v = len_v;
                area.invarea = invarea;
                area.dir = safe_normalize(-transform_get_column(tfm, 2)).into();
                klight.object_id = object_id as i32;

                if light.is_portal {
                    return klight;
                }

                let half_spread = 0.5 * fmaxf(light.spread, 0.0);
                let tan_half_spread = if light.spread == M_PI_F { FLT_MAX } else { tanf(half_spread) };
                /* Normalization computed using:
                 * integrate cos(x) * (1 - tan(x) / tan(a)) * sin(x) from x = 0 to a, a being half_spread.
                 * Divided by tan_half_spread to simplify the attenuation computation in `area.h`. */
                /* Using third-order Taylor expansion at small angles for better accuracy. */
                let normalize_spread = if half_spread > 0.0 {
                    if half_spread > 0.05 {
                        1.0 / (tan_half_spread - half_spread)
                    } else {
                        3.0 / powf(half_spread, 3.0)
                    }
                } else {
                    FLT_MAX
                };

                let mut shader_flags = 0;
                if light.light.use_mis && area_ != 0.0 && light.spread > 0.0 {
                    shader_flags |= SHADER_USE_MIS;
                }

                let area = klight.area_mut();
                area.tan_half_spread = tan_half_spread;
                area.normalize_spread = normalize_spread;

                light.light.copy_to_kernel(&mut klight, scene, object, object_id, shader_flags as u32);
            }
            GeometryNode::SunLight(light) => {
                let mut shader_flags = 0;
                let half_angle = light.angle / 2.0;
                if light.light.use_mis && half_angle > 0.0 {
                    shader_flags |= SHADER_USE_MIS;
                }

                let one_minus_cosangle = 2.0 * sqr(sinf(0.5 * half_angle));
                let pdf = if half_angle > 0.0 { M_1_2PI_F / one_minus_cosangle } else { 1.0 };

                klight.co = safe_normalize(-transform_get_column(tfm, 2)).into();
                let sun = klight.sun_mut();
                sun.angle = half_angle;
                sun.one_minus_cosangle = one_minus_cosangle;
                sun.pdf = pdf;
                sun.eval_fac = if light.light.normalize { 1.0 / self.light_area(tfm) } else { 1.0 };
                sun.half_inv_sin_half_angle = if half_angle == 0.0 { 0.0 } else { 0.5 / sinf(0.5 * half_angle) };

                light.light.copy_to_kernel(&mut klight, scene, object, object_id, shader_flags as u32);
            }
            GeometryNode::BackgroundLight(light) => {
                let visibility = scene.background.visibility;

                let mut shader_flags = SHADER_USE_MIS;
                for (visible, flag) in [
                    (PATH_RAY_VISIBILITY_DIFFUSE, SHADER_EXCLUDE_DIFFUSE),
                    (PATH_RAY_VISIBILITY_GLOSSY, SHADER_EXCLUDE_GLOSSY),
                    (PATH_RAY_VISIBILITY_TRANSMIT, SHADER_EXCLUDE_TRANSMIT),
                    (PATH_RAY_VISIBILITY_VOLUME_SCATTER, SHADER_EXCLUDE_SCATTER),
                ] {
                    if visibility & visible == 0 {
                        shader_flags |= flag;
                    }
                }
                light.light.copy_to_kernel(&mut klight, scene, object, object_id, shader_flags as u32);
            }
        }
        klight
    }
}

fn light_object_visibility_flags(object: &Object) -> u32 {
    let mut visibility_flag = 0;
    for (visible, flag) in [
        (PATH_RAY_VISIBILITY_CAMERA, SHADER_EXCLUDE_CAMERA),
        (PATH_RAY_VISIBILITY_DIFFUSE, SHADER_EXCLUDE_DIFFUSE),
        (PATH_RAY_VISIBILITY_GLOSSY, SHADER_EXCLUDE_GLOSSY),
        (PATH_RAY_VISIBILITY_TRANSMIT, SHADER_EXCLUDE_TRANSMIT),
        (PATH_RAY_VISIBILITY_VOLUME_SCATTER, SHADER_EXCLUDE_SCATTER),
    ] {
        if object.visibility & visible == 0 {
            visibility_flag |= flag;
        }
    }
    if !object.is_shadow_catcher {
        visibility_flag |= SHADER_EXCLUDE_SHADOW_CATCHER;
    }
    visibility_flag as u32
}

/// A file that tells how much light a lamp sends in which direction.
#[derive(Clone, Debug, Default)]
struct IESSlot {
    ies: IesFile,
    hash: u32,
    users: i32,
}

/// Light Manager
#[derive(Clone, Debug)]
pub struct LightManager {
    /// Need to update background (including multiple importance map)
    pub need_update_background: bool,
    ies_slots: Vec<IESSlot>,
    last_background_enabled: bool,
    last_background_resolution: i32,
    update_flags: u32,
    /// Files that could not be read. The caller empties it.
    pub warnings: Vec<String>,
}

impl Default for LightManager {
    fn default() -> Self {
        LightManager {
            need_update_background: true,
            ies_slots: Vec::new(),
            last_background_enabled: false,
            last_background_resolution: 0,
            update_flags: Self::UPDATE_ALL,
            warnings: Vec::new(),
        }
    }
}

/// The lights of the scene: number of the object, object and light, in the order of the objects.
fn lights(scene: &Scene) -> impl Iterator<Item = (usize, &Object, &GeometryNode)> + '_ {
    scene
        .objects
        .iter()
        .enumerate()
        .map(|(i, object)| (i, object, &scene.geometry[object.geometry_id()]))
        .filter(|(_, _, geometry)| geometry.is_light())
}

fn is_enabled(light: &GeometryNode) -> bool {
    light.as_light().is_some_and(|light| light.is_enabled)
}

impl LightManager {
    pub const MESH_NEED_REBUILD: u32 = 1 << 0;
    pub const EMISSIVE_MESH_MODIFIED: u32 = 1 << 1;
    pub const LIGHT_MODIFIED: u32 = 1 << 2;
    pub const LIGHT_ADDED: u32 = 1 << 3;
    pub const LIGHT_REMOVED: u32 = 1 << 4;
    pub const OBJECT_MANAGER: u32 = 1 << 5;
    pub const SHADER_COMPILED: u32 = 1 << 6;
    pub const SHADER_MODIFIED: u32 = 1 << 7;
    /// tag everything in the manager for an update
    pub const UPDATE_ALL: u32 = !0;
    pub const UPDATE_NONE: u32 = 0;

    /// Check whether there is a background light.
    pub fn has_background_light(scene: &Scene) -> bool {
        lights(scene).any(|(_, _, light)| matches!(light, GeometryNode::BackgroundLight(_)) && is_enabled(light))
    }

    /// Optimization: disable light which is either unsupported or
    /// which doesn't contribute to the scene or which is only used for MIS
    /// and scene doesn't need MIS.
    fn test_enabled_lights(scene: &mut Scene) {
        /* Make all lights enabled by default, and perform some preliminary checks
         * needed for finer-tuning of settings (for example, check whether we've
         * got portals or not).
         */
        let has_portal = lights(scene).any(|(_, _, light)| light.is_portal_light());
        let contributions: Vec<(GeometryId, bool)> = lights(scene)
            .map(|(_, object, light)| (object.geometry_id(), light.has_contribution(scene, object)))
            .collect();

        let mut background_enabled = false;
        let mut background_resolution = 0;

        /* Ignore background light if:
         * - If unsupported on a device
         * - If we don't need it (no HDRs etc.)
         */
        let spatial_varying = scene.shaders[scene.background_shader()].has_surface_spatial_varying;
        for (id, enabled) in contributions {
            match &mut scene.geometry[id] {
                GeometryNode::BackgroundLight(light) => {
                    light.light.is_enabled = has_portal || (light.light.use_mis && spatial_varying);
                    if light.light.is_enabled {
                        background_enabled = true;
                        background_resolution = light.map_resolution;
                    }
                }
                geometry => geometry.as_light_mut().expect("a light").is_enabled = enabled,
            }
        }

        let manager = &mut scene.light_manager;
        /* The background holds the weight of the portals. (The original forgets it when there is no light of the background.) */
        manager.need_update_background |= (scene.dscene.data.background.portal_weight > 0.0) != has_portal;
        if manager.last_background_enabled != background_enabled
            || manager.last_background_resolution != background_resolution
        {
            manager.last_background_enabled = background_enabled;
            manager.last_background_resolution = background_resolution;
            manager.need_update_background = true;
        }
    }

    fn device_update_distribution(scene: &mut Scene) -> Result<(), SceneError> {
        if scene.dscene.data.integrator.use_light_tree != 0 {
            scene.dscene.light_distribution.free();
            return Ok(());
        }

        /* Update CDF over lights. */
        let num_lights = scene.dscene.data.integrator.num_lights as usize;
        let mut distribution = Vec::new();
        let mut totarea = 0.0f32;

        /* Triangles. */
        for (object_id, object) in scene.objects.iter().enumerate() {
            let geometry = &scene.geometry[object.geometry_id()];
            let Some(mesh) = geometry.as_mesh().filter(|_| object.usable_as_light(geometry, &scene.shaders)) else {
                continue;
            };
            /* Sum area. */
            let visibility_flag = light_object_visibility_flags(object);
            let mesh_positions = mesh.get_position();
            for i in 0..mesh.num_triangles() {
                let shader = &scene.shaders[*mesh.triangle_shader(i).unwrap_or(&scene.default_surface)];
                if shader.emission_sampling == EMISSION_SAMPLING_NONE {
                    continue;
                }
                distribution.push(KernelLightDistribution {
                    totarea,
                    prim: (i + mesh.geometry.prim_offset) as i32,
                    visibility_flag: visibility_flag as i32,
                    object_id: object_id as i32,
                });

                let p = mesh.get_triangle(i).map(|v| Float3::from(mesh_positions[v as usize]));
                /* `Mesh::Triangle::valid` */
                if !p.iter().all(|p| isfinite_safe(*p)) {
                    continue;
                }
                let [p1, p2, p3] =
                    if mesh.geometry.transform_applied { p } else { p.map(|p| transform_point(&object.tfm, p)) };

                totarea += triangle_area(p1, p2, p3);
            }
        }

        if distribution.len() > i32::MAX as usize - 1 - num_lights {
            return Err(SceneError::new(
                "Number of emissive triangles exceeds the limit, consider using Light Tree or disabling \
                 Emission Sampling on some emissive materials",
            ));
        }

        let trianglearea = totarea;

        /* Lights. */
        if num_lights > 0 {
            let lightarea = if totarea > 0.0 { totarea / num_lights as f32 } else { 1.0 };
            let enabled = lights(scene).filter(|(_, _, light)| is_enabled(light));
            for (light_index, (object_id, _, _)) in enabled.enumerate() {
                distribution.push(KernelLightDistribution {
                    totarea,
                    prim: !(light_index as i32),
                    visibility_flag: 0,
                    object_id: object_id as i32,
                });
                totarea += lightarea;
            }
        }

        /* Distribution size. */
        let num_distribution = distribution.len();

        /* normalize cumulative distribution functions */
        distribution.push(KernelLightDistribution { totarea, prim: 0, visibility_flag: 0, object_id: OBJECT_NONE });

        if totarea > 0.0 {
            for entry in &mut distribution[..num_distribution] {
                entry.totarea /= totarea;
            }
            distribution[num_distribution].totarea = 1.0;
        }
        scene.dscene.light_distribution.steal_data(distribution);
        scene.dscene.light_distribution.tag_modified();

        /* Update integrator state. */
        let kintegrator = &mut scene.dscene.data.integrator;
        kintegrator.num_distribution = num_distribution as i32;
        kintegrator.use_direct_light = (totarea > 0.0) as i32;

        /* Precompute pdfs for distribution sampling.
         * Sample one, with 0.5 probability of light or triangle. */
        kintegrator.distribution_pdf_triangles = 0.0;
        kintegrator.distribution_pdf_lights = 0.0;

        if trianglearea > 0.0 {
            kintegrator.distribution_pdf_triangles = 1.0 / trianglearea;
            if num_lights != 0 {
                kintegrator.distribution_pdf_triangles *= 0.5;
            }
        }

        if num_lights != 0 {
            kintegrator.distribution_pdf_lights = 1.0 / num_lights as f32;
            if trianglearea > 0.0 {
                kintegrator.distribution_pdf_lights *= 0.5;
            }
        }
        Ok(())
    }

    fn device_update_tree(scene: &mut Scene) {
        if scene.dscene.data.integrator.use_light_tree == 0 {
            /* The roots of a tree that is gone. (Not in the original, where nobody reads them.) */
            scene.dscene.data.light_link_sets = [KernelLightLinkSet::default(); LIGHT_LINK_SET_MAX];
            return;
        }

        /* Update light tree. */
        /* TODO: For now, we'll start with a smaller number of max lights in a node.
         * More benchmarking is needed to determine what number works best. */
        let mut light_tree = LightTree::build(scene, 8);
        let mut root = light_tree.root.take();

        let num_emitters = light_tree.emitters.len();
        let mut flatten = LightTreeFlatten {
            scene,
            tree: &light_tree,
            /* We want to create separate arrays corresponding to triangles and lights,
             * which will be used to index back into the light tree for PDF calculations. */
            light_array: vec![0; scene.objects.len()],
            triangle_array: vec![0; light_tree.num_triangles],
            knodes: vec![KernelLightTreeNode::default(); light_tree.num_nodes],
            kemitters: vec![KernelLightTreeEmitter::default(); num_emitters],
            instances: vec![None; light_tree.subtrees.len()],
            next_node_index: 0,
        };

        /* Test if light linking is used. */
        let mut light_link_sets = [KernelLightLinkSet::default(); LIGHT_LINK_SET_MAX];

        if let Some(root) = &mut root {
            if light_tree.light_link_receiver_used == 1 {
                /* Regular light tree without linking. */
                flatten.flatten(root, &root.measure);
            } else {
                /* Write primitives, and any subtrees for instances. */
                /* Reserve enough size of all instance subtrees, then shrink back to
                 * actual number of nodes used. */
                flatten.emitters_copy_and_flatten(root);
                flatten.knodes.truncate(flatten.next_node_index);

                /* Specialized light trees for linking. */
                for (tree_index, light_link_set) in light_link_sets.iter_mut().enumerate() {
                    let tree_mask = 1u64 << tree_index;
                    if light_tree.light_link_receiver_used & tree_mask != 0 {
                        light_link_set.light_tree_root = flatten.specialize_nodes(root, tree_mask, 0, true).0 as _;
                    }
                }
            }
        }

        let LightTreeFlatten { light_array, triangle_array, knodes, kemitters, .. } = flatten;
        let dscene = &mut scene.dscene;

        /* Update integrator state. */
        dscene.data.integrator.use_direct_light = (num_emitters > 0) as i32;
        dscene.data.light_link_sets = light_link_sets;

        dscene.light_tree_nodes.steal_data(knodes);
        dscene.light_tree_emitters.steal_data(kemitters);
        dscene.light_to_tree.steal_data(light_array);
        dscene.object_lookup_offset.steal_data(light_tree.object_offsets);
        dscene.triangle_to_tree.steal_data(triangle_array);
        dscene.light_tree_nodes.tag_modified();
        dscene.light_tree_emitters.tag_modified();
        dscene.light_to_tree.tag_modified();
        dscene.object_lookup_offset.tag_modified();
        dscene.triangle_to_tree.tag_modified();
    }

    fn device_update_background(scene: &mut Scene) {
        /* find background light */
        let mut background_light = None;
        let mut background_mis = false;
        for (_, object, light) in lights(scene) {
            if let GeometryNode::BackgroundLight(light) = light
                && light.light.is_enabled
            {
                background_light = Some((object.geometry_id(), light.map_resolution));
                background_mis |= light.light.use_mis;
            }
        }

        let num_portals = scene.dscene.data.integrator.num_portals;
        let mut kbackground = scene.dscene.data.background;
        kbackground.portal_weight = if num_portals > 0 { 1.0 } else { 0.0 };
        kbackground.map_weight = if background_mis { 1.0 } else { 0.0 };
        kbackground.sun_weight = 0.0;

        /* no background light found, signal renderer to skip sampling */
        let Some((background_light, map_resolution)) = background_light else {
            kbackground.map_res_x = 0;
            kbackground.map_res_y = 0;
            kbackground.map_dD = FLT_MAX;
            kbackground.use_mis = (kbackground.portal_weight > 0.0) as i32;
            scene.dscene.data.background = kbackground;
            return;
        };

        let mut environment_res = (0, 0);
        let mut at_least = |x: i32, y: i32| environment_res = (environment_res.0.max(x), environment_res.1.max(y));
        let mut num_suns = 0;
        let mut sun_average_radiance = 0.0;
        let shader = scene.background_shader();
        let graph: &ShaderGraph = scene.shaders[shader].graph();
        for node in graph.nodes() {
            if let Some(env) = node.class.downcast_ref::<EnvironmentTextureNode>()
                && let Some(image) = env.image
                && let Some(handle) = scene.shader_image(shader, image.kernel_id)
            {
                let metadata = handle.metadata(&scene.image_manager);
                at_least(metadata.width as i32, metadata.height as i32);
            }
            if let Some(sky) = node.class.downcast_ref::<SkyTextureNode>()
                && sky.sun_disc
            {
                /* Ensure that the input coordinates aren't transformed before they reach the node.
                 * If that is the case, the logic used for sampling the Sun's location does not work
                 * and we have to fall back to map-based sampling. */
                if let Some(link) = graph.link(graph.input(node.id, "Vector")) {
                    let vec_src = graph.node(link.parent);
                    if vec_src.class.downcast_ref::<TextureCoordinateNode>().is_none()
                        || link != graph.output(link.parent, "Generated")
                    {
                        at_least(4096, 2048);
                        continue;
                    }
                }

                /* Determine Sun direction from lat/long and texture mapping. */
                let latitude = sky.sun_elevation;
                let longitude = sky.sun_rotation + M_PI_2_F;
                let mut sun_direction =
                    make_float3(cosf(latitude) * cosf(longitude), cosf(latitude) * sinf(longitude), sinf(latitude));
                let sky_transform = transform_inverse(sky.tex_mapping.compute_transform());
                sun_direction = transform_direction(&sky_transform, sun_direction);

                /* Pack Sun direction and size. */
                let half_angle = sky.get_sun_size() * 0.5;
                kbackground.sun = make_float4_3(sun_direction, half_angle);

                /* Empirical value */
                kbackground.sun_weight = 4.0;
                sun_average_radiance = sky.get_sun_average_radiance();
                at_least(512, 256);
                num_suns += 1;
            }
        }

        /* If there's more than one Sun, fall back to map sampling instead. */
        kbackground.use_sun_guiding = (num_suns == 1) as i32;
        if kbackground.use_sun_guiding == 0 {
            kbackground.sun_weight = 0.0;
            at_least(4096, 2048);
        }

        /* Enable MIS for background sampling if any strategy is active. */
        kbackground.use_mis =
            ((kbackground.portal_weight + kbackground.map_weight + kbackground.sun_weight) > 0.0) as i32;

        /* get the resolution from the light's size (we stuff it in there) */
        let mut res = (map_resolution, map_resolution / 2);
        /* If the resolution isn't set manually, try to find an environment texture. */
        if res.0 == 0 {
            res = environment_res;
        }
        /* If it's still unknown, just use the default. */
        if res.0 == 0 || res.1 == 0 {
            res = (1024, 512);
        }
        kbackground.map_res_x = res.0;
        kbackground.map_res_y = res.1;

        /* Minimum ray differential for one importance map pixels, using the minimum of both
         * dimensions to account for non-square maps.
         * See #background_light_clamp_dD for motivation. */
        kbackground.map_dD = if kbackground.map_weight > 0.0 && res.0 > 0 && res.1 > 0 {
            min(M_PI_F / res.1 as f32, M_2PI_F / res.0 as f32)
        } else {
            FLT_MAX
        };

        scene.dscene.data.background = kbackground;

        let (res_x, res_y) = (res.0 as usize, res.1 as usize);
        let pixels = shade_background_pixels(scene, res_x, res_y);

        /* build row distributions and column distribution for the infinite area environment light */
        let cdf_width = res_x + 1;
        let mut marg_cdf = vec![zero_float2(); res_y + 1];
        let mut cond_cdf = vec![zero_float2(); cdf_width * res_y];

        /* Create CDF in parallel. */
        let rows_per_task = divide_up(10240, res_x);
        parallel_for_rows(&mut cond_cdf, cdf_width, rows_per_task, |row, cond_cdf| {
            background_cdf(row, res_x, res_y, &pixels, cond_cdf);
        });

        let res_y_f = res_y as f32;
        /* marginal CDFs (column, V direction, sum of rows) */
        marg_cdf[0].x = cond_cdf[res_x].x;
        marg_cdf[0].y = 0.0;

        for i in 1..res_y {
            marg_cdf[i].x = cond_cdf[i * cdf_width + res_x].x;
            marg_cdf[i].y = marg_cdf[i - 1].y + marg_cdf[i - 1].x / res_y_f;
        }

        let cdf_total = marg_cdf[res_y - 1].y + marg_cdf[res_y - 1].x / res_y_f;
        marg_cdf[res_y].x = cdf_total;

        let map_average_radiance = cdf_total * M_PI_2_F;
        let average_radiance = if sun_average_radiance > 0.0 {
            /* The weighting here is just a heuristic that was empirically determined.
             * The Sun's average radiance is much higher than the map's average radiance,
             * but we don't want to weight the background light too much because
             * visibility is not accounted for anyway. */
            0.8 * map_average_radiance + 0.2 * sun_average_radiance
        } else {
            map_average_radiance
        };
        if let GeometryNode::BackgroundLight(light) = &mut scene.geometry[background_light] {
            light.set_average_radiance(average_radiance);
        }

        if cdf_total > 0.0 {
            for entry in &mut marg_cdf[1..res_y] {
                entry.y /= cdf_total;
            }
        }

        marg_cdf[res_y].y = 1.0;

        /* update device */
        let dscene = &mut scene.dscene;
        dscene.light_background_marginal_cdf.steal_data(marg_cdf);
        dscene.light_background_conditional_cdf.steal_data(cond_cdf);
        dscene.light_background_marginal_cdf.tag_modified();
        dscene.light_background_conditional_cdf.tag_modified();
    }

    /// Count lights in the scene.
    fn count_lights(scene: &mut Scene) {
        let (mut num_lights, mut num_portals, mut num_background_lights, mut num_distant_lights) = (0, 0, 0, 0);
        for (_, _, geometry) in lights(scene) {
            if let Some(light) = geometry.as_light().filter(|light| light.is_enabled) {
                num_lights += 1;
                num_distant_lights += light.is_distant_light() as i32;
                num_background_lights += light.is_background_light() as i32;
            }
            num_portals += geometry.is_portal_light() as i32;
        }

        /* Update integrator settings. */
        let kintegrator = &mut scene.dscene.data.integrator;
        kintegrator.num_lights = num_lights;
        kintegrator.num_distant_lights = num_distant_lights;
        kintegrator.num_background_lights = num_background_lights;
        kintegrator.num_portals = num_portals;
        kintegrator.portal_offset = num_lights;
    }

    fn device_update_lights(scene: &mut Scene) {
        let use_light_mis = scene.use_light_mis();
        let kintegrator = &mut scene.dscene.data.integrator;
        kintegrator.use_light_tree = scene.integrator.use_light_tree as i32;
        kintegrator.use_light_mis = use_light_mis as i32;

        /* Create KernelLight for every portal and enabled light in the scene. */
        Self::count_lights(scene);

        let of = |portals: bool| {
            let wanted = move |light: &GeometryNode| {
                if portals { light.is_portal_light() } else { !light.is_portal_light() && is_enabled(light) }
            };
            lights(scene).filter(move |(_, _, light)| wanted(light))
        };
        let klights = of(false).chain(of(true)).map(|(i, object, light)| light.light_to_kernel(scene, object, i));
        let klights = klights.collect();
        scene.dscene.lights.steal_data(klights);
        scene.dscene.lights.tag_modified();
    }

    pub fn device_update(scene: &mut Scene) -> Result<(), SceneError> {
        if !scene.light_manager.need_update() {
            return Ok(());
        }

        /* Detect which lights are enabled, also determines if we need to update the background. */
        Self::test_enabled_lights(scene);

        let need_update_background = scene.light_manager.need_update_background;
        Self::device_free(scene, need_update_background);

        Self::device_update_lights(scene);

        if need_update_background {
            Self::device_update_background(scene);
        }

        Self::device_update_distribution(scene)?;

        Self::device_update_tree(scene);

        scene.light_manager.update_flags = Self::UPDATE_NONE;
        scene.light_manager.need_update_background = false;
        Ok(())
    }

    fn device_free(scene: &mut Scene, free_background: bool) {
        let dscene = &mut scene.dscene;
        dscene.light_tree_nodes.free();
        dscene.light_tree_emitters.free();
        dscene.light_to_tree.free();
        dscene.object_lookup_offset.free();
        dscene.triangle_to_tree.free();

        dscene.light_distribution.free();
        dscene.lights.free();
        if free_background {
            dscene.light_background_marginal_cdf.free();
            dscene.light_background_conditional_cdf.free();
        }
    }

    pub fn tag_update(&mut self, flag: u32) {
        self.update_flags |= flag;
    }

    pub fn need_update(&self) -> bool {
        self.update_flags != Self::UPDATE_NONE
    }

    /* IES texture management */

    pub fn add_ies_from_file(&mut self, filename: &str) -> i32 {
        if filename.is_empty() {
            return self.add_ies(b"", None);
        }
        match std::fs::read(filename) {
            Ok(content) => self.add_ies(&content, Some(filename)),
            Err(what) => {
                self.warnings.push(format!("IES file {filename}: {what}"));
                self.add_ies(b"", None)
            }
        }
    }

    /// `name`: complain about content that is not right, with this name.
    pub fn add_ies(&mut self, content: &[u8], name: Option<&str>) -> i32 {
        let hash = hash_string(content);

        /* Check whether this IES already has a slot. */
        if let Some(slot) = self.ies_slots.iter().position(|slot| slot.hash == hash) {
            self.ies_slots[slot].users += 1;
            return slot as i32;
        }

        /* Try to find an empty slot for the new IES. */
        let slot = self.ies_slots.iter().position(|slot| slot.users == 0 && slot.hash == 0);
        /* If there's no free slot, add one. */
        let slot = slot.unwrap_or_else(|| {
            self.ies_slots.push(IESSlot::default());
            self.ies_slots.len() - 1
        });

        let valid_ies = self.ies_slots[slot].ies.load(content);
        if let Some(name) = name.filter(|_| !valid_ies) {
            self.warnings.push(format!("IES file {name}: invalid content"));
        }

        self.ies_slots[slot].users = 1;
        self.ies_slots[slot].hash = hash;

        self.update_flags = Self::UPDATE_ALL;
        self.need_update_background = true;

        slot as i32
    }

    pub fn remove_ies(&mut self, slot: i32) {
        let slot = &mut self.ies_slots[slot as usize];
        debug_assert!(slot.users > 0);
        slot.users -= 1;

        /* If the slot has no more users, update the device to remove it. */
        if slot.users == 0 {
            self.update_flags |= Self::UPDATE_ALL;
            self.need_update_background = true;
        }
    }

    /// The original does this last. But displacement, volumes and the background evaluate shaders, which read this table.
    pub fn device_update_ies(scene: &mut Scene) {
        if !scene.light_manager.need_update() {
            return;
        }
        scene.dscene.ies.free();
        let ies_slots = &mut scene.light_manager.ies_slots;

        /* Clear empty slots. */
        for slot in ies_slots.iter_mut().filter(|slot| slot.users == 0) {
            slot.hash = 0;
            slot.ies.clear();
        }

        /* Shrink the slot table by removing empty slots at the end. */
        while ies_slots.last().is_some_and(|slot| slot.users <= 0) {
            ies_slots.pop();
        }

        if !ies_slots.is_empty() {
            let packed_size: usize = ies_slots.iter().map(|slot| slot.ies.packed_size()).sum();

            /* ies starts with an offset table that contains the offset of every slot,
             * or -1 if the slot is invalid.
             * Following that table, the packed valid IES lights are stored. */
            let mut offset = ies_slots.len();
            let data = scene.dscene.ies.alloc(offset + packed_size);

            for (i, slot) in ies_slots.iter().enumerate() {
                let size = slot.ies.packed_size();
                if size > 0 {
                    data[i] = __int_as_float(offset as i32);
                    slot.ies.pack(&mut data[offset..offset + size]);
                    offset += size;
                } else {
                    data[i] = __int_as_float(-1);
                }
            }
            scene.dscene.ies.tag_modified();
        }
    }
}

/// `Light::tag_update`: call this when a light or its shader was changed.
pub fn light_tag_update(scene: &mut Scene, id: GeometryId) {
    use crate::graph::Node;
    let geometry = &scene.geometry[id];
    if geometry.node().is_modified()
        /* If the light shader is modified, the number of lights in the scene might change.
         * Tag light manager for update. */
        || geometry.used_shaders.iter().any(|shader| scene.shaders[*shader].is_modified())
    {
        scene.light_manager.tag_update(LightManager::LIGHT_MODIFIED);
    }
    /* The original leaves the old list of attributes. */
    if geometry.used_shaders_is_modified() {
        GeometryManager::tag_update(scene, GeometryManager::SHADER_ATTRIBUTE_MODIFIED);
    }
}

/// The colour of the background in every direction, row by row.
fn shade_background_pixels(scene: &Scene, width: usize, height: usize) -> Vec<Float3> {
    const NUM_CHANNELS: usize = 3;
    let images = scene.dscene.image_bytes();
    let kg = scene.dscene.kernel_globals(&images);

    /* Evaluate shader on device. */
    let rows = parallel_map(height, |y| {
        /* Fill coordinates for shading. */
        let input: Vec<KernelShaderEvalInput> = (0..width)
            .map(|x| KernelShaderEvalInput {
                /* Repurpose object and prim to pass resolution for ray differential. */
                object: width as i32,
                prim: height as i32,
                u: (x as f32 + 0.5) / width as f32,
                v: (y as f32 + 0.5) / height as f32,
            })
            .collect();
        let mut output = vec![0.0; width * NUM_CHANNELS];
        for x in 0..width {
            kernel_background_evaluate(&kg, &input, &mut output, x as i32);
        }
        output
    });
    rows.concat().chunks_exact(NUM_CHANNELS).map(|p| make_float3(p[0], p[1], p[2])).collect()
}

/// One row of the conditional CDFs (U direction).
fn background_cdf(i: usize, res_x: usize, res_y: usize, pixels: &[Float3], cond_cdf: &mut [Float2]) {
    let width = res_x as f32;
    let sin_theta = sinf(M_PI_F * (i as f32 + 0.5) / res_y as f32);
    let ave_luminance = |j: usize| average(fabs(pixels[i * res_x + j]));

    cond_cdf[0].x = ave_luminance(0) * sin_theta;
    cond_cdf[0].y = 0.0;

    for j in 1..res_x {
        cond_cdf[j].x = ave_luminance(j) * sin_theta;
        cond_cdf[j].y = cond_cdf[j - 1].y + cond_cdf[j - 1].x / width;
    }

    let cdf_total = cond_cdf[res_x - 1].y + cond_cdf[res_x - 1].x / width;

    /* stuff the total into the brightness value for the last entry, because
     * we are going to normalize the CDFs to 0.0 to 1.0 afterwards */
    cond_cdf[res_x].x = cdf_total;

    if cdf_total > 0.0 {
        let cdf_total_inv = 1.0 / cdf_total;
        for entry in &mut cond_cdf[1..res_x] {
            entry.y *= cdf_total_inv;
        }
    }

    cond_cdf[res_x].y = 1.0;
}

/// Converts the light tree to the kernel representation.
struct LightTreeFlatten<'a> {
    scene: &'a Scene,
    tree: &'a LightTree,
    light_array: Vec<u32>,
    triangle_array: Vec<u32>,
    knodes: Vec<KernelLightTreeNode>,
    kemitters: Vec<KernelLightTreeEmitter>,

    /// The kernel's node of each subtree, once it is written.
    instances: Vec<Option<i32>>,
    next_node_index: usize,
}

/// `light_tree_node_copy_to_device` for a node that is not an instance. `children`: left and right.
fn light_tree_node_copy_to_device(
    measure: &LightTreeMeasure,
    bit_trail: u32,
    kind: &LightTreeNodeKind,
    children: (i32, i32),
) -> KernelLightTreeNode {
    let mut knode = light_tree_instance_copy_to_device(measure, bit_trail);
    match *kind {
        LightTreeNodeKind::Leaf { first_emitter_index, num_emitters, distant } => {
            knode.type_ = if distant { LIGHT_TREE_DISTANT } else { LIGHT_TREE_LEAF };
            knode.num_emitters = num_emitters;
            knode.leaf_mut().first_emitter = first_emitter_index;
        }
        LightTreeNodeKind::Inner(_) => {
            knode.type_ = LIGHT_TREE_INNER;
            knode.num_emitters = -1;
            knode.inner_mut().left_child = children.0;
            knode.inner_mut().right_child = children.1;
        }
    }
    knode
}

/// Same, for a node that only refers to another.
fn light_tree_instance_copy_to_device(measure: &LightTreeMeasure, bit_trail: u32) -> KernelLightTreeNode {
    KernelLightTreeNode {
        energy: measure.energy,
        bbox: KernelBoundingBox { min: measure.bbox.min.into(), max: measure.bbox.max.into() },
        bcone: KernelBoundingCone {
            axis: measure.bcone.axis.into(),
            theta_o: measure.bcone.theta_o,
            theta_e: measure.bcone.theta_e,
        },
        bit_trail,
        bit_skip: 0,
        type_: LIGHT_TREE_INSTANCE,
        ..Default::default()
    }
}

impl LightTreeFlatten<'_> {
    /// `light_tree_leaf_emitters_copy_and_flatten`
    fn leaf_emitters(&mut self, first_emitter_index: i32, num_emitters: i32, bit_trail: u32) {
        let tree = self.tree;
        /* Convert emitters to kernel representation. */
        for emitter_index in first_emitter_index as usize..(first_emitter_index + num_emitters) as usize {
            let emitter = &tree.emitters[emitter_index];
            let mut kemitter = KernelLightTreeEmitter {
                energy: emitter.measure.energy,
                theta_o: emitter.measure.bcone.theta_o,
                theta_e: emitter.measure.bcone.theta_e,
                bit_trail: bit_trail as i32,
                ..Default::default()
            };
            let object_id = emitter.object_id as usize;

            if let Some(number) = emitter.mesh {
                /* Mesh instance. */
                kemitter.object_id = OBJECT_NONE;
                self.light_array[object_id] = emitter_index as u32;

                /* Create instance node. One instance node will be the same as the
                 * reference node, and for that it will recursively build the subtree. */
                let number = number as usize;
                let node_id = match self.instances[number] {
                    None => {
                        /* Flatten the node with the subtree first so the subsequent instances know the index. */
                        let node_id = self.flatten(&tree.subtrees[number].root, &emitter.measure);
                        self.knodes[node_id as usize].bit_trail = bit_trail;
                        self.instances[number] = Some(node_id);
                        node_id
                    }
                    Some(reference) => {
                        let node_id = self.next_node_index;
                        self.next_node_index += 1;
                        let knode = &mut self.knodes[node_id];
                        *knode = light_tree_instance_copy_to_device(&emitter.measure, bit_trail);
                        knode.instance_mut().reference = reference;
                        node_id as i32
                    }
                };
                *kemitter.mesh_mut() = KernelLightTreeEmitterMesh { object_id: emitter.object_id, node_id };
            } else if emitter.is_triangle() {
                /* Triangle. */
                let object = &self.scene.objects[self.scene.objects.id_at(object_id)];
                let mesh = self.scene.geometry[object.geometry_id()].as_mesh().expect("a mesh with emissive triangles");
                let prim_id = emitter.prim_id as usize;
                let shader = &self.scene.shaders[mesh.geometry.used_shaders[mesh.shader[prim_id] as usize]];

                *kemitter.triangle_mut() = KernelLightTreeEmitterTriangle {
                    id: (prim_id + mesh.geometry.prim_offset) as i32,
                    emission_sampling: shader.emission_sampling,
                };
                kemitter.visibility_flag = light_object_visibility_flags(object) as i32;
                kemitter.object_id = emitter.object_id;
                self.triangle_array[prim_id + tree.object_offsets[object_id] as usize] = emitter_index as u32;
            } else {
                /* Light object. */
                kemitter.light_mut().id = emitter.prim_id;
                kemitter.object_id = emitter.object_id;
                self.light_array[object_id] = emitter_index as u32;
            }
            self.kemitters[emitter_index] = kemitter;
        }
    }

    /// `light_tree_flatten`. `measure`: that of the node, or of a mesh at another place.
    fn flatten(&mut self, node: &LightTreeNode, measure: &LightTreeMeasure) -> i32 {
        /* Convert both inner nodes and primitives to device representation. */
        let node_index = self.next_node_index;
        self.next_node_index += 1;
        let children = match &node.kind {
            LightTreeNodeKind::Leaf { first_emitter_index, num_emitters, .. } => {
                self.leaf_emitters(*first_emitter_index, *num_emitters, node.bit_trail);
                (-1, -1)
            }
            LightTreeNodeKind::Inner(children) => {
                let left = self.flatten(&children[0], &children[0].measure);
                (left, self.flatten(&children[1], &children[1].measure))
            }
        };
        self.knodes[node_index] = light_tree_node_copy_to_device(measure, node.bit_trail, &node.kind, children);
        node_index as i32
    }

    /// `light_tree_emitters_copy_and_flatten`
    fn emitters_copy_and_flatten(&mut self, node: &LightTreeNode) {
        /* Convert only emitters to device representation. */
        match &node.kind {
            LightTreeNodeKind::Leaf { first_emitter_index, num_emitters, .. } => {
                self.leaf_emitters(*first_emitter_index, *num_emitters, node.bit_trail);
            }
            LightTreeNodeKind::Inner(children) => {
                self.emitters_copy_and_flatten(&children[0]);
                self.emitters_copy_and_flatten(&children[1]);
            }
        }
    }

    /// `light_tree_specialize_nodes_flatten`: gives the kernel's node and its measure.
    fn specialize_nodes(
        &mut self,
        node: &mut LightTreeNode,
        light_link_mask: u64,
        depth: u32,
        can_share: bool,
    ) -> (i32, LightTreeMeasure) {
        /* Convert inner nodes to device representation, specialized for light linking. */
        let mut new_measure = LightTreeMeasure::empty();
        let node_index;
        let knode;

        if depth == 0 && node.light_link.set_membership & light_link_mask == 0 {
            /* Ensure there is always a root node. */
            node_index = self.new_node();
            let kind = LightTreeNodeKind::Leaf { first_emitter_index: -1, num_emitters: 0, distant: false };
            knode = light_tree_node_copy_to_device(&new_measure, node.bit_trail, &kind, (-1, -1));
        } else if can_share && node.light_link.shareable && node.light_link.shared_node_index != -1 {
            /* Share subtree already built for another light link set. */
            return (node.light_link.shared_node_index, node.measure);
        } else {
            match &mut node.kind {
                LightTreeNodeKind::Leaf { first_emitter_index, num_emitters, distant } => {
                    /* Specialize leaf node. */
                    node_index = self.new_node();
                    let mut first_emitter = -1;
                    let mut num = 0;

                    for i in *first_emitter_index..*first_emitter_index + *num_emitters {
                        let emitter = &self.tree.emitters[i as usize];
                        if emitter.light_set_membership & light_link_mask != 0 {
                            /* Assumes emitters are consecutive due to LightTree::sort_leaf. */
                            if first_emitter == -1 {
                                first_emitter = i;
                            }
                            num += 1;
                            new_measure.add(&emitter.measure);
                        }
                    }

                    debug_assert!(first_emitter != -1);

                    /* Preserve the type of the node, so that the kernel can do proper decision when sampling
                     * node with multiple distant lights in it. */
                    let kind = LightTreeNodeKind::Leaf {
                        first_emitter_index: first_emitter,
                        num_emitters: num,
                        distant: *distant,
                    };
                    knode = light_tree_node_copy_to_device(&new_measure, node.bit_trail, &kind, (-1, -1));
                }
                LightTreeNodeKind::Inner(children) => {
                    /* Specialize inner node. */
                    let [left_node, right_node] = &mut **children;

                    /* Skip nodes that have only one child. We have a single bit trail for each
                     * primitive, bit_skip is incremented in the child node to skip the bit for
                     * this parent node. */
                    let only_node = if left_node.light_link.set_membership & light_link_mask == 0 {
                        Some(&mut *right_node)
                    } else if right_node.light_link.set_membership & light_link_mask == 0 {
                        Some(&mut *left_node)
                    } else {
                        None
                    };
                    if let Some(only_node) = only_node {
                        /* Can not share the node as its bit_skip will be modified.
                         * Also don't store shareable_index so other branches of the tree that do not skip any nodes
                         * do not share node created here. */
                        let (only_index, only_measure) =
                            self.specialize_nodes(only_node, light_link_mask, depth + 1, false);

                        self.knodes[only_index as usize].bit_skip += 1;
                        return (only_index, only_measure);
                    }

                    /* Create inner node. */
                    node_index = self.new_node();

                    let (left_index, left_measure) =
                        self.specialize_nodes(left_node, light_link_mask, depth + 1, true);
                    let (right_index, right_measure) =
                        self.specialize_nodes(right_node, light_link_mask, depth + 1, true);

                    new_measure = left_measure;
                    new_measure.add(&right_measure);

                    let children = (left_index, right_index);
                    knode = light_tree_node_copy_to_device(&new_measure, node.bit_trail, &node.kind, children);
                }
            }
        }

        /* Convert to kernel node. */
        self.knodes[node_index] = knode;

        if node.light_link.shareable {
            node.light_link.shared_node_index = node_index as i32;
        }

        (node_index as i32, new_measure)
    }

    /// A place for one more node of a specialized tree.
    fn new_node(&mut self) -> usize {
        self.next_node_index += 1;
        self.knodes.resize(self.next_node_index, KernelLightTreeNode::default());
        self.next_node_index - 1
    }
}
