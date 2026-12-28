/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/constant_fold.h` and `scene/constant_fold.cpp`.

use render_kernel::svm::types::*;
use render_math::*;

use super::shader_graph::{GraphScene, InputRef, OutputRef, ShaderGraph, ShaderNode};
use crate::graph::{SocketType, Type, Value};

/// Constants that nodes can be replaced by.
pub trait FoldValue: Copy {
    fn into_value(self) -> Value;
    fn saturated(self) -> Self;
}

impl FoldValue for f32 {
    fn into_value(self) -> Value {
        Value::Float(self)
    }
    fn saturated(self) -> Self {
        saturatef(self)
    }
}

impl FoldValue for Float3 {
    fn into_value(self) -> Value {
        Value::Float3(self)
    }
    fn saturated(mut self) -> Self {
        self.x = saturatef(self.x);
        self.y = saturatef(self.y);
        self.z = saturatef(self.z);
        self
    }
}

impl FoldValue for i32 {
    fn into_value(self) -> Value {
        Value::Int(self)
    }
    fn saturated(self) -> Self {
        Ord::clamp(self, 0, 1)
    }
}

/// Replaces one output of a node by a constant or by the output of another node, if the result stays the same.
pub struct ConstantFolder<'a> {
    pub graph: &'a mut ShaderGraph,
    pub node: usize,
    pub output: OutputRef,
    pub scene: &'a dyn GraphScene,
}

impl<'a> ConstantFolder<'a> {
    pub fn new(
        graph: &'a mut ShaderGraph,
        node: usize,
        output: OutputRef,
        scene: &'a dyn GraphScene,
    ) -> Self {
        ConstantFolder {
            graph,
            node,
            output,
            scene,
        }
    }

    pub fn node(&self) -> &ShaderNode {
        self.graph.node(self.node)
    }

    /// The input of the node with this name.
    pub fn input(&self, name: &str) -> InputRef {
        self.graph.input(self.node, name)
    }

    pub fn is_linked(&self, name: &str) -> bool {
        self.node().is_linked(name)
    }

    /// Whether it is the output with this name that is looked at.
    pub fn output_is(&self, name: &str) -> bool {
        self.output == self.graph.output(self.node, name)
    }

    pub fn output_type(&self) -> Type {
        self.graph.out_socket(self.output).type_()
    }

    pub fn all_inputs_constant(&self) -> bool {
        self.node().inputs.iter().all(|input| input.link.is_none())
    }

    fn make_constant_value(&mut self, value: Value) {
        for sock in self.graph.out_socket(self.output).links.clone() {
            self.graph.set(sock, value.clone());
            self.graph.socket_mut(sock).constant_folded_in = true;
        }

        self.graph.disconnect_output(self.output);
    }

    /* Constant folding helpers, always return true for convenience. */

    pub fn make_constant(&mut self, value: impl FoldValue) {
        self.make_constant_value(value.into_value());
    }

    pub fn make_constant_clamp(&mut self, value: impl FoldValue, clamp: bool) {
        self.make_constant(if clamp { value.saturated() } else { value });
    }

    pub fn make_zero(&mut self) {
        if self.output_type() == Type::FLOAT {
            self.make_constant(0.0);
        } else {
            assert!(SocketType::is_float3(self.output_type()));
            self.make_constant(zero_float3());
        }
    }

    pub fn make_one(&mut self) {
        if self.output_type() == Type::FLOAT {
            self.make_constant(1.0);
        } else {
            assert!(SocketType::is_float3(self.output_type()));
            self.make_constant(one_float3());
        }
    }

    /// Bypass node, relinking to another output socket.
    pub fn bypass(&mut self, new_output: OutputRef) {
        /* Remove all outgoing links from socket and connect them to new_output instead.
         * The graph->relink method affects node inputs, so it's not safe to use in constant
         * folding if the node has multiple outputs and will thus be folded multiple times. */
        let outputs = self.graph.out_socket(self.output).links.clone();

        self.graph.disconnect_output(self.output);

        for sock in outputs {
            self.graph.connect(new_output, sock);
        }
    }

    /// For closure nodes, discard node entirely or bypass to one of its inputs.
    pub fn discard(&mut self) {
        assert!(self.output_type() == Type::CLOSURE);

        self.graph.disconnect_output(self.output);
    }

    pub fn bypass_or_discard(&mut self, input: InputRef) {
        assert!(self.graph.socket(input).type_() == Type::CLOSURE);

        match self.graph.link(input) {
            Some(link) => self.bypass(link),
            None => self.discard(),
        }
    }

    /// Bypass or make constant, unless we can't due to clamp being true.
    pub fn try_bypass_or_make_constant(&mut self, input: InputRef, clamp: bool) -> bool {
        let input_type = self.graph.socket(input).type_();
        if input_type != self.output_type() {
            return false;
        }
        match self.graph.link(input) {
            None => {
                if input_type == Type::FLOAT {
                    let value = self.graph.get_float(input);
                    self.make_constant_clamp(value, clamp);
                    return true;
                }
                if SocketType::is_float3(input_type) {
                    let value = self.graph.get_float3(input);
                    self.make_constant_clamp(value, clamp);
                    return true;
                }
            }
            Some(link) if !clamp => {
                self.bypass(link);
                return true;
            }
            Some(_) => {
                /* disconnect other inputs if we can't fully bypass due to clamp */
                for index in 0..self.node().inputs.len() {
                    let other = InputRef {
                        parent: self.node,
                        index,
                    };
                    if other != input && self.graph.link(other).is_some() {
                        self.graph.disconnect(other);
                    }
                }
            }
        }

        false
    }

    /// Test if shader inputs of the current nodes have fixed values.
    pub fn is_zero(&self, input: InputRef) -> bool {
        if self.graph.link(input).is_some() {
            return false;
        }
        match self.graph.socket(input).type_() {
            Type::FLOAT => self.graph.get_float(input) == 0.0,
            t if SocketType::is_float3(t) => self.graph.get_float3(input) == zero_float3(),
            _ => false,
        }
    }

    pub fn is_one(&self, input: InputRef) -> bool {
        if self.graph.link(input).is_some() {
            return false;
        }
        match self.graph.socket(input).type_() {
            Type::FLOAT => self.graph.get_float(input) == 1.0,
            t if SocketType::is_float3(t) => self.graph.get_float3(input) == one_float3(),
            _ => false,
        }
    }

    /* Specific nodes */

    /// `fold_mix`, for the old mix node.
    pub fn fold_mix(&mut self, type_: NodeMix, clamp: bool) {
        self.fold_mix_inputs(type_, ["Fac", "Color1", "Color2"], true, clamp, false);
    }

    pub fn fold_mix_color(&mut self, type_: NodeMix, clamp_factor: bool, clamp: bool) {
        self.fold_mix_inputs(type_, ["Factor", "A", "B"], clamp_factor, clamp, true);
    }

    /// The original has this twice. `set_fac`: the only difference besides the names.
    fn fold_mix_inputs(
        &mut self,
        type_: NodeMix,
        names: [&str; 3],
        clamp_factor: bool,
        clamp: bool,
        set_fac: bool,
    ) {
        let [fac_in, color1_in, color2_in] = names.map(|name| self.input(name));

        let fac = self.graph.get_float(fac_in);
        let fac = if clamp_factor { saturatef(fac) } else { fac };
        let fac_is_zero = self.graph.link(fac_in).is_none() && fac == 0.0;
        let fac_is_one = self.graph.link(fac_in).is_none() && fac == 1.0;

        /* remove no-op node when factor is 0.0 */
        if fac_is_zero {
            /* note that some of the modes will clamp out of bounds values even without use_clamp */
            if !(type_ == NODE_MIX_LIGHT || type_ == NODE_MIX_DODGE || type_ == NODE_MIX_BURN)
                && self.try_bypass_or_make_constant(color1_in, clamp)
            {
                return;
            }
        }

        let color1_link = self.graph.link(color1_in);
        let color2_link = self.graph.link(color2_in);

        match type_ {
            NODE_MIX_BLEND => {
                /* remove useless mix colors nodes */
                if color1_link.is_some() && color2_link.is_some() {
                    if color1_link == color2_link {
                        if !self.try_bypass_or_make_constant(color1_in, clamp) && set_fac {
                            /* If can't bypass, set `fac` to 0 to only use `color1_in`. */
                            self.graph.set(fac_in, Value::Float(0.0));
                        }
                        return;
                    }
                } else if color1_link.is_none() && color2_link.is_none() {
                    let color1 = self.graph.get_float3(color1_in);
                    let color2 = self.graph.get_float3(color2_in);
                    if color1 == color2 {
                        self.try_bypass_or_make_constant(color1_in, clamp);
                        return;
                    }
                }
                /* remove no-op mix color node when factor is 1.0 */
                if fac_is_one {
                    self.try_bypass_or_make_constant(color2_in, clamp);
                }
            }
            NODE_MIX_ADD => {
                /* 0 + X (fac 1) == X */
                if self.is_zero(color1_in) && fac_is_one {
                    self.try_bypass_or_make_constant(color2_in, clamp);
                }
                /* X + 0 (fac ?) == X */
                else if self.is_zero(color2_in) {
                    self.try_bypass_or_make_constant(color1_in, clamp);
                }
            }
            NODE_MIX_SUB => {
                /* X - 0 (fac ?) == X */
                if self.is_zero(color2_in) {
                    self.try_bypass_or_make_constant(color1_in, clamp);
                }
                /* X - X (fac 1) == 0 */
                else if color1_link.is_some() && color1_link == color2_link && fac_is_one {
                    self.make_zero();
                }
            }
            NODE_MIX_MUL => {
                /* X * 1 (fac ?) == X, 1 * X (fac 1) == X */
                if self.is_one(color1_in) && fac_is_one {
                    self.try_bypass_or_make_constant(color2_in, clamp);
                } else if self.is_one(color2_in) {
                    self.try_bypass_or_make_constant(color1_in, clamp);
                }
                /* 0 * ? (fac ?) == 0, ? * 0 (fac 1) == 0 */
                else if self.is_zero(color1_in) || (self.is_zero(color2_in) && fac_is_one) {
                    self.make_zero();
                }
            }
            NODE_MIX_DIV => {
                /* X / 1 (fac ?) == X */
                if self.is_one(color2_in) {
                    self.try_bypass_or_make_constant(color1_in, clamp);
                }
                /* 0 / ? (fac ?) == 0 */
                else if self.is_zero(color1_in) {
                    self.make_zero();
                }
            }
            _ => {}
        }
    }

    pub fn fold_mix_float(&mut self, clamp_factor: bool, clamp: bool) {
        let [fac_in, float1_in, float2_in] = ["Factor", "A", "B"].map(|name| self.input(name));

        let fac = self.graph.get_float(fac_in);
        let fac = if clamp_factor { saturatef(fac) } else { fac };
        let fac_is_zero = self.graph.link(fac_in).is_none() && fac == 0.0;
        let fac_is_one = self.graph.link(fac_in).is_none() && fac == 1.0;

        /* remove no-op node when factor is 0.0 */
        if fac_is_zero && self.try_bypass_or_make_constant(float1_in, clamp) {
            return;
        }

        /* remove useless mix floats nodes */
        let float1_link = self.graph.link(float1_in);
        let float2_link = self.graph.link(float2_in);
        if float1_link.is_some() && float2_link.is_some() {
            if float1_link == float2_link {
                self.try_bypass_or_make_constant(float1_in, clamp);
                return;
            }
        } else if float1_link.is_none() && float2_link.is_none() {
            let value1 = self.graph.get_float(float1_in);
            let value2 = self.graph.get_float(float2_in);
            if value1 == value2 {
                self.try_bypass_or_make_constant(float1_in, clamp);
                return;
            }
        }
        /* remove no-op mix float node when factor is 1.0 */
        if fac_is_one {
            self.try_bypass_or_make_constant(float2_in, clamp);
        }
    }

    pub fn fold_math(&mut self, type_: NodeMathType) {
        let value1_in = self.input("Value1");
        let value2_in = self.input("Value2");

        match type_ {
            NODE_MATH_ADD => {
                /* X + 0 == 0 + X == X */
                if self.is_zero(value1_in) {
                    self.try_bypass_or_make_constant(value2_in, false);
                } else if self.is_zero(value2_in) {
                    self.try_bypass_or_make_constant(value1_in, false);
                }
            }
            NODE_MATH_SUBTRACT => {
                /* X - 0 == X */
                if self.is_zero(value2_in) {
                    self.try_bypass_or_make_constant(value1_in, false);
                }
            }
            NODE_MATH_MULTIPLY => {
                /* X * 1 == 1 * X == X */
                if self.is_one(value1_in) {
                    self.try_bypass_or_make_constant(value2_in, false);
                } else if self.is_one(value2_in) {
                    self.try_bypass_or_make_constant(value1_in, false);
                }
                /* X * 0 == 0 * X == 0 */
                else if self.is_zero(value1_in) || self.is_zero(value2_in) {
                    self.make_zero();
                }
            }
            NODE_MATH_DIVIDE => {
                /* X / 1 == X */
                if self.is_one(value2_in) {
                    self.try_bypass_or_make_constant(value1_in, false);
                }
                /* 0 / X == 0 */
                else if self.is_zero(value1_in) {
                    self.make_zero();
                }
            }
            NODE_MATH_POWER => {
                /* 1 ^ X == X ^ 0 == 1 */
                if self.is_one(value1_in) || self.is_zero(value2_in) {
                    self.make_one();
                }
                /* X ^ 1 == X */
                else if self.is_one(value2_in) {
                    self.try_bypass_or_make_constant(value1_in, false);
                }
            }
            _ => {}
        }
    }

    pub fn fold_vector_math(&mut self, type_: NodeVectorMathType) {
        let vector1_in = self.input("Vector1");
        let vector2_in = self.input("Vector2");
        let scale_in = self.input("Scale");

        match type_ {
            NODE_VECTOR_MATH_ADD => {
                /* X + 0 == 0 + X == X */
                if self.is_zero(vector1_in) {
                    self.try_bypass_or_make_constant(vector2_in, false);
                } else if self.is_zero(vector2_in) {
                    self.try_bypass_or_make_constant(vector1_in, false);
                }
            }
            NODE_VECTOR_MATH_SUBTRACT => {
                /* X - 0 == X */
                if self.is_zero(vector2_in) {
                    self.try_bypass_or_make_constant(vector1_in, false);
                }
            }
            NODE_VECTOR_MATH_MULTIPLY => {
                /* X * 0 == 0 * X == 0 */
                if self.is_zero(vector1_in) || self.is_zero(vector2_in) {
                    self.make_zero();
                }
                /* X * 1 == 1 * X == X */
                else if self.is_one(vector1_in) {
                    self.try_bypass_or_make_constant(vector2_in, false);
                } else if self.is_one(vector2_in) {
                    self.try_bypass_or_make_constant(vector1_in, false);
                }
            }
            NODE_VECTOR_MATH_DIVIDE => {
                /* X / 0 == 0 / X == 0 */
                if self.is_zero(vector1_in) || self.is_zero(vector2_in) {
                    self.make_zero();
                }
                /* X / 1 == X */
                else if self.is_one(vector2_in) {
                    self.try_bypass_or_make_constant(vector1_in, false);
                }
            }
            NODE_VECTOR_MATH_DOT_PRODUCT | NODE_VECTOR_MATH_CROSS_PRODUCT => {
                /* X * 0 == 0 * X == 0 */
                if self.is_zero(vector1_in) || self.is_zero(vector2_in) {
                    self.make_zero();
                }
            }
            NODE_VECTOR_MATH_LENGTH | NODE_VECTOR_MATH_ABSOLUTE => {
                if self.is_zero(vector1_in) {
                    self.make_zero();
                }
            }
            NODE_VECTOR_MATH_SCALE => {
                /* X * 0 == 0 * X == 0 */
                if self.is_zero(vector1_in) || self.is_zero(scale_in) {
                    self.make_zero();
                }
                /* X * 1 == X */
                else if self.is_one(scale_in) {
                    self.try_bypass_or_make_constant(vector1_in, false);
                }
            }
            _ => {}
        }
    }

    pub fn fold_mapping(&mut self, type_: NodeMappingType) {
        let vector_in = self.input("Vector");
        let location_in = self.input("Location");
        let rotation_in = self.input("Rotation");
        let scale_in = self.input("Scale");

        if self.is_zero(scale_in) {
            self.make_zero();
        } else if
        /* Can't constant fold since we always need to normalize the output. */
        type_ != NODE_MAPPING_TYPE_NORMAL
            /* Check all use values are zero, note location is not used by vector and normal types. */
            && (self.is_zero(location_in) || type_ == NODE_MAPPING_TYPE_VECTOR)
            && self.is_zero(rotation_in)
            && self.is_one(scale_in)
        {
            self.try_bypass_or_make_constant(vector_in, false);
        }
    }
}
