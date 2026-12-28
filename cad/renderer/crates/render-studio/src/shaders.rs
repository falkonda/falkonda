/* SPDX-License-Identifier: Apache-2.0 */

//! Materials, lamps and surroundings as shader graphs of Cycles.

use render_kernel::svm::types::*;
use render_math::*;
use render_scene::graph::UString;
use render_scene::scene::shader_graph::{ShaderGraph, ShaderNodeClass};
use render_scene::scene::shader_nodes::*;

use crate::material::*;
use crate::place::{Vec3, across, cross, scale, unit};

pub(crate) fn float3(v: Vec3) -> Float3 {
    make_float3(v[0] as f32, v[1] as f32, v[2] as f32)
}

/// Output of a node: number of the node and name of the socket.
#[derive(Clone, Copy)]
pub(crate) struct Out(usize, &'static str);

pub(crate) struct Graph(pub ShaderGraph);

impl Graph {
    pub fn new() -> Self {
        Graph(ShaderGraph::new())
    }

    pub fn node(&mut self, node: impl ShaderNodeClass) -> usize {
        self.0.create_node(node)
    }

    pub fn link(&mut self, from: Out, node: usize, input: &str) {
        let (from, to) = (self.0.output(from.0, from.1), self.0.input(node, input));
        self.0.connect(from, to);
    }

    pub fn surface(&mut self, from: Out) {
        self.link(from, ShaderGraph::OUTPUT, "Surface");
    }

    fn math(&mut self, math_type: NodeMathType, a: Out, b: f64) -> Out {
        let node = self.node(MathNode { math_type, value2: b as f32, ..Default::default() });
        self.link(a, node, "Value1");
        Out(node, "Value")
    }

    fn math2(&mut self, math_type: NodeMathType, a: Out, b: Out) -> Out {
        let node = self.math(math_type, a, 0.0).0;
        self.link(b, node, "Value2");
        Out(node, "Value")
    }

    fn vector(&mut self, math_type: NodeVectorMathType, a: Out, b: Vec3) -> usize {
        let node = self.node(VectorMathNode { math_type, vector2: float3(b), ..Default::default() });
        self.link(a, node, "Vector1");
        node
    }

    fn along(&mut self, point: Out, direction: Vec3) -> Out {
        Out(self.vector(NODE_VECTOR_MATH_DOT_PRODUCT, point, direction), "Value")
    }

    fn combine(&mut self, parts: [Option<Out>; 3]) -> Out {
        let node = self.node(CombineXYZNode::default());
        for (part, name) in parts.into_iter().zip(["X", "Y", "Z"]) {
            if let Some(part) = part {
                self.link(part, node, name);
            }
        }
        Out(node, "Vector")
    }

    /// Smooth random numbers from 0 to 1, with hills about 1 apart.
    fn noise(&mut self, point: Out, dimensions: i32, detail: f64) -> Out {
        let node = NoiseTextureNode { dimensions, detail: detail as f32, ..Default::default() };
        let node = self.node(node);
        self.link(point, node, "Vector");
        Out(node, "Fac")
    }

    fn range(&mut self, value: Out, from: (f64, f64), to: (f64, f64)) -> Out {
        let node = self.node(MapRangeNode {
            from_min: from.0 as f32,
            from_max: from.1 as f32,
            to_min: to.0 as f32,
            to_max: to.1 as f32,
            clamp: true,
            ..Default::default()
        });
        self.link(value, node, "Value");
        Out(node, "Result")
    }
}

/// Three directions at right angles, the last is the given one.
fn axes(direction: Vec3) -> [Vec3; 3] {
    let z = unit(direction).expect("materials are checked");
    let x = across(z);
    [x, cross(z, x), z]
}

/// `unit`: metres in a unit of the shape.
pub(crate) fn material(m: &Material, metres: f64) -> ShaderGraph {
    let mut g = Graph::new();
    let bsdf = g.node(PrincipledBsdfNode {
        base_color: float3(m.color),
        metallic: m.metal as f32,
        roughness: m.roughness as f32,
        ior: m.refraction as f32,
        transmission_weight: m.glass as f32,
        coat_weight: m.coat as f32,
        coat_roughness: m.coat_roughness as f32,
        emission_color: float3(m.glow),
        emission_strength: m.glow_strength as f32,
        ..Default::default()
    });
    g.surface(Out(bsdf, "BSDF"));

    /* Place in the shape, in millimetres. */
    let mut place = None;
    let mut point = |g: &mut Graph| {
        *place.get_or_insert_with(|| {
            let coordinate = g.node(TextureCoordinateNode::default());
            let node = g.vector(NODE_VECTOR_MATH_SCALE, Out(coordinate, "Object"), [0.0; 3]);
            g.0.get_mut::<VectorMathNode>(node).scale = (metres * 1000.0) as f32;
            Out(node, "Vector")
        })
    };

    let mut normal = None;
    if m.rounded_edges > 0.0 {
        let node = g.node(BevelNode { samples: 8, radius: (m.rounded_edges * 0.001) as f32, ..Default::default() });
        normal = Some(Out(node, "Normal"));
    }

    if let Some(brushed) = &m.brushed {
        let p = point(&mut g);
        /* Where a point lies across the scratches, counted in scratches, and a direction along them. */
        let (grain, direction) = match brushed.direction {
            Grain::Along(direction) => {
                let [x, y, z] = axes(direction);
                let parts = [
                    g.along(p, scale(x, 1.0 / brushed.size)),
                    g.along(p, scale(y, 1.0 / brushed.size)),
                    g.along(p, scale(z, 1.0 / (brushed.size * 300.0))),
                ];
                let direction = g.node(CombineXYZNode { x: z[0] as f32, y: z[1] as f32, z: z[2] as f32, ..Default::default() });
                (g.combine(parts.map(Some)), Out(direction, "Vector"))
            }
            Grain::Around(center, axis) => {
                let axis = unit(axis).expect("materials are checked");
                let from_center = g.vector(NODE_VECTOR_MATH_SUBTRACT, p, center);
                let round = g.vector(NODE_VECTOR_MATH_CROSS_PRODUCT, Out(from_center, "Vector"), axis);
                let length = g.vector(NODE_VECTOR_MATH_LENGTH, Out(round, "Vector"), [0.0; 3]);
                let radius = g.math(NODE_MATH_MULTIPLY, Out(length, "Value"), 1.0 / brushed.size);
                let height = g.along(p, scale(axis, 1.0 / brushed.size));
                (g.combine([Some(radius), Some(height), None]), Out(round, "Vector"))
            }
        };
        let noise = g.noise(grain, 3, 3.0);
        let rough = g.range(noise, (0.25, 0.75), (m.roughness * 0.8, (m.roughness * 1.25).min(1.0)));
        g.link(rough, bsdf, "Roughness");

        if brushed.strength > 0.0 {
            let turn = g.node(VectorTransformNode {
                transform_type: NODE_VECTOR_TRANSFORM_TYPE_VECTOR,
                convert_from: NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT,
                convert_to: NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD,
                ..Default::default()
            });
            g.link(direction, turn, "Vector");
            let node = g.0.get_mut::<PrincipledBsdfNode>(bsdf);
            node.anisotropic = brushed.strength as f32;
            /* Reflections are drawn out across the scratches, a quarter turn from them. */
            node.anisotropic_rotation = 0.25;
            g.link(Out(turn, "Vector"), bsdf, "Tangent");
        }
        normal = Some(bump(&mut g, noise, brushed.size * 0.035 * brushed.strength, normal));
    }

    if let Some(wood) = &m.wood {
        let p = point(&mut g);
        let [x, y, z] = axes(wood.along);
        let ring = wood.ring;
        /* The middle of the tree lies outside of most parts, and no ring is quite round. */
        let slow = {
            let parts = [(x, 9.0), (y, 9.0), (z, 90.0)].map(|(axis, rings)| Some(g.along(p, scale(axis, 1.0 / (ring * rings)))));
            let point = g.combine(parts);
            g.noise(point, 3, 2.0)
        };
        let u = g.along(p, scale(x, 1.0 / ring));
        let v = g.along(p, scale(y, 1.0 / ring));
        let (u, v) = (g.math(NODE_MATH_ADD, u, 7.0), g.math(NODE_MATH_ADD, v, 17.0));
        let flat = g.combine([Some(u), Some(v), None]);
        let radius = Out(g.vector(NODE_VECTOR_MATH_LENGTH, flat, [0.0; 3]), "Value");
        let bend = g.math(NODE_MATH_MULTIPLY, slow, 6.0);
        let rings = g.math2(NODE_MATH_ADD, radius, bend);
        let ring_part = g.math(NODE_MATH_FRACTION, rings, 0.0);
        /* Slowly darker, then at once light again. */
        let late = g.math(NODE_MATH_POWER, ring_part, 2.6);
        let sharp = g.range(ring_part, (0.94, 1.0), (1.0, 0.0));
        let late = g.math2(NODE_MATH_MULTIPLY, late, sharp);
        let fibres = {
            let parts = [(x, 0.18), (y, 0.18), (z, 9.0)].map(|(axis, size)| Some(g.along(p, scale(axis, 1.0 / size))));
            let point = g.combine(parts);
            g.noise(point, 3, 2.0)
        };
        let pores = g.range(fibres, (0.56, 0.72), (0.0, 0.55));
        let amount = g.math2(NODE_MATH_MAXIMUM, late, pores);
        let tone = g.range(slow, (0.3, 0.7), (-0.12, 0.12));
        let amount = g.math2(NODE_MATH_ADD, amount, tone);
        let color = g.node(MixColorNode {
            a: float3(m.color),
            b: float3(wood.dark),
            use_clamp: true,
            ..Default::default()
        });
        g.link(amount, color, "Factor");
        g.link(Out(color, "Result"), bsdf, "Base Color");
        let rough = g.range(fibres, (0.3, 0.7), (m.roughness * 0.9, (m.roughness * 1.3).min(1.0)));
        g.link(rough, bsdf, "Roughness");
        normal = Some(bump(&mut g, fibres, 0.02, normal));
    }

    if let Some(uneven) = &m.bump
        && uneven.height > 0.0
    {
        let p = point(&mut g);
        let height = match uneven.kind {
            BumpKind::Grain | BumpKind::Waves => {
                let point = Out(g.vector(NODE_VECTOR_MATH_SCALE, p, [0.0; 3]), "Vector");
                g.0.get_mut::<VectorMathNode>(point.0).scale = (1.0 / uneven.size) as f32;
                g.noise(point, 3, if uneven.kind == BumpKind::Grain { 3.0 } else { 0.0 })
            }
            BumpKind::Layers(direction) => {
                let up = unit(direction).expect("materials are checked");
                let layers = g.along(p, scale(up, 1.0 / uneven.size));
                let part = g.math(NODE_MATH_FRACTION, layers, 0.0);
                /* Each layer bulges: a half circle. */
                let side = g.math(NODE_MATH_MULTIPLY, part, 2.0);
                let side = g.math(NODE_MATH_SUBTRACT, side, 1.0);
                let square = g.math2(NODE_MATH_MULTIPLY, side, side);
                let rest = g.math(NODE_MATH_MULTIPLY, square, -1.0);
                let rest = g.math(NODE_MATH_ADD, rest, 1.0);
                g.math(NODE_MATH_SQRT, rest, 0.0)
            }
        };
        normal = Some(bump(&mut g, height, uneven.height, normal));
    }

    if let Some(normal) = normal {
        g.link(normal, bsdf, "Normal");
        if m.coat > 0.0 {
            g.link(normal, bsdf, "Coat Normal");
        }
    }
    g.0
}

/// `height` goes from 0 to 1, `size` is in millimetres.
fn bump(g: &mut Graph, height: Out, size: f64, normal: Option<Out>) -> Out {
    let node = g.node(BumpNode { distance: (size * 0.001) as f32, ..Default::default() });
    g.link(height, node, "Height");
    if let Some(normal) = normal {
        g.link(normal, node, "Normal");
    }
    Out(node, "Normal")
}

/// The same light everywhere. Lamps have their colour and power elsewhere.
pub(crate) fn lamp() -> ShaderGraph {
    let mut g = Graph::new();
    let node = g.node(EmissionNode { color: one_float3(), strength: 1.0, ..Default::default() });
    g.surface(Out(node, "Emission"));
    g.0
}

/// A floor that ends in nothing: from `fade.0` to `fade.1` metres around the middle it becomes clear.
pub(crate) fn floor(color: [f64; 3], roughness: f64, reflect: f64, middle: Vec3, fade: (f64, f64)) -> ShaderGraph {
    let mut g = Graph::new();
    let bsdf = g.node(PrincipledBsdfNode {
        base_color: float3(color),
        roughness: roughness as f32,
        specular_ior_level: reflect as f32,
        ..Default::default()
    });
    let place = g.node(GeometryNode::default());
    let from_middle = g.vector(NODE_VECTOR_MATH_SUBTRACT, Out(place, "Position"), middle);
    let far = g.vector(NODE_VECTOR_MATH_LENGTH, Out(from_middle, "Vector"), [0.0; 3]);
    let clear = g.range(Out(far, "Value"), fade, (1.0, 0.0));
    g.0.get_mut::<MapRangeNode>(clear.0).range_type = NODE_MAP_RANGE_SMOOTHERSTEP;
    /* From below it is not there, so that parts can be looked at from all sides. */
    let above = g.math(NODE_MATH_LESS_THAN, Out(place, "Backfacing"), 0.5);
    let clear = g.math2(NODE_MATH_MULTIPLY, clear, above);
    g.link(clear, bsdf, "Alpha");
    g.surface(Out(bsdf, "BSDF"));
    g.0
}

/// Light from all around.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Around {
    Color([f64; 3]),
    /// Colours from straight below to straight above, with the height of the direction (-1 to 1) of each.
    Bands(Vec<(f64, [f64; 3])>),
    Sky { elevation: f64, turn: f64, sun: bool, haze: f64 },
    Picture { file: String, turn: f64 },
}

