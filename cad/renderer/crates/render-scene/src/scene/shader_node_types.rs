/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/shader_nodes.h` and of the definitions (`NODE_DEFINE`) in `scene/shader_nodes.cpp`: which nodes there
//! are, their settings, inputs and outputs. What they do is in `shader_nodes.rs`.
//!
//! Left out: nodes for hair and point clouds, scripts (OSL). [`create`] does not know them, so files that use them are
//! refused by the reader.

use std::sync::LazyLock;

use render_kernel::svm::types::*;
use render_kernel::types_image::*;
use render_math::*;

use super::shader_graph::ShaderNodeClass;
use crate::graph::{
    Node, NodeBase, NodeKind, NodeType, SocketType, SocketValues, Type, UString, Value, ValueRef,
    node_define, node_enum,
};

/* Builtin colorspaces (util/colorspace.cpp). */
pub const U_COLORSPACE_AUTO: &str = "";
pub const U_COLORSPACE_DATA: &str = "data";
pub const U_COLORSPACE_SCENE_LINEAR: &str = "scene_linear";
pub const U_COLORSPACE_SCENE_LINEAR_SRGB: &str = "scene_linear_srgb";
pub const U_COLORSPACE_SRGB: &str = "__builtin_srgb";

/// What the shader compiler gets for an image it asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaderImage {
    /// `ImageHandle::kernel_id`
    pub kernel_id: i32,
    /// `ImageMetaData::is_compressible_as_srgb`
    pub is_compressible_as_srgb: bool,
    /// The image has tiles and mipmaps, and the texture cache is used: the texture node must know how large a pixel is.
    pub need_derivatives: bool,
}

/* Texture Mapping */

pub type TextureMappingType = u32;
pub type TextureMappingAxis = u32;
pub type TextureMappingProjection = u32;

node_enum! {
    static MAPPING_AXIS:
        "none" => TextureMapping::NONE, "x" => TextureMapping::X, "y" => TextureMapping::Y, "z" => TextureMapping::Z
}
node_enum! {
    static TEXTURE_MAPPING_TYPE:
        "point" => TextureMapping::POINT,
        "texture" => TextureMapping::TEXTURE,
        "vector" => TextureMapping::VECTOR,
        "normal" => TextureMapping::NORMAL
}
node_enum! {
    static TEXTURE_MAPPING_PROJECTION:
        "flat" => TextureMapping::FLAT,
        "cube" => TextureMapping::CUBE,
        "tube" => TextureMapping::TUBE,
        "sphere" => TextureMapping::SPHERE
}

node_define! {
    pub struct TextureMapping {
        SOCKET_POINT(translation, "Translation", zero_float3());
        SOCKET_VECTOR(rotation, "Rotation", zero_float3());
        SOCKET_VECTOR(scale, "Scale", one_float3());

        SOCKET_VECTOR(min, "Min", make_float3(-f32::MAX, -f32::MAX, -f32::MAX));
        SOCKET_VECTOR(max, "Max", make_float3(f32::MAX, f32::MAX, f32::MAX));
        SOCKET_BOOLEAN(use_minmax, "Use Min Max", false);

        SOCKET_ENUM(x_mapping: TextureMappingAxis, "x_mapping", MAPPING_AXIS, TextureMapping::X);
        SOCKET_ENUM(y_mapping: TextureMappingAxis, "y_mapping", MAPPING_AXIS, TextureMapping::Y);
        SOCKET_ENUM(z_mapping: TextureMappingAxis, "z_mapping", MAPPING_AXIS, TextureMapping::Z);

        SOCKET_ENUM(r#type: TextureMappingType, "Type", TEXTURE_MAPPING_TYPE, TextureMapping::TEXTURE);
        SOCKET_ENUM(projection: TextureMappingProjection, "Projection", TEXTURE_MAPPING_PROJECTION, TextureMapping::FLAT);
    }
}

impl TextureMapping {
    pub const POINT: TextureMappingType = 0;
    pub const TEXTURE: TextureMappingType = 1;
    pub const VECTOR: TextureMappingType = 2;
    pub const NORMAL: TextureMappingType = 3;

    pub const NONE: TextureMappingAxis = 0;
    pub const X: TextureMappingAxis = 1;
    pub const Y: TextureMappingAxis = 2;
    pub const Z: TextureMappingAxis = 3;

    pub const FLAT: TextureMappingProjection = 0;
    pub const CUBE: TextureMappingProjection = 1;
    pub const TUBE: TextureMappingProjection = 2;
    pub const SPHERE: TextureMappingProjection = 3;
}

/// Extra output of [`RaycastNode`]: an attribute at the point that was hit.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeOutput {
    pub attribute_name: UString,
    pub attribute_output_type: AttributeOutputType,
    pub socket_id: UString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeOutputType {
    Float3,
    Float,
    FloatAlpha,
}

/* Nodes */

node_enum! {
    pub static IMAGE_TEXTURE_ALPHA_TYPE:
        "auto" => IMAGE_ALPHA_AUTO,
        "unassociated" => IMAGE_ALPHA_UNASSOCIATED,
        "associated" => IMAGE_ALPHA_ASSOCIATED,
        "channel_packed" => IMAGE_ALPHA_CHANNEL_PACKED,
        "ignore" => IMAGE_ALPHA_IGNORE
}

node_enum! {
    pub static IMAGE_TEXTURE_INTERPOLATION:
        "closest" => INTERPOLATION_CLOSEST,
        "linear" => INTERPOLATION_LINEAR,
        "cubic" => INTERPOLATION_CUBIC,
        "smart" => INTERPOLATION_SMART
}

node_enum! {
    pub static IMAGE_TEXTURE_EXTENSION:
        "periodic" => EXTENSION_REPEAT,
        "clamp" => EXTENSION_EXTEND,
        "black" => EXTENSION_CLIP,
        "mirror" => EXTENSION_MIRROR
}

node_enum! {
    pub static IMAGE_TEXTURE_PROJECTION:
        "flat" => NODE_IMAGE_PROJ_FLAT,
        "box" => NODE_IMAGE_PROJ_BOX,
        "sphere" => NODE_IMAGE_PROJ_SPHERE,
        "tube" => NODE_IMAGE_PROJ_TUBE
}

node_define! {
    pub struct ImageTextureNode: "image_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_STRING(filename, "Filename", UString::new());
        SOCKET_STRING(colorspace, "Colorspace", U_COLORSPACE_AUTO.into());
        SOCKET_ENUM(alpha_type: ImageAlphaType, "Alpha Type", IMAGE_TEXTURE_ALPHA_TYPE, IMAGE_ALPHA_AUTO);
        SOCKET_ENUM(interpolation: InterpolationType, "Interpolation", IMAGE_TEXTURE_INTERPOLATION, INTERPOLATION_LINEAR);
        SOCKET_ENUM(extension: ExtensionType, "Extension", IMAGE_TEXTURE_EXTENSION, EXTENSION_REPEAT);
        SOCKET_ENUM(projection: NodeImageProjection, "Projection", IMAGE_TEXTURE_PROJECTION, NODE_IMAGE_PROJ_FLAT);
        SOCKET_FLOAT(projection_blend, "Projection Blend", 0.0);
        SOCKET_INT_ARRAY(tiles, "Tiles", Vec::new());
        SOCKET_BOOLEAN(animated, "Animated", false);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_UV);
        SOCKET_IN_COLOR(missing, "Missing", IMAGE_MISSING_RGB);
        SOCKET_IN_FLOAT(missing_alpha, "Missing Alpha", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
    }
    fields {
        /// Set while compiling.
        image: Option<ShaderImage> = None,
    }
}

node_enum! {
    pub static ENVIRONMENT_TEXTURE_ALPHA_TYPE:
        "auto" => IMAGE_ALPHA_AUTO,
        "unassociated" => IMAGE_ALPHA_UNASSOCIATED,
        "associated" => IMAGE_ALPHA_ASSOCIATED,
        "channel_packed" => IMAGE_ALPHA_CHANNEL_PACKED,
        "ignore" => IMAGE_ALPHA_IGNORE
}

node_enum! {
    pub static ENVIRONMENT_TEXTURE_INTERPOLATION:
        "closest" => INTERPOLATION_CLOSEST,
        "linear" => INTERPOLATION_LINEAR,
        "cubic" => INTERPOLATION_CUBIC,
        "smart" => INTERPOLATION_SMART
}

node_enum! {
    pub static ENVIRONMENT_TEXTURE_PROJECTION:
        "equirectangular" => NODE_ENVIRONMENT_EQUIRECTANGULAR,
        "mirror_ball" => NODE_ENVIRONMENT_MIRROR_BALL
}

node_define! {
    pub struct EnvironmentTextureNode: "environment_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_STRING(filename, "Filename", UString::new());
        SOCKET_STRING(colorspace, "Colorspace", U_COLORSPACE_AUTO.into());
        SOCKET_ENUM(alpha_type: ImageAlphaType, "Alpha Type", ENVIRONMENT_TEXTURE_ALPHA_TYPE, IMAGE_ALPHA_AUTO);
        SOCKET_ENUM(interpolation: InterpolationType, "Interpolation", ENVIRONMENT_TEXTURE_INTERPOLATION, INTERPOLATION_LINEAR);
        SOCKET_ENUM(projection: NodeEnvironmentProjection, "Projection", ENVIRONMENT_TEXTURE_PROJECTION, NODE_ENVIRONMENT_EQUIRECTANGULAR);
        SOCKET_BOOLEAN(animated, "Animated", false);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_POSITION);
        SOCKET_IN_COLOR(missing, "Missing", IMAGE_MISSING_RGB);
        SOCKET_IN_FLOAT(missing_alpha, "Missing Alpha", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
    }
    fields {
        /// Set while compiling.
        image: Option<ShaderImage> = None,
    }
}

node_enum! {
    pub static SKY_TEXTURE_TYPE:
        "preetham" => NODE_SKY_PREETHAM,
        "hosek_wilkie" => NODE_SKY_HOSEK,
        "single_scattering" => NODE_SKY_SINGLE_SCATTERING,
        "multiple_scattering" => NODE_SKY_MULTIPLE_SCATTERING
}

node_define! {
    pub struct SkyTextureNode: "sky_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(sky_type: NodeSkyType, "Type", SKY_TEXTURE_TYPE, NODE_SKY_MULTIPLE_SCATTERING);
        /* Nishita parameters. */
        SOCKET_BOOLEAN(sun_disc, "Sun Disc", true);
        SOCKET_FLOAT(sun_size, "Sun Size", 0.009512);
        SOCKET_FLOAT(sun_intensity, "Sun Intensity", 1.0);
        SOCKET_FLOAT(sun_elevation, "Sun Elevation", 15.0 * M_PI_F / 180.0);
        SOCKET_FLOAT(sun_rotation, "Sun Rotation", 0.0);
        SOCKET_FLOAT(altitude, "Altitude", 100.0);
        SOCKET_FLOAT(air_density, "Air", 1.0);
        SOCKET_FLOAT(aerosol_density, "Aerosol", 1.0);
        SOCKET_FLOAT(ozone_density, "Ozone", 1.0);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_OUT_COLOR(color, "Color");
        /* Legacy parameters. */
        SOCKET_VECTOR(sun_direction, "Sun Direction", make_float3(0.0, 0.0, 1.0));
        SOCKET_FLOAT(turbidity, "Turbidity", 2.2);
        SOCKET_FLOAT(ground_albedo, "Ground Albedo", 0.3);
    }
    fields {
        /// Set while compiling.
        image: Option<ShaderImage> = None,
    }
}

node_enum! {
    pub static GRADIENT_TEXTURE_TYPE:
        "linear" => NODE_BLEND_LINEAR,
        "quadratic" => NODE_BLEND_QUADRATIC,
        "easing" => NODE_BLEND_EASING,
        "diagonal" => NODE_BLEND_DIAGONAL,
        "radial" => NODE_BLEND_RADIAL,
        "quadratic_sphere" => NODE_BLEND_QUADRATIC_SPHERE,
        "spherical" => NODE_BLEND_SPHERICAL
}

node_define! {
    pub struct GradientTextureNode: "gradient_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(gradient_type: NodeGradientType, "Type", GRADIENT_TEXTURE_TYPE, NODE_BLEND_LINEAR);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_enum! {
    pub static NOISE_TEXTURE_DIMENSIONS:
        "1D" => 1,
        "2D" => 2,
        "3D" => 3,
        "4D" => 4
}

node_enum! {
    pub static NOISE_TEXTURE_TYPE:
        "multifractal" => NODE_NOISE_MULTIFRACTAL,
        "fBM" => NODE_NOISE_FBM,
        "hybrid_multifractal" => NODE_NOISE_HYBRID_MULTIFRACTAL,
        "ridged_multifractal" => NODE_NOISE_RIDGED_MULTIFRACTAL,
        "hetero_terrain" => NODE_NOISE_HETERO_TERRAIN
}

node_define! {
    pub struct NoiseTextureNode: "noise_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(dimensions: i32, "Dimensions", NOISE_TEXTURE_DIMENSIONS, 3);
        SOCKET_ENUM(r#type: NodeNoiseType, "Type", NOISE_TEXTURE_TYPE, NODE_NOISE_FBM);
        SOCKET_BOOLEAN(use_normalize, "Normalize", true);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_FLOAT(w, "W", 0.0);
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_IN_FLOAT(detail, "Detail", 2.0);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.5);
        SOCKET_IN_FLOAT(lacunarity, "Lacunarity", 2.0);
        SOCKET_IN_FLOAT(offset, "Offset", 0.0);
        SOCKET_IN_FLOAT(gain, "Gain", 1.0);
        SOCKET_IN_FLOAT(distortion, "Distortion", 0.0);
        SOCKET_OUT_FLOAT(fac, "Fac");
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_enum! {
    pub static GABOR_TEXTURE_TYPE:
        "2D" => NODE_GABOR_TYPE_2D,
        "3D" => NODE_GABOR_TYPE_3D
}

node_define! {
    pub struct GaborTextureNode: "gabor_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(r#type: NodeGaborType, "Type", GABOR_TEXTURE_TYPE, NODE_GABOR_TYPE_2D);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_FLOAT(scale, "Scale", 5.0);
        SOCKET_IN_FLOAT(frequency, "Frequency", 2.0);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 1.0);
        SOCKET_IN_FLOAT(orientation_2d, "Orientation 2D", M_PI_F / 4.0);
        SOCKET_IN_VECTOR(orientation_3d, "Orientation 3D", make_float3(M_SQRT2_F, M_SQRT2_F, 0.0));
        SOCKET_OUT_FLOAT(value, "Value");
        SOCKET_OUT_FLOAT(phase, "Phase");
        SOCKET_OUT_FLOAT(intensity, "Intensity");
    }
}

node_enum! {
    pub static VORONOI_TEXTURE_DIMENSIONS:
        "1D" => 1,
        "2D" => 2,
        "3D" => 3,
        "4D" => 4
}

node_enum! {
    pub static VORONOI_TEXTURE_METRIC:
        "euclidean" => NODE_VORONOI_EUCLIDEAN,
        "manhattan" => NODE_VORONOI_MANHATTAN,
        "chebychev" => NODE_VORONOI_CHEBYCHEV,
        "minkowski" => NODE_VORONOI_MINKOWSKI
}

node_enum! {
    pub static VORONOI_TEXTURE_FEATURE:
        "f1" => NODE_VORONOI_F1,
        "f2" => NODE_VORONOI_F2,
        "smooth_f1" => NODE_VORONOI_SMOOTH_F1,
        "distance_to_edge" => NODE_VORONOI_DISTANCE_TO_EDGE,
        "n_sphere_radius" => NODE_VORONOI_N_SPHERE_RADIUS
}

node_define! {
    pub struct VoronoiTextureNode: "voronoi_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(dimensions: i32, "Dimensions", VORONOI_TEXTURE_DIMENSIONS, 3);
        SOCKET_ENUM(metric: NodeVoronoiDistanceMetric, "Distance Metric", VORONOI_TEXTURE_METRIC, NODE_VORONOI_EUCLIDEAN);
        SOCKET_ENUM(feature: NodeVoronoiFeature, "Feature", VORONOI_TEXTURE_FEATURE, NODE_VORONOI_F1);
        SOCKET_BOOLEAN(use_normalize, "Normalize", false);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_FLOAT(w, "W", 0.0);
        SOCKET_IN_FLOAT(scale, "Scale", 5.0);
        SOCKET_IN_FLOAT(detail, "Detail", 0.0);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.5);
        SOCKET_IN_FLOAT(lacunarity, "Lacunarity", 2.0);
        SOCKET_IN_FLOAT(smoothness, "Smoothness", 5.0);
        SOCKET_IN_FLOAT(exponent, "Exponent", 0.5);
        SOCKET_IN_FLOAT(randomness, "Randomness", 1.0);
        SOCKET_OUT_FLOAT(distance, "Distance");
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_POINT(position, "Position");
        SOCKET_OUT_FLOAT(w, "W");
        SOCKET_OUT_FLOAT(radius, "Radius");
    }
}

node_define! {
    pub struct IESLightNode: "ies_light", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_STRING(ies, "IES", UString::new());
        SOCKET_STRING(filename, "File Name", UString::new());
        SOCKET_IN_FLOAT(strength, "Strength", 1.0);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_INCOMING);
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_enum! {
    pub static WHITE_NOISE_TEXTURE_DIMENSIONS:
        "1D" => 1,
        "2D" => 2,
        "3D" => 3,
        "4D" => 4
}

node_define! {
    pub struct WhiteNoiseTextureNode: "white_noise_texture", SHADER {
        SOCKET_ENUM(dimensions: i32, "Dimensions", WHITE_NOISE_TEXTURE_DIMENSIONS, 3);
        SOCKET_IN_POINT(vector, "Vector", zero_float3());
        SOCKET_IN_FLOAT(w, "W", 0.0);
        SOCKET_OUT_FLOAT(value, "Value");
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_enum! {
    pub static WAVE_TEXTURE_TYPE:
        "bands" => NODE_WAVE_BANDS,
        "rings" => NODE_WAVE_RINGS
}

node_enum! {
    pub static WAVE_TEXTURE_BANDS_DIRECTION:
        "x" => NODE_WAVE_BANDS_DIRECTION_X,
        "y" => NODE_WAVE_BANDS_DIRECTION_Y,
        "z" => NODE_WAVE_BANDS_DIRECTION_Z,
        "diagonal" => NODE_WAVE_BANDS_DIRECTION_DIAGONAL
}

node_enum! {
    pub static WAVE_TEXTURE_RINGS_DIRECTION:
        "x" => NODE_WAVE_RINGS_DIRECTION_X,
        "y" => NODE_WAVE_RINGS_DIRECTION_Y,
        "z" => NODE_WAVE_RINGS_DIRECTION_Z,
        "spherical" => NODE_WAVE_RINGS_DIRECTION_SPHERICAL
}

node_enum! {
    pub static WAVE_TEXTURE_PROFILE:
        "sine" => NODE_WAVE_PROFILE_SIN,
        "saw" => NODE_WAVE_PROFILE_SAW,
        "tri" => NODE_WAVE_PROFILE_TRI
}

node_define! {
    pub struct WaveTextureNode: "wave_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_ENUM(wave_type: NodeWaveType, "Type", WAVE_TEXTURE_TYPE, NODE_WAVE_BANDS);
        SOCKET_ENUM(bands_direction: NodeWaveBandsDirection, "Bands Direction", WAVE_TEXTURE_BANDS_DIRECTION, NODE_WAVE_BANDS_DIRECTION_X);
        SOCKET_ENUM(rings_direction: NodeWaveRingsDirection, "Rings Direction", WAVE_TEXTURE_RINGS_DIRECTION, NODE_WAVE_BANDS_DIRECTION_X);
        SOCKET_ENUM(profile: NodeWaveProfile, "Profile", WAVE_TEXTURE_PROFILE, NODE_WAVE_PROFILE_SIN);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_IN_FLOAT(distortion, "Distortion", 0.0);
        SOCKET_IN_FLOAT(detail, "Detail", 2.0);
        SOCKET_IN_FLOAT(detail_scale, "Detail Scale", 0.0);
        SOCKET_IN_FLOAT(detail_roughness, "Detail Roughness", 0.5);
        SOCKET_IN_FLOAT(phase, "Phase Offset", 0.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct MagicTextureNode: "magic_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_INT(depth, "Depth", 2);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_FLOAT(scale, "Scale", 5.0);
        SOCKET_IN_FLOAT(distortion, "Distortion", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct CheckerTextureNode: "checker_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_COLOR(color1, "Color1", zero_float3());
        SOCKET_IN_COLOR(color2, "Color2", zero_float3());
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct BrickTextureNode: "brick_texture", SHADER {
        GROUP(tex_mapping: TextureMapping);
        SOCKET_FLOAT(offset, "Offset", 0.5);
        SOCKET_INT(offset_frequency, "Offset Frequency", 2);
        SOCKET_FLOAT(squash, "Squash", 1.0);
        SOCKET_INT(squash_frequency, "Squash Frequency", 2);
        SOCKET_IN_POINT(vector, "Vector", zero_float3(), SocketType::LINK_TEXTURE_GENERATED);
        SOCKET_IN_COLOR(color1, "Color1", zero_float3());
        SOCKET_IN_COLOR(color2, "Color2", zero_float3());
        SOCKET_IN_COLOR(mortar, "Mortar", zero_float3());
        SOCKET_IN_FLOAT(scale, "Scale", 5.0);
        SOCKET_IN_FLOAT(mortar_size, "Mortar Size", 0.02);
        SOCKET_IN_FLOAT(mortar_smooth, "Mortar Smooth", 0.0);
        SOCKET_IN_FLOAT(bias, "Bias", 0.0);
        SOCKET_IN_FLOAT(brick_width, "Brick Width", 0.5);
        SOCKET_IN_FLOAT(row_height, "Row Height", 0.25);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct NormalNode: "normal", SHADER {
        SOCKET_VECTOR(direction, "direction", zero_float3());
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3());
        SOCKET_OUT_NORMAL(normal, "Normal");
        SOCKET_OUT_FLOAT(dot, "Dot");
    }
}

node_enum! {
    pub static MAPPING_TYPE:
        "point" => NODE_MAPPING_TYPE_POINT,
        "texture" => NODE_MAPPING_TYPE_TEXTURE,
        "vector" => NODE_MAPPING_TYPE_VECTOR,
        "normal" => NODE_MAPPING_TYPE_NORMAL
}

node_define! {
    pub struct MappingNode: "mapping", SHADER {
        SOCKET_ENUM(mapping_type: NodeMappingType, "Type", MAPPING_TYPE, NODE_MAPPING_TYPE_POINT);
        SOCKET_IN_POINT(vector, "Vector", zero_float3());
        SOCKET_IN_POINT(location, "Location", zero_float3());
        SOCKET_IN_POINT(rotation, "Rotation", zero_float3());
        SOCKET_IN_POINT(scale, "Scale", one_float3());
        SOCKET_OUT_POINT(vector, "Vector");
    }
}

node_define! {
    pub struct RGBToBWNode: "rgb_to_bw", SHADER {
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_OUT_FLOAT(val, "Val");
    }
}

node_enum! {
    pub static METALLIC_BSDF_DISTRIBUTION:
        "beckmann" => CLOSURE_BSDF_MICROFACET_BECKMANN_ID,
        "single_ggx" => CLOSURE_BSDF_MICROFACET_GGX_ID,
        "ggx" => CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID
}

node_enum! {
    pub static METALLIC_BSDF_FRESNEL_TYPE:
        "f82" => CLOSURE_BSDF_F82_CONDUCTOR,
        "physical_conductor" => CLOSURE_BSDF_PHYSICAL_CONDUCTOR
}

node_define! {
    pub struct MetallicBsdfNode: "metallic_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Base Color", make_float3(0.617, 0.577, 0.540));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(distribution: ClosureType, "Distribution", METALLIC_BSDF_DISTRIBUTION, CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID);
        SOCKET_ENUM(fresnel_type: ClosureType, "fresnel_type", METALLIC_BSDF_FRESNEL_TYPE, CLOSURE_BSDF_F82_CONDUCTOR);
        SOCKET_IN_COLOR(edge_tint, "Edge Tint", make_float3(0.695, 0.726, 0.770));
        SOCKET_IN_VECTOR(ior, "IOR", make_float3(2.757, 2.513, 2.231));
        SOCKET_IN_VECTOR(k, "Extinction", make_float3(3.867, 3.404, 3.009));
        SOCKET_IN_VECTOR(tangent, "Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.5);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_FLOAT(rotation, "Rotation", 0.0);
        SOCKET_IN_FLOAT(thin_film_thickness, "Thin Film Thickness", 0.0);
        SOCKET_IN_FLOAT(thin_film_ior, "Thin Film IOR", 1.33);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static GLOSSY_BSDF_DISTRIBUTION:
        "beckmann" => CLOSURE_BSDF_MICROFACET_BECKMANN_ID,
        "single_ggx" => CLOSURE_BSDF_MICROFACET_GGX_ID,
        "ashikhmin_shirley" => CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID,
        "ggx" => CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID
}

node_define! {
    pub struct GlossyBsdfNode: "glossy_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(distribution: ClosureType, "Distribution", GLOSSY_BSDF_DISTRIBUTION, CLOSURE_BSDF_MICROFACET_GGX_ID);
        SOCKET_IN_VECTOR(tangent, "Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.5);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_FLOAT(rotation, "Rotation", 0.0);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static GLASS_BSDF_DISTRIBUTION:
        "beckmann" => CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID,
        "single_ggx" => CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID,
        "ggx" => CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID
}

node_define! {
    pub struct GlassBsdfNode: "glass_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(distribution: ClosureType, "Distribution", GLASS_BSDF_DISTRIBUTION, CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID);
        SOCKET_IN_VECTOR(tangent, "Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.0);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_FLOAT(rotation, "Rotation", 0.0);
        SOCKET_IN_FLOAT(IOR, "IOR", 1.5);
        SOCKET_IN_FLOAT(thin_film_thickness, "Thin Film Thickness", 0.0);
        SOCKET_IN_FLOAT(thin_film_ior, "Thin Film IOR", 1.33);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static REFRACTION_BSDF_DISTRIBUTION:
        "beckmann" => CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID,
        "single_ggx" => CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
}

node_define! {
    pub struct RefractionBsdfNode: "refraction_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(distribution: ClosureType, "Distribution", REFRACTION_BSDF_DISTRIBUTION, CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.0);
        SOCKET_IN_FLOAT(IOR, "IOR", 0.3);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static TOON_BSDF_COMPONENT:
        "diffuse" => CLOSURE_BSDF_DIFFUSE_TOON_ID,
        "glossy" => CLOSURE_BSDF_GLOSSY_TOON_ID
}

node_define! {
    pub struct ToonBsdfNode: "toon_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(component: ClosureType, "Component", TOON_BSDF_COMPONENT, CLOSURE_BSDF_DIFFUSE_TOON_ID);
        SOCKET_IN_FLOAT(size, "Size", 0.5);
        SOCKET_IN_FLOAT(smooth, "Smooth", 0.0);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static SHEEN_BSDF_DISTRIBUTION:
        "ashikhmin" => CLOSURE_BSDF_ASHIKHMIN_VELVET_ID,
        "microfiber" => CLOSURE_BSDF_SHEEN_ID
}

node_define! {
    pub struct SheenBsdfNode: "sheen_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_IN_FLOAT(roughness, "Roughness", 1.0);
        SOCKET_ENUM(distribution: ClosureType, "Distribution", SHEEN_BSDF_DISTRIBUTION, CLOSURE_BSDF_SHEEN_ID);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_define! {
    pub struct DiffuseBsdfNode: "diffuse_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.0);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_define! {
    pub struct OpenPBRBsdfNode: "open_pbr_bsdf", SHADER {
        /* Base Component */
        SOCKET_IN_FLOAT(base_weight, "Base Weight", 1.0);
        SOCKET_IN_COLOR(base_color, "Base Color", make_float3_f(0.8));
        SOCKET_IN_FLOAT(base_metalness, "Base Metalness", 0.0);
        SOCKET_IN_FLOAT(base_diffuse_roughness, "Base Diffuse Roughness", 0.0);
        /* Specular Component */
        SOCKET_IN_FLOAT(specular_weight, "Specular Weight", 1.0);
        SOCKET_IN_COLOR(specular_color, "Specular Color", one_float3());
        SOCKET_IN_FLOAT(specular_roughness, "Specular Roughness", 0.3);
        SOCKET_IN_FLOAT(specular_roughness_anisotropy, "Specular Roughness Anisotropy", 0.0);
        SOCKET_IN_FLOAT(specular_ior, "Specular IOR", 1.5);
        /* Transmission Component */
        SOCKET_IN_FLOAT(transmission_weight, "Transmission Weight", 0.0);
        SOCKET_IN_COLOR(transmission_color, "Transmission Color", one_float3());
        SOCKET_IN_FLOAT(transmission_depth, "Transmission Depth", 0.0);
        SOCKET_IN_COLOR(transmission_scatter, "Transmission Scatter", zero_float3());
        SOCKET_IN_FLOAT(transmission_scatter_anisotropy, "Transmission Scatter Anisotropy", 0.0);
        SOCKET_IN_FLOAT(transmission_dispersion_scale, "Transmission Dispersion Scale", 0.0);
        SOCKET_IN_FLOAT(transmission_dispersion_abbe_number, "Transmission Dispersion Abbe Number", 20.0);
        /* Subsurface Component */
        SOCKET_IN_FLOAT(subsurface_weight, "Subsurface Weight", 0.0);
        SOCKET_IN_COLOR(subsurface_color, "Subsurface Color", make_float3_f(0.8));
        SOCKET_IN_FLOAT(subsurface_radius, "Subsurface Radius", 1.0);
        SOCKET_IN_COLOR(subsurface_radius_scale, "Subsurface Radius Scale", make_float3(1.0, 0.5, 0.25));
        SOCKET_IN_FLOAT(subsurface_scatter_anisotropy, "Subsurface Scatter Anisotropy", 0.0);
        /* Coat Component */
        SOCKET_IN_FLOAT(coat_weight, "Coat Weight", 0.0);
        SOCKET_IN_COLOR(coat_color, "Coat Color", one_float3());
        SOCKET_IN_FLOAT(coat_roughness, "Coat Roughness", 0.0);
        SOCKET_IN_FLOAT(coat_roughness_anisotropy, "Coat Roughness Anisotropy", 0.0);
        SOCKET_IN_FLOAT(coat_ior, "Coat IOR", 1.6);
        SOCKET_IN_FLOAT(coat_darkening, "Coat Darkening", 1.0);
        /* Fuzz Component */
        SOCKET_IN_FLOAT(fuzz_weight, "Fuzz Weight", 0.0);
        SOCKET_IN_COLOR(fuzz_color, "Fuzz Color", one_float3());
        SOCKET_IN_FLOAT(fuzz_roughness, "Fuzz Roughness", 0.5);
        /* Emission Component */
        SOCKET_IN_FLOAT(emission_luminance, "Emission Luminance", 0.0);
        SOCKET_IN_COLOR(emission_color, "Emission Color", one_float3());
        /* Thin Film Component */
        SOCKET_IN_FLOAT(thin_film_weight, "Thin Film Weight", 0.0);
        SOCKET_IN_FLOAT(thin_film_thickness, "Thin Film Thickness", 0.5);
        SOCKET_IN_FLOAT(thin_film_ior, "Thin Film IOR", 1.4);
        /* Geometry Component */
        SOCKET_IN_FLOAT(geometry_opacity, "Geometry Opacity", 1.0);
        SOCKET_IN_INT(geometry_thin_walled, "Geometry Thin Walled", 0);
        SOCKET_IN_NORMAL(geometry_normal, "Geometry Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_NORMAL(geometry_tangent, "Geometry Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_NORMAL(geometry_coat_normal, "Geometry Coat Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_NORMAL(geometry_coat_tangent, "Geometry Coat Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static PRINCIPLED_BSDF_DISTRIBUTION:
        "single_ggx" => CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID,
        "ggx" => CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID
}

node_enum! {
    pub static PRINCIPLED_BSDF_SUBSURFACE_METHOD:
        "burley" => CLOSURE_BSSRDF_BURLEY_ID,
        "random_walk" => CLOSURE_BSSRDF_RANDOM_WALK_ID,
        "random_walk_skin" => CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID,
        "random_walk_legacy" => CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID
}

node_define! {
    pub struct PrincipledBsdfNode: "principled_bsdf", SHADER {
        SOCKET_ENUM(distribution: ClosureType, "Distribution", PRINCIPLED_BSDF_DISTRIBUTION, CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID);
        SOCKET_ENUM(subsurface_method: ClosureType, "Subsurface Method", PRINCIPLED_BSDF_SUBSURFACE_METHOD, CLOSURE_BSSRDF_RANDOM_WALK_ID);
        SOCKET_IN_COLOR(base_color, "Base Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_FLOAT(metallic, "Metallic", 0.0);
        SOCKET_IN_FLOAT(roughness, "Roughness", 0.5);
        SOCKET_IN_FLOAT(ior, "IOR", 1.5);
        SOCKET_IN_FLOAT(alpha, "Alpha", 1.0);
        /* FIXME: `SOCKET_IN_BOOLEAN()` doesn't pass the value correctly, need investigation. */
        SOCKET_IN_INT(thin_wall, "Thin Wall", 0);
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(diffuse_roughness, "Diffuse Roughness", 0.0);
        SOCKET_IN_FLOAT(subsurface_weight, "Subsurface Weight", 0.0);
        SOCKET_IN_FLOAT(subsurface_scale, "Subsurface Scale", 0.005);
        SOCKET_IN_VECTOR(subsurface_radius, "Subsurface Radius", make_float3(1.0, 0.2, 0.1));
        SOCKET_IN_FLOAT(subsurface_ior, "Subsurface IOR", 1.4);
        SOCKET_IN_FLOAT(subsurface_anisotropy, "Subsurface Anisotropy", 0.0);
        SOCKET_IN_FLOAT(specular_ior_level, "Specular IOR Level", 0.5);
        SOCKET_IN_COLOR(specular_tint, "Specular Tint", one_float3());
        SOCKET_IN_FLOAT(anisotropic, "Anisotropic", 0.0);
        SOCKET_IN_FLOAT(anisotropic_rotation, "Anisotropic Rotation", 0.0);
        SOCKET_IN_NORMAL(tangent, "Tangent", zero_float3(), SocketType::LINK_TANGENT);
        SOCKET_IN_FLOAT(transmission_weight, "Transmission Weight", 0.0);
        SOCKET_IN_FLOAT(transmission_dispersion_scale, "Transmission Dispersion Scale", 0.0);
        SOCKET_IN_FLOAT(transmission_dispersion_abbe_number, "Transmission Dispersion Abbe Number", 20.0);
        SOCKET_IN_FLOAT(sheen_weight, "Sheen Weight", 0.0);
        SOCKET_IN_FLOAT(sheen_roughness, "Sheen Roughness", 0.5);
        SOCKET_IN_COLOR(sheen_tint, "Sheen Tint", one_float3());
        SOCKET_IN_FLOAT(coat_weight, "Coat Weight", 0.0);
        SOCKET_IN_FLOAT(coat_roughness, "Coat Roughness", 0.03);
        SOCKET_IN_FLOAT(coat_ior, "Coat IOR", 1.5);
        SOCKET_IN_COLOR(coat_tint, "Coat Tint", one_float3());
        SOCKET_IN_NORMAL(coat_normal, "Coat Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_COLOR(emission_color, "Emission Color", one_float3());
        SOCKET_IN_FLOAT(emission_strength, "Emission Strength", 0.0);
        SOCKET_IN_FLOAT(thin_film_thickness, "Thin Film Thickness", 0.0);
        SOCKET_IN_FLOAT(thin_film_ior, "Thin Film IOR", 1.33);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_define! {
    pub struct TranslucentBsdfNode: "translucent_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_define! {
    pub struct TransparentBsdfNode: "transparent_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", one_float3());
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_define! {
    pub struct RayPortalBsdfNode: "ray_portal_bsdf", SHADER {
        SOCKET_IN_COLOR(color, "Color", one_float3());
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_IN_VECTOR(position, "Position", zero_float3(), SocketType::LINK_POSITION);
        SOCKET_IN_VECTOR(direction, "Direction", zero_float3());
        SOCKET_OUT_CLOSURE(BSDF, "BSDF");
    }
}

node_enum! {
    pub static SUBSURFACE_SCATTERING_METHOD:
        "burley" => CLOSURE_BSSRDF_BURLEY_ID,
        "random_walk" => CLOSURE_BSSRDF_RANDOM_WALK_ID,
        "random_walk_skin" => CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID,
        "random_walk_legacy" => CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID
}

node_define! {
    pub struct SubsurfaceScatteringNode: "subsurface_scattering", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_ENUM(method: ClosureType, "Method", SUBSURFACE_SCATTERING_METHOD, CLOSURE_BSSRDF_RANDOM_WALK_ID);
        SOCKET_IN_FLOAT(scale, "Scale", 0.005);
        SOCKET_IN_VECTOR(radius, "Radius", make_float3(1.0, 0.2, 0.1));
        SOCKET_IN_FLOAT(subsurface_ior, "IOR", 1.4);
        SOCKET_IN_FLOAT(subsurface_roughness, "Roughness", 1.0);
        SOCKET_IN_FLOAT(subsurface_anisotropy, "Anisotropy", 0.0);
        SOCKET_OUT_CLOSURE(BSSRDF, "BSSRDF");
    }
}

node_define! {
    pub struct EmissionNode: "emission", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_FLOAT(strength, "Strength", 10.0);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(emission, "Emission");
    }
    fields {
        from_auto_conversion: bool = false,
    }
}

node_define! {
    pub struct BackgroundNode: "background_shader", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_FLOAT(strength, "Strength", 1.0);
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(background, "Background");
    }
}

node_define! {
    pub struct HoldoutNode: "holdout", SHADER {
        SOCKET_IN_FLOAT(surface_mix_weight, "SurfaceMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(holdout, "Holdout");
    }
}

node_define! {
    pub struct AmbientOcclusionNode: "ambient_occlusion", SHADER {
        SOCKET_INT(samples, "Samples", 16);
        SOCKET_IN_COLOR(color, "Color", one_float3());
        SOCKET_IN_FLOAT(distance, "Distance", 1.0);
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_BOOLEAN(inside, "Inside", false);
        SOCKET_BOOLEAN(only_local, "Only Local", false);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(ao, "AO");
    }
}

node_define! {
    pub struct AbsorptionVolumeNode: "absorption_volume", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_FLOAT(density, "Density", 1.0);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(volume, "Volume");
    }
}

node_enum! {
    pub static SCATTER_VOLUME_PHASE:
        "Henyey-Greenstein" => CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID,
        "Fournier-Forand" => CLOSURE_VOLUME_FOURNIER_FORAND_ID,
        "Draine" => CLOSURE_VOLUME_DRAINE_ID,
        "Rayleigh" => CLOSURE_VOLUME_RAYLEIGH_ID,
        "Mie" => CLOSURE_VOLUME_MIE_ID
}

node_define! {
    pub struct ScatterVolumeNode: "scatter_volume", SHADER {
        SOCKET_IN_COLOR(color, "Color", make_float3(0.8, 0.8, 0.8));
        SOCKET_IN_FLOAT(density, "Density", 1.0);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_FLOAT(IOR, "IOR", 1.33);
        SOCKET_IN_FLOAT(backscatter, "Backscatter", 0.1);
        SOCKET_IN_FLOAT(alpha, "Alpha", 0.5);
        SOCKET_IN_FLOAT(diameter, "Diameter", 20.0);
        SOCKET_ENUM(phase: ClosureType, "Phase", SCATTER_VOLUME_PHASE, CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(volume, "Volume");
    }
}

node_enum! {
    pub static VOLUME_COEFFICIENTS_PHASE:
        "Henyey-Greenstein" => CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID,
        "Fournier-Forand" => CLOSURE_VOLUME_FOURNIER_FORAND_ID,
        "Draine" => CLOSURE_VOLUME_DRAINE_ID,
        "Rayleigh" => CLOSURE_VOLUME_RAYLEIGH_ID,
        "Mie" => CLOSURE_VOLUME_MIE_ID
}

node_define! {
    pub struct VolumeCoefficientsNode: "volume_coefficients", SHADER {
        SOCKET_IN_VECTOR(scatter_coeffs, "Scatter Coefficients", make_float3(1.0, 1.0, 1.0));
        SOCKET_IN_VECTOR(absorption_coeffs, "Absorption Coefficients", make_float3(1.0, 1.0, 1.0));
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_FLOAT(IOR, "IOR", 1.33);
        SOCKET_IN_FLOAT(backscatter, "Backscatter", 0.1);
        SOCKET_IN_FLOAT(alpha, "Alpha", 0.5);
        SOCKET_IN_FLOAT(diameter, "Diameter", 20.0);
        SOCKET_IN_VECTOR(emission_coeffs, "Emission Coefficients", make_float3(0.0, 0.0, 0.0));
        SOCKET_ENUM(phase: ClosureType, "Phase", VOLUME_COEFFICIENTS_PHASE, CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(volume, "Volume");
    }
}

node_define! {
    pub struct PrincipledVolumeNode: "principled_volume", SHADER {
        SOCKET_IN_STRING(density_attribute, "Density Attribute", UString::new());
        SOCKET_IN_STRING(color_attribute, "Color Attribute", UString::new());
        SOCKET_IN_STRING(temperature_attribute, "Temperature Attribute", UString::new());
        SOCKET_IN_COLOR(color, "Color", make_float3(0.5, 0.5, 0.5));
        SOCKET_IN_FLOAT(density, "Density", 1.0);
        SOCKET_IN_FLOAT(anisotropy, "Anisotropy", 0.0);
        SOCKET_IN_COLOR(absorption_color, "Absorption Color", zero_float3());
        SOCKET_IN_FLOAT(emission_strength, "Emission Strength", 0.0);
        SOCKET_IN_COLOR(emission_color, "Emission Color", one_float3());
        SOCKET_IN_FLOAT(blackbody_intensity, "Blackbody Intensity", 0.0);
        SOCKET_IN_COLOR(blackbody_tint, "Blackbody Tint", one_float3());
        SOCKET_IN_FLOAT(temperature, "Temperature", 1000.0);
        SOCKET_IN_FLOAT(volume_mix_weight, "VolumeMixWeight", 0.0, SocketType::SVM_INTERNAL);
        SOCKET_OUT_CLOSURE(volume, "Volume");
    }
}

node_define! {
    pub struct GeometryNode: "geometry", SHADER {
        SOCKET_OUT_POINT(position, "Position");
        SOCKET_OUT_NORMAL(normal, "Normal");
        SOCKET_OUT_NORMAL(tangent, "Tangent");
        SOCKET_OUT_NORMAL(true_normal, "True Normal");
        SOCKET_OUT_VECTOR(incoming, "Incoming");
        SOCKET_OUT_POINT(parametric, "Parametric");
        SOCKET_OUT_FLOAT(backfacing, "Backfacing");
        SOCKET_OUT_FLOAT(pointiness, "Pointiness");
        SOCKET_OUT_FLOAT(random_per_island, "Random Per Island");
    }
}

node_define! {
    pub struct TextureCoordinateNode: "texture_coordinate", SHADER {
        SOCKET_BOOLEAN(from_dupli, "From Dupli", false);
        SOCKET_BOOLEAN(use_transform, "Use Transform", false);
        SOCKET_TRANSFORM(ob_tfm, "Object Transform", transform_identity());
        SOCKET_OUT_POINT(generated, "Generated");
        SOCKET_OUT_NORMAL(normal, "Normal");
        SOCKET_OUT_POINT(UV, "UV");
        SOCKET_OUT_POINT(object, "Object");
        SOCKET_OUT_POINT(camera, "Camera");
        SOCKET_OUT_POINT(window, "Window");
        SOCKET_OUT_NORMAL(reflection, "Reflection");
    }
}

node_define! {
    pub struct UVMapNode: "uvmap", SHADER {
        SOCKET_STRING(attribute, "attribute", UString::new());
        SOCKET_IN_BOOLEAN(from_dupli, "from dupli", false);
        SOCKET_OUT_POINT(UV, "UV");
    }
}

node_define! {
    pub struct LightPathNode: "light_path", SHADER {
        SOCKET_OUT_FLOAT(is_camera_ray, "Is Camera Ray");
        SOCKET_OUT_FLOAT(is_shadow_ray, "Is Shadow Ray");
        SOCKET_OUT_FLOAT(is_diffuse_ray, "Is Diffuse Ray");
        SOCKET_OUT_FLOAT(is_glossy_ray, "Is Glossy Ray");
        SOCKET_OUT_FLOAT(is_singular_ray, "Is Singular Ray");
        SOCKET_OUT_FLOAT(is_reflection_ray, "Is Reflection Ray");
        SOCKET_OUT_FLOAT(is_transmission_ray, "Is Transmission Ray");
        SOCKET_OUT_FLOAT(is_volume_scatter_ray, "Is Volume Scatter Ray");
        SOCKET_OUT_FLOAT(ray_length, "Ray Length");
        SOCKET_OUT_FLOAT(ray_depth, "Ray Depth");
        SOCKET_OUT_FLOAT(diffuse_depth, "Diffuse Depth");
        SOCKET_OUT_FLOAT(glossy_depth, "Glossy Depth");
        SOCKET_OUT_FLOAT(transparent_depth, "Transparent Depth");
        SOCKET_OUT_FLOAT(transmission_depth, "Transmission Depth");
        SOCKET_OUT_FLOAT(portal_depth, "Portal Depth");
    }
}

node_define! {
    pub struct LightFalloffNode: "light_falloff", SHADER {
        SOCKET_IN_FLOAT(strength, "Strength", 100.0);
        SOCKET_IN_FLOAT(smooth, "Smooth", 0.0);
        SOCKET_OUT_FLOAT(quadratic, "Quadratic");
        SOCKET_OUT_FLOAT(linear, "Linear");
        SOCKET_OUT_FLOAT(constant, "Constant");
    }
}

node_define! {
    pub struct ObjectInfoNode: "object_info", SHADER {
        SOCKET_OUT_VECTOR(location, "Location");
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
        SOCKET_OUT_FLOAT(object_index, "Object Index");
        SOCKET_OUT_FLOAT(material_index, "Material Index");
        SOCKET_OUT_FLOAT(random, "Random");
    }
}

node_define! {
    pub struct ParticleInfoNode: "particle_info", SHADER {
        SOCKET_OUT_FLOAT(index, "Index");
        SOCKET_OUT_FLOAT(random, "Random");
        SOCKET_OUT_FLOAT(age, "Age");
        SOCKET_OUT_FLOAT(lifetime, "Lifetime");
        SOCKET_OUT_POINT(location, "Location");
        SOCKET_OUT_FLOAT(size, "Size");
        SOCKET_OUT_VECTOR(velocity, "Velocity");
        SOCKET_OUT_VECTOR(angular_velocity, "Angular Velocity");
    }
}

node_define! {
    pub struct VolumeInfoNode: "volume_info", SHADER {
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(density, "Density");
        SOCKET_OUT_FLOAT(flame, "Flame");
        SOCKET_OUT_FLOAT(temperature, "Temperature");
    }
}

node_define! {
    pub struct ColorNode: "color", SHADER {
        SOCKET_COLOR(value, "Value", zero_float3());
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct AddClosureNode: "add_closure", SHADER {
        SOCKET_IN_CLOSURE(closure1, "Closure1");
        SOCKET_IN_CLOSURE(closure2, "Closure2");
        SOCKET_OUT_CLOSURE(closure, "Closure");
    }
}

node_define! {
    pub struct MixClosureNode: "mix_closure", SHADER {
        SOCKET_IN_FLOAT(fac, "Fac", 0.5);
        SOCKET_IN_CLOSURE(closure1, "Closure1");
        SOCKET_IN_CLOSURE(closure2, "Closure2");
        SOCKET_OUT_CLOSURE(closure, "Closure");
    }
}

node_define! {
    pub struct MixClosureWeightNode: "mix_closure_weight", SHADER {
        SOCKET_IN_FLOAT(weight, "Weight", 1.0);
        SOCKET_IN_FLOAT(fac, "Fac", 1.0);
        SOCKET_OUT_FLOAT(weight1, "Weight1");
        SOCKET_OUT_FLOAT(weight2, "Weight2");
    }
}

node_define! {
    pub struct InvertNode: "invert", SHADER {
        SOCKET_IN_FLOAT(fac, "Fac", 1.0);
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_enum! {
    pub static MIX_TYPE:
        "mix" => NODE_MIX_BLEND,
        "add" => NODE_MIX_ADD,
        "multiply" => NODE_MIX_MUL,
        "screen" => NODE_MIX_SCREEN,
        "overlay" => NODE_MIX_OVERLAY,
        "subtract" => NODE_MIX_SUB,
        "divide" => NODE_MIX_DIV,
        "difference" => NODE_MIX_DIFF,
        "darken" => NODE_MIX_DARK,
        "lighten" => NODE_MIX_LIGHT,
        "dodge" => NODE_MIX_DODGE,
        "burn" => NODE_MIX_BURN,
        "hue" => NODE_MIX_HUE,
        "saturation" => NODE_MIX_SAT,
        "value" => NODE_MIX_VAL,
        "color" => NODE_MIX_COL,
        "soft_light" => NODE_MIX_SOFT,
        "linear_light" => NODE_MIX_LINEAR,
        "exclusion" => NODE_MIX_EXCLUSION
}

node_define! {
    pub struct MixNode: "mix", SHADER {
        SOCKET_ENUM(mix_type: NodeMix, "Type", MIX_TYPE, NODE_MIX_BLEND);
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", false);
        SOCKET_IN_FLOAT(fac, "Fac", 0.5);
        SOCKET_IN_COLOR(color1, "Color1", zero_float3());
        SOCKET_IN_COLOR(color2, "Color2", zero_float3());
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_enum! {
    pub static MIX_COLOR_TYPE:
        "mix" => NODE_MIX_BLEND,
        "add" => NODE_MIX_ADD,
        "multiply" => NODE_MIX_MUL,
        "screen" => NODE_MIX_SCREEN,
        "overlay" => NODE_MIX_OVERLAY,
        "subtract" => NODE_MIX_SUB,
        "divide" => NODE_MIX_DIV,
        "difference" => NODE_MIX_DIFF,
        "darken" => NODE_MIX_DARK,
        "lighten" => NODE_MIX_LIGHT,
        "dodge" => NODE_MIX_DODGE,
        "burn" => NODE_MIX_BURN,
        "hue" => NODE_MIX_HUE,
        "saturation" => NODE_MIX_SAT,
        "value" => NODE_MIX_VAL,
        "color" => NODE_MIX_COL,
        "soft_light" => NODE_MIX_SOFT,
        "linear_light" => NODE_MIX_LINEAR,
        "exclusion" => NODE_MIX_EXCLUSION
}

node_define! {
    pub struct MixColorNode: "mix_color", SHADER {
        SOCKET_ENUM(blend_type: NodeMix, "Type", MIX_COLOR_TYPE, NODE_MIX_BLEND);
        SOCKET_IN_FLOAT(fac, "Factor", 0.5);
        SOCKET_IN_COLOR(a, "A", zero_float3());
        SOCKET_IN_COLOR(b, "B", zero_float3());
        SOCKET_BOOLEAN(use_clamp_result, "Use Clamp Result", false);
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", true);
        SOCKET_OUT_COLOR(result, "Result");
    }
}

node_define! {
    pub struct MixFloatNode: "mix_float", SHADER {
        SOCKET_IN_FLOAT(fac, "Factor", 0.5);
        SOCKET_IN_FLOAT(a, "A", 0.0);
        SOCKET_IN_FLOAT(b, "B", 0.0);
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", true);
        SOCKET_OUT_FLOAT(result, "Result");
    }
}

node_define! {
    pub struct MixVectorNode: "mix_vector", SHADER {
        SOCKET_IN_FLOAT(fac, "Factor", 0.5);
        SOCKET_IN_VECTOR(a, "A", zero_float3());
        SOCKET_IN_VECTOR(b, "B", zero_float3());
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", true);
        SOCKET_OUT_VECTOR(result, "Result");
    }
}

node_define! {
    pub struct MixVectorNonUniformNode: "mix_vector_non_uniform", SHADER {
        SOCKET_IN_VECTOR(fac, "Factor", make_float3(0.5, 0.5, 0.5));
        SOCKET_IN_VECTOR(a, "A", zero_float3());
        SOCKET_IN_VECTOR(b, "B", zero_float3());
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", true);
        SOCKET_OUT_VECTOR(result, "Result");
    }
}

node_enum! {
    pub static COMBINE_COLOR_TYPE:
        "rgb" => NODE_COMBSEP_COLOR_RGB,
        "hsv" => NODE_COMBSEP_COLOR_HSV,
        "hsl" => NODE_COMBSEP_COLOR_HSL
}

node_define! {
    pub struct CombineColorNode: "combine_color", SHADER {
        SOCKET_ENUM(color_type: NodeCombSepColorType, "Type", COMBINE_COLOR_TYPE, NODE_COMBSEP_COLOR_RGB);
        SOCKET_IN_FLOAT(r, "Red", 0.0);
        SOCKET_IN_FLOAT(g, "Green", 0.0);
        SOCKET_IN_FLOAT(b, "Blue", 0.0);
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct CombineXYZNode: "combine_xyz", SHADER {
        SOCKET_IN_FLOAT(x, "X", 0.0);
        SOCKET_IN_FLOAT(y, "Y", 0.0);
        SOCKET_IN_FLOAT(z, "Z", 0.0);
        SOCKET_OUT_VECTOR(vector, "Vector");
    }
}

node_define! {
    pub struct GammaNode: "gamma", SHADER {
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_IN_FLOAT(gamma, "Gamma", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct BrightContrastNode: "brightness_contrast", SHADER {
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_IN_FLOAT(bright, "Bright", 0.0);
        SOCKET_IN_FLOAT(contrast, "Contrast", 0.0);
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_enum! {
    pub static SEPARATE_COLOR_TYPE:
        "rgb" => NODE_COMBSEP_COLOR_RGB,
        "hsv" => NODE_COMBSEP_COLOR_HSV,
        "hsl" => NODE_COMBSEP_COLOR_HSL
}

node_define! {
    pub struct SeparateColorNode: "separate_color", SHADER {
        SOCKET_ENUM(color_type: NodeCombSepColorType, "Type", SEPARATE_COLOR_TYPE, NODE_COMBSEP_COLOR_RGB);
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_OUT_FLOAT(r, "Red");
        SOCKET_OUT_FLOAT(g, "Green");
        SOCKET_OUT_FLOAT(b, "Blue");
    }
}

node_define! {
    pub struct SeparateXYZNode: "separate_xyz", SHADER {
        SOCKET_IN_COLOR(vector, "Vector", zero_float3());
        SOCKET_OUT_FLOAT(x, "X");
        SOCKET_OUT_FLOAT(y, "Y");
        SOCKET_OUT_FLOAT(z, "Z");
    }
}

node_define! {
    pub struct GetVectorComponentNode: "get_vector_component", SHADER {
        SOCKET_IN_VECTOR(vector, "Vector", zero_float3());
        SOCKET_IN_INT(index, "Index", 0);
        SOCKET_OUT_FLOAT(value, "Value");
    }
}

node_define! {
    pub struct HSVNode: "hsv", SHADER {
        SOCKET_IN_FLOAT(hue, "Hue", 0.5);
        SOCKET_IN_FLOAT(saturation, "Saturation", 1.0);
        SOCKET_IN_FLOAT(value, "Value", 1.0);
        SOCKET_IN_FLOAT(fac, "Fac", 1.0);
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct AttributeNode: "attribute", SHADER {
        SOCKET_STRING(attribute, "Attribute", UString::new());
        SOCKET_IN_COLOR(missing, "Missing", zero_float3());
        SOCKET_IN_FLOAT(missing_alpha, "Missing Alpha", 1.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_VECTOR(vector, "Vector");
        SOCKET_OUT_FLOAT(fac, "Fac");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
    }
    fields {
        stochastic_sample: bool = true,
    }
}

node_define! {
    pub struct CameraNode: "camera_info", SHADER {
        SOCKET_OUT_VECTOR(view_vector, "View Vector");
        SOCKET_OUT_FLOAT(view_z_depth, "View Z Depth");
        SOCKET_OUT_FLOAT(view_distance, "View Distance");
    }
}

node_define! {
    pub struct FresnelNode: "fresnel", SHADER {
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL | SocketType::OSL_INTERNAL);
        SOCKET_IN_FLOAT(IOR, "IOR", 1.5);
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct LayerWeightNode: "layer_weight", SHADER {
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL | SocketType::OSL_INTERNAL);
        SOCKET_IN_FLOAT(blend, "Blend", 0.5);
        SOCKET_OUT_FLOAT(fresnel, "Fresnel");
        SOCKET_OUT_FLOAT(facing, "Facing");
    }
}

node_define! {
    pub struct WireframeNode: "wireframe", SHADER {
        SOCKET_BOOLEAN(use_pixel_size, "Use Pixel Size", false);
        SOCKET_IN_FLOAT(size, "Size", 0.01);
        SOCKET_OUT_FLOAT(fac, "Fac");
    }
}

node_define! {
    pub struct WavelengthNode: "wavelength", SHADER {
        SOCKET_IN_FLOAT(wavelength, "Wavelength", 500.0);
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct BlackbodyNode: "blackbody", SHADER {
        SOCKET_IN_FLOAT(temperature, "Temperature", 1200.0);
        SOCKET_OUT_COLOR(color, "Color");
    }
}

node_define! {
    pub struct OutputNode: "output", SHADER {
        SOCKET_IN_CLOSURE(surface, "Surface");
        SOCKET_IN_CLOSURE(volume, "Volume");
        SOCKET_IN_VECTOR(displacement, "Displacement", zero_float3());
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3());
    }
}

node_enum! {
    pub static MAP_RANGE_TYPE:
        "linear" => NODE_MAP_RANGE_LINEAR,
        "stepped" => NODE_MAP_RANGE_STEPPED,
        "smoothstep" => NODE_MAP_RANGE_SMOOTHSTEP,
        "smootherstep" => NODE_MAP_RANGE_SMOOTHERSTEP
}

node_define! {
    pub struct MapRangeNode: "map_range", SHADER {
        SOCKET_ENUM(range_type: NodeMapRangeType, "Type", MAP_RANGE_TYPE, NODE_MAP_RANGE_LINEAR);
        SOCKET_IN_FLOAT(value, "Value", 1.0);
        SOCKET_IN_FLOAT(from_min, "From Min", 0.0);
        SOCKET_IN_FLOAT(from_max, "From Max", 1.0);
        SOCKET_IN_FLOAT(to_min, "To Min", 0.0);
        SOCKET_IN_FLOAT(to_max, "To Max", 1.0);
        SOCKET_IN_FLOAT(steps, "Steps", 4.0);
        SOCKET_IN_BOOLEAN(clamp, "Clamp", false);
        SOCKET_OUT_FLOAT(result, "Result");
    }
}

node_enum! {
    pub static VECTOR_MAP_RANGE_TYPE:
        "linear" => NODE_MAP_RANGE_LINEAR,
        "stepped" => NODE_MAP_RANGE_STEPPED,
        "smoothstep" => NODE_MAP_RANGE_SMOOTHSTEP,
        "smootherstep" => NODE_MAP_RANGE_SMOOTHERSTEP
}

node_define! {
    pub struct VectorMapRangeNode: "vector_map_range", SHADER {
        SOCKET_ENUM(range_type: NodeMapRangeType, "Type", VECTOR_MAP_RANGE_TYPE, NODE_MAP_RANGE_LINEAR);
        SOCKET_IN_VECTOR(vector, "Vector", zero_float3());
        SOCKET_IN_VECTOR(from_min, "From_Min_FLOAT3", zero_float3());
        SOCKET_IN_VECTOR(from_max, "From_Max_FLOAT3", one_float3());
        SOCKET_IN_VECTOR(to_min, "To_Min_FLOAT3", zero_float3());
        SOCKET_IN_VECTOR(to_max, "To_Max_FLOAT3", one_float3());
        SOCKET_IN_VECTOR(steps, "Steps_FLOAT3", make_float3_f(4.0));
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", false);
        SOCKET_OUT_VECTOR(vector, "Vector");
    }
}

node_enum! {
    pub static CLAMP_TYPE:
        "minmax" => NODE_CLAMP_MINMAX,
        "range" => NODE_CLAMP_RANGE
}

node_define! {
    pub struct ClampNode: "clamp", SHADER {
        SOCKET_ENUM(clamp_type: NodeClampType, "Type", CLAMP_TYPE, NODE_CLAMP_MINMAX);
        SOCKET_IN_FLOAT(value, "Value", 1.0);
        SOCKET_IN_FLOAT(min, "Min", 0.0);
        SOCKET_IN_FLOAT(max, "Max", 1.0);
        SOCKET_OUT_FLOAT(result, "Result");
    }
}

node_define! {
    pub struct OutputAOVNode: "aov_output", SHADER {
        SOCKET_IN_COLOR(color, "Color", zero_float3());
        SOCKET_IN_FLOAT(value, "Value", 0.0);
        SOCKET_STRING(name, "AOV Name", UString::new());
    }
    fields {
        /// Place of the pass, -1 if there is none with this name.
        offset: i32 = -1,
        is_color: bool = false,
    }
}

node_enum! {
    pub static MATH_TYPE:
        "add" => NODE_MATH_ADD,
        "subtract" => NODE_MATH_SUBTRACT,
        "multiply" => NODE_MATH_MULTIPLY,
        "divide" => NODE_MATH_DIVIDE,
        "multiply_add" => NODE_MATH_MULTIPLY_ADD,
        "sine" => NODE_MATH_SINE,
        "cosine" => NODE_MATH_COSINE,
        "tangent" => NODE_MATH_TANGENT,
        "sinh" => NODE_MATH_SINH,
        "cosh" => NODE_MATH_COSH,
        "tanh" => NODE_MATH_TANH,
        "arcsine" => NODE_MATH_ARCSINE,
        "arccosine" => NODE_MATH_ARCCOSINE,
        "arctangent" => NODE_MATH_ARCTANGENT,
        "power" => NODE_MATH_POWER,
        "logarithm" => NODE_MATH_LOGARITHM,
        "minimum" => NODE_MATH_MINIMUM,
        "maximum" => NODE_MATH_MAXIMUM,
        "round" => NODE_MATH_ROUND,
        "less_than" => NODE_MATH_LESS_THAN,
        "greater_than" => NODE_MATH_GREATER_THAN,
        "modulo" => NODE_MATH_MODULO,
        "floored_modulo" => NODE_MATH_FLOORED_MODULO,
        "absolute" => NODE_MATH_ABSOLUTE,
        "arctan2" => NODE_MATH_ARCTAN2,
        "floor" => NODE_MATH_FLOOR,
        "ceil" => NODE_MATH_CEIL,
        "fraction" => NODE_MATH_FRACTION,
        "trunc" => NODE_MATH_TRUNC,
        "snap" => NODE_MATH_SNAP,
        "wrap" => NODE_MATH_WRAP,
        "pingpong" => NODE_MATH_PINGPONG,
        "sqrt" => NODE_MATH_SQRT,
        "inversesqrt" => NODE_MATH_INV_SQRT,
        "sign" => NODE_MATH_SIGN,
        "exponent" => NODE_MATH_EXPONENT,
        "radians" => NODE_MATH_RADIANS,
        "degrees" => NODE_MATH_DEGREES,
        "smoothmin" => NODE_MATH_SMOOTH_MIN,
        "smoothmax" => NODE_MATH_SMOOTH_MAX,
        "compare" => NODE_MATH_COMPARE
}

node_define! {
    pub struct MathNode: "math", SHADER {
        SOCKET_ENUM(math_type: NodeMathType, "Type", MATH_TYPE, NODE_MATH_ADD);
        SOCKET_BOOLEAN(use_clamp, "Use Clamp", false);
        SOCKET_IN_FLOAT(value1, "Value1", 0.5);
        SOCKET_IN_FLOAT(value2, "Value2", 0.5);
        SOCKET_IN_FLOAT(value3, "Value3", 0.0);
        SOCKET_OUT_FLOAT(value, "Value");
    }
}

node_enum! {
    pub static BOOLEAN_MATH_TYPE:
        "and" => NODE_BOOLEAN_MATH_AND,
        "or" => NODE_BOOLEAN_MATH_OR,
        "not" => NODE_BOOLEAN_MATH_NOT,
        "nand" => NODE_BOOLEAN_MATH_NAND,
        "nor" => NODE_BOOLEAN_MATH_NOR,
        "xnor" => NODE_BOOLEAN_MATH_XNOR,
        "xor" => NODE_BOOLEAN_MATH_XOR,
        "imply" => NODE_BOOLEAN_MATH_IMPLY,
        "nimply" => NODE_BOOLEAN_MATH_NIMPLY
}

node_define! {
    pub struct BooleanMathNode: "boolean_math", SHADER {
        SOCKET_ENUM(math_type: NodeBooleanMathType, "Type", BOOLEAN_MATH_TYPE, NODE_BOOLEAN_MATH_AND);
        SOCKET_IN_INT(boolean1, "Boolean1", 0);
        SOCKET_IN_INT(boolean2, "Boolean2", 0);
        SOCKET_OUT_INT(boolean, "Boolean");
    }
}

node_enum! {
    pub static INTEGER_MATH_TYPE:
        "add" => NODE_INTEGER_MATH_ADD,
        "subtract" => NODE_INTEGER_MATH_SUBTRACT,
        "multiply" => NODE_INTEGER_MATH_MULTIPLY,
        "divide" => NODE_INTEGER_MATH_DIVIDE,
        "multiply_add" => NODE_INTEGER_MATH_MULTIPLY_ADD,
        "power" => NODE_INTEGER_MATH_POWER,
        "floored_modulo" => NODE_INTEGER_MATH_FLOORED_MODULO,
        "absolute" => NODE_INTEGER_MATH_ABSOLUTE,
        "minimum" => NODE_INTEGER_MATH_MINIMUM,
        "maximum" => NODE_INTEGER_MATH_MAXIMUM,
        "gcd" => NODE_INTEGER_MATH_GCD,
        "lcm" => NODE_INTEGER_MATH_LCM,
        "negate" => NODE_INTEGER_MATH_NEGATE,
        "sign" => NODE_INTEGER_MATH_SIGN,
        "divide_floor" => NODE_INTEGER_MATH_DIVIDE_FLOOR,
        "divide_ceil" => NODE_INTEGER_MATH_DIVIDE_CEIL,
        "divide_round" => NODE_INTEGER_MATH_DIVIDE_ROUND,
        "modulo" => NODE_INTEGER_MATH_MODULO
}

node_define! {
    pub struct IntegerMathNode: "integer_math", SHADER {
        SOCKET_ENUM(math_type: NodeIntegerMathType, "Type", INTEGER_MATH_TYPE, NODE_INTEGER_MATH_ADD);
        SOCKET_IN_INT(value1, "Value1", 0);
        SOCKET_IN_INT(value2, "Value2", 0);
        SOCKET_IN_INT(value3, "Value3", 0);
        SOCKET_OUT_INT(value, "Value");
    }
}

node_enum! {
    pub static VECTOR_MATH_TYPE:
        "add" => NODE_VECTOR_MATH_ADD,
        "subtract" => NODE_VECTOR_MATH_SUBTRACT,
        "multiply" => NODE_VECTOR_MATH_MULTIPLY,
        "divide" => NODE_VECTOR_MATH_DIVIDE,
        "cross_product" => NODE_VECTOR_MATH_CROSS_PRODUCT,
        "project" => NODE_VECTOR_MATH_PROJECT,
        "reflect" => NODE_VECTOR_MATH_REFLECT,
        "refract" => NODE_VECTOR_MATH_REFRACT,
        "faceforward" => NODE_VECTOR_MATH_FACEFORWARD,
        "multiply_add" => NODE_VECTOR_MATH_MULTIPLY_ADD,
        "dot_product" => NODE_VECTOR_MATH_DOT_PRODUCT,
        "distance" => NODE_VECTOR_MATH_DISTANCE,
        "length" => NODE_VECTOR_MATH_LENGTH,
        "scale" => NODE_VECTOR_MATH_SCALE,
        "normalize" => NODE_VECTOR_MATH_NORMALIZE,
        "snap" => NODE_VECTOR_MATH_SNAP,
        "round" => NODE_VECTOR_MATH_ROUND,
        "floor" => NODE_VECTOR_MATH_FLOOR,
        "ceil" => NODE_VECTOR_MATH_CEIL,
        "modulo" => NODE_VECTOR_MATH_MODULO,
        "wrap" => NODE_VECTOR_MATH_WRAP,
        "fraction" => NODE_VECTOR_MATH_FRACTION,
        "absolute" => NODE_VECTOR_MATH_ABSOLUTE,
        "power" => NODE_VECTOR_MATH_POWER,
        "sign" => NODE_VECTOR_MATH_SIGN,
        "minimum" => NODE_VECTOR_MATH_MINIMUM,
        "maximum" => NODE_VECTOR_MATH_MAXIMUM,
        "sine" => NODE_VECTOR_MATH_SINE,
        "cosine" => NODE_VECTOR_MATH_COSINE,
        "tangent" => NODE_VECTOR_MATH_TANGENT,
        "sigma_a" => NODE_VECTOR_MATH_INTERIOR_VOLUME_ABSORPTION,
        "sigma_s" => NODE_VECTOR_MATH_INTERIOR_VOLUME_SCATTER
}

node_define! {
    pub struct VectorMathNode: "vector_math", SHADER {
        SOCKET_ENUM(math_type: NodeVectorMathType, "Type", VECTOR_MATH_TYPE, NODE_VECTOR_MATH_ADD);
        SOCKET_IN_VECTOR(vector1, "Vector1", zero_float3());
        SOCKET_IN_VECTOR(vector2, "Vector2", zero_float3());
        SOCKET_IN_VECTOR(vector3, "Vector3", zero_float3());
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_OUT_FLOAT(value, "Value");
        SOCKET_OUT_VECTOR(vector, "Vector");
    }
}

node_enum! {
    pub static VECTOR_ROTATE_TYPE:
        "axis" => NODE_VECTOR_ROTATE_TYPE_AXIS,
        "x_axis" => NODE_VECTOR_ROTATE_TYPE_AXIS_X,
        "y_axis" => NODE_VECTOR_ROTATE_TYPE_AXIS_Y,
        "z_axis" => NODE_VECTOR_ROTATE_TYPE_AXIS_Z,
        "euler_xyz" => NODE_VECTOR_ROTATE_TYPE_EULER_XYZ
}

node_define! {
    pub struct VectorRotateNode: "vector_rotate", SHADER {
        SOCKET_ENUM(rotate_type: NodeVectorRotateType, "Type", VECTOR_ROTATE_TYPE, NODE_VECTOR_ROTATE_TYPE_AXIS);
        SOCKET_BOOLEAN(invert, "Invert", false);
        SOCKET_IN_VECTOR(vector, "Vector", zero_float3());
        SOCKET_IN_POINT(rotation, "Rotation", zero_float3());
        SOCKET_IN_POINT(center, "Center", zero_float3());
        SOCKET_IN_VECTOR(axis, "Axis", make_float3(0.0, 0.0, 1.0));
        SOCKET_IN_FLOAT(angle, "Angle", 0.0);
        SOCKET_OUT_VECTOR(vector, "Vector");
    }
}

node_enum! {
    pub static VECTOR_TRANSFORM_TYPE:
        "vector" => NODE_VECTOR_TRANSFORM_TYPE_VECTOR,
        "point" => NODE_VECTOR_TRANSFORM_TYPE_POINT,
        "normal" => NODE_VECTOR_TRANSFORM_TYPE_NORMAL
}

node_enum! {
    pub static VECTOR_TRANSFORM_SPACE:
        "world" => NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD,
        "object" => NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT,
        "camera" => NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA
}

node_define! {
    pub struct VectorTransformNode: "vector_transform", SHADER {
        SOCKET_ENUM(transform_type: NodeVectorTransformType, "Type", VECTOR_TRANSFORM_TYPE, NODE_VECTOR_TRANSFORM_TYPE_VECTOR);
        SOCKET_ENUM(convert_from: NodeVectorTransformConvertSpace, "Convert From", VECTOR_TRANSFORM_SPACE, NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD);
        SOCKET_ENUM(convert_to: NodeVectorTransformConvertSpace, "Convert To", VECTOR_TRANSFORM_SPACE, NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT);
        SOCKET_IN_VECTOR(vector, "Vector", zero_float3());
        SOCKET_OUT_VECTOR(vector, "Vector");
    }
}

node_define! {
    pub struct BumpNode: "bump", SHADER {
        SOCKET_BOOLEAN(invert, "Invert", false);
        SOCKET_BOOLEAN(use_object_space, "UseObjectSpace", false);
        /* this input is used by the user, but after graph transform it is no longer
        * used and moved to sampler center/x/y instead */
        SOCKET_IN_FLOAT(height, "Height", 1.0);
        SOCKET_IN_FLOAT(sample_center, "SampleCenter", 0.0);
        SOCKET_IN_FLOAT(sample_x, "SampleX", 0.0);
        SOCKET_IN_FLOAT(sample_y, "SampleY", 0.0);
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(strength, "Strength", 1.0);
        SOCKET_IN_FLOAT(distance, "Distance", 0.1);
        SOCKET_IN_FLOAT(filter_width, "Filter Width", 0.1);
        SOCKET_OUT_NORMAL(normal, "Normal");
    }
}

node_define! {
    pub struct RGBCurvesNode: "rgb_curves", SHADER {
        SOCKET_COLOR_ARRAY(curves, "Curves", Vec::new());
        SOCKET_FLOAT(min_x, "Min X", 0.0);
        SOCKET_FLOAT(max_x, "Max X", 1.0);
        SOCKET_BOOLEAN(extrapolate, "Extrapolate", true);
        SOCKET_IN_FLOAT(fac, "Fac", 0.0);
        SOCKET_IN_COLOR(value, "Color", zero_float3());
        SOCKET_OUT_COLOR(value, "Color");
    }
}

node_define! {
    pub struct VectorCurvesNode: "vector_curves", SHADER {
        SOCKET_VECTOR_ARRAY(curves, "Curves", Vec::new());
        SOCKET_FLOAT(min_x, "Min X", 0.0);
        SOCKET_FLOAT(max_x, "Max X", 1.0);
        SOCKET_BOOLEAN(extrapolate, "Extrapolate", true);
        SOCKET_IN_FLOAT(fac, "Fac", 0.0);
        SOCKET_IN_VECTOR(value, "Vector", zero_float3());
        SOCKET_OUT_VECTOR(value, "Vector");
    }
}

node_define! {
    pub struct FloatCurveNode: "float_curve", SHADER {
        SOCKET_FLOAT_ARRAY(curve, "Curve", Vec::new());
        SOCKET_FLOAT(min_x, "Min X", 0.0);
        SOCKET_FLOAT(max_x, "Max X", 1.0);
        SOCKET_BOOLEAN(extrapolate, "Extrapolate", true);
        SOCKET_IN_FLOAT(fac, "Factor", 0.0);
        SOCKET_IN_FLOAT(value, "Value", 0.0);
        SOCKET_OUT_FLOAT(value, "Value");
    }
}

node_define! {
    pub struct RGBRampNode: "rgb_ramp", SHADER {
        SOCKET_COLOR_ARRAY(ramp, "Ramp", Vec::new());
        SOCKET_FLOAT_ARRAY(ramp_alpha, "Ramp Alpha", Vec::new());
        SOCKET_BOOLEAN(interpolate, "Interpolate", true);
        SOCKET_IN_FLOAT(fac, "Fac", 0.0);
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
    }
}

node_define! {
    pub struct SetNormalNode: "set_normal", SHADER {
        SOCKET_IN_VECTOR(direction, "Direction", zero_float3());
        SOCKET_OUT_NORMAL(normal, "Normal");
    }
}

node_enum! {
    pub static NORMAL_MAP_SPACE:
        "tangent" => NODE_NORMAL_MAP_TANGENT,
        "object" => NODE_NORMAL_MAP_OBJECT,
        "world" => NODE_NORMAL_MAP_WORLD,
        "blender_object" => NODE_NORMAL_MAP_BLENDER_OBJECT,
        "blender_world" => NODE_NORMAL_MAP_BLENDER_WORLD
}

node_enum! {
    pub static NORMAL_MAP_CONVENTION:
        "opengl" => NODE_NORMAL_MAP_CONVENTION_OPENGL,
        "directx" => NODE_NORMAL_MAP_CONVENTION_DIRECTX
}

node_enum! {
    pub static NORMAL_MAP_BASE:
        "original" => NODE_NORMAL_MAP_BASE_ORIGINAL,
        "displaced" => NODE_NORMAL_MAP_BASE_DISPLACED
}

node_define! {
    pub struct NormalMapNode: "normal_map", SHADER {
        SOCKET_ENUM(space: NodeNormalMapSpace, "Space", NORMAL_MAP_SPACE, NODE_NORMAL_MAP_TANGENT);
        SOCKET_ENUM(convention: i32, "Convention", NORMAL_MAP_CONVENTION, NODE_NORMAL_MAP_CONVENTION_OPENGL);
        SOCKET_ENUM(base: i32, "Base", NORMAL_MAP_BASE, NODE_NORMAL_MAP_BASE_ORIGINAL);
        SOCKET_STRING(attribute, "Attribute", UString::new());
        SOCKET_IN_FLOAT(strength, "Strength", 1.0);
        SOCKET_IN_COLOR(color, "Color", make_float3(0.5, 0.5, 1.0));
        SOCKET_OUT_NORMAL(normal, "Normal");
    }
}

node_define! {
    pub struct RadialTilingNode: "radial_tiling", SHADER {
        SOCKET_BOOLEAN(use_normalize, "Normalize", false);
        SOCKET_IN_POINT(vector, "Vector", zero_float3());
        SOCKET_IN_FLOAT(r_gon_sides, "Sides", 5.0);
        SOCKET_IN_FLOAT(r_gon_roundness, "Roundness", 0.0);
        SOCKET_OUT_POINT(segment_coordinates, "Segment Coordinates");
        SOCKET_OUT_FLOAT(segment_id, "Segment ID");
        SOCKET_OUT_FLOAT(max_unit_parameter, "Segment Width");
        SOCKET_OUT_FLOAT(x_axis_A_angle_bisector, "Segment Rotation");
    }
}

node_enum! {
    pub static TANGENT_DIRECTION_TYPE:
        "radial" => NODE_TANGENT_RADIAL,
        "uv_map" => NODE_TANGENT_UVMAP
}

node_enum! {
    pub static TANGENT_AXIS:
        "x" => NODE_TANGENT_AXIS_X,
        "y" => NODE_TANGENT_AXIS_Y,
        "z" => NODE_TANGENT_AXIS_Z
}

node_define! {
    pub struct TangentNode: "tangent", SHADER {
        SOCKET_ENUM(direction_type: NodeTangentDirectionType, "Direction Type", TANGENT_DIRECTION_TYPE, NODE_TANGENT_RADIAL);
        SOCKET_ENUM(axis: NodeTangentAxis, "Axis", TANGENT_AXIS, NODE_TANGENT_AXIS_X);
        SOCKET_STRING(attribute, "Attribute", UString::new());
        SOCKET_OUT_NORMAL(tangent, "Tangent");
    }
}

node_define! {
    pub struct BevelNode: "bevel", SHADER {
        SOCKET_INT(samples, "Samples", 4);
        SOCKET_IN_FLOAT(radius, "Radius", 0.05);
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_OUT_NORMAL(bevel, "Normal");
    }
}

node_enum! {
    pub static DISPLACEMENT_SPACE:
        "object" => NODE_NORMAL_MAP_OBJECT,
        "world" => NODE_NORMAL_MAP_WORLD
}

node_define! {
    pub struct DisplacementNode: "displacement", SHADER {
        SOCKET_ENUM(space: NodeNormalMapSpace, "Space", DISPLACEMENT_SPACE, NODE_NORMAL_MAP_OBJECT);
        SOCKET_IN_FLOAT(height, "Height", 0.0);
        SOCKET_IN_FLOAT(midlevel, "Midlevel", 0.5);
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_IN_NORMAL(normal, "Normal", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_OUT_VECTOR(displacement, "Displacement");
    }
}

node_enum! {
    pub static VECTOR_DISPLACEMENT_SPACE:
        "tangent" => NODE_NORMAL_MAP_TANGENT,
        "object" => NODE_NORMAL_MAP_OBJECT,
        "world" => NODE_NORMAL_MAP_WORLD
}

node_define! {
    pub struct VectorDisplacementNode: "vector_displacement", SHADER {
        SOCKET_ENUM(space: NodeNormalMapSpace, "Space", VECTOR_DISPLACEMENT_SPACE, NODE_NORMAL_MAP_TANGENT);
        SOCKET_STRING(attribute, "Attribute", UString::new());
        SOCKET_IN_COLOR(vector, "Vector", zero_float3());
        SOCKET_IN_FLOAT(midlevel, "Midlevel", 0.0);
        SOCKET_IN_FLOAT(scale, "Scale", 1.0);
        SOCKET_OUT_VECTOR(displacement, "Displacement");
    }
}

node_define! {
    pub struct RaycastNode: "raycast", SHADER {
        SOCKET_IN_POINT(position, "Position", zero_float3(), SocketType::LINK_POSITION);
        SOCKET_IN_NORMAL(direction, "Direction", zero_float3(), SocketType::LINK_NORMAL);
        SOCKET_IN_FLOAT(length, "Length", 1.0);
        SOCKET_OUT_FLOAT(is_hit, "Is Hit");
        SOCKET_OUT_FLOAT(is_self_hit, "Self Hit");
        SOCKET_OUT_FLOAT(hit_distance, "Hit Distance");
        SOCKET_OUT_POINT(hit_position, "Hit Position");
        SOCKET_OUT_NORMAL(hit_normal, "Hit Normal");
        SOCKET_BOOLEAN(only_local, "Only Local", false);
    }
    fields {
        attribute_outputs: Vec<AttributeOutput> = Vec::new(),
    }
}

node_define! {
    pub struct SceneTimeNode: "scene_time", SHADER {
        SOCKET_OUT_FLOAT(seconds, "Seconds");
        SOCKET_OUT_FLOAT(frame, "Frame");
    }
}

node_define! {
    pub struct VertexColorNode: "vertex_color", SHADER {
        SOCKET_STRING(layer_name, "Layer Name", UString::new());
        SOCKET_OUT_COLOR(color, "Color");
        SOCKET_OUT_FLOAT(alpha, "Alpha");
    }
}

node_define! {
    pub struct ValueNode: "value", SHADER {
        SOCKET_FLOAT(value, "Value", 0.0);
        SOCKET_OUT_FLOAT(value, "Value");
    }
}

/* Convert */

/// Conversion between two types of sockets. There is one node type for each pair (`convert_float_to_color`).
#[derive(Clone, Debug)]
pub struct ConvertNode {
    pub node: NodeBase,
    pub from: Type,
    pub to: Type,
    /// Of the type `from`.
    pub value: Value,
    pub autoconvert: bool,
}

impl ConvertNode {
    pub const TYPES: [Type; 8] = [
        Type::FLOAT,
        Type::INT,
        Type::COLOR,
        Type::VECTOR,
        Type::POINT,
        Type::NORMAL,
        Type::STRING,
        Type::CLOSURE,
    ];

    fn zero_value(from: Type) -> Value {
        match from {
            Type::FLOAT => Value::Float(0.0),
            Type::INT => Value::Int(0),
            Type::STRING => Value::String(UString::new()),
            Type::CLOSURE => Value::Closure,
            _ => Value::Float3(zero_float3()),
        }
    }

    pub fn get_node_type(from: Type, to: Type) -> &'static NodeType {
        static NODE_TYPES: LazyLock<Vec<NodeType>> = LazyLock::new(|| {
            let mut types = Vec::new();
            for from in ConvertNode::TYPES {
                for to in ConvertNode::TYPES {
                    let (from_name, to_name) =
                        (SocketType::type_name(from), SocketType::type_name(to));
                    let mut t = NodeType::new(
                        format!("convert_{from_name}_to_{to_name}"),
                        NodeKind::SHADER,
                        None,
                    );
                    let value = format!("value_{from_name}");
                    let default = ConvertNode::zero_value(from);
                    t.register_input(
                        &value,
                        &value,
                        from,
                        default,
                        None,
                        None,
                        SocketType::LINKABLE,
                    );
                    let value = format!("value_{to_name}");
                    t.register_output(&value, &value, to);
                    types.push(t);
                }
            }
            types
        });
        let index = |t| {
            Self::TYPES
                .iter()
                .position(|&x| x == t)
                .unwrap_or_else(|| panic!("no conversion from or to {}", SocketType::type_name(t)))
        };
        &NODE_TYPES[index(from) * Self::TYPES.len() + index(to)]
    }

    pub fn new(from: Type, to: Type, autoconvert: bool) -> Self {
        let node = NodeBase::new(Self::get_node_type(from, to));
        ConvertNode {
            node,
            from,
            to,
            value: Self::zero_value(from),
            autoconvert,
        }
    }
}

impl SocketValues for ConvertNode {
    fn get_value(&self, index: usize) -> ValueRef<'_> {
        assert!(index == 0);
        self.value.as_ref()
    }
    fn put_value(&mut self, index: usize, value: Value) {
        assert!(
            index == 0 && std::mem::discriminant(&value) == std::mem::discriminant(&self.value)
        );
        self.value = value;
    }
}

impl Node for ConvertNode {
    fn base(&self) -> &NodeBase {
        &self.node
    }
    fn base_mut(&mut self) -> &mut NodeBase {
        &mut self.node
    }
}

/* What the constructors set besides the default values of the sockets. */

impl ImageTextureNode {
    pub fn new() -> Self {
        ImageTextureNode {
            colorspace: U_COLORSPACE_SCENE_LINEAR.into(),
            ..Default::default()
        }
    }
}

impl EnvironmentTextureNode {
    pub fn new() -> Self {
        EnvironmentTextureNode {
            colorspace: U_COLORSPACE_SCENE_LINEAR.into(),
            ..Default::default()
        }
    }
}

impl PrincipledVolumeNode {
    pub fn new() -> Self {
        PrincipledVolumeNode {
            density_attribute: "density".into(),
            temperature_attribute: "temperature".into(),
            ..Default::default()
        }
    }
}

type Create = fn() -> Box<dyn ShaderNodeClass>;

macro_rules! shader_nodes {
    ($($class:ident)+) => { &[$(($class::get_node_type, || Box::new($class::default()))),+] };
}

/// All nodes but the conversions: type, and how to make one.
static SHADER_NODES: &[(fn() -> &'static NodeType, Create)] = shader_nodes! {
    ImageTextureNode
    EnvironmentTextureNode
    SkyTextureNode
    GradientTextureNode
    NoiseTextureNode
    GaborTextureNode
    VoronoiTextureNode
    IESLightNode
    WhiteNoiseTextureNode
    WaveTextureNode
    MagicTextureNode
    CheckerTextureNode
    BrickTextureNode
    NormalNode
    MappingNode
    RGBToBWNode
    MetallicBsdfNode
    GlossyBsdfNode
    GlassBsdfNode
    RefractionBsdfNode
    ToonBsdfNode
    SheenBsdfNode
    DiffuseBsdfNode
    OpenPBRBsdfNode
    PrincipledBsdfNode
    TranslucentBsdfNode
    TransparentBsdfNode
    RayPortalBsdfNode
    SubsurfaceScatteringNode
    EmissionNode
    BackgroundNode
    HoldoutNode
    AmbientOcclusionNode
    AbsorptionVolumeNode
    ScatterVolumeNode
    VolumeCoefficientsNode
    PrincipledVolumeNode
    GeometryNode
    TextureCoordinateNode
    UVMapNode
    LightPathNode
    LightFalloffNode
    ObjectInfoNode
    ParticleInfoNode
    VolumeInfoNode
    ColorNode
    AddClosureNode
    MixClosureNode
    MixClosureWeightNode
    InvertNode
    MixNode
    MixColorNode
    MixFloatNode
    MixVectorNode
    MixVectorNonUniformNode
    CombineColorNode
    CombineXYZNode
    GammaNode
    BrightContrastNode
    SeparateColorNode
    SeparateXYZNode
    GetVectorComponentNode
    HSVNode
    AttributeNode
    CameraNode
    FresnelNode
    LayerWeightNode
    WireframeNode
    WavelengthNode
    BlackbodyNode
    OutputNode
    MapRangeNode
    VectorMapRangeNode
    ClampNode
    OutputAOVNode
    MathNode
    BooleanMathNode
    IntegerMathNode
    VectorMathNode
    VectorRotateNode
    VectorTransformNode
    BumpNode
    RGBCurvesNode
    VectorCurvesNode
    FloatCurveNode
    RGBRampNode
    SetNormalNode
    NormalMapNode
    RadialTilingNode
    TangentNode
    BevelNode
    DisplacementNode
    VectorDisplacementNode
    RaycastNode
    SceneTimeNode
    VertexColorNode
    ValueNode
};

/// Makes the node whose type has this name. `None` if there is no such node.
pub fn create(type_name: &str) -> Option<Box<dyn ShaderNodeClass>> {
    match type_name {
        "image_texture" => return Some(Box::new(ImageTextureNode::new())),
        "environment_texture" => return Some(Box::new(EnvironmentTextureNode::new())),
        "principled_volume" => return Some(Box::new(PrincipledVolumeNode::new())),
        _ => {}
    }
    if type_name.starts_with("convert_") {
        for from in ConvertNode::TYPES {
            for to in ConvertNode::TYPES {
                if ConvertNode::get_node_type(from, to).name == type_name {
                    return Some(Box::new(ConvertNode::new(from, to, false)));
                }
            }
        }
        return None;
    }
    SHADER_NODES
        .iter()
        .find(|n| n.0().name == type_name)
        .map(|n| n.1())
}

/// The types of all shader nodes but the conversions, in the order of the original's file.
pub fn node_types() -> impl Iterator<Item = &'static NodeType> {
    SHADER_NODES.iter().map(|n| n.0())
}
