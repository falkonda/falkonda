/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/shader_graph.h` and `scene/shader_graph.cpp`.
//!
//! Pointers between nodes are numbers here. A graph keeps its nodes in a list in which a node stays at the place given by
//! its `id`; removed nodes leave an empty place. So going through the list meets the nodes in the same order as in the
//! original, where new nodes also come last.
//!
//! What a node is (its sockets, how it is simplified and compiled) is its class, a struct with the trait
//! [`ShaderNodeClass`] (`shader_nodes.rs`). Functions that change the graph get the graph and the number of the node, and a
//! copy of the class to read from; what they change of the class they change in the graph ([`ShaderGraph::get_mut`]).

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write;
use std::sync::Arc;

use render_kernel::features::*;
use render_kernel::svm::types::*;
use render_kernel::types::{
    ATTR_STD_GENERATED, ATTR_STD_GENERATED_TRANSFORM, ATTR_STD_UV, MAX_CLOSURE,
    MAX_VOLUME_STACK_SIZE,
};
use render_math::*;

use super::attribute::AttributeRequestSet;
use super::constant_fold::ConstantFolder;
use super::shader_nodes::*;
use super::svm::SVMCompiler;
use crate::graph::{Node, NodeType, SocketType, Type, UString, Value, ValueRef};

/// Bump
///
/// For bump mapping, a node may be evaluated multiple times, using different samples to reconstruct the normal, this
/// indicates the sample position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderBump {
    None,
    Center,
    Dx,
    Dy,
}

/// Identifiers for some special node types that the graph treats in its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderNodeSpecialType {
    None,
    Proxy,
    Autoconvert,
    Geometry,
    ImageSlot,
    Closure,
    CombineClosure,
    Output,
    Bump,
    OutputAov,
    LightPath,
    SceneTime,
}

/// Which input of a graph: number of the node and number of the input within the node. In place of `ShaderInput *`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InputRef {
    pub parent: usize,
    pub index: usize,
}

/// Which output of a graph. In place of `ShaderOutput *`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutputRef {
    pub parent: usize,
    pub index: usize,
}

/// Input
///
/// Input socket for a shader node. May be linked to an output or not. If not linked, it will either get a fixed default
/// value, or e.g. a texture coordinate.
#[derive(Clone, Debug)]
pub struct ShaderInput {
    pub socket_type: Arc<SocketType>,
    /// for SVM compiler
    pub stack_offset: SVMStackOffset,
    pub link: Option<OutputRef>,
    /// Keeps track of whether a constant was folded in this socket, to avoid over-optimizing when the link is null.
    pub constant_folded_in: bool,
}

impl ShaderInput {
    pub fn name(&self) -> &UString {
        &self.socket_type.ui_name
    }
    pub fn type_(&self) -> Type {
        self.socket_type.type_
    }
    pub fn flags(&self) -> i32 {
        self.socket_type.flags
    }
}

/// Output
///
/// Output socket for a shader node.
#[derive(Clone, Debug)]
pub struct ShaderOutput {
    pub socket_type: Arc<SocketType>,
    /// for SVM compiler
    pub stack_offset: SVMStackOffset,
    pub links: Vec<InputRef>,
}

impl ShaderOutput {
    pub fn new(socket_type: Arc<SocketType>) -> Self {
        ShaderOutput {
            socket_type,
            stack_offset: SVM_STACK_INVALID,
            links: Vec::new(),
        }
    }
    pub fn name(&self) -> &UString {
        &self.socket_type.ui_name
    }
    pub fn type_(&self) -> Type {
        self.socket_type.type_
    }
}

/// What a node needs to know about the shader it is in, to say which attributes it wants.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShaderUse {
    pub has_surface: bool,
    pub has_displacement: bool,
    pub has_volume_connected: bool,
}

impl ShaderUse {
    /// Return true when either of the surface or displacement socket of the output node is linked. This should be used to
    /// ensure that surface attributes are also requested even when only the displacement socket is linked.
    pub fn has_surface_link(&self) -> bool {
        self.has_surface || self.has_displacement
    }
}

/// What simplifying a graph needs of the scene.
pub trait GraphScene {
    /// `ShaderManager::linear_rgb_to_gray`
    fn linear_rgb_to_gray(&self, c: Float3) -> f32;
    /// `ShaderManager::rec709_to_scene_linear`
    fn rec709_to_scene_linear(&self, c: Float3) -> Float3;
    /// `Film::get_aov_offset`: place of the pass with this name, and whether it is a colour. `None` if there is no such pass.
    fn get_aov_offset(&self, name: &str) -> Option<(i32, bool)>;
}

/// Copying a class behind a pointer. Every class with `Clone` has it.
pub trait CloneClass {
    fn clone_class(&self) -> Box<dyn ShaderNodeClass>;
}

impl<T: ShaderNodeClass + Clone> CloneClass for T {
    fn clone_class(&self) -> Box<dyn ShaderNodeClass> {
        Box::new(self.clone())
    }
}

/// The virtual functions of `ShaderNode` and of the classes derived from it. `node` is the node of this class: its sockets
/// with their links.
#[allow(unused_variables)]
pub trait ShaderNodeClass: Node + CloneClass {
    fn attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
        node.default_attributes(shader, attributes);
    }
    fn global_attributes(
        &self,
        node: &ShaderNode,
        shader: ShaderUse,
        attributes: &mut AttributeRequestSet,
    ) {
    }

    /// Writes the node with `compiler`, whose `current_node` it is.
    fn compile(&self, compiler: &mut SVMCompiler);

    /// Expand node into additional nodes.
    fn expand(&self, graph: &mut ShaderGraph, node: usize) {}

    /* ** Node optimization ** */

    /// Check whether the node can be replaced with single constant.
    fn constant_fold(&self, folder: &mut ConstantFolder) {}

    /// Simplify settings used by artists to the ones which are simpler to evaluate in the kernel but keep the final result
    /// unchanged.
    fn simplify_settings(&self, graph: &mut ShaderGraph, node: usize, scene: &dyn GraphScene) {}

    fn has_surface_emission(&self, node: &ShaderNode) -> bool {
        false
    }
    fn has_surface_transparent(&self, node: &ShaderNode) -> bool {
        false
    }
    fn has_surface_bssrdf(&self, node: &ShaderNode) -> bool {
        false
    }
    fn has_dispersion(&self, node: &ShaderNode) -> bool {
        false
    }
    fn has_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        false
    }
    fn has_bssrdf_bump(&self, graph: &ShaderGraph, node: &ShaderNode) -> bool {
        false
    }
    fn has_spatial_varying(&self) -> bool {
        false
    }
    fn has_attribute_dependency(&self) -> bool {
        false
    }
    fn has_volume_support(&self) -> bool {
        false
    }
    /// If there is an implicit volume created by transmission depth.
    fn has_implicit_volume(&self, node: &ShaderNode) -> bool {
        false
    }
    /// True if the node only multiplies or adds a constant values.
    fn is_linear_operation(&self, node: &ShaderNode) -> bool {
        false
    }
    fn shader_node_type(&self, node: &ShaderNode) -> ShaderNodeType {
        NODE_NONE
    }
    /// For nodes with images, which get their image slot here. `compiler.current_node` is not set.
    fn is_texture_node_and_needs_derivatives(
        &self,
        compiler: &mut SVMCompiler,
        node: usize,
    ) -> bool {
        false
    }
    fn special_type(&self) -> ShaderNodeSpecialType {
        ShaderNodeSpecialType::None
    }
    /// Outputs of this one node, besides those of its type.
    fn extra_outputs(&self) -> Vec<Arc<SocketType>> {
        Vec::new()
    }

    /// Node feature are used to disable huge nodes inside the group, so it's possible to disable huge nodes inside of the
    /// required nodes group.
    fn get_feature(&self, node: &ShaderNode) -> u64 {
        node.default_feature()
    }

    /// Get closure ID to which the node compiles into.
    fn get_closure_type(&self) -> ClosureType {
        CLOSURE_NONE_ID
    }

    /// Check whether settings of the node equals to another one.
    ///
    /// This is mainly used to check whether two nodes can be merged together. Meaning, runtime stuff like node id and
    /// unbound slots will be ignored for comparison.
    fn equals(&self, node: &ShaderNode, other: &ShaderNode) -> bool {
        node.default_equals(other)
    }
}

impl Clone for Box<dyn ShaderNodeClass> {
    fn clone(&self) -> Self {
        (**self).clone_class()
    }
}

impl dyn ShaderNodeClass {
    pub fn downcast_ref<T: ShaderNodeClass>(&self) -> Option<&T> {
        (self as &dyn Any).downcast_ref()
    }
    pub fn downcast_mut<T: ShaderNodeClass>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut()
    }
}

/// Node
///
/// Shader node in graph, with input and output sockets.
#[derive(Clone)]
pub struct ShaderNode {
    pub class: Box<dyn ShaderNodeClass>,
    pub inputs: Vec<ShaderInput>,
    pub outputs: Vec<ShaderOutput>,

    /// place in the list of nodes of the graph
    pub id: usize,
    /// for bump mapping utility
    pub bump: ShaderBump,
    pub bump_filter_width: f32,
    /// Helps to avoid adding input link to the node after the node is already added to SVM.
    pub added_to_svm: bool,
    pub need_derivatives: bool,
}

impl ShaderNode {
    fn new(class: Box<dyn ShaderNodeClass>, id: usize) -> Self {
        let node_type = class.node_type();
        let inputs = node_type
            .inputs
            .iter()
            .filter(|socket| socket.flags & SocketType::LINKABLE != 0)
            .map(|socket| ShaderInput {
                socket_type: socket.clone(),
                stack_offset: SVM_STACK_INVALID,
                link: None,
                constant_folded_in: false,
            })
            .collect();
        let outputs = node_type
            .outputs
            .iter()
            .cloned()
            .chain(class.extra_outputs())
            .map(ShaderOutput::new)
            .collect();
        ShaderNode {
            class,
            inputs,
            outputs,
            id,
            bump: ShaderBump::None,
            bump_filter_width: 0.0,
            added_to_svm: false,
            need_derivatives: false,
        }
    }

    pub fn node_type(&self) -> &'static NodeType {
        self.class.node_type()
    }

    pub fn special_type(&self) -> ShaderNodeSpecialType {
        self.class.special_type()
    }

    /// The input with this name for people.
    pub fn input(&self, name: &str) -> Option<&ShaderInput> {
        self.inputs.iter().find(|socket| *socket.name() == name)
    }

    pub fn output(&self, name: &str) -> Option<&ShaderOutput> {
        self.outputs.iter().find(|socket| *socket.name() == name)
    }

    /// Whether the input with this name has a link. The node must have the input.
    pub fn is_linked(&self, name: &str) -> bool {
        self.input(name)
            .unwrap_or_else(|| panic!("{} has no input {name}", self.class.name()))
            .link
            .is_some()
    }

    /// Whether anything uses the output with this name.
    pub fn is_used(&self, name: &str) -> bool {
        !self
            .output(name)
            .unwrap_or_else(|| panic!("{} has no output {name}", self.class.name()))
            .links
            .is_empty()
    }

    /// `ShaderNode::attributes`
    pub fn default_attributes(&self, shader: ShaderUse, attributes: &mut AttributeRequestSet) {
        for input in &self.inputs {
            if input.link.is_none() {
                if input.flags() & SocketType::LINK_TEXTURE_GENERATED != 0 {
                    if shader.has_surface_link() {
                        attributes.add(ATTR_STD_GENERATED);
                    }
                    if shader.has_volume_connected {
                        attributes.add(ATTR_STD_GENERATED_TRANSFORM);
                    }
                } else if input.flags() & SocketType::LINK_TEXTURE_UV != 0
                    && shader.has_surface_link()
                {
                    attributes.add(ATTR_STD_UV);
                }
            }
        }
    }

    /// Value of the input at this place, for when it is not linked.
    pub fn input_value(&self, index: usize) -> ValueRef<'_> {
        self.class.get_value(self.inputs[index].socket_type.index)
    }

    pub fn get_float(&self, index: usize) -> f32 {
        match self.input_value(index) {
            ValueRef::Float(value) => value,
            value => panic!("not a number: {value:?}"),
        }
    }

    /// `ShaderNode::get_feature`
    pub fn default_feature(&self) -> u64 {
        if self.bump == ShaderBump::None {
            0
        } else {
            KERNEL_FEATURE_NODE_BUMP
        }
    }

    /// `ShaderNode::equals`
    pub fn default_equals(&self, other: &ShaderNode) -> bool {
        if self.node_type() != other.node_type() || self.bump != other.bump {
            return false;
        }

        assert!(self.inputs.len() == other.inputs.len());

        /* Compare unlinkable sockets */
        for socket in &self.node_type().inputs {
            if socket.flags & SocketType::LINKABLE == 0
                && !self.class.equals_value(&*other.class, socket)
            {
                return false;
            }
        }

        /* Compare linkable input sockets */
        for (input_a, input_b) in self.inputs.iter().zip(&other.inputs) {
            match (input_a.link, input_b.link) {
                /* Unconnected inputs are expected to have the same value. */
                (None, None) => {
                    if !self.class.equals_value(&*other.class, &input_a.socket_type) {
                        return false;
                    }
                }
                /* Expect links are to come from the same exact socket. */
                (Some(a), Some(b)) => {
                    if a != b {
                        return false;
                    }
                }
                /* One socket has a link and another has not, inputs can't be considered equal. */
                _ => return false,
            }
        }

        true
    }

    fn inputs_have_links(&self) -> bool {
        self.inputs.iter().any(|i| i.link.is_some())
    }

    fn inputs_traversed(&self, done: &ShaderNodeSet) -> bool {
        self.inputs
            .iter()
            .all(|i| i.link.is_none_or(|link| done.contains(&link.parent)))
    }
}

/// Nodes by `id`, in ascending order.
pub type ShaderNodeSet = BTreeSet<usize>;
pub type ShaderNodeMap = BTreeMap<usize, usize>;

/// Graph
///
/// Shader graph of nodes. Also does graph manipulations for default inputs, bump mapping from displacement, and possibly
/// other things in the future.
#[derive(Clone)]
pub struct ShaderGraph {
    nodes: Vec<Option<ShaderNode>>,
    pub finalized: bool,
    pub simplified: bool,
    /// If shader nodes has volume node created from a surface BSDF, and the surface output is already connected to the
    /// volume input.
    pub interior_medium_connected: bool,
    pub displacement_hash: String,
    /// Links that could not be made. The original writes them to its log.
    pub warnings: Vec<String>,
}

impl Default for ShaderGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl ShaderGraph {
    pub fn new() -> Self {
        let mut graph = ShaderGraph {
            nodes: Vec::new(),
            finalized: false,
            simplified: false,
            interior_medium_connected: false,
            displacement_hash: String::new(),
            warnings: Vec::new(),
        };
        graph.create_node(OutputNode::default());
        graph
    }

    /* Nodes. */

    fn add_node(&mut self, class: Box<dyn ShaderNodeClass>) -> usize {
        assert!(!self.finalized || self.nodes.is_empty());
        self.simplified = false;
        let id = self.nodes.len();
        self.nodes.push(Some(ShaderNode::new(class, id)));
        id
    }

    /// Adds a node and returns its number.
    pub fn create_node(&mut self, class: impl ShaderNodeClass) -> usize {
        self.add_node(Box::new(class))
    }

    /// Adds a node that came out of the list of classes (`shader_nodes::create`).
    pub fn create_node_boxed(&mut self, class: Box<dyn ShaderNodeClass>) -> usize {
        self.add_node(class)
    }

    /// How many numbers are in use: every `id` is below.
    pub fn num_node_ids(&self) -> usize {
        self.nodes.len()
    }

    pub fn nodes(&self) -> impl Iterator<Item = &ShaderNode> {
        self.nodes.iter().flatten()
    }

    pub fn nodes_mut(&mut self) -> impl Iterator<Item = &mut ShaderNode> {
        self.nodes.iter_mut().flatten()
    }

    pub fn node_ids(&self) -> Vec<usize> {
        self.nodes().map(|n| n.id).collect()
    }

    pub fn node(&self, id: usize) -> &ShaderNode {
        self.nodes[id].as_ref().expect("the node was removed")
    }

    pub fn node_mut(&mut self, id: usize) -> &mut ShaderNode {
        self.nodes[id].as_mut().expect("the node was removed")
    }

    /// The node as what it is, `None` if it is of another class.
    pub fn get<T: ShaderNodeClass>(&self, id: usize) -> Option<&T> {
        self.node(id).class.downcast_ref()
    }

    pub fn get_mut<T: ShaderNodeClass>(&mut self, id: usize) -> &mut T {
        self.node_mut(id)
            .class
            .downcast_mut()
            .expect("a node of this class")
    }

    fn class(&self, id: usize) -> Box<dyn ShaderNodeClass> {
        self.node(id).class.clone_class()
    }

    /// The number of the output node.
    pub const OUTPUT: usize = 0;

    pub fn output_node(&self) -> &ShaderNode {
        self.node(Self::OUTPUT)
    }

    /* Sockets. */

    pub fn find_input(&self, node: usize, name: &str) -> Option<InputRef> {
        self.node(node)
            .inputs
            .iter()
            .position(|socket| *socket.name() == name)
            .map(|index| InputRef {
                parent: node,
                index,
            })
    }

    pub fn find_output(&self, node: usize, name: &str) -> Option<OutputRef> {
        self.node(node)
            .outputs
            .iter()
            .position(|socket| *socket.name() == name)
            .map(|index| OutputRef {
                parent: node,
                index,
            })
    }

    /// The input with this name, which the node must have.
    pub fn input(&self, node: usize, name: &str) -> InputRef {
        self.find_input(node, name)
            .unwrap_or_else(|| panic!("{} has no input {name}", self.node(node).class.name()))
    }

    /// The output with this name, which the node must have.
    pub fn output(&self, node: usize, name: &str) -> OutputRef {
        self.find_output(node, name)
            .unwrap_or_else(|| panic!("{} has no output {name}", self.node(node).class.name()))
    }

    pub fn socket(&self, input: InputRef) -> &ShaderInput {
        &self.node(input.parent).inputs[input.index]
    }

    pub fn socket_mut(&mut self, input: InputRef) -> &mut ShaderInput {
        &mut self.node_mut(input.parent).inputs[input.index]
    }

    pub fn out_socket(&self, output: OutputRef) -> &ShaderOutput {
        &self.node(output.parent).outputs[output.index]
    }

    pub fn out_socket_mut(&mut self, output: OutputRef) -> &mut ShaderOutput {
        &mut self.node_mut(output.parent).outputs[output.index]
    }

    pub fn link(&self, input: InputRef) -> Option<OutputRef> {
        self.socket(input).link
    }

    /// `ShaderInput::set`: the value for when there is no link.
    pub fn set(&mut self, input: InputRef, value: Value) {
        let node = self.node_mut(input.parent);
        node.class.set(&node.inputs[input.index].socket_type, value);
    }

    /// The value of a FLOAT input.
    pub fn get_float(&self, input: InputRef) -> f32 {
        self.node(input.parent)
            .class
            .get_float(&self.socket(input).socket_type)
    }

    pub fn get_float3(&self, input: InputRef) -> Float3 {
        self.node(input.parent)
            .class
            .get_float3(&self.socket(input).socket_type)
    }

    fn inputs_of(&self, node: usize) -> impl Iterator<Item = InputRef> + use<> {
        (0..self.node(node).inputs.len()).map(move |index| InputRef {
            parent: node,
            index,
        })
    }

    fn outputs_of(&self, node: usize) -> impl Iterator<Item = OutputRef> + use<> {
        (0..self.node(node).outputs.len()).map(move |index| OutputRef {
            parent: node,
            index,
        })
    }

    /* Links. */

    pub fn connect(&mut self, from: OutputRef, to: InputRef) {
        assert!(!self.finalized);

        if self.link(to).is_some() {
            self.warnings
                .push("Graph connect: input already connected.".to_string());
            return;
        }

        let (from_type, to_type) = (self.out_socket(from).type_(), self.socket(to).type_());
        if from_type != to_type {
            /* The original crashes, or writes past the stack. */
            if matches!(to_type, Type::BOOLEAN | Type::STRING) {
                self.warnings.push(format!(
                    "Shader graph connect: nothing can be connected to {}.{}, it is a setting",
                    self.node(to.parent).class.name(),
                    self.socket(to).name()
                ));
                return;
            }

            /* can't do automatic conversion from closure */
            if from_type == Type::CLOSURE {
                self.warnings.push(format!(
                    "Shader graph connect: can only connect closure to closure ({}.{} to {}.{})",
                    self.node(from.parent).class.name(),
                    self.out_socket(from).name(),
                    self.node(to.parent).class.name(),
                    self.socket(to).name()
                ));
                return;
            }

            /* add automatic conversion node in case of type mismatch */
            let convert;
            let convert_in;

            if to_type == Type::CLOSURE {
                let mut emission = EmissionNode {
                    from_auto_conversion: true,
                    ..Default::default()
                };
                emission.set_color(one_float3());
                emission.set_strength(1.0);
                convert = self.create_node(emission);
                /* Connect float inputs to Strength to save an additional Value->Color conversion. */
                convert_in = self.input(
                    convert,
                    if from_type == Type::FLOAT {
                        "Strength"
                    } else {
                        "Color"
                    },
                );
            } else {
                convert = self.create_node(ConvertNode::new(from_type, to_type, true));
                convert_in = InputRef {
                    parent: convert,
                    index: 0,
                };
            }

            self.connect(from, convert_in);
            self.connect(
                OutputRef {
                    parent: convert,
                    index: 0,
                },
                to,
            );
        } else {
            /* types match, just connect */
            self.socket_mut(to).link = Some(from);
            self.out_socket_mut(from).links.push(to);
        }
    }

    /// Removes all links of an output.
    pub fn disconnect_output(&mut self, from: OutputRef) {
        assert!(!self.finalized);
        self.simplified = false;
        for to in std::mem::take(&mut self.out_socket_mut(from).links) {
            self.socket_mut(to).link = None;
        }
    }

    /// Removes the link of an input, if it has one.
    pub fn disconnect(&mut self, to: InputRef) {
        assert!(!self.finalized);
        self.simplified = false;
        if let Some(from) = self.socket_mut(to).link.take() {
            self.out_socket_mut(from).links.retain(|link| *link != to);
        }
    }

    /// Disconnect the input with the given name if it is connected. Used to optimize away unused inputs.
    pub fn disconnect_unused_input(&mut self, node: usize, name: &str) {
        if let Some(input) = self.find_input(node, name)
            && self.link(input).is_some()
        {
            self.disconnect(input);
        }
    }

    /// Moves the link of an input to another input, and the value too: `copy` without marking it as changed.
    pub fn relink_input(&mut self, from: InputRef, to: InputRef, copy: bool) {
        if let Some(out) = self.link(from) {
            self.disconnect(from);
            self.connect(out, to);
        }
        let value = self
            .node(from.parent)
            .class
            .get_value(self.socket(from).socket_type.index)
            .to_value();
        if copy {
            let index = self.socket(to).socket_type.index;
            self.node_mut(to.parent).class.put_value(index, value);
        } else {
            self.set(to, value);
        }
    }

    /// Moves the links of an output to another output, or removes them.
    pub fn relink_output(&mut self, from: OutputRef, to: Option<OutputRef>) {
        /* Copy because disconnect modifies this list. */
        let outputs = self.out_socket(from).links.clone();
        for sock in outputs {
            self.disconnect(sock);
            if let Some(to) = to {
                self.connect(to, sock);
            }
        }
    }

    /// Takes a node out of the way: its inputs lose their links, the links of `from` go to `to`.
    pub fn relink_node(&mut self, node: usize, from: OutputRef, to: Option<OutputRef>) {
        self.simplified = false;

        /* Copy because disconnect modifies this list */
        let outputs = self.out_socket(from).links.clone();

        /* Bypass node by moving all links from "from" to "to" */
        for sock in self.inputs_of(node) {
            if self.link(sock).is_some() {
                self.disconnect(sock);
            }
        }

        for sock in outputs {
            self.disconnect(sock);
            if let Some(to) = to {
                self.connect(to, sock);
            }
        }
    }

    pub fn simplify(&mut self, scene: &dyn GraphScene) {
        if !self.simplified {
            self.expand();
            self.default_inputs();
            self.clean(scene);
            self.refine_bump_nodes();

            self.simplified = true;
        }
    }

    pub(super) fn has_aov_output(&self) -> bool {
        self.nodes().any(|node| node.special_type() == ShaderNodeSpecialType::OutputAov)
    }

    pub fn finalize(&mut self, scene: &dyn GraphScene, do_bump: bool, bump_in_object_space: bool) {
        /* before compiling, the shader graph may undergo a number of modifications.
         * currently we set default geometry shader inputs, and create automatic bump
         * from displacement. a graph can be finalized only once, and should not be
         * modified afterwards. */

        if !self.finalized {
            self.simplify(scene);

            if do_bump {
                self.bump_from_displacement(bump_in_object_space);
            }

            /* todo: make this work when surface and volume closures are tangled up */

            if let Some(surface) = self.link(self.input(Self::OUTPUT, "Surface")) {
                self.transform_multi_closure(surface.parent, None, false);
            }
            if let Some(volume) = self.link(self.input(Self::OUTPUT, "Volume")) {
                self.transform_multi_closure(volume.parent, None, true);
            }

            self.finalized = true;
        }
    }

    pub(super) fn find_dependencies(&self, dependencies: &mut ShaderNodeSet, input: InputRef) {
        /* Find all nodes that this input depends on directly and indirectly. The original calls itself, and would never come
         * back from a graph with a cycle. */
        let mut stack = vec![input];
        while let Some(input) = stack.pop() {
            if let Some(link) = self.link(input)
                && dependencies.insert(link.parent)
            {
                stack.extend(self.inputs_of(link.parent));
            }
        }
    }

    /// Copy a set of nodes, and the links between them. the assumption is made that all nodes that inputs are linked to are
    /// in the set too.
    fn copy_nodes(&mut self, nodes: &ShaderNodeSet) -> ShaderNodeMap {
        let mut nnodemap = ShaderNodeMap::new();

        /* copy nodes */
        for &node in nodes {
            let class = self.class(node);
            let nnode = self.add_node(class);
            /* The copy is as changed as a new node. */
            self.node_mut(nnode).class.tag_modified();
            self.node_mut(nnode).bump = self.node(node).bump;
            nnodemap.insert(node, nnode);
        }

        /* recreate links */
        for &node in nodes {
            for input in self.inputs_of(node) {
                if let Some(link) = self.link(input) {
                    /* find new input and output */
                    let noutput = OutputRef {
                        parent: nnodemap[&link.parent],
                        index: link.index,
                    };
                    let ninput = InputRef {
                        parent: nnodemap[&node],
                        index: input.index,
                    };

                    /* connect */
                    self.connect(noutput, ninput);
                }
            }
        }

        nnodemap
    }

    /* Graph simplification */
    /* ******************** */

    /// Remove proxy nodes.
    ///
    /// These only exists temporarily when exporting groups, and we must remove them early so that node->attributes() and
    /// default links do not see them.
    pub fn remove_proxy_nodes(&mut self) {
        let mut removed = vec![false; self.num_node_ids()];

        for proxy in self.node_ids() {
            if self.node(proxy).special_type() != ShaderNodeSpecialType::Proxy {
                continue;
            }
            let input = InputRef {
                parent: proxy,
                index: 0,
            };
            let output = OutputRef {
                parent: proxy,
                index: 0,
            };

            /* bypass the proxy node */
            if let Some(link) = self.link(input) {
                self.relink_node(proxy, output, Some(link));
            } else {
                /* Copy because disconnect modifies this list */
                for to in self.out_socket(output).links.clone() {
                    /* Remove any auto-convert nodes too if they lead to
                     * sockets with an automatically set default value. */
                    if self.node(to.parent).special_type() == ShaderNodeSpecialType::Autoconvert {
                        let mut all_links_removed = true;

                        for autoin in self.node(to.parent).outputs[0].links.clone() {
                            if self.socket(autoin).flags() & SocketType::DEFAULT_LINK_MASK != 0 {
                                self.disconnect(autoin);
                            } else {
                                all_links_removed = false;
                            }
                        }

                        if all_links_removed {
                            removed[to.parent] = true;
                        }
                    }

                    self.disconnect(to);

                    /* transfer the default input value to the target socket */
                    let value = self
                        .node(proxy)
                        .class
                        .get_value(self.socket(input).socket_type.index)
                        .to_value();
                    let index = self.socket(to).socket_type.index;
                    self.node_mut(to.parent).class.put_value(index, value);
                }
            }

            removed[proxy] = true;
        }

        /* remove nodes */
        for (node, removed) in self.nodes.iter_mut().zip(removed) {
            if removed {
                *node = None;
            }
        }
    }

    /// Puts the nodes that wait for `output` and have all their other inputs done at the end of the queue.
    fn schedule_consumers(
        &self,
        output: OutputRef,
        done: &ShaderNodeSet,
        scheduled: &mut ShaderNodeSet,
        traverse_queue: &mut VecDeque<usize>,
    ) {
        for input in &self.out_socket(output).links {
            /* Node might not be optimized yet but scheduled already by other dependencies. No need to re-schedule it. */
            if scheduled.contains(&input.parent) {
                continue;
            }
            /* Schedule node if its inputs are fully done. */
            if self.node(input.parent).inputs_traversed(done) {
                traverse_queue.push_back(input.parent);
                scheduled.insert(input.parent);
            }
        }
    }

    /// Constant folding.
    ///
    /// Try to constant fold some nodes, and pipe result directly to the input socket of connected nodes.
    fn constant_fold(&mut self, scene: &dyn GraphScene) {
        let mut done = ShaderNodeSet::new();

        let displacement_in = self.input(Self::OUTPUT, "Displacement");
        let has_displacement = self.link(displacement_in).is_some();

        /* Schedule nodes which doesn't have any dependencies. */
        let mut traverse_queue: VecDeque<usize> = self
            .nodes()
            .filter(|n| !n.inputs_have_links())
            .map(|n| n.id)
            .collect();
        let mut scheduled: ShaderNodeSet = traverse_queue.iter().copied().collect();

        while let Some(node) = traverse_queue.pop_front() {
            done.insert(node);
            for output in self.outputs_of(node) {
                if self.out_socket(output).links.is_empty() {
                    continue;
                }
                /* Schedule node which was depending on the value,
                 * when possible. Do it before disconnect.
                 */
                self.schedule_consumers(output, &done, &mut scheduled, &mut traverse_queue);
                /* Optimize current node. */
                let class = self.class(node);
                class.constant_fold(&mut ConstantFolder::new(self, node, output, scene));
            }
        }

        /* Folding might have removed all nodes connected to the displacement output
         * even tho there is displacement to be applied, so add in a value node if
         * that happens to ensure there is still a valid graph for displacement.
         */
        if has_displacement && self.link(displacement_in).is_none() {
            let mut value = ColorNode::default();
            value.set_value(self.get_float3(displacement_in));
            let value = self.create_node(value);

            self.connect(self.output(value, "Color"), displacement_in);
        }
    }

    /// Simplification.
    fn simplify_settings(&mut self, scene: &dyn GraphScene) {
        for node in self.node_ids() {
            self.class(node).simplify_settings(self, node, scene);
        }
    }

    /// Deduplicate nodes with same settings.
    fn deduplicate_nodes(&mut self) {
        /* NOTES:
         * - Deduplication happens for nodes which has same exact settings and same
         *   exact input links configuration (either connected to same output or has
         *   the same exact default value).
         * - Deduplication happens in the bottom-top manner, so we know for fact that
         *   all traversed nodes are either can not be deduplicated at all or were
         *   already deduplicated.
         */

        let mut done = ShaderNodeSet::new();
        let mut candidates: BTreeMap<UString, ShaderNodeSet> = BTreeMap::new();

        /* Schedule nodes which doesn't have any dependencies. */
        let mut traverse_queue: VecDeque<usize> = self
            .nodes()
            .filter(|n| !n.inputs_have_links())
            .map(|n| n.id)
            .collect();
        let mut scheduled: ShaderNodeSet = traverse_queue.iter().copied().collect();

        while let Some(node) = traverse_queue.pop_front() {
            done.insert(node);
            /* Schedule the nodes which were depending on the current node. */
            let mut has_output_links = false;
            for output in self.outputs_of(node) {
                has_output_links |= !self.out_socket(output).links.is_empty();
                self.schedule_consumers(output, &done, &mut scheduled, &mut traverse_queue);
            }
            /* Only need to care about nodes that are actually used */
            if !has_output_links {
                continue;
            }
            /* Try to merge this node with another one. */
            let candidates = candidates
                .entry(self.node(node).node_type().name.clone())
                .or_default();
            let merge_with = candidates.iter().copied().find(|other| {
                node != *other
                    && self
                        .node(node)
                        .class
                        .equals(self.node(node), self.node(*other))
            });
            /* If found an equivalent, merge; otherwise keep node for later merges */
            if let Some(merge_with) = merge_with {
                for output in self.outputs_of(node) {
                    self.relink_node(
                        node,
                        output,
                        Some(OutputRef {
                            parent: merge_with,
                            index: output.index,
                        }),
                    );
                }
            } else {
                candidates.insert(node);
            }
        }
    }

    /// Does two optimizations:
    /// - Check whether volume output has meaningful nodes, otherwise disconnect the output.
    /// - Tag volume attribute nodes as supporting stochastic sampling.
    fn optimize_volume_output(&mut self) {
        let volume_in = self.input(Self::OUTPUT, "Volume");
        let Some(volume) = self.link(volume_in) else {
            return;
        };

        let mut has_valid_volume = false;

        /* Schedule volume output. */
        let mut traverse_queue = VecDeque::from([(volume.parent, false)]);
        let mut scheduled = BTreeSet::from([(volume.parent, false)]);

        /* Traverse down the tree. */
        while let Some((id, mut nonlinear)) = traverse_queue.pop_front() {
            /* Disable stochastic sampling on node if its contribution is nonlinear.
             * This defaults to true in the class, so we only need to disable it. */
            if nonlinear
                && let Some(attribute) = self.node_mut(id).class.downcast_mut::<AttributeNode>()
            {
                attribute.stochastic_sample = false;
            }
            let node = self.node(id);
            nonlinear = nonlinear || !node.class.is_linear_operation(node);

            /* Node is fully valid for volume, won't be able to optimize it out. */
            if node.class.has_volume_support() {
                has_valid_volume = true;
            }

            for link in node.inputs.iter().filter_map(|input| input.link) {
                if scheduled.insert((link.parent, nonlinear)) {
                    traverse_queue.push_back((link.parent, nonlinear));
                }
            }
        }

        if !has_valid_volume {
            /* We can remove the entire volume shader. */
            self.disconnect(volume_in);
        }
    }

    fn break_cycles(&mut self, node: usize, visited: &mut [bool], on_stack: &mut [bool]) {
        visited[node] = true;
        on_stack[node] = true;

        for input in self.inputs_of(node) {
            if let Some(link) = self.link(input) {
                if on_stack[link.parent] {
                    /* break cycle */
                    self.disconnect(input);
                    self.warnings.push(
                        "Shader graph: detected cycle in graph, connection removed.".to_string(),
                    );
                } else if !visited[link.parent] {
                    /* visit dependencies */
                    self.break_cycles(link.parent, visited, on_stack);
                }
            }
        }

        on_stack[node] = false;
    }

    pub fn compute_displacement_hash(&mut self) {
        /* Compute hash of all nodes linked to displacement, to detect if we need
         * to recompute displacement when shader nodes change. */
        let displacement_in = self.input(Self::OUTPUT, "Displacement");

        if self.link(displacement_in).is_none() {
            self.displacement_hash.clear();
            return;
        }

        let mut nodes_displace = ShaderNodeSet::new();
        self.find_dependencies(&mut nodes_displace, displacement_in);

        let mut md5 = Md5Hash::new();
        for node in nodes_displace {
            let node = self.node(node);
            node.class.hash(&mut md5);
            for input in &node.inputs {
                let link_id = input.link.map_or(0, |link| link.parent) as i32;
                md5.append(&link_id.to_ne_bytes());
                if let Some(link) = input.link {
                    md5.append(self.out_socket(link).name().as_bytes());
                }
            }
        }

        self.displacement_hash = md5.get_hex();
    }

    fn clean(&mut self, scene: &dyn GraphScene) {
        /* Graph simplification */

        /* NOTE: Remove proxy nodes was already done. */
        self.constant_fold(scene);
        self.simplify_settings(scene);
        self.deduplicate_nodes();
        self.optimize_volume_output();

        /* we do two things here: find cycles and break them, and remove unused
         * nodes that don't feed into the output. how cycles are broken is
         * undefined, they are invalid input, the important thing is to not crash */

        let mut visited = vec![false; self.num_node_ids()];
        let mut on_stack = vec![false; self.num_node_ids()];

        /* break cycles */
        self.break_cycles(Self::OUTPUT, &mut visited, &mut on_stack);
        for node in self.node_ids() {
            if self.node(node).special_type() == ShaderNodeSpecialType::OutputAov {
                self.break_cycles(node, &mut visited, &mut on_stack);
            }
        }

        /* disconnect unused nodes */
        for node in self.node_ids() {
            if !visited[node] {
                for to in self.inputs_of(node) {
                    if self.link(to).is_some() {
                        self.disconnect(to);
                    }
                }
            }
        }

        /* remove unused nodes */
        for (node, visited) in self.nodes.iter_mut().zip(visited) {
            if !visited {
                *node = None;
            }
        }
    }

    fn expand(&mut self) {
        /* Call expand on all nodes, to generate additional nodes.
         * No range based for loop because we modify the vector, and want to expand
         * newly generated nodes too. */
        let mut i = 0;
        while i < self.nodes.len() {
            if self.nodes[i].is_some() {
                self.class(i).expand(self, i);
            }
            i += 1;
        }
    }

    fn default_inputs(&mut self) {
        /* nodes can specify default texture coordinates, for now we give
         * everything the position by default, except for the sky texture */

        let mut geom = None;
        let mut texco = None;
        let mut normal_transform = None;

        let mut i = 0;
        while i < self.nodes.len() {
            if self.nodes[i].is_none() {
                i += 1;
                continue;
            }

            for input in self.inputs_of(i) {
                let flags = self.socket(input).flags();
                if self.link(input).is_some() || flags & SocketType::OSL_INTERNAL != 0 {
                    continue;
                }
                if flags & SocketType::LINK_TEXTURE_GENERATED != 0 {
                    let texco = *texco
                        .get_or_insert_with(|| self.create_node(TextureCoordinateNode::default()));
                    self.connect(self.output(texco, "Generated"), input);
                }
                if flags & SocketType::LINK_TEXTURE_NORMAL != 0 {
                    let texco = *texco
                        .get_or_insert_with(|| self.create_node(TextureCoordinateNode::default()));
                    self.connect(self.output(texco, "Normal"), input);
                } else if flags & SocketType::LINK_TEXTURE_UV != 0 {
                    let texco = *texco
                        .get_or_insert_with(|| self.create_node(TextureCoordinateNode::default()));
                    self.connect(self.output(texco, "UV"), input);
                } else if flags & SocketType::LINK_TEXTURE_INCOMING != 0 {
                    let geom =
                        *geom.get_or_insert_with(|| self.create_node(GeometryNode::default()));
                    let normal_transform = *normal_transform.get_or_insert_with(|| {
                        let mut node = VectorTransformNode::default();
                        node.set_transform_type(NODE_VECTOR_TRANSFORM_TYPE_NORMAL);
                        node.set_convert_from(NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD);
                        node.set_convert_to(NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT);
                        let node = self.create_node(node);
                        self.connect(self.output(geom, "Incoming"), self.input(node, "Vector"));
                        node
                    });
                    self.connect(self.output(normal_transform, "Vector"), input);
                } else {
                    let name = if flags & SocketType::LINK_INCOMING != 0 {
                        "Incoming"
                    } else if flags & SocketType::LINK_NORMAL != 0 {
                        "Normal"
                    } else if flags & SocketType::LINK_POSITION != 0 {
                        "Position"
                    } else if flags & SocketType::LINK_TANGENT != 0 {
                        "Tangent"
                    } else {
                        continue;
                    };
                    let geom =
                        *geom.get_or_insert_with(|| self.create_node(GeometryNode::default()));
                    self.connect(self.output(geom, name), input);
                }
            }
            i += 1;
        }
    }

    fn mark_bump(
        &mut self,
        nodes: impl IntoIterator<Item = usize>,
        bump: ShaderBump,
        filter_width: f32,
    ) {
        for node in nodes {
            let node = self.node_mut(node);
            node.bump = bump;
            node.bump_filter_width = filter_width;
        }
    }

    fn refine_bump_nodes(&mut self) {
        /* We transverse the node graph looking for bump nodes, when we find them,
         * like in bump_from_displacement(), we copy the sub-graph defined from "bump"
         * input to the inputs "center","dx" and "dy" What is in "bump" input is moved
         * to "center" input. */

        /* No range based for loop because we modify the vector. */
        let mut i = 0;
        while i < self.nodes.len() {
            let Some(filter_width) = self.nodes[i]
                .as_ref()
                .and_then(|node| node.class.downcast_ref::<BumpNode>())
                .map(|bump| bump.filter_width)
            else {
                i += 1;
                continue;
            };
            let bump_input = self.input(i, "Height");

            if let Some(out) = self.link(bump_input) {
                /* Find dependencies for the given input. */
                let mut nodes_bump = ShaderNodeSet::new();
                self.find_dependencies(&mut nodes_bump, bump_input);

                /* Make 2 extra copies of the subgraph defined in Bump input. */
                let nodes_dx = self.copy_nodes(&nodes_bump);
                let nodes_dy = self.copy_nodes(&nodes_bump);

                /* Mark nodes to indicate they are use for bump computation, so
                 * that any texture coordinates are shifted by dx/dy when sampling. */
                self.mark_bump(nodes_bump.iter().copied(), ShaderBump::Center, filter_width);
                self.mark_bump(nodes_dx.values().copied(), ShaderBump::Dx, filter_width);
                self.mark_bump(nodes_dy.values().copied(), ShaderBump::Dy, filter_width);

                let out_dx = OutputRef {
                    parent: nodes_dx[&out.parent],
                    index: out.index,
                };
                let out_dy = OutputRef {
                    parent: nodes_dy[&out.parent],
                    index: out.index,
                };

                self.connect(out_dx, self.input(i, "SampleX"));
                self.connect(out_dy, self.input(i, "SampleY"));

                /* Connect what is connected is bump to sample-center input. */
                self.connect(out, self.input(i, "SampleCenter"));

                /* Bump input is just for connectivity purpose for the graph input,
                 * we re-connected this input to sample-center, so lets disconnect it
                 * from bump input. */
                self.disconnect(bump_input);
            }
            i += 1;
        }
    }

    fn bump_from_displacement(&mut self, use_object_space: bool) {
        /* generate bump mapping automatically from displacement. bump mapping is
         * done using a 3-tap filter, computing the displacement at the center,
         * and two other positions shifted by ray differentials.
         *
         * since the input to displacement is a node graph, we need to ensure that
         * all texture coordinates use are shift by the ray differentials. for this
         * reason we make 3 copies of the node subgraph defining the displacement,
         * with each different geometry and texture coordinate nodes that generate
         * different shifted coordinates.
         *
         * these 3 displacement values are then fed into the bump node, which will
         * output the perturbed normal. */

        let displacement_in = self.input(Self::OUTPUT, "Displacement");

        let Some(out) = self.link(displacement_in) else {
            return;
        };

        /* find dependencies for the given input */
        let mut nodes_displace = ShaderNodeSet::new();
        self.find_dependencies(&mut nodes_displace, displacement_in);

        /* Add bump node. */
        let mut bump = BumpNode::default();
        bump.set_use_object_space(use_object_space);
        bump.set_distance(1.0);
        let filter_width = bump.filter_width;
        let bump = self.create_node(bump);

        /* copy nodes for 3 bump samples */
        let nodes_center = self.copy_nodes(&nodes_displace);
        let nodes_dx = self.copy_nodes(&nodes_displace);
        let nodes_dy = self.copy_nodes(&nodes_displace);

        /* mark nodes to indicate they are use for bump computation, so
         * that any texture coordinates are shifted by dx/dy when sampling */
        self.mark_bump(
            nodes_center.values().copied(),
            ShaderBump::Center,
            filter_width,
        );
        self.mark_bump(nodes_dx.values().copied(), ShaderBump::Dx, filter_width);
        self.mark_bump(nodes_dy.values().copied(), ShaderBump::Dy, filter_width);

        /* add set normal node and connect the bump normal output to the set normal
         * output, so it can finally set the shader normal, note we are only doing
         * this for bump from displacement, this will be the only bump allowed to
         * overwrite the shader normal */
        let set_normal = self.create_node(SetNormalNode::default());

        /* Connect copied graphs to bump node. */
        let out_center = OutputRef {
            parent: nodes_center[&out.parent],
            index: out.index,
        };
        let out_dx = OutputRef {
            parent: nodes_dx[&out.parent],
            index: out.index,
        };
        let out_dy = OutputRef {
            parent: nodes_dy[&out.parent],
            index: out.index,
        };

        /* convert displacement vector to height */
        let mut dot = VectorMathNode::default();
        dot.set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
        let dot_center = self.create_node(dot.clone());
        let dot_dx = self.create_node(dot.clone());
        let dot_dy = self.create_node(dot);

        let geom = self.create_node(GeometryNode::default());
        let normal = self.output(geom, "Normal");
        self.connect(normal, self.input(bump, "Normal"));
        self.connect(normal, self.input(dot_center, "Vector2"));
        self.connect(normal, self.input(dot_dx, "Vector2"));
        self.connect(normal, self.input(dot_dy, "Vector2"));

        self.connect(out_center, self.input(dot_center, "Vector1"));
        self.connect(out_dx, self.input(dot_dx, "Vector1"));
        self.connect(out_dy, self.input(dot_dy, "Vector1"));

        self.connect(
            self.output(dot_center, "Value"),
            self.input(bump, "SampleCenter"),
        );
        self.connect(self.output(dot_dx, "Value"), self.input(bump, "SampleX"));
        self.connect(self.output(dot_dy, "Value"), self.input(bump, "SampleY"));

        /* connect the bump out to the set normal in: */
        self.connect(
            self.output(bump, "Normal"),
            self.input(set_normal, "Direction"),
        );

        /* connect to output node */
        self.connect(
            self.output(set_normal, "Normal"),
            self.input(Self::OUTPUT, "Normal"),
        );
    }

    fn transform_multi_closure(
        &mut self,
        node: usize,
        mut weight_out: Option<OutputRef>,
        volume: bool,
    ) {
        /* for SVM in multi closure mode, this transforms the shader mix/add part of
         * the graph into nodes that feed weights into closure nodes. this is too
         * avoid building a closure tree and then flattening it, and instead write it
         * directly to an array */

        if self.node(node).special_type() == ShaderNodeSpecialType::CombineClosure {
            let cl1in = self.input(node, "Closure1");
            let cl2in = self.input(node, "Closure2");
            let weight1_out;
            let weight2_out;

            if let Some(fin) = self.find_input(node, "Fac") {
                /* mix closure: add node to mix closure weights */
                let mix_node = self.create_node(MixClosureWeightNode::default());
                let fac_in = self.input(mix_node, "Fac");
                let weight_in = self.input(mix_node, "Weight");

                if let Some(link) = self.link(fin) {
                    self.connect(link, fac_in);
                } else {
                    let fac = self.get_float(fin);
                    self.get_mut::<MixClosureWeightNode>(mix_node).set_fac(fac);
                }

                if let Some(weight_out) = weight_out {
                    self.connect(weight_out, weight_in);
                }

                weight1_out = Some(self.output(mix_node, "Weight1"));
                weight2_out = Some(self.output(mix_node, "Weight2"));
            } else {
                /* add closure: just pass on any weights */
                weight1_out = weight_out;
                weight2_out = weight_out;
            }

            if let Some(link) = self.link(cl1in) {
                self.transform_multi_closure(link.parent, weight1_out, volume);
            }
            if let Some(link) = self.link(cl2in) {
                self.transform_multi_closure(link.parent, weight2_out, volume);
            }
        } else {
            /* not a closure node? */
            let Some(weight_in) = self.find_input(
                node,
                if volume {
                    "VolumeMixWeight"
                } else {
                    "SurfaceMixWeight"
                },
            ) else {
                return;
            };

            /* already has a weight connected to it? add weights */
            let weight_value = self.get_float(weight_in);
            let weight_link = self.link(weight_in);
            if weight_link.is_some() || weight_value != 0.0 {
                let math_node = self.create_node(MathNode::default());

                if let Some(link) = weight_link {
                    self.connect(link, self.input(math_node, "Value1"));
                } else {
                    self.get_mut::<MathNode>(math_node).set_value1(weight_value);
                }

                if let Some(weight_out) = weight_out {
                    self.connect(weight_out, self.input(math_node, "Value2"));
                } else {
                    self.get_mut::<MathNode>(math_node).set_value2(1.0);
                }

                weight_out = Some(self.output(math_node, "Value"));
                if weight_link.is_some() {
                    self.disconnect(weight_in);
                }
            }

            /* connected to closure mix weight */
            if let Some(weight_out) = weight_out {
                self.connect(weight_out, weight_in);
            } else {
                self.set(weight_in, Value::Float(weight_value + 1.0));
            }
        }
    }

    pub fn has_volume_connected(&self) -> bool {
        let has_volume = self.output_node().is_linked("Volume");

        if !self.finalized && !has_volume {
            /* Check if nodes might expand and create a connected volume. */
            return self
                .nodes()
                .any(|node| node.class.has_implicit_volume(node));
        }

        has_volume
    }

    pub fn get_num_closures(&self) -> i32 {
        assert!(self.finalized);

        let mut num_closures = 0;
        let mut num_volume_closures = 0;
        for node in self.nodes() {
            let closure_type = node.class.get_closure_type();
            if closure_type == CLOSURE_NONE_ID {
                continue;
            }
            if CLOSURE_IS_BSSRDF(closure_type) {
                num_closures += 3;
            } else if CLOSURE_IS_BSDF_MULTISCATTER(closure_type) {
                num_closures += 2;
            } else if closure_type == CLOSURE_BSDF_PRINCIPLED_ID {
                num_closures += 12;
            } else if closure_type == CLOSURE_BSDF_OPEN_PBR_ID {
                /* Transparent: 1 (for Opacity)
                 * Fuzz: 1
                 * Coat: 1
                 * Metal: 2
                 * Transmission: 2
                 * Specular: 2
                 * Subsurface: 2
                 * Diffuse: 1. */
                num_closures += 12;
            } else if CLOSURE_IS_VOLUME(closure_type) {
                /* Volume closures are allocated separate to surface closures, and the max size is affected
                 * by the max volume stack size within the current object. */
                num_volume_closures += MAX_VOLUME_STACK_SIZE as i32;
            } else if closure_type == CLOSURE_BSDF_PHYSICAL_CONDUCTOR
                || closure_type == CLOSURE_BSDF_F82_CONDUCTOR
                || closure_type == CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID
                || closure_type == CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
                || closure_type == CLOSURE_BSDF_HAIR_CHIANG_ID
                || closure_type == CLOSURE_BSDF_HAIR_HUANG_ID
            {
                num_closures += 2;
            } else {
                num_closures += 1;
            }
        }

        if self.has_volume_connected() {
            num_closures = num_closures.max(num_volume_closures.min(MAX_CLOSURE as i32));
        }

        num_closures
    }

    /// The graph as a drawing for the program `dot` of Graphviz. With `verbose` also sockets without links.
    pub fn dump_graph(&self, verbose: bool) -> String {
        let mut out =
            "digraph shader_graph {\nranksep=1.5\nrankdir=LR\nsplines=false\n".to_string();
        for node in self.nodes() {
            let inputs: Vec<_> = node
                .inputs
                .iter()
                .enumerate()
                .filter(|(_, s)| verbose || s.link.is_some())
                .map(|(i, s)| format!("<IN_{i}>{}", s.name()))
                .collect();
            let outputs: Vec<_> = node
                .outputs
                .iter()
                .enumerate()
                .filter(|(_, s)| verbose || !s.links.is_empty())
                .map(|(i, s)| format!("<OUT_{i}>{}", s.name()))
                .collect();
            let mut text = node.class.name().to_string();
            if let Some(socket) = node.node_type().find_input("math_type")
                && let ValueRef::Enum(_) = node.class.get_value(socket.index)
            {
                write!(text, "\\n({})", node.class.get_string(socket)).unwrap();
            }
            text += match node.bump {
                ShaderBump::None => "",
                ShaderBump::Center => "\\n(bump:center)",
                ShaderBump::Dx => "\\n(bump:dx)",
                ShaderBump::Dy => "\\n(bump:dy)",
            };
            let id = node.id;
            writeln!(
                out,
                "\"{id}\" [shape=record,label=\"{{{{{}}}|{text}|{{{}}}}}\"]",
                inputs.join("|"),
                outputs.join("|")
            )
            .unwrap();
            for (index, output) in node.outputs.iter().enumerate() {
                for to in &output.links {
                    writeln!(
                        out,
                        "\"{id}\":\"OUT_{index}\":e -> \"{}\":\"IN_{}\":w",
                        to.parent, to.index
                    )
                    .unwrap();
                }
            }
        }
        out + "}\n"
    }
}