/// `seen`: what the camera sees there instead, also through glass.
pub(crate) fn surroundings(light: &Around, strength: f64, seen: Option<[f64; 3]>) -> ShaderGraph {
    let mut g = Graph::new();
    let node = g.node(BackgroundNode { color: zero_float3(), strength: strength as f32, ..Default::default() });
    let mut from = Out(node, "Background");
    let color = match light {
        Around::Color(color) => {
            g.0.get_mut::<BackgroundNode>(node).color = float3(*color);
            None
        }
        Around::Bands(bands) => {
            let place = g.node(TextureCoordinateNode::default());
            let parts = g.node(SeparateXYZNode::default());
            g.link(Out(place, "Generated"), parts, "Vector");
            let height = g.range(Out(parts, "Z"), (-1.0, 1.0), (0.0, 1.0));
            let ramp = (0..RAMP).map(|i| float3(band(bands, i as f64 / (RAMP - 1) as f64 * 2.0 - 1.0)).into()).collect();
            let node = g.node(RGBRampNode { ramp, ramp_alpha: vec![1.0; RAMP], interpolate: true, ..Default::default() });
            g.link(height, node, "Fac");
            Some(Out(node, "Color"))
        }
        Around::Sky { elevation, turn, sun, haze } => {
            let node = g.node(SkyTextureNode {
                sky_type: NODE_SKY_MULTIPLE_SCATTERING,
                sun_disc: *sun,
                sun_elevation: *elevation as f32,
                sun_rotation: *turn as f32,
                aerosol_density: *haze as f32,
                ..Default::default()
            });
            Some(Out(node, "Color"))
        }
        Around::Picture { file, turn } => {
            let place = g.node(TextureCoordinateNode::default());
            let turned = g.node(MappingNode { rotation: make_float3(0.0, 0.0, *turn as f32), ..Default::default() });
            g.link(Out(place, "Generated"), turned, "Vector");
            let node = g.node(EnvironmentTextureNode { filename: UString::from(file), ..Default::default() });
            g.link(Out(turned, "Vector"), node, "Vector");
            Some(Out(node, "Color"))
        }
    };
    if let Some(color) = color {
        g.link(color, node, "Color");
    }

    if let Some(seen) = seen {
        let other = g.node(BackgroundNode { color: float3(seen), strength: 1.0, ..Default::default() });
        let path = g.node(LightPathNode::default());
        let straight = g.math2(NODE_MATH_MAXIMUM, Out(path, "Is Camera Ray"), Out(path, "Is Transmission Ray"));
        let mix = g.node(MixClosureNode::default());
        g.link(straight, mix, "Fac");
        g.link(from, mix, "Closure1");
        g.link(Out(other, "Background"), mix, "Closure2");
        from = Out(mix, "Closure");
    }
    g.surface(from);
    g.0
}

const RAMP: usize = 256;

fn band(bands: &[(f64, [f64; 3])], height: f64) -> [f64; 3] {
    let next = bands.iter().position(|(h, _)| *h > height);
    match next {
        Some(0) => bands[0].1,
        None => bands[bands.len() - 1].1,
        Some(i) => {
            let ((h0, a), (h1, b)) = (bands[i - 1], bands[i]);
            let t = (height - h0) / (h1 - h0);
            let t = t * t * (3.0 - 2.0 * t);
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
        }
    }
}
