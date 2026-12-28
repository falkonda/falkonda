/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `graph/node_type.h` and `graph/node_type.cpp`.
//!
//! Instead of offsets into the struct a socket has a number (`index`), and instead of a table of all types that fills itself
//! when the program starts, those who need to find types by name have a list (`scene/shader_nodes.rs`).

use std::sync::Arc;

use super::node::{UString, Value};
use super::node_enum::NodeEnum;

/// Which sockets of a node were changed, one bit each.
pub type SocketModifiedFlags = u128;

/// `SocketType::Type`
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum Type {
    UNDEFINED = 0,

    BOOLEAN,
    FLOAT,
    INT,
    UINT,
    UINT64,
    COLOR,
    VECTOR,
    POINT,
    NORMAL,
    POINT2,
    CLOSURE,
    STRING,
    ENUM,
    TRANSFORM,
    NODE,

    BOOLEAN_ARRAY,
    FLOAT_ARRAY,
    INT_ARRAY,
    COLOR_ARRAY,
    VECTOR_ARRAY,
    POINT_ARRAY,
    NORMAL_ARRAY,
    POINT2_ARRAY,
    STRING_ARRAY,
    TRANSFORM_ARRAY,
    NODE_ARRAY,

    NUM_TYPES,
}

/// Input or output of a node.
#[derive(Clone, Debug)]
pub struct SocketType {
    pub name: UString,
    pub type_: Type,
    /// Number of the input, for `Sockets::socket_value`. In place of `struct_offset`.
    pub index: usize,
    /// `None` for outputs.
    pub default_value: Option<Value>,
    pub enum_values: Option<&'static NodeEnum>,
    /// For NODE and NODE_ARRAY: what the reference must point at. A function, as types may point at each other.
    pub node_type: Option<fn() -> &'static NodeType>,
    pub flags: i32,
    pub ui_name: UString,
}

macro_rules! types {
    ($($name:ident)+) => { $(pub const $name: Type = Type::$name;)+ };
}

impl SocketType {
    types! {
        UNDEFINED BOOLEAN FLOAT INT UINT UINT64 COLOR VECTOR POINT NORMAL POINT2 CLOSURE STRING ENUM TRANSFORM NODE
        BOOLEAN_ARRAY FLOAT_ARRAY INT_ARRAY COLOR_ARRAY VECTOR_ARRAY POINT_ARRAY NORMAL_ARRAY POINT2_ARRAY STRING_ARRAY
        TRANSFORM_ARRAY NODE_ARRAY NUM_TYPES
    }

    /* Flags */
    pub const LINKABLE: i32 = 1 << 0;
    pub const ANIMATABLE: i32 = 1 << 1;

    pub const SVM_INTERNAL: i32 = 1 << 2;
    pub const OSL_INTERNAL: i32 = 1 << 3;
    pub const INTERNAL: i32 = (1 << 2) | (1 << 3);

    pub const LINK_TEXTURE_GENERATED: i32 = 1 << 4;
    pub const LINK_TEXTURE_NORMAL: i32 = 1 << 5;
    pub const LINK_TEXTURE_UV: i32 = 1 << 6;
    pub const LINK_TEXTURE_INCOMING: i32 = 1 << 7;
    pub const LINK_INCOMING: i32 = 1 << 8;
    pub const LINK_NORMAL: i32 = 1 << 9;
    pub const LINK_POSITION: i32 = 1 << 10;
    pub const LINK_TANGENT: i32 = 1 << 11;
    pub const LINK_OSL_INITIALIZER: i32 = 1 << 12;
    pub const DEFAULT_LINK_MASK: i32 = (1 << 4)
        | (1 << 5)
        | (1 << 6)
        | (1 << 7)
        | (1 << 8)
        | (1 << 9)
        | (1 << 10)
        | (1 << 11)
        | (1 << 12);

    pub fn is_array(&self) -> bool {
        self.type_ >= Type::BOOLEAN_ARRAY
    }

    pub fn type_name(type_: Type) -> &'static str {
        const NAMES: [&str; Type::NUM_TYPES as usize] = [
            "undefined",
            "boolean",
            "float",
            "int",
            "uint",
            "uint64",
            "color",
            "vector",
            "point",
            "normal",
            "point2",
            "closure",
            "string",
            "enum",
            "transform",
            "node",
            "array_boolean",
            "array_float",
            "array_int",
            "array_color",
            "array_vector",
            "array_point",
            "array_normal",
            "array_point2",
            "array_string",
            "array_transform",
            "array_node",
        ];
        NAMES[type_ as usize]
    }

    pub fn is_float3(type_: Type) -> bool {
        matches!(type_, Type::COLOR | Type::VECTOR | Type::POINT | Type::NORMAL)
    }
}

/// `NodeType::Type`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::upper_case_acronyms)]
pub enum NodeKind {
    NONE,
    SHADER,
}

/// What a class of nodes is called and which sockets it has. There is one of each; two are equal if they are the same one.
#[derive(Debug)]
pub struct NodeType {
    pub name: UString,
    pub type_: NodeKind,
    pub base: Option<&'static NodeType>,
    pub inputs: Vec<Arc<SocketType>>,
    pub outputs: Vec<Arc<SocketType>>,
}

impl PartialEq for NodeType {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl NodeType {
    /// The sockets of `base` are put in by the caller (`Sockets::register_sockets` of the base class).
    pub fn new(name: impl Into<UString>, type_: NodeKind, base: Option<&'static NodeType>) -> Self {
        NodeType { name: name.into(), type_, base, inputs: Vec::new(), outputs: Vec::new() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_input(
        &mut self,
        name: &str,
        ui_name: impl Into<UString>,
        type_: Type,
        default_value: Value,
        enum_values: Option<&'static NodeEnum>,
        node_type: Option<fn() -> &'static NodeType>,
        flags: i32,
    ) {
        assert!(self.inputs.len() < SocketModifiedFlags::BITS as usize, "too many sockets");
        self.inputs.push(Arc::new(SocketType {
            name: name.into(),
            type_,
            index: self.inputs.len(),
            default_value: Some(default_value),
            enum_values,
            node_type,
            flags,
            ui_name: ui_name.into(),
        }));
    }

    pub fn register_output(&mut self, name: &str, ui_name: impl Into<UString>, type_: Type) {
        self.outputs.push(Arc::new(SocketType::output(name, ui_name, type_, self.outputs.len())));
    }

    pub fn find_input(&self, name: &str) -> Option<&Arc<SocketType>> {
        self.inputs.iter().find(|socket| socket.name == name)
    }

    pub fn find_output(&self, name: &str) -> Option<&Arc<SocketType>> {
        self.outputs.iter().find(|socket| socket.name == name)
    }
}

impl SocketType {
    pub fn output(name: impl Into<UString>, ui_name: impl Into<UString>, type_: Type, index: usize) -> Self {
        SocketType {
            name: name.into(),
            type_,
            index,
            default_value: None,
            enum_values: None,
            node_type: None,
            flags: SocketType::LINKABLE,
            ui_name: ui_name.into(),
        }
    }
}
