//! A binary glTF 2.0 file (`.glb`, Khronos), for Blender, web pages and everything else that shows 3D. Written from the
//! published standard.
//!
//! A part keeps its name and is one thing that can be moved. Equal parts share their shape.

use crate::file::{Model, Paint, Skin, What};
use ecad_space::Place;
use serde_json::{Value, json};

/// Millimetres with z up become metres with y up.
const WHOLE: [f32; 16] = [0.001, 0.0, 0.0, 0.0, 0.0, 0.0, -0.001, 0.0, 0.0, 0.001, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];

const FLOATS: u32 = 5126;
const NUMBERS: u32 = 5125;

#[derive(Default)]
struct Out {
    data: Vec<u8>,
    views: Vec<Value>,
    lists: Vec<Value>,
    paints: Vec<Paint>,
}

impl Out {
    /// The number of a list of this data. `kind` is as glTF names it.
    fn list(&mut self, bytes: impl Iterator<Item = [u8; 4]>, target: u32, mut about: Value) -> usize {
        let start = self.data.len();
        self.data.extend(bytes.flatten());
        self.views.push(json!({ "buffer": 0, "byteOffset": start, "byteLength": self.data.len() - start, "target": target }));
        about["bufferView"] = json!(self.views.len() - 1);
        self.lists.push(about);
        self.lists.len() - 1
    }

    fn skin(&mut self, s: &Skin) -> Value {
        let paint = self.paints.iter().position(|p| *p == s.paint).unwrap_or_else(|| {
            self.paints.push(s.paint);
            self.paints.len() - 1
        });
        let edge = |pick: fn(f32, f32) -> f32| -> [f32; 3] {
            std::array::from_fn(|i| s.points.iter().map(|p| p[i]).reduce(pick).unwrap_or(0.0))
        };
        let floats = |all: &[[f32; 3]]| all.as_flattened().iter().map(|v| v.to_le_bytes()).collect::<Vec<_>>().into_iter();
        let points = json!({ "componentType": FLOATS, "count": s.points.len(), "type": "VEC3", "min": edge(f32::min), "max": edge(f32::max) });
        let points = self.list(floats(&s.points), 34962, points);
        // The standard wants normals of length 1.
        let normals: Vec<[f32; 3]> = s.normals.iter().map(|n| unit(*n)).collect();
        let normals = self.list(floats(&normals), 34962, json!({ "componentType": FLOATS, "count": s.normals.len(), "type": "VEC3" }));
        let corners = s.triangles.as_flattened();
        let triangles = json!({ "componentType": NUMBERS, "count": corners.len(), "type": "SCALAR" });
        let triangles = self.list(corners.iter().map(|v| v.to_le_bytes()), 34963, triangles);
        json!({ "attributes": { "POSITION": points, "NORMAL": normals }, "indices": triangles, "material": paint })
    }
}

fn unit(n: [f32; 3]) -> [f32; 3] {
    let length = n.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 1e-9 { n.map(|v| v / length) } else { [0.0, 0.0, 1.0] }
}

/// Column by column.
fn matrix(p: &Place) -> [f32; 16] {
    let [a, b, c] = p.axes;
    let o = p.origin;
    [a[0], a[1], a[2], 0.0, b[0], b[1], b[2], 0.0, c[0], c[1], c[2], 0.0, o[0], o[1], o[2], 1.0]
}

fn material(p: &Paint) -> Value {
    // The file wants light, not what a screen is told.
    let light = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    let [r, g, b] = p.color.map(light);
    let mut out = json!({
        "pbrMetallicRoughness": {
            "baseColorFactor": [r, g, b, p.opacity],
            "metallicFactor": if p.is_metal { 1.0 } else { 0.0 },
            "roughnessFactor": 1.0 - p.shine,
        },
    });
    if p.opacity < 1.0 {
        out["alphaMode"] = json!("BLEND");
    }
    out
}

/// The whole file.
pub fn write(model: &Model, name: &str) -> Vec<u8> {
    let mut out = Out::default();
    let mut meshes = Vec::new();
    // A shape without triangles is no mesh.
    let shapes: Vec<Option<usize>> = model
        .shapes
        .iter()
        .map(|skins| {
            let own: Vec<Value> = skins.iter().filter(|s| !s.triangles.is_empty()).map(|s| out.skin(s)).collect();
            (!own.is_empty()).then(|| {
                meshes.push(json!({ "primitives": own }));
                meshes.len() - 1
            })
        })
        .collect();
    let mut nodes = vec![json!({ "name": name, "matrix": WHOLE })];
    let mut inside: Vec<Vec<usize>> = vec![Vec::new(); model.nodes.len() + 1];
    for (i, n) in model.nodes.iter().enumerate() {
        inside[n.parent.map_or(0, |p| p + 1)].push(i + 1);
        let mut node = json!({ "name": n.name });
        if n.place != Place::default() {
            node["matrix"] = json!(matrix(&n.place));
        }
        if let What::Shape(s) = n.what
            && let Some(mesh) = shapes[s]
        {
            node["mesh"] = json!(mesh);
        }
        nodes.push(node);
    }
    for (node, inside) in nodes.iter_mut().zip(inside).filter(|(_, i)| !i.is_empty()) {
        node["children"] = json!(inside);
    }
    let mut about = json!({
        "asset": { "version": "2.0", "generator": "Falkonda" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": nodes,
    });
    // The standard forbids empty lists.
    if !meshes.is_empty() {
        about["meshes"] = json!(meshes);
        about["materials"] = out.paints.iter().map(material).collect();
        about["bufferViews"] = json!(out.views);
        about["accessors"] = json!(out.lists);
        about["buffers"] = json!([{ "byteLength": out.data.len() }]);
    }
    let mut text = about.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let length = 12 + 8 + text.len() + if out.data.is_empty() { 0 } else { 8 + out.data.len() };
    let mut file = Vec::with_capacity(length);
    for v in [0x4654_6C67, 2, length as u32, text.len() as u32, 0x4E4F_534A] {
        file.extend(u32::to_le_bytes(v));
    }
    file.extend(text);
    if !out.data.is_empty() {
        for v in [out.data.len() as u32, 0x004E_4942] {
            file.extend(v.to_le_bytes());
        }
        file.extend(out.data);
    }
    file
}
