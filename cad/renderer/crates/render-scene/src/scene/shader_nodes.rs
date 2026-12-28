/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/shader_nodes.cpp`: what the shader nodes do before rendering. Their settings, inputs and outputs are in
//! `shader_node_types.rs`.

use std::sync::Arc;

use render_kernel::closure::bsdf_microfacet::{
    alpha_is_almost_specular, bsdf_thin_glass_transmission_alpha,
};
use render_kernel::closure::volume_util::{interior_volume_absorption, interior_volume_scatter};
use render_kernel::features::*;
use render_kernel::svm::boolean_math::svm_boolean_math;
use render_kernel::svm::color_util::*;
use render_kernel::svm::integer_math::svm_integer_math;
use render_kernel::svm::mapping_util::svm_mapping;
use render_kernel::svm::math_util::*;
use render_kernel::svm::node_types::*;
use render_kernel::svm::ramp_util::{float_ramp_lookup, rgb_ramp_lookup};
use render_kernel::svm::types::*;
use render_kernel::types::*;
use render_kernel::types_image::*;
use render_math::*;

use super::attribute::{Attribute, AttributeRequestSet};
use super::constant_fold::ConstantFolder;
use super::shader_graph::*;
pub use super::shader_node_types::*;
use super::svm::{SVMCompiler, ShaderImageParams, ShaderSkyParams};
use crate::graph::{Node, SocketType, Type, UString, Value, ValueRef};
use crate::sky::{
    SKY_arhosek_xyz_skymodelstate_alloc_init, SKY_earth_intersection_angle,
    SKY_multiple_scattering_precompute_sun, SKY_single_scattering_precompute_sun,
};
use crate::util::colorspace::ColorSpaceManager;

fn suffix(name: &UString, suffix: &str) -> UString {
    format!("{name}{suffix}").into()
}

fn shader_bump_to_node_bump_offset(bump: ShaderBump) -> NodeBumpOffset {
    match bump {
        ShaderBump::Dx => NODE_BUMP_OFFSET_DX,
        ShaderBump::Dy => NODE_BUMP_OFFSET_DY,
        _ => NODE_BUMP_OFFSET_CENTER,
    }
}

/* Texture Mapping */

impl TextureMapping {
    pub fn compute_transform(&self) -> Transform {
        let mut mmat = transform_scale(zero_float3());

        if self.x_mapping != TextureMapping::NONE {
            mmat.x[self.x_mapping as usize - 1] = 1.0;
        }
        if self.y_mapping != TextureMapping::NONE {
            mmat.y[self.y_mapping as usize - 1] = 1.0;
        }
        if self.z_mapping != TextureMapping::NONE {
            mmat.z[self.z_mapping as usize - 1] = 1.0;
        }

        let scale = self.scale;
        let mut scale_clamped = scale;

        if self.r#type == TextureMapping::TEXTURE || self.r#type == TextureMapping::NORMAL {
            /* keep matrix invertible */
            if fabsf(scale.x) < 1e-5 {
                scale_clamped.x = signf(scale.x) * 1e-5;
            }
            if fabsf(scale.y) < 1e-5 {
                scale_clamped.y = signf(scale.y) * 1e-5;
            }
            if fabsf(scale.z) < 1e-5 {
                scale_clamped.z = signf(scale.z) * 1e-5;
            }
        }

        let smat = transform_scale(scale_clamped);
        let rmat = transform_euler(self.rotation);
        let tmat = transform_translate(self.translation);

        let mat = match self.r#type {
            /* inverse transform on texture coordinate gives
             * forward transform on texture */
            TextureMapping::TEXTURE => transform_inverse(tmat * rmat * smat),
            /* full transform */
            TextureMapping::POINT => tmat * rmat * smat,
            /* no translation for vectors */
            TextureMapping::VECTOR => rmat * smat,
            /* no translation for normals, and inverse transpose */
            _ => transform_transposed_inverse(&(rmat * smat)),
        };

        /* projection last */
        mat * mmat
    }

    pub fn skip(&self) -> bool {
        !(self.translation != zero_float3()
            || self.rotation != zero_float3()
            || self.scale != one_float3()
            || self.x_mapping != TextureMapping::X
            || self.y_mapping != TextureMapping::Y
            || self.z_mapping != TextureMapping::Z
            || self.use_minmax)
    }

    /// `has_node`: the original hands over the node, so that its derivatives are computed as well.
    fn compile(
        &self,
        compiler: &mut SVMCompiler,
        offset_in: SVMStackOffset,
        offset_out: SVMStackOffset,
        has_node: bool,
    ) {
        let tfm: PackedTransform = self.compute_transform().into();
        let data = SVMNodeTextureMapping {
            vec_offset: offset_in,
            out_offset: offset_out,
            tfm,
            ..Default::default()
        };
        if has_node {
            compiler.add_node(NODE_TEXTURE_MAPPING, &data);
        } else {
            compiler.add_node_plain(NODE_TEXTURE_MAPPING, &data);
        }

        if self.use_minmax {
            compiler.add_node_plain(
                NODE_MIN_MAX,
                &SVMNodeMinMax {
                    vec_offset: offset_out,
                    out_offset: offset_out,
                    mn: self.min.into(),
                    mx: self.max.into(),
                    ..Default::default()
                },
            );
        }

        if self.r#type == TextureMapping::NORMAL {
            let data = SVMNodeVectorMath {
                math_type: NODE_VECTOR_MATH_NORMALIZE,
                a: compiler.input_float3_from_offset(offset_out),
                value_offset: SVM_STACK_INVALID,
                vector_offset: offset_out,
                ..Default::default()
            };
            if has_node {
                compiler.add_node(NODE_VECTOR_MATH, &data);
            } else {
                compiler.add_node_plain(NODE_VECTOR_MATH, &data);
            }
        }
    }

    /// Convenience function for texture nodes, allocating stack space to output
    /// a modified vector and returning its offset
    pub fn compile_begin(
        &self,
        compiler: &mut SVMCompiler,
        vector_in: InputRef,
        has_node: bool,
    ) -> SVMStackOffset {
        if !self.skip() {
            let offset_in = compiler.stack_assign(vector_in);
            let offset_out = compiler.stack_find_offset(vector_in);

            self.compile(compiler, offset_in, offset_out, has_node);

            return offset_out;
        }

        compiler.stack_assign(vector_in)
    }

    pub fn compile_end(
        &self,
        compiler: &mut SVMCompiler,
        vector_in: InputRef,
        vector_offset: SVMStackOffset,
    ) {
        if !self.skip() {
            compiler.stack_clear_offset(vector_in, vector_offset);
        }
    }
}

/* Image Texture */

/// Lets a node look for its picture again when it is compiled the next time.
pub fn forget_image(graph: &mut ShaderGraph, node: usize) {
    let class = &mut graph.node_mut(node).class;
    if let Some(class) = class.downcast_mut::<ImageTextureNode>() {
        class.image = None;
    } else if let Some(class) = class.downcast_mut::<EnvironmentTextureNode>() {
        class.image = None;
    } else if let Some(class) = class.downcast_mut::<SkyTextureNode>() {
        class.image = None;
    }
}

impl ImageTextureNode {
    fn image_params(&self) -> ShaderImageParams {
        ShaderImageParams {
            animated: self.animated,
            interpolation: self.interpolation,
            extension: self.extension,
            alpha_type: self.alpha_type,
            colorspace: self.colorspace.clone(),
        }
    }

    /// The tiles that are needed. (The original forgets the others, and lacks them when meshes change later.)
    fn cull_tiles(compiler: &mut SVMCompiler, node: usize) -> Vec<i32> {
        let class = compiler.graph.get::<ImageTextureNode>(node).expect("an image");
        let tiles = &class.tiles;
        /* Box projection computes its own UVs that always lie in the
         * 1001 tile, so there's no point in loading any others. */
        if class.projection == NODE_IMAGE_PROJ_BOX {
            return if tiles.is_empty() { Vec::new() } else { vec![1001] };
        }

        /* Only check UVs for tile culling when using tiles. */
        if tiles.is_empty() {
            return Vec::new();
        }

        let mut attribute = UString::new();
        if let Some(link) = compiler.graph.link(compiler.graph.input(node, "Vector")) {
            let parent = &compiler.graph.node(link.parent).class;
            if let Some(uvmap) = parent.downcast_ref::<UVMapNode>() {
                attribute = uvmap.attribute.clone();
            } else if parent.downcast_ref::<TextureCoordinateNode>().is_some() {
                if link != compiler.graph.output(link.parent, "UV") {
                    return tiles.clone();
                }
            } else {
                return tiles.clone();
            }
        }

        /* During interactive renders, all tiles are loaded.
         * While we could support updating this when UVs change, that could lead
         * to annoying interruptions when loading images while editing UVs. */
        let Some(used_tiles) = compiler
            .scene
            .used_uv_tiles(compiler.shader_id(), &attribute)
        else {
            return tiles.clone();
        };

        tiles.iter().copied().filter(|tile| used_tiles.contains(tile)).collect()
    }

    fn update_images(compiler: &mut SVMCompiler, node: usize) -> ShaderImage {
        let add_image = |compiler: &mut SVMCompiler, tiles: &[i32]| {
            let class = compiler
                .graph
                .get::<ImageTextureNode>(node)
                .expect("an image");
            compiler
                .scene
                .add_image(&class.filename, &class.image_params(), Some(tiles))
        };
        let class = compiler
            .graph
            .get::<ImageTextureNode>(node)
            .expect("an image");
        let image = match class.image {
            Some(image) => image,
            None => {
                let use_cache = compiler.scene.use_texture_cache();
                let tiles = if use_cache { class.tiles.clone() } else { Self::cull_tiles(compiler, node) };
                let mut image = add_image(compiler, &tiles);
                if use_cache
                    && !tiles.is_empty()
                    && !compiler.scene.auto_texture_cache()
                    && !compiler.scene.all_udim_tiled(&image)
                {
                    let tiles = Self::cull_tiles(compiler, node);
                    image = add_image(compiler, &tiles);
                }
                compiler.graph.get_mut::<ImageTextureNode>(node).image = Some(image);
                image
            }
        };
        if image.need_derivatives {
            compiler.graph.node_mut(node).need_derivatives = true;
        }
        image
    }
}

impl ShaderNodeClass for ImageTextureNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::ImageSlot
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn equals(&self, node: &ShaderNode, other: &ShaderNode) -> bool {
        node.default_equals(other)
            && other
                .class
                .downcast_ref::<ImageTextureNode>()
                .is_some_and(|other| self.image == other.image && self.animated == other.animated)
    }

    fn is_texture_node_and_needs_derivatives(
        &self,
        compiler: &mut SVMCompiler,
        node: usize,
    ) -> bool {
        Self::update_images(compiler, node);
        compiler.graph.node(node).need_derivatives
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        if self.projection != NODE_IMAGE_PROJ_BOX {
            NODE_TEX_IMAGE
        } else {
            NODE_TEX_IMAGE_BOX
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let node = compiler.current_node.expect("the node that is compiled");
        let image = Self::update_images(compiler, node);

        /* All tiles have the same metadata. */
        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, true);
        let mut flags = 0;

        if image.is_compressible_as_srgb {
            flags |= NODE_IMAGE_COMPRESS_AS_SRGB;
        }
        if compiler.is_used("Alpha") {
            let unassociate_alpha = !(ColorSpaceManager::colorspace_is_data(&self.colorspace, compiler.scene.colorspaces())
                || self.alpha_type == IMAGE_ALPHA_CHANNEL_PACKED
                || self.alpha_type == IMAGE_ALPHA_IGNORE);

            if unassociate_alpha {
                flags |= NODE_IMAGE_ALPHA_UNASSOCIATE;
            }
        }

        if self.projection != NODE_IMAGE_PROJ_BOX {
            let data = SVMNodeTexImage {
                id: image.kernel_id as _,
                projection: self.projection as u32,
                missing: compiler.input_float3("Missing"),
                missing_alpha: compiler.input_float("Missing Alpha"),
                flags: flags as u8,
                co: vector_offset,
                out_offset: compiler.output("Color"),
                alpha_offset: compiler.output("Alpha"),
                ..Default::default()
            };
            compiler.add_node(NODE_TEX_IMAGE, &data);
        } else {
            let data = SVMNodeTexImageBox {
                id: image.kernel_id as _,
                blend: self.projection_blend,
                missing: compiler.input_float3("Missing"),
                missing_alpha: compiler.input_float("Missing Alpha"),
                flags: flags as u8,
                co: vector_offset,
                out_offset: compiler.output("Color"),
                alpha_offset: compiler.output("Alpha"),
                ..Default::default()
            };
            compiler.add_node(NODE_TEX_IMAGE_BOX, &data);
        }

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* Environment Texture */

impl EnvironmentTextureNode {
    fn update_images(compiler: &mut SVMCompiler, node: usize) -> ShaderImage {
        let class = compiler
            .graph
            .get::<EnvironmentTextureNode>(node)
            .expect("an image");
        let image = match class.image {
            Some(image) => image,
            None => {
                let params = ShaderImageParams {
                    animated: class.animated,
                    interpolation: class.interpolation,
                    extension: EXTENSION_REPEAT,
                    alpha_type: class.alpha_type,
                    colorspace: class.colorspace.clone(),
                };
                let image = compiler.scene.add_image(&class.filename, &params, None);
                compiler.graph.get_mut::<EnvironmentTextureNode>(node).image = Some(image);
                image
            }
        };
        if image.need_derivatives {
            compiler.graph.node_mut(node).need_derivatives = true;
        }
        image
    }
}

impl ShaderNodeClass for EnvironmentTextureNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::ImageSlot
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn equals(&self, node: &ShaderNode, other: &ShaderNode) -> bool {
        node.default_equals(other)
            && other
                .class
                .downcast_ref::<EnvironmentTextureNode>()
                .is_some_and(|other| self.image == other.image && self.animated == other.animated)
    }

    fn is_texture_node_and_needs_derivatives(
        &self,
        compiler: &mut SVMCompiler,
        node: usize,
    ) -> bool {
        Self::update_images(compiler, node);
        compiler.graph.node(node).need_derivatives
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_TEX_ENVIRONMENT
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let node = compiler.current_node.expect("the node that is compiled");
        let image = Self::update_images(compiler, node);

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, true);
        let mut flags = 0;

        if image.is_compressible_as_srgb {
            flags |= NODE_IMAGE_COMPRESS_AS_SRGB;
        }

        let data = SVMNodeTexEnvironment {
            id: image.kernel_id as _,
            projection: self.projection,
            missing: compiler.input_float3("Missing"),
            missing_alpha: compiler.input_float("Missing Alpha"),
            flags: flags as u8,
            co: vector_offset,
            out_offset: compiler.output("Color"),
            alpha_offset: compiler.output("Alpha"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_ENVIRONMENT, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* Sky Texture */

fn sky_spherical_coordinates(dir: Float3) -> Float2 {
    make_float2(acosf(dir.z), atan2f(dir.x, dir.y))
}

/* Preetham model */
fn sky_perez_function(lam: &[f32; 9], theta: f32, gamma: f32) -> f32 {
    (1.0 + lam[0] * expf(lam[1] / cosf(theta)))
        * (1.0 + lam[2] * expf(lam[3] * gamma) + lam[4] * cosf(gamma) * cosf(gamma))
}

fn sky_texture_precompute_preetham(dir: Float3, turbidity: f32) -> SVMNodeTexSkyPreethamData {
    /*
     * We re-use the SunSky struct of the new model, to avoid extra variables
     * zenith_Y/x/y is now radiance_x/y/z
     * perez_Y/x/y is now config_x/y/z
     */
    let mut sunsky = SVMNodeTexSkyPreethamData::default();

    let spherical = sky_spherical_coordinates(dir);
    let theta = spherical.x;
    let phi = spherical.y;

    sunsky.theta = theta;
    sunsky.phi = phi;

    let theta2 = theta * theta;
    let theta3 = theta2 * theta;
    let T = turbidity;
    let T2 = T * T;

    let chi = (4.0 / 9.0 - T / 120.0) * (M_PI_F - 2.0 * theta);
    sunsky.radiance_x = (4.0453 * T - 4.9710) * tanf(chi) - 0.2155 * T + 2.4192;
    sunsky.radiance_x *= 0.06;

    sunsky.radiance_y = (0.00166 * theta3 - 0.00375 * theta2 + 0.00209 * theta) * T2
        + (-0.02903 * theta3 + 0.06377 * theta2 - 0.03202 * theta + 0.00394) * T
        + (0.11693 * theta3 - 0.21196 * theta2 + 0.06052 * theta + 0.25886);

    sunsky.radiance_z = (0.00275 * theta3 - 0.00610 * theta2 + 0.00317 * theta) * T2
        + (-0.04214 * theta3 + 0.08970 * theta2 - 0.04153 * theta + 0.00516) * T
        + (0.15346 * theta3 - 0.26756 * theta2 + 0.06670 * theta + 0.26688);

    sunsky.config_x[0] = 0.1787 * T - 1.4630;
    sunsky.config_x[1] = -0.3554 * T + 0.4275;
    sunsky.config_x[2] = -0.0227 * T + 5.3251;
    sunsky.config_x[3] = 0.1206 * T - 2.5771;
    sunsky.config_x[4] = -0.0670 * T + 0.3703;

    sunsky.config_y[0] = -0.0193 * T - 0.2592;
    sunsky.config_y[1] = -0.0665 * T + 0.0008;
    sunsky.config_y[2] = -0.0004 * T + 0.2125;
    sunsky.config_y[3] = -0.0641 * T - 0.8989;
    sunsky.config_y[4] = -0.0033 * T + 0.0452;

    sunsky.config_z[0] = -0.0167 * T - 0.2608;
    sunsky.config_z[1] = -0.0950 * T + 0.0092;
    sunsky.config_z[2] = -0.0079 * T + 0.2102;
    sunsky.config_z[3] = -0.0441 * T - 1.6537;
    sunsky.config_z[4] = -0.0109 * T + 0.0529;

    /* The rest of the numbers is unused for old sky model, and 0. */

    sunsky.radiance_x /= sky_perez_function(&sunsky.config_x, 0.0, theta);
    sunsky.radiance_y /= sky_perez_function(&sunsky.config_y, 0.0, theta);
    sunsky.radiance_z /= sky_perez_function(&sunsky.config_z, 0.0, theta);
    sunsky
}

/* Hosek / Wilkie */
fn sky_texture_precompute_hosek(
    dir: Float3,
    turbidity: f32,
    ground_albedo: f32,
) -> SVMNodeTexSkyPreethamData {
    /* Calculate Sun Direction and save coordinates */
    let spherical = sky_spherical_coordinates(dir);
    let theta = spherical.x;
    let phi = spherical.y;

    /* Clamp Turbidity */
    let turbidity = clamp(turbidity, 0.0, 10.0);

    /* Clamp to Horizon */
    let theta = clamp(theta, 0.0, M_PI_2_F);

    let solarElevation = M_PI_2_F - theta;

    /* Initialize Sky Model */
    let sky_state = SKY_arhosek_xyz_skymodelstate_alloc_init(
        turbidity as f64,
        ground_albedo as f64,
        solarElevation as f64,
    );

    let config = |channel: usize| std::array::from_fn(|i| sky_state.configs[channel][i] as f32);
    SVMNodeTexSkyPreethamData {
        phi,
        theta,
        radiance_x: sky_state.radiances[0] as f32,
        radiance_y: sky_state.radiances[1] as f32,
        radiance_z: sky_state.radiances[2] as f32,
        config_x: config(0),
        config_y: config(1),
        config_z: config(2),
    }
}

impl SkyTextureNode {
    pub fn get_sun_size(&self) -> f32 {
        /* Clamping for numerical precision. */
        fmaxf(self.sun_size, 0.0005)
    }

    /// The lowest and the highest point of the sun's disc.
    fn precompute_sun(&self) -> ([f32; 3], [f32; 3]) {
        /* The older models do not draw the sun, but its average radiance is asked for all the same. */
        if self.sky_type != NODE_SKY_SINGLE_SCATTERING {
            SKY_multiple_scattering_precompute_sun(
                self.sun_elevation,
                self.get_sun_size(),
                self.altitude,
                self.air_density,
                self.aerosol_density,
                self.ozone_density,
            )
        } else {
            SKY_single_scattering_precompute_sun(
                self.sun_elevation,
                self.get_sun_size(),
                self.altitude,
                self.air_density,
                self.aerosol_density,
            )
        }
    }

    /* Nishita improved */
    fn sky_texture_precompute_nishita(&self, texture_id: u32) -> SVMNodeTexSkyNishitaData {
        /* Sample 2 Sun pixels */
        let (pixel_bottom, pixel_top) = self.precompute_sun();
        let earth_intersection_angle = SKY_earth_intersection_angle(self.altitude);

        /* Send data to sky.h */
        SVMNodeTexSkyNishitaData {
            pixel_bottom_x: pixel_bottom[0],
            pixel_bottom_y: pixel_bottom[1],
            pixel_bottom_z: pixel_bottom[2],
            pixel_top_x: pixel_top[0],
            pixel_top_y: pixel_top[1],
            pixel_top_z: pixel_top[2],
            sun_elevation: self.sun_elevation,
            sun_rotation: self.sun_rotation,
            angular_diameter: if self.sun_disc {
                self.get_sun_size()
            } else {
                -1.0
            },
            sun_intensity: self.sun_intensity,
            earth_intersection_angle: -earth_intersection_angle,
            texture_id,
        }
    }

    /// For the light manager: how strong the sun in the sky is.
    pub fn get_sun_average_radiance(&self) -> f32 {
        let angular_diameter = self.get_sun_size();

        let (pix_bottom, pix_top) = self.precompute_sun();

        /* Sample center of Sun. */
        let pixel_bottom = make_float3(pix_bottom[0], pix_bottom[1], pix_bottom[2]);
        let pixel_top = make_float3(pix_top[0], pix_top[1], pix_top[2]);
        let xyz = interp(pixel_bottom, pixel_top, 0.5) * self.sun_intensity;

        /* We first approximate the Sun's contribution by
         * multiplying the evaluated point by the square of the angular diameter.
         * Then we scale the approximation using a piecewise function (determined empirically). */
        let mut sun_contribution = average(xyz) * sqr(angular_diameter);

        let first_point = 0.8 / 180.0 * M_PI_F;
        let second_point = 1.0 / 180.0 * M_PI_F;
        let third_point = M_PI_2_F;
        if angular_diameter < first_point {
            sun_contribution *= 1.0;
        } else if angular_diameter < second_point {
            let diff = angular_diameter - first_point;
            let slope = (0.8 - 1.0) / (second_point - first_point);
            sun_contribution *= 1.0 + slope * diff;
        } else {
            let diff = angular_diameter - 1.0 / 180.0 * M_PI_F;
            let slope = (0.45 - 0.8) / (third_point - second_point);
            sun_contribution *= 0.8 + slope * diff;
        }

        sun_contribution
    }
}

impl ShaderNodeClass for SkyTextureNode {
    fn equals(&self, node: &ShaderNode, other: &ShaderNode) -> bool {
        node.default_equals(other)
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        /* Patch Sun position so users are able to animate the daylight cycle while keeping the shading
         * code simple. */
        let mut new_sun_elevation = self.sun_elevation;
        let mut new_sun_rotation = self.sun_rotation;

        /* Wrap `new_sun_elevation` into [-2PI..2PI] range. */
        new_sun_elevation %= M_2PI_F;
        /* Wrap `new_sun_elevation` into [-PI..PI] range. */
        if fabsf(new_sun_elevation) >= M_PI_F {
            new_sun_elevation -= 2.0f32.copysign(new_sun_elevation) * M_PI_F;
        }
        /* Wrap `new_sun_elevation` into [-PI/2..PI/2] range while keeping the same absolute position. */
        if new_sun_elevation >= M_PI_2_F || new_sun_elevation <= -M_PI_2_F {
            new_sun_elevation = M_PI_F.copysign(new_sun_elevation) - new_sun_elevation;
            new_sun_rotation += M_PI_F;
        }

        /* Wrap `new_sun_rotation` into [-2PI..2PI] range. */
        new_sun_rotation %= M_2PI_F;
        /* Wrap `new_sun_rotation` into [0..2PI] range. */
        if new_sun_rotation < 0.0 {
            new_sun_rotation += M_2PI_F;
        }
        new_sun_rotation = M_2PI_F - new_sun_rotation;

        let class = graph.get_mut::<SkyTextureNode>(node);
        class.sun_elevation = new_sun_elevation;
        class.sun_rotation = new_sun_rotation;

        if class.is_modified() {
            class.image = None;
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let is_old = self.sky_type == NODE_SKY_PREETHAM || self.sky_type == NODE_SKY_HOSEK;
        let mut texture_id = 0;
        if !is_old {
            /* Precompute sky texture */
            let image = self.image.unwrap_or_else(|| {
                compiler.scene.add_sky(&ShaderSkyParams {
                    multiple_scattering: self.sky_type == NODE_SKY_MULTIPLE_SCATTERING,
                    sun_elevation: self.sun_elevation,
                    altitude: self.altitude,
                    air_density: self.air_density,
                    aerosol_density: self.aerosol_density,
                    ozone_density: self.ozone_density,
                })
            });
            let node = compiler.current_node.expect("the node that is compiled");
            compiler.graph.get_mut::<SkyTextureNode>(node).image = Some(image);
            texture_id = image.kernel_id as u32;
        }

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);

        let data = SVMNodeTexSky {
            sky_type: self.sky_type,
            dir_offset: vector_offset,
            out_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_SKY, &data);
        if self.sky_type == NODE_SKY_PREETHAM {
            compiler.add_node_data(&sky_texture_precompute_preetham(
                self.sun_direction,
                self.turbidity,
            ));
        } else if self.sky_type == NODE_SKY_HOSEK {
            compiler.add_node_data(&sky_texture_precompute_hosek(
                self.sun_direction,
                self.turbidity,
                self.ground_albedo,
            ));
        } else {
            compiler.add_node_data(&self.sky_texture_precompute_nishita(texture_id));
        }

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* IES Light */

impl ShaderNodeClass for IESLightNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let slot = if self.ies.is_empty() {
            compiler.scene.add_ies_from_file(&self.filename)
        } else {
            compiler.scene.add_ies(&self.ies)
        };

        let vector_in = compiler.input_ref("Vector");
        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);

        let data = SVMNodeIES {
            strength: compiler.input_float("Strength"),
            slot: slot as u32,
            vector_offset,
            fac_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_IES, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* Convert */

impl ConvertNode {
    fn value_float3(&self) -> Float3 {
        match self.value {
            Value::Float3(value) => value,
            _ => panic!("not a colour or vector"),
        }
    }

    /// Whether there is such a conversion. Texts and closures only have nodes that pass them on.
    pub fn is_possible(&self) -> bool {
        let is_value = |t| !matches!(t, Type::STRING | Type::CLOSURE);
        self.from == self.to || is_value(self.from) && is_value(self.to)
    }

    pub fn convert_type(&self) -> NodeConvert {
        if self.from == Type::FLOAT {
            /* float to int, float to float3 */
            return if self.to == Type::INT {
                NODE_CONVERT_FI
            } else {
                NODE_CONVERT_FV
            };
        }
        if self.from == Type::INT {
            /* int to float, int to vector/point/normal */
            return if self.to == Type::FLOAT {
                NODE_CONVERT_IF
            } else {
                NODE_CONVERT_IV
            };
        }
        if self.to == Type::FLOAT {
            /* color to float, vector/point/normal to float */
            return if self.from == Type::COLOR {
                NODE_CONVERT_CF
            } else {
                NODE_CONVERT_VF
            };
        }
        if self.to == Type::INT {
            /* color to int, vector/point/normal to int */
            return if self.from == Type::COLOR {
                NODE_CONVERT_CI
            } else {
                NODE_CONVERT_VI
            };
        }

        NODE_CONVERT_NONE
    }
}

impl ShaderNodeClass for ConvertNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        if self.from == self.to {
            ShaderNodeSpecialType::Proxy
        } else if self.autoconvert {
            ShaderNodeSpecialType::Autoconvert
        } else {
            ShaderNodeSpecialType::None
        }
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CONVERT
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        /* proxy nodes should have been removed at this point */
        assert!(self.from != self.to);

        if folder.all_inputs_constant() {
            if self.from == Type::FLOAT || self.from == Type::INT {
                let val = match self.value {
                    Value::Float(value) => value,
                    Value::Int(value) => value as f32,
                    _ => unreachable!(),
                };

                if SocketType::is_float3(self.to) {
                    folder.make_constant(make_float3(val, val, val));
                } else if self.to == Type::INT {
                    folder.make_constant(float_to_int(val));
                } else if self.to == Type::FLOAT {
                    folder.make_constant(val);
                }
            } else if SocketType::is_float3(self.from) {
                if self.to == Type::FLOAT || self.to == Type::INT {
                    let val = if self.from == Type::COLOR {
                        /* color to scalar */
                        folder.scene.linear_rgb_to_gray(self.value_float3())
                    } else {
                        /* vector/point/normal to scalar */
                        average(self.value_float3())
                    };
                    if self.to == Type::INT {
                        folder.make_constant(float_to_int(val));
                    } else {
                        folder.make_constant(val);
                    }
                } else if SocketType::is_float3(self.to) {
                    folder.make_constant(self.value_float3());
                }
            }
        } else {
            let link = folder.node().inputs[0]
                .link
                .expect("an input that is linked");
            let prev = folder.graph.node(link.parent);

            /* no-op conversion of A to B to A */
            if let Some(class) = prev.class.downcast_ref::<ConvertNode>()
                && class.from == self.to
                && class.to == self.from
                && SocketType::is_float3(self.from)
                && (self.to == Type::FLOAT || SocketType::is_float3(self.to))
                && let Some(prev_link) = prev.inputs[0].link
            {
                folder.bypass(prev_link);
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        /* proxy nodes should have been removed at this point */
        assert!(self.from != self.to);

        let node = compiler.current_node.expect("the node that is compiled");
        let r#in = InputRef {
            parent: node,
            index: 0,
        };
        let out = OutputRef {
            parent: node,
            index: 0,
        };

        let cvt_type = self.convert_type();

        if cvt_type != NODE_CONVERT_NONE {
            let data = SVMNodeConvert {
                convert_type: cvt_type,
                from_offset: compiler.input_link(r#in),
                to_offset: compiler.output(out),
                ..Default::default()
            };
            compiler.add_node(NODE_CONVERT, &data);
        } else {
            /* float3 to float3 */
            if compiler.is_linked(r#in) {
                /* no op in SVM */
                compiler.stack_link(r#in, out);
            } else {
                /* set 0,0,0 value */
                let offset = compiler.output(out);
                compiler.add_value_node_float3(self.value_float3(), offset);
            }
        }
    }
}

/* Base type for all closure-type nodes */

fn normal_is_linked(graph: &ShaderGraph, node: &ShaderNode, name: &str) -> bool {
    /* detect if anything is plugged into the normal input besides the default */
    let normal_in = node.input(name).and_then(|input| input.link);
    normal_in.is_some_and(|link| {
        graph.node(link.parent).special_type() != ShaderNodeSpecialType::Geometry
    })
}

/// The functions of `BsdfBaseNode`. (`get_closure_type` is written with each node.)
macro_rules! bsdf_base_node {
    () => {
        fn special_type(&self) -> ShaderNodeSpecialType {
            ShaderNodeSpecialType::Closure
        }

        fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
            true
        }

        fn has_spatial_varying(&self) -> bool {
            true
        }

        fn has_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
            normal_is_linked(graph, node, "Normal")
        }

        fn equals(&self, _node: &ShaderNode, _other: &ShaderNode) -> bool {
            /* TODO(sergey): With some care BSDF nodes can be de-duplicated. */
            false
        }

        fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
            NODE_CLOSURE_BSDF
        }
    };
}

macro_rules! bsdf_feature {
    () => {
        fn get_feature(&self, node: &ShaderNode) -> u64 {
            node.default_feature() | KERNEL_FEATURE_NODE_BSDF
        }
    };
}

/// The weight of a closure: the input "Color".
fn compile_color(compiler: &mut SVMCompiler, color: Float3) {
    if compiler.is_linked("Color") {
        let data = SVMNodeClosureWeight {
            weight_offset: compiler.input_link("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_CLOSURE_WEIGHT, &data);
    } else {
        compiler.add_node(
            NODE_CLOSURE_SET_WEIGHT,
            &SVMNodeClosureSetWeight { rgb: color.into() },
        );
    }
}

/* BSDF Closure */

/// `BsdfNode::compile`
fn bsdf_compile<T: render_kernel::pod::Pod>(
    compiler: &mut SVMCompiler,
    color: Float3,
    closure: ClosureType,
    data: &T,
) {
    compile_color(compiler, color);

    compiler.add_bsdf_node(closure, data);
}

/* OpenPBR */

impl OpenPBRBsdfNode {
    /// Checks whether the mode is surely thin-walled.
    fn is_thin_wall(&self, node: &ShaderNode) -> bool {
        !node.is_linked("Geometry Thin Walled") && self.geometry_thin_walled != 0
    }

    fn subsurface_has_positive_weight(&self, node: &ShaderNode) -> bool {
        self.is_possibly_nonzero(node, "Subsurface Weight")
            && self.is_possibly_nonzero(node, "Subsurface Radius Scale")
            && self.is_possibly_nonzero(node, "Subsurface Radius")
    }

    /// Checks whether the given weight input is potentially non-zero.
    fn is_possibly_nonzero(&self, node: &ShaderNode, name: &str) -> bool {
        let index = node
            .inputs
            .iter()
            .position(|i| *i.name() == *name)
            .expect("an input");
        if node.inputs[index].link.is_some() {
            return true;
        }
        match node.input_value(index) {
            ValueRef::Float(value) => value >= CLOSURE_WEIGHT_CUTOFF,
            ValueRef::Float3(value) => !is_zero(value),
            ValueRef::Boolean(value) => value,
            ValueRef::Int(value) => value != 0,
            _ => panic!("an input that is a weight"),
        }
    }
}

impl ShaderNodeClass for OpenPBRBsdfNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::Closure
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }

    fn equals(&self, _node: &ShaderNode, _other: &ShaderNode) -> bool {
        false
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CLOSURE_BSDF
    }

    bsdf_feature!();

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_OPEN_PBR_ID
    }

    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link()
            && (!node.is_linked("Geometry Tangent") || !node.is_linked("Geometry Coat Tangent"))
        {
            attributes.add(ATTR_STD_GENERATED);
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let mut geometry_tangent_offset = SVM_STACK_INVALID;
        if self.is_possibly_nonzero(compiler.node(), "Specular Roughness Anisotropy") {
            geometry_tangent_offset = compiler.input_link("Geometry Tangent");
        }

        let mut geometry_coat_tangent_offset = SVM_STACK_INVALID;
        if self.is_possibly_nonzero(compiler.node(), "Coat Roughness Anisotropy") {
            geometry_coat_tangent_offset = compiler.input_link("Geometry Coat Tangent");
        }

        let data = SVMNodeOpenPBRBsdfData {
            /* Base */
            base_weight: compiler.input_float("Base Weight"),
            base_color: compiler.input_float3("Base Color"),
            base_metalness: compiler.input_float("Base Metalness"),
            base_diffuse_roughness: compiler.input_float("Base Diffuse Roughness"),
            /* Specular */
            specular_weight: compiler.input_float("Specular Weight"),
            specular_color: compiler.input_float3("Specular Color"),
            specular_roughness: compiler.input_float("Specular Roughness"),
            specular_roughness_anisotropy: compiler.input_float("Specular Roughness Anisotropy"),
            specular_ior: compiler.input_float("Specular IOR"),
            /* Transmission */
            transmission_weight: compiler.input_float("Transmission Weight"),
            transmission_color: compiler.input_float3("Transmission Color"),
            transmission_dispersion_scale: compiler.input_float("Transmission Dispersion Scale"),
            transmission_dispersion_abbe_number: compiler
                .input_float("Transmission Dispersion Abbe Number"),
            /* Subsurface Scattering */
            subsurface_weight: compiler.input_float("Subsurface Weight"),
            subsurface_color: compiler.input_float3("Subsurface Color"),
            subsurface_radius: compiler.input_float("Subsurface Radius"),
            subsurface_radius_scale: compiler.input_float3("Subsurface Radius Scale"),
            subsurface_scatter_anisotropy: compiler.input_float("Subsurface Scatter Anisotropy"),
            /* Coat Component */
            coat_weight: compiler.input_float("Coat Weight"),
            coat_color: compiler.input_float3("Coat Color"),
            coat_roughness: compiler.input_float("Coat Roughness"),
            coat_roughness_anisotropy: compiler.input_float("Coat Roughness Anisotropy"),
            coat_ior: compiler.input_float("Coat IOR"),
            coat_darkening: compiler.input_float("Coat Darkening"),
            /* Fuzz Component */
            fuzz_weight: compiler.input_float("Fuzz Weight"),
            fuzz_color: compiler.input_float3("Fuzz Color"),
            fuzz_roughness: compiler.input_float("Fuzz Roughness"),
            /* Thin-film Component*/
            thin_film_weight: compiler.input_float("Thin Film Weight"),
            thin_film_thickness: compiler.input_float("Thin Film Thickness"),
            thin_film_ior: compiler.input_float("Thin Film IOR"),
            /* Emission Component */
            emission_luminance: compiler.input_float("Emission Luminance"),
            emission_color: compiler.input_float3("Emission Color"),
            /* Geometry Component */
            geometry_opacity: compiler.input_float("Geometry Opacity"),
            geometry_thin_walled: compiler.input_int("Geometry Thin Walled"),
            geometry_normal_offset: compiler.input_link("Geometry Normal"),
            geometry_tangent_offset,
            geometry_coat_normal_offset: compiler.input_link("Geometry Coat Normal"),
            geometry_coat_tangent_offset,
            ..Default::default()
        };
        compiler.add_bsdf_node(CLOSURE_BSDF_OPEN_PBR_ID, &data);
    }

    fn has_surface_transparent(&self, node: &ShaderNode) -> bool {
        if self.is_possibly_nonzero(node, "Geometry Thin Walled")
            && self.is_possibly_nonzero(node, "Transmission Weight")
        {
            /* Smooth thin glass are treated as transparent for non-camera rays.
             * Transmission roughness depends on roughness, IOR and specular weight, so we loosen the
             * constraint here and do not check if the roughness is zero. */
            return true;
        }

        node.is_linked("Geometry Opacity") || self.geometry_opacity < (1.0 - CLOSURE_WEIGHT_CUTOFF)
    }

    fn has_surface_emission(&self, node: &ShaderNode) -> bool {
        self.is_possibly_nonzero(node, "Emission Luminance")
            && self.is_possibly_nonzero(node, "Emission Color")
    }

    fn has_surface_bssrdf(&self, node: &ShaderNode) -> bool {
        /* Subsurface in thin-walled mode is approximated via diffuse lobes, it doesn't contain real
         * subsurface. */
        !self.is_thin_wall(node) && self.subsurface_has_positive_weight(node)
    }

    fn has_implicit_volume(&self, node: &ShaderNode) -> bool {
        if self.is_thin_wall(node) || !node.is_used("BSDF") {
            return false;
        }

        self.is_possibly_nonzero(node, "Transmission Weight")
            && self.is_possibly_nonzero(node, "Transmission Depth")
    }

    fn has_dispersion(&self, node: &ShaderNode) -> bool {
        self.is_possibly_nonzero(node, "Transmission Dispersion Scale")
            && self.is_possibly_nonzero(node, "Transmission Weight")
    }

    fn has_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        normal_is_linked(graph, node, "Geometry Normal")
    }

    fn has_bssrdf_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        self.has_surface_bssrdf(node) && self.has_bump(graph, node)
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        /* The links of `Transmission Weight` and the others may go away on the way down, so ask each time. */
        let nonzero = |graph: &ShaderGraph, name| self.is_possibly_nonzero(graph.node(node), name);
        let disconnect = |graph: &mut ShaderGraph, names: &[&str]| {
            for name in names {
                graph.disconnect_unused_input(node, name);
            }
        };

        if !self.has_surface_emission(graph.node(node)) {
            /* Emission will be zero, so optimize away any connected emission input. */
            disconnect(graph, &["Emission Luminance", "Emission Color"]);
        }

        if self.is_thin_wall(graph.node(node)) {
            disconnect(graph, &["Subsurface Radius", "Subsurface Radius Scale"]);
        } else if !self.has_surface_bssrdf(graph.node(node)) {
            /* The has_surface_bssrdf function checks for the subsurface weight, radius and scale to be all
             * greater zero. When radius or scale are zero and weight is greater zero the BSSRDF closure,
             * inernally, becomes a diffuse one. Therefore, we still need the sursurface weight and color.
             */
            if !nonzero(graph, "Subsurface Weight") {
                disconnect(graph, &["Subsurface Weight", "Subsurface Color"]);
            }
            disconnect(
                graph,
                &[
                    "Subsurface Radius",
                    "Subsurface Radius Scale",
                    "Subsurface Scatter Anisotropy",
                ],
            );
        }

        if !nonzero(graph, "Coat Weight") {
            disconnect(
                graph,
                &[
                    "Coat Weight",
                    "Coat Color",
                    "Coat Roughness",
                    "Coat Roughness Anisotropy",
                    "Coat IOR",
                    "Coat Darkening",
                    "Geometry Coat Normal",
                    "Geometry Coat Tangent",
                ],
            );
        }

        if !nonzero(graph, "Coat Roughness Anisotropy") {
            disconnect(
                graph,
                &["Coat Roughness Anisotropy", "Geometry Coat Tangent"],
            );
        }

        if !nonzero(graph, "Fuzz Weight") {
            disconnect(graph, &["Fuzz Weight", "Fuzz Color", "Fuzz Roughness"]);
        }

        if !nonzero(graph, "Specular Roughness Anisotropy") {
            disconnect(
                graph,
                &["Specular Roughness Anisotropy", "Geometry Tangent"],
            );
        }

        if !nonzero(graph, "Thin Film Weight") || !nonzero(graph, "Thin Film Thickness") {
            disconnect(
                graph,
                &["Thin Film Weight", "Thin Film Thickness", "Thin Film IOR"],
            );
        }

        if !nonzero(graph, "Transmission Weight") {
            disconnect(
                graph,
                &[
                    "Transmission Weight",
                    "Transmission Color",
                    "Transmission Depth",
                    "Transmission Scatter",
                    "Transmission Scatter Anisotropy",
                    "Transmission Dispersion Scale",
                    "Transmission Dispersion Abbe Number",
                ],
            );
        }
    }

    /// If `transmission_depth` is none-zero, add a volume BSDF to the graph.
    /// When the sockets are not linked, we convert them to volume coefficients based on OpenPBR Surface
    /// specification v1.1, Eq. (50-53).
    /// When the sockets are linked, we create math nodes that give the equivalent conversion.
    fn expand(&self, graph: &mut ShaderGraph, node: usize) {
        if !self.has_implicit_volume(graph.node(node)) {
            return;
        }

        /* Create a volume node for non-zero transmission depth. */
        let volume = graph.create_node(VolumeCoefficientsNode::default());
        let anisotropy_in = graph.input(node, "Transmission Scatter Anisotropy");
        graph.relink_input(anisotropy_in, graph.input(volume, "Anisotropy"), true);

        let scatter_in = graph.input(node, "Transmission Scatter");
        let depth_in = graph.input(node, "Transmission Depth");
        let color_in = graph.input(node, "Transmission Color");
        let mut depth_out = None;
        let mut scatter_out = None;

        /* Clamp transmission depth to valid range. */
        let mut transmission_depth = self.transmission_depth;
        if graph.link(depth_in).is_none() {
            transmission_depth = max(transmission_depth, 0.0);
            graph.get_mut::<OpenPBRBsdfNode>(node).transmission_depth = transmission_depth;
        } else {
            let max = graph.create_node(MathNode {
                math_type: NODE_MATH_MAXIMUM,
                value2: 0.0,
                ..Default::default()
            });
            graph.relink_input(depth_in, graph.input(max, "Value1"), true);
            depth_out = Some(graph.output(max, "Value"));
        }

        let color_link = graph.link(color_in);

        /* Scatter coefficients. */
        let mut sigma_s = zero_float3();
        if graph.link(scatter_in).is_none() && depth_out.is_none() {
            sigma_s = interior_volume_scatter(self.transmission_scatter, transmission_depth);
            graph
                .get_mut::<VolumeCoefficientsNode>(volume)
                .set_scatter_coeffs(sigma_s);
        } else {
            let sigma_s = graph.create_node(VectorMathNode {
                math_type: NODE_VECTOR_MATH_INTERIOR_VOLUME_SCATTER,
                ..Default::default()
            });
            graph.relink_input(scatter_in, graph.input(sigma_s, "Vector1"), false);
            match depth_out {
                Some(depth_out) => graph.connect(depth_out, graph.input(sigma_s, "Scale")),
                None => graph
                    .get_mut::<VectorMathNode>(sigma_s)
                    .set_scale(transmission_depth),
            }
            let out = graph.output(sigma_s, "Vector");
            scatter_out = Some(out);
            graph.connect(out, graph.input(volume, "Scatter Coefficients"));
        }

        /* Absorption Coefficients. */
        if scatter_out.is_some() || graph.link(color_in).is_some() {
            let sigma_a = graph.create_node(VectorMathNode {
                math_type: NODE_VECTOR_MATH_INTERIOR_VOLUME_ABSORPTION,
                ..Default::default()
            });
            graph.relink_input(color_in, graph.input(sigma_a, "Vector1"), false);
            match scatter_out {
                Some(scatter_out) => graph.connect(scatter_out, graph.input(sigma_a, "Vector2")),
                None => graph
                    .get_mut::<VectorMathNode>(sigma_a)
                    .set_vector2(sigma_s),
            }
            match depth_out {
                Some(depth_out) => graph.connect(depth_out, graph.input(sigma_a, "Scale")),
                None => graph
                    .get_mut::<VectorMathNode>(sigma_a)
                    .set_scale(transmission_depth),
            }
            graph.connect(
                graph.output(sigma_a, "Vector"),
                graph.input(volume, "Absorption Coefficients"),
            );
        } else {
            let sigma_a =
                interior_volume_absorption(self.transmission_color, sigma_s, transmission_depth);
            graph
                .get_mut::<VolumeCoefficientsNode>(volume)
                .set_absorption_coeffs(sigma_a);
        }

        if let Some(depth_out) = depth_out {
            /* Check if the depth is zero, in which case transmission color acts as surface tint. */
            let positive_depth = graph.create_node(MathNode {
                math_type: NODE_MATH_GREATER_THAN,
                value2: 0.0,
                ..Default::default()
            });
            graph.connect(depth_out, graph.input(positive_depth, "Value1"));

            let surface_tint = graph.create_node(MixColorNode {
                b: one_float3(),
                ..Default::default()
            });
            graph.connect(
                graph.output(positive_depth, "Value"),
                graph.input(surface_tint, "Factor"),
            );
            match color_link {
                Some(color_link) => graph.connect(color_link, graph.input(surface_tint, "A")),
                None => graph
                    .get_mut::<MixColorNode>(surface_tint)
                    .set_a(self.transmission_color),
            }
            graph.connect(graph.output(surface_tint, "Result"), color_in);
        } else {
            /* Clear transmission color, since it's handled by the volume. */
            graph
                .get_mut::<OpenPBRBsdfNode>(node)
                .set_transmission_color(one_float3());
        }

        /* Copy mix weight. */
        let surface_in = graph.input(ShaderGraph::OUTPUT, "Surface");
        let openpbr_out = graph.output(node, "BSDF");
        let volume_in = graph.input(ShaderGraph::OUTPUT, "Volume");
        let volume_out = match graph.link(surface_in) {
            Some(surface_link) if surface_link != openpbr_out => {
                let inputs = graph.out_socket(openpbr_out).links.clone();
                graph.disconnect_output(openpbr_out);
                for input in inputs {
                    let add = graph.create_node(AddClosureNode::default());
                    graph.connect(openpbr_out, graph.input(add, "Closure1"));
                    graph.connect(graph.output(volume, "Volume"), graph.input(add, "Closure2"));
                    graph.connect(graph.output(add, "Closure"), input);
                }
                graph.link(surface_in).expect("the surface stays linked")
            }
            _ => graph.output(volume, "Volume"),
        };

        /* Connect newly created volume node to the Material Output. */
        if graph.interior_medium_connected {
            /* Already connected by another OpenPBR node. */
        } else if graph.link(volume_in).is_some() {
            let add = graph.create_node(AddClosureNode::default());
            graph.relink_input(volume_in, graph.input(add, "Closure1"), true);
            graph.connect(volume_out, graph.input(add, "Closure2"));
            graph.connect(graph.output(add, "Closure"), volume_in);
        } else {
            graph.connect(volume_out, volume_in);
        }

        graph.interior_medium_connected = true;
    }
}

/* Volume Closure */

/// The functions of `VolumeNode`. (`get_closure_type` is written with each node.)
macro_rules! volume_node {
    () => {
        fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
            true
        }

        fn get_feature(&self, node: &ShaderNode) -> u64 {
            node.default_feature() | KERNEL_FEATURE_NODE_VOLUME
        }

        fn has_volume_support(&self) -> bool {
            true
        }

        fn equals(&self, _node: &ShaderNode, _other: &ShaderNode) -> bool {
            /* TODO(sergey): With some care Volume nodes can be de-duplicated. */
            false
        }
    };
}

/// `VolumeNode::compile`
fn volume_compile(
    compiler: &mut SVMCompiler,
    color: Float3,
    closure: ClosureType,
    param1: Option<&str>,
    param2: Option<&str>,
) {
    compile_color(compiler, color);

    /* Density and mix weight need to be stored the same way for all volume closures since there's
     * a shortcut code path if we only need the extinction value. */
    let mix_weight_ofs = compiler.closure_mix_weight_offset();

    let data = SVMNodeClosureVolume {
        closure_type: closure,
        density: compiler.input_float("Density"),
        param1: param1.map_or(SVMInputFloat::default(), |name| compiler.input_float(name)),
        param_extra: param2.map_or(SVMInputFloat::default(), |name| compiler.input_float(name)),
        mix_weight_offset: mix_weight_ofs,
        ..Default::default()
    };
    compiler.add_node(NODE_CLOSURE_VOLUME, &data);
}

/// The inputs that belong to a phase function.
fn volume_phase_inputs(phase: ClosureType) -> (Option<&'static str>, Option<&'static str>) {
    match phase {
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => (Some("Anisotropy"), None),
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => (Some("IOR"), Some("Backscatter")),
        CLOSURE_VOLUME_RAYLEIGH_ID => (None, None),
        CLOSURE_VOLUME_DRAINE_ID => (Some("Anisotropy"), Some("Alpha")),
        CLOSURE_VOLUME_MIE_ID => (Some("Diameter"), None),
        _ => unreachable!("not a phase function: {phase}"),
    }
}

/* Curves node */

/// `CurvesNode::constant_fold`. RGBCurvesNode and VectorCurvesNode have the same fields.
macro_rules! curves_constant_fold {
    ($node:ident, $folder:ident, $value:literal) => {
        /* evaluate fully constant node */
        if $folder.all_inputs_constant() {
            if $node.curves.is_empty() {
                return;
            }

            let min_x = $node.min_x;
            let pos = ($node.value - make_float3(min_x, min_x, min_x)) / ($node.max_x - min_x);
            let curves = &$node.curves;
            let lookup = |pos: f32| {
                rgb_ramp_lookup(curves, pos, true, $node.extrapolate, curves.len() as i32)
            };
            let result = make_float3(lookup(pos.x).x, lookup(pos.y).y, lookup(pos.z).z);

            $folder.make_constant(interp($node.value, result, $node.fac));
        }
        /* remove no-op node */
        else if !$folder.is_linked("Fac") && $node.fac == 0.0 {
            /* link is not null because otherwise all inputs are constant */
            let link = $folder
                .graph
                .link($folder.input($value))
                .expect("the input is linked");
            $folder.bypass(link);
        }
    };
}

/// `CurvesNode::compile`
macro_rules! curves_compile {
    ($node:ident, $compiler:ident, $value:literal) => {
        if $node.curves.is_empty() {
            return;
        }

        let data = SVMNodeCurves {
            color: $compiler.input_float3($value),
            fac: $compiler.input_float("Fac"),
            min_x: $node.min_x,
            max_x: $node.max_x,
            table_size: $node.curves.len() as u32,
            extrapolate: $node.extrapolate as _,
            out_offset: $compiler.output($value),
            ..Default::default()
        };
        $compiler.add_node(NODE_CURVES, &data);

        for &curve in &$node.curves {
            $compiler.add_node_data_float4(make_float4_3(curve.into(), 1.0));
        }
    };
}

/* Raycast */

impl RaycastNode {
    /// Add an output socket to the instance of this node which provides access to specified attribute
    /// samples at the intersection. To be called before the node goes into a graph.
    pub fn add_output_attribute_socket(
        &mut self,
        attribute_name: UString,
        attribute_output_type: AttributeOutputType,
        socket_id: UString,
    ) {
        self.attribute_outputs.push(AttributeOutput {
            attribute_name,
            attribute_output_type,
            socket_id,
        });
    }
}

impl ShaderNodeClass for RaycastNode {
    fn extra_outputs(&self) -> Vec<Arc<SocketType>> {
        self.attribute_outputs
            .iter()
            .map(|output| {
                let type_ = match output.attribute_output_type {
                    AttributeOutputType::Float3 => Type::VECTOR,
                    AttributeOutputType::Float | AttributeOutputType::FloatAlpha => Type::FLOAT,
                };
                Arc::new(SocketType::output(
                    &output.socket_id,
                    &output.socket_id,
                    type_,
                    0,
                ))
            })
            .collect()
    }

    fn global_attributes(
        &self,
        _node: &ShaderNode,
        _shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        for attribute_output in &self.attribute_outputs {
            attributes.add_name_or_standard(&attribute_output.attribute_name);
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let linked: Vec<_> = (self.attribute_outputs.iter())
            .map(|output| (output, compiler.output_ref(&output.socket_id)))
            .filter(|(_, output)| compiler.is_used(*output))
            .collect();
        assert!(linked.len() < u16::MAX as usize);

        let bump_filter_width = if compiler.bump() == ShaderBump::Center {
            0.0
        } else {
            compiler.bump_filter_width()
        };
        let data = SVMNodeRaycast {
            position: compiler.input_float3("Position"),
            direction: compiler.input_float3("Direction"),
            distance: compiler.input_float("Length"),
            bump_filter_width,
            only_local: self.only_local as _,
            num_attributes: linked.len() as u16,
            is_hit_offset: compiler.output("Is Hit"),
            is_self_hit_offset: compiler.output("Self Hit"),
            hit_distance_offset: compiler.output("Hit Distance"),
            hit_position_offset: compiler.output("Hit Position"),
            hit_normal_offset: compiler.output("Hit Normal"),
            ..Default::default()
        };
        compiler.add_node(NODE_RAYCAST, &data);

        for (attribute_output, shader_output) in linked {
            let data = SVMNodeAttr {
                attr: compiler.attribute_standard(&attribute_output.attribute_name) as _,
                missing: SVMInputFloat3::default(),
                missing_alpha: SVMInputFloat {
                    bits: 1.0f32.to_bits(),
                },
                out_offset: compiler.output(shader_output),
                output_type: match attribute_output.attribute_output_type {
                    AttributeOutputType::Float3 => NODE_ATTR_OUTPUT_FLOAT3,
                    AttributeOutputType::Float => NODE_ATTR_OUTPUT_FLOAT,
                    AttributeOutputType::FloatAlpha => NODE_ATTR_OUTPUT_FLOAT_ALPHA,
                },
                bump_offset: NODE_BUMP_OFFSET_CENTER,
                store_derivatives: 0,
                bump_filter_width: 0.0,
            };
            compiler.add_node(NODE_ATTR, &data);
        }
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_RAYTRACE
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_RAYCAST
    }
}

/* GradientTextureNode */

impl ShaderNodeClass for GradientTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexGradient {
            gradient_type: self.gradient_type,
            co: vector_offset,
            fac_offset: compiler.output("Fac"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_GRADIENT, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* NoiseTextureNode */

impl ShaderNodeClass for NoiseTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_stack_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexNoise {
            dimensions: self.dimensions as u32,
            noise_type: self.r#type,
            normalize: self.use_normalize as u32,
            w: compiler.input_float("W"),
            scale: compiler.input_float("Scale"),
            detail: compiler.input_float("Detail"),
            roughness: compiler.input_float("Roughness"),
            lacunarity: compiler.input_float("Lacunarity"),
            offset: compiler.input_float("Offset"),
            gain: compiler.input_float("Gain"),
            distortion: compiler.input_float("Distortion"),
            vector: vector_stack_offset,
            value_offset: compiler.output("Fac"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_NOISE, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_stack_offset);
    }
}

/* GaborTextureNode */

impl ShaderNodeClass for GaborTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_stack_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexGabor {
            gabor_type: self.r#type,
            orientation_3d: compiler.input_float3("Orientation 3D"),
            scale: compiler.input_float("Scale"),
            frequency: compiler.input_float("Frequency"),
            anisotropy: compiler.input_float("Anisotropy"),
            orientation_2d: compiler.input_float("Orientation 2D"),
            coordinates: vector_stack_offset,
            value_offset: compiler.output("Value"),
            phase_offset: compiler.output("Phase"),
            intensity_offset: compiler.output("Intensity"),
        };
        compiler.add_node(NODE_TEX_GABOR, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_stack_offset);
    }
}

/* VoronoiTextureNode */

impl ShaderNodeClass for VoronoiTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_stack_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexVoronoi {
            dimensions: self.dimensions as u32,
            feature: self.feature,
            metric: self.metric,
            w: compiler.input_float("W"),
            scale: compiler.input_float("Scale"),
            detail: compiler.input_float("Detail"),
            roughness: compiler.input_float("Roughness"),
            lacunarity: compiler.input_float("Lacunarity"),
            smoothness: compiler.input_float("Smoothness"),
            exponent: compiler.input_float("Exponent"),
            randomness: compiler.input_float("Randomness"),
            normalize: self.use_normalize as _,
            coord: vector_stack_offset,
            distance_offset: compiler.output("Distance"),
            color_offset: compiler.output("Color"),
            position_offset: compiler.output("Position"),
            w_out_offset: compiler.output("W"),
            radius_offset: compiler.output("Radius"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_VORONOI, &data);
        self.tex_mapping
            .compile_end(compiler, vector_in, vector_stack_offset);
    }

    fn get_feature(&self, node: &ShaderNode) -> u64 {
        let mut result = node.default_feature();
        if self.dimensions == 4 {
            result |= KERNEL_FEATURE_NODE_VORONOI_EXTRA;
        } else if self.dimensions >= 2 && self.feature == NODE_VORONOI_SMOOTH_F1 {
            result |= KERNEL_FEATURE_NODE_VORONOI_EXTRA;
        }
        result
    }
}

/* WhiteNoiseTextureNode */

impl ShaderNodeClass for WhiteNoiseTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeTexWhiteNoise {
            dimensions: self.dimensions as u32,
            vector: compiler.input_float3("Vector"),
            w: compiler.input_float("W"),
            value_offset: compiler.output("Value"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_WHITE_NOISE, &data);
    }
}

/* WaveTextureNode */

impl ShaderNodeClass for WaveTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexWave {
            wave_type: self.wave_type,
            bands_direction: self.bands_direction,
            rings_direction: self.rings_direction,
            profile: self.profile,
            scale: compiler.input_float("Scale"),
            distortion: compiler.input_float("Distortion"),
            detail: compiler.input_float("Detail"),
            dscale: compiler.input_float("Detail Scale"),
            droughness: compiler.input_float("Detail Roughness"),
            phase: compiler.input_float("Phase Offset"),
            co: vector_offset,
            color_offset: compiler.output("Color"),
            fac_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_WAVE, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* MagicTextureNode */

impl ShaderNodeClass for MagicTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexMagic {
            scale: compiler.input_float("Scale"),
            distortion: compiler.input_float("Distortion"),
            depth: self.depth as u8,
            co: vector_offset,
            color_offset: compiler.output("Color"),
            fac_offset: compiler.output("Fac"),
        };
        compiler.add_node(NODE_TEX_MAGIC, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* CheckerTextureNode */

impl ShaderNodeClass for CheckerTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexChecker {
            color1: compiler.input_float3("Color1"),
            color2: compiler.input_float3("Color2"),
            scale: compiler.input_float("Scale"),
            co: vector_offset,
            color_offset: compiler.output("Color"),
            fac_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_CHECKER, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* BrickTextureNode */

impl ShaderNodeClass for BrickTextureNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_ref("Vector");

        let vector_offset = self.tex_mapping.compile_begin(compiler, vector_in, false);
        let data = SVMNodeTexBrick {
            color1: compiler.input_float3("Color1"),
            color2: compiler.input_float3("Color2"),
            mortar: compiler.input_float3("Mortar"),
            scale: compiler.input_float("Scale"),
            mortar_size: compiler.input_float("Mortar Size"),
            bias: compiler.input_float("Bias"),
            brick_width: compiler.input_float("Brick Width"),
            row_height: compiler.input_float("Row Height"),
            mortar_smooth: compiler.input_float("Mortar Smooth"),
            offset_amount: self.offset,
            squash_amount: self.squash,
            offset_frequency: self.offset_frequency as u8,
            squash_frequency: self.squash_frequency as u8,
            co: vector_offset,
            color_offset: compiler.output("Color"),
            fac_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_TEX_BRICK, &data);

        self.tex_mapping
            .compile_end(compiler, vector_in, vector_offset);
    }
}

/* NormalNode */

impl ShaderNodeClass for NormalNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeNormal {
            in_normal: compiler.input_float3("Normal"),
            out_normal_offset: compiler.output("Normal"),
            out_dot_offset: compiler.output("Dot"),
            direction_x: self.direction.x,
            direction_y: self.direction.y,
            direction_z: self.direction.z,
            ..Default::default()
        };
        compiler.add_node(NODE_NORMAL, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* MappingNode */

impl ShaderNodeClass for MappingNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let result = svm_mapping(
                self.mapping_type,
                self.vector,
                self.location,
                self.rotation,
                self.scale,
            );
            folder.make_constant(result);
        } else {
            folder.fold_mapping(self.mapping_type);
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMapping {
            mapping_type: self.mapping_type,
            vector: compiler.input_float3("Vector"),
            location: compiler.input_float3("Location"),
            rotation: compiler.input_float3("Rotation"),
            scale: compiler.input_float3("Scale"),
            result_offset: compiler.output("Vector"),
            ..Default::default()
        };
        compiler.add_node(NODE_MAPPING, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_MAPPING
    }
}

/* RGBToBWNode */

impl ShaderNodeClass for RGBToBWNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let val = folder.scene.linear_rgb_to_gray(self.color);
            folder.make_constant(val);
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeConvert {
            convert_type: NODE_CONVERT_CF,
            from_offset: compiler.input_link("Color"),
            to_offset: compiler.output("Val"),
            ..Default::default()
        };
        compiler.add_node(NODE_CONVERT, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CONVERT
    }
}

/* MetallicBsdfNode */

impl MetallicBsdfNode {
    fn is_isotropic(&self, node: &ShaderNode) -> bool {
        /* Keep in sync with the thresholds in OSL's node_conductor_bsdf and SVM's
         * svm_node_metallic_bsdf. */
        !node.is_linked("Anisotropy") && fabsf(self.anisotropy) <= 1e-4
    }
}

impl ShaderNodeClass for MetallicBsdfNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if !node.is_linked("Tangent") && !self.is_isotropic(node) {
                attributes.add(ATTR_STD_GENERATED);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        /* If the anisotropy is close enough to zero, fall back to the isotropic case. */
        if self.is_isotropic(graph.node(node)) {
            graph.disconnect_unused_input(node, "Tangent");
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let physical = self.fresnel_type == CLOSURE_BSDF_PHYSICAL_CONDUCTOR;
        let data = SVMNodeMetallicBsdfData {
            distribution: self.distribution,
            base_ior: compiler.input_float3(if physical { "IOR" } else { "Base Color" }),
            edge_tint_k: compiler.input_float3(if physical { "Extinction" } else { "Edge Tint" }),
            roughness: compiler.input_float("Roughness"),
            anisotropy: compiler.input_float("Anisotropy"),
            rotation: compiler.input_float("Rotation"),
            thin_film_thickness: compiler.input_float("Thin Film Thickness"),
            thin_film_ior: compiler.input_float("Thin Film IOR"),
            normal_offset: compiler.input_link("Normal"),
            tangent_offset: compiler.input_link("Tangent"),
            ..Default::default()
        };
        compiler.add_bsdf_node(self.fresnel_type, &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_PHYSICAL_CONDUCTOR
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* GlossyBsdfNode */

impl GlossyBsdfNode {
    fn is_isotropic(&self, node: &ShaderNode) -> bool {
        /* Keep in sync with the thresholds in OSL's node_glossy_bsdf and SVM's svm_node_closure_bsdf.
         */
        !node.is_linked("Anisotropy") && fabsf(self.anisotropy) <= 1e-4
    }
}

impl ShaderNodeClass for GlossyBsdfNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if !node.is_linked("Tangent") && !self.is_isotropic(node) {
                attributes.add(ATTR_STD_GENERATED);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        /* If the anisotropy is close enough to zero, fall back to the isotropic case. */
        if self.is_isotropic(graph.node(node)) {
            graph.disconnect_unused_input(node, "Tangent");
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        /* TODO: Just use weight for legacy MultiGGX? Would also simplify OSL. */
        let color = if self.distribution == CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID {
            compiler.input_float3("Color")
        } else {
            SVMInputFloat3::default()
        };
        let data = SVMNodeGlossyBsdfData {
            color,
            roughness: compiler.input_float("Roughness"),
            anisotropy: compiler.input_float("Anisotropy"),
            rotation: compiler.input_float("Rotation"),
            normal_offset: compiler.input_link("Normal"),
            tangent_offset: compiler.input_link("Tangent"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.distribution
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* GlassBsdfNode */

impl GlassBsdfNode {
    fn is_isotropic(&self, node: &ShaderNode) -> bool {
        /* Keep in sync with the thresholds in OSL's node_glass_bsdf and SVM's svm_node_closure_bsdf. */
        !node.is_linked("Anisotropy") && fabsf(self.anisotropy) <= 1e-4
    }
}

impl ShaderNodeClass for GlassBsdfNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if !node.is_linked("Tangent") && !self.is_isotropic(node) {
                attributes.add(ATTR_STD_GENERATED);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        /* If the anisotropy is close enough to zero, fall back to the isotropic case. */
        if self.is_isotropic(graph.node(node)) {
            graph.disconnect_unused_input(node, "Tangent");
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeGlassBsdfData {
            color: compiler.input_float3("Color"),
            roughness: compiler.input_float("Roughness"),
            anisotropy: compiler.input_float("Anisotropy"),
            rotation: compiler.input_float("Rotation"),
            ior: compiler.input_float("IOR"),
            thin_film_thickness: compiler.input_float("Thin Film Thickness"),
            thin_film_ior: compiler.input_float("Thin Film IOR"),
            normal_offset: compiler.input_link("Normal"),
            tangent_offset: compiler.input_link("Tangent"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.distribution
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* RefractionBsdfNode */

impl ShaderNodeClass for RefractionBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeRefractionBsdfData {
            roughness: compiler.input_float("Roughness"),
            ior: compiler.input_float("IOR"),
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.distribution
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* ToonBsdfNode */

impl ShaderNodeClass for ToonBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeToonBsdfData {
            size: compiler.input_float("Size"),
            smooth: compiler.input_float("Smooth"),
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.component
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* SheenBsdfNode */

impl ShaderNodeClass for SheenBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeSimpleBsdfData {
            param1: compiler.input_float("Roughness"),
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.distribution
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* DiffuseBsdfNode */

impl ShaderNodeClass for DiffuseBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeDiffuseBsdfData {
            color: compiler.input_float3("Color"),
            roughness: compiler.input_float("Roughness"),
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_DIFFUSE_ID
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* PrincipledBsdfNode */

impl PrincipledBsdfNode {
    fn is_thin_wall(&self, node: &ShaderNode) -> bool {
        !node.is_linked("Thin Wall") && self.thin_wall != 0
    }

    fn subsurface_has_positive_weight(&self, node: &ShaderNode) -> bool {
        (node.is_linked("Subsurface Weight") || self.subsurface_weight > CLOSURE_WEIGHT_CUTOFF)
            && (node.is_linked("Subsurface Scale") || self.subsurface_scale != 0.0)
    }

    fn has_nonzero_weight(&self, node: &ShaderNode, name: &str) -> bool {
        let index = node
            .inputs
            .iter()
            .position(|i| *i.name() == *name)
            .expect("an input");
        node.inputs[index].link.is_some() || node.get_float(index) >= CLOSURE_WEIGHT_CUTOFF
    }
}

impl ShaderNodeClass for PrincipledBsdfNode {
    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, _scene: &dyn GraphScene) {
        if !self.has_surface_emission(graph.node(node)) {
            /* Emission will be zero, so optimize away any connected emission input. */
            graph.disconnect_unused_input(node, "Emission Color");
            graph.disconnect_unused_input(node, "Emission Strength");
        }

        if self.is_thin_wall(graph.node(node)) {
            graph.disconnect_unused_input(node, "Subsurface Radius");
            graph.disconnect_unused_input(node, "Subsurface Scale");
            graph.disconnect_unused_input(node, "Subsurface IOR");
        } else if !self.has_surface_bssrdf(graph.node(node)) {
            graph.disconnect_unused_input(node, "Subsurface Weight");
            graph.disconnect_unused_input(node, "Subsurface Radius");
            graph.disconnect_unused_input(node, "Subsurface Scale");
            graph.disconnect_unused_input(node, "Subsurface IOR");
            graph.disconnect_unused_input(node, "Subsurface Anisotropy");
        }

        if !self.has_nonzero_weight(graph.node(node), "Coat Weight") {
            graph.disconnect_unused_input(node, "Coat Weight");
            graph.disconnect_unused_input(node, "Coat IOR");
            graph.disconnect_unused_input(node, "Coat Roughness");
            graph.disconnect_unused_input(node, "Coat Tint");
        }

        if !self.has_nonzero_weight(graph.node(node), "Sheen Weight") {
            graph.disconnect_unused_input(node, "Sheen Weight");
            graph.disconnect_unused_input(node, "Sheen Roughness");
            graph.disconnect_unused_input(node, "Sheen Tint");
        }

        if !self.has_nonzero_weight(graph.node(node), "Anisotropic") {
            graph.disconnect_unused_input(node, "Anisotropic");
            graph.disconnect_unused_input(node, "Anisotropic Rotation");
            graph.disconnect_unused_input(node, "Tangent");
        }

        if !self.has_nonzero_weight(graph.node(node), "Thin Film Thickness") {
            graph.disconnect_unused_input(node, "Thin Film Thickness");
            graph.disconnect_unused_input(node, "Thin Film IOR");
        }

        if !self.has_nonzero_weight(graph.node(node), "Transmission Weight") {
            graph.disconnect_unused_input(node, "Transmission Dispersion Scale");
            graph.disconnect_unused_input(node, "Transmission Dispersion Abbe Number");
        }
    }

    fn has_surface_transparent(&self, node: &ShaderNode) -> bool {
        if node.is_linked("Alpha") || self.alpha < (1.0 - CLOSURE_WEIGHT_CUTOFF) {
            return true;
        }

        /* Smooth thin glass are treated as transparent for non-camera rays. */
        if (node.is_linked("Thin Wall") || self.thin_wall != 0)
            && self.has_nonzero_weight(node, "Transmission Weight")
        {
            if node.is_linked("Roughness") || node.is_linked("IOR") {
                return true;
            }

            let transmission_alpha =
                bsdf_thin_glass_transmission_alpha(sqr(self.roughness), self.ior);
            return alpha_is_almost_specular(transmission_alpha, transmission_alpha);
        }

        false
    }

    fn has_surface_emission(&self, node: &ShaderNode) -> bool {
        (node.is_linked("Emission Color")
            || reduce_max(self.emission_color) > CLOSURE_WEIGHT_CUTOFF)
            && (node.is_linked("Emission Strength")
                || self.emission_strength > CLOSURE_WEIGHT_CUTOFF)
    }

    fn has_surface_bssrdf(&self, node: &ShaderNode) -> bool {
        if self.is_thin_wall(node) {
            /* Subsurface in thin-walled mode is approximated via diffuse lobes, it doesn't contain real
             * subsurface. */
            return false;
        }

        self.subsurface_has_positive_weight(node)
    }

    fn has_dispersion(&self, node: &ShaderNode) -> bool {
        self.has_nonzero_weight(node, "Transmission Dispersion Scale")
            && self.has_nonzero_weight(node, "Transmission Weight")
    }

    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if !node.is_linked("Tangent") {
                attributes.add(ATTR_STD_GENERATED);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let mut tangent_offset = SVM_STACK_INVALID;
        if self.has_nonzero_weight(compiler.node(), "Anisotropic") {
            tangent_offset = compiler.input_link("Tangent");
        }

        let data = SVMNodePrincipledBsdfData {
            distribution: self.distribution,
            ior: compiler.input_float("IOR"),
            roughness: compiler.input_float("Roughness"), /* Weights. */
            sheen_weight: compiler.input_float("Sheen Weight"),
            coat_weight: compiler.input_float("Coat Weight"),
            metallic: compiler.input_float("Metallic"),
            transmission_weight: compiler.input_float("Transmission Weight"),
            subsurface_weight: compiler.input_float("Subsurface Weight"), /* Base. */
            base_color: compiler.input_float3("Base Color"),
            alpha: compiler.input_float("Alpha"),
            diffuse_roughness: compiler.input_float("Diffuse Roughness"), /* Normals and tangents. */
            normal_offset: compiler.input_link("Normal"),
            tangent_offset,
            coat_normal_offset: compiler.input_link("Coat Normal"), /* Specular. */
            specular_tint: compiler.input_float3("Specular Tint"),
            specular_ior_level: compiler.input_float("Specular IOR Level"),
            anisotropic: compiler.input_float("Anisotropic"),
            anisotropic_rotation: compiler.input_float("Anisotropic Rotation"), /* Transmission. */
            transmission_dispersion_scale: compiler.input_float("Transmission Dispersion Scale"),
            transmission_dispersion_abbe_number: compiler
                .input_float("Transmission Dispersion Abbe Number"), /* Emission. */
            emission_color: compiler.input_float3("Emission Color"),
            emission_strength: compiler.input_float("Emission Strength"), /* Sheen. */
            sheen_tint: compiler.input_float3("Sheen Tint"),
            sheen_roughness: compiler.input_float("Sheen Roughness"), /* Coat. */
            coat_tint: compiler.input_float3("Coat Tint"),
            coat_roughness: compiler.input_float("Coat Roughness"),
            coat_ior: compiler.input_float("Coat IOR"), /* Subsurface. */
            subsurface_method: self.subsurface_method,
            subsurface_radius: compiler.input_float3("Subsurface Radius"),
            subsurface_scale: compiler.input_float("Subsurface Scale"),
            subsurface_ior: compiler.input_float("Subsurface IOR"),
            subsurface_anisotropy: compiler.input_float("Subsurface Anisotropy"), /* Thin film. */
            thin_film_thickness: compiler.input_float("Thin Film Thickness"),
            thin_film_ior: compiler.input_float("Thin Film IOR"), /* Thin wall. */
            thin_wall: compiler.input_int("Thin Wall"),
            ..Default::default()
        };
        compiler.add_bsdf_node(CLOSURE_BSDF_PRINCIPLED_ID, &data);
    }

    fn has_bssrdf_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        self.has_surface_bssrdf(node) && self.has_bump(graph, node)
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_PRINCIPLED_ID
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* TranslucentBsdfNode */

impl ShaderNodeClass for TranslucentBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeSimpleBsdfData {
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_TRANSLUCENT_ID
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* TransparentBsdfNode */

impl ShaderNodeClass for TransparentBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        /* All 0, the offset of the normal as well. */
        let data = SVMNodeSimpleBsdfData::default();
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn has_surface_transparent(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_TRANSPARENT_ID
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* RayPortalBsdfNode */

impl ShaderNodeClass for RayPortalBsdfNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeRayPortalBsdfData {
            direction: compiler.input_float3("Direction"),
            position_offset: compiler.input_link("Position"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn get_feature(&self, node: &ShaderNode) -> u64 {
        node.default_feature() | KERNEL_FEATURE_NODE_BSDF | KERNEL_FEATURE_NODE_PORTAL
    }

    fn has_surface_transparent(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_BSDF_RAY_PORTAL_ID
    }

    bsdf_base_node!();
}

/* SubsurfaceScatteringNode */

impl ShaderNodeClass for SubsurfaceScatteringNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeBssrdfData {
            radius: compiler.input_float3("Radius"),
            scale: compiler.input_float("Scale"),
            ior: compiler.input_float("IOR"),
            anisotropy: compiler.input_float("Anisotropy"),
            roughness: compiler.input_float("Roughness"),
            normal_offset: compiler.input_link("Normal"),
            ..Default::default()
        };
        bsdf_compile(compiler, self.color, self.get_closure_type(), &data);
    }

    fn has_bssrdf_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        self.has_bump(graph, node)
    }

    fn get_closure_type(&self) -> ClosureType {
        self.method
    }

    fn has_surface_bssrdf(&self, _node: &ShaderNode) -> bool {
        true
    }

    bsdf_base_node!();
    bsdf_feature!();
}

/* EmissionNode */

impl ShaderNodeClass for EmissionNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let color_in = compiler.input_ref("Color");
        let strength_in = compiler.input_ref("Strength");

        if compiler.is_linked(color_in) || compiler.is_linked(strength_in) {
            let data = SVMNodeEmissionWeight {
                color: compiler.input_float3("Color"),
                strength: compiler.input_float("Strength"),
            };
            compiler.add_node(NODE_EMISSION_WEIGHT, &data);
        } else {
            let w = self.color * self.strength;
            let data = SVMNodeClosureSetWeight { rgb: w.into() };
            compiler.add_node(NODE_CLOSURE_SET_WEIGHT, &data);
        }

        let data = SVMNodeClosureEmission {
            mix_weight_offset: compiler.closure_mix_weight_offset(),
            ..Default::default()
        };
        compiler.add_node(NODE_CLOSURE_EMISSION, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if (!folder.is_linked("Color") && self.color == zero_float3())
            || (!folder.is_linked("Strength") && self.strength == 0.0)
        {
            folder.discard();
        }
    }

    fn get_feature(&self, node: &ShaderNode) -> u64 {
        node.default_feature() | KERNEL_FEATURE_NODE_EMISSION
    }

    fn has_surface_emission(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn has_volume_support(&self) -> bool {
        true
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* BackgroundNode */

impl ShaderNodeClass for BackgroundNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let color_in = compiler.input_ref("Color");
        let strength_in = compiler.input_ref("Strength");

        if compiler.is_linked(color_in) || compiler.is_linked(strength_in) {
            let data = SVMNodeEmissionWeight {
                color: compiler.input_float3("Color"),
                strength: compiler.input_float("Strength"),
            };
            compiler.add_node(NODE_EMISSION_WEIGHT, &data);
        } else {
            let w = self.color * self.strength;
            let data = SVMNodeClosureSetWeight { rgb: w.into() };
            compiler.add_node(NODE_CLOSURE_SET_WEIGHT, &data);
        }

        let data = SVMNodeClosureBackground {
            mix_weight_offset: compiler.closure_mix_weight_offset(),
            ..Default::default()
        };
        compiler.add_node(NODE_CLOSURE_BACKGROUND, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if (!folder.is_linked("Color") && self.color == zero_float3())
            || (!folder.is_linked("Strength") && self.strength == 0.0)
        {
            folder.discard();
        }
    }

    fn get_feature(&self, node: &ShaderNode) -> u64 {
        node.default_feature() | KERNEL_FEATURE_NODE_EMISSION
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* HoldoutNode */

impl ShaderNodeClass for HoldoutNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let value = one_float3();
        let data = SVMNodeClosureSetWeight { rgb: value.into() };
        compiler.add_node(NODE_CLOSURE_SET_WEIGHT, &data);
        let data = SVMNodeClosureHoldout {
            mix_weight_offset: compiler.closure_mix_weight_offset(),
            ..Default::default()
        };
        compiler.add_node(NODE_CLOSURE_HOLDOUT, &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_HOLDOUT_ID
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* AmbientOcclusionNode */

impl ShaderNodeClass for AmbientOcclusionNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let distance_in = compiler.input_ref("Distance");

        let mut flags = if self.inside { NODE_AO_INSIDE } else { 0 }
            | if self.only_local {
                NODE_AO_ONLY_LOCAL
            } else {
                0
            };

        if !compiler.is_linked(distance_in) && self.distance == 0.0 {
            flags |= NODE_AO_GLOBAL_RADIUS;
        }

        let data = SVMNodeAmbientOcclusion {
            color: compiler.input_float3("Color"),
            dist: compiler.input_float("Distance"),
            flags: flags as u8,
            samples: self.samples as u8,
            normal_offset: compiler.input_link("Normal"),
            out_ao_offset: compiler.output("AO"),
            out_color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_AMBIENT_OCCLUSION, &data);
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_RAYTRACE
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* AbsorptionVolumeNode */

impl ShaderNodeClass for AbsorptionVolumeNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        volume_compile(
            compiler,
            self.color,
            CLOSURE_VOLUME_ABSORPTION_ID,
            None,
            None,
        );
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_VOLUME_ABSORPTION_ID
    }

    volume_node!();
}

/* ScatterVolumeNode */

impl ShaderNodeClass for ScatterVolumeNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let (param1, param2) = volume_phase_inputs(self.phase);
        volume_compile(compiler, self.color, self.phase, param1, param2);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.phase
    }

    volume_node!();
}

/* VolumeCoefficientsNode */

impl ShaderNodeClass for VolumeCoefficientsNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let (param1, param2) = volume_phase_inputs(self.phase);

        if compiler.is_linked("Scatter Coefficients") {
            let data = SVMNodeClosureWeight {
                weight_offset: compiler.input_link("Scatter Coefficients"),
                ..Default::default()
            };
            compiler.add_node(NODE_CLOSURE_WEIGHT, &data);
        } else {
            let data = SVMNodeClosureSetWeight {
                rgb: self.scatter_coeffs.into(),
            };
            compiler.add_node(NODE_CLOSURE_SET_WEIGHT, &data);
        }

        let mix_weight_ofs = compiler.closure_mix_weight_offset();

        let data = SVMNodeVolumeCoefficients {
            closure_type: self.phase,
            absorption_coeffs: compiler.input_float3("Absorption Coefficients"),
            emission_coeffs: compiler.input_float3("Emission Coefficients"),
            param1: param1.map_or(SVMInputFloat::default(), |name| compiler.input_float(name)),
            param_extra: param2.map_or(SVMInputFloat::default(), |name| compiler.input_float(name)),
            mix_weight_offset: mix_weight_ofs,
            ..Default::default()
        };
        compiler.add_node(NODE_VOLUME_COEFFICIENTS, &data);
    }

    fn get_closure_type(&self) -> ClosureType {
        self.phase
    }

    volume_node!();
}

/* PrincipledVolumeNode */

impl ShaderNodeClass for PrincipledVolumeNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_volume_connected {
            if node.is_linked("Density") || self.density > 0.0 {
                attributes.add_name_or_standard(&self.density_attribute);
                attributes.add_name_or_standard(&self.color_attribute);
            }

            if node.is_linked("Blackbody Intensity") || self.blackbody_intensity > 0.0 {
                attributes.add_name_or_standard(&self.temperature_attribute);
            }

            attributes.add(ATTR_STD_GENERATED_TRANSFORM);
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let color_in = compiler.input_ref("Color");

        if compiler.is_linked(color_in) {
            let data = SVMNodeClosureWeight {
                weight_offset: compiler.input_link("Color"),
                ..Default::default()
            };
            compiler.add_node(NODE_CLOSURE_WEIGHT, &data);
        } else {
            let data = SVMNodeClosureSetWeight {
                rgb: self.color.into(),
            };
            compiler.add_node(NODE_CLOSURE_SET_WEIGHT, &data);
        }

        let data = SVMNodePrincipledVolume {
            absorption_color: compiler.input_float3("Absorption Color"),
            emission_color: compiler.input_float3("Emission Color"),
            blackbody_tint: compiler.input_float3("Blackbody Tint"),
            density: compiler.input_float("Density"),
            anisotropy: compiler.input_float("Anisotropy"),
            emission: compiler.input_float("Emission Strength"),
            blackbody: compiler.input_float("Blackbody Intensity"),
            temperature: compiler.input_float("Temperature"),
            attr_density: compiler.attribute_standard(&self.density_attribute),
            attr_color: compiler.attribute_standard(&self.color_attribute),
            attr_temperature: compiler.attribute_standard(&self.temperature_attribute),
            mix_weight_offset: compiler.closure_mix_weight_offset(),
            ..Default::default()
        };
        compiler.add_node(NODE_PRINCIPLED_VOLUME, &data);
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID
    }

    volume_node!();
}

/* GeometryNode */

impl ShaderNodeClass for GeometryNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::Geometry
    }

    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if node.is_used("Tangent") {
                attributes.add(ATTR_STD_GENERATED);
            }
            if node.is_used("Pointiness") {
                attributes.add(ATTR_STD_POINTINESS);
            }
            if node.is_used("Random Per Island") {
                attributes.add(ATTR_STD_RANDOM_PER_ISLAND);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_GEOMETRY
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let bump_offset = shader_bump_to_node_bump_offset(compiler.bump());
        let use_derivative = compiler.need_derivatives() || (compiler.bump() != ShaderBump::None);
        let store_derivatives = compiler.need_derivatives() as u8;
        if compiler.is_used("Position") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_P,
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Position"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
        }

        /* Currently no bump offset is supported for Normal, Tangent, True Normal, and Incoming. */
        if compiler.is_used("Normal") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_N,
                bump_offset: NODE_BUMP_OFFSET_CENTER,
                store_derivatives,
                out_offset: compiler.output("Normal"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node(NODE_GEOMETRY, &data);
        }

        if compiler.is_used("Tangent") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_T,
                bump_offset: NODE_BUMP_OFFSET_CENTER,
                store_derivatives,
                out_offset: compiler.output("Tangent"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
        }

        if compiler.is_used("True Normal") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_Ng,
                bump_offset: NODE_BUMP_OFFSET_CENTER,
                store_derivatives,
                out_offset: compiler.output("True Normal"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
        }

        if compiler.is_used("Incoming") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_I,
                bump_offset: NODE_BUMP_OFFSET_CENTER,
                store_derivatives,
                out_offset: compiler.output("Incoming"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
        }

        if compiler.is_used("Parametric") {
            let data = SVMNodeGeometry {
                geom_type: NODE_GEOM_uv,
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Parametric"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
        }

        if compiler.is_used("Backfacing") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_backfacing,
                out_offset: compiler.output("Backfacing"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Pointiness") {
            if compiler.output_type() != SHADER_TYPE_VOLUME {
                let data = SVMNodeAttr {
                    attr: ATTR_STD_POINTINESS,
                    missing: SVMInputFloat3::default(),
                    missing_alpha: SVMInputFloat {
                        bits: 1.0f32.to_bits(),
                    },
                    out_offset: compiler.output("Pointiness"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            } else {
                let offset = compiler.output("Pointiness");
                compiler.add_value_node(0.0, offset);
            }
        }

        if compiler.is_used("Random Per Island") {
            if compiler.output_type() != SHADER_TYPE_VOLUME {
                let data = SVMNodeAttr {
                    attr: ATTR_STD_RANDOM_PER_ISLAND,
                    missing: SVMInputFloat3::default(),
                    missing_alpha: SVMInputFloat {
                        bits: 1.0f32.to_bits(),
                    },
                    out_offset: compiler.output("Random Per Island"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            } else {
                let offset = compiler.output("Random Per Island");
                compiler.add_value_node(0.0, offset);
            }
        }
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* TextureCoordinateNode */

impl ShaderNodeClass for TextureCoordinateNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if !self.from_dupli {
                if node.is_used("Generated") {
                    attributes.add(ATTR_STD_GENERATED);
                }
                if node.is_used("UV") {
                    attributes.add(ATTR_STD_UV);
                }
            }
        }

        if shader.has_volume_connected {
            if !self.from_dupli {
                if node.is_used("Generated") {
                    attributes.add(ATTR_STD_GENERATED_TRANSFORM);
                }
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_TEX_COORD
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let bump_offset = shader_bump_to_node_bump_offset(compiler.bump());
        let use_derivative = compiler.need_derivatives() || (compiler.bump() != ShaderBump::None);
        let store_derivatives = compiler.need_derivatives() as u8;
        if compiler.is_used("Generated") {
            if compiler.background {
                let data = SVMNodeGeometry {
                    geom_type: NODE_GEOM_P,
                    bump_offset,
                    store_derivatives,
                    out_offset: compiler.output("Generated"),
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
            } else {
                if self.from_dupli {
                    /* Dupli generated coordinates are constant, no bump offset. */
                    let data = SVMNodeTexCoord {
                        texco_type: NODE_TEXCO_DUPLI_GENERATED,
                        bump_offset: NODE_BUMP_OFFSET_CENTER,
                        store_derivatives,
                        out_offset: compiler.output("Generated"),
                        bump_filter_width: compiler.bump_filter_width(),
                    };
                    compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
                } else if compiler.output_type() == SHADER_TYPE_VOLUME {
                    let data = SVMNodeTexCoord {
                        texco_type: NODE_TEXCO_VOLUME_GENERATED,
                        bump_offset,
                        store_derivatives,
                        out_offset: compiler.output("Generated"),
                        bump_filter_width: compiler.bump_filter_width(),
                    };
                    compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
                } else {
                    let data = SVMNodeAttr {
                        attr: compiler.attribute(ATTR_STD_GENERATED),
                        missing: SVMInputFloat3::default(),
                        missing_alpha: SVMInputFloat {
                            bits: 1.0f32.to_bits(),
                        },
                        out_offset: compiler.output("Generated"),
                        output_type: NODE_ATTR_OUTPUT_FLOAT3,
                        bump_offset,
                        store_derivatives,
                        bump_filter_width: compiler.bump_filter_width(),
                    };
                    compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
                }
            }
        }

        if compiler.is_used("Normal") {
            let data = SVMNodeTexCoord {
                texco_type: NODE_TEXCO_NORMAL,
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Normal"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
        }

        if compiler.is_used("UV") {
            if self.from_dupli {
                /* Dupli UV coordinates aren't constant, no bump offset. */
                let data = SVMNodeTexCoord {
                    texco_type: NODE_TEXCO_DUPLI_UV,
                    bump_offset: NODE_BUMP_OFFSET_CENTER,
                    store_derivatives,
                    out_offset: compiler.output("UV"),
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
            } else {
                let data = SVMNodeAttr {
                    attr: compiler.attribute(ATTR_STD_UV),
                    missing: SVMInputFloat3::default(),
                    missing_alpha: SVMInputFloat {
                        bits: 1.0f32.to_bits(),
                    },
                    out_offset: compiler.output("UV"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT3,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            }
        }

        if compiler.is_used("Object") {
            let data = SVMNodeTexCoord {
                texco_type: if self.use_transform {
                    NODE_TEXCO_OBJECT_WITH_TRANSFORM
                } else {
                    NODE_TEXCO_OBJECT
                },
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Object"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
            if self.use_transform {
                let ob_itfm: PackedTransform = transform_inverse(self.ob_tfm).into();
                compiler.add_node_data(&ob_itfm);
            }
        }

        if compiler.is_used("Camera") {
            let data = SVMNodeTexCoord {
                texco_type: NODE_TEXCO_CAMERA,
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Camera"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
        }

        if compiler.is_used("Window") {
            let data = SVMNodeTexCoord {
                texco_type: NODE_TEXCO_WINDOW,
                bump_offset,
                store_derivatives,
                out_offset: compiler.output("Window"),
                bump_filter_width: compiler.bump_filter_width(),
            };
            compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
        }

        /* Reflection currently does not support bump offset. */
        if compiler.is_used("Reflection") {
            if compiler.background {
                let data = SVMNodeGeometry {
                    geom_type: NODE_GEOM_I,
                    bump_offset: NODE_BUMP_OFFSET_CENTER,
                    store_derivatives,
                    out_offset: compiler.output("Reflection"),
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_GEOMETRY, &data, use_derivative);
            } else {
                let data = SVMNodeTexCoord {
                    texco_type: NODE_TEXCO_REFLECTION,
                    bump_offset: NODE_BUMP_OFFSET_CENTER,
                    store_derivatives,
                    out_offset: compiler.output("Reflection"),
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
            }
        }
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* UVMapNode */

impl ShaderNodeClass for UVMapNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface {
            if !self.from_dupli {
                if node.is_used("UV") {
                    if !self.attribute.is_empty() {
                        attributes.add_name(&self.attribute);
                    } else {
                        attributes.add(ATTR_STD_UV);
                    }
                }
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_TEX_COORD
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let bump_offset = shader_bump_to_node_bump_offset(compiler.bump());
        let use_derivative = compiler.need_derivatives() || (compiler.bump() != ShaderBump::None);
        let store_derivatives = compiler.need_derivatives() as u8;
        if compiler.is_used("UV") {
            if self.from_dupli {
                /* Dupli UV coordinates are constant, no bump offset. */
                let data = SVMNodeTexCoord {
                    texco_type: NODE_TEXCO_DUPLI_UV,
                    bump_offset: NODE_BUMP_OFFSET_CENTER,
                    store_derivatives,
                    out_offset: compiler.output("UV"),
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_TEX_COORD, &data, use_derivative);
            } else {
                let attr;
                if !self.attribute.is_empty() {
                    attr = compiler.attribute_name(&self.attribute);
                } else {
                    attr = compiler.attribute(ATTR_STD_UV);
                }

                let data = SVMNodeAttr {
                    attr,
                    missing: SVMInputFloat3::default(),
                    missing_alpha: SVMInputFloat {
                        bits: 1.0f32.to_bits(),
                    },
                    out_offset: compiler.output("UV"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT3,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: compiler.bump_filter_width(),
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            }
        }
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* LightPathNode */

impl ShaderNodeClass for LightPathNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::LightPath
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        if compiler.is_used("Is Camera Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_camera,
                out_offset: compiler.output("Is Camera Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Shadow Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_shadow,
                out_offset: compiler.output("Is Shadow Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Diffuse Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_diffuse,
                out_offset: compiler.output("Is Diffuse Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Glossy Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_glossy,
                out_offset: compiler.output("Is Glossy Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Singular Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_singular,
                out_offset: compiler.output("Is Singular Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Reflection Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_reflection,
                out_offset: compiler.output("Is Reflection Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Transmission Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_transmission,
                out_offset: compiler.output("Is Transmission Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Is Volume Scatter Ray") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_volume_scatter,
                out_offset: compiler.output("Is Volume Scatter Ray"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Ray Length") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_length,
                out_offset: compiler.output("Ray Length"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Ray Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_depth,
                out_offset: compiler.output("Ray Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Diffuse Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_diffuse,
                out_offset: compiler.output("Diffuse Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Glossy Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_glossy,
                out_offset: compiler.output("Glossy Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Transparent Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_transparent,
                out_offset: compiler.output("Transparent Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Transmission Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_transmission,
                out_offset: compiler.output("Transmission Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }

        if compiler.is_used("Portal Depth") {
            let data = SVMNodeLightPath {
                path_type: NODE_LP_ray_portal,
                out_offset: compiler.output("Portal Depth"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_PATH, &data);
        }
    }
}

/* LightFalloffNode */

impl ShaderNodeClass for LightFalloffNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        if compiler.is_used("Quadratic") {
            let data = SVMNodeLightFalloff {
                falloff_type: NODE_LIGHT_FALLOFF_QUADRATIC,
                strength: compiler.input_float("Strength"),
                smooth: compiler.input_float("Smooth"),
                out_offset: compiler.output("Quadratic"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_FALLOFF, &data);
        }

        if compiler.is_used("Linear") {
            let data = SVMNodeLightFalloff {
                falloff_type: NODE_LIGHT_FALLOFF_LINEAR,
                strength: compiler.input_float("Strength"),
                smooth: compiler.input_float("Smooth"),
                out_offset: compiler.output("Linear"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_FALLOFF, &data);
        }

        if compiler.is_used("Constant") {
            let data = SVMNodeLightFalloff {
                falloff_type: NODE_LIGHT_FALLOFF_CONSTANT,
                strength: compiler.input_float("Strength"),
                smooth: compiler.input_float("Smooth"),
                out_offset: compiler.output("Constant"),
                ..Default::default()
            };
            compiler.add_node(NODE_LIGHT_FALLOFF, &data);
        }
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* ObjectInfoNode */

impl ShaderNodeClass for ObjectInfoNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        if compiler.is_used("Location") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_OB_LOCATION,
                out_offset: compiler.output("Location"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }

        if compiler.is_used("Color") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_OB_COLOR,
                out_offset: compiler.output("Color"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }

        if compiler.is_used("Alpha") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_OB_ALPHA,
                out_offset: compiler.output("Alpha"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }

        if compiler.is_used("Object Index") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_OB_INDEX,
                out_offset: compiler.output("Object Index"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }

        if compiler.is_used("Material Index") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_MAT_INDEX,
                out_offset: compiler.output("Material Index"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }

        if compiler.is_used("Random") {
            let data = SVMNodeObjectInfo {
                info_type: NODE_INFO_OB_RANDOM,
                out_offset: compiler.output("Random"),
                ..Default::default()
            };
            compiler.add_node(NODE_OBJECT_INFO, &data);
        }
    }
}

/* ParticleInfoNode */

impl ShaderNodeClass for ParticleInfoNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if node.is_used("Index") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Random") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Age") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Lifetime") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Location") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Size") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Velocity") {
            attributes.add(ATTR_STD_PARTICLE);
        }
        if node.is_used("Angular Velocity") {
            attributes.add(ATTR_STD_PARTICLE);
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        if compiler.is_used("Index") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_INDEX,
                out_offset: compiler.output("Index"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Random") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_RANDOM,
                out_offset: compiler.output("Random"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Age") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_AGE,
                out_offset: compiler.output("Age"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Lifetime") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_LIFETIME,
                out_offset: compiler.output("Lifetime"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Location") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_LOCATION,
                out_offset: compiler.output("Location"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        /* quaternion data is not yet supported by Cycles */

        if compiler.is_used("Size") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_SIZE,
                out_offset: compiler.output("Size"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Velocity") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_VELOCITY,
                out_offset: compiler.output("Velocity"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }

        if compiler.is_used("Angular Velocity") {
            let data = SVMNodeParticleInfo {
                info_type: NODE_INFO_PAR_ANGULAR_VELOCITY,
                out_offset: compiler.output("Angular Velocity"),
                ..Default::default()
            };
            compiler.add_node(NODE_PARTICLE_INFO, &data);
        }
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }
}

/* VolumeInfoNode */

impl ShaderNodeClass for VolumeInfoNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_volume_connected {
            if node.is_used("Color") {
                attributes.add(ATTR_STD_VOLUME_COLOR);
            }
            if node.is_used("Density") {
                attributes.add(ATTR_STD_VOLUME_DENSITY);
            }
            if node.is_used("Flame") {
                attributes.add(ATTR_STD_VOLUME_FLAME);
            }
            if node.is_used("Temperature") {
                attributes.add(ATTR_STD_VOLUME_TEMPERATURE);
            }
            attributes.add(ATTR_STD_GENERATED_TRANSFORM);
        }
        node.default_attributes(shader, attributes);
    }

    fn expand(&self, graph: &mut ShaderGraph, node: usize) {
        let color_out = graph.output(node, "Color");
        if !graph.out_socket(color_out).links.is_empty() {
            let attr = graph.create_node(AttributeNode::default());
            graph
                .get_mut::<AttributeNode>(attr)
                .set_attribute("color".into());
            let to = graph.output(attr, "Color");
            graph.relink_output(color_out, Some(to));
        }

        let density_out = graph.output(node, "Density");
        if !graph.out_socket(density_out).links.is_empty() {
            let attr = graph.create_node(AttributeNode::default());
            graph
                .get_mut::<AttributeNode>(attr)
                .set_attribute("density".into());
            let to = graph.output(attr, "Fac");
            graph.relink_output(density_out, Some(to));
        }

        let flame_out = graph.output(node, "Flame");
        if !graph.out_socket(flame_out).links.is_empty() {
            let attr = graph.create_node(AttributeNode::default());
            graph
                .get_mut::<AttributeNode>(attr)
                .set_attribute("flame".into());
            let to = graph.output(attr, "Fac");
            graph.relink_output(flame_out, Some(to));
        }

        let temperature_out = graph.output(node, "Temperature");
        if !graph.out_socket(temperature_out).links.is_empty() {
            let attr = graph.create_node(AttributeNode::default());
            graph
                .get_mut::<AttributeNode>(attr)
                .set_attribute("temperature".into());
            let to = graph.output(attr, "Fac");
            graph.relink_output(temperature_out, Some(to));
        }
    }

    fn compile(&self, _compiler: &mut SVMCompiler) {}

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* ColorNode */

impl ShaderNodeClass for ColorNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        folder.make_constant(self.value);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let color_out = compiler.output_ref("Color");

        if compiler.is_used(color_out) {
            let offset = compiler.output("Color");
            compiler.add_value_node_float3(self.value, offset);
        }
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* AddClosureNode */

impl ShaderNodeClass for AddClosureNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::CombineClosure
    }

    fn compile(&self, _compiler: &mut SVMCompiler) {
        /* handled in the SVM compiler */
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        let closure1_in = folder.input("Closure1");
        let closure2_in = folder.input("Closure2");

        /* remove useless add closures nodes */
        if folder.graph.link(closure1_in).is_none() {
            folder.bypass_or_discard(closure2_in);
        } else if folder.graph.link(closure2_in).is_none() {
            folder.bypass_or_discard(closure1_in);
        }
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* MixClosureNode */

impl ShaderNodeClass for MixClosureNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::CombineClosure
    }

    fn compile(&self, _compiler: &mut SVMCompiler) {
        /* handled in the SVM compiler */
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        let closure1_in = folder.input("Closure1");
        let closure2_in = folder.input("Closure2");

        /* remove useless mix closures nodes */
        if folder.graph.link(closure1_in) == folder.graph.link(closure2_in) {
            folder.bypass_or_discard(closure1_in);
        }
        /* remove unused mix closure input when factor is 0.0 or 1.0
         * check for closure links and make sure factor link is disconnected */
        else if !folder.is_linked("Fac") {
            /* factor 0.0 */
            if self.fac <= 0.0 {
                folder.bypass_or_discard(closure1_in);
            }
            /* factor 1.0 */
            else if self.fac >= 1.0 {
                folder.bypass_or_discard(closure2_in);
            }
        }
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* MixClosureWeightNode */

impl ShaderNodeClass for MixClosureWeightNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMixClosure {
            fac: compiler.input_float("Fac"),
            in_weight_offset: compiler.input_link("Weight"),
            weight1_offset: compiler.output("Weight1"),
            weight2_offset: compiler.output("Weight2"),
            ..Default::default()
        };
        compiler.add_node(NODE_MIX_CLOSURE, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* InvertNode */

impl ShaderNodeClass for InvertNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        let color_in = folder.input("Color");

        if !folder.is_linked("Fac") {
            /* evaluate fully constant node */
            if folder.graph.link(color_in).is_none() {
                folder.make_constant(interp(self.color, one_float3() - self.color, self.fac));
            }
            /* remove no-op node */
            else if self.fac == 0.0 {
                let link = folder.graph.link(color_in).expect("the input is linked");
                folder.bypass(link);
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeInvert {
            color: compiler.input_float3("Color"),
            fac: compiler.input_float("Fac"),
            out_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_INVERT, &data);
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        /* Product of Fac and Color when both vary. */
        !node.is_linked("Fac") || !node.is_linked("Color")
    }
}

/* MixNode */

impl ShaderNodeClass for MixNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let color_offset = compiler.output("Color");

        let data = SVMNodeMix {
            mix_type: self.mix_type,
            c1: compiler.input_float3("Color1"),
            c2: compiler.input_float3("Color2"),
            fac: compiler.input_float("Fac"),
            result_offset: color_offset,
            ..Default::default()
        };
        compiler.add_node(NODE_MIX, &data);

        if self.use_clamp {
            let data = SVMNodeMix {
                mix_type: NODE_MIX_CLAMP,
                c1: compiler.input_float3_from_offset(color_offset),
                c2: SVMInputFloat3::default(),
                fac: SVMInputFloat::default(),
                result_offset: color_offset,
                ..Default::default()
            };
            compiler.add_node(NODE_MIX, &data);
        }
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant_clamp(
                svm_mix_clamped_factor(self.mix_type, self.fac, self.color1, self.color2),
                self.use_clamp,
            );
        } else {
            folder.fold_mix(self.mix_type, self.use_clamp);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        if !matches!(
            self.mix_type,
            NODE_MIX_BLEND | NODE_MIX_ADD | NODE_MIX_MUL | NODE_MIX_SUB
        ) {
            return false;
        }
        !self.use_clamp && !node.is_linked("Fac")
    }
}

/* MixColorNode */

impl ShaderNodeClass for MixColorNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMixColor {
            blend_type: self.blend_type,
            a: compiler.input_float3("A"),
            b: compiler.input_float3("B"),
            fac: compiler.input_float("Factor"),
            use_clamp: self.use_clamp as _,
            use_clamp_result: self.use_clamp_result as _,
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_MIX_COLOR, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let fac = if self.use_clamp {
                clamp(self.fac, 0.0, 1.0)
            } else {
                self.fac
            };
            folder.make_constant_clamp(
                svm_mix(self.blend_type, fac, self.a, self.b),
                self.use_clamp_result,
            );
        } else {
            folder.fold_mix_color(self.blend_type, self.use_clamp, self.use_clamp_result);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        if !matches!(
            self.blend_type,
            NODE_MIX_BLEND | NODE_MIX_ADD | NODE_MIX_MUL | NODE_MIX_SUB
        ) {
            return false;
        }
        !self.use_clamp && !self.use_clamp_result && !node.is_linked("Factor")
    }
}

/* MixFloatNode */

impl ShaderNodeClass for MixFloatNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMixFloat {
            fac: compiler.input_float("Factor"),
            a: compiler.input_float("A"),
            b: compiler.input_float("B"),
            use_clamp: self.use_clamp as _,
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_MIX_FLOAT, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let fac = if self.use_clamp {
                clamp(self.fac, 0.0, 1.0)
            } else {
                self.fac
            };
            folder.make_constant(self.a * (1.0 - fac) + self.b * fac);
        } else {
            folder.fold_mix_float(self.use_clamp, false);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        !self.use_clamp && !node.is_linked("Factor")
    }
}

/* MixVectorNode */

impl ShaderNodeClass for MixVectorNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMixVector {
            a: compiler.input_float3("A"),
            b: compiler.input_float3("B"),
            fac: compiler.input_float("Factor"),
            use_clamp: self.use_clamp as _,
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_MIX_VECTOR, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let fac = if self.use_clamp {
                clamp(self.fac, 0.0, 1.0)
            } else {
                self.fac
            };
            folder.make_constant(self.a * (one_float3() - fac) + self.b * fac);
        } else {
            folder.fold_mix_color(NODE_MIX_BLEND, self.use_clamp, false);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        !self.use_clamp && !node.is_linked("Factor")
    }
}

/* MixVectorNonUniformNode */

impl ShaderNodeClass for MixVectorNonUniformNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMixVectorNonUniform {
            a: compiler.input_float3("A"),
            b: compiler.input_float3("B"),
            fac: compiler.input_float3("Factor"),
            use_clamp: self.use_clamp as _,
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_MIX_VECTOR_NON_UNIFORM, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let fac = if self.use_clamp {
                saturate(self.fac)
            } else {
                self.fac
            };
            folder.make_constant(self.a * (one_float3() - fac) + self.b * fac);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        !self.use_clamp && !node.is_linked("Factor")
    }
}

/* CombineColorNode */

impl ShaderNodeClass for CombineColorNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(svm_combine_color(
                self.color_type,
                make_float3(self.r, self.g, self.b),
            ));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeCombineColor {
            color_type: self.color_type,
            red: compiler.input_float("Red"),
            green: compiler.input_float("Green"),
            blue: compiler.input_float("Blue"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_COMBINE_COLOR, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        self.color_type == NODE_COMBSEP_COLOR_RGB
    }
}

/* CombineXYZNode */

impl ShaderNodeClass for CombineXYZNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(make_float3(self.x, self.y, self.z));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_out = compiler.output("Vector");
        let data = SVMNodeCombineVector {
            in_: compiler.input_float("X"),
            vector_index: 0,
            out_offset: vector_out,
            ..Default::default()
        };
        compiler.add_node(NODE_COMBINE_VECTOR, &data);
        let data = SVMNodeCombineVector {
            in_: compiler.input_float("Y"),
            vector_index: 1,
            out_offset: vector_out,
            ..Default::default()
        };
        compiler.add_node(NODE_COMBINE_VECTOR, &data);
        let data = SVMNodeCombineVector {
            in_: compiler.input_float("Z"),
            vector_index: 2,
            out_offset: vector_out,
            ..Default::default()
        };
        compiler.add_node(NODE_COMBINE_VECTOR, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_COMBINE_VECTOR
    }
}

/* GammaNode */

impl ShaderNodeClass for GammaNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(svm_math_gamma_color(self.color, self.gamma));
        } else {
            let color_in = folder.input("Color");
            let gamma_in = folder.input("Gamma");

            /* 1 ^ X == X ^ 0 == 1 */
            if folder.is_one(color_in) || folder.is_zero(gamma_in) {
                folder.make_one();
            }
            /* X ^ 1 == X */
            else if folder.is_one(gamma_in) {
                folder.try_bypass_or_make_constant(color_in, false);
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeGamma {
            color: compiler.input_float3("Color"),
            gamma: compiler.input_float("Gamma"),
            out_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_GAMMA, &data);
    }
}

/* BrightContrastNode */

impl ShaderNodeClass for BrightContrastNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(svm_brightness_contrast(
                self.color,
                self.bright,
                self.contrast,
            ));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeBrightContrast {
            color: compiler.input_float3("Color"),
            bright: compiler.input_float("Bright"),
            contrast: compiler.input_float("Contrast"),
            out_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_BRIGHTCONTRAST, &data);
    }
}

/* SeparateColorNode */

impl ShaderNodeClass for SeparateColorNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let col = svm_separate_color(self.color_type, self.color);

            for channel in 0..3 {
                if folder.output.index == channel {
                    folder.make_constant(col[channel]);
                    return;
                }
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeSeparateColor {
            color_type: self.color_type,
            color: compiler.input_float3("Color"),
            red_offset: compiler.output("Red"),
            green_offset: compiler.output("Green"),
            blue_offset: compiler.output("Blue"),
            ..Default::default()
        };
        compiler.add_node(NODE_SEPARATE_COLOR, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        self.color_type == NODE_COMBSEP_COLOR_RGB
    }
}

/* SeparateXYZNode */

impl ShaderNodeClass for SeparateXYZNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            for channel in 0..3 {
                if folder.output.index == channel {
                    folder.make_constant(self.vector[channel]);
                    return;
                }
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let vector_in = compiler.input_float3("Vector");
        let data = SVMNodeSeparateVector {
            vector: vector_in,
            vector_index: 0,
            out_offset: compiler.output("X"),
            ..Default::default()
        };
        compiler.add_node(NODE_SEPARATE_VECTOR, &data);
        let data = SVMNodeSeparateVector {
            vector: vector_in,
            vector_index: 1,
            out_offset: compiler.output("Y"),
            ..Default::default()
        };
        compiler.add_node(NODE_SEPARATE_VECTOR, &data);
        let data = SVMNodeSeparateVector {
            vector: vector_in,
            vector_index: 2,
            out_offset: compiler.output("Z"),
            ..Default::default()
        };
        compiler.add_node(NODE_SEPARATE_VECTOR, &data);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_SEPARATE_VECTOR
    }
}

/* GetVectorComponentNode */

impl ShaderNodeClass for GetVectorComponentNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(if self.index >= 0 && self.index <= 2 {
                self.vector[self.index as usize]
            } else {
                0.0
            });
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeGetVectorComponent {
            vector: compiler.input_float3("Vector"),
            index: compiler.input_int("Index"),
            out_offset: compiler.output("Value"),
            ..Default::default()
        };
        compiler.add_node(NODE_GET_VECTOR_COMPONENT, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_GET_VECTOR_COMPONENT
    }
}

/* HSVNode */

impl ShaderNodeClass for HSVNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeHSV {
            color: compiler.input_float3("Color"),
            hue: compiler.input_float("Hue"),
            sat: compiler.input_float("Saturation"),
            val: compiler.input_float("Value"),
            fac: compiler.input_float("Fac"),
            out_color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_HSV, &data);
    }
}

/* AttributeNode */

impl ShaderNodeClass for AttributeNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if node.is_used("Color")
            || node.is_used("Vector")
            || node.is_used("Fac")
            || node.is_used("Alpha")
        {
            attributes.add_name_or_standard(&self.attribute);
        }

        if shader.has_volume_connected {
            attributes.add(ATTR_STD_GENERATED_TRANSFORM);
        }

        node.default_attributes(shader, attributes);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_ATTR
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let bump_offset = shader_bump_to_node_bump_offset(compiler.bump());
        let use_derivative = compiler.need_derivatives() || (compiler.bump() != ShaderBump::None);
        let store_derivatives = compiler.need_derivatives() as u8;
        let color_out = compiler.output_ref("Color");
        let vector_out = compiler.output_ref("Vector");
        let fac_out = compiler.output_ref("Fac");
        let alpha_out = compiler.output_ref("Alpha");
        let attr = compiler.attribute_standard(&self.attribute);
        let bump_filter_or_stochastic = if compiler.output_type() == SHADER_TYPE_VOLUME {
            f32::from_bits(self.stochastic_sample as u32)
        } else {
            compiler.bump_filter_width()
        };

        if compiler.is_used(color_out) || compiler.is_used(vector_out) {
            if compiler.is_used(color_out) {
                let data = SVMNodeAttr {
                    attr,
                    missing: compiler.input_float3("Missing"),
                    missing_alpha: compiler.input_float("Missing Alpha"),
                    out_offset: compiler.output("Color"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT3,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: bump_filter_or_stochastic,
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            }
            if compiler.is_used(vector_out) {
                let data = SVMNodeAttr {
                    attr,
                    missing: compiler.input_float3("Missing"),
                    missing_alpha: compiler.input_float("Missing Alpha"),
                    out_offset: compiler.output("Vector"),
                    output_type: NODE_ATTR_OUTPUT_FLOAT3,
                    bump_offset,
                    store_derivatives,
                    bump_filter_width: bump_filter_or_stochastic,
                };
                compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
            }
        }

        if compiler.is_used(fac_out) {
            let data = SVMNodeAttr {
                attr,
                missing: compiler.input_float3("Missing"),
                missing_alpha: compiler.input_float("Missing Alpha"),
                out_offset: compiler.output("Fac"),
                output_type: NODE_ATTR_OUTPUT_FLOAT,
                bump_offset,
                store_derivatives,
                bump_filter_width: bump_filter_or_stochastic,
            };
            compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
        }

        if compiler.is_used(alpha_out) {
            let data = SVMNodeAttr {
                attr,
                missing: compiler.input_float3("Missing"),
                missing_alpha: compiler.input_float("Missing Alpha"),
                out_offset: compiler.output("Alpha"),
                output_type: NODE_ATTR_OUTPUT_FLOAT_ALPHA,
                bump_offset,
                store_derivatives,
                bump_filter_width: bump_filter_or_stochastic,
            };
            compiler.add_node_derivative(NODE_ATTR, &data, use_derivative);
        }
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* CameraNode */

impl ShaderNodeClass for CameraNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeCamera {
            vector_offset: compiler.output("View Vector"),
            zdepth_offset: compiler.output("View Z Depth"),
            distance_offset: compiler.output("View Distance"),
            ..Default::default()
        };
        compiler.add_node(NODE_CAMERA, &data);
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* FresnelNode */

impl ShaderNodeClass for FresnelNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeFresnel {
            ior: compiler.input_float("IOR"),
            normal_offset: compiler.input_link("Normal"),
            out_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_FRESNEL, &data);
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* LayerWeightNode */

impl ShaderNodeClass for LayerWeightNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let fresnel_out = compiler.output_ref("Fresnel");
        let facing_out = compiler.output_ref("Facing");

        if compiler.is_used(fresnel_out) {
            let data = SVMNodeLayerWeight {
                weight_type: NODE_LAYER_WEIGHT_FRESNEL,
                blend: compiler.input_float("Blend"),
                normal_offset: compiler.input_link("Normal"),
                out_offset: compiler.output("Fresnel"),
                ..Default::default()
            };
            compiler.add_node(NODE_LAYER_WEIGHT, &data);
        }

        if compiler.is_used(facing_out) {
            let data = SVMNodeLayerWeight {
                weight_type: NODE_LAYER_WEIGHT_FACING,
                blend: compiler.input_float("Blend"),
                normal_offset: compiler.input_link("Normal"),
                out_offset: compiler.output("Facing"),
                ..Default::default()
            };
            compiler.add_node(NODE_LAYER_WEIGHT, &data);
        }
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* WireframeNode */

impl ShaderNodeClass for WireframeNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let bump_offset = match compiler.bump() {
            ShaderBump::Dx => NODE_BUMP_OFFSET_DX,
            ShaderBump::Dy => NODE_BUMP_OFFSET_DY,
            _ => NODE_BUMP_OFFSET_CENTER,
        };
        let data = SVMNodeWireframe {
            in_size: compiler.input_float("Size"),
            bump_filter_width: compiler.bump_filter_width(),
            use_pixel_size: self.use_pixel_size as _,
            bump_offset,
            out_fac_offset: compiler.output("Fac"),
            ..Default::default()
        };
        compiler.add_node(NODE_WIREFRAME, &data);
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* WavelengthNode */

impl ShaderNodeClass for WavelengthNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeWavelength {
            wavelength: compiler.input_float("Wavelength"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_WAVELENGTH, &data);
    }
}

/* BlackbodyNode */

impl ShaderNodeClass for BlackbodyNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            let rgb_rec709 = svm_math_blackbody_color_rec709(self.temperature);
            let rgb = folder.scene.rec709_to_scene_linear(rgb_rec709);
            folder.make_constant(max(rgb, zero_float3()));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeBlackbody {
            temperature: compiler.input_float("Temperature"),
            color_offset: compiler.output("Color"),
            ..Default::default()
        };
        compiler.add_node(NODE_BLACKBODY, &data);
    }
}

/* OutputNode */

impl ShaderNodeClass for OutputNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::Output
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        if compiler.output_type() == SHADER_TYPE_DISPLACEMENT {
            let displacement_in = compiler.input_ref("Displacement");

            if compiler.is_linked(displacement_in) {
                let data = SVMNodeSetDisplacement {
                    fac_offset: compiler.input_link("Displacement"),
                    ..Default::default()
                };
                compiler.add_node(NODE_SET_DISPLACEMENT, &data);
            }
        }
    }

    fn equals(&self, _node: &ShaderNode, _other: &ShaderNode) -> bool {
        false
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* MapRangeNode */

impl ShaderNodeClass for MapRangeNode {
    fn expand(&self, graph: &mut ShaderGraph, node: usize) {
        if self.clamp {
            let result_out = graph.output(node, "Result");
            if !graph.out_socket(result_out).links.is_empty() {
                let clamp_node = graph.create_node(ClampNode::default());
                graph
                    .get_mut::<ClampNode>(clamp_node)
                    .set_clamp_type(NODE_CLAMP_RANGE);
                let to = graph.output(clamp_node, "Result");
                graph.relink_output(result_out, Some(to));
                let to = graph.input(clamp_node, "Value");
                graph.connect(result_out, to);
                let to = graph.input(clamp_node, "Min");
                match graph.link(graph.input(node, "To Min")) {
                    Some(link) => graph.connect(link, to),
                    None => graph.get_mut::<ClampNode>(clamp_node).set_min(self.to_min),
                }
                let to = graph.input(clamp_node, "Max");
                match graph.link(graph.input(node, "To Max")) {
                    Some(link) => graph.connect(link, to),
                    None => graph.get_mut::<ClampNode>(clamp_node).set_max(self.to_max),
                }
            }
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        if self.range_type != NODE_MAP_RANGE_LINEAR {
            return false;
        }
        !node.is_linked("To Min")
            && !node.is_linked("To Max")
            && !node.is_linked("To Min")
            && !node.is_linked("To Max")
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMapRange {
            range_type: self.range_type,
            value: compiler.input_float("Value"),
            from_min: compiler.input_float("From Min"),
            from_max: compiler.input_float("From Max"),
            to_min: compiler.input_float("To Min"),
            to_max: compiler.input_float("To Max"),
            steps: compiler.input_float("Steps"),
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_MAP_RANGE, &data);
    }
}

/* VectorMapRangeNode */

impl ShaderNodeClass for VectorMapRangeNode {
    fn expand(&self, _graph: &mut ShaderGraph, _node: usize) {}

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        if self.range_type != NODE_MAP_RANGE_LINEAR {
            return false;
        }
        !node.is_linked("From_Min_FLOAT3")
            && !node.is_linked("From_Max_FLOAT3")
            && !node.is_linked("To_Min_FLOAT3")
            && !node.is_linked("To_Max_FLOAT3")
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeVectorMapRange {
            range_type: self.range_type,
            use_clamp: self.use_clamp as _,
            value: compiler.input_float3("Vector"),
            from_min: compiler.input_float3("From_Min_FLOAT3"),
            from_max: compiler.input_float3("From_Max_FLOAT3"),
            to_min: compiler.input_float3("To_Min_FLOAT3"),
            to_max: compiler.input_float3("To_Max_FLOAT3"),
            steps: compiler.input_float3("Steps_FLOAT3"),
            result_offset: compiler.output("Vector"),
            ..Default::default()
        };
        compiler.add_node(NODE_VECTOR_MAP_RANGE, &data);
    }
}

/* ClampNode */

impl ShaderNodeClass for ClampNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            if self.clamp_type == NODE_CLAMP_RANGE && (self.min > self.max) {
                folder.make_constant(clamp(self.value, self.max, self.min));
            } else {
                folder.make_constant(clamp(self.value, self.min, self.max));
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeClamp {
            clamp_type: self.clamp_type,
            min: compiler.input_float("Min"),
            max: compiler.input_float("Max"),
            value: compiler.input_float("Value"),
            result_offset: compiler.output("Result"),
            ..Default::default()
        };
        compiler.add_node(NODE_CLAMP, &data);
    }
}

/* OutputAOVNode */

impl ShaderNodeClass for OutputAOVNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::OutputAov
    }

    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, scene: &dyn GraphScene) {
        let (offset, is_color) = scene
            .get_aov_offset(&self.name)
            .unwrap_or((-1, self.is_color));
        let class = graph.get_mut::<OutputAOVNode>(node);
        class.offset = offset;
        class.is_color = is_color;

        if offset == -1 || is_color {
            graph.disconnect(graph.input(node, "Value"));
        }
        if offset == -1 || !is_color {
            graph.disconnect(graph.input(node, "Color"));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        assert!(self.offset >= 0);

        if self.is_color {
            let data = SVMNodeAOVColor {
                aov_offset: self.offset,
                color: compiler.input_float3("Color"),
            };
            compiler.add_node(NODE_AOV_COLOR, &data);
        } else {
            let data = SVMNodeAOVValue {
                aov_offset: self.offset,
                value: compiler.input_float("Value"),
            };
            compiler.add_node(NODE_AOV_VALUE, &data);
        }
    }

    fn equals(&self, _node: &ShaderNode, _other: &ShaderNode) -> bool {
        false
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}

/* MathNode */

impl ShaderNodeClass for MathNode {
    fn expand(&self, graph: &mut ShaderGraph, node: usize) {
        if self.use_clamp {
            let result_out = graph.output(node, "Value");
            if !graph.out_socket(result_out).links.is_empty() {
                let clamp_node = graph.create_node(ClampNode::default());
                graph
                    .get_mut::<ClampNode>(clamp_node)
                    .set_clamp_type(NODE_CLAMP_MINMAX);
                graph.get_mut::<ClampNode>(clamp_node).set_min(0.0);
                graph.get_mut::<ClampNode>(clamp_node).set_max(1.0);
                let to = graph.output(clamp_node, "Result");
                graph.relink_output(result_out, Some(to));
                let to = graph.input(clamp_node, "Value");
                graph.connect(result_out, to);
            }
        }
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(svm_math(
                self.math_type,
                self.value1,
                self.value2,
                self.value3,
            ));
        } else {
            folder.fold_math(self.math_type);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        match self.math_type {
            NODE_MATH_ADD | NODE_MATH_SUBTRACT | NODE_MATH_MULTIPLY | NODE_MATH_MULTIPLY_ADD => {}
            NODE_MATH_DIVIDE => return !node.is_linked("Value2"),
            _ => return false,
        }

        node.inputs
            .iter()
            .filter(|input| input.link.is_some())
            .count()
            <= 1
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeMath {
            math_type: self.math_type,
            value1: compiler.input_float("Value1"),
            value2: compiler.input_float("Value2"),
            value3: compiler.input_float("Value3"),
            result_offset: compiler.output("Value"),
            ..Default::default()
        };
        compiler.add_node(NODE_MATH, &data);
    }
}

/* BooleanMathNode */

impl ShaderNodeClass for BooleanMathNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        /* In the future this could constant fold for e.g. the AND operation when the first input is
         * false, even if the second input is not constant.*/
        if folder.all_inputs_constant() {
            folder.make_constant(svm_boolean_math(
                self.math_type,
                self.boolean1,
                self.boolean2,
            ));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeBooleanMath {
            math_type: self.math_type,
            value1: compiler.input_int("Boolean1"),
            value2: compiler.input_int("Boolean2"),
            result_offset: compiler.output("Boolean"),
            ..Default::default()
        };
        compiler.add_node(NODE_BOOLEAN_MATH, &data);
    }
}

/* IntegerMathNode */

impl ShaderNodeClass for IntegerMathNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            folder.make_constant(svm_integer_math(
                self.math_type,
                self.value1,
                self.value2,
                self.value3,
            ));
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeIntegerMath {
            math_type: self.math_type,
            value1: compiler.input_int("Value1"),
            value2: compiler.input_int("Value2"),
            value3: compiler.input_int("Value3"),
            result_offset: compiler.output("Value"),
            ..Default::default()
        };
        compiler.add_node(NODE_INTEGER_MATH, &data);
    }
}

/* VectorMathNode */

impl ShaderNodeClass for VectorMathNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        let mut value = 0.0;
        let mut vector = zero_float3();

        if folder.all_inputs_constant() {
            svm_vector_math(
                &mut value,
                &mut vector,
                self.math_type,
                self.vector1,
                self.vector2,
                self.vector3,
                self.scale,
            );
            if folder.output_is("Value") {
                folder.make_constant(value);
            } else if folder.output_is("Vector") {
                folder.make_constant(vector);
            }
        } else {
            folder.fold_vector_math(self.math_type);
        }
    }

    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        match self.math_type {
            NODE_VECTOR_MATH_ADD
            | NODE_VECTOR_MATH_SUBTRACT
            | NODE_VECTOR_MATH_MULTIPLY
            | NODE_VECTOR_MATH_MULTIPLY_ADD => {}
            NODE_VECTOR_MATH_DIVIDE => return !node.is_linked("Vector2"),
            _ => return false,
        }

        node.inputs
            .iter()
            .filter(|input| input.link.is_some())
            .count()
            <= 1
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeVectorMath {
            math_type: self.math_type,
            a: compiler.input_float3("Vector1"),
            b: compiler.input_float3("Vector2"),
            c: compiler.input_float3("Vector3"),
            param1: compiler.input_float("Scale"),
            value_offset: compiler.output("Value"),
            vector_offset: compiler.output("Vector"),
            ..Default::default()
        };
        compiler.add_node(NODE_VECTOR_MATH, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_VECTOR_MATH
    }
}

/* VectorRotateNode */

impl ShaderNodeClass for VectorRotateNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeVectorRotate {
            rotate_type: self.rotate_type,
            vector: compiler.input_float3("Vector"),
            center: compiler.input_float3("Center"),
            axis: compiler.input_float3("Axis"),
            rotation: compiler.input_float3("Rotation"),
            angle: compiler.input_float("Angle"),
            invert: self.invert as _,
            result_offset: compiler.output("Vector"),
            ..Default::default()
        };
        compiler.add_node(NODE_VECTOR_ROTATE, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_VECTOR_ROTATE
    }
}

/* VectorTransformNode */

impl ShaderNodeClass for VectorTransformNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeVectorTransform {
            transform_type: self.transform_type,
            convert_from: self.convert_from,
            convert_to: self.convert_to,
            vector_in: compiler.input_float3("Vector"),
            vector_out_offset: compiler.output("Vector"),
            ..Default::default()
        };
        compiler.add_node(NODE_VECTOR_TRANSFORM, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_VECTOR_TRANSFORM
    }
}

/* BumpNode */

impl ShaderNodeClass for BumpNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::Bump
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeSetBump {
            scale: compiler.input_float("Distance"),
            strength: compiler.input_float("Strength"),
            bump_filter_width: self.filter_width,
            normal_offset: compiler.input_link("Normal"),
            invert: self.invert as _,
            use_object_space: self.use_object_space as _,
            center_offset: compiler.input_link("SampleCenter"),
            dx_offset: compiler.input_link("SampleX"),
            dy_offset: compiler.input_link("SampleY"),
            out_offset: compiler.output("Normal"),
            bump_state_offset: compiler.get_bump_state_offset(),
        };
        compiler.add_node(NODE_SET_BUMP, &data);
    }

    fn constant_fold(&self, folder: &mut ConstantFolder) {
        let normal_in = folder.input("Normal");

        if !folder.is_linked("Height") {
            if folder.graph.link(normal_in).is_none() {
                let geom = folder.graph.create_node(GeometryNode::default());
                let normal = folder.graph.output(geom, "Normal");
                folder.bypass(normal);
            } else {
                let link = folder.graph.link(normal_in).expect("the input is linked");
                folder.bypass(link);
            }
        }

        /* TODO(sergey): Ignore bump with zero strength. */
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_BUMP
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* RGBCurvesNode */

impl ShaderNodeClass for RGBCurvesNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        curves_constant_fold!(self, folder, "Color");
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        curves_compile!(self, compiler, "Color");
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CURVES
    }
}

/* VectorCurvesNode */

impl ShaderNodeClass for VectorCurvesNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        curves_constant_fold!(self, folder, "Vector");
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        curves_compile!(self, compiler, "Vector");
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CURVES
    }
}

/* FloatCurveNode */

impl ShaderNodeClass for FloatCurveNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        /* evaluate fully constant node */
        if folder.all_inputs_constant() {
            if self.curve.len() == 0 {
                return;
            }

            let pos = (self.value - self.min_x) / (self.max_x - self.min_x);
            let result = float_ramp_lookup(
                &self.curve,
                pos,
                true,
                self.extrapolate,
                self.curve.len() as i32,
            );

            folder.make_constant(self.value + self.fac * (result - self.value));
        }
        /* remove no-op node */
        else if !folder.is_linked("Factor") && self.fac == 0.0 {
            /* link is not null because otherwise all inputs are constant */
            let link = folder
                .graph
                .link(folder.input("Value"))
                .expect("the input is linked");
            folder.bypass(link);
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        if self.curve.len() == 0 {
            return;
        }

        let data = SVMNodeFloatCurve {
            fac: compiler.input_float("Factor"),
            value_in: compiler.input_float("Value"),
            min_x: self.min_x,
            max_x: self.max_x,
            table_size: self.curve.len() as u32,
            extrapolate: self.extrapolate as _,
            out_offset: compiler.output("Value"),
            ..Default::default()
        };
        compiler.add_node(NODE_FLOAT_CURVE, &data);
        for i in 0..self.curve.len() {
            compiler.add_node_data_float(self.curve[i]);
        }
    }
}

/* RGBRampNode */

impl ShaderNodeClass for RGBRampNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if self.ramp.len() == 0 || self.ramp.len() != self.ramp_alpha.len() {
            return;
        }

        if folder.all_inputs_constant() {
            let f = clamp(self.fac, 0.0, 1.0) * (self.ramp.len() as i32 - 1) as f32;

            /* clamp int as well in case of NaN */
            let i = clamp(float_to_int(f), 0, self.ramp.len() as i32 - 1);
            let t = f - i as f32;

            let use_lerp = self.interpolate && t > 0.0;

            if folder.output_is("Color") {
                let color = rgb_ramp_lookup(
                    &self.ramp,
                    self.fac,
                    use_lerp,
                    false,
                    self.ramp.len() as i32,
                );
                folder.make_constant(color);
            } else if folder.output_is("Alpha") {
                let alpha = float_ramp_lookup(
                    &self.ramp_alpha,
                    self.fac,
                    use_lerp,
                    false,
                    self.ramp_alpha.len() as i32,
                );
                folder.make_constant(alpha);
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        if self.ramp.len() == 0 || self.ramp.len() != self.ramp_alpha.len() {
            return;
        }

        let data = SVMNodeRGBRamp {
            table_size: self.ramp.len() as u32,
            fac: compiler.input_float("Fac"),
            interpolate: self.interpolate as _,
            color_offset: compiler.output("Color"),
            alpha_offset: compiler.output("Alpha"),
            ..Default::default()
        };
        compiler.add_node(NODE_RGB_RAMP, &data);
        for i in 0..self.ramp.len() {
            compiler.add_node_data_float4(make_float4_3(self.ramp[i].into(), self.ramp_alpha[i]));
        }
    }
}

/* SetNormalNode */

impl ShaderNodeClass for SetNormalNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeClosureSetNormal {
            direction_offset: compiler.input_link("Direction"),
            normal_offset: compiler.output("Normal"),
            ..Default::default()
        };
        compiler.add_node(NODE_CLOSURE_SET_NORMAL, &data);
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_CLOSURE_SET_NORMAL
    }
}

/* NormalMapNode */

impl ShaderNodeClass for NormalMapNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() && self.space == NODE_NORMAL_MAP_TANGENT {
            if self.attribute.is_empty() {
                /* We don't need the UV ourselves, but we need to compute the tangent from it. */
                attributes.add(ATTR_STD_UV);
                if self.base == NODE_NORMAL_MAP_BASE_DISPLACED {
                    attributes.add(ATTR_STD_UV_TANGENT);
                    attributes.add(ATTR_STD_UV_TANGENT_SIGN);
                } else {
                    attributes.add(ATTR_STD_UV_TANGENT_UNDISPLACED);
                    attributes.add(ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED);
                    attributes.add(ATTR_STD_NORMAL_UNDISPLACED);
                }
            } else {
                attributes.add_name(&self.attribute);
                if self.base == NODE_NORMAL_MAP_BASE_DISPLACED {
                    attributes.add_name(&suffix(&self.attribute, ".tangent"));
                    attributes.add_name(&suffix(&self.attribute, ".tangent_sign"));
                } else {
                    attributes.add_name(&suffix(&self.attribute, ".undisplaced_tangent"));
                    attributes.add_name(&suffix(&self.attribute, ".undisplaced_tangent_sign"));
                    attributes.add(ATTR_STD_NORMAL_UNDISPLACED);
                }
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let mut attr_id = 0;
        let mut attr_sign_id = 0;

        if self.space == NODE_NORMAL_MAP_TANGENT {
            if self.attribute.is_empty() {
                if self.base == NODE_NORMAL_MAP_BASE_DISPLACED {
                    attr_id = compiler.attribute(ATTR_STD_UV_TANGENT);
                    attr_sign_id = compiler.attribute(ATTR_STD_UV_TANGENT_SIGN);
                } else {
                    attr_id = compiler.attribute(ATTR_STD_UV_TANGENT_UNDISPLACED);
                    attr_sign_id = compiler.attribute(ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED);
                }
            } else {
                if self.base == NODE_NORMAL_MAP_BASE_DISPLACED {
                    attr_id = compiler.attribute_name(&suffix(&self.attribute, ".tangent"));
                    attr_sign_id =
                        compiler.attribute_name(&suffix(&self.attribute, ".tangent_sign"));
                } else {
                    attr_id =
                        compiler.attribute_name(&suffix(&self.attribute, ".undisplaced_tangent"));
                    attr_sign_id = compiler
                        .attribute_name(&suffix(&self.attribute, ".undisplaced_tangent_sign"));
                }
            }
        }

        let data = SVMNodeNormalMap {
            space: self.space,
            invert_green: if self.convention == NODE_NORMAL_MAP_CONVENTION_DIRECTX {
                1
            } else {
                0
            },
            use_original_base: if self.base == NODE_NORMAL_MAP_BASE_ORIGINAL {
                1
            } else {
                0
            },
            attr: attr_id,
            attr_sign: attr_sign_id,
            color: compiler.input_float3("Color"),
            strength: compiler.input_float("Strength"),
            normal_offset: compiler.output("Normal"),
            ..Default::default()
        };
        compiler.add_node(NODE_NORMAL_MAP, &data);
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* RadialTilingNode */

impl ShaderNodeClass for RadialTilingNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeRadialTiling {
            vector: compiler.input_float3("Vector"),
            r_gon_sides: compiler.input_float("Sides"),
            r_gon_roundness: compiler.input_float("Roundness"),
            normalize_r_gon_parameter: self.use_normalize as _,
            segment_coordinates_offset: compiler.output("Segment Coordinates"),
            segment_id_offset: compiler.output("Segment ID"),
            max_unit_parameter_offset: compiler.output("Segment Width"),
            x_axis_A_angle_bisector_offset: compiler.output("Segment Rotation"),
            ..Default::default()
        };
        compiler.add_node(NODE_RADIAL_TILING, &data);
    }
}

/* TangentNode */

impl ShaderNodeClass for TangentNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() {
            if self.direction_type == NODE_TANGENT_UVMAP {
                if self.attribute.is_empty() {
                    /* We don't need the UV ourselves, but we need to compute the tangent from it. */
                    attributes.add(ATTR_STD_UV);
                    attributes.add(ATTR_STD_UV_TANGENT);
                } else {
                    attributes.add_name(&self.attribute);
                    attributes.add_name(&suffix(&self.attribute, ".tangent"));
                }
            } else {
                attributes.add(ATTR_STD_GENERATED);
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let attr;

        if self.direction_type == NODE_TANGENT_UVMAP {
            if self.attribute.is_empty() {
                attr = compiler.attribute(ATTR_STD_UV_TANGENT);
            } else {
                attr = compiler.attribute_name(&suffix(&self.attribute, ".tangent"));
            }
        } else {
            attr = compiler.attribute(ATTR_STD_GENERATED);
        }

        let data = SVMNodeTangent {
            direction_type: self.direction_type,
            axis: self.axis,
            attr,
            tangent_offset: compiler.output("Tangent"),
            ..Default::default()
        };
        compiler.add_node(NODE_TANGENT, &data);
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }

    fn shader_node_type(&self, _node: &ShaderNode) -> ShaderNodeType {
        NODE_TANGENT
    }
}

/* BevelNode */

impl ShaderNodeClass for BevelNode {
    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeBevel {
            radius: compiler.input_float("Radius"),
            num_samples: self.samples as u8,
            normal_offset: compiler.input_link("Normal"),
            out_offset: compiler.output("Normal"),
            ..Default::default()
        };
        compiler.add_node(NODE_BEVEL, &data);
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_RAYTRACE
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* DisplacementNode */

impl ShaderNodeClass for DisplacementNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            if (self.height - self.midlevel == 0.0) || (self.scale == 0.0) {
                folder.make_zero();
            }
        }
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeDisplacement {
            space: self.space,
            height: compiler.input_float("Height"),
            midlevel: compiler.input_float("Midlevel"),
            scale: compiler.input_float("Scale"),
            normal_offset: compiler.input_link("Normal"),
            out_offset: compiler.output("Displacement"),
            ..Default::default()
        };
        compiler.add_node(NODE_DISPLACEMENT, &data);
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_BUMP
    }
}

/* VectorDisplacementNode */

impl ShaderNodeClass for VectorDisplacementNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        if folder.all_inputs_constant() {
            if (self.vector == zero_float3() && self.midlevel == 0.0) || (self.scale == 0.0) {
                folder.make_zero();
            }
        }
    }

    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if shader.has_surface_link() && self.space == NODE_NORMAL_MAP_TANGENT {
            if self.attribute.is_empty() {
                attributes.add(ATTR_STD_UV);
                attributes.add(ATTR_STD_UV_TANGENT_UNDISPLACED);
                attributes.add(ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED);
            } else {
                attributes.add_name(&self.attribute);
                attributes.add_name(&suffix(&self.attribute, ".undisplaced_tangent"));
                attributes.add_name(&suffix(&self.attribute, ".undisplaced_tangent_sign"));
            }
        }

        node.default_attributes(shader, attributes);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let mut attr = 0;
        let mut attr_sign = 0;

        if self.space == NODE_NORMAL_MAP_TANGENT {
            if self.attribute.is_empty() {
                attr = compiler.attribute(ATTR_STD_UV_TANGENT_UNDISPLACED);
                attr_sign = compiler.attribute(ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED);
            } else {
                attr = compiler.attribute_name(&suffix(&self.attribute, ".undisplaced_tangent"));
                attr_sign =
                    compiler.attribute_name(&suffix(&self.attribute, ".undisplaced_tangent_sign"));
            }
        }

        let data = SVMNodeVectorDisplacement {
            space: self.space,
            vector: compiler.input_float3("Vector"),
            midlevel: compiler.input_float("Midlevel"),
            scale: compiler.input_float("Scale"),
            attr,
            attr_sign,
            displacement_offset: compiler.output("Displacement"),
            ..Default::default()
        };
        compiler.add_node(NODE_VECTOR_DISPLACEMENT, &data);
    }

    fn get_feature(&self, _node: &ShaderNode) -> u64 {
        KERNEL_FEATURE_NODE_BUMP
    }

    fn has_attribute_dependency(&self) -> bool {
        true
    }
}

/* SceneTimeNode */

impl ShaderNodeClass for SceneTimeNode {
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::SceneTime
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let data = SVMNodeSceneTime {
            seconds_out: compiler.output("Seconds"),
            frame_out: compiler.output("Frame"),
            ..Default::default()
        };
        compiler.add_node(NODE_SCENE_TIME, &data);
    }
}

/* VertexColorNode */

impl ShaderNodeClass for VertexColorNode {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        if !(!node.is_used("Color") && !node.is_used("Alpha")) {
            if !self.layer_name.is_empty() {
                attributes.add_name_or_standard(&self.layer_name);
            } else {
                attributes.add(ATTR_STD_VERTEX_COLOR);
            }
        }
        node.default_attributes(shader, attributes);
    }

    fn expand(&self, graph: &mut ShaderGraph, node: usize) {
        /* Replace with an attribute node, which has the same functionality. */
        let color_out = graph.output(node, "Color");
        let alpha_out = graph.output(node, "Alpha");
        if graph.out_socket(color_out).links.is_empty()
            && graph.out_socket(alpha_out).links.is_empty()
        {
            return;
        }

        let attr = graph.create_node(AttributeNode::default());
        graph
            .get_mut::<AttributeNode>(attr)
            .set_attribute(if self.layer_name.is_empty() {
                Attribute::standard_name(ATTR_STD_VERTEX_COLOR).into()
            } else {
                self.layer_name.clone()
            });
        graph
            .get_mut::<AttributeNode>(attr)
            .set_missing(zero_float3());
        graph.get_mut::<AttributeNode>(attr).set_missing_alpha(0.0);

        let to = graph.output(attr, "Color");
        graph.relink_output(color_out, Some(to));
        let to = graph.output(attr, "Alpha");
        graph.relink_output(alpha_out, Some(to));
    }

    fn compile(&self, _compiler: &mut SVMCompiler) {}

    fn has_attribute_dependency(&self) -> bool {
        true
    }

    fn has_spatial_varying(&self) -> bool {
        true
    }
}

/* ValueNode */

impl ShaderNodeClass for ValueNode {
    fn constant_fold(&self, folder: &mut ConstantFolder) {
        folder.make_constant(self.value);
    }

    fn compile(&self, compiler: &mut SVMCompiler) {
        let offset = compiler.output("Value");
        compiler.add_value_node(self.value, offset);
    }

    fn is_linear_operation(&self, _node: &ShaderNode) -> bool {
        true
    }
}
