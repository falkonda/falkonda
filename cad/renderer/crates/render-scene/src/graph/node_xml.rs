/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `graph/node_xml.h` and `graph/node_xml.cpp`.
//!
//! The original writes mistakes to its log and goes on. Here they are gathered in [`XMLReader::errors`], so that a scene with
//! something unknown in it can be refused instead of being drawn wrong.

use std::collections::HashMap;

use render_math::*;

use super::{Node, NodeRef, SocketType, Type, UString, Value, ValueRef, node_type_is_a};
use crate::util::string::{atof, atoi, format_g, string_iequals, string_split, strtoull};
use crate::util::xml::XmlNode;

/// The nodes that were read, by name.
#[derive(Clone, Default)]
pub struct XMLReader {
    pub node_map: HashMap<UString, NodeRef>,
    pub errors: Vec<String>,
}

fn xml_read_boolean(value: &str) -> bool {
    string_iequals(value, "true") || (atoi(value) != 0)
}

fn xml_write_boolean(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// Groups of `N` numbers, or `None` if there is an incomplete group.
fn xml_read_float_array<const N: usize>(attr: &str) -> Option<Vec<[f32; N]>> {
    let values: Vec<f32> = string_split(attr).map(|t| atof(t) as f32).collect();
    let (groups, rest) = values.as_chunks::<N>();
    rest.is_empty().then(|| groups.to_vec())
}

fn to_transform(v: [f32; 12]) -> Transform {
    make_transform(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11])
}

/// Reads the sockets of a node from the attributes of an element. `node_ref` is what other nodes point at it with.
/// Attributes that are no sockets are left alone, as some elements have attributes of their own.
pub fn xml_read_node(reader: &mut XMLReader, node: &mut dyn Node, node_ref: NodeRef, xml_node: &XmlNode) {
    if let Some(name) = xml_node.attribute("name") {
        node.set_name(name.into());
    }

    for socket in &node.node_type().inputs {
        if socket.type_ == SocketType::CLOSURE || socket.type_ == SocketType::UNDEFINED {
            continue;
        }
        if socket.flags & SocketType::INTERNAL != 0 {
            continue;
        }

        let Some(attr) = xml_node.attribute(&socket.name) else { continue };

        let mut incomplete = false;
        let mut floats = |value: Option<Value>| {
            incomplete = value.is_none();
            value
        };
        let find = |name: &str| {
            let target = socket.node_type.expect("sockets for nodes know what they point at")();
            reader.node_map.get(&UString::from(name)).copied().filter(|n| node_type_is_a(n.node_type, target))
        };

        let value = match socket.type_ {
            Type::BOOLEAN => Some(Value::Boolean(xml_read_boolean(attr))),
            Type::BOOLEAN_ARRAY => Some(Value::BooleanArray(string_split(attr).map(xml_read_boolean).collect())),
            Type::FLOAT => Some(Value::Float(atof(attr) as f32)),
            Type::FLOAT_ARRAY => floats(
                xml_read_float_array::<1>(attr).map(|v| Value::FloatArray(v.into_iter().map(|v| v[0]).collect())),
            ),
            Type::INT => Some(Value::Int(atoi(attr))),
            Type::UINT => Some(Value::Uint(atoi(attr) as u32)),
            Type::UINT64 => Some(Value::Uint64(strtoull(attr))),
            /* The original gives every element the first number. */
            Type::INT_ARRAY => Some(Value::IntArray(string_split(attr).map(atoi).collect())),
            Type::COLOR | Type::VECTOR | Type::POINT | Type::NORMAL => {
                floats(match xml_read_float_array::<3>(attr).as_deref() {
                    Some([[x, y, z]]) => Some(Value::Float3(make_float3(*x, *y, *z))),
                    _ => None,
                })
            }
            Type::COLOR_ARRAY | Type::VECTOR_ARRAY | Type::POINT_ARRAY | Type::NORMAL_ARRAY => {
                floats(xml_read_float_array::<3>(attr).map(|v| {
                    Value::Float3Array(v.into_iter().map(|[x, y, z]| PackedFloat3 { x, y, z }).collect())
                }))
            }
            Type::POINT2 => floats(match xml_read_float_array::<2>(attr).as_deref() {
                Some([[x, y]]) => Some(Value::Float2(make_float2(*x, *y))),
                _ => None,
            }),
            Type::POINT2_ARRAY => floats(
                xml_read_float_array::<2>(attr)
                    .map(|v| Value::Float2Array(v.into_iter().map(|[x, y]| make_float2(x, y)).collect())),
            ),
            Type::STRING => Some(Value::String(attr.into())),
            Type::ENUM => {
                let value = socket.enum_values.and_then(|e| e.value(attr)).map(Value::Enum);
                if value.is_none() {
                    reader.errors.push(format!("Unknown value \"{attr}\" for attribute \"{}\"", socket.name));
                }
                value
            }
            Type::STRING_ARRAY => Some(Value::StringArray(string_split(attr).map(UString::from).collect())),
            Type::TRANSFORM => floats(match xml_read_float_array::<12>(attr).as_deref() {
                Some([v]) => Some(Value::Transform(to_transform(*v))),
                _ => None,
            }),
            Type::TRANSFORM_ARRAY => floats(
                xml_read_float_array::<12>(attr)
                    .map(|v| Value::TransformArray(v.into_iter().map(to_transform).collect())),
            ),
            Type::NODE => {
                let value = find(attr);
                if value.is_none() {
                    reader.errors.push(format!("Unknown node \"{attr}\" for attribute \"{}\"", socket.name));
                }
                value.map(|n| Value::Node(Some(n)))
            }
            Type::NODE_ARRAY => {
                /* Where the original puts null pointers, this is a mistake. */
                let value: Option<Vec<_>> = string_split(attr).map(find).collect();
                if value.is_none() {
                    reader.errors.push(format!("Unknown node in \"{attr}\" for attribute \"{}\"", socket.name));
                }
                value.map(Value::NodeArray)
            }
            Type::CLOSURE | Type::UNDEFINED | Type::NUM_TYPES => None,
        };
        if incomplete {
            /* The original leaves the value as it was and says nothing. */
            reader.errors.push(format!("Wrong number of values for attribute \"{}\": \"{attr}\"", socket.name));
        }
        if let Some(value) = value {
            node.set(socket, value);
        }
    }

    if !node.name().empty() {
        reader.node_map.insert(node.name().clone(), node_ref);
    }
}

