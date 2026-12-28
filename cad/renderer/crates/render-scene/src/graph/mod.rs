/* SPDX-License-Identifier: Apache-2.0 */

//! The node system (`src/graph` of the original): structs whose values can also be reached by name, for the XML reader, for
//! finding out what was changed, and for the links of shader graphs.
//!
//! ```ignore
//! node_enum! {
//!     static CAMERA_TYPE: "perspective" => CAMERA_PERSPECTIVE, "orthograph" => CAMERA_ORTHOGRAPHIC
//! }
//!
//! node_define! {
//!     /// What it is.
//!     pub struct Camera: "camera" {
//!         SOCKET_FLOAT(fov, "FOV", M_PI_4_F);
//!         SOCKET_ENUM(camera_type: CameraType, "Type", CAMERA_TYPE, CAMERA_PERSPECTIVE);
//!         SOCKET_TRANSFORM_ARRAY(motion, "Motion", Vec::new());
//!         GROUP(viewplane: BoundBox2D);     // sockets `viewplane.left` ..
//!         SOCKET_NODE(shader: NodeId<Shader>, "Shader");
//!         SOCKET_NODE_ARRAY(used_shaders: NodeId<Shader>, "Shaders");
//!     }
//!     fields {
//!         /// No socket.
//!         width: i32 = 1024,
//!     }
//! }
//! ```
//!
//! The kinds of sockets, and the order of their arguments, are those of the C++ macros `SOCKET_*`: name, name for people,
//! (names of the values,) default value, flags. This makes
//!
//! - `struct Camera { pub node: NodeBase, pub fov: f32, pub camera_type: CameraType, pub motion: Vec<Transform>, ..,
//!   pub shader: Option<NodeId<Shader>>, pub used_shaders: Vec<NodeId<Shader>>, pub width: i32 }` with `Clone` and `Default`,
//! - `set_fov(value)`, which marks the socket as changed if the value is another one, `fov_is_modified()`,
//!   `tag_fov_modified()`, and `Camera::get_node_type()`,
//! - the trait [`Node`]: `name()`, `is_modified()`, `tag_modified()`, `clear_modified()`, `node_references()` ..
//!
//! Without a name in quotes (`pub struct TextureMapping { .. }`) the struct is a part of nodes, for `GROUP`: it has no
//! setters. A parent class is a node as well and stands first in its children: `BASE(geometry: Geometry);`. Then the
//! sockets of `Geometry` are also sockets of the child, with the same marks (`mesh.geometry.set_used_shaders(..)`).
//!
//! Pointers to nodes are numbers with a type (`NodeId<Shader>`) for which [`NodeReference`] is written once. Setting a
//! socket does not count references, as the node does not know the one it points at: whoever holds all nodes counts with
//! `node_references()` and writes `NodeBase::ref_count`.

pub mod node;
pub mod node_enum;
pub mod node_type;
pub mod node_xml;

pub use node::*;
pub use node_enum::NodeEnum;
pub use node_type::{NodeKind, NodeType, SocketModifiedFlags, SocketType, Type};
pub use node_xml::{XMLReader, xml_read_node, xml_write_node};
pub use render_node_macro::node_define;

pub use crate::node_enum;
