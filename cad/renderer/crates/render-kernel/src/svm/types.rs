/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/types.h`. (and `kernel/svm/node_types_template.h`, which it includes)

/* Stack */

/// Stack offset type. Stack offsets are in the range [0, SVM_STACK_SIZE].
pub type SVMStackOffset = u8;

/// Bit mask for encoding stack offset as NaN.
pub const SVM_INPUT_STACK_OFFSET_MASK: u32 = 0x7FC00000;

/// SVM stack has a fixed size
pub const SVM_STACK_SIZE: usize = 255;
/// SVM stack offsets with this value indicate that it's not on the stack
pub const SVM_STACK_INVALID: SVMStackOffset = 255;

pub const SVM_BUMP_EVAL_STATE_SIZE: usize = 10;

pub const CLOSURE_WEIGHT_CUTOFF: f32 = 1e-5;
pub const THINFILM_THICKNESS_CUTOFF: f32 = 0.1;

pod_struct! {
    /// Store int value and stack offset.
    pub struct SVMInputInt {
        pub value: i32,
        pub offset: SVMStackOffset,
        pub _pad: [u8; 3],
    }
}

pod_struct! {
    /// Encodes a node float input, as either float value or a stack offset
    /// encoded in a NaN bit pattern.
    pub struct SVMInputFloat {
        pub bits: u32,
    }
}

pod_struct! {
    /// Encodes a node float input, as either float3 value or a stack offset
    /// encoded in a NaN bit pattern in the x component.
    pub struct SVMInputFloat3 {
        pub x: SVMInputFloat,
        pub y: SVMInputFloat,
        pub z: SVMInputFloat,
    }
}

/// Nodes
pub type ShaderNodeType = u32;
pub const NODE_END: ShaderNodeType = 0;
pub const NODE_SHADER_JUMP: ShaderNodeType = 1;
pub const NODE_CLOSURE_BSDF: ShaderNodeType = 2;
pub const NODE_CLOSURE_EMISSION: ShaderNodeType = 3;
pub const NODE_CLOSURE_BACKGROUND: ShaderNodeType = 4;
pub const NODE_CLOSURE_SET_WEIGHT: ShaderNodeType = 5;
pub const NODE_CLOSURE_WEIGHT: ShaderNodeType = 6;
pub const NODE_EMISSION_WEIGHT: ShaderNodeType = 7;
pub const NODE_MIX_CLOSURE: ShaderNodeType = 8;
pub const NODE_JUMP_IF_ZERO: ShaderNodeType = 9;
pub const NODE_JUMP_IF_ONE: ShaderNodeType = 10;
pub const NODE_GEOMETRY: ShaderNodeType = 11;
pub const NODE_GEOMETRY_DERIVATIVE: ShaderNodeType = 12;
pub const NODE_CONVERT: ShaderNodeType = 13;
pub const NODE_CONVERT_DERIVATIVE: ShaderNodeType = 14;
pub const NODE_TEX_COORD: ShaderNodeType = 15;
pub const NODE_TEX_COORD_DERIVATIVE: ShaderNodeType = 16;
pub const NODE_VALUE_F: ShaderNodeType = 17;
pub const NODE_VALUE_F_DERIVATIVE: ShaderNodeType = 18;
pub const NODE_VALUE_V: ShaderNodeType = 19;
pub const NODE_VALUE_V_DERIVATIVE: ShaderNodeType = 20;
pub const NODE_ATTR: ShaderNodeType = 21;
pub const NODE_ATTR_DERIVATIVE: ShaderNodeType = 22;
pub const NODE_SET_DISPLACEMENT: ShaderNodeType = 23;
pub const NODE_DISPLACEMENT: ShaderNodeType = 24;
pub const NODE_VECTOR_DISPLACEMENT: ShaderNodeType = 25;
pub const NODE_TEX_IMAGE: ShaderNodeType = 26;
pub const NODE_TEX_IMAGE_DERIVATIVE: ShaderNodeType = 27;
pub const NODE_TEX_IMAGE_BOX: ShaderNodeType = 28;
pub const NODE_TEX_IMAGE_BOX_DERIVATIVE: ShaderNodeType = 29;
pub const NODE_TEX_NOISE: ShaderNodeType = 30;
pub const NODE_SET_BUMP: ShaderNodeType = 31;
pub const NODE_CLOSURE_SET_NORMAL: ShaderNodeType = 32;
pub const NODE_ENTER_BUMP_EVAL: ShaderNodeType = 33;
pub const NODE_LEAVE_BUMP_EVAL: ShaderNodeType = 34;
pub const NODE_HSV: ShaderNodeType = 35;
pub const NODE_CLOSURE_HOLDOUT: ShaderNodeType = 36;
pub const NODE_FRESNEL: ShaderNodeType = 37;
pub const NODE_LAYER_WEIGHT: ShaderNodeType = 38;
pub const NODE_CLOSURE_VOLUME: ShaderNodeType = 39;
pub const NODE_VOLUME_COEFFICIENTS: ShaderNodeType = 40;
pub const NODE_PRINCIPLED_VOLUME: ShaderNodeType = 41;
pub const NODE_MATH: ShaderNodeType = 42;
pub const NODE_BOOLEAN_MATH: ShaderNodeType = 43;
pub const NODE_INTEGER_MATH: ShaderNodeType = 44;
pub const NODE_VECTOR_MATH: ShaderNodeType = 45;
pub const NODE_VECTOR_MATH_DERIVATIVE: ShaderNodeType = 46;
pub const NODE_RGB_RAMP: ShaderNodeType = 47;
pub const NODE_GAMMA: ShaderNodeType = 48;
pub const NODE_BRIGHTCONTRAST: ShaderNodeType = 49;
pub const NODE_LIGHT_PATH: ShaderNodeType = 50;
pub const NODE_OBJECT_INFO: ShaderNodeType = 51;
pub const NODE_PARTICLE_INFO: ShaderNodeType = 52;
pub const NODE_HAIR_INFO: ShaderNodeType = 53;
pub const NODE_POINT_INFO: ShaderNodeType = 54;
pub const NODE_TEXTURE_MAPPING: ShaderNodeType = 55;
pub const NODE_TEXTURE_MAPPING_DERIVATIVE: ShaderNodeType = 56;
pub const NODE_MAPPING: ShaderNodeType = 57;
pub const NODE_MAPPING_DERIVATIVE: ShaderNodeType = 58;
pub const NODE_MIN_MAX: ShaderNodeType = 59;
pub const NODE_CAMERA: ShaderNodeType = 60;
pub const NODE_TEX_ENVIRONMENT: ShaderNodeType = 61;
pub const NODE_TEX_ENVIRONMENT_DERIVATIVE: ShaderNodeType = 62;
pub const NODE_TEX_SKY: ShaderNodeType = 63;
pub const NODE_TEX_GRADIENT: ShaderNodeType = 64;
pub const NODE_TEX_VORONOI: ShaderNodeType = 65;
pub const NODE_TEX_GABOR: ShaderNodeType = 66;
pub const NODE_TEX_WAVE: ShaderNodeType = 67;
pub const NODE_TEX_MAGIC: ShaderNodeType = 68;
pub const NODE_TEX_CHECKER: ShaderNodeType = 69;
pub const NODE_TEX_BRICK: ShaderNodeType = 70;
pub const NODE_TEX_WHITE_NOISE: ShaderNodeType = 71;
pub const NODE_NORMAL: ShaderNodeType = 72;
pub const NODE_LIGHT_FALLOFF: ShaderNodeType = 73;
pub const NODE_IES: ShaderNodeType = 74;
pub const NODE_CURVES: ShaderNodeType = 75;
pub const NODE_TANGENT: ShaderNodeType = 76;
pub const NODE_TANGENT_DERIVATIVE: ShaderNodeType = 77;
pub const NODE_NORMAL_MAP: ShaderNodeType = 78;
pub const NODE_RADIAL_TILING: ShaderNodeType = 79;
pub const NODE_INVERT: ShaderNodeType = 80;
pub const NODE_MIX: ShaderNodeType = 81;
pub const NODE_SEPARATE_COLOR: ShaderNodeType = 82;
pub const NODE_COMBINE_COLOR: ShaderNodeType = 83;
pub const NODE_SEPARATE_VECTOR: ShaderNodeType = 84;
pub const NODE_SEPARATE_VECTOR_DERIVATIVE: ShaderNodeType = 85;
pub const NODE_COMBINE_VECTOR: ShaderNodeType = 86;
pub const NODE_COMBINE_VECTOR_DERIVATIVE: ShaderNodeType = 87;
pub const NODE_GET_VECTOR_COMPONENT: ShaderNodeType = 88;
pub const NODE_GET_VECTOR_COMPONENT_DERIVATIVE: ShaderNodeType = 89;
pub const NODE_VECTOR_ROTATE: ShaderNodeType = 90;
pub const NODE_VECTOR_TRANSFORM: ShaderNodeType = 91;
pub const NODE_WIREFRAME: ShaderNodeType = 92;
pub const NODE_WAVELENGTH: ShaderNodeType = 93;
pub const NODE_BLACKBODY: ShaderNodeType = 94;
pub const NODE_MAP_RANGE: ShaderNodeType = 95;
pub const NODE_VECTOR_MAP_RANGE: ShaderNodeType = 96;
pub const NODE_CLAMP: ShaderNodeType = 97;
pub const NODE_BEVEL: ShaderNodeType = 98;
pub const NODE_AMBIENT_OCCLUSION: ShaderNodeType = 99;
pub const NODE_RAYCAST: ShaderNodeType = 100;
pub const NODE_AOV_START: ShaderNodeType = 101;
pub const NODE_AOV_COLOR: ShaderNodeType = 102;
pub const NODE_AOV_VALUE: ShaderNodeType = 103;
pub const NODE_FLOAT_CURVE: ShaderNodeType = 104;
pub const NODE_MIX_COLOR: ShaderNodeType = 105;
pub const NODE_MIX_FLOAT: ShaderNodeType = 106;
pub const NODE_MIX_VECTOR: ShaderNodeType = 107;
pub const NODE_MIX_VECTOR_NON_UNIFORM: ShaderNodeType = 108;
pub const NODE_SCENE_TIME: ShaderNodeType = 109;
pub const NODE_NONE: ShaderNodeType = 110;
pub const NODE_PAD1: ShaderNodeType = 111;
pub const NODE_NUM: ShaderNodeType = 112;

pub type NodeAttributeOutputType = u8;
pub const NODE_ATTR_OUTPUT_FLOAT3: NodeAttributeOutputType = 0;
pub const NODE_ATTR_OUTPUT_FLOAT: NodeAttributeOutputType = 1;
pub const NODE_ATTR_OUTPUT_FLOAT_ALPHA: NodeAttributeOutputType = 2;

pub type NodeAttributeType = u8;
pub const NODE_ATTR_FLOAT: NodeAttributeType = 0;
pub const NODE_ATTR_FLOAT2: NodeAttributeType = 1;
pub const NODE_ATTR_FLOAT3: NodeAttributeType = 2;
pub const NODE_ATTR_FLOAT4: NodeAttributeType = 3;
pub const NODE_ATTR_RGBA: NodeAttributeType = 4;
pub const NODE_ATTR_MATRIX: NodeAttributeType = 5;
pub const NODE_ATTR_QUATERNION: NodeAttributeType = 6;
pub const NODE_ATTR_SPHERICAL_HARMONICS_REST: NodeAttributeType = 7;

pub type NodeGeometry = u8;
pub const NODE_GEOM_P: NodeGeometry = 0;
pub const NODE_GEOM_N: NodeGeometry = 1;
pub const NODE_GEOM_T: NodeGeometry = 2;
pub const NODE_GEOM_I: NodeGeometry = 3;
pub const NODE_GEOM_Ng: NodeGeometry = 4;
pub const NODE_GEOM_uv: NodeGeometry = 5;

pub type NodeObjectInfo = u32;
pub const NODE_INFO_OB_LOCATION: NodeObjectInfo = 0;
pub const NODE_INFO_OB_COLOR: NodeObjectInfo = 1;
pub const NODE_INFO_OB_ALPHA: NodeObjectInfo = 2;
pub const NODE_INFO_OB_INDEX: NodeObjectInfo = 3;
pub const NODE_INFO_MAT_INDEX: NodeObjectInfo = 4;
pub const NODE_INFO_OB_RANDOM: NodeObjectInfo = 5;

pub type NodeParticleInfo = u32;
pub const NODE_INFO_PAR_INDEX: NodeParticleInfo = 0;
pub const NODE_INFO_PAR_RANDOM: NodeParticleInfo = 1;
pub const NODE_INFO_PAR_AGE: NodeParticleInfo = 2;
pub const NODE_INFO_PAR_LIFETIME: NodeParticleInfo = 3;
pub const NODE_INFO_PAR_LOCATION: NodeParticleInfo = 4;
/// NODE_INFO_PAR_ROTATION,
pub const NODE_INFO_PAR_SIZE: NodeParticleInfo = 5;
pub const NODE_INFO_PAR_VELOCITY: NodeParticleInfo = 6;
pub const NODE_INFO_PAR_ANGULAR_VELOCITY: NodeParticleInfo = 7;

pub type NodeHairInfo = u32;
pub const NODE_INFO_CURVE_IS_STRAND: NodeHairInfo = 0;
pub const NODE_INFO_CURVE_INTERCEPT: NodeHairInfo = 1;
pub const NODE_INFO_CURVE_LENGTH: NodeHairInfo = 2;
pub const NODE_INFO_CURVE_THICKNESS: NodeHairInfo = 3;
pub const NODE_INFO_CURVE_TANGENT_NORMAL: NodeHairInfo = 4;
pub const NODE_INFO_CURVE_RANDOM: NodeHairInfo = 5;

pub type NodePointInfo = u32;
pub const NODE_INFO_POINT_POSITION: NodePointInfo = 0;
pub const NODE_INFO_POINT_RADIUS: NodePointInfo = 1;
pub const NODE_INFO_POINT_RANDOM: NodePointInfo = 2;

pub type NodeLightPath = u32;
pub const NODE_LP_camera: NodeLightPath = 0;
pub const NODE_LP_shadow: NodeLightPath = 1;
pub const NODE_LP_diffuse: NodeLightPath = 2;
pub const NODE_LP_glossy: NodeLightPath = 3;
pub const NODE_LP_singular: NodeLightPath = 4;
pub const NODE_LP_reflection: NodeLightPath = 5;
pub const NODE_LP_transmission: NodeLightPath = 6;
pub const NODE_LP_volume_scatter: NodeLightPath = 7;
pub const NODE_LP_backfacing: NodeLightPath = 8;
pub const NODE_LP_ray_length: NodeLightPath = 9;
pub const NODE_LP_ray_depth: NodeLightPath = 10;
pub const NODE_LP_ray_diffuse: NodeLightPath = 11;
pub const NODE_LP_ray_glossy: NodeLightPath = 12;
pub const NODE_LP_ray_transparent: NodeLightPath = 13;
pub const NODE_LP_ray_transmission: NodeLightPath = 14;
pub const NODE_LP_ray_portal: NodeLightPath = 15;

pub type NodeLightFalloff = u32;
pub const NODE_LIGHT_FALLOFF_QUADRATIC: NodeLightFalloff = 0;
pub const NODE_LIGHT_FALLOFF_LINEAR: NodeLightFalloff = 1;
pub const NODE_LIGHT_FALLOFF_CONSTANT: NodeLightFalloff = 2;

pub type NodeTexCoord = u8;
pub const NODE_TEXCO_NORMAL: NodeTexCoord = 0;
pub const NODE_TEXCO_OBJECT: NodeTexCoord = 1;
pub const NODE_TEXCO_OBJECT_WITH_TRANSFORM: NodeTexCoord = 2;
pub const NODE_TEXCO_CAMERA: NodeTexCoord = 3;
pub const NODE_TEXCO_WINDOW: NodeTexCoord = 4;
pub const NODE_TEXCO_REFLECTION: NodeTexCoord = 5;
pub const NODE_TEXCO_DUPLI_GENERATED: NodeTexCoord = 6;
pub const NODE_TEXCO_DUPLI_UV: NodeTexCoord = 7;
pub const NODE_TEXCO_VOLUME_GENERATED: NodeTexCoord = 8;

pub type NodeMix = u32;
pub const NODE_MIX_BLEND: NodeMix = 0;
pub const NODE_MIX_ADD: NodeMix = 1;
pub const NODE_MIX_MUL: NodeMix = 2;
pub const NODE_MIX_SUB: NodeMix = 3;
pub const NODE_MIX_SCREEN: NodeMix = 4;
pub const NODE_MIX_DIV: NodeMix = 5;
pub const NODE_MIX_DIFF: NodeMix = 6;
pub const NODE_MIX_DARK: NodeMix = 7;
pub const NODE_MIX_LIGHT: NodeMix = 8;
pub const NODE_MIX_OVERLAY: NodeMix = 9;
pub const NODE_MIX_DODGE: NodeMix = 10;
pub const NODE_MIX_BURN: NodeMix = 11;
pub const NODE_MIX_HUE: NodeMix = 12;
pub const NODE_MIX_SAT: NodeMix = 13;
pub const NODE_MIX_VAL: NodeMix = 14;
pub const NODE_MIX_COL: NodeMix = 15;
pub const NODE_MIX_SOFT: NodeMix = 16;
pub const NODE_MIX_LINEAR: NodeMix = 17;
pub const NODE_MIX_EXCLUSION: NodeMix = 18;
/// used for the clamp UI option
pub const NODE_MIX_CLAMP: NodeMix = 19;

pub type NodeMathType = u32;
pub const NODE_MATH_ADD: NodeMathType = 0;
pub const NODE_MATH_SUBTRACT: NodeMathType = 1;
pub const NODE_MATH_MULTIPLY: NodeMathType = 2;
pub const NODE_MATH_DIVIDE: NodeMathType = 3;
pub const NODE_MATH_SINE: NodeMathType = 4;
pub const NODE_MATH_COSINE: NodeMathType = 5;
pub const NODE_MATH_TANGENT: NodeMathType = 6;
pub const NODE_MATH_ARCSINE: NodeMathType = 7;
pub const NODE_MATH_ARCCOSINE: NodeMathType = 8;
pub const NODE_MATH_ARCTANGENT: NodeMathType = 9;
pub const NODE_MATH_POWER: NodeMathType = 10;
pub const NODE_MATH_LOGARITHM: NodeMathType = 11;
pub const NODE_MATH_MINIMUM: NodeMathType = 12;
pub const NODE_MATH_MAXIMUM: NodeMathType = 13;
pub const NODE_MATH_ROUND: NodeMathType = 14;
pub const NODE_MATH_LESS_THAN: NodeMathType = 15;
pub const NODE_MATH_GREATER_THAN: NodeMathType = 16;
pub const NODE_MATH_MODULO: NodeMathType = 17;
pub const NODE_MATH_ABSOLUTE: NodeMathType = 18;
pub const NODE_MATH_ARCTAN2: NodeMathType = 19;
pub const NODE_MATH_FLOOR: NodeMathType = 20;
pub const NODE_MATH_CEIL: NodeMathType = 21;
pub const NODE_MATH_FRACTION: NodeMathType = 22;
pub const NODE_MATH_SQRT: NodeMathType = 23;
pub const NODE_MATH_INV_SQRT: NodeMathType = 24;
pub const NODE_MATH_SIGN: NodeMathType = 25;
pub const NODE_MATH_EXPONENT: NodeMathType = 26;
pub const NODE_MATH_RADIANS: NodeMathType = 27;
pub const NODE_MATH_DEGREES: NodeMathType = 28;
pub const NODE_MATH_SINH: NodeMathType = 29;
pub const NODE_MATH_COSH: NodeMathType = 30;
pub const NODE_MATH_TANH: NodeMathType = 31;
pub const NODE_MATH_TRUNC: NodeMathType = 32;
pub const NODE_MATH_SNAP: NodeMathType = 33;
pub const NODE_MATH_WRAP: NodeMathType = 34;
pub const NODE_MATH_COMPARE: NodeMathType = 35;
pub const NODE_MATH_MULTIPLY_ADD: NodeMathType = 36;
pub const NODE_MATH_PINGPONG: NodeMathType = 37;
pub const NODE_MATH_SMOOTH_MIN: NodeMathType = 38;
pub const NODE_MATH_SMOOTH_MAX: NodeMathType = 39;
pub const NODE_MATH_FLOORED_MODULO: NodeMathType = 40;

pub type NodeBooleanMathType = u32;
pub const NODE_BOOLEAN_MATH_AND: NodeBooleanMathType = 0;
pub const NODE_BOOLEAN_MATH_OR: NodeBooleanMathType = 1;
pub const NODE_BOOLEAN_MATH_NOT: NodeBooleanMathType = 2;
pub const NODE_BOOLEAN_MATH_NAND: NodeBooleanMathType = 3;
pub const NODE_BOOLEAN_MATH_NOR: NodeBooleanMathType = 4;
pub const NODE_BOOLEAN_MATH_XNOR: NodeBooleanMathType = 5;
pub const NODE_BOOLEAN_MATH_XOR: NodeBooleanMathType = 6;
pub const NODE_BOOLEAN_MATH_IMPLY: NodeBooleanMathType = 7;
pub const NODE_BOOLEAN_MATH_NIMPLY: NodeBooleanMathType = 8;

pub type NodeIntegerMathType = u32;
pub const NODE_INTEGER_MATH_ADD: NodeIntegerMathType = 0;
pub const NODE_INTEGER_MATH_SUBTRACT: NodeIntegerMathType = 1;
pub const NODE_INTEGER_MATH_MULTIPLY: NodeIntegerMathType = 2;
pub const NODE_INTEGER_MATH_DIVIDE: NodeIntegerMathType = 3;
pub const NODE_INTEGER_MATH_MULTIPLY_ADD: NodeIntegerMathType = 4;
pub const NODE_INTEGER_MATH_POWER: NodeIntegerMathType = 5;
pub const NODE_INTEGER_MATH_FLOORED_MODULO: NodeIntegerMathType = 6;
pub const NODE_INTEGER_MATH_ABSOLUTE: NodeIntegerMathType = 7;
pub const NODE_INTEGER_MATH_MINIMUM: NodeIntegerMathType = 8;
pub const NODE_INTEGER_MATH_MAXIMUM: NodeIntegerMathType = 9;
pub const NODE_INTEGER_MATH_GCD: NodeIntegerMathType = 10;
pub const NODE_INTEGER_MATH_LCM: NodeIntegerMathType = 11;
pub const NODE_INTEGER_MATH_NEGATE: NodeIntegerMathType = 12;
pub const NODE_INTEGER_MATH_SIGN: NodeIntegerMathType = 13;
pub const NODE_INTEGER_MATH_DIVIDE_FLOOR: NodeIntegerMathType = 14;
pub const NODE_INTEGER_MATH_DIVIDE_CEIL: NodeIntegerMathType = 15;
pub const NODE_INTEGER_MATH_DIVIDE_ROUND: NodeIntegerMathType = 16;
pub const NODE_INTEGER_MATH_MODULO: NodeIntegerMathType = 17;

pub type NodeVectorMathType = u32;
pub const NODE_VECTOR_MATH_ADD: NodeVectorMathType = 0;
pub const NODE_VECTOR_MATH_SUBTRACT: NodeVectorMathType = 1;
pub const NODE_VECTOR_MATH_MULTIPLY: NodeVectorMathType = 2;
pub const NODE_VECTOR_MATH_DIVIDE: NodeVectorMathType = 3;
pub const NODE_VECTOR_MATH_CROSS_PRODUCT: NodeVectorMathType = 4;
pub const NODE_VECTOR_MATH_PROJECT: NodeVectorMathType = 5;
pub const NODE_VECTOR_MATH_REFLECT: NodeVectorMathType = 6;
pub const NODE_VECTOR_MATH_DOT_PRODUCT: NodeVectorMathType = 7;
pub const NODE_VECTOR_MATH_DISTANCE: NodeVectorMathType = 8;
pub const NODE_VECTOR_MATH_LENGTH: NodeVectorMathType = 9;
pub const NODE_VECTOR_MATH_SCALE: NodeVectorMathType = 10;
pub const NODE_VECTOR_MATH_NORMALIZE: NodeVectorMathType = 11;
pub const NODE_VECTOR_MATH_SNAP: NodeVectorMathType = 12;
pub const NODE_VECTOR_MATH_FLOOR: NodeVectorMathType = 13;
pub const NODE_VECTOR_MATH_CEIL: NodeVectorMathType = 14;
pub const NODE_VECTOR_MATH_MODULO: NodeVectorMathType = 15;
pub const NODE_VECTOR_MATH_FRACTION: NodeVectorMathType = 16;
pub const NODE_VECTOR_MATH_ABSOLUTE: NodeVectorMathType = 17;
pub const NODE_VECTOR_MATH_MINIMUM: NodeVectorMathType = 18;
pub const NODE_VECTOR_MATH_MAXIMUM: NodeVectorMathType = 19;
pub const NODE_VECTOR_MATH_WRAP: NodeVectorMathType = 20;
pub const NODE_VECTOR_MATH_SINE: NodeVectorMathType = 21;
pub const NODE_VECTOR_MATH_COSINE: NodeVectorMathType = 22;
pub const NODE_VECTOR_MATH_TANGENT: NodeVectorMathType = 23;
pub const NODE_VECTOR_MATH_REFRACT: NodeVectorMathType = 24;
pub const NODE_VECTOR_MATH_FACEFORWARD: NodeVectorMathType = 25;
pub const NODE_VECTOR_MATH_MULTIPLY_ADD: NodeVectorMathType = 26;
pub const NODE_VECTOR_MATH_POWER: NodeVectorMathType = 27;
pub const NODE_VECTOR_MATH_SIGN: NodeVectorMathType = 28;
pub const NODE_VECTOR_MATH_ROUND: NodeVectorMathType = 29;
/// Coefficients for interior volume, internal use only.
pub const NODE_VECTOR_MATH_INTERIOR_VOLUME_SCATTER: NodeVectorMathType = 30;
pub const NODE_VECTOR_MATH_INTERIOR_VOLUME_ABSORPTION: NodeVectorMathType = 31;

pub type NodeClampType = u32;
pub const NODE_CLAMP_MINMAX: NodeClampType = 0;
pub const NODE_CLAMP_RANGE: NodeClampType = 1;

pub type NodeMapRangeType = u32;
pub const NODE_MAP_RANGE_LINEAR: NodeMapRangeType = 0;
pub const NODE_MAP_RANGE_STEPPED: NodeMapRangeType = 1;
pub const NODE_MAP_RANGE_SMOOTHSTEP: NodeMapRangeType = 2;
pub const NODE_MAP_RANGE_SMOOTHERSTEP: NodeMapRangeType = 3;

pub type NodeMappingType = u32;
pub const NODE_MAPPING_TYPE_POINT: NodeMappingType = 0;
pub const NODE_MAPPING_TYPE_TEXTURE: NodeMappingType = 1;
pub const NODE_MAPPING_TYPE_VECTOR: NodeMappingType = 2;
pub const NODE_MAPPING_TYPE_NORMAL: NodeMappingType = 3;

pub type NodeVectorRotateType = u32;
pub const NODE_VECTOR_ROTATE_TYPE_AXIS: NodeVectorRotateType = 0;
pub const NODE_VECTOR_ROTATE_TYPE_AXIS_X: NodeVectorRotateType = 1;
pub const NODE_VECTOR_ROTATE_TYPE_AXIS_Y: NodeVectorRotateType = 2;
pub const NODE_VECTOR_ROTATE_TYPE_AXIS_Z: NodeVectorRotateType = 3;
pub const NODE_VECTOR_ROTATE_TYPE_EULER_XYZ: NodeVectorRotateType = 4;

pub type NodeVectorTransformType = u32;
pub const NODE_VECTOR_TRANSFORM_TYPE_VECTOR: NodeVectorTransformType = 0;
pub const NODE_VECTOR_TRANSFORM_TYPE_POINT: NodeVectorTransformType = 1;
pub const NODE_VECTOR_TRANSFORM_TYPE_NORMAL: NodeVectorTransformType = 2;

pub type NodeVectorTransformConvertSpace = u32;
pub const NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD: NodeVectorTransformConvertSpace = 0;
pub const NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT: NodeVectorTransformConvertSpace = 1;
pub const NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA: NodeVectorTransformConvertSpace = 2;

pub type NodeConvert = u32;
pub const NODE_CONVERT_FV: NodeConvert = 0;
pub const NODE_CONVERT_FI: NodeConvert = 1;
pub const NODE_CONVERT_CF: NodeConvert = 2;
pub const NODE_CONVERT_CI: NodeConvert = 3;
pub const NODE_CONVERT_VF: NodeConvert = 4;
pub const NODE_CONVERT_VI: NodeConvert = 5;
pub const NODE_CONVERT_IF: NodeConvert = 6;
pub const NODE_CONVERT_IV: NodeConvert = 7;
pub const NODE_CONVERT_NONE: NodeConvert = 8;

pub type NodeNoiseType = u32;
pub const NODE_NOISE_MULTIFRACTAL: NodeNoiseType = 0;
pub const NODE_NOISE_FBM: NodeNoiseType = 1;
pub const NODE_NOISE_HYBRID_MULTIFRACTAL: NodeNoiseType = 2;
pub const NODE_NOISE_RIDGED_MULTIFRACTAL: NodeNoiseType = 3;
pub const NODE_NOISE_HETERO_TERRAIN: NodeNoiseType = 4;

pub type NodeGaborType = u32;
pub const NODE_GABOR_TYPE_2D: NodeGaborType = 0;
pub const NODE_GABOR_TYPE_3D: NodeGaborType = 1;

pub type NodeWaveType = u32;
pub const NODE_WAVE_BANDS: NodeWaveType = 0;
pub const NODE_WAVE_RINGS: NodeWaveType = 1;

pub type NodeWaveBandsDirection = u32;
pub const NODE_WAVE_BANDS_DIRECTION_X: NodeWaveBandsDirection = 0;
pub const NODE_WAVE_BANDS_DIRECTION_Y: NodeWaveBandsDirection = 1;
pub const NODE_WAVE_BANDS_DIRECTION_Z: NodeWaveBandsDirection = 2;
pub const NODE_WAVE_BANDS_DIRECTION_DIAGONAL: NodeWaveBandsDirection = 3;

pub type NodeWaveRingsDirection = u32;
pub const NODE_WAVE_RINGS_DIRECTION_X: NodeWaveRingsDirection = 0;
pub const NODE_WAVE_RINGS_DIRECTION_Y: NodeWaveRingsDirection = 1;
pub const NODE_WAVE_RINGS_DIRECTION_Z: NodeWaveRingsDirection = 2;
pub const NODE_WAVE_RINGS_DIRECTION_SPHERICAL: NodeWaveRingsDirection = 3;

pub type NodeWaveProfile = u32;
pub const NODE_WAVE_PROFILE_SIN: NodeWaveProfile = 0;
pub const NODE_WAVE_PROFILE_SAW: NodeWaveProfile = 1;
pub const NODE_WAVE_PROFILE_TRI: NodeWaveProfile = 2;

pub type NodeSkyType = u32;
pub const NODE_SKY_PREETHAM: NodeSkyType = 0;
pub const NODE_SKY_HOSEK: NodeSkyType = 1;
pub const NODE_SKY_SINGLE_SCATTERING: NodeSkyType = 2;
pub const NODE_SKY_MULTIPLE_SCATTERING: NodeSkyType = 3;

pub type NodeGradientType = u32;
pub const NODE_BLEND_LINEAR: NodeGradientType = 0;
pub const NODE_BLEND_QUADRATIC: NodeGradientType = 1;
pub const NODE_BLEND_EASING: NodeGradientType = 2;
pub const NODE_BLEND_DIAGONAL: NodeGradientType = 3;
pub const NODE_BLEND_RADIAL: NodeGradientType = 4;
pub const NODE_BLEND_QUADRATIC_SPHERE: NodeGradientType = 5;
pub const NODE_BLEND_SPHERICAL: NodeGradientType = 6;

pub type NodeVoronoiDistanceMetric = u32;
pub const NODE_VORONOI_EUCLIDEAN: NodeVoronoiDistanceMetric = 0;
pub const NODE_VORONOI_MANHATTAN: NodeVoronoiDistanceMetric = 1;
pub const NODE_VORONOI_CHEBYCHEV: NodeVoronoiDistanceMetric = 2;
pub const NODE_VORONOI_MINKOWSKI: NodeVoronoiDistanceMetric = 3;

pub type NodeVoronoiFeature = u32;
pub const NODE_VORONOI_F1: NodeVoronoiFeature = 0;
pub const NODE_VORONOI_F2: NodeVoronoiFeature = 1;
pub const NODE_VORONOI_SMOOTH_F1: NodeVoronoiFeature = 2;
pub const NODE_VORONOI_DISTANCE_TO_EDGE: NodeVoronoiFeature = 3;
pub const NODE_VORONOI_N_SPHERE_RADIUS: NodeVoronoiFeature = 4;

pub type NodeBlendWeightType = u32;
pub const NODE_LAYER_WEIGHT_FRESNEL: NodeBlendWeightType = 0;
pub const NODE_LAYER_WEIGHT_FACING: NodeBlendWeightType = 1;

pub type NodeTangentDirectionType = u32;
pub const NODE_TANGENT_RADIAL: NodeTangentDirectionType = 0;
pub const NODE_TANGENT_UVMAP: NodeTangentDirectionType = 1;

pub type NodeTangentAxis = u32;
pub const NODE_TANGENT_AXIS_X: NodeTangentAxis = 0;
pub const NODE_TANGENT_AXIS_Y: NodeTangentAxis = 1;
pub const NODE_TANGENT_AXIS_Z: NodeTangentAxis = 2;

pub type NodeNormalMapSpace = u32;
pub const NODE_NORMAL_MAP_TANGENT: NodeNormalMapSpace = 0;
pub const NODE_NORMAL_MAP_OBJECT: NodeNormalMapSpace = 1;
pub const NODE_NORMAL_MAP_WORLD: NodeNormalMapSpace = 2;
pub const NODE_NORMAL_MAP_BLENDER_OBJECT: NodeNormalMapSpace = 3;
pub const NODE_NORMAL_MAP_BLENDER_WORLD: NodeNormalMapSpace = 4;

pub type NodeNormalMapConvention = i32;
pub const NODE_NORMAL_MAP_CONVENTION_OPENGL: NodeNormalMapConvention = 0;
pub const NODE_NORMAL_MAP_CONVENTION_DIRECTX: NodeNormalMapConvention = 1;

pub type NodeNormalMapBase = i32;
pub const NODE_NORMAL_MAP_BASE_ORIGINAL: NodeNormalMapBase = 0;
pub const NODE_NORMAL_MAP_BASE_DISPLACED: NodeNormalMapBase = 1;

/// Flags for SVM node encoding, packing space/convention/base into one byte.
pub type NodeNormalMapFlags = i32;
pub const NODE_NORMAL_MAP_FLAG_SPACE_MASK: NodeNormalMapFlags = 0x7;
pub const NODE_NORMAL_MAP_FLAG_DIRECTX: NodeNormalMapFlags = 1 << 3;
pub const NODE_NORMAL_MAP_FLAG_ORIGINAL: NodeNormalMapFlags = 1 << 4;

pub type NodeImageProjection = u32;
pub const NODE_IMAGE_PROJ_FLAT: NodeImageProjection = 0;
pub const NODE_IMAGE_PROJ_BOX: NodeImageProjection = 1;
pub const NODE_IMAGE_PROJ_SPHERE: NodeImageProjection = 2;
pub const NODE_IMAGE_PROJ_TUBE: NodeImageProjection = 3;

pub type NodeImageFlags = i32;
pub const NODE_IMAGE_COMPRESS_AS_SRGB: NodeImageFlags = 1;
pub const NODE_IMAGE_ALPHA_UNASSOCIATE: NodeImageFlags = 2;

pub type NodeEnvironmentProjection = u32;
pub const NODE_ENVIRONMENT_EQUIRECTANGULAR: NodeEnvironmentProjection = 0;
pub const NODE_ENVIRONMENT_MIRROR_BALL: NodeEnvironmentProjection = 1;

pub type NodeBumpOffset = u8;
pub const NODE_BUMP_OFFSET_CENTER: NodeBumpOffset = 0;
pub const NODE_BUMP_OFFSET_DX: NodeBumpOffset = 1;
pub const NODE_BUMP_OFFSET_DY: NodeBumpOffset = 2;

pub type NodeAO = i32;
pub const NODE_AO_ONLY_LOCAL: NodeAO = 1 << 0;
pub const NODE_AO_INSIDE: NodeAO = 1 << 1;
pub const NODE_AO_GLOBAL_RADIUS: NodeAO = 1 << 2;

pub type ShaderType = i32;
pub const SHADER_TYPE_SURFACE: ShaderType = 0;
pub const SHADER_TYPE_VOLUME: ShaderType = 1;
pub const SHADER_TYPE_DISPLACEMENT: ShaderType = 2;
pub const SHADER_TYPE_BUMP: ShaderType = 3;

pub type NodePrincipledHairModel = u32;
pub const NODE_PRINCIPLED_HAIR_CHIANG: NodePrincipledHairModel = 0;
pub const NODE_PRINCIPLED_HAIR_HUANG: NodePrincipledHairModel = 1;
pub const NODE_PRINCIPLED_HAIR_MODEL_NUM: NodePrincipledHairModel = 2;

pub type NodePrincipledHairParametrization = u32;
pub const NODE_PRINCIPLED_HAIR_REFLECTANCE: NodePrincipledHairParametrization = 0;
pub const NODE_PRINCIPLED_HAIR_PIGMENT_CONCENTRATION: NodePrincipledHairParametrization = 1;
pub const NODE_PRINCIPLED_HAIR_DIRECT_ABSORPTION: NodePrincipledHairParametrization = 2;
pub const NODE_PRINCIPLED_HAIR_PARAMETRIZATION_NUM: NodePrincipledHairParametrization = 3;

pub type NodeCombSepColorType = u32;
pub const NODE_COMBSEP_COLOR_RGB: NodeCombSepColorType = 0;
pub const NODE_COMBSEP_COLOR_HSV: NodeCombSepColorType = 1;
pub const NODE_COMBSEP_COLOR_HSL: NodeCombSepColorType = 2;

/// Closure
pub type ClosureType = u32;
/// Special type, flags generic node as a non-BSDF.
pub const CLOSURE_NONE_ID: ClosureType = 0;
pub const CLOSURE_BSDF_ID: ClosureType = 1;
/// Diffuse
pub const CLOSURE_BSDF_DIFFUSE_ID: ClosureType = 2;
pub const CLOSURE_BSDF_OREN_NAYAR_ID: ClosureType = 3;
pub const CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID: ClosureType = 4;
pub const CLOSURE_BSDF_BURLEY_ID: ClosureType = 5;
pub const CLOSURE_BSDF_DIFFUSE_RAMP_ID: ClosureType = 6;
pub const CLOSURE_BSDF_SHEEN_ID: ClosureType = 7;
pub const CLOSURE_BSDF_DIFFUSE_TOON_ID: ClosureType = 8;
pub const CLOSURE_BSDF_TRANSLUCENT_ID: ClosureType = 9;
/// Glossy
/// virtual closure
pub const CLOSURE_BSDF_PHYSICAL_CONDUCTOR: ClosureType = 10;
/// virtual closure
pub const CLOSURE_BSDF_F82_CONDUCTOR: ClosureType = 11;
pub const CLOSURE_BSDF_MICROFACET_GGX_ID: ClosureType = 12;
pub const CLOSURE_BSDF_MICROFACET_BECKMANN_ID: ClosureType = 13;
/// virtual closure
pub const CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID: ClosureType = 14;
pub const CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID: ClosureType = 15;
pub const CLOSURE_BSDF_ASHIKHMIN_VELVET_ID: ClosureType = 16;
pub const CLOSURE_BSDF_PHONG_RAMP_ID: ClosureType = 17;
pub const CLOSURE_BSDF_GLOSSY_TOON_ID: ClosureType = 18;
pub const CLOSURE_BSDF_HAIR_REFLECTION_ID: ClosureType = 19;
/// Transmission
pub const CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID: ClosureType = 20;
pub const CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID: ClosureType = 21;
pub const CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID: ClosureType = 22;
pub const CLOSURE_BSDF_HAIR_TRANSMISSION_ID: ClosureType = 23;
/// Glass
/// virtual closure
pub const CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID: ClosureType = 24;
/// virtual closure
pub const CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID: ClosureType = 25;
/// virtual closure
pub const CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID: ClosureType = 26;
pub const CLOSURE_BSDF_HAIR_CHIANG_ID: ClosureType = 27;
pub const CLOSURE_BSDF_HAIR_HUANG_ID: ClosureType = 28;
/// Special cases
pub const CLOSURE_BSDF_RAY_PORTAL_ID: ClosureType = 29;
pub const CLOSURE_BSDF_TRANSPARENT_ID: ClosureType = 30;
/// BSSRDF
pub const CLOSURE_BSSRDF_BURLEY_ID: ClosureType = 31;
pub const CLOSURE_BSSRDF_RANDOM_WALK_ID: ClosureType = 32;
pub const CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID: ClosureType = 33;
pub const CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID: ClosureType = 34;
/// Other
pub const CLOSURE_HOLDOUT_ID: ClosureType = 35;
/// Volume
pub const CLOSURE_VOLUME_ID: ClosureType = 36;
pub const CLOSURE_VOLUME_ABSORPTION_ID: ClosureType = 37;
pub const CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID: ClosureType = 38;
/// virtual closure
pub const CLOSURE_VOLUME_MIE_ID: ClosureType = 39;
pub const CLOSURE_VOLUME_FOURNIER_FORAND_ID: ClosureType = 40;
pub const CLOSURE_VOLUME_RAYLEIGH_ID: ClosureType = 41;
pub const CLOSURE_VOLUME_DRAINE_ID: ClosureType = 42;
pub const CLOSURE_BSDF_PRINCIPLED_ID: ClosureType = 43;
pub const CLOSURE_BSDF_OPEN_PBR_ID: ClosureType = 44;
pub const NBUILTIN_CLOSURES: ClosureType = 45;

/* watch this, being lazy with memory usage */

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF(type_: ClosureType) -> bool {
    type_ != CLOSURE_NONE_ID && type_ <= CLOSURE_BSDF_TRANSPARENT_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_DIFFUSE(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_BSDF_DIFFUSE_ID && type_ <= CLOSURE_BSDF_TRANSLUCENT_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_GLOSSY(type_: ClosureType) -> bool {
    ((type_ >= CLOSURE_BSDF_MICROFACET_GGX_ID && type_ <= CLOSURE_BSDF_HAIR_REFLECTION_ID)
        || (type_ == CLOSURE_BSDF_HAIR_CHIANG_ID)
        || (type_ == CLOSURE_BSDF_HAIR_HUANG_ID))
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_TRANSMISSION(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID && type_ <= CLOSURE_BSDF_HAIR_TRANSMISSION_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_SINGULAR(type_: ClosureType) -> bool {
    (type_ == CLOSURE_BSDF_TRANSPARENT_ID || type_ == CLOSURE_BSDF_RAY_PORTAL_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_TRANSPARENT(type_: ClosureType) -> bool {
    type_ == CLOSURE_BSDF_TRANSPARENT_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_MULTISCATTER(type_: ClosureType) -> bool {
    (type_ == CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID || type_ == CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_MICROFACET(type_: ClosureType) -> bool {
    ((type_ >= CLOSURE_BSDF_MICROFACET_GGX_ID && type_ <= CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID)
        || (type_ >= CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
            && type_ <= CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID)
        || (type_ >= CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID && type_ <= CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID))
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSDF_OR_BSSRDF(type_: ClosureType) -> bool {
    (type_ != CLOSURE_NONE_ID && type_ <= CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_BSSRDF(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_BSSRDF_BURLEY_ID && type_ <= CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_VOLUME(type_: ClosureType) -> bool {
    type_ >= CLOSURE_VOLUME_ID && type_ <= CLOSURE_VOLUME_DRAINE_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_VOLUME_SCATTER(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID && type_ <= CLOSURE_VOLUME_DRAINE_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_VOLUME_ABSORPTION(type_: ClosureType) -> bool {
    type_ == CLOSURE_VOLUME_ABSORPTION_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_HOLDOUT(type_: ClosureType) -> bool {
    type_ == CLOSURE_HOLDOUT_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_PHASE(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID && type_ <= CLOSURE_VOLUME_DRAINE_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_REFRACTION(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID && type_ <= CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_GLASS(type_: ClosureType) -> bool {
    (type_ >= CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID && type_ <= CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID)
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_PRINCIPLED(type_: ClosureType) -> bool {
    type_ == CLOSURE_BSDF_PRINCIPLED_ID
}

#[inline(always)]
#[allow(unused_parens)]
pub const fn CLOSURE_IS_RAY_PORTAL(type_: ClosureType) -> bool {
    type_ == CLOSURE_BSDF_RAY_PORTAL_ID
}
