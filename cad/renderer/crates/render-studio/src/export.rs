/* SPDX-License-Identifier: Apache-2.0 */

//! A scene of Cycles as an XML file, from which the original makes the same one, bit by bit: every number is written so
//! that it is read as the same.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Component, Path, PathBuf};

use render_kernel::types::*;
use render_math::*;
use render_scene::graph::{Node, SocketType, ValueRef};
use render_scene::scene::geometry::{GeometryId, GeometryNode};
use render_scene::scene::shader::Shader;
use render_scene::scene::shader_graph::ShaderGraph;
use render_scene::scene::{NodeId, Scene};

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// The shortest text that is this number when it is read with 64 bits and then rounded, as Cycles does.
fn number(v: f32) -> String {
    let short = format!("{v:e}");
    if short.parse::<f64>().is_ok_and(|wide| (wide as f32).to_bits() == v.to_bits()) { short } else { format!("{:e}", v as f64) }
}

fn numbers(values: impl IntoIterator<Item = f32>) -> String {
    let mut text = String::new();
    for v in values {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&number(v));
    }
    text
}

/// The sockets of a node that are not as they are by default, without those that point at other nodes.
fn sockets(node: &dyn Node, leave_out: &[&str]) -> String {
    let mut text = String::new();
    for socket in &node.node_type().inputs {
        if socket.flags & SocketType::INTERNAL != 0 || node.has_default_value(socket) || leave_out.contains(&&*socket.name) {
            continue;
        }
        let three = |v: Float3| [v.x, v.y, v.z];
        let join = |v: Vec<String>| v.join(" ");
        let value = match node.get_value(socket.index) {
            ValueRef::Boolean(v) => v.to_string(),
            ValueRef::BooleanArray(v) => join(v.iter().map(|v| v.to_string()).collect()),
            ValueRef::Float(v) => number(v),
            ValueRef::FloatArray(v) => numbers(v.iter().copied()),
            ValueRef::Int(v) => v.to_string(),
            /* The original reads it as a number with a sign. */
            ValueRef::Uint(v) => (v as i32).to_string(),
            ValueRef::Uint64(v) => v.to_string(),
            ValueRef::IntArray(v) => join(v.iter().map(|v| v.to_string()).collect()),
            ValueRef::Float3(v) => numbers(three(v)),
            ValueRef::Float3Array(v) => numbers(v.iter().flat_map(|v| [v.x, v.y, v.z])),
            ValueRef::Float2(v) => numbers([v.x, v.y]),
            ValueRef::Float2Array(v) => numbers(v.iter().flat_map(|v| [v.x, v.y])),
            ValueRef::String(_) | ValueRef::Enum(_) => node.get_string(socket).to_string(),
            ValueRef::StringArray(v) => join(v.iter().map(|v| v.to_string()).collect()),
            ValueRef::Transform(v) => numbers(rows(&v)),
            ValueRef::TransformArray(v) => numbers(v.iter().flat_map(rows)),
            ValueRef::Node(_) | ValueRef::NodeArray(_) | ValueRef::Closure => continue,
        };
        let _ = write!(text, " {}=\"{}\"", socket.name, escape(&value));
    }
    text
}

/// A direction that is packed into the same bits again. In the plane z = 0 that depends on the sign of z.
fn unpack(packed: PackedNormal) -> Float3 {
    let n = packed.decode();
    let tries = [n.z, 1e-7, -1e-7].map(|z| make_float3(n.x, n.y, z));
    tries.into_iter().find(|n| PackedNormal::from(*n) == packed).unwrap_or(n)
}

fn rows(t: &Transform) -> [f32; 12] {
    [t.x, t.y, t.z].map(|r| [r.x, r.y, r.z, r.w]).as_flattened().try_into().expect("12 numbers")
}

/// `<transform>` takes the columns.
fn matrix(t: &Transform) -> String {
    let r = rows(t);
    let columns = (0..4).flat_map(|k| [r[k], r[4 + k], r[8 + k], if k == 3 { 1.0 } else { 0.0 }]);
    format!("<transform matrix=\"{}\">", numbers(columns))
}

fn graph(out: &mut String, graph: &ShaderGraph, folder: &Path) {
    let name = |id: usize| if id == ShaderGraph::OUTPUT { "output".to_string() } else { format!("n{id}") };
    for node in graph.nodes().filter(|node| node.id != ShaderGraph::OUTPUT) {
        let kind = &node.node_type().name;
        /* The reader knows this one by another name. */
        let kind = if *kind == "background_shader" { "background" } else { kind.as_str() };
        let mut sockets = sockets(&*node.class, &["filename"]);
        if let Some(socket) = node.node_type().inputs.iter().find(|socket| socket.name == "filename") {
            let file = seen_from(folder, &node.class.get_string(socket).to_string());
            let _ = write!(sockets, " filename=\"{}\"", escape(&file));
        }
        let _ = writeln!(out, "\t<{kind} name=\"{}\"{sockets} />", name(node.id));
    }
    for node in graph.nodes() {
        for input in &node.inputs {
            let Some(from) = input.link else { continue };
            let output = &graph.out_socket(from).socket_type.name;
            let input = &input.socket_type.name;
            let _ = writeln!(out, "\t<connect from=\"{} {output}\" to=\"{} {input}\" />", name(from.parent), name(node.id));
        }
    }
}

/// The original looks for pictures from the folder of the scene, also those with a full path.
fn seen_from(folder: &Path, file: &str) -> String {
    let (Ok(from), Ok(to)) = (folder.canonicalize(), Path::new(file).canonicalize()) else { return file.into() };
    let same = from.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    if same == 0 {
        return file.into();
    }
    let up = from.components().skip(same).map(|_| Component::ParentDir);
    up.chain(to.components().skip(same)).collect::<PathBuf>().to_string_lossy().into_owned()
}

