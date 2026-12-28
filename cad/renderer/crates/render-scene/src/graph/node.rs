/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `graph/node.h` and `graph/node.cpp`, and `ustring`.
//!
//! The original reaches the values of a node through offsets into the struct. Here `node_define!` writes two functions for
//! each class that read and write a value by the number of its socket ([`Sockets`]); everything general is built on them.

use std::any::Any;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use render_math::*;

use super::node_type::{NodeType, SocketModifiedFlags, SocketType};

/// Text that is cheap to copy. In place of `ustring`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UString(Option<Arc<str>>);

impl UString {
    pub const fn new() -> Self {
        UString(None)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_deref().unwrap_or("")
    }

    pub fn empty(&self) -> bool {
        self.0.is_none()
    }
}

impl Default for UString {
    fn default() -> Self {
        UString::new()
    }
}

impl From<&str> for UString {
    fn from(s: &str) -> Self {
        /* The empty text has one form only, so that `==` can be derived. */
        UString((!s.is_empty()).then(|| s.into()))
    }
}

impl From<String> for UString {
    fn from(s: String) -> Self {
        s.as_str().into()
    }
}

impl From<&String> for UString {
    fn from(s: &String) -> Self {
        s.as_str().into()
    }
}

impl From<&UString> for UString {
    fn from(s: &UString) -> Self {
        s.clone()
    }
}

