/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/node_types.h`.

use render_math::{PackedFloat3, PackedTransform};

use crate::svm::types::*;

pod_struct! {
    /// NODE_SHADER_JUMP
    pub struct SVMNodeShaderJump {
        pub offset_surface: i32,
        pub offset_volume: i32,
        pub offset_displacement: i32,
    }
}

pod_struct! {
    /// NODE_JUMP_IF_ZERO
    pub struct SVMNodeJumpIfZero {
        pub jump_offset: i32,
        pub stack_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_JUMP_IF_ONE
    pub struct SVMNodeJumpIfOne {
        pub jump_offset: i32,
        pub stack_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_MATH
    pub struct SVMNodeMath {
        pub math_type: NodeMathType,
        pub value1: SVMInputFloat,
        pub value2: SVMInputFloat,
        pub value3: SVMInputFloat,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_BOOLEAN_MATH
    pub struct SVMNodeBooleanMath {
        pub math_type: NodeBooleanMathType,
        pub value1: SVMInputInt,
        pub value2: SVMInputInt,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_INTEGER_MATH
    pub struct SVMNodeIntegerMath {
        pub math_type: NodeIntegerMathType,
        pub value1: SVMInputInt,
        pub value2: SVMInputInt,
        pub value3: SVMInputInt,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLAMP
    pub struct SVMNodeClamp {
        pub clamp_type: NodeClampType,
        pub min: SVMInputFloat,
        pub max: SVMInputFloat,
        pub value: SVMInputFloat,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_MAPPING / NODE_MAPPING_DERIVATIVE
    pub struct SVMNodeMapping {
        pub mapping_type: NodeMappingType,
        pub vector: SVMInputFloat3,
        pub location: SVMInputFloat3,
        pub rotation: SVMInputFloat3,
        pub scale: SVMInputFloat3,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_NORMAL_MAP
    pub struct SVMNodeNormalMap {
        pub space: NodeNormalMapSpace,
        pub invert_green: i32,
        pub use_original_base: i32,
        pub attr: i32,
        pub attr_sign: i32,
        pub color: SVMInputFloat3,
        pub strength: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_VALUE_F / NODE_VALUE_F_DERIVATIVE
    pub struct SVMNodeValueF {
        pub value: f32,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_VALUE_V / NODE_VALUE_V_DERIVATIVE
    pub struct SVMNodeValueV {
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
        pub value: PackedFloat3,
    }
}

pod_struct! {
    /// NODE_CONVERT / NODE_CONVERT_DERIVATIVE
    pub struct SVMNodeConvert {
        pub convert_type: NodeConvert,
        pub from_offset: SVMStackOffset,
        pub to_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_GEOMETRY / NODE_GEOMETRY_DERIVATIVE
    pub struct SVMNodeGeometry {
        pub geom_type: NodeGeometry,
        pub bump_offset: NodeBumpOffset,
        pub store_derivatives: u8,
        pub out_offset: SVMStackOffset,
        pub bump_filter_width: f32,
    }
}

pod_struct! {
    /// NODE_OBJECT_INFO
    pub struct SVMNodeObjectInfo {
        pub info_type: NodeObjectInfo,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_PARTICLE_INFO
    pub struct SVMNodeParticleInfo {
        pub info_type: NodeParticleInfo,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_HAIR_INFO
    pub struct SVMNodeHairInfo {
        pub info_type: NodeHairInfo,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_POINT_INFO
    pub struct SVMNodePointInfo {
        pub info_type: NodePointInfo,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_LIGHT_PATH
    pub struct SVMNodeLightPath {
        pub path_type: NodeLightPath,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_ATTR / NODE_ATTR_DERIVATIVE
    pub struct SVMNodeAttr {
        pub attr: i32,
        pub missing: SVMInputFloat3,
        pub missing_alpha: SVMInputFloat,
        pub out_offset: SVMStackOffset,
        pub output_type: NodeAttributeOutputType,
        pub bump_offset: NodeBumpOffset,
        pub store_derivatives: u8,
        pub bump_filter_width: f32,
    }
}

pod_struct! {
    /// NODE_TEX_COORD / NODE_TEX_COORD_DERIVATIVE
    pub struct SVMNodeTexCoord {
        pub texco_type: NodeTexCoord,
        pub bump_offset: NodeBumpOffset,
        pub store_derivatives: u8,
        pub out_offset: SVMStackOffset,
        pub bump_filter_width: f32,
    }
}

pod_struct! {
    /// NODE_GAMMA
    pub struct SVMNodeGamma {
        pub color: SVMInputFloat3,
        pub gamma: SVMInputFloat,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Bright/ NODE_BRIGHTCONTRAST
    pub struct SVMNodeBrightContrast {
        pub color: SVMInputFloat3,
        pub bright: SVMInputFloat,
        pub contrast: SVMInputFloat,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_INVERT
    pub struct SVMNodeInvert {
        pub color: SVMInputFloat3,
        pub fac: SVMInputFloat,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_FRESNEL
    pub struct SVMNodeFresnel {
        pub ior: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_LAYER_WEIGHT
    pub struct SVMNodeLayerWeight {
        pub weight_type: NodeBlendWeightType,
        pub blend: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_HSV
    pub struct SVMNodeHSV {
        pub color: SVMInputFloat3,
        pub hue: SVMInputFloat,
        pub sat: SVMInputFloat,
        pub val: SVMInputFloat,
        pub fac: SVMInputFloat,
        pub out_color_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CAMERA
    pub struct SVMNodeCamera {
        pub vector_offset: SVMStackOffset,
        pub zdepth_offset: SVMStackOffset,
        pub distance_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_BLACKBODY
    pub struct SVMNodeBlackbody {
        pub temperature: SVMInputFloat,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_WAVELENGTH
    pub struct SVMNodeWavelength {
        pub wavelength: SVMInputFloat,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_VECTOR_MATH / NODE_VECTOR_MATH_DERIVATIVE
    pub struct SVMNodeVectorMath {
        pub math_type: NodeVectorMathType,
        pub a: SVMInputFloat3,
        pub b: SVMInputFloat3,
        pub c: SVMInputFloat3,
        pub param1: SVMInputFloat,
        pub value_offset: SVMStackOffset,
        pub vector_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_VECTOR_ROTATE
    pub struct SVMNodeVectorRotate {
        pub rotate_type: NodeVectorRotateType,
        pub vector: SVMInputFloat3,
        pub center: SVMInputFloat3,
        pub axis: SVMInputFloat3,
        pub rotation: SVMInputFloat3,
        pub angle: SVMInputFloat,
        pub invert: u8,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_VECTOR_TRANSFORM
    pub struct SVMNodeVectorTransform {
        pub transform_type: NodeVectorTransformType,
        pub convert_from: NodeVectorTransformConvertSpace,
        pub convert_to: NodeVectorTransformConvertSpace,
        pub vector_in: SVMInputFloat3,
        pub vector_out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_SEPARATE_VECTOR / NODE_SEPARATE_VECTOR_DERIVATIVE
    /// One node is emitted per output component (vector_index 0, 1, 2).
    pub struct SVMNodeSeparateVector {
        pub vector: SVMInputFloat3,
        pub vector_index: u8,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_COMBINE_VECTOR / NODE_COMBINE_VECTOR_DERIVATIVE
    /// One node is emitted per input component (vector_index 0, 1, 2).
    pub struct SVMNodeCombineVector {
        pub in_: SVMInputFloat,
        pub vector_index: u8,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_GET_VECTOR_COMPONENT / NODE_GET_VECTOR_COMPONENT_DERIVATIVE
    pub struct SVMNodeGetVectorComponent {
        pub vector: SVMInputFloat3,
        pub index: SVMInputInt,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_SEPARATE_COLOR
    pub struct SVMNodeSeparateColor {
        pub color_type: NodeCombSepColorType,
        pub color: SVMInputFloat3,
        pub red_offset: SVMStackOffset,
        pub green_offset: SVMStackOffset,
        pub blue_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_COMBINE_COLOR
    pub struct SVMNodeCombineColor {
        pub color_type: NodeCombSepColorType,
        pub red: SVMInputFloat,
        pub green: SVMInputFloat,
        pub blue: SVMInputFloat,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_MIX_COLOR
    pub struct SVMNodeMixColor {
        pub blend_type: NodeMix,
        pub a: SVMInputFloat3,
        pub b: SVMInputFloat3,
        pub fac: SVMInputFloat,
        pub use_clamp: u8,
        pub use_clamp_result: u8,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_MIX_FLOAT
    pub struct SVMNodeMixFloat {
        pub fac: SVMInputFloat,
        pub a: SVMInputFloat,
        pub b: SVMInputFloat,
        pub use_clamp: u8,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Mix node (legacy) NODE_MIX
    pub struct SVMNodeMix {
        pub mix_type: NodeMix,
        pub c1: SVMInputFloat3,
        pub c2: SVMInputFloat3,
        pub fac: SVMInputFloat,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_MIX_VECTOR
    pub struct SVMNodeMixVector {
        pub a: SVMInputFloat3,
        pub b: SVMInputFloat3,
        pub fac: SVMInputFloat,
        pub use_clamp: u8,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Mix Vector Non- NODE_MIX_VECTOR_NON_UNIFORM
    pub struct SVMNodeMixVectorNonUniform {
        pub a: SVMInputFloat3,
        pub b: SVMInputFloat3,
        pub fac: SVMInputFloat3,
        pub use_clamp: u8,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_MAP_RANGE
    pub struct SVMNodeMapRange {
        pub range_type: NodeMapRangeType,
        pub value: SVMInputFloat,
        pub from_min: SVMInputFloat,
        pub from_max: SVMInputFloat,
        pub to_min: SVMInputFloat,
        pub to_max: SVMInputFloat,
        pub steps: SVMInputFloat,
        pub result_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_VECTOR_MAP_RANGE
    pub struct SVMNodeVectorMapRange {
        pub range_type: NodeMapRangeType,
        pub use_clamp: u8,
        pub _pad: [u8; 3],
        pub value: SVMInputFloat3,
        pub from_min: SVMInputFloat3,
        pub from_max: SVMInputFloat3,
        pub to_min: SVMInputFloat3,
        pub to_max: SVMInputFloat3,
        pub steps: SVMInputFloat3,
        pub result_offset: SVMStackOffset,
        pub _pad2: [u8; 3],
    }
}

pod_struct! {
    /// NODE_NORMAL
    pub struct SVMNodeNormal {
        pub in_normal: SVMInputFloat3,
        pub out_normal_offset: SVMStackOffset,
        pub out_dot_offset: SVMStackOffset,
        pub _pad: [u8; 2],
        pub direction_x: f32,
        pub direction_y: f32,
        pub direction_z: f32,
    }
}

pod_struct! {
    /// NODE_SET_BUMP
    pub struct SVMNodeSetBump {
        pub scale: SVMInputFloat,
        pub strength: SVMInputFloat,
        pub bump_filter_width: f32,
        pub normal_offset: SVMStackOffset,
        pub invert: u8,
        pub use_object_space: u8,
        pub center_offset: SVMStackOffset,
        pub dx_offset: SVMStackOffset,
        pub dy_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub bump_state_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_ENTER_BUMP_EVAL
    pub struct SVMNodeEnterBumpEval {
        pub state_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_SET_DISPLACEMENT
    pub struct SVMNodeSetDisplacement {
        pub fac_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_DISPLACEMENT
    pub struct SVMNodeDisplacement {
        pub space: NodeNormalMapSpace,
        pub height: SVMInputFloat,
        pub midlevel: SVMInputFloat,
        pub scale: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_VECTOR_DISPLACEMENT
    pub struct SVMNodeVectorDisplacement {
        pub space: NodeNormalMapSpace,
        pub vector: SVMInputFloat3,
        pub midlevel: SVMInputFloat,
        pub scale: SVMInputFloat,
        pub attr: i32,
        pub attr_sign: i32,
        pub displacement_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_LEAVE_BUMP_EVAL
    pub struct SVMNodeLeaveBumpEval {
        pub state_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_TEX_NOISE
    pub struct SVMNodeTexNoise {
        pub dimensions: u32,
        pub noise_type: NodeNoiseType,
        pub normalize: u32,
        pub w: SVMInputFloat,
        pub scale: SVMInputFloat,
        pub detail: SVMInputFloat,
        pub roughness: SVMInputFloat,
        pub lacunarity: SVMInputFloat,
        pub offset: SVMInputFloat,
        pub gain: SVMInputFloat,
        pub distortion: SVMInputFloat,
        pub vector: SVMStackOffset,
        pub value_offset: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_TEX_VORONOI
    pub struct SVMNodeTexVoronoi {
        pub dimensions: u32,
        pub feature: NodeVoronoiFeature,
        pub metric: NodeVoronoiDistanceMetric,
        pub w: SVMInputFloat,
        pub scale: SVMInputFloat,
        pub detail: SVMInputFloat,
        pub roughness: SVMInputFloat,
        pub lacunarity: SVMInputFloat,
        pub smoothness: SVMInputFloat,
        pub exponent: SVMInputFloat,
        pub randomness: SVMInputFloat,
        pub normalize: u8,
        pub coord: SVMStackOffset,
        pub distance_offset: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub position_offset: SVMStackOffset,
        pub w_out_offset: SVMStackOffset,
        pub radius_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_TEX_GABOR
    pub struct SVMNodeTexGabor {
        pub gabor_type: NodeGaborType,
        pub orientation_3d: SVMInputFloat3,
        pub scale: SVMInputFloat,
        pub frequency: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub orientation_2d: SVMInputFloat,
        pub coordinates: SVMStackOffset,
        pub value_offset: SVMStackOffset,
        pub phase_offset: SVMStackOffset,
        pub intensity_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_TEX_WAVE
    pub struct SVMNodeTexWave {
        pub wave_type: NodeWaveType,
        pub bands_direction: NodeWaveBandsDirection,
        pub rings_direction: NodeWaveRingsDirection,
        pub profile: NodeWaveProfile,
        pub scale: SVMInputFloat,
        pub distortion: SVMInputFloat,
        pub detail: SVMInputFloat,
        pub dscale: SVMInputFloat,
        pub droughness: SVMInputFloat,
        pub phase: SVMInputFloat,
        pub co: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_TEX_MAGIC
    pub struct SVMNodeTexMagic {
        pub scale: SVMInputFloat,
        pub distortion: SVMInputFloat,
        pub depth: u8,
        pub co: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_TEX_CHECKER
    pub struct SVMNodeTexChecker {
        pub color1: SVMInputFloat3,
        pub color2: SVMInputFloat3,
        pub scale: SVMInputFloat,
        pub co: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_TEX_BRICK
    pub struct SVMNodeTexBrick {
        pub color1: SVMInputFloat3,
        pub color2: SVMInputFloat3,
        pub mortar: SVMInputFloat3,
        pub scale: SVMInputFloat,
        pub mortar_size: SVMInputFloat,
        pub bias: SVMInputFloat,
        pub brick_width: SVMInputFloat,
        pub row_height: SVMInputFloat,
        pub mortar_smooth: SVMInputFloat,
        pub offset_amount: f32,
        pub squash_amount: f32,
        pub offset_frequency: u8,
        pub squash_frequency: u8,
        pub co: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_TEX_WHITE_NOISE
    pub struct SVMNodeTexWhiteNoise {
        pub dimensions: u32,
        pub vector: SVMInputFloat3,
        pub w: SVMInputFloat,
        pub value_offset: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_TEX_GRADIENT
    pub struct SVMNodeTexGradient {
        pub gradient_type: NodeGradientType,
        pub co: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
        pub color_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_TEX_IMAGE / NODE_TEX_IMAGE_DERIVATIVE
    pub struct SVMNodeTexImage {
        pub id: i32,
        /// NodeImageProjection
        pub projection: u32,
        pub missing: SVMInputFloat3,
        pub missing_alpha: SVMInputFloat,
        pub flags: u8,
        pub co: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub alpha_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_TEX_IMAGE_BOX / NODE_TEX_IMAGE_BOX_DERIVATIVE
    pub struct SVMNodeTexImageBox {
        pub id: i32,
        pub blend: f32,
        pub missing: SVMInputFloat3,
        pub missing_alpha: SVMInputFloat,
        pub flags: u8,
        pub co: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub alpha_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_TEX_ENVIRONMENT / NODE_TEX_ENVIRONMENT_DERIVATIVE
    pub struct SVMNodeTexEnvironment {
        pub id: i32,
        pub projection: NodeEnvironmentProjection,
        pub missing: SVMInputFloat3,
        pub missing_alpha: SVMInputFloat,
        pub flags: u8,
        pub co: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub alpha_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// NODE_TEX_SKY
    pub struct SVMNodeTexSky {
        pub sky_type: NodeSkyType,
        pub dir_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Sky Texture Preetham/Hosek data: follows SVMNodeTexSky header.
    pub struct SVMNodeTexSkyPreethamData {
        pub phi: f32,
        pub theta: f32,
        pub radiance_x: f32,
        pub radiance_y: f32,
        pub radiance_z: f32,
        pub config_x: [f32; 9],
        pub config_y: [f32; 9],
        pub config_z: [f32; 9],
    }
}

pod_struct! {
    /// Sky Texture Nishita data: follows SVMNodeTexSky header.
    pub struct SVMNodeTexSkyNishitaData {
        pub pixel_bottom_x: f32,
        pub pixel_bottom_y: f32,
        pub pixel_bottom_z: f32,
        pub pixel_top_x: f32,
        pub pixel_top_y: f32,
        pub pixel_top_z: f32,
        pub sun_elevation: f32,
        pub sun_rotation: f32,
        pub angular_diameter: f32,
        pub sun_intensity: f32,
        pub earth_intersection_angle: f32,
        pub texture_id: u32,
    }
}

pod_struct! {
    /// NODE_RGB_RAMP
    /// Only covers the fixed header; variable-length table data follows.
    pub struct SVMNodeRGBRamp {
        pub table_size: u32,
        pub fac: SVMInputFloat,
        pub interpolate: u8,
        pub color_offset: SVMStackOffset,
        pub alpha_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_CURVES
    /// Only covers the fixed header; variable-length table data follows.
    pub struct SVMNodeCurves {
        pub color: SVMInputFloat3,
        pub fac: SVMInputFloat,
        pub min_x: f32,
        pub max_x: f32,
        pub table_size: u32,
        pub extrapolate: u8,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_FLOAT_CURVE
    /// Only covers the fixed header; variable-length table data follows.
    pub struct SVMNodeFloatCurve {
        pub fac: SVMInputFloat,
        pub value_in: SVMInputFloat,
        pub min_x: f32,
        pub max_x: f32,
        pub table_size: u32,
        pub extrapolate: u8,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_TANGENT / NODE_TANGENT_DERIVATIVE
    pub struct SVMNodeTangent {
        pub direction_type: NodeTangentDirectionType,
        pub axis: NodeTangentAxis,
        pub attr: i32,
        pub tangent_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_WIREFRAME
    pub struct SVMNodeWireframe {
        pub in_size: SVMInputFloat,
        pub bump_filter_width: f32,
        pub use_pixel_size: u8,
        pub bump_offset: NodeBumpOffset,
        pub out_fac_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_IES
    pub struct SVMNodeIES {
        pub strength: SVMInputFloat,
        pub slot: u32,
        pub vector_offset: SVMStackOffset,
        pub fac_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_CLOSURE_SET_WEIGHT
    pub struct SVMNodeClosureSetWeight {
        pub rgb: PackedFloat3,
    }
}

pod_struct! {
    /// NODE_CLOSURE_WEIGHT
    pub struct SVMNodeClosureWeight {
        pub weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLOSURE_SET_NORMAL
    pub struct SVMNodeClosureSetNormal {
        pub direction_offset: SVMStackOffset,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// NODE_CLOSURE_EMISSION
    pub struct SVMNodeClosureEmission {
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLOSURE_BACKGROUND
    pub struct SVMNodeClosureBackground {
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLOSURE_HOLDOUT
    pub struct SVMNodeClosureHoldout {
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_EMISSION_WEIGHT
    pub struct SVMNodeEmissionWeight {
        pub color: SVMInputFloat3,
        pub strength: SVMInputFloat,
    }
}

pod_struct! {
    /// NODE_MIX_CLOSURE
    pub struct SVMNodeMixClosure {
        pub fac: SVMInputFloat,
        pub in_weight_offset: SVMStackOffset,
        pub weight1_offset: SVMStackOffset,
        pub weight2_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_LIGHT_FALLOFF
    pub struct SVMNodeLightFalloff {
        pub falloff_type: NodeLightFalloff,
        pub strength: SVMInputFloat,
        pub smooth: SVMInputFloat,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLOSURE_VOLUME
    pub struct SVMNodeClosureVolume {
        pub closure_type: ClosureType,
        pub density: SVMInputFloat,
        pub param1: SVMInputFloat,
        pub param_extra: SVMInputFloat,
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_VOLUME_COEFFICIENTS
    pub struct SVMNodeVolumeCoefficients {
        pub closure_type: ClosureType,
        pub absorption_coeffs: SVMInputFloat3,
        pub emission_coeffs: SVMInputFloat3,
        pub param1: SVMInputFloat,
        pub param_extra: SVMInputFloat,
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_PRINCIPLED_VOLUME
    pub struct SVMNodePrincipledVolume {
        pub absorption_color: SVMInputFloat3,
        pub emission_color: SVMInputFloat3,
        pub blackbody_tint: SVMInputFloat3,
        pub density: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub emission: SVMInputFloat,
        pub blackbody: SVMInputFloat,
        pub temperature: SVMInputFloat,
        pub attr_density: i32,
        pub attr_color: i32,
        pub attr_temperature: i32,
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_CLOSURE_BSDF. Common header for all BSDFs, followed by data defined below.
    pub struct SVMNodeClosureBsdf {
        pub closure_type: ClosureType,
        pub mix_weight_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Simple BSDFs.
    pub struct SVMNodeSimpleBsdfData {
        pub param1: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Diffuse BSDF.
    pub struct SVMNodeDiffuseBsdfData {
        pub color: SVMInputFloat3,
        pub roughness: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Toon BSDF.
    pub struct SVMNodeToonBsdfData {
        pub size: SVMInputFloat,
        pub smooth: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Ray Portal BSDF.
    pub struct SVMNodeRayPortalBsdfData {
        pub direction: SVMInputFloat3,
        pub position_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Glossy BSDF.
    pub struct SVMNodeGlossyBsdfData {
        pub color: SVMInputFloat3,
        pub roughness: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub rotation: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub tangent_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Refraction BSDF.
    pub struct SVMNodeRefractionBsdfData {
        pub roughness: SVMInputFloat,
        pub ior: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Glass BSDF.
    pub struct SVMNodeGlassBsdfData {
        pub color: SVMInputFloat3,
        pub roughness: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub rotation: SVMInputFloat,
        pub ior: SVMInputFloat,
        pub thin_film_thickness: SVMInputFloat,
        pub thin_film_ior: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub tangent_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Metallic BSDF.
    pub struct SVMNodeMetallicBsdfData {
        pub distribution: ClosureType,
        /// IOR (physical) or Base Color (F82)
        pub base_ior: SVMInputFloat3,
        /// Extinction (physical) or Edge Tint (F82)
        pub edge_tint_k: SVMInputFloat3,
        pub roughness: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub rotation: SVMInputFloat,
        pub thin_film_thickness: SVMInputFloat,
        pub thin_film_ior: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub tangent_offset: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}

pod_struct! {
    /// Hair BSDF.
    pub struct SVMNodeHairBsdfData {
        pub roughness1: SVMInputFloat,
        pub roughness2: SVMInputFloat,
        pub offset: SVMInputFloat,
        pub tangent_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Bssrdf.
    pub struct SVMNodeBssrdfData {
        pub radius: SVMInputFloat3,
        pub scale: SVMInputFloat,
        pub ior: SVMInputFloat,
        pub anisotropy: SVMInputFloat,
        pub roughness: SVMInputFloat,
        pub normal_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Principled BSDF.
    pub struct SVMNodePrincipledBsdfData {
        pub distribution: ClosureType,
        pub ior: SVMInputFloat,
        pub roughness: SVMInputFloat,
        /// Weights
        pub sheen_weight: SVMInputFloat,
        pub coat_weight: SVMInputFloat,
        pub metallic: SVMInputFloat,
        pub transmission_weight: SVMInputFloat,
        pub subsurface_weight: SVMInputFloat,
        /// Base.
        pub base_color: SVMInputFloat3,
        pub alpha: SVMInputFloat,
        pub diffuse_roughness: SVMInputFloat,
        /// Normals and tangents.
        pub normal_offset: SVMStackOffset,
        pub tangent_offset: SVMStackOffset,
        pub coat_normal_offset: SVMStackOffset,
        pub _pad: [u8; 1],
        /// Specular.
        pub specular_tint: SVMInputFloat3,
        pub specular_ior_level: SVMInputFloat,
        pub anisotropic: SVMInputFloat,
        pub anisotropic_rotation: SVMInputFloat,
        /// Transmission.
        pub transmission_dispersion_scale: SVMInputFloat,
        pub transmission_dispersion_abbe_number: SVMInputFloat,
        /// Emission.
        pub emission_color: SVMInputFloat3,
        pub emission_strength: SVMInputFloat,
        /// Sheen.
        pub sheen_tint: SVMInputFloat3,
        pub sheen_roughness: SVMInputFloat,
        /// Coat.
        pub coat_tint: SVMInputFloat3,
        pub coat_roughness: SVMInputFloat,
        pub coat_ior: SVMInputFloat,
        /// Subsurface.
        pub subsurface_method: ClosureType,
        pub subsurface_radius: SVMInputFloat3,
        pub subsurface_scale: SVMInputFloat,
        pub subsurface_ior: SVMInputFloat,
        pub subsurface_anisotropy: SVMInputFloat,
        /// Thin film.
        pub thin_film_thickness: SVMInputFloat,
        pub thin_film_ior: SVMInputFloat,
        /// Thin wall.
        pub thin_wall: SVMInputInt,
    }
}

pod_struct! {
    /// OpenPBR BSDF.
    pub struct SVMNodeOpenPBRBsdfData {
        /// Base
        pub base_weight: SVMInputFloat,
        pub base_color: SVMInputFloat3,
        pub base_metalness: SVMInputFloat,
        pub base_diffuse_roughness: SVMInputFloat,
        /// Specular
        pub specular_weight: SVMInputFloat,
        pub specular_color: SVMInputFloat3,
        pub specular_roughness: SVMInputFloat,
        pub specular_roughness_anisotropy: SVMInputFloat,
        pub specular_ior: SVMInputFloat,
        /// Transmission
        pub transmission_weight: SVMInputFloat,
        pub transmission_color: SVMInputFloat3,
        pub transmission_dispersion_scale: SVMInputFloat,
        pub transmission_dispersion_abbe_number: SVMInputFloat,
        /// Subsurface Scattering
        pub subsurface_weight: SVMInputFloat,
        pub subsurface_color: SVMInputFloat3,
        pub subsurface_radius: SVMInputFloat,
        pub subsurface_radius_scale: SVMInputFloat3,
        pub subsurface_scatter_anisotropy: SVMInputFloat,
        /// Coat
        pub coat_weight: SVMInputFloat,
        pub coat_color: SVMInputFloat3,
        pub coat_roughness: SVMInputFloat,
        pub coat_roughness_anisotropy: SVMInputFloat,
        pub coat_ior: SVMInputFloat,
        pub coat_darkening: SVMInputFloat,
        /// Fuzz
        pub fuzz_weight: SVMInputFloat,
        pub fuzz_color: SVMInputFloat3,
        pub fuzz_roughness: SVMInputFloat,
        /// Thin-Film
        pub thin_film_weight: SVMInputFloat,
        pub thin_film_thickness: SVMInputFloat,
        pub thin_film_ior: SVMInputFloat,
        /// Emission
        pub emission_luminance: SVMInputFloat,
        pub emission_color: SVMInputFloat3,
        /// Geometry
        pub geometry_opacity: SVMInputFloat,
        pub geometry_thin_walled: SVMInputInt,
        pub geometry_normal_offset: SVMStackOffset,
        pub geometry_tangent_offset: SVMStackOffset,
        pub geometry_coat_normal_offset: SVMStackOffset,
        pub geometry_coat_tangent_offset: SVMStackOffset,
    }
}

pod_struct! {
    /// Principled Hair BSDF.
    pub struct SVMNodePrincipledHairBsdfData {
        pub parametrization: NodePrincipledHairParametrization,
        pub color: SVMInputFloat3,
        pub tint: SVMInputFloat3,
        pub absorption_coefficient: SVMInputFloat3,
        pub roughness: SVMInputFloat,
        pub random_roughness: SVMInputFloat,
        pub offset: SVMInputFloat,
        pub ior: SVMInputFloat,
        pub random: SVMInputFloat,
        pub melanin: SVMInputFloat,
        pub melanin_redness: SVMInputFloat,
        pub coat: SVMInputFloat,
        pub aspect_ratio: SVMInputFloat,
        pub radial_roughness: SVMInputFloat,
        pub random_color: SVMInputFloat,
        pub R: SVMInputFloat,
        pub TT: SVMInputFloat,
        pub TRT: SVMInputFloat,
        pub attr_random: i32,
        pub attr_normal: i32,
    }
}

pod_struct! {
    /// NODE_BEVEL
    pub struct SVMNodeBevel {
        pub radius: SVMInputFloat,
        pub num_samples: u8,
        pub normal_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 1],
    }
}

pod_struct! {
    /// NODE_AMBIENT_OCCLUSION
    pub struct SVMNodeAmbientOcclusion {
        pub color: SVMInputFloat3,
        pub dist: SVMInputFloat,
        pub flags: u8,
        pub samples: u8,
        pub normal_offset: SVMStackOffset,
        pub out_ao_offset: SVMStackOffset,
        pub out_color_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_RAYCAST
    pub struct SVMNodeRaycast {
        pub position: SVMInputFloat3,
        pub direction: SVMInputFloat3,
        pub distance: SVMInputFloat,
        pub bump_filter_width: f32,
        pub only_local: u8,
        pub _pad1: u8,
        pub num_attributes: u16,
        pub is_hit_offset: SVMStackOffset,
        pub is_self_hit_offset: SVMStackOffset,
        pub hit_distance_offset: SVMStackOffset,
        pub hit_position_offset: SVMStackOffset,
        pub hit_normal_offset: SVMStackOffset,
        pub _pad2: [u8; 3],
    }
}

pod_struct! {
    /// NODE_AOV_COLOR
    pub struct SVMNodeAOVColor {
        pub aov_offset: i32,
        pub color: SVMInputFloat3,
    }
}

pod_struct! {
    /// NODE_AOV_VALUE
    pub struct SVMNodeAOVValue {
        pub aov_offset: i32,
        pub value: SVMInputFloat,
    }
}

pod_struct! {
    /// NODE_RADIAL_TILING
    pub struct SVMNodeRadialTiling {
        pub vector: SVMInputFloat3,
        pub r_gon_sides: SVMInputFloat,
        pub r_gon_roundness: SVMInputFloat,
        pub normalize_r_gon_parameter: u8,
        pub segment_coordinates_offset: SVMStackOffset,
        pub segment_id_offset: SVMStackOffset,
        pub max_unit_parameter_offset: SVMStackOffset,
        pub x_axis_A_angle_bisector_offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// NODE_TEXTURE_MAPPING, followed by Transform data in the bytecode.
    pub struct SVMNodeTextureMapping {
        pub vec_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
        pub tfm: PackedTransform,
    }
}

pod_struct! {
    /// NODE_MIN_MAX
    pub struct SVMNodeMinMax {
        pub vec_offset: SVMStackOffset,
        pub out_offset: SVMStackOffset,
        pub _pad: [u8; 2],
        pub mn: PackedFloat3,
        pub mx: PackedFloat3,
    }
}

pod_struct! {
    /// NODE_SCENE_TIME
    pub struct SVMNodeSceneTime {
        pub seconds_out: SVMStackOffset,
        pub frame_out: SVMStackOffset,
        pub _pad: [u8; 2],
    }
}