/// `folder` is where the file will be.
pub(crate) fn xml(scene: &Scene, folder: &Path) -> String {
    let mut out = String::from("<cycles>\n<!-- Written by render-studio. -->\n");
    /* The camera of the picture from -1 to 1 has no attributes for that. */
    let camera = sockets(&scene.camera, &["matrix", "viewplane.left", "viewplane.right", "viewplane.bottom", "viewplane.top"]);
    let (width, height) = (scene.camera.full_width, scene.camera.full_height);
    let camera = camera.replace(&format!(" full_width=\"{width}\""), "").replace(&format!(" full_height=\"{height}\""), "");
    let _ = writeln!(
        out,
        "{}<camera width=\"{width}\" height=\"{height}\"{camera} full_width=\"{width}\" full_height=\"{height}\" /></transform>",
        matrix(&scene.camera.matrix)
    );
    let _ = writeln!(out, "<film{} />", sockets(&scene.film, &["use_sample_count"]));
    if scene.film.use_sample_count {
        /* The program of the original would turn it off again, but it does not take away a pass. */
        out.push_str("<pass type=\"sample_count\" name=\"\" />\n");
    }
    let _ = writeln!(out, "<integrator{} />", sockets(&scene.integrator, &[]));

    let _ = writeln!(out, "<background{}>", sockets(&scene.background, &[]));
    graph(&mut out, scene.shaders[scene.default_background].given_graph(), folder);
    out.push_str("</background>\n");

    /* Those that the scene had from the beginning are there. */
    let shader_name = |id: NodeId<Shader>| {
        let given = scene.shaders[id].name();
        if given.starts_with("default_") { given.to_string() } else { format!("s{}", id.index()) }
    };
    for (id, shader) in scene.shaders.iter_ids() {
        let name = shader_name(id);
        if name.starts_with("default_") {
            continue;
        }
        let _ = writeln!(out, "<shader name=\"{name}\"{}>", sockets(shader, &[]));
        graph(&mut out, shader.given_graph(), folder);
        out.push_str("</shader>\n");
    }

    let mut first: HashMap<GeometryId, String> = HashMap::new();
    for (i, object) in scene.objects.iter().enumerate() {
        let name = format!("o{i}");
        let id = object.geometry_id();
        let geometry = &scene.geometry[id];
        let place = matrix(&object.tfm);
        let settings = sockets(object, &["tfm", "geometry"]);
        let shaders: Vec<String> = geometry.used_shaders.iter().map(|id| shader_name(*id)).collect();
        match geometry {
            GeometryNode::Mesh(_) if first.contains_key(&id) => {
                let _ = writeln!(out, "{place}<instance name=\"{name}\" of=\"{}\"{settings} /></transform>", first[&id]);
            }
            GeometryNode::Mesh(mesh) => {
                let smooth = mesh.smooth.first().copied().unwrap_or(false);
                let _ = writeln!(
                    out,
                    "{place}<object name=\"{name}\"{settings} /><state object=\"{name}\" shader=\"{}\" interpolation=\"{}\">",
                    shaders[0],
                    if smooth { "smooth" } else { "flat" }
                );
                let list = |values: &[i32]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ");
                let _ = write!(
                    out,
                    "<mesh P=\"{}\" nverts=\"{}\" verts=\"{}\" shaders=\"{}\" face_shader=\"{}\"",
                    numbers(mesh.get_position().iter().flat_map(|p| [p.x, p.y, p.z])),
                    list(&vec![3; mesh.num_triangles()]),
                    list(&mesh.triangles),
                    shaders.join(" "),
                    list(&mesh.shader),
                );
                if let Some(normals) = mesh.geometry.attributes.find(ATTR_STD_VERTEX_NORMAL) {
                    let normals = normals.data::<PackedNormal>(0).iter().map(|n| unpack(*n));
                    let _ = write!(out, " N=\"{}\"", numbers(normals.flat_map(|n| [n.x, n.y, n.z])));
                }
                out.push_str(" /></state></transform>\n");
                first.insert(id, name);
            }
            _ => {
                let _ = writeln!(
                    out,
                    "{place}<state shader=\"{}\"><light name=\"{name}\"{}{settings} /></state></transform>",
                    shaders[0],
                    sockets(geometry.node(), &["light_type"]).replacen("", &light_type(geometry), 1),
                );
            }
        }
    }
    out.push_str("</cycles>\n");
    out
}

fn light_type(geometry: &GeometryNode) -> String {
    let kind = match geometry {
        GeometryNode::PointLight(_) => "point",
        GeometryNode::SpotLight(_) => "spot",
        GeometryNode::AreaLight(_) => "area",
        GeometryNode::SunLight(_) => "sun",
        GeometryNode::BackgroundLight(_) => "background",
        GeometryNode::Mesh(_) => unreachable!("a mesh is no lamp"),
    };
    format!(" light_type=\"{kind}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_directions_are_read_as_they_were() {
        let mut bits = 1u32;
        for i in 0..200_000u32 {
            bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = f32::from_bits(bits);
            if v.is_finite() {
                assert_eq!((number(v).parse::<f64>().unwrap() as f32).to_bits(), bits);
            }
            /* What `PackedNormal::from` makes of any direction, also of those along the axes and in the plane z = 0. */
            let part = |shift: u32| if i % 5 == 0 { ((bits >> shift) & 3) as f32 - 1.0 } else { ((bits >> shift) & 1023) as f32 - 511.0 };
            let packed = PackedNormal::from(make_float3(part(2), part(12), part(22)));
            assert_eq!(PackedNormal::from(unpack(packed)), packed, "{:?}", packed.decode());
        }
    }
}
