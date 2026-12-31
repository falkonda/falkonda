//! A U3D file (ECMA-363, fourth edition), put together block by block.
//!
//! Written from the published standard. Every mesh is a "base mesh": exact, in one level of detail.

use crate::bits::{Bits, Seen};
use ecad_space::Place;
use std::collections::HashMap;

/// A mesh has fewer corners than this, so that their numbers stay short.
const MOST_POINTS: usize = 16_000;

/// How something looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Paint {
    /// Red, green and blue as on screen, 0 to 1.
    pub color: [f32; 3],
    pub opacity: f32,
    /// 0 for chalk.
    pub shine: f32,
    pub is_metal: bool,
}

/// Triangles of one colour. Each corner has a point and a normal.
#[derive(Clone, PartialEq, Debug)]
pub struct Skin {
    pub paint: Paint,
    pub points: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Where in the list of things it hangs.
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Group,
    /// One of the shapes.
    Shape(usize),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Node {
    pub name: String,
    /// An earlier one of the nodes.
    pub parent: Option<usize>,
    pub place: Place,
    pub what: What,
    /// Its triangles are seen from behind, too.
    pub both_sides: bool,
}

/// Everything that is to be seen. Lengths are millimetres.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Model {
    pub shapes: Vec<Vec<Skin>>,
    pub nodes: Vec<Node>,
}

impl Model {
    pub fn group(&mut self, name: &str, parent: Option<usize>) -> usize {
        self.add(name, parent, Place::default(), What::Group, false)
    }

    pub fn add(&mut self, name: &str, parent: Option<usize>, place: Place, what: What, both_sides: bool) -> usize {
        self.nodes.push(Node { name: name.to_owned(), parent, place, what, both_sides });
        self.nodes.len() - 1
    }

    /// Every node with its place in the whole, and the shape it shows.
    pub fn shown(&self) -> impl Iterator<Item = (&Node, Place, &[Skin])> {
        self.nodes.iter().filter_map(|n| {
            let What::Shape(shape) = n.what else { return None };
            let mut place = n.place;
            let mut up = n.parent;
            while let Some(i) = up {
                place = self.nodes[i].place.after(&place);
                up = self.nodes[i].parent;
            }
            Some((n, place, self.shapes[shape].as_slice()))
        })
    }

    pub fn triangle_count(&self) -> usize {
        self.shown().map(|(_, _, skins)| skins.iter().map(|s| s.triangles.len()).sum::<usize>()).sum()
    }
}

/// The kinds of blocks.
mod kind {
    pub const HEAD: u32 = 0x0044_3355;
    pub const CHAIN: u32 = 0xFFFF_FF14;
    pub const GROUP: u32 = 0xFFFF_FF21;
    pub const NODE: u32 = 0xFFFF_FF22;
    pub const MESH: u32 = 0xFFFF_FF31;
    pub const BASE: u32 = 0xFFFF_FF3B;
    pub const SHADING: u32 = 0xFFFF_FF45;
    pub const SHADER: u32 = 0xFFFF_FF53;
    pub const MATERIAL: u32 = 0xFFFF_FF54;
}