fn join<T>(values: &[T], write: impl Fn(&T) -> String) -> String {
    values.iter().map(write).collect::<Vec<_>>().join(" ")
}

fn write_transform(tfm: &Transform) -> String {
    /* The original writes the last row too, though its reader takes 12 numbers only and so cannot read it again. */
    let rows = [tfm.x, tfm.y, tfm.z];
    join(&rows, |r| join(&[r.x, r.y, r.z, r.w], |v| format_g(*v as f64, 6)))
}

/// Writes the sockets that do not have their default value. `node_name` gives the name of a node that is pointed at.
/// Numbers of vectors are written with 6 digits, as in the original.
pub fn xml_write_node<'a>(
    node: &dyn Node,
    xml_root: &'a mut XmlNode,
    node_name: &dyn Fn(NodeRef) -> UString,
) -> &'a mut XmlNode {
    let xml_node = xml_root.append_child(&node.node_type().name);

    xml_node.attributes.push(("name".into(), node.name().to_string()));

    let g = |v: f32| format_g(v as f64, 6);
    let g3 = |v: &PackedFloat3| format!("{} {} {}", g(v.x), g(v.y), g(v.z));
    let g2 = |v: &Float2| format!("{} {}", g(v.x), g(v.y));

    for socket in &node.node_type().inputs {
        if socket.type_ == SocketType::CLOSURE || socket.type_ == SocketType::UNDEFINED {
            continue;
        }
        if socket.flags & SocketType::INTERNAL != 0 {
            continue;
        }
        if node.has_default_value(socket) {
            continue;
        }

        let attr = match node.get_value(socket.index) {
            ValueRef::Boolean(v) => xml_write_boolean(v).to_string(),
            ValueRef::BooleanArray(v) => join(v, |v| xml_write_boolean(*v).to_string()),
            ValueRef::Float(v) => format_g(v as f64, 17),
            ValueRef::FloatArray(v) => join(v, |v| g(*v)),
            ValueRef::Int(v) => v.to_string(),
            ValueRef::Uint(v) => v.to_string(),
            ValueRef::Uint64(v) => v.to_string(),
            ValueRef::IntArray(v) => join(v, |v| v.to_string()),
            ValueRef::Float3(v) => g3(&v.into()),
            ValueRef::Float3Array(v) => join(v, g3),
            ValueRef::Float2(v) => g2(&v),
            ValueRef::Float2Array(v) => join(v, g2),
            ValueRef::String(_) | ValueRef::Enum(_) => node.get_string(socket).to_string(),
            ValueRef::StringArray(v) => join(v, |v| v.to_string()),
            ValueRef::Transform(v) => write_transform(&v),
            ValueRef::TransformArray(v) => join(v, write_transform),
            ValueRef::Node(v) => v.map(node_name).unwrap_or_default().to_string(),
            ValueRef::NodeArray(v) => join(&v, |v| node_name(*v).to_string()),
            ValueRef::Closure => continue,
        };
        xml_node.attributes.push((socket.name.to_string(), attr));
    }

    xml_node
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    node_enum! {
        static KIND: "first" => 1u8, "second" => 2u8
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    struct ThingId(u32);
    impl NodeReference for ThingId {
        fn target_type() -> &'static NodeType {
            Thing::get_node_type()
        }
        fn to_ref(self) -> NodeRef {
            NodeRef { node_type: Self::target_type(), index: self.0 }
        }
        fn from_ref(node: NodeRef) -> Self {
            ThingId(node.index)
        }
    }

    node_define! {
        /// Part of a node.
        #[derive(Debug)]
        pub struct Part {
            SOCKET_POINT(place, "Place", make_float3(1.0, 2.0, 3.0));
            SOCKET_BOOLEAN(r#on, "On", false, SocketType::INTERNAL);
        }
    }

    node_define! {
        pub struct Thing: "thing" {
            SOCKET_NODE(friend: ThingId, "Friend");
            SOCKET_NODE_ARRAY(others: ThingId, "Others");
        }
    }

    node_define! {
        /// With everything.
        pub struct Special: "special", SHADER {
            BASE(thing: Thing);
            SOCKET_FLOAT(r#type, "Type", 0.5);
            GROUP(part: Part);
            SOCKET_ENUM(kind: u8, "Kind", KIND, 2);
            SOCKET_IN_CLOSURE(surface, "Surface");
            SOCKET_IN_INT(count, "Count", 7, SocketType::LINK_NORMAL);
            SOCKET_TRANSFORM(tfm, "Transform", transform_identity());
            SOCKET_FLOAT_ARRAY(curve, "Curve", Vec::new());
            SOCKET_STRING(file, "File", UString::new());
            SOCKET_OUT_COLOR(color, "Color");
        }
        fields {
            /// Not a socket.
            extra: Option<Vec<i32>> = Some(vec![1, 2]),
        }
    }

    fn read(node: &mut Special, text: &str) -> XMLReader {
        let mut reader = XMLReader::default();
        reader.node_map.insert("a".into(), NodeRef { node_type: Special::get_node_type(), index: 4 });
        reader.node_map.insert("b".into(), NodeRef { node_type: Thing::get_node_type(), index: 5 });
        let xml = XmlNode::parse(text).unwrap();
        let node_ref = NodeRef { node_type: node.node_type(), index: 9 };
        xml_read_node(&mut reader, node, node_ref, &xml.children[0]);
        reader
    }

    #[test]
    fn node_type_and_defaults() {
        let t = Special::get_node_type();
        let names: Vec<_> = t.inputs.iter().map(|s| s.name.to_string()).collect();
        assert_eq!(
            names,
            ["friend", "others", "type", "part.place", "part.on", "kind", "surface", "count", "tfm", "curve", "file"]
        );
        assert!(t.inputs.iter().enumerate().all(|(i, s)| s.index == i));
        assert_eq!(t.find_input("count").unwrap().flags, SocketType::LINKABLE | SocketType::LINK_NORMAL);
        assert_eq!(t.outputs[0].ui_name, "Color");
        assert_eq!(t.type_, NodeKind::SHADER);

        let node = Special::default();
        assert_eq!(node.name(), &"special");
        assert_eq!((node.r#type, node.kind, node.count), (0.5, 2, 7));
        assert_eq!(node.extra, Some(vec![1, 2]));
        assert!(node.is_a(Thing::get_node_type()) && !Thing::default().is_a(t));
        for socket in &t.inputs {
            assert!(node.has_default_value(socket), "{}", socket.name);
        }
    }

    #[test]
    fn marks_changes() {
        let mut node = Special::default();
        assert!(node.type_is_modified());
        node.clear_modified();
        node.set_type(0.5);
        node.set_curve(Vec::new());
        assert!(!node.is_modified());
        node.set_type(0.25);
        node.thing.set_friend(Some(ThingId(3)));
        assert!(node.type_is_modified() && node.thing.friend_is_modified() && !node.count_is_modified());
        assert_eq!(node.node_references()[0].index, 3);
        node.clear_modified();
        node.set_curve(vec![0.0]);
        node.clear_modified();
        node.set_curve(vec![-0.0]);
        assert!(node.curve_is_modified(), "arrays are compared bit by bit");
        assert_eq!(node.get_total_size_in_bytes(), 8 + 4 + 16 + 1 + 4 + 4 + 48 + 4 + 8);
    }

    #[test]
    fn reads_and_writes_xml() {
        let mut node = Special::default();
        let reader = read(
            &mut node,
            "<special name=\"n\" friend=\"b\" others=\"a b\" type=\"0.1\" part.place=\"3 2\t1\" part.on=\"true\" kind=\"first\" \
             count=\"12x\" tfm=\"1 2 3 4 5 6 7 8 9 10 11 12\" curve=\"1 2.5e-1\" file=\"a b.png\" surface=\"1\" unknown=\"1\" />",
        );
        assert_eq!(reader.errors, [""; 0]);
        assert_eq!(reader.node_map[&UString::from("n")].index, 9);
        assert_eq!((node.thing.friend, &node.thing.others[..]), (Some(ThingId(5)), &[ThingId(4), ThingId(5)][..]));
        assert_eq!((node.r#type, node.kind, node.count, &node.curve[..]), (0.1, 1, 12, &[1.0, 0.25][..]));
        assert!(node.part.place == make_float3(3.0, 2.0, 1.0) && !node.part.on);
        assert_eq!(node.tfm.y.w, 8.0);
        assert_eq!(node.file, "a b.png");

        let mut root = XmlNode::new("cycles");
        let names = |n: NodeRef| if n.index == 4 { "a".into() } else { "b".into() };
        let written = xml_write_node(&node, &mut root, &names).to_string();
        let mut again = Special::default();
        assert_eq!(read(&mut again, &written).errors, [""; 0]);
        assert!(again.equals_node(&node), "{written}");
        let (mut a, mut b) = (Md5Hash::new(), Md5Hash::new());
        node.hash(&mut a);
        again.hash(&mut b);
        assert_eq!(a.get_hex(), b.get_hex());
    }

    #[test]
    fn mistakes_are_told() {
        let mut node = Special::default();
        for (text, error) in [
            ("kind=\"third\"", "Unknown value \"third\" for attribute \"kind\""),
            ("friend=\"c\"", "Unknown node \"c\" for attribute \"friend\""),
            ("part.place=\"1 2\"", "Wrong number of values for attribute \"part.place\": \"1 2\""),
            ("tfm=\"1\"", "Wrong number of values for attribute \"tfm\": \"1\""),
        ] {
            assert_eq!(read(&mut node, &format!("<special {text}/>")).errors, [error]);
        }
        assert!(node.equals_node(&Special::default()));
    }

    #[test]
    fn copies_values() {
        let (mut a, mut b) = (Special::default(), Special::default());
        a.set_type(3.0);
        b.clear_modified();
        let t = Special::get_node_type();
        let socket = t.find_input("type").unwrap();
        b.copy_value(socket, &a, socket);
        assert_eq!(b.r#type, 3.0);
        assert!(!b.is_modified());
        assert!(b.equals_value(&a, socket));
    }
}
