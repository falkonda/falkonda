/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `app/cycles_xml.h` and `app/cycles_xml.cpp`: reads scenes from XML files.
//!
//! The original writes mistakes to its log and goes on. Here they are gathered in `XMLReader::errors`, so that a scene with
//! something unknown in it can be refused instead of being drawn wrong.

use render_kernel::types::*;
use render_math::*;

use crate::graph::{Node, NodeRef, NodeReference, UString, XMLReader, xml_read_node};
use crate::scene::attribute::{Attribute, AttributeBuffer, TypeDesc, standard_type_element};
use crate::scene::geometry::GeometryNode;
use crate::scene::light::{AreaLight, BackgroundLight, PointLight, SpotLight, SunLight};
use crate::scene::mesh::Mesh;
use crate::scene::object::Object;
use crate::scene::pass::Pass;
use crate::scene::shader::{Shader, ShaderChanges};
use crate::scene::shader_graph::{InputRef, OutputRef, ShaderGraph};
use crate::scene::shader_nodes::{ConvertNode, EnvironmentTextureNode, IESLightNode, ImageTextureNode, create};
use crate::scene::{NodeId, Scene, SceneError};
use crate::util::path::{path_dirname, path_filename, path_join};
use crate::util::string::{atof, atoi, string_iequals, string_split};
use crate::util::xml::XmlNode;

/* XML reading state */

#[derive(Clone)]
struct XMLReadState {
    /// Nodes that have a name.
    reader: XMLReader,
    /// Current transform state.
    tfm: Transform,
    /// Smooth normal state.
    smooth: bool,
    /// Current shader.
    shader: NodeId<Shader>,
    /// Base path to current file.
    base: String,
    /// Current object.
    object: Option<NodeId<Object>>,
    /// How many files are open, one inside the other.
    depth: u32,
}

impl XMLReadState {
    fn error(&mut self, what: String) {
        self.reader.errors.push(what);
    }

    /// Runs `read` with a copy of the state, and keeps nothing of what it changes but the mistakes it found.
    fn substate(&mut self, read: impl FnOnce(&mut XMLReadState)) {
        let errors = std::mem::take(&mut self.reader.errors);
        let mut substate = self.clone();
        substate.reader.errors = errors;
        read(&mut substate);
        self.reader.errors = substate.reader.errors;
    }
}

/* Attribute Reading */

fn xml_read_int(node: &XmlNode, name: &str) -> Option<i32> {
    node.attribute(name).map(atoi)
}

fn xml_read_int_array(node: &XmlNode, name: &str) -> Option<Vec<i32>> {
    node.attribute(name).map(|value| string_split(value).map(atoi).collect())
}

fn xml_read_float_array(node: &XmlNode, name: &str) -> Option<Vec<f32>> {
    node.attribute(name).map(|value| string_split(value).map(|token| atof(token) as f32).collect())
}

/// Exactly `N` numbers.
fn xml_read_floats<const N: usize>(node: &XmlNode, name: &str) -> Option<[f32; N]> {
    xml_read_float_array(node, name)?.try_into().ok()
}

fn xml_read_float3_array(state: &mut XMLReadState, node: &XmlNode, name: &str) -> Option<Vec<PackedFloat3>> {
    let array = xml_read_float_array(node, name)?;
    let (points, rest) = array.as_chunks::<3>();
    if !rest.is_empty() {
        state.error(format!("The number of values of \"{name}\" is not a multiple of three"));
    }
    Some(points.iter().map(|&[x, y, z]| make_float3(x, y, z).into()).collect())
}

fn xml_equal_string(node: &XmlNode, name: &str, value: &str) -> bool {
    node.attribute(name).is_some_and(|attr| string_iequals(attr, value))
}

/* Camera */

fn xml_read_camera(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    let cam = &mut scene.camera;

    cam.set_full_width(xml_read_int(node, "width").unwrap_or(-1));
    cam.set_full_height(xml_read_int(node, "height").unwrap_or(-1));

    let node_ref = NodeRef { node_type: cam.node_type(), index: 0 };
    xml_read_node(&mut state.reader, cam, node_ref, node);

    cam.set_matrix(state.tfm);

    cam.need_flags_update = true;
    let need_motion = scene.need_motion();
    scene.camera.update(need_motion);
}