fn block(out: &mut Vec<u8>, kind: u32, data: &[u8]) {
    for v in [kind, data.len() as u32, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// A row of blocks that work on one thing, as one block.
fn chain(out: &mut Vec<u8>, name: &str, kind_of: u32, inner: &[(u32, Vec<u8>)]) {
    let mut b = Bits::default();
    b.text(name);
    b.u32(kind_of);
    b.u32(0);
    let mut data = b.finish();
    data.resize(data.len().next_multiple_of(4), 0);
    data.extend((inner.len() as u32).to_le_bytes());
    inner.iter().for_each(|(kind, own)| block(&mut data, *kind, own));
    block(out, kind::CHAIN, &data);
}

/// A mesh as it is written: every point and every normal once.
#[derive(Default)]
struct Mesh {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    /// The number of its colour, then a point and a normal for each corner.
    faces: Vec<(u32, [[u32; 2]; 3])>,
}

#[derive(Default)]
struct Known(HashMap<[u32; 3], u32>);

impl Known {
    fn number(&mut self, v: [f32; 3], all: &mut Vec<[f32; 3]>) -> u32 {
        // Zero has two signs.
        *self.0.entry(v.map(|c| (c + 0.0).to_bits())).or_insert_with(|| {
            all.push(v);
            all.len() as u32 - 1
        })
    }
}

/// Cuts a shape into meshes that are small enough.
fn meshes(skins: &[Skin]) -> Vec<Mesh> {
    let mut out = Vec::new();
    let (mut mesh, mut points, mut normals) = (Mesh::default(), Known::default(), Known::default());
    for (i, s) in skins.iter().enumerate() {
        for t in &s.triangles {
            let [a, b, c] = t.map(|k| s.points[k as usize]);
            if a == b || b == c || a == c {
                continue;
            }
            if mesh.points.len().max(mesh.normals.len()) + 3 > MOST_POINTS {
                out.push(std::mem::take(&mut mesh));
                (points, normals) = Default::default();
            }
            let corner = |k: u32| {
                // Hundredths of a micrometre say nothing and don't pack well.
                let p = s.points[k as usize].map(|v| ((f64::from(v) * 1e4).round() / 1e4) as f32);
                let n = s.normals[k as usize].map(|v| (v * 1e3).round() / 1e3);
                [points.number(p, &mut mesh.points), normals.number(n, &mut mesh.normals)]
            };
            mesh.faces.push((i as u32, t.map(corner)));
        }
    }
    if !mesh.faces.is_empty() {
        out.push(mesh);
    }
    out
}

/// What is known about a mesh before its triangles come.
fn declared(name: &str, m: &Mesh, colors: usize) -> Vec<u8> {
    let mut b = Bits::default();
    b.text(name);
    b.u32(0);
    b.u32(0);
    for n in [m.faces.len(), m.points.len(), m.normals.len(), 0, 0, 0, colors] {
        b.u32(n as u32);
    }
    for i in 0..colors {
        // No colours at the corners, and no pictures.
        [0, 0, i as u32].into_iter().for_each(|v| b.u32(v));
    }
    // It has all points from the start.
    [m.points.len() as u32; 2].into_iter().for_each(|v| b.u32(v));
    // How finely later steps were rounded. There are none.
    [1000; 3].into_iter().for_each(|v| b.u32(v));
    b.floats([1e-3; 5]);
    // From here on normals at the same point are one. They are exact already.
    b.floats([0.999, 0.985, 0.999]);
    b.u32(0);
    b.finish()
}

fn base(name: &str, m: &Mesh) -> Vec<u8> {
    let mut b = Bits::default();
    b.text(name);
    b.u32(0);
    for n in [m.faces.len(), m.points.len(), m.normals.len(), 0, 0, 0] {
        b.u32(n as u32);
    }
    b.floats(m.points.iter().chain(&m.normals).flatten().copied());
    let (points, normals) = (m.points.len() as u32, m.normals.len() as u32);
    let mut colors = Seen::default();
    for (color, corners) in &m.faces {
        b.seen(*color, &mut colors);
        for [p, n] in corners {
            b.below(*p, points);
            b.below(*n, normals);
        }
    }
    b.finish()
}

/// Paints are written once and go by their number.
#[derive(Default)]
struct Paints(Vec<Paint>);

impl Paints {
    fn name(&mut self, p: Paint) -> String {
        let i = self.0.iter().position(|o| *o == p).unwrap_or_else(|| {
            self.0.push(p);
            self.0.len() - 1
        });
        format!("Color {}", i + 1)
    }

    fn write(&self, out: &mut Vec<u8>) {
        for (i, p) in self.0.iter().enumerate() {
            let name = format!("Color {}", i + 1);
            let mut b = Bits::default();
            b.text(&name);
            // It is lit.
            b.u32(1);
            b.f32(0.0);
            // Nothing is left out by how clear it is, and what is clear is mixed with what lies behind.
            [0x617, 0x606, 1, 0, 0].into_iter().for_each(|v| b.u32(v));
            b.text(&name);
            block(out, kind::SHADER, &b.finish());

            let mut b = Bits::default();
            b.text(&name);
            b.u32(0x3F);
            b.floats(p.color.map(|c| c * 0.3));
            b.floats(p.color);
            b.floats([0.5 * p.shine; 3]);
            b.floats([0.0; 3]);
            b.floats([0.1 + 0.4 * p.shine, p.opacity]);
            block(out, kind::MATERIAL, &b.finish());
        }
    }
}

fn parent(b: &mut Bits, name: &str, place: &Place) {
    b.u32(1);
    b.text(name);
    for (axis, last) in place.axes.iter().chain([&place.origin]).zip([0.0, 0.0, 0.0, 1.0]) {
        b.floats(*axis);
        b.f32(last);
    }
}

/// The whole file.
pub fn write(model: &Model) -> Vec<u8> {
    let mut declarations = Vec::new();
    let mut rest = Vec::new();
    let mut paints = Paints::default();

    let pieces: Vec<Vec<Mesh>> = {
        use rayon::prelude::*;
        model.shapes.par_iter().map(|s| meshes(s)).collect()
    };
    let shape = |i: usize, k: usize| format!("Shape {}.{}", i + 1, k + 1);

    // Names in the list have to differ.
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut own = |name: &str| {
        let name = if name.trim().is_empty() { "Part" } else { name.trim() };
        let mut name = name.to_owned();
        loop {
            let n = taken.entry(name.clone()).or_default();
            *n += 1;
            if *n == 1 {
                return name;
            }
            name = format!("{name} ({n})");
        }
    };
    let mut names: Vec<String> = Vec::new();
    for node in &model.nodes {
        let above = node.parent.map_or(String::new(), |p| names[p].clone());
        let name = own(&node.name);
        let group = |name: &str, above: &str, place: &Place| {
            let mut b = Bits::default();
            b.text(name);
            parent(&mut b, above, place);
            b.finish()
        };
        let What::Shape(s) = node.what else {
            block(&mut declarations, kind::GROUP, &group(&name, &above, &node.place));
            names.push(name);
            continue;
        };
        let is_cut = pieces[s].len() > 1;
        if is_cut {
            block(&mut declarations, kind::GROUP, &group(&name, &above, &node.place));
        }
        for k in 0..pieces[s].len() {
            let still = Place::default();
            let (piece, above, place) = if is_cut { (own(&name), &name, &still) } else { (name.clone(), &above, &node.place) };
            let mut b = Bits::default();
            b.text(&piece);
            parent(&mut b, above, place);
            b.text(&shape(s, k));
            b.u32(if node.both_sides { 3 } else { 1 });
            let mut shading = Bits::default();
            shading.text(&piece);
            [1, 1, model.shapes[s].len() as u32].into_iter().for_each(|v| shading.u32(v));
            for skin in &model.shapes[s] {
                shading.u32(1);
                shading.text(&paints.name(skin.paint));
            }
            chain(&mut declarations, &piece, 0, &[(kind::NODE, b.finish()), (kind::SHADING, shading.finish())]);
        }
        names.push(name);
    }
    for (i, all) in pieces.iter().enumerate() {
        for (k, m) in all.iter().enumerate() {
            let name = shape(i, k);
            chain(&mut declarations, &name, 1, &[(kind::MESH, declared(&name, m, model.shapes[i].len()))]);
            block(&mut rest, kind::BASE, &base(&name, m));
        }
    }
    paints.write(&mut declarations);

    let head = |declared: usize, whole: usize| {
        let mut b = Bits::default();
        // Version and extras: none, as in the files that others write. That lengths are millimetres can only be said by
        // an extra that older readers do not know.
        [0; 2].into_iter().for_each(|v| b.u32(v));
        b.u32(declared as u32);
        b.u32(whole as u32);
        b.u32(0);
        // UTF-8.
        b.u32(106);
        let mut out = Vec::new();
        block(&mut out, kind::HEAD, &b.finish());
        out
    };
    let own = head(0, 0).len();
    let declared = own + declarations.len();
    let mut out = head(declared, declared + rest.len());
    out.append(&mut declarations);
    out.append(&mut rest);
    out
}
