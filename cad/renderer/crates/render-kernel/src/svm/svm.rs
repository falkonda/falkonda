/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/svm.h`.

use render_math::*;

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::kernel_data_fetch;
use crate::pod::cast_ref;
use crate::svm::ao::*;
use crate::svm::aov::*;
use crate::svm::attribute::*;
use crate::svm::bevel::*;
use crate::svm::blackbody::*;
use crate::svm::boolean_math::*;
use crate::svm::brick::*;
use crate::svm::brightness::*;
use crate::svm::bump::*;
use crate::svm::camera::*;
use crate::svm::checker::*;
use crate::svm::clamp::*;
use crate::svm::closure::*;
use crate::svm::convert::*;
use crate::svm::displace::*;
use crate::svm::fresnel::*;
use crate::svm::gabor::*;
use crate::svm::gamma::*;
use crate::svm::geometry::*;
use crate::svm::gradient::*;
use crate::svm::hsv::*;
use crate::svm::ies::*;
use crate::svm::image::*;
use crate::svm::integer_math::*;
use crate::svm::invert::*;
use crate::svm::light_path::*;
use crate::svm::magic::*;
use crate::svm::map_range::*;
use crate::svm::mapping::*;
use crate::svm::math::*;
use crate::svm::mix::*;
use crate::svm::node_types::*;
use crate::svm::noisetex::*;
use crate::svm::normal::*;
use crate::svm::radial_tiling::*;
use crate::svm::ramp::*;
use crate::svm::raycast::*;
use crate::svm::scene_time::*;
use crate::svm::sepcomb_color::*;
use crate::svm::sepcomb_vector::*;
use crate::svm::sky::*;
use crate::svm::tex_coord::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::svm::value::*;
use crate::svm::vector_rotate::*;
use crate::svm::vector_transform::*;
use crate::svm::voronoi::*;
use crate::svm::wave::*;
use crate::svm::wavelength::*;
use crate::svm::white_noise::*;
use crate::svm::wireframe::*;
use crate::types::*;

/* Shader Virtual Machine
 *
 * A shader is a list of nodes to be executed. These are simply read one after
 * the other and executed, using an node counter. Each node and its associated
 * data is encoded as one or more uint4's in a 1D texture. If the data is larger
 * than an uint4, the node can increase the node counter to compensate for this.
 * Floats are encoded as int and then converted to float again.
 *
 * Nodes write their output into a stack. All stack data in the stack is
 * floats, since it's all factors, colors and vectors. The stack will be stored
 * in local memory on the GPU, as it would take too many register and indexes in
 * ways not known at compile time. This seems the only solution even though it
 * may be slow, with two positive factors. If the same shader is being executed,
 * memory access will be coalesced and cached.
 *
 * The result of shader execution will be a single closure. This means the
 * closure type, associated label, data and weight. Sampling from multiple
 * closures is supported through the mix closure node, the logic for that is
 * mostly taken care of in the SVM compiler.
 */

/// Main Interpreter Loop: runs shader `sd.shader` for `TYPE` (surface, volume, displacement). `NODE_FEATURE_MASK` are the
/// `KERNEL_FEATURE_NODE_*` bits that can occur; everything else is left out while compiling (`node_feature`).
pub fn svm_eval_nodes<const NODE_FEATURE_MASK: u64, const TYPE: ShaderType, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &mut ShaderData,
    render_buffer: &mut [f32],
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    let stack = &mut SVMStack::new();
    let mut closure_weight = zero_spectrum();
    let mut offset = (sd.shader & SHADER_MASK) * (1 + (size_of::<SVMNodeShaderJump>() / size_of::<u32>()) as i32);

    /// The struct of the node that is run now.
    macro_rules! node {
        () => {
            svm_node_get(kg, &mut offset)
        };
    }
    /// `IF_KERNEL_NODES_FEATURE`
    macro_rules! feature {
        ($feature:ident) => {
            node_feature(NODE_FEATURE_MASK, $feature)
        };
    }
    /// A node with derivatives: they do not exist in volumes. The struct is read in every case, so that `offset` goes on
    /// to the next node.
    macro_rules! derivative {
        ($node:ident => $run:expr) => {{
            let $node = node!();
            if !feature!(KERNEL_FEATURE_NODE_VOLUME) {
                $run;
            }
        }};
    }

    /// A node that the program for graphics cards leaves out.
    macro_rules! large {
        ($node:ident => $run:expr) => {{
            const { assert!(svm_not_on_card($node)) };
            if cfg!(target_arch = "nvptx64") {
                panic!();
            } else {
                $run
            }
        }};
    }

    loop {
        let node_type = kernel_data_fetch!(kg, svm_nodes, offset);
        offset += 1;

        /* NOTE: Every case must always read its full node struct regardless of enabled features,
         * so that the offset advances past the SVM node data. */
        match node_type {
            NODE_END => return,
            NODE_SHADER_JUMP => {
                let jump: &SVMNodeShaderJump = node!();
                if TYPE == SHADER_TYPE_SURFACE {
                    offset = jump.offset_surface;
                } else if TYPE == SHADER_TYPE_VOLUME {
                    offset = jump.offset_volume;
                } else if TYPE == SHADER_TYPE_DISPLACEMENT {
                    offset = jump.offset_displacement;
                } else {
                    return;
                }
            }
            NODE_CLOSURE_BSDF => {
                let bsdf_node: &SVMNodeClosureBsdf = node!();
                offset = svm_node_closure_bsdf::<NODE_FEATURE_MASK, TYPE>(
                    kg,
                    sd,
                    stack,
                    closure_weight,
                    bsdf_node,
                    path_visibility,
                    path_flag,
                    offset,
                );
            }
            NODE_CLOSURE_EMISSION => {
                let bsdf_node: &SVMNodeClosureEmission = node!();
                if feature!(KERNEL_FEATURE_NODE_EMISSION) {
                    svm_node_closure_emission(kg, sd, stack, closure_weight, bsdf_node, path_visibility, path_flag);
                }
            }
            NODE_CLOSURE_BACKGROUND => {
                let node: &SVMNodeClosureBackground = node!();
                if feature!(KERNEL_FEATURE_NODE_EMISSION) {
                    svm_node_closure_background(sd, stack, closure_weight, node);
                }
            }
            NODE_CLOSURE_SET_WEIGHT => svm_node_closure_set_weight(&mut closure_weight, node!()),
            NODE_CLOSURE_WEIGHT => svm_node_closure_weight(stack, &mut closure_weight, node!()),
            NODE_EMISSION_WEIGHT => {
                let node: &SVMNodeEmissionWeight = node!();
                if feature!(KERNEL_FEATURE_NODE_EMISSION) {
                    svm_node_emission_weight(stack, &mut closure_weight, node);
                }
            }
            NODE_MIX_CLOSURE => svm_node_mix_closure(stack, node!()),
            NODE_JUMP_IF_ZERO => {
                let jump: &SVMNodeJumpIfZero = node!();
                if stack_load_float(stack, jump.stack_offset) <= 0.0 {
                    offset += jump.jump_offset;
                }
            }
            NODE_JUMP_IF_ONE => {
                let jump: &SVMNodeJumpIfOne = node!();
                if stack_load_float(stack, jump.stack_offset) >= 1.0 {
                    offset += jump.jump_offset;
                }
            }
            NODE_GEOMETRY => svm_node_geometry::<Float3>(kg, sd, stack, node!()),
            NODE_GEOMETRY_DERIVATIVE => {
                derivative!(node => svm_node_geometry::<Dual3>(kg, sd, stack, node))
            }
            NODE_CONVERT => svm_node_convert::<Float3>(kg, stack, node!()),
            NODE_CONVERT_DERIVATIVE => {
                derivative!(node => svm_node_convert::<Dual3>(kg, stack, node))
            }
            NODE_TEX_COORD => {
                let node: &SVMNodeTexCoord = node!();
                offset = svm_node_tex_coord(kg, sd, path_visibility, stack, node, offset);
            }
            NODE_TEX_COORD_DERIVATIVE => {
                let node: &SVMNodeTexCoord = node!();
                if !feature!(KERNEL_FEATURE_NODE_VOLUME) {
                    offset = svm_node_tex_coord_derivative(kg, sd, path_visibility, stack, node, offset);
                } else {
                    offset = svm_node_tex_coord_skip(node, offset);
                }
            }
            NODE_VALUE_F => svm_node_value_f::<f32>(stack, node!()),
            NODE_VALUE_F_DERIVATIVE => derivative!(node => svm_node_value_f::<Dual1>(stack, node)),
            NODE_VALUE_V => svm_node_value_v::<Float3>(stack, node!()),
            NODE_VALUE_V_DERIVATIVE => derivative!(node => svm_node_value_v::<Dual3>(stack, node)),
            NODE_ATTR => {
                let node: &SVMNodeAttr = node!();
                if feature!(KERNEL_FEATURE_NODE_VOLUME) {
                    svm_node_attr_volume(kg, sd, stack, node);
                } else {
                    svm_node_attr_surface(kg, sd, stack, node);
                }
            }
            NODE_ATTR_DERIVATIVE => {
                derivative!(node => svm_node_attr_derivative(kg, sd, stack, node))
            }
            NODE_SET_DISPLACEMENT => svm_node_set_displacement::<NODE_FEATURE_MASK>(sd, stack, node!()),
            NODE_DISPLACEMENT => svm_node_displacement::<NODE_FEATURE_MASK>(kg, sd, stack, node!()),
            NODE_VECTOR_DISPLACEMENT => large!(NODE_VECTOR_DISPLACEMENT => svm_node_vector_displacement::<NODE_FEATURE_MASK>(kg, sd, stack, node!())),
            NODE_TEX_IMAGE => svm_node_tex_image::<Float3>(kg, sd, stack, node!()),
            NODE_TEX_IMAGE_DERIVATIVE => {
                derivative!(node => svm_node_tex_image::<Dual3>(kg, sd, stack, node))
            }
            NODE_TEX_IMAGE_BOX => svm_node_tex_image_box::<Float3>(kg, sd, stack, node!()),
            NODE_TEX_IMAGE_BOX_DERIVATIVE => {
                derivative!(node => svm_node_tex_image_box::<Dual3>(kg, sd, stack, node))
            }
            NODE_TEX_NOISE => svm_node_tex_noise(stack, node!()),
            NODE_SET_BUMP => svm_node_set_bump::<NODE_FEATURE_MASK>(kg, sd, stack, node!()),
            NODE_CLOSURE_SET_NORMAL => {
                let node: &SVMNodeClosureSetNormal = node!();
                if feature!(KERNEL_FEATURE_NODE_BUMP) {
                    svm_node_set_normal(sd, stack, node);
                }
            }
            NODE_ENTER_BUMP_EVAL => {
                let node: &SVMNodeEnterBumpEval = node!();
                if feature!(KERNEL_FEATURE_NODE_BUMP_STATE) {
                    svm_node_enter_bump_eval(kg, sd, stack, node);
                }
            }
            NODE_LEAVE_BUMP_EVAL => {
                let node: &SVMNodeLeaveBumpEval = node!();
                if feature!(KERNEL_FEATURE_NODE_BUMP_STATE) {
                    svm_node_leave_bump_eval(sd, stack, node);
                }
            }
            NODE_HSV => svm_node_hsv(stack, node!()),
            NODE_CLOSURE_HOLDOUT => {
                let node: &SVMNodeClosureHoldout = node!();
                if NODE_FEATURE_MASK != KERNEL_FEATURE_NODE_MASK_SURFACE_BACKGROUND {
                    svm_node_closure_holdout(sd, stack, closure_weight, node);
                }
            }
            NODE_FRESNEL => svm_node_fresnel(sd, stack, node!()),
            NODE_LAYER_WEIGHT => svm_node_layer_weight(sd, stack, node!()),
            NODE_CLOSURE_VOLUME => large!(NODE_CLOSURE_VOLUME => {
                let node: &SVMNodeClosureVolume = node!();
                if feature!(KERNEL_FEATURE_NODE_VOLUME) {
                    svm_node_closure_volume::<TYPE>(kg, sd, stack, closure_weight, node);
                }
            }),
            NODE_VOLUME_COEFFICIENTS => large!(NODE_VOLUME_COEFFICIENTS => {
                let node: &SVMNodeVolumeCoefficients = node!();
                if feature!(KERNEL_FEATURE_NODE_VOLUME) {
                    svm_node_volume_coefficients::<TYPE>(
                        kg,
                        sd,
                        stack,
                        closure_weight,
                        node,
                        path_visibility,
                        path_flag,
                    );
                }
            }),
            NODE_PRINCIPLED_VOLUME => large!(NODE_PRINCIPLED_VOLUME => {
                let node: &SVMNodePrincipledVolume = node!();
                if feature!(KERNEL_FEATURE_NODE_VOLUME) {
                    svm_node_principled_volume::<TYPE>(
                        kg,
                        sd,
                        stack,
                        closure_weight,
                        node,
                        path_visibility,
                        path_flag,
                    );
                }
            }),
            NODE_MATH => svm_node_math(stack, node!()),
            NODE_BOOLEAN_MATH => svm_node_boolean_math(stack, node!()),
            NODE_INTEGER_MATH => svm_node_integer_math(stack, node!()),
            NODE_VECTOR_MATH => svm_node_vector_math::<Float3>(stack, node!()),
            NODE_VECTOR_MATH_DERIVATIVE => {
                derivative!(node => svm_node_vector_math::<Dual3>(stack, node))
            }
            NODE_RGB_RAMP => {
                let node: &SVMNodeRGBRamp = node!();
                offset = svm_node_rgb_ramp(kg, stack, node, offset);
            }
            NODE_GAMMA => svm_node_gamma(stack, node!()),
            NODE_BRIGHTCONTRAST => svm_node_brightness(stack, node!()),
            NODE_LIGHT_PATH => {
                svm_node_light_path::<NODE_FEATURE_MASK, State>(
                    kg,
                    state,
                    sd,
                    stack,
                    node!(),
                    path_visibility,
                    path_flag,
                );
            }
            NODE_OBJECT_INFO => svm_node_object_info(kg, sd, stack, node!()),
            NODE_PARTICLE_INFO => large!(NODE_PARTICLE_INFO => svm_node_particle_info(kg, sd, stack, node!())),
            NODE_HAIR_INFO => large!(NODE_HAIR_INFO => svm_node_hair_info(sd, stack, node!())),
            NODE_POINT_INFO => large!(NODE_POINT_INFO => svm_node_point_info(sd, stack, node!())),
            NODE_TEXTURE_MAPPING => svm_node_texture_mapping::<Float3>(stack, node!()),
            NODE_TEXTURE_MAPPING_DERIVATIVE => {
                derivative!(node => svm_node_texture_mapping::<Dual3>(stack, node))
            }
            NODE_MAPPING => svm_node_mapping::<Float3>(stack, node!()),
            NODE_MAPPING_DERIVATIVE => derivative!(node => svm_node_mapping::<Dual3>(stack, node)),
            NODE_MIN_MAX => svm_node_min_max(stack, node!()),
            NODE_CAMERA => svm_node_camera(kg, sd, stack, node!()),
            NODE_TEX_ENVIRONMENT => svm_node_tex_environment::<Float3>(kg, sd, stack, node!()),
            NODE_TEX_ENVIRONMENT_DERIVATIVE => {
                derivative!(node => svm_node_tex_environment::<Dual3>(kg, sd, stack, node))
            }
            NODE_TEX_SKY => {
                let node: &SVMNodeTexSky = node!();
                offset = svm_node_tex_sky(kg, sd, path_flag, stack, node, offset);
            }
            NODE_TEX_GRADIENT => svm_node_tex_gradient(stack, node!()),
            NODE_TEX_VORONOI => large!(NODE_TEX_VORONOI => svm_node_tex_voronoi::<NODE_FEATURE_MASK>(stack, node!())),
            NODE_TEX_GABOR => large!(NODE_TEX_GABOR => svm_node_tex_gabor(stack, node!())),
            NODE_TEX_WAVE => large!(NODE_TEX_WAVE => svm_node_tex_wave(stack, node!())),
            NODE_TEX_MAGIC => large!(NODE_TEX_MAGIC => svm_node_tex_magic(stack, node!())),
            NODE_TEX_CHECKER => svm_node_tex_checker(stack, node!()),
            NODE_TEX_BRICK => large!(NODE_TEX_BRICK => svm_node_tex_brick(stack, node!())),
            NODE_TEX_WHITE_NOISE => large!(NODE_TEX_WHITE_NOISE => svm_node_tex_white_noise(stack, node!())),
            NODE_NORMAL => svm_node_normal(stack, node!()),
            NODE_LIGHT_FALLOFF => svm_node_light_falloff(sd, stack, node!()),
            NODE_IES => large!(NODE_IES => svm_node_ies(kg, stack, node!())),
            NODE_CURVES => {
                let node: &SVMNodeCurves = node!();
                offset = svm_node_curves(kg, stack, node, offset);
            }
            NODE_TANGENT => svm_node_tangent::<Float3>(kg, sd, stack, node!()),
            NODE_TANGENT_DERIVATIVE => {
                derivative!(node => svm_node_tangent::<Dual3>(kg, sd, stack, node))
            }
            NODE_NORMAL_MAP => svm_node_normal_map(kg, sd, stack, node!()),
            NODE_RADIAL_TILING => large!(NODE_RADIAL_TILING => svm_node_radial_tiling(stack, node!())),
            NODE_INVERT => svm_node_invert(stack, node!()),
            NODE_MIX => svm_node_mix(stack, node!()),
            NODE_SEPARATE_COLOR => svm_node_separate_color(stack, node!()),
            NODE_COMBINE_COLOR => svm_node_combine_color(stack, node!()),
            NODE_SEPARATE_VECTOR => svm_node_separate_vector::<Float3>(stack, node!()),
            NODE_SEPARATE_VECTOR_DERIVATIVE => {
                derivative!(node => svm_node_separate_vector::<Dual3>(stack, node))
            }
            NODE_COMBINE_VECTOR => svm_node_combine_vector::<Float3>(stack, node!()),
            NODE_COMBINE_VECTOR_DERIVATIVE => {
                derivative!(node => svm_node_combine_vector::<Dual3>(stack, node))
            }
            NODE_GET_VECTOR_COMPONENT => svm_node_get_vector_component::<Float3>(stack, node!()),
            NODE_GET_VECTOR_COMPONENT_DERIVATIVE => {
                derivative!(node => svm_node_get_vector_component::<Dual3>(stack, node))
            }
            NODE_VECTOR_ROTATE => large!(NODE_VECTOR_ROTATE => svm_node_vector_rotate(stack, node!())),
            NODE_VECTOR_TRANSFORM => svm_node_vector_transform(kg, sd, stack, node!()),
            NODE_WIREFRAME => large!(NODE_WIREFRAME => svm_node_wireframe(kg, sd, stack, node!())),
            NODE_WAVELENGTH => large!(NODE_WAVELENGTH => svm_node_wavelength(kg, stack, node!())),
            NODE_BLACKBODY => large!(NODE_BLACKBODY => svm_node_blackbody(kg, stack, node!())),
            NODE_MAP_RANGE => svm_node_map_range(stack, node!()),
            NODE_VECTOR_MAP_RANGE => svm_node_vector_map_range(stack, node!()),
            NODE_CLAMP => svm_node_clamp(stack, node!()),
            NODE_BEVEL => svm_node_bevel::<NODE_FEATURE_MASK, State>(kg, state, sd, stack, node!()),
            NODE_AMBIENT_OCCLUSION => svm_node_ao::<NODE_FEATURE_MASK, State>(kg, state, sd, stack, node!()),
            NODE_RAYCAST => large!(NODE_RAYCAST => {
                let node: &SVMNodeRaycast = node!();
                offset = svm_node_raycast::<NODE_FEATURE_MASK, State>(kg, state, sd, stack, node, offset);
            }),
            NODE_AOV_START => {
                if !svm_node_aov_check(path_flag, render_buffer) {
                    return;
                }
            }
            NODE_AOV_COLOR => {
                svm_node_aov_color::<NODE_FEATURE_MASK, State>(kg, sd, state, stack, node!(), render_buffer);
            }
            NODE_AOV_VALUE => {
                svm_node_aov_value::<NODE_FEATURE_MASK, State>(kg, sd, state, stack, node!(), render_buffer);
            }
            NODE_FLOAT_CURVE => {
                let node: &SVMNodeFloatCurve = node!();
                offset = svm_node_curve(kg, stack, node, offset);
            }
            NODE_MIX_COLOR => svm_node_mix_color(stack, node!()),
            NODE_MIX_FLOAT => svm_node_mix_float(stack, node!()),
            NODE_MIX_VECTOR => svm_node_mix_vector(stack, node!()),
            NODE_MIX_VECTOR_NON_UNIFORM => svm_node_mix_vector_non_uniform(stack, node!()),
            NODE_SCENE_TIME => svm_node_scene_time(kg, stack, node!()),
            _ => panic!("Unknown node type {node_type} was passed to the SVM machine"),
        }
    }
}

/// Goes through the nodes of all shaders without running them, and says what in them this port does not have.
/// For `support::unsupported`.
pub fn svm_unsupported(kg: &KernelGlobals) -> Option<&'static str> {
    svm_find_node(kg, |node_type, data| match node_type {
        NODE_CLOSURE_BSDF => {
            let node: &SVMNodeClosureBsdf = cast_ref(data);
            matches!(
                node.closure_type,
                CLOSURE_BSDF_HAIR_CHIANG_ID
                    | CLOSURE_BSDF_HAIR_HUANG_ID
                    | CLOSURE_BSDF_HAIR_REFLECTION_ID
                    | CLOSURE_BSDF_HAIR_TRANSMISSION_ID
            )
            .then_some("hair shaders")
        }
        NODE_ATTR | NODE_ATTR_DERIVATIVE => {
            /* The positions lie in `tri_verts`, but the node reads all attributes from their own arrays. In
             * the original this gives any number that lies there, or stops the program. */
            let node: &SVMNodeAttr = cast_ref(data);
            (node.attr == ATTR_STD_POSITION as i32)
                .then_some("an attribute node for the position P (use the geometry node instead)")
        }
        _ => None,
    })
}

/// Nodes that the program for graphics cards leaves out: they are large, make it start slowly, and no studio of
/// render-studio uses them. A scene that has one belongs on the processor (`card_cannot`).
pub const fn svm_not_on_card(node_type: ShaderNodeType) -> bool {
    matches!(
        node_type,
        NODE_RADIAL_TILING
            | NODE_TEX_VORONOI
            | NODE_TEX_GABOR
            | NODE_TEX_WAVE
            | NODE_TEX_MAGIC
            | NODE_TEX_BRICK
            | NODE_CLOSURE_VOLUME
            | NODE_VOLUME_COEFFICIENTS
            | NODE_PRINCIPLED_VOLUME
            | NODE_WIREFRAME
            | NODE_IES
            | NODE_RAYCAST
            | NODE_WAVELENGTH
            | NODE_BLACKBODY
            | NODE_PARTICLE_INFO
            | NODE_HAIR_INFO
            | NODE_POINT_INFO
            | NODE_VECTOR_ROTATE
            | NODE_TEX_WHITE_NOISE
            | NODE_VECTOR_DISPLACEMENT
    )
}

/// What in the scene the program for graphics cards leaves out, if anything: such a scene belongs on the processor.
pub fn card_cannot(kg: &KernelGlobals) -> Option<&'static str> {
    if kg.data.cam.type_ == CAMERA_PANORAMA {
        return Some("a camera that sees all around");
    }
    svm_find_node(kg, |node_type, _| svm_not_on_card(node_type).then_some("a rarely used kind of shader"))
}

/// Shows `look` the type and the words of every node of all shaders, in the order in which they lie there, until it has
/// something to say about one.
pub fn svm_find_node(
    kg: &KernelGlobals,
    mut look: impl FnMut(ShaderNodeType, &[u32]) -> Option<&'static str>,
) -> Option<&'static str> {
    const DAMAGED: Option<&str> = Some("shader programs with unknown nodes");

    let jump_size = 1 + size_of::<SVMNodeShaderJump>() / size_of::<u32>();
    for shader in 0..kg.shaders.len() {
        let Some([NODE_SHADER_JUMP, jump @ ..]) = kg.svm_nodes.get(shader * jump_size..(shader + 1) * jump_size) else {
            return DAMAGED;
        };
        let jump: &SVMNodeShaderJump = cast_ref(jump);
        for start in [jump.offset_surface, jump.offset_volume, jump.offset_displacement] {
            let mut offset = start;
            loop {
                let Some(&node_type) = kg.svm_nodes.get(offset as usize) else {
                    return DAMAGED;
                };
                if node_type == NODE_END {
                    break;
                }
                let Some(size) = svm_node_size(node_type) else {
                    return DAMAGED;
                };
                offset += 1;
                let Some(data) = kg.svm_nodes.get(offset as usize..(offset + size) as usize) else {
                    return DAMAGED;
                };
                offset += size;
                if let Some(found) = look(node_type, data) {
                    return Some(found);
                }
                /* Nodes with more data after their struct. */
                match node_type {
                    NODE_CLOSURE_BSDF => {
                        let node: &SVMNodeClosureBsdf = cast_ref(data);
                        offset = svm_node_closure_bsdf_skip(offset, node.closure_type);
                    }
                    NODE_TEX_COORD | NODE_TEX_COORD_DERIVATIVE => {
                        offset = svm_node_tex_coord_skip(cast_ref(data), offset);
                    }
                    NODE_TEX_SKY => {
                        let node: &SVMNodeTexSky = cast_ref(data);
                        offset += if node.sky_type == NODE_SKY_PREETHAM || node.sky_type == NODE_SKY_HOSEK {
                            words::<SVMNodeTexSkyPreethamData>()
                        } else {
                            words::<SVMNodeTexSkyNishitaData>()
                        };
                    }
                    NODE_RGB_RAMP => {
                        let node: &SVMNodeRGBRamp = cast_ref(data);
                        offset += node.table_size as i32 * 4;
                    }
                    NODE_CURVES => {
                        let node: &SVMNodeCurves = cast_ref(data);
                        offset += node.table_size as i32 * 4;
                    }
                    NODE_FLOAT_CURVE => {
                        let node: &SVMNodeFloatCurve = cast_ref(data);
                        offset += node.table_size as i32;
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

/// The size of a node's struct in words, without its type. `None` for an unknown node.
fn svm_node_size(node_type: ShaderNodeType) -> Option<i32> {
    Some(match node_type {
        NODE_CLOSURE_BSDF => words::<SVMNodeClosureBsdf>(),
        NODE_CLOSURE_EMISSION => words::<SVMNodeClosureEmission>(),
        NODE_CLOSURE_BACKGROUND => words::<SVMNodeClosureBackground>(),
        NODE_CLOSURE_SET_WEIGHT => words::<SVMNodeClosureSetWeight>(),
        NODE_CLOSURE_WEIGHT => words::<SVMNodeClosureWeight>(),
        NODE_EMISSION_WEIGHT => words::<SVMNodeEmissionWeight>(),
        NODE_MIX_CLOSURE => words::<SVMNodeMixClosure>(),
        NODE_JUMP_IF_ZERO => words::<SVMNodeJumpIfZero>(),
        NODE_JUMP_IF_ONE => words::<SVMNodeJumpIfOne>(),
        NODE_GEOMETRY | NODE_GEOMETRY_DERIVATIVE => words::<SVMNodeGeometry>(),
        NODE_CONVERT | NODE_CONVERT_DERIVATIVE => words::<SVMNodeConvert>(),
        NODE_TEX_COORD | NODE_TEX_COORD_DERIVATIVE => words::<SVMNodeTexCoord>(),
        NODE_VALUE_F | NODE_VALUE_F_DERIVATIVE => words::<SVMNodeValueF>(),
        NODE_VALUE_V | NODE_VALUE_V_DERIVATIVE => words::<SVMNodeValueV>(),
        NODE_ATTR | NODE_ATTR_DERIVATIVE => words::<SVMNodeAttr>(),
        NODE_SET_DISPLACEMENT => words::<SVMNodeSetDisplacement>(),
        NODE_DISPLACEMENT => words::<SVMNodeDisplacement>(),
        NODE_VECTOR_DISPLACEMENT => words::<SVMNodeVectorDisplacement>(),
        NODE_TEX_IMAGE | NODE_TEX_IMAGE_DERIVATIVE => words::<SVMNodeTexImage>(),
        NODE_TEX_IMAGE_BOX | NODE_TEX_IMAGE_BOX_DERIVATIVE => words::<SVMNodeTexImageBox>(),
        NODE_TEX_NOISE => words::<SVMNodeTexNoise>(),
        NODE_SET_BUMP => words::<SVMNodeSetBump>(),
        NODE_CLOSURE_SET_NORMAL => words::<SVMNodeClosureSetNormal>(),
        NODE_ENTER_BUMP_EVAL => words::<SVMNodeEnterBumpEval>(),
        NODE_LEAVE_BUMP_EVAL => words::<SVMNodeLeaveBumpEval>(),
        NODE_HSV => words::<SVMNodeHSV>(),
        NODE_CLOSURE_HOLDOUT => words::<SVMNodeClosureHoldout>(),
        NODE_FRESNEL => words::<SVMNodeFresnel>(),
        NODE_LAYER_WEIGHT => words::<SVMNodeLayerWeight>(),
        NODE_CLOSURE_VOLUME => words::<SVMNodeClosureVolume>(),
        NODE_VOLUME_COEFFICIENTS => words::<SVMNodeVolumeCoefficients>(),
        NODE_PRINCIPLED_VOLUME => words::<SVMNodePrincipledVolume>(),
        NODE_MATH => words::<SVMNodeMath>(),
        NODE_BOOLEAN_MATH => words::<SVMNodeBooleanMath>(),
        NODE_INTEGER_MATH => words::<SVMNodeIntegerMath>(),
        NODE_VECTOR_MATH | NODE_VECTOR_MATH_DERIVATIVE => words::<SVMNodeVectorMath>(),
        NODE_RGB_RAMP => words::<SVMNodeRGBRamp>(),
        NODE_GAMMA => words::<SVMNodeGamma>(),
        NODE_BRIGHTCONTRAST => words::<SVMNodeBrightContrast>(),
        NODE_LIGHT_PATH => words::<SVMNodeLightPath>(),
        NODE_OBJECT_INFO => words::<SVMNodeObjectInfo>(),
        NODE_PARTICLE_INFO => words::<SVMNodeParticleInfo>(),
        NODE_HAIR_INFO => words::<SVMNodeHairInfo>(),
        NODE_POINT_INFO => words::<SVMNodePointInfo>(),
        NODE_TEXTURE_MAPPING | NODE_TEXTURE_MAPPING_DERIVATIVE => words::<SVMNodeTextureMapping>(),
        NODE_MAPPING | NODE_MAPPING_DERIVATIVE => words::<SVMNodeMapping>(),
        NODE_MIN_MAX => words::<SVMNodeMinMax>(),
        NODE_CAMERA => words::<SVMNodeCamera>(),
        NODE_TEX_ENVIRONMENT | NODE_TEX_ENVIRONMENT_DERIVATIVE => words::<SVMNodeTexEnvironment>(),
        NODE_TEX_SKY => words::<SVMNodeTexSky>(),
        NODE_TEX_GRADIENT => words::<SVMNodeTexGradient>(),
        NODE_TEX_VORONOI => words::<SVMNodeTexVoronoi>(),
        NODE_TEX_GABOR => words::<SVMNodeTexGabor>(),
        NODE_TEX_WAVE => words::<SVMNodeTexWave>(),
        NODE_TEX_MAGIC => words::<SVMNodeTexMagic>(),
        NODE_TEX_CHECKER => words::<SVMNodeTexChecker>(),
        NODE_TEX_BRICK => words::<SVMNodeTexBrick>(),
        NODE_TEX_WHITE_NOISE => words::<SVMNodeTexWhiteNoise>(),
        NODE_NORMAL => words::<SVMNodeNormal>(),
        NODE_LIGHT_FALLOFF => words::<SVMNodeLightFalloff>(),
        NODE_IES => words::<SVMNodeIES>(),
        NODE_CURVES => words::<SVMNodeCurves>(),
        NODE_TANGENT | NODE_TANGENT_DERIVATIVE => words::<SVMNodeTangent>(),
        NODE_NORMAL_MAP => words::<SVMNodeNormalMap>(),
        NODE_RADIAL_TILING => words::<SVMNodeRadialTiling>(),
        NODE_INVERT => words::<SVMNodeInvert>(),
        NODE_MIX => words::<SVMNodeMix>(),
        NODE_SEPARATE_COLOR => words::<SVMNodeSeparateColor>(),
        NODE_COMBINE_COLOR => words::<SVMNodeCombineColor>(),
        NODE_SEPARATE_VECTOR | NODE_SEPARATE_VECTOR_DERIVATIVE => words::<SVMNodeSeparateVector>(),
        NODE_COMBINE_VECTOR | NODE_COMBINE_VECTOR_DERIVATIVE => words::<SVMNodeCombineVector>(),
        NODE_GET_VECTOR_COMPONENT | NODE_GET_VECTOR_COMPONENT_DERIVATIVE => words::<SVMNodeGetVectorComponent>(),
        NODE_VECTOR_ROTATE => words::<SVMNodeVectorRotate>(),
        NODE_VECTOR_TRANSFORM => words::<SVMNodeVectorTransform>(),
        NODE_WIREFRAME => words::<SVMNodeWireframe>(),
        NODE_WAVELENGTH => words::<SVMNodeWavelength>(),
        NODE_BLACKBODY => words::<SVMNodeBlackbody>(),
        NODE_MAP_RANGE => words::<SVMNodeMapRange>(),
        NODE_VECTOR_MAP_RANGE => words::<SVMNodeVectorMapRange>(),
        NODE_CLAMP => words::<SVMNodeClamp>(),
        NODE_BEVEL => words::<SVMNodeBevel>(),
        NODE_AMBIENT_OCCLUSION => words::<SVMNodeAmbientOcclusion>(),
        /* Its attributes are nodes of their own right after it. */
        NODE_RAYCAST => words::<SVMNodeRaycast>(),
        NODE_AOV_START => 0,
        NODE_AOV_COLOR => words::<SVMNodeAOVColor>(),
        NODE_AOV_VALUE => words::<SVMNodeAOVValue>(),
        NODE_FLOAT_CURVE => words::<SVMNodeFloatCurve>(),
        NODE_MIX_COLOR => words::<SVMNodeMixColor>(),
        NODE_MIX_FLOAT => words::<SVMNodeMixFloat>(),
        NODE_MIX_VECTOR => words::<SVMNodeMixVector>(),
        NODE_MIX_VECTOR_NON_UNIFORM => words::<SVMNodeMixVectorNonUniform>(),
        NODE_SCENE_TIME => words::<SVMNodeSceneTime>(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pod::{Pod, cast_slice};

    fn node<N: Pod>(node_type: ShaderNodeType, node: N) -> Vec<u32> {
        let mut words = vec![node_type];
        words.extend_from_slice(cast_slice(&[node]));
        words
    }

    /// What is said about one shader whose surface consists of these nodes.
    fn verdict(nodes: &[Vec<u32>]) -> Option<&'static str> {
        let mut program = node(NODE_SHADER_JUMP, SVMNodeShaderJump::zeroed());
        let start = program.len() as i32;
        let end = start + nodes.iter().map(|n| n.len() as i32).sum::<i32>();
        let jump = SVMNodeShaderJump { offset_surface: start, offset_volume: end, offset_displacement: end };
        program[1..].copy_from_slice(cast_slice(&[jump]));
        program.extend(nodes.iter().flatten());
        program.push(NODE_END);
        let shaders = [KernelShader::default()];
        svm_unsupported(&KernelGlobals { svm_nodes: &program, shaders: &shaders, ..KernelGlobals::new() })
    }

    fn hair() -> Vec<u32> {
        let closure_type = CLOSURE_BSDF_HAIR_CHIANG_ID;
        let mut words = node(NODE_CLOSURE_BSDF, SVMNodeClosureBsdf { closure_type, ..Pod::zeroed() });
        words.resize(svm_node_closure_bsdf_skip(words.len() as i32, closure_type) as usize, 0);
        words
    }

    fn attribute(attr: i32) -> Vec<u32> {
        node(NODE_ATTR, SVMNodeAttr { attr, ..Pod::zeroed() })
    }

    #[test]
    fn unsupported_nodes_are_found() {
        let value = || node(NODE_VALUE_F, SVMNodeValueF::zeroed());
        assert_eq!(verdict(&[]), None);
        assert_eq!(verdict(&[value(), attribute(ATTR_STD_UV as i32), value()]), None);
        assert_eq!(verdict(&[value(), hair(), value()]), Some("hair shaders"));
        assert!(verdict(&[value(), attribute(ATTR_STD_POSITION as i32)]).unwrap().contains("position P"));
        assert_eq!(verdict(&[value(), vec![NODE_NUM]]), Some("shader programs with unknown nodes"));
        assert_eq!(verdict(&[vec![NODE_TEX_VORONOI]]), Some("shader programs with unknown nodes"));
    }

    #[test]
    fn nodes_not_on_the_card_are_found() {
        let needs = |program: &[u32]| {
            let shaders = [KernelShader::default()];
            card_cannot(&KernelGlobals { svm_nodes: program, shaders: &shaders, ..KernelGlobals::new() }).is_some()
        };
        let program = |body: Vec<u32>| {
            let mut words = node(NODE_SHADER_JUMP, SVMNodeShaderJump { offset_surface: 4, offset_volume: 4, offset_displacement: 4 });
            words.extend(body);
            words.push(NODE_END);
            words
        };
        assert!(!needs(&program(node(NODE_VALUE_F, SVMNodeValueF::zeroed()))));
        assert!(needs(&program(node(NODE_TEX_GABOR, SVMNodeTexGabor::zeroed()))));
    }

    /// The colours of a ramp are no nodes, whatever numbers they are; the nodes after it are found.
    #[test]
    fn tables_are_skipped() {
        let mut ramp = node(NODE_RGB_RAMP, SVMNodeRGBRamp { table_size: 40, ..Pod::zeroed() });
        ramp.extend(hair().into_iter().cycle().take(160));
        assert_eq!(verdict(&[ramp.clone()]), None);
        assert_eq!(verdict(&[ramp, hair()]), Some("hair shaders"));
    }
}