/* Shader */

/// Reads the settings and the graph of a shader. `shader_ref` is what other nodes point at the shader with, `base` the folder
/// that names of files start from.
pub fn xml_read_shader_graph(
    reader: &mut XMLReader,
    shader: &mut Shader,
    shader_ref: NodeRef,
    graph_node: &XmlNode,
    base: &str,
) -> ShaderChanges {
    xml_read_node(reader, shader, shader_ref, graph_node);

    let mut graph = ShaderGraph::new();
    let errors = &mut reader.errors;

    /* local state, shader nodes can't link to nodes outside the shader graph */
    let mut graph_reader = XMLReader::default();
    let output = NodeRef {
        node_type: graph.output_node().node_type(),
        index: ShaderGraph::OUTPUT as u32,
    };
    graph_reader.node_map.insert("output".into(), output);

    for node in &graph_node.children {
        let mut node_name = &node.name[..];

        if node_name == "connect" {
            /* connect nodes */
            let from_tokens: Vec<&str> =
                string_split(node.attribute("from").unwrap_or("")).collect();
            let to_tokens: Vec<&str> = string_split(node.attribute("to").unwrap_or("")).collect();

            if let (&[from_node_name, from_socket_name], &[to_node_name, to_socket_name]) =
                (&from_tokens[..], &to_tokens[..])
            {
                /* find nodes and sockets */
                let mut output = None;
                let mut input = None;

                match graph_reader.node_map.get(&UString::from(from_node_name)) {
                    Some(fromnode) => {
                        let outputs = &graph.node(fromnode.index as usize).outputs;
                        output = outputs
                            .iter()
                            .rposition(|out| string_iequals(&out.socket_type.name, from_socket_name))
                            .map(|index| OutputRef {
                                parent: fromnode.index as usize,
                                index,
                            });

                        if output.is_none() {
                            errors.push(format!(
                                "Unknown output socket name \"{from_socket_name}\" on \"{from_node_name}\"."
                            ));
                        }
                    }
                    None => errors.push(format!("Unknown shader node name \"{from_node_name}\"")),
                }

                match graph_reader.node_map.get(&UString::from(to_node_name)) {
                    Some(tonode) => {
                        let inputs = &graph.node(tonode.index as usize).inputs;
                        input = inputs
                            .iter()
                            .rposition(|r#in| string_iequals(&r#in.socket_type.name, to_socket_name))
                            .map(|index| InputRef {
                                parent: tonode.index as usize,
                                index,
                            });

                        if input.is_none() {
                            errors.push(format!("Unknown input socket name \"{to_socket_name}\" on \"{to_node_name}\""));
                        }
                    }
                    None => errors.push(format!("Unknown shader node name \"{to_node_name}\"")),
                }

                /* connect */
                if let (Some(output), Some(input)) = (output, input) {
                    graph.connect(output, input);
                }
            } else {
                errors.push("Invalid from or to value for connect node.".to_string());
            }

            continue;
        }

        /* exception for name collision */
        if node_name == "background" {
            node_name = "background_shader";
        }

        let Some(class) = create(node_name) else {
            errors.push(format!("Unknown shader node \"{}\"", node.name));
            continue;
        };

        /* The original reads and writes at places of the stack that nobody owns. */
        if let Some(convert) = class.downcast_ref::<ConvertNode>()
            && !convert.is_possible()
        {
            errors.push(format!("Shader node \"{}\": there is no such conversion", node.name));
            continue;
        }

        let id = graph.create_node_boxed(class);
        let class = &mut graph.node_mut(id).class;
        let node_ref = NodeRef {
            node_type: class.node_type(),
            index: id as u32,
        };
        xml_read_node(&mut graph_reader, &mut **class, node_ref, node);

        if let Some(img) = class.downcast_mut::<ImageTextureNode>() {
            let filename = path_join(base, &img.filename);
            img.set_filename(filename.into());
        } else if let Some(env) = class.downcast_mut::<EnvironmentTextureNode>() {
            let filename = path_join(base, &env.filename);
            env.set_filename(filename.into());
        } else if let Some(ies) = class.downcast_mut::<IESLightNode>()
            && !ies.filename.is_empty()
        {
            let filename = path_join(base, &ies.filename);
            ies.set_filename(filename.into());
        }
    }

    errors.extend(graph_reader.errors);
    errors.append(&mut graph.warnings);

    shader.set_graph(graph);
    shader.tag_update()
}

/// Fills the shader `id` of the scene.
fn xml_read_scene_shader(state: &mut XMLReadState, scene: &mut Scene, id: NodeId<Shader>, node: &XmlNode) {
    let shader = &mut scene.shaders[id];
    let changes = xml_read_shader_graph(&mut state.reader, shader, id.to_ref(), node, &state.base);
    scene.shader_apply_changes(id, changes);
}

fn xml_read_shader(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    let id = scene.create_shader(Shader::default());
    xml_read_scene_shader(state, scene, id, node);
}

/* Background */

fn xml_read_background(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    /* Background Settings */
    let background = &mut scene.background;
    let node_ref = NodeRef { node_type: background.node_type(), index: 0 };
    xml_read_node(&mut state.reader, background, node_ref, node);

    /* Background Shader */
    let shader = scene.default_background;
    xml_read_scene_shader(state, scene, shader, node);
}

/* Mesh */

/// Calls `corner` with the three corners of every triangle, and `face` with the number of its polygon. Corners are counted
/// over all polygons.
fn for_each_triangle(nverts: &[i32], mut triangle: impl FnMut(usize, [usize; 3])) {
    let mut first = 0;
    for (face, &n) in nverts.iter().enumerate() {
        let n = n as usize;
        for j in 0..n - 2 {
            triangle(face, [first, first + j + 1, first + j + 2]);
        }
        first += n;
    }
}

/// `values` for each corner of the triangles, given as `N` numbers for each corner of the polygons.
fn corner_values<const N: usize, T>(
    nverts: &[i32],
    values: &[f32],
    name: &str,
    make: impl Fn([f32; N]) -> T,
) -> Result<Vec<T>, String> {
    let (values, rest) = values.as_chunks::<N>();
    let num_corners: usize = nverts.iter().map(|n| *n as usize).sum();
    if values.len() != num_corners || !rest.is_empty() {
        return Err(format!("\"{name}\" does not have {N} numbers for each of {num_corners} corners"));
    }
    let mut result = Vec::new();
    for_each_triangle(nverts, |_, corners| result.extend(corners.map(|corner| make(values[corner]))));
    Ok(result)
}

/// Reference scenes of the Rust port: `<attribute name="" type="float|vector|color|rgba" element="vertex|face|corner"
/// value="" />` inside `<mesh>`. Faces and corners are those of the polygons, as for "UV".
fn xml_read_mesh_attributes(mesh: &mut Mesh, mesh_node: &XmlNode, nverts: &[i32]) -> Result<(), String> {
    for node in mesh_node.children_named("attribute") {
        let name = node.attribute("name").unwrap_or("");
        let type_ = node.attribute("type").unwrap_or("float");
        let element = node.attribute("element").unwrap_or("vertex");
        let value = xml_read_float_array(node, "value").unwrap_or_default();

        let sizes = mesh.element_sizes();
        let num_verts = mesh.num_verts();
        let std = Attribute::name_standard(name);
        let attributes = &mut mesh.geometry.attributes;
        let attr = if std != ATTR_STD_NONE {
            if standard_type_element(attributes.geometry_type, std).is_none() {
                return Err(format!("A mesh has no attribute \"{name}\""));
            }
            attributes.add(std, &sizes)
        } else {
            let type_ = match type_ {
                "float" => TypeDesc::TypeFloat,
                "vector" => TypeDesc::TypeVector,
                "color" => TypeDesc::TypeColor,
                "rgba" => TypeDesc::TypeRGBA,
                _ => return Err(format!("Unknown type \"{type_}\" of the attribute \"{name}\"")),
            };
            let element = match element {
                "vertex" => ATTR_ELEMENT_VERTEX,
                "face" => ATTR_ELEMENT_FACE,
                "corner" => ATTR_ELEMENT_CORNER,
                _ => return Err(format!("Unknown element \"{element}\" of the attribute \"{name}\"")),
            };
            attributes.add_name(&name.into(), type_, element, &sizes)
        };

        /* Which value every stored element takes. */
        let mut index = Vec::new();
        if attr.element & ATTR_ELEMENT_VERTEX != 0 {
            index.extend(0..num_verts);
        } else {
            let per_face = attr.element & ATTR_ELEMENT_FACE != 0;
            for_each_triangle(nverts, |face, corners| {
                if per_face {
                    index.push(face);
                } else {
                    index.extend(corners);
                }
            });
        }

        fn pick<const N: usize, T>(value: &[f32], index: &[usize], make: impl Fn([f32; N]) -> T) -> Option<Vec<T>> {
            let (value, _) = value.as_chunks::<N>();
            index.iter().map(|i| value.get(*i).map(|v| make(*v))).collect()
        }
        let float3 = |[x, y, z]: [f32; 3]| PackedFloat3::from(make_float3(x, y, z));
        let float4 = |[x, y, z, w]: [f32; 4]| make_float4(x, y, z, w);
        let enough = match &attr.center {
            AttributeBuffer::Float(_) => pick(&value, &index, |[x]| x).map(|v| attr.set_data(0, v)),
            AttributeBuffer::Float3(_) => pick(&value, &index, float3).map(|v| attr.set_data(0, v)),
            AttributeBuffer::Float4(_) => pick(&value, &index, float4).map(|v| attr.set_data(0, v)),
            AttributeBuffer::Uchar4(_) => {
                pick(&value, &index, |v| color_float4_to_uchar4(float4(v))).map(|v| attr.set_data(0, v))
            }
            _ => return Err(format!("The attribute \"{name}\" cannot be given this way")),
        };
        if enough.is_none() {
            return Err(format!("Not enough values for attribute \"{name}\""));
        }
    }
    Ok(())
}

/// Reference scenes of the Rust port: `<mesh shaders="a b" face_shader="0 1 1">` gives polygons different shaders.
fn xml_read_mesh_shaders(scene: &Scene, mesh: &mut Mesh, node: &XmlNode, nverts: &[i32]) -> Result<(), String> {
    let Some(names) = node.attribute("shaders") else {
        return Ok(());
    };
    let mut used_shaders = Vec::new();
    for name in string_split(names) {
        let shader = scene.shaders.iter_ids().find(|(_, shader)| **shader.name() == *name);
        used_shaders.push(shader.ok_or_else(|| format!("Unknown shader \"{name}\""))?.0);
    }
    let face_shader = xml_read_int_array(node, "face_shader").unwrap_or_default();
    if face_shader.len() != nverts.len() {
        return Err(format!("face_shader of \"{names}\" does not fit the faces"));
    }
    mesh.geometry.set_used_shaders(used_shaders);
    let mut shader = Vec::with_capacity(mesh.num_triangles());
    for_each_triangle(nverts, |face, _| shader.push(face_shader[face]));
    mesh.set_shader(shader);
    Ok(())
}

fn xml_read_mesh(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) -> Result<(), String> {
    /* xml_add_mesh */
    let existing = state.object.filter(|id| scene.geometry[scene.objects[*id].geometry_id()].is_mesh());
    let geometry_id = if let Some(object) = existing {
        /* Use existing object and mesh */
        scene.objects[object].set_tfm(state.tfm);
        scene.objects[object].geometry_id()
    } else {
        /* Create mesh */
        let mesh = scene.create_geometry(Mesh::new());

        /* Create object. */
        let mut object = Object::default();
        object.set_geometry(Some(mesh));
        object.set_tfm(state.tfm);
        scene.create_object(object);

        mesh
    };

    let mut geometry = scene.geometry.take(geometry_id);
    let result = match &mut *geometry {
        GeometryNode::Mesh(mesh) => xml_read_mesh_data(state, scene, mesh, node),
        _ => Err("An object without a mesh".to_string()),
    };
    scene.geometry.put(geometry_id, geometry);
    result
}

fn xml_read_mesh_data(
    state: &mut XMLReadState,
    scene: &Scene,
    mesh: &mut Mesh,
    node: &XmlNode,
) -> Result<(), String> {
    let mut used_shaders = mesh.geometry.used_shaders.clone();
    used_shaders.push(state.shader);
    mesh.geometry.set_used_shaders(used_shaders);

    /* read vertices and polygons */
    let positions = xml_read_float3_array(state, node, "P").unwrap_or_default();
    let verts = xml_read_int_array(node, "verts").unwrap_or_default();
    let nverts = xml_read_int_array(node, "nverts").unwrap_or_default();

    if let Some(subdivision) = node.attribute("subdivision")
        && !string_iequals(subdivision, "none")
    {
        return Err(SceneError::unsupported(format!("a mesh with subdivision \"{subdivision}\"")).to_string());
    }
    if let Some(n) = nverts.iter().find(|n| **n < 3) {
        return Err(format!("A polygon with {n} corners"));
    }
    if nverts.iter().map(|n| *n as i64).sum::<i64>() != verts.len() as i64 {
        return Err("The number of corners in \"verts\" does not fit \"nverts\"".to_string());
    }
    if let Some(v) = verts.iter().find(|v| usize::try_from(**v).map_or(true, |v| v >= positions.len())) {
        return Err(format!("Vertex {v} is used, there are {}", positions.len()));
    }

    /* create vertices */
    let num_triangles = nverts.iter().map(|n| *n as usize - 2).sum();
    let num_verts = positions.len();
    mesh.resize_mesh(num_verts, num_triangles);
    mesh.set_position(positions);

    /* create triangles */
    let mut triangles = Vec::with_capacity(num_triangles * 3);
    for_each_triangle(&nverts, |_, corners| triangles.extend(corners.map(|corner| verts[corner])));
    mesh.set_triangles(triangles);
    mesh.set_smooth(vec![state.smooth; num_triangles]);
    mesh.set_shader(vec![0; num_triangles]);

    xml_read_mesh_shaders(scene, mesh, node, &nverts)?;

    mesh.tag_triangles_modified();
    mesh.tag_shader_modified();
    mesh.tag_smooth_modified();

    xml_read_mesh_attributes(mesh, node, &nverts)?;

    let sizes = mesh.element_sizes();

    /* Vertex normals */
    let name = Attribute::standard_name(ATTR_STD_VERTEX_NORMAL);
    if let Some(normals) = xml_read_float3_array(state, node, name) {
        if normals.len() != num_verts {
            return Err(format!("{} normals for {num_verts} vertices", normals.len()));
        }
        let normals: Vec<PackedNormal> = normals.into_iter().map(|n| Float3::from(n).into()).collect();
        mesh.geometry.attributes.add(ATTR_STD_VERTEX_NORMAL, &sizes).set_data(0, normals);
    }

    /* UV map */
    let name = Attribute::standard_name(ATTR_STD_UV);
    if let Some(uv) = xml_read_float_array(node, "UV").or_else(|| xml_read_float_array(node, name)) {
        let values = corner_values(&nverts, &uv, "UV", |[x, y]| make_float2(x, y))?;
        mesh.geometry.attributes.add(ATTR_STD_UV, &sizes).set_data(0, values);
    }

    /* Tangents */
    let name = Attribute::standard_name(ATTR_STD_UV_TANGENT);
    if let Some(tangents) = xml_read_float_array(node, name) {
        let values = corner_values(&nverts, &tangents, name, |[x, y, z]| PackedFloat3::from(make_float3(x, y, z)))?;
        mesh.geometry.attributes.add(ATTR_STD_UV_TANGENT, &sizes).set_data(0, values);
    }

    /* Tangent signs */
    let name = Attribute::standard_name(ATTR_STD_UV_TANGENT_SIGN);
    if let Some(signs) = xml_read_float_array(node, name) {
        let values = corner_values(&nverts, &signs, name, |[sign]| sign)?;
        mesh.geometry.attributes.add(ATTR_STD_UV_TANGENT_SIGN, &sizes).set_data(0, values);
    }

    /* we don't yet support arbitrary attributes, for now add vertex
     * coordinates as generated coordinates if requested */
    if scene.attribute_needs().need_attribute(&mesh.geometry, ATTR_STD_GENERATED) {
        let position = mesh.get_position().to_vec();
        mesh.geometry.attributes.add(ATTR_STD_GENERATED, &sizes).set_data(0, position);
    }
    Ok(())
}

/* Light */

fn xml_read_light(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    /* Create light. */
    let Some(light_type) = node.attribute("light_type") else {
        state.error("A light without light_type".to_string());
        return;
    };

    let light: GeometryNode = match light_type {
        "point" => PointLight::new().into(),
        "sun" => SunLight::new().into(),
        "background" => BackgroundLight::new().into(),
        "area" => AreaLight::new().into(),
        "spot" => SpotLight::new().into(),
        _ => {
            state.error(format!("Unknown light_type \"{light_type}\""));
            return;
        }
    };
    let light_id = scene.create_geometry(light);
    let light = &mut scene.geometry[light_id];
    light.set_used_shaders(vec![state.shader]);

    /* Create object. */
    let mut object = Object::default();
    object.set_tfm(state.tfm);
    object.set_visibility(PATH_RAY_VISIBILITY_ALL as u32 & !(PATH_RAY_VISIBILITY_CAMERA as u32));
    object.set_geometry(Some(light_id));

    let light_ref = NodeRef { node_type: light.node().node_type(), ..light_id.to_ref() };
    xml_read_node(&mut state.reader, light.node_mut(), light_ref, node);

    /* Reference scenes of the Rust port: visibility, lightgroup and so on belong to the object. */
    let object_id = scene.create_object(object);
    xml_read_node(&mut state.reader, &mut scene.objects[object_id], object_id.to_ref(), node);
}

/* Transform */

fn xml_read_transform(state: &mut XMLReadState, node: &XmlNode) {
    /* The original leaves out a matrix with another count of numbers, and takes zeros for the others. */
    fn read<const N: usize>(state: &mut XMLReadState, node: &XmlNode, name: &str) -> Option<[f32; N]> {
        node.attribute(name)?;
        let values = xml_read_floats(node, name);
        if values.is_none() {
            state.error(format!("\"{name}\" of a transform needs {N} numbers"));
        }
        values
    }

    if let Some(matrix) = read::<16>(state, node, "matrix") {
        let row = |i: usize| make_float4(matrix[i], matrix[i + 1], matrix[i + 2], matrix[i + 3]);
        let projection = ProjectionTransform { x: row(0), y: row(4), z: row(8), w: row(12) };
        state.tfm = state.tfm * projection_to_transform(&projection_transpose(projection));
    }

    if let Some([x, y, z]) = read(state, node, "translate") {
        state.tfm = state.tfm * transform_translate(make_float3(x, y, z));
    }

    if let Some([angle, x, y, z]) = read(state, node, "rotate") {
        state.tfm = state.tfm * transform_rotate(angle * (M_PI_F / 180.0), make_float3(x, y, z));
    }

    if let Some([x, y, z]) = read(state, node, "scale") {
        state.tfm = state.tfm * transform_scale(make_float3(x, y, z));
    }
}

/* State */

fn xml_read_state(state: &mut XMLReadState, scene: &Scene, node: &XmlNode) {
    /* Read shader */
    if let Some(name) = node.attribute("shader") {
        match scene.shaders.iter_ids().find(|(_, shader)| **shader.name() == *name) {
            Some((id, _)) => state.shader = id,
            None => state.error(format!("Unknown shader \"{name}\"")),
        }
    }

    /* Read object */
    if let Some(name) = node.attribute("object") {
        match find_object(scene, name) {
            Some(id) => state.object = Some(id),
            None => state.error(format!("Unknown object \"{name}\"")),
        }
    }

    /* read smooth/flat */
    if xml_equal_string(node, "interpolation", "smooth") {
        state.smooth = true;
    } else if xml_equal_string(node, "interpolation", "flat") {
        state.smooth = false;
    }
}

/* Object */

fn find_object(scene: &Scene, name: &str) -> Option<NodeId<Object>> {
    scene.objects.iter_ids().find(|(_, object)| **object.name() == *name).map(|(id, _)| id)
}

fn xml_read_object(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    /* create mesh */
    let mesh = scene.create_geometry(Mesh::new());

    /* create object */
    let mut object = Object::default();
    object.set_geometry(Some(mesh));
    object.set_tfm(state.tfm);
    let id = scene.create_object(object);

    xml_read_node(&mut state.reader, &mut scene.objects[id], id.to_ref(), node);
}

/// Reference scenes of the Rust port: `<instance of="name" />` is a further object with the geometry of the object "name",
/// placed by the current transform. It takes the attributes of `<object>`.
fn xml_read_instance(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    let name = node.attribute("of").unwrap_or("");
    let Some(original) = find_object(scene, name) else {
        state.error(format!("Unknown object \"{name}\""));
        return;
    };
    let mut object = Object::default();
    object.set_geometry(scene.objects[original].geometry);
    object.set_tfm(state.tfm);
    let id = scene.create_object(object);
    xml_read_node(&mut state.reader, &mut scene.objects[id], id.to_ref(), node);
}

/// Reference scenes of the Rust port: `<pass type="normal" name="normal" />` asks for a pass.
fn xml_read_pass(state: &mut XMLReadState, scene: &mut Scene, node: &XmlNode) {
    let mut pass = Pass::default();
    let pass_ref = NodeRef { node_type: pass.node_type(), index: scene.passes.len() as u32 };
    xml_read_node(&mut state.reader, &mut pass, pass_ref, node);
    scene.create_pass(pass);
}

/* Scene */

fn xml_read_scene(state: &mut XMLReadState, scene: &mut Scene, scene_node: &XmlNode) {
    for node in &scene_node.children {
        match &node.name.to_ascii_lowercase()[..] {
            "film" => {
                let node_ref = NodeRef { node_type: scene.film.node_type(), index: 0 };
                xml_read_node(&mut state.reader, &mut scene.film, node_ref, node);
            }
            "integrator" => {
                let node_ref = NodeRef { node_type: scene.integrator.node_type(), index: 0 };
                xml_read_node(&mut state.reader, &mut scene.integrator, node_ref, node);
            }
            "camera" => xml_read_camera(state, scene, node),
            "shader" => xml_read_shader(state, scene, node),
            "background" => xml_read_background(state, scene, node),
            "mesh" => {
                if let Err(error) = xml_read_mesh(state, scene, node) {
                    state.error(error);
                }
            }
            "light" => xml_read_light(state, scene, node),
            "instance" => xml_read_instance(state, scene, node),
            "pass" => xml_read_pass(state, scene, node),
            "transform" => state.substate(|substate| {
                xml_read_transform(substate, node);
                xml_read_scene(substate, scene, node);
            }),
            "state" => state.substate(|substate| {
                xml_read_state(substate, scene, node);
                xml_read_scene(substate, scene, node);
            }),
            "include" => {
                if let Some(src) = node.attribute("src") {
                    xml_read_include(state, scene, src);
                }
            }
            "object" => state.substate(|substate| {
                xml_read_object(substate, scene, node);
                xml_read_scene(substate, scene, node);
            }),
            _ => state.error(format!("Unknown node \"{}\"", node.name)),
        }
    }
}

/* Include */

/// More files than this inside each other are a file that includes itself.
const MAX_INCLUDE_DEPTH: u32 = 64;

fn xml_read_include(state: &mut XMLReadState, scene: &mut Scene, src: &str) {
    if state.depth >= MAX_INCLUDE_DEPTH {
        state.error(format!("\"{src}\": too many files include each other"));
        return;
    }

    /* open XML document */
    let path = path_join(&state.base, src);
    let doc = std::fs::read_to_string(&path).map_err(|error| error.to_string());
    let doc = doc.and_then(|text| XmlNode::parse(&text).map_err(|error| error.to_string()));

    match doc {
        Ok(doc) => state.substate(|substate| {
            substate.base = path_dirname(&path).to_string();
            substate.depth += 1;
            match doc.child("cycles") {
                Some(cycles) => xml_read_scene(substate, scene, cycles),
                None => substate.error(format!("\"{src}\" has no <cycles>")),
            }
        }),
        Err(error) => state.error(format!("\"{src}\" read error: {error}")),
    }
}

/* File */

/// Adds what the file describes to the scene. Everything wrong with the file is in the error, one line for each.
pub fn xml_read_file(scene: &mut Scene, filepath: &str) -> Result<(), SceneError> {
    let mut state = XMLReadState {
        reader: XMLReader::default(),
        tfm: transform_identity(),
        smooth: false,
        shader: scene.default_surface,
        base: path_dirname(filepath).to_string(),
        object: None,
        depth: 0,
    };

    xml_read_include(&mut state, scene, path_filename(filepath));

    scene.params.bvh_static = true;

    if state.reader.errors.is_empty() { Ok(()) } else { Err(SceneError::new(state.reader.errors.join("\n"))) }
}