impl Deref for UString {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for UString {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq<str> for UString {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for UString {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for UString {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other
    }
}

impl fmt::Display for UString {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.pad(self.as_str())
    }
}

impl fmt::Debug for UString {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

/// Which node a NODE socket points at, without its Rust type: number of the node within its list, and what it is.
/// In place of `Node *`.
#[derive(Clone, Copy, Debug)]
pub struct NodeRef {
    pub node_type: &'static NodeType,
    pub index: u32,
}

impl PartialEq for NodeRef {
    /// A socket points at one kind of nodes only, so the number says which one it is.
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

/// What a NODE socket holds: a number that knows what it points at, such as `NodeId<Shader>`.
pub trait NodeReference: Copy {
    /// The class the node must be of, or be derived from.
    fn target_type() -> &'static NodeType;
    fn to_ref(self) -> NodeRef;
    /// Only called when `target_type` fits.
    fn from_ref(node: NodeRef) -> Self;
}

/// Value of a socket.
#[derive(Clone, Debug)]
pub enum Value {
    Boolean(bool),
    Float(f32),
    Int(i32),
    Uint(u32),
    Uint64(u64),
    Float3(Float3),
    Float2(Float2),
    Closure,
    String(UString),
    Enum(i32),
    Transform(Transform),
    Node(Option<NodeRef>),
    BooleanArray(Vec<bool>),
    FloatArray(Vec<f32>),
    IntArray(Vec<i32>),
    Float3Array(Vec<PackedFloat3>),
    Float2Array(Vec<Float2>),
    StringArray(Vec<UString>),
    TransformArray(Vec<Transform>),
    NodeArray(Vec<NodeRef>),
}

/// Value of a socket, where it is.
#[derive(Clone, Debug)]
pub enum ValueRef<'a> {
    Boolean(bool),
    Float(f32),
    Int(i32),
    Uint(u32),
    Uint64(u64),
    Float3(Float3),
    Float2(Float2),
    Closure,
    String(&'a UString),
    Enum(i32),
    Transform(Transform),
    Node(Option<NodeRef>),
    BooleanArray(&'a [bool]),
    FloatArray(&'a [f32]),
    IntArray(&'a [i32]),
    Float3Array(&'a [PackedFloat3]),
    Float2Array(&'a [Float2]),
    StringArray(&'a [UString]),
    TransformArray(&'a [Transform]),
    NodeArray(Vec<NodeRef>),
}

impl Value {
    pub fn as_ref(&self) -> ValueRef<'_> {
        match self {
            Value::Boolean(v) => ValueRef::Boolean(*v),
            Value::Float(v) => ValueRef::Float(*v),
            Value::Int(v) => ValueRef::Int(*v),
            Value::Uint(v) => ValueRef::Uint(*v),
            Value::Uint64(v) => ValueRef::Uint64(*v),
            Value::Float3(v) => ValueRef::Float3(*v),
            Value::Float2(v) => ValueRef::Float2(*v),
            Value::Closure => ValueRef::Closure,
            Value::String(v) => ValueRef::String(v),
            Value::Enum(v) => ValueRef::Enum(*v),
            Value::Transform(v) => ValueRef::Transform(*v),
            Value::Node(v) => ValueRef::Node(*v),
            Value::BooleanArray(v) => ValueRef::BooleanArray(v),
            Value::FloatArray(v) => ValueRef::FloatArray(v),
            Value::IntArray(v) => ValueRef::IntArray(v),
            Value::Float3Array(v) => ValueRef::Float3Array(v),
            Value::Float2Array(v) => ValueRef::Float2Array(v),
            Value::StringArray(v) => ValueRef::StringArray(v),
            Value::TransformArray(v) => ValueRef::TransformArray(v),
            Value::NodeArray(v) => ValueRef::NodeArray(v.clone()),
        }
    }
}

fn float2_bits(a: Float2) -> [u32; 2] {
    [a.x.to_bits(), a.y.to_bits()]
}

fn float3_bits(a: PackedFloat3) -> [u32; 3] {
    [a.x.to_bits(), a.y.to_bits(), a.z.to_bits()]
}

fn transform_bits(a: Transform) -> [[u32; 4]; 3] {
    [a.x, a.y, a.z].map(|r| [r.x.to_bits(), r.y.to_bits(), r.z.to_bits(), r.w.to_bits()])
}

/// Elements of array sockets, compared as `memcmp` of the original does.
pub trait SameBits {
    fn same_bits(&self, other: &Self) -> bool;
}

macro_rules! same_bits {
    ($($t:ty: $bits:expr;)+) => {$(
        impl SameBits for $t {
            fn same_bits(&self, other: &Self) -> bool {
                $bits(*self) == $bits(*other)
            }
        }
    )+};
}
same_bits! {
    bool: std::convert::identity;
    i32: std::convert::identity;
    f32: f32::to_bits;
    Float2: float2_bits;
    PackedFloat3: float3_bits;
    Transform: transform_bits;
}
impl SameBits for UString {
    fn same_bits(&self, other: &Self) -> bool {
        self == other
    }
}

pub fn same_array<T: SameBits>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_bits(b))
}

impl ValueRef<'_> {
    pub fn to_value(&self) -> Value {
        match self {
            ValueRef::Boolean(v) => Value::Boolean(*v),
            ValueRef::Float(v) => Value::Float(*v),
            ValueRef::Int(v) => Value::Int(*v),
            ValueRef::Uint(v) => Value::Uint(*v),
            ValueRef::Uint64(v) => Value::Uint64(*v),
            ValueRef::Float3(v) => Value::Float3(*v),
            ValueRef::Float2(v) => Value::Float2(*v),
            ValueRef::Closure => Value::Closure,
            ValueRef::String(v) => Value::String((*v).clone()),
            ValueRef::Enum(v) => Value::Enum(*v),
            ValueRef::Transform(v) => Value::Transform(*v),
            ValueRef::Node(v) => Value::Node(*v),
            ValueRef::BooleanArray(v) => Value::BooleanArray(v.to_vec()),
            ValueRef::FloatArray(v) => Value::FloatArray(v.to_vec()),
            ValueRef::IntArray(v) => Value::IntArray(v.to_vec()),
            ValueRef::Float3Array(v) => Value::Float3Array(v.to_vec()),
            ValueRef::Float2Array(v) => Value::Float2Array(v.to_vec()),
            ValueRef::StringArray(v) => Value::StringArray(v.to_vec()),
            ValueRef::TransformArray(v) => Value::TransformArray(v.to_vec()),
            ValueRef::NodeArray(v) => Value::NodeArray(v.clone()),
        }
    }

    /// `==` of the original: numbers are compared as numbers (0 == -0, NaN is not equal to itself), arrays bit by bit.
    pub fn equals(&self, other: &ValueRef) -> bool {
        use ValueRef::*;
        match (self, other) {
            (Boolean(a), Boolean(b)) => a == b,
            (Float(a), Float(b)) => a == b,
            (Int(a), Int(b)) => a == b,
            (Uint(a), Uint(b)) => a == b,
            (Uint64(a), Uint64(b)) => a == b,
            (Float3(a), Float3(b)) => a == b,
            (Float2(a), Float2(b)) => a == b,
            (Closure, Closure) => true,
            (String(a), String(b)) => a == b,
            (Enum(a), Enum(b)) => a == b,
            (Transform(a), Transform(b)) => a == b,
            (Node(a), Node(b)) => a == b,
            (BooleanArray(a), BooleanArray(b)) => same_array(a, b),
            (FloatArray(a), FloatArray(b)) => same_array(a, b),
            (IntArray(a), IntArray(b)) => same_array(a, b),
            (Float3Array(a), Float3Array(b)) => same_array(a, b),
            (Float2Array(a), Float2Array(b)) => same_array(a, b),
            (StringArray(a), StringArray(b)) => same_array(a, b),
            (TransformArray(a), TransformArray(b)) => same_array(a, b),
            (NodeArray(a), NodeArray(b)) => a == b,
            _ => panic!("sockets of different types compared"),
        }
    }

    /// `memcmp` of the original: the same bits.
    pub fn same_bits(&self, other: &ValueRef) -> bool {
        use ValueRef::*;
        match (self, other) {
            (Float(a), Float(b)) => a.to_bits() == b.to_bits(),
            (Float3(a), Float3(b)) => float3_bits((*a).into()) == float3_bits((*b).into()),
            (Float2(a), Float2(b)) => float2_bits(*a) == float2_bits(*b),
            (Transform(a), Transform(b)) => transform_bits(*a) == transform_bits(*b),
            _ => self.equals(other),
        }
    }

    fn hash(&self, md5: &mut Md5Hash) {
        match self {
            ValueRef::Boolean(v) => md5.append(&[*v as u8]),
            ValueRef::Float(v) => md5.append(&v.to_ne_bytes()),
            ValueRef::Int(v) | ValueRef::Enum(v) => md5.append(&v.to_ne_bytes()),
            ValueRef::Uint(v) => md5.append(&v.to_ne_bytes()),
            ValueRef::Uint64(v) => md5.append(&v.to_ne_bytes()),
            /* Don't compare 4th element used for padding. */
            ValueRef::Float3(v) => ValueRef::Float3Array(&[(*v).into()]).hash(md5),
            ValueRef::Float2(v) => ValueRef::Float2Array(&[*v]).hash(md5),
            ValueRef::Closure => {}
            /* The original takes the address of the text, which is another one with every start of the program. */
            ValueRef::String(v) => {
                md5.append(&v.len().to_ne_bytes());
                md5.append(v.as_bytes());
            }
            ValueRef::Transform(v) => ValueRef::TransformArray(&[*v]).hash(md5),
            ValueRef::Node(v) => md5.append(&v.map_or(-1, |n| n.index as i64).to_ne_bytes()),
            ValueRef::BooleanArray(v) => v.iter().for_each(|v| md5.append(&[*v as u8])),
            ValueRef::FloatArray(v) => v.iter().for_each(|v| md5.append(&v.to_ne_bytes())),
            ValueRef::IntArray(v) => v.iter().for_each(|v| md5.append(&v.to_ne_bytes())),
            ValueRef::Float3Array(v) => {
                v.iter().flat_map(|v| float3_bits(*v)).for_each(|v| md5.append(&v.to_ne_bytes()));
            }
            ValueRef::Float2Array(v) => {
                v.iter().flat_map(|v| float2_bits(*v)).for_each(|v| md5.append(&v.to_ne_bytes()));
            }
            ValueRef::StringArray(v) => v.iter().for_each(|v| ValueRef::String(v).hash(md5)),
            ValueRef::TransformArray(v) => {
                v.iter().flat_map(|v| transform_bits(*v)).flatten().for_each(|v| md5.append(&v.to_ne_bytes()));
            }
            ValueRef::NodeArray(v) => v.iter().for_each(|v| ValueRef::Node(Some(*v)).hash(md5)),
        }
    }

    fn size_in_bytes(&self) -> usize {
        match self {
            ValueRef::Boolean(_) => 1,
            ValueRef::Float(_) | ValueRef::Int(_) | ValueRef::Uint(_) | ValueRef::Enum(_) => 4,
            ValueRef::Uint64(_) | ValueRef::Float2(_) | ValueRef::String(_) | ValueRef::Node(_) => 8,
            ValueRef::Float3(_) => 16,
            ValueRef::Closure => 0,
            ValueRef::Transform(_) => size_of::<Transform>(),
            ValueRef::BooleanArray(v) => v.len(),
            ValueRef::FloatArray(v) => size_of_val(*v),
            ValueRef::IntArray(v) => size_of_val(*v),
            ValueRef::Float3Array(v) => size_of_val(*v),
            ValueRef::Float2Array(v) => size_of_val(*v),
            ValueRef::StringArray(v) => size_of_val(*v),
            ValueRef::TransformArray(v) => size_of_val(*v),
            ValueRef::NodeArray(v) => 4 * v.len(),
        }
    }
}

/// A struct with sockets: a node, the base class of a node, or a part of a node such as `TextureMapping`.
/// Written by `node_define!`.
pub trait Sockets {
    /// How many inputs it has.
    const COUNT: usize;
    fn register_sockets(node_type: &mut NodeType, prefix: &str);
    fn socket_value(&self, index: usize) -> ValueRef<'_>;
    /// Sets the value and nothing else. Panics if it is of another type than the socket.
    fn set_socket_value(&mut self, index: usize, value: Value);
}

/// The same for `dyn Node`.
pub trait SocketValues {
    fn get_value(&self, index: usize) -> ValueRef<'_>;
    fn put_value(&mut self, index: usize, value: Value);
}

impl<T: Sockets> SocketValues for T {
    fn get_value(&self, index: usize) -> ValueRef<'_> {
        self.socket_value(index)
    }
    fn put_value(&mut self, index: usize, value: Value) {
        self.set_socket_value(index, value);
    }
}

/// What all nodes have. The fields of the class `Node` of the original.
#[derive(Clone, Debug)]
pub struct NodeBase {
    pub name: UString,
    pub node_type: &'static NodeType,
    socket_modified: SocketModifiedFlags,
    /// How many sockets point at this node. Whoever holds the nodes keeps it up to date.
    pub ref_count: i32,
}

impl NodeBase {
    /// Everything counts as changed, the name is that of the type.
    pub fn new(node_type: &'static NodeType) -> Self {
        NodeBase { name: node_type.name.clone(), node_type, socket_modified: !0, ref_count: 0 }
    }

    pub fn socket_is_modified(&self, index: usize) -> bool {
        self.socket_modified >> index & 1 != 0
    }

    pub fn tag_socket_modified(&mut self, index: usize) {
        self.socket_modified |= 1 << index;
    }

    pub fn reference_count(&self) -> i32 {
        self.ref_count
    }

    pub fn reference(&mut self) {
        self.ref_count += 1;
    }

    pub fn dereference(&mut self) {
        self.ref_count -= 1;
    }
}

/// Every node: of a shader graph, and everything in the scene with sockets (camera, mesh, light ..).
pub trait Node: SocketValues + Any + Send + Sync {
    fn base(&self) -> &NodeBase;
    fn base_mut(&mut self) -> &mut NodeBase;

    fn node_type(&self) -> &'static NodeType {
        self.base().node_type
    }

    fn name(&self) -> &UString {
        &self.base().name
    }

    fn set_name(&mut self, name: UString) {
        self.base_mut().name = name;
    }

    /* set values */

    /// Sets a value and marks the socket as changed if it is another one. The value must be of the type of the socket.
    fn set(&mut self, input: &SocketType, value: Value) {
        /* An array that was changed already is taken without comparing. */
        if !(input.is_array() && self.socket_is_modified(input))
            && self.get_value(input.index).equals(&value.as_ref())
        {
            return;
        }
        self.put_value(input.index, value);
        self.base_mut().tag_socket_modified(input.index);
    }

    /* get values */

    fn get_int(&self, input: &SocketType) -> i32 {
        match self.get_value(input.index) {
            ValueRef::Int(v) | ValueRef::Enum(v) => v,
            _ => panic!("socket {} is not a whole number", input.name),
        }
    }

    fn get_float(&self, input: &SocketType) -> f32 {
        match self.get_value(input.index) {
            ValueRef::Float(v) => v,
            _ => panic!("socket {} is not a number", input.name),
        }
    }

    fn get_float3(&self, input: &SocketType) -> Float3 {
        match self.get_value(input.index) {
            ValueRef::Float3(v) => v,
            _ => panic!("socket {} is not a vector or colour", input.name),
        }
    }

    /// The text of a STRING socket or the name of the value of an ENUM socket.
    fn get_string(&self, input: &SocketType) -> UString {
        match self.get_value(input.index) {
            ValueRef::String(v) => v.clone(),
            ValueRef::Enum(v) => input.enum_values.and_then(|e| e.name(v)).unwrap_or("").into(),
            _ => panic!("socket {} is not text", input.name),
        }
    }

    /* generic values operations */

    fn has_default_value(&self, input: &SocketType) -> bool {
        match &input.default_value {
            Some(value) => self.get_value(input.index).same_bits(&value.as_ref()),
            None => true,
        }
    }

    fn set_default_value(&mut self, input: &SocketType) {
        if let Some(value) = &input.default_value {
            self.put_value(input.index, value.clone());
        }
    }

    fn equals_value(&self, other: &dyn Node, socket: &SocketType) -> bool {
        self.get_value(socket.index).equals(&other.get_value(socket.index))
    }

    /// Takes over a value of another node without marking the socket as changed.
    fn copy_value(&mut self, socket: &SocketType, other: &dyn Node, other_socket: &SocketType) {
        self.put_value(socket.index, other.get_value(other_socket.index).to_value());
    }

    fn set_value(&mut self, socket: &SocketType, other: &dyn Node, other_socket: &SocketType) {
        self.set(socket, other.get_value(other_socket.index).to_value());
    }

    /* equals */

    fn equals_node(&self, other: &dyn Node) -> bool {
        assert!(self.node_type() == other.node_type());
        self.node_type().inputs.iter().all(|socket| self.equals_value(other, socket))
    }

    /// compute hash of node and its socket values
    fn hash(&self, md5: &mut Md5Hash) {
        md5.append(self.node_type().name.as_bytes());
        for socket in &self.node_type().inputs {
            md5.append(socket.name.as_bytes());
            self.get_value(socket.index).hash(md5);
        }
    }

    /// Get total size of this node.
    fn get_total_size_in_bytes(&self) -> usize {
        self.node_type().inputs.iter().map(|socket| self.get_value(socket.index).size_in_bytes()).sum()
    }

    /// Type testing, taking into account base classes.
    fn is_a(&self, node_type: &NodeType) -> bool {
        node_type_is_a(self.node_type(), node_type)
    }

    fn socket_is_modified(&self, input: &SocketType) -> bool {
        self.base().socket_is_modified(input.index)
    }

    fn is_modified(&self) -> bool {
        self.base().socket_modified != 0
    }

    fn tag_modified(&mut self) {
        self.base_mut().socket_modified = !0;
    }

    fn clear_modified(&mut self) {
        self.base_mut().socket_modified = 0;
    }

    /// All nodes this one points at, for counting references.
    fn node_references(&self) -> Vec<NodeRef> {
        let mut nodes = Vec::new();
        for socket in &self.node_type().inputs {
            match self.get_value(socket.index) {
                ValueRef::Node(Some(node)) => nodes.push(node),
                ValueRef::NodeArray(array) => nodes.extend(array),
                _ => {}
            }
        }
        nodes
    }
}

pub fn node_type_is_a(node_type: &NodeType, other: &NodeType) -> bool {
    let mut base = Some(node_type);
    while let Some(t) = base {
        if t == other {
            return true;
        }
        base = t.base;
    }
    false
}
