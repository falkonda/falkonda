/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/svm.h` and `scene/svm.cpp`: turns shader graphs into the numbers that the shader machine of the kernel
//! runs (`svm_nodes`).
//!
//! Shaders are compiled one after the other, in their order, because images get their numbers in the order in which nodes
//! ask for them.

use std::collections::{BTreeSet, HashMap, VecDeque};

use render_kernel::features::*;
use render_kernel::pod::{Pod, bytes_of};
use render_kernel::svm::node_types::*;
use render_kernel::svm::types::*;
use render_kernel::types::*;
use render_kernel::types_image::*;
use render_math::*;

use super::attribute::Attribute;
use super::shader::{DISPLACE_BOTH, Shader, ShaderManager};
use super::shader_graph::*;
use super::shader_nodes::*;
use crate::graph::{Type, UString};
use crate::util::colorspace::ColorSpaceConfig;

/// How an image is to be read. The fields of `ImageParams` that nodes set.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderImageParams {
    pub animated: bool,
    pub interpolation: InterpolationType,
    pub extension: ExtensionType,
    pub alpha_type: ImageAlphaType,
    pub colorspace: UString,
}

/// The picture of the sky that `SkyLoader` computes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaderSkyParams {
    pub multiple_scattering: bool,
    pub sun_elevation: f32,
    pub altitude: f32,
    pub air_density: f32,
    pub aerosol_density: f32,
    pub ozone_density: f32,
}

/// What the compiler needs of the scene besides the shaders.
pub trait ShaderScene {
    /// `ImageManager::add_image` for a file; `tiles` for UDIM images. `None`: which tiles there are is found by the names of
    /// the files.
    fn add_image(
        &mut self,
        filename: &UString,
        params: &ShaderImageParams,
        tiles: Option<&[i32]>,
    ) -> ShaderImage;
    /// `ImageManager::add_image` with a `SkyLoader`, read with linear interpolation and `EXTENSION_EXTEND`.
    fn add_sky(&mut self, params: &ShaderSkyParams) -> ShaderImage;
    /// `LightManager::add_ies_from_file`
    fn add_ies_from_file(&mut self, filename: &UString) -> i32;
    /// `LightManager::add_ies`
    fn add_ies(&mut self, content: &UString) -> i32;

    /// The UDIM tiles that geometry with this shader touches with this attribute (empty name: the standard UV map).
    /// `None` if all tiles are to be loaded, as while somebody works on the scene (`!scene->params.background`).
    fn used_uv_tiles(&mut self, shader: u32, attribute: &UString) -> Option<BTreeSet<i32>>;

    /// What the names of colour spaces mean.
    fn colorspaces(&self) -> ColorSpaceConfig;

    /// `ImageManager::get_use_texture_cache`
    fn use_texture_cache(&self) -> bool {
        false
    }
    /// `ImageManager::get_auto_texture_cache`
    fn auto_texture_cache(&self) -> bool {
        false
    }
    /// `ImageHandle::all_udim_tiled`
    fn all_udim_tiled(&mut self, _image: &ShaderImage) -> bool {
        true
    }
}

const SVM_NODE_TYPES: usize = NODE_NUM as usize;

/// Which kinds of nodes are used, in the order of `ShaderNodeType`: `KernelData::svm_usage`.
pub type SVMUsage = [bool; SVM_NODE_TYPES];

/// Numbers of the jump table for each shader.
pub const JUMP_NODE_SIZE: usize = 1 + words::<SVMNodeShaderJump>();

const fn words<T>() -> usize {
    size_of::<T>() / size_of::<i32>()
}

/// Puts the nodes of all shaders in one list: a jump table (one jump node per shader, by `Shader::id`) followed by the
/// nodes. The second half of `SVMShaderManager::device_update_specific`.
pub fn join_svm_nodes(shader_svm_nodes: &[(u32, Vec<i32>)]) -> Vec<i32> {
    let num_shaders = shader_svm_nodes.len();
    let mut svm_nodes = vec![0; num_shaders * JUMP_NODE_SIZE];

    let mut node_offset = (num_shaders * JUMP_NODE_SIZE) as i32;
    for (id, nodes) in shader_svm_nodes {
        /* Update the global jump table.
         * Each compiled shader starts with a jump node that has offsets local
         * to the shader, so copy those and add the offset into the global node list. */
        let base = *id as usize * JUMP_NODE_SIZE;
        svm_nodes[base] = NODE_SHADER_JUMP as i32;
        for i in 1..JUMP_NODE_SIZE {
            svm_nodes[base + i] = nodes[i] - JUMP_NODE_SIZE as i32 + node_offset;
        }
        node_offset += (nodes.len() - JUMP_NODE_SIZE) as i32;
    }

    /* Copy the nodes of each shader into the correct location. */
    for (_, nodes) in shader_svm_nodes {
        svm_nodes.extend_from_slice(&nodes[JUMP_NODE_SIZE..]);
    }
    svm_nodes
}

/// An input of the node that is compiled: its name for people, or where it is.
pub trait InputArg {
    fn input_ref(&self, compiler: &SVMCompiler) -> InputRef;
}

impl InputArg for &str {
    fn input_ref(&self, compiler: &SVMCompiler) -> InputRef {
        compiler.graph.input(compiler.current(), self)
    }
}

impl InputArg for InputRef {
    fn input_ref(&self, _compiler: &SVMCompiler) -> InputRef {
        *self
    }
}

/// An output of the node that is compiled.
pub trait OutputArg {
    fn output_ref(&self, compiler: &SVMCompiler) -> OutputRef;
}

impl OutputArg for &str {
    fn output_ref(&self, compiler: &SVMCompiler) -> OutputRef {
        compiler.graph.output(compiler.current(), self)
    }
}

impl OutputArg for OutputRef {
    fn output_ref(&self, _compiler: &SVMCompiler) -> OutputRef {
        *self
    }
}

/// Global state of the compiler accessible from the compilation routines.
struct CompilerState {
    /* ** Global state, used by various compilation steps. ** */
    /// Set of nodes which were already compiled.
    nodes_done: ShaderNodeSet,

    /// Set of closures which were already compiled.
    closure_done: ShaderNodeSet,

    /// Set of nodes used for writing AOVs.
    aov_nodes: ShaderNodeSet,

    /* ** SVM nodes generation state ** */
    /// Flag whether the node with corresponding ID was already compiled or
    /// not. Array element with index i corresponds to a node with such if.
    nodes_done_flag: Vec<bool>,

    /// Node features that can be compiled.
    node_feature_mask: u64,
}

/// Compiler summary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Number of SVM nodes shader was compiled into.
    pub num_svm_nodes: usize,
    /// Peak stack usage during shader evaluation.
    pub peak_stack_usage: i32,
    /// A part of the shader needed more room than the machine has, and does nothing now.
    pub too_big: bool,
    /// What the original only writes to its log, to then draw something else than the scene says: a shader that is too big, a
    /// graph with a cycle, an input connected twice. Such a scene has to be refused.
    pub errors: Vec<String>,
}

/// Graph Compiler
pub struct SVMCompiler<'a> {
    pub scene: &'a mut dyn ShaderScene,
    pub manager: &'a mut ShaderManager,
    /// The graph that is compiled.
    pub graph: ShaderGraph,
    pub current_node: Option<usize>,
    pub background: bool,

    current_shader: &'a mut Shader,
    /// how many use each place of the stack
    active_stack: [i32; SVM_STACK_SIZE],
    svm_node_types_used: &'a mut SVMUsage,
    current_svm_nodes: Vec<i32>,
    current_type: ShaderType,
    max_stack_use: i32,
    mix_weight_offset: SVMStackOffset,
    bump_state_offset: SVMStackOffset,
    compile_failed: bool,
    too_big: bool,
}

/// Compiles one shader. The nodes start with a jump node whose offsets count from the first number.
pub fn compile(
    shader: &mut Shader,
    background: bool,
    scene: &mut dyn ShaderScene,
    manager: &mut ShaderManager,
    svm_node_types_used: &mut SVMUsage,
) -> (Vec<i32>, Summary) {
    let mut compiler = SVMCompiler {
        scene,
        manager,
        graph: shader.graph.take().expect("a shader with a graph"),
        current_node: None,
        background,
        current_shader: shader,
        active_stack: [0; SVM_STACK_SIZE],
        svm_node_types_used,
        current_svm_nodes: Vec::new(),
        current_type: SHADER_TYPE_SURFACE,
        max_stack_use: 0,
        mix_weight_offset: SVM_STACK_INVALID,
        bump_state_offset: SVM_STACK_INVALID,
        compile_failed: false,
        too_big: false,
    };
    let result = compiler.compile();
    let SVMCompiler {
        graph,
        current_shader,
        ..
    } = compiler;
    current_shader.graph = Some(graph);

    /* Estimate emission for MIS. */
    current_shader.estimate_emission();

    result
}

impl SVMCompiler<'_> {
    fn current(&self) -> usize {
        self.current_node.expect("a node that is compiled")
    }

    pub fn node(&self) -> &ShaderNode {
        self.graph.node(self.current())
    }

    pub fn shader_id(&self) -> u32 {
        self.current_shader.id
    }

    /* Sockets of the current node. */

    pub fn input_ref(&self, name: &str) -> InputRef {
        self.graph.input(self.current(), name)
    }
    pub fn output_ref(&self, name: &str) -> OutputRef {
        self.graph.output(self.current(), name)
    }
    pub fn is_linked(&self, input: impl InputArg) -> bool {
        self.graph.link(input.input_ref(self)).is_some()
    }
    pub fn is_used(&self, output: impl OutputArg) -> bool {
        !self
            .graph
            .out_socket(output.output_ref(self))
            .links
            .is_empty()
    }
    pub fn bump(&self) -> ShaderBump {
        self.node().bump
    }
    pub fn bump_filter_width(&self) -> f32 {
        self.node().bump_filter_width
    }
    pub fn need_derivatives(&self) -> bool {
        self.node().need_derivatives
    }

    /* Stack. */

    fn stack_size_type(type_: Type) -> i32 {
        match type_ {
            Type::FLOAT | Type::INT => 1,
            Type::COLOR | Type::VECTOR | Type::NORMAL | Type::POINT => 3,
            Type::CLOSURE => 0,
            _ => panic!("no such type on the stack: {type_:?}"),
        }
    }

    fn stack_size(&self, parent: usize, type_: Type) -> i32 {
        let derivative = self.graph.node(parent).need_derivatives;

        if derivative {
            Self::stack_size_type(type_) * 3
        } else {
            Self::stack_size_type(type_)
        }
    }

    fn stack_size_in(&self, input: InputRef) -> i32 {
        self.stack_size(input.parent, self.graph.socket(input).type_())
    }

    fn stack_size_out(&self, output: OutputRef) -> i32 {
        self.stack_size(output.parent, self.graph.out_socket(output).type_())
    }

    fn stack_find_offset_size(&mut self, size: i32) -> SVMStackOffset {
        /* find free space in stack & mark as used */
        let mut num_unused = 0;
        for i in 0..SVM_STACK_SIZE as i32 {
            if self.active_stack[i as usize] != 0 {
                num_unused = 0;
            } else {
                num_unused += 1;
            }

            if num_unused == size {
                let offset = i + 1 - size;
                self.max_stack_use = max(i + 1, self.max_stack_use);

                self.active_stack[offset as usize..=i as usize].fill(1);

                return offset as SVMStackOffset;
            }
        }

        /* Shader graph: out of SVM stack space, shader too big. */
        self.compile_failed = true;
        self.too_big = true;

        0
    }

    /// Room for the value of an input.
    pub fn stack_find_offset(&mut self, input: InputRef) -> SVMStackOffset {
        self.stack_find_offset_size(self.stack_size_in(input))
    }

    fn stack_clear(&mut self, size: i32, offset: SVMStackOffset) {
        for i in 0..size as usize {
            self.active_stack[offset as usize + i] -= 1;
        }
    }

    pub fn stack_clear_offset(&mut self, input: InputRef, offset: SVMStackOffset) {
        self.stack_clear(self.stack_size_in(input), offset);
    }

    pub fn stack_assign(&mut self, input: InputRef) -> SVMStackOffset {
        /* stack offset assign? */
        if self.graph.socket(input).stack_offset == SVM_STACK_INVALID {
            if let Some(link) = self.graph.link(input) {
                /* linked to output -> use output offset */
                let offset = self.graph.out_socket(link).stack_offset;
                assert!(offset != SVM_STACK_INVALID);
                self.graph.socket_mut(input).stack_offset = offset;
            } else {
                /* not linked to output -> add nodes to load default value */
                let offset = self.stack_find_offset(input);
                self.graph.socket_mut(input).stack_offset = offset;

                let node = Some(input.parent);
                let socket_type = self.graph.socket(input).socket_type.clone();
                let class = &self.graph.node(input.parent).class;
                match socket_type.type_ {
                    Type::FLOAT => {
                        let value = class.get_float(&socket_type);
                        self.add_value_f(node, value, offset);
                    }
                    Type::INT => {
                        let value = __int_as_float(class.get_int(&socket_type));
                        self.add_value_f(node, value, offset);
                    }
                    Type::VECTOR | Type::NORMAL | Type::POINT | Type::COLOR => {
                        let value = class.get_float3(&socket_type);
                        self.add_value_v(node, value, offset);
                    }
                    /* should not get called for closure */
                    t => panic!("no value for the stack: {t:?}"),
                }
            }
        }

        self.graph.socket(input).stack_offset
    }

    fn stack_assign_output(&mut self, output: OutputRef) -> SVMStackOffset {
        /* if no stack offset assigned yet, find one */
        if self.graph.out_socket(output).stack_offset == SVM_STACK_INVALID {
            let offset = self.stack_find_offset_size(self.stack_size_out(output));
            self.graph.out_socket_mut(output).stack_offset = offset;
        }

        self.graph.out_socket(output).stack_offset
    }

    /* Create input and output node parameters for the struct passed to add_node. */

    pub fn input_int(&mut self, input: impl InputArg) -> SVMInputInt {
        let input = input.input_ref(self);
        let value = self
            .graph
            .node(input.parent)
            .class
            .get_int(&self.graph.socket(input).socket_type);
        let mut result = SVMInputInt {
            value,
            offset: SVM_STACK_INVALID,
            ..Default::default()
        };
        if self.graph.link(input).is_some() {
            result.offset = self.stack_assign(input);
        }
        result
    }

    pub fn input_float(&mut self, input: impl InputArg) -> SVMInputFloat {
        let input = input.input_ref(self);
        if self.graph.link(input).is_some() {
            return SVMInputFloat {
                bits: SVM_INPUT_STACK_OFFSET_MASK | self.stack_assign(input) as u32,
            };
        }
        let mut default_value = self.graph.get_float(input);
        /* Filter out NaN that would collide with SVM_INPUT_STACK_OFFSET_MASK. */
        if !isfinite_safe(default_value) {
            default_value = 0.0;
        }
        SVMInputFloat {
            bits: __float_as_uint(default_value),
        }
    }

    pub fn input_float3(&mut self, input: impl InputArg) -> SVMInputFloat3 {
        let input = input.input_ref(self);
        if self.graph.link(input).is_some() {
            let offset = self.stack_assign(input);
            return self.input_float3_from_offset(offset);
        }
        let mut default_value = self.graph.get_float3(input);
        /* Filter out NaN that would collide with SVM_INPUT_STACK_OFFSET_MASK. */
        if !(isfinite_safe(default_value.x)
            && isfinite_safe(default_value.y)
            && isfinite_safe(default_value.z))
        {
            default_value = zero_float3();
        }
        SVMInputFloat3 {
            x: SVMInputFloat {
                bits: __float_as_uint(default_value.x),
            },
            y: SVMInputFloat {
                bits: __float_as_uint(default_value.y),
            },
            z: SVMInputFloat {
                bits: __float_as_uint(default_value.z),
            },
        }
    }

    pub fn input_float3_from_offset(&self, offset: SVMStackOffset) -> SVMInputFloat3 {
        SVMInputFloat3 {
            x: SVMInputFloat {
                bits: SVM_INPUT_STACK_OFFSET_MASK | offset as u32,
            },
            ..Default::default()
        }
    }

    pub fn input_link(&mut self, input: impl InputArg) -> SVMStackOffset {
        /* This is for sockets like normal which always expect a link. For the constant_folded_in we have
         * to write the value to the stack with another load and return a linked svm offset, as these
         * never store the default value in the SVMNode. */
        let input = input.input_ref(self);
        let socket = self.graph.socket(input);
        /* The original asserts in debug builds that the node itself was not added yet. That is also hit when two inputs were
         * folded, as the value of the first belongs to the node, and nothing is wrong then. */
        if socket.link.is_some() || socket.constant_folded_in {
            self.stack_assign(input)
        } else {
            SVM_STACK_INVALID
        }
    }

    pub fn output(&mut self, output: impl OutputArg) -> SVMStackOffset {
        let output = output.output_ref(self);
        if self.is_used(output) {
            self.stack_assign_output(output)
        } else {
            SVM_STACK_INVALID
        }
    }

    pub fn stack_link(&mut self, input: InputRef, output: OutputRef) {
        if self.graph.out_socket(output).stack_offset == SVM_STACK_INVALID {
            let link = self.graph.link(input).expect("a linked input");
            let link = self.graph.out_socket(link);
            assert!(
                Self::stack_size_type(self.graph.out_socket(output).type_())
                    == Self::stack_size_type(link.type_())
            );

            let offset = link.stack_offset;
            self.graph.out_socket_mut(output).stack_offset = offset;

            for i in 0..self.stack_size_out(output) as usize {
                self.active_stack[offset as usize + i] += 1;
            }
        }
    }

    fn is_sole_user(&self, node: usize, output: OutputRef, done: &ShaderNodeSet) -> bool {
        /* Check if the node is the only remaining user of the output, meaning the
         * output's stack space can be freed once the node is compiled. */
        self.graph
            .out_socket(output)
            .links
            .iter()
            .all(|i| i.parent == node || done.contains(&i.parent))
    }

    fn stack_clear_users(&mut self, node: usize, done: &ShaderNodeSet) {
        for index in 0..self.graph.node(node).inputs.len() {
            let Some(output) = self.graph.link(InputRef {
                parent: node,
                index,
            }) else {
                continue;
            };
            let offset = self.graph.out_socket(output).stack_offset;

            if offset != SVM_STACK_INVALID && self.is_sole_user(node, output, done) {
                self.stack_clear(self.stack_size_out(output), offset);
                self.graph.out_socket_mut(output).stack_offset = SVM_STACK_INVALID;

                for i in self.graph.out_socket(output).links.clone() {
                    self.graph.socket_mut(i).stack_offset = SVM_STACK_INVALID;
                }
            }
        }
    }

    fn stack_clear_temporary(&mut self, node: usize) {
        for index in 0..self.graph.node(node).inputs.len() {
            let input = InputRef {
                parent: node,
                index,
            };
            let offset = self.graph.socket(input).stack_offset;
            if self.graph.link(input).is_none() && offset != SVM_STACK_INVALID {
                self.stack_clear_offset(input, offset);
                self.graph.socket_mut(input).stack_offset = SVM_STACK_INVALID;
            }
        }
    }

    /* Nodes. */

    fn add_node_type(&mut self, type_: ShaderNodeType) {
        self.svm_node_types_used[type_ as usize] = true;
        self.current_svm_nodes.push(type_ as i32);
    }

    fn node_type(
        &self,
        shader_node: Option<usize>,
        type_: ShaderNodeType,
        use_derivatives: bool,
    ) -> ShaderNodeType {
        if (use_derivatives || shader_node.is_some_and(|n| self.graph.node(n).need_derivatives))
            && self.current_type != SHADER_TYPE_VOLUME
        {
            return svm_node_type_with_derivatives(type_);
        }
        type_
    }

    fn add_node_for<T: Pod>(
        &mut self,
        shader_node: Option<usize>,
        type_: ShaderNodeType,
        data: &T,
        use_derivatives: bool,
    ) {
        let resolved_type = self.node_type(shader_node, type_, use_derivatives);
        self.add_node_type(resolved_type);
        self.add_node_data(data);
        if let Some(node) = shader_node {
            self.graph.node_mut(node).added_to_svm = true;
        }
    }

    /// Add SVM node with parameters, for the current node.
    pub fn add_node<T: Pod>(&mut self, type_: ShaderNodeType, data: &T) {
        self.add_node_for(self.current_node, type_, data, false);
    }

    /// The same, where `use_derivatives` asks for the variant with derivatives even if the node itself needs none.
    pub fn add_node_derivative<T: Pod>(
        &mut self,
        type_: ShaderNodeType,
        data: &T,
        use_derivatives: bool,
    ) {
        self.add_node_for(self.current_node, type_, data, use_derivatives);
    }

    /// Add SVM node that belongs to no node of the graph (`nullptr`).
    pub fn add_node_plain<T: Pod>(&mut self, type_: ShaderNodeType, data: &T) {
        self.add_node_for(None, type_, data, false);
    }

    /// Add BSDF node with its own parameters after the common ones.
    pub fn add_bsdf_node<T: Pod>(&mut self, closure_type: ClosureType, data: &T) {
        assert!(self.node().class.shader_node_type(self.node()) == NODE_CLOSURE_BSDF);
        let node = SVMNodeClosureBsdf {
            closure_type,
            mix_weight_offset: self.mix_weight_offset,
            ..Default::default()
        };
        self.add_node(NODE_CLOSURE_BSDF, &node);
        self.add_node_data(data);
    }

    /// Add extra node data following add_node.
    pub fn add_node_data<T: Pod>(&mut self, data: &T) {
        assert!(size_of::<T>() % size_of::<i32>() == 0);
        self.current_svm_nodes.extend(
            bytes_of(data)
                .chunks_exact(4)
                .map(|b| i32::from_ne_bytes([b[0], b[1], b[2], b[3]])),
        );
    }

    pub fn add_node_data_float4(&mut self, f: Float4) {
        self.current_svm_nodes
            .extend([f.x, f.y, f.z, f.w].map(__float_as_int));
    }

    pub fn add_node_data_float(&mut self, f: f32) {
        self.current_svm_nodes.push(__float_as_int(f));
    }

    fn add_value_f(&mut self, shader_node: Option<usize>, value: f32, out_offset: SVMStackOffset) {
        let data = SVMNodeValueF {
            value,
            out_offset,
            ..Default::default()
        };
        self.add_node_for(shader_node, NODE_VALUE_F, &data, false);
    }

    fn add_value_v(
        &mut self,
        shader_node: Option<usize>,
        value: Float3,
        out_offset: SVMStackOffset,
    ) {
        let data = SVMNodeValueV {
            out_offset,
            value: value.into(),
            ..Default::default()
        };
        self.add_node_for(shader_node, NODE_VALUE_V, &data, false);
    }

    /// `add_value_node` for the current node.
    pub fn add_value_node(&mut self, value: f32, stack_offset: SVMStackOffset) {
        self.add_value_f(self.current_node, value, stack_offset);
    }

    pub fn add_value_node_float3(&mut self, value: Float3, stack_offset: SVMStackOffset) {
        self.add_value_v(self.current_node, value, stack_offset);
    }

    fn stack_zero_incomplete_derivatives(&mut self, node: usize) {
        /* No derivatives in volumes yet. */
        if self.current_type == SHADER_TYPE_VOLUME {
            return;
        }
        /* Does this node need derivatives but it doesn't have a derivative variation? */
        let n = self.graph.node(node);
        let node_type = n.class.shader_node_type(n);
        let incomplete_derivatives =
            n.need_derivatives && svm_node_type_with_derivatives(node_type) == node_type;
        if !incomplete_derivatives {
            return;
        }

        /* Zero derivatives. Note we can not use add_value_node since it will
         * automatically write derivatives. */
        let outputs: Vec<_> = n
            .outputs
            .iter()
            .map(|o| (o.stack_offset, o.type_()))
            .collect();
        for (offset, type_) in outputs {
            if offset == SVM_STACK_INVALID {
                continue;
            }
            /* The numbers of the places wrap around as those of the original do. That only happens in a shader that is too
             * big, which is thrown away. */
            match Self::stack_size_type(type_) {
                3 => {
                    self.add_value_v(None, zero_float3(), offset.wrapping_add(3));
                    self.add_value_v(None, zero_float3(), offset.wrapping_add(6));
                }
                1 => {
                    self.add_value_f(None, 0.0, offset.wrapping_add(1));
                    self.add_value_f(None, 0.0, offset.wrapping_add(2));
                }
                _ => {}
            }
        }
    }

    pub fn attribute_name(&mut self, name: &UString) -> i32 {
        self.manager.get_attribute_id_name(name) as i32
    }

    pub fn attribute(&mut self, std: AttributeStandard) -> i32 {
        ShaderManager::get_attribute_id(std) as i32
    }

    pub fn attribute_standard(&mut self, name: &UString) -> i32 {
        let std = Attribute::name_standard(name);
        if std != ATTR_STD_NONE {
            self.attribute(std)
        } else {
            self.attribute_name(name)
        }
    }

    pub fn closure_mix_weight_offset(&self) -> SVMStackOffset {
        self.mix_weight_offset
    }

    pub fn get_bump_state_offset(&self) -> SVMStackOffset {
        self.bump_state_offset
    }

    pub fn output_type(&self) -> ShaderType {
        self.current_type
    }

    /* Order of the nodes. */

    fn find_dependencies(
        &self,
        dependencies: &mut ShaderNodeSet,
        done: &ShaderNodeSet,
        input: InputRef,
        skip_node: Option<usize>,
    ) {
        /* The original calls itself. Here a list, as graphs may be deep. The set comes out the same. */
        let mut stack = vec![input];
        while let Some(input) = stack.pop() {
            let Some(link) = self.graph.link(input) else {
                continue;
            };
            let node = link.parent;
            if !done.contains(&node) && Some(node) != skip_node && dependencies.insert(node) {
                stack.extend(
                    (0..self.graph.node(node).inputs.len()).map(|index| InputRef {
                        parent: node,
                        index,
                    }),
                );
            }
        }
    }

    fn generate_node(&mut self, node: usize, done: &ShaderNodeSet) {
        self.current_node = Some(node);
        let class = self.graph.node(node).class.clone_class();
        class.compile(self);
        self.current_node = None;
        self.stack_zero_incomplete_derivatives(node);
        self.stack_clear_users(node, done);
        self.stack_clear_temporary(node);

        if self.current_type == SHADER_TYPE_SURFACE {
            if class.has_spatial_varying() {
                self.current_shader.has_surface_spatial_varying = true;
            }
            if class.get_feature(self.graph.node(node)) & KERNEL_FEATURE_NODE_RAYTRACE != 0 {
                self.current_shader.has_surface_raytrace = true;
            }
        } else if self.current_type == SHADER_TYPE_VOLUME {
            if class.has_spatial_varying() {
                self.current_shader.has_volume_spatial_varying = true;
            }
            if class.has_attribute_dependency() {
                self.current_shader.has_volume_attribute_dependency = true;
            }
        }
    }

    fn stack_node_output_size(&self, node: usize) -> i32 {
        /* Compute stack size that will be allocated by this node. */
        self.graph
            .node(node)
            .outputs
            .iter()
            .filter(|output| !output.links.is_empty() && output.stack_offset == SVM_STACK_INVALID)
            .map(|output| self.stack_size(node, output.type_()))
            .sum()
    }

    fn generate_svm_nodes(&mut self, nodes: &ShaderNodeSet, state: &mut CompilerState) {
        /* Schedule the nodes to reduce peak SVM stack usage with a Sethi-Ullman style
         * heuristic. This is optimal for trees, but only a heuristic for DAGs where
         * it's an NP-hard problem.
         *
         * Nodes whose sub-graphs need the most stack are generated first, which helps
         * complete tightly related sub-graphs before handling other parts of the graph.
         *
         * See "Generalizations of the Sethi-Ullman algorithm for register allocation"
         * by Appel and Supowit for details. We use different terminology as some of it
         * conflicts with our own.
         *
         * The Sethi-Ullman number is the peak SVM stack size needed to evaluate a node
         * and "producer" nodes feeding into it, including the node output stack size.
         *
         * It was proven that evaluating producer nodes by descending order of this number
         * minus the output stack size is optimal for trees. For a graph, we approximate
         * this by only counting the output stack size for a producer node with multiple
         * consumers. */

        let mut schedule = Schedule::default();

        /* Number of unique unscheduled consumer nodes for each producer node. */
        for &node in nodes {
            if state.nodes_done_flag[node] {
                continue;
            }
            let consumers: BTreeSet<usize> = self
                .graph
                .node(node)
                .outputs
                .iter()
                .flat_map(|output| &output.links)
                .map(|i| i.parent)
                .filter(|consumer| !state.nodes_done_flag[*consumer] && nodes.contains(consumer))
                .collect();
            schedule.num_consumers.insert(node, consumers.len());
        }

        /* Gather all sink nodes (that have no unscheduled consumers) and sort by
         * Sethi-Ullman number. */
        let mut sinks = Vec::new();
        for &node in nodes {
            if state.nodes_done_flag[node] {
                continue;
            }
            self.compute_sethi_ullman_number(&mut schedule, node, &state.nodes_done_flag);
            if schedule.num_consumers[&node] == 0 {
                sinks.push(node);
            }
        }
        self.sort_nodes(&schedule, &mut sinks);

        /* Generate nodes recursively from sink nodes. */
        for node in sinks {
            self.generate_from(&schedule, node, state);
        }
    }

    /// Producer nodes feeding into #node that have not been scheduled yet.
    fn get_producers(&self, node: usize, done_flag: &[bool]) -> Vec<usize> {
        let mut producers = Vec::new();
        for link in self
            .graph
            .node(node)
            .inputs
            .iter()
            .filter_map(|input| input.link)
        {
            if !done_flag[link.parent] && !producers.contains(&link.parent) {
                producers.push(link.parent);
            }
        }
        producers
    }

    /// Current Sethi-Ullman number for graph scheduling, only counting the output
    /// size when there are multiple consumers.
    fn current_sethi_ullman_number(&self, schedule: &Schedule, node: usize) -> i32 {
        if schedule.num_consumers.get(&node).is_some_and(|n| *n > 1) {
            self.stack_node_output_size(node)
        } else {
            schedule
                .sethi_ullman_number
                .get(&node)
                .copied()
                .unwrap_or(0)
        }
    }

    /// Order producers by Sethi-Ullman number. Node ID is the tie breaker.
    fn sort_nodes(&self, schedule: &Schedule, nodes: &mut [usize]) {
        nodes.sort_by_key(|&node| {
            let key = self.current_sethi_ullman_number(schedule, node)
                - self.stack_node_output_size(node);
            (std::cmp::Reverse(key), node)
        });
    }

    /// Compute Sethi-Ullman number recursively.
    fn compute_sethi_ullman_number(
        &self,
        schedule: &mut Schedule,
        node: usize,
        done_flag: &[bool],
    ) -> i32 {
        if let Some(number) = schedule.sethi_ullman_number.get(&node) {
            return *number;
        }

        let mut producers = self.get_producers(node, done_flag);
        for &producer in &producers {
            self.compute_sethi_ullman_number(schedule, producer, done_flag);
        }
        self.sort_nodes(schedule, &mut producers);

        /* Sum output and peak stack usage of producers. */
        let mut output_size = 0;
        let mut peak_size = 0;
        for &producer in &producers {
            peak_size = max(
                peak_size,
                output_size + self.current_sethi_ullman_number(schedule, producer),
            );
            output_size += self.stack_node_output_size(producer);
        }
        peak_size = max(peak_size, output_size + self.stack_node_output_size(node));
        schedule.sethi_ullman_number.insert(node, peak_size);

        peak_size
    }

    fn generate_from(&mut self, schedule: &Schedule, node: usize, state: &mut CompilerState) {
        if state.nodes_done_flag[node] {
            return;
        }
        let mut producers = self.get_producers(node, &state.nodes_done_flag);
        self.sort_nodes(schedule, &mut producers);
        for producer in producers {
            self.generate_from(schedule, producer, state);
        }
        self.generate_node(node, &state.nodes_done);
        state.nodes_done.insert(node);
        state.nodes_done_flag[node] = true;
    }

    fn generate_closure_node(&mut self, node: usize, state: &mut CompilerState) {
        /* Skip generating closure that are not supported or needed for a particular
         * type of shader. For example a BSDF in a volume shader. */
        let n = self.graph.node(node);
        let class = n.class.clone_class();
        let node_feature = class.get_feature(n);
        if (state.node_feature_mask & node_feature) != node_feature {
            return;
        }

        /* execute dependencies for closure */
        for index in 0..n.inputs.len() {
            let input = InputRef {
                parent: node,
                index,
            };
            if self.graph.link(input).is_some() {
                let mut dependencies = ShaderNodeSet::new();
                self.find_dependencies(&mut dependencies, &state.nodes_done, input, None);
                self.generate_svm_nodes(&dependencies, state);
            }
        }

        /* closure mix weight */
        let weight_name = if self.current_type == SHADER_TYPE_VOLUME {
            "VolumeMixWeight"
        } else {
            "SurfaceMixWeight"
        };

        self.mix_weight_offset = match self.graph.find_input(node, weight_name) {
            Some(weight_in)
                if self.graph.link(weight_in).is_some()
                    || self.graph.get_float(weight_in) != 1.0 =>
            {
                self.stack_assign(weight_in)
            }
            _ => SVM_STACK_INVALID,
        };

        /* compile closure itself */
        self.generate_node(node, &state.nodes_done);

        self.mix_weight_offset = SVM_STACK_INVALID;

        if self.current_type == SHADER_TYPE_SURFACE {
            let n = self.graph.node(node);
            if class.has_surface_transparent(n) {
                self.current_shader.has_surface_transparent = true;
            }
            if class.has_surface_bssrdf(n) {
                self.current_shader.has_surface_bssrdf = true;
                if class.has_bssrdf_bump(&self.graph, n) {
                    self.current_shader.has_bssrdf_bump = true;
                }
            }
            if class.has_bump(&self.graph, n) {
                self.current_shader.has_bump_from_surface = true;
            }
            if class.has_dispersion(n) {
                self.current_shader.has_dispersion = true;
            }
        }
    }

    fn generated_shared_closure_nodes(
        &mut self,
        root_node: usize,
        node: usize,
        state: &mut CompilerState,
        shared: &ShaderNodeSet,
    ) {
        if shared.contains(&node) {
            self.generate_multi_closure(root_node, node, state);
        } else {
            for index in 0..self.graph.node(node).inputs.len() {
                let input = self.graph.socket(InputRef {
                    parent: node,
                    index,
                });
                if input.type_() == Type::CLOSURE
                    && let Some(link) = input.link
                {
                    self.generated_shared_closure_nodes(root_node, link.parent, state, shared);
                }
            }
        }
    }

    fn find_aov_nodes_and_dependencies(&self, state: &mut CompilerState) {
        for node in self.graph.nodes() {
            if let Some(aov_node) = node.class.downcast_ref::<OutputAOVNode>()
                && aov_node.offset >= 0
            {
                state.aov_nodes.insert(node.id);
                for index in 0..node.inputs.len() {
                    let input = InputRef {
                        parent: node.id,
                        index,
                    };
                    self.find_dependencies(&mut state.aov_nodes, &state.nodes_done, input, None);
                }
            }
        }
    }

    fn generate_multi_closure(&mut self, root_node: usize, node: usize, state: &mut CompilerState) {
        /* only generate once */
        if !state.closure_done.insert(node) {
            return;
        }

        if self.graph.node(node).special_type() == ShaderNodeSpecialType::CombineClosure {
            /* weighting is already taken care of in ShaderGraph::transform_multi_closure */
            let cl1in = self.graph.input(node, "Closure1");
            let cl2in = self.graph.input(node, "Closure2");
            let facin = self
                .graph
                .find_input(node, "Fac")
                .filter(|facin| self.graph.link(*facin).is_some());
            let closure1 = self.graph.link(cl1in).map(|link| link.parent);
            let closure2 = self.graph.link(cl2in).map(|link| link.parent);

            /* skip empty mix/add closure nodes */
            if closure1.is_none() && closure2.is_none() {
                return;
            }

            if let Some(facin) = facin {
                /* mix closure: generate instructions to compute mix weight */
                let mut dependencies = ShaderNodeSet::new();
                self.find_dependencies(&mut dependencies, &state.nodes_done, facin, None);
                self.generate_svm_nodes(&dependencies, state);

                /* execute shared dependencies. this is needed to allow skipping
                 * of zero weight closures and their dependencies later, so we
                 * ensure that they only skip dependencies that are unique to them */
                let mut cl1deps = ShaderNodeSet::new();
                let mut cl2deps = ShaderNodeSet::new();

                self.find_dependencies(&mut cl1deps, &state.nodes_done, cl1in, None);
                self.find_dependencies(&mut cl2deps, &state.nodes_done, cl2in, None);

                let mut shareddeps: ShaderNodeSet =
                    cl1deps.intersection(&cl2deps).copied().collect();

                /* it's possible some nodes are not shared between this mix node
                 * inputs, but still needed to be always executed, this mainly
                 * happens when a node of current subbranch is used by a parent
                 * node or so */
                if root_node != node {
                    for index in 0..self.graph.node(root_node).inputs.len() {
                        let input = InputRef {
                            parent: root_node,
                            index,
                        };
                        let mut rootdeps = ShaderNodeSet::new();
                        self.find_dependencies(&mut rootdeps, &state.nodes_done, input, Some(node));
                        shareddeps.extend(rootdeps.intersection(&cl1deps));
                        shareddeps.extend(rootdeps.intersection(&cl2deps));
                    }
                }

                /* For dependencies AOV nodes, prevent them from being categorized
                 * as exclusive deps of one or the other closure, since the need to
                 * execute them for AOV writing is not dependent on the closure
                 * weights. */
                shareddeps.extend(state.aov_nodes.intersection(&cl1deps));
                shareddeps.extend(state.aov_nodes.intersection(&cl2deps));

                if !shareddeps.is_empty() {
                    for closure in [closure1, closure2].into_iter().flatten() {
                        self.generated_shared_closure_nodes(root_node, closure, state, &shareddeps);
                    }

                    self.generate_svm_nodes(&shareddeps, state);
                }

                /* generate instructions for input closure 1 and 2 */
                for (closure, jump) in [(closure1, NODE_JUMP_IF_ONE), (closure2, NODE_JUMP_IF_ZERO)]
                {
                    let Some(closure) = closure else { continue };
                    /* Add instruction to skip closure and its dependencies if mix
                     * weight is zero. */
                    let node_start = self.current_svm_nodes.len();
                    let stack_offset = self.stack_assign(facin);
                    /* SVMNodeJumpIfZero has the same fields. */
                    let data = SVMNodeJumpIfOne {
                        jump_offset: 0,
                        stack_offset,
                        ..Default::default()
                    };
                    self.add_node_plain(jump, &data);

                    self.generate_multi_closure(root_node, closure, state);

                    /* Fill in jump instruction location to be after closure. */
                    let jump_node_size = 1 + words::<SVMNodeJumpIfOne>();
                    self.current_svm_nodes[node_start + 1] =
                        (self.current_svm_nodes.len() - (node_start + jump_node_size)) as i32;
                }

                /* unassign */
                self.graph.socket_mut(facin).stack_offset = SVM_STACK_INVALID;
            } else {
                /* execute closures and their dependencies, no runtime checks
                 * to skip closures here because was already optimized due to
                 * fixed weight or add closure that always needs both */
                for closure in [closure1, closure2].into_iter().flatten() {
                    self.generate_multi_closure(root_node, closure, state);
                }
            }
        } else {
            self.generate_closure_node(node, state);
        }

        state.nodes_done.insert(node);
        state.nodes_done_flag[node] = true;
    }

    fn mark_nodes_requiring_derivatives(&mut self, type_: ShaderType) {
        if type_ == SHADER_TYPE_VOLUME {
            /* Only support derivatives for surface for now. */
            return;
        }
        let mut traverse_queue = VecDeque::new();
        let mut scheduled = ShaderNodeSet::new();
        /* Check if texture nodes need derivatives. */
        for node in self.graph.node_ids() {
            let class = self.graph.node(node).class.clone_class();
            if class.is_texture_node_and_needs_derivatives(self, node) {
                traverse_queue.push_back(node);
                scheduled.insert(node);
            }
        }
        /* Mark all ancestors of texture nodes as requiring derivatives, if the texture nodes themselves
         * need derivatives. */
        while let Some(node) = traverse_queue.pop_front() {
            self.graph.node_mut(node).need_derivatives = true;
            for link in self
                .graph
                .node(node)
                .inputs
                .iter()
                .filter_map(|input| input.link)
            {
                if scheduled.insert(link.parent) {
                    traverse_queue.push_back(link.parent);
                }
            }
        }
    }

    /// Node may look up a texture tile that is not loaded yet, and abort shading.
    fn node_may_cache_miss(node: &ShaderNode) -> bool {
        node.special_type() == ShaderNodeSpecialType::ImageSlot
            || node.class.downcast_ref::<SkyTextureNode>().is_some()
    }

    fn compile_type(&mut self, type_: ShaderType) {
        /* Converting a shader graph into svm_nodes that can be executed
         * sequentially on the virtual machine is fairly simple. We can keep
         * looping over nodes and each time all the inputs of a node are
         * ready, we add svm_nodes for it that read the inputs from the
         * stack and write outputs back to the stack.
         *
         * With the SVM, we always sample only a single closure. We can think
         * of all closures nodes as a binary tree with mix closures as inner
         * nodes and other closures as leafs. The SVM will traverse that tree,
         * each time deciding to go left or right depending on the mix weights,
         * until a closure is found.
         *
         * We only execute nodes that are needed for the mix weights and chosen
         * closure.
         */

        self.current_type = type_;

        /* get input in output node */
        let clin = self.graph.input(
            ShaderGraph::OUTPUT,
            match type_ {
                SHADER_TYPE_SURFACE => "Surface",
                SHADER_TYPE_VOLUME => "Volume",
                SHADER_TYPE_DISPLACEMENT => "Displacement",
                SHADER_TYPE_BUMP => "Normal",
                _ => panic!("no such type of shader"),
            },
        );
        let clin_link = self.graph.link(clin);

        /* clear all compiler state */
        self.active_stack = [0; SVM_STACK_SIZE];
        self.current_svm_nodes.clear();

        for node in self.graph.nodes_mut() {
            node.added_to_svm = false;
            for input in &mut node.inputs {
                input.stack_offset = SVM_STACK_INVALID;
            }
            for output in &mut node.outputs {
                output.stack_offset = SVM_STACK_INVALID;
            }
        }

        let is_used = self.current_shader.is_used();
        if is_used {
            self.mark_nodes_requiring_derivatives(type_);
        }

        /* for the bump shader we need add a node to store the shader state */
        let need_bump_state =
            type_ == SHADER_TYPE_BUMP && self.current_shader.displacement_method == DISPLACE_BOTH;
        if need_bump_state {
            self.bump_state_offset = self.stack_find_offset_size(SVM_BUMP_EVAL_STATE_SIZE as i32);
            let data = SVMNodeEnterBumpEval {
                state_offset: self.bump_state_offset,
                ..Default::default()
            };
            self.add_node_plain(NODE_ENTER_BUMP_EVAL, &data);
        }

        if is_used {
            let mut state = CompilerState {
                nodes_done: ShaderNodeSet::new(),
                closure_done: ShaderNodeSet::new(),
                aov_nodes: ShaderNodeSet::new(),
                nodes_done_flag: vec![false; self.graph.num_node_ids()],
                node_feature_mask: 0,
            };

            match type_ {
                /* generate surface shader */
                SHADER_TYPE_SURFACE => {
                    self.find_aov_nodes_and_dependencies(&mut state);
                    if self.current_shader.has_surface {
                        state.node_feature_mask = KERNEL_FEATURE_NODE_MASK_SURFACE;
                    }
                }
                /* generate volume shader */
                SHADER_TYPE_VOLUME => {
                    if self.current_shader.has_volume {
                        state.node_feature_mask = KERNEL_FEATURE_NODE_MASK_VOLUME;
                    }
                }
                /* generate displacement shader */
                SHADER_TYPE_DISPLACEMENT => {
                    if self.current_shader.has_displacement {
                        state.node_feature_mask = KERNEL_FEATURE_NODE_MASK_DISPLACEMENT;
                    }
                }
                /* generate bump shader */
                _ => {
                    if clin_link.is_some() {
                        state.node_feature_mask = KERNEL_FEATURE_NODE_MASK_BUMP;
                    }
                }
            }

            if let Some(link) = clin_link {
                self.generate_multi_closure(link.parent, link.parent, &mut state);
            }

            /* compile output node */
            self.current_node = Some(ShaderGraph::OUTPUT);
            let output = self.graph.output_node().class.clone_class();
            output.compile(self);
            self.current_node = None;

            if !state.aov_nodes.is_empty() {
                /* AOV passes are only written if the object is directly visible, so
                 * there is no point in evaluating all the nodes generated only for the
                 * AOV outputs if that's not the case. Therefore, we insert
                 * NODE_AOV_START into the shader before the AOV-only nodes are
                 * generated which tells the kernel that it can stop evaluation
                 * early if AOVs will not be written. */
                self.add_node_type(NODE_AOV_START);

                /* Generate image lookups for AOVs before any AOV output, so that a texture
                 * cache miss is detected before AOVs are written. Otherwise AOVs written
                 * before the miss would be written again when shading is retried. Other
                 * nodes are generated together with their AOV output, to keep their
                 * results from occupying stack space until all AOVs are written. */
                let mut image_dependencies = ShaderNodeSet::new();
                for &node in &state.aov_nodes {
                    let n = self.graph.node(node);
                    if Self::node_may_cache_miss(n) {
                        for index in 0..n.inputs.len() {
                            let input = InputRef {
                                parent: node,
                                index,
                            };
                            self.find_dependencies(
                                &mut image_dependencies,
                                &state.nodes_done,
                                input,
                                None,
                            );
                        }
                        image_dependencies.insert(node);
                    }
                }
                if !image_dependencies.is_empty() {
                    self.generate_svm_nodes(&image_dependencies, &mut state);
                }
                let aov_nodes = state.aov_nodes.clone();
                self.generate_svm_nodes(&aov_nodes, &mut state);
            }
        }

        /* add node to restore state after bump shader has finished */
        if need_bump_state {
            let data = SVMNodeLeaveBumpEval {
                state_offset: self.bump_state_offset,
                ..Default::default()
            };
            self.add_node_plain(NODE_LEAVE_BUMP_EVAL, &data);
            self.bump_state_offset = SVM_STACK_INVALID;
        }

        /* if compile failed, generate empty shader */
        if self.compile_failed {
            self.current_svm_nodes.clear();
            self.compile_failed = false;
        }

        /* for bump shaders we fall thru to the surface shader, but if this is any other kind of shader
         * it ends here */
        if type_ != SHADER_TYPE_BUMP {
            self.add_node_type(NODE_END);
        }
    }

    fn compile(&mut self) -> (Vec<i32>, Summary) {
        self.add_node_plain(NODE_SHADER_JUMP, &SVMNodeShaderJump::default());
        let mut svm_nodes = std::mem::take(&mut self.current_svm_nodes);
        let start_num_svm_nodes = svm_nodes.len();

        let has_bump_from_displacement = self.current_shader.has_bump_from_displacement;

        /* generate bump shader */
        if has_bump_from_displacement {
            self.compile_type(SHADER_TYPE_BUMP);
            svm_nodes[1] = svm_nodes.len() as i32;
            svm_nodes.extend_from_slice(&self.current_svm_nodes);
        }

        /* generate surface shader */
        self.compile_type(SHADER_TYPE_SURFACE);
        /* only set jump offset if there's no bump shader, as the bump shader will fall thru to this
         * one if it exists */
        if !has_bump_from_displacement {
            svm_nodes[1] = svm_nodes.len() as i32;
        }
        svm_nodes.extend_from_slice(&self.current_svm_nodes);

        /* generate volume shader */
        self.compile_type(SHADER_TYPE_VOLUME);
        svm_nodes[2] = svm_nodes.len() as i32;
        svm_nodes.extend_from_slice(&self.current_svm_nodes);

        /* generate displacement shader */
        self.compile_type(SHADER_TYPE_DISPLACEMENT);
        svm_nodes[3] = svm_nodes.len() as i32;
        svm_nodes.extend_from_slice(&self.current_svm_nodes);

        let name = &self.current_shader.node.name;
        /* They stay in the graph: a scene that is updated once more is refused once more. */
        let mut errors: Vec<String> =
            self.graph.warnings.iter().map(|w| format!("{w} (shader \"{name}\")")).collect();
        if self.too_big {
            errors.push(format!(
                "Shader graph: out of SVM stack space, shader \"{name}\" too big."
            ));
        }

        /* Fill in summary information. */
        let summary = Summary {
            peak_stack_usage: self.max_stack_use,
            num_svm_nodes: svm_nodes.len() - start_num_svm_nodes,
            too_big: self.too_big,
            errors,
        };

        (svm_nodes, summary)
    }
}

/// For `generate_svm_nodes`, by number of the node.
#[derive(Default)]
struct Schedule {
    num_consumers: HashMap<usize, usize>,
    sethi_ullman_number: HashMap<usize, i32>,
}

fn svm_node_type_with_derivatives(type_: ShaderNodeType) -> ShaderNodeType {
    match type_ {
        NODE_GEOMETRY => NODE_GEOMETRY_DERIVATIVE,
        NODE_CONVERT => NODE_CONVERT_DERIVATIVE,
        NODE_TEX_COORD => NODE_TEX_COORD_DERIVATIVE,
        NODE_VALUE_F => NODE_VALUE_F_DERIVATIVE,
        NODE_VALUE_V => NODE_VALUE_V_DERIVATIVE,
        NODE_ATTR => NODE_ATTR_DERIVATIVE,
        NODE_TEX_IMAGE => NODE_TEX_IMAGE_DERIVATIVE,
        NODE_TEX_IMAGE_BOX => NODE_TEX_IMAGE_BOX_DERIVATIVE,
        NODE_VECTOR_MATH => NODE_VECTOR_MATH_DERIVATIVE,
        NODE_TEXTURE_MAPPING => NODE_TEXTURE_MAPPING_DERIVATIVE,
        NODE_MAPPING => NODE_MAPPING_DERIVATIVE,
        NODE_TEX_ENVIRONMENT => NODE_TEX_ENVIRONMENT_DERIVATIVE,
        NODE_TANGENT => NODE_TANGENT_DERIVATIVE,
        NODE_SEPARATE_VECTOR => NODE_SEPARATE_VECTOR_DERIVATIVE,
        NODE_COMBINE_VECTOR => NODE_COMBINE_VECTOR_DERIVATIVE,
        NODE_GET_VECTOR_COMPONENT => NODE_GET_VECTOR_COMPONENT_DERIVATIVE,
        type_ => type_,
    }
}
