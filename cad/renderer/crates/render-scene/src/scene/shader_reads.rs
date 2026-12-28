/* SPDX-License-Identifier: Apache-2.0 */

//! What a displacement or a volume reads besides the point it is calculated for. Displacement and the densities of volumes are
//! calculated once and kept, so they have to be calculated again when one of these changes. The original does not look.

use render_kernel::svm::types::*;

use super::shader_graph::{InputRef, ShaderGraph, ShaderNodeSet};
use super::shader_nodes::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// Where the camera is, and how it looks.
    pub camera: bool,
    /// Where the object is.
    pub place: bool,
    /// Numbers, colours and attributes of the object.
    pub object: bool,
    pub particles: bool,
}

impl ShaderGraph {
    /// `input`: "Displacement" or "Volume", of the whole shader.
    pub fn reads(&self, input: &str) -> Reads {
        let mut nodes = ShaderNodeSet::new();
        self.find_dependencies(&mut nodes, self.input(Self::OUTPUT, input));
        let mut reads = Reads::default();
        for id in nodes {
            let node = self.node(id);
            let class = &node.class;
            if let Some(class) = class.downcast_ref::<TextureCoordinateNode>() {
                let camera = ["Camera", "Window", "Reflection"].iter().any(|name| node.is_used(name));
                reads.camera |= camera;
                reads.place |= camera || class.use_transform && node.is_used("Object");
                reads.object |= class.from_dupli;
            } else if class.downcast_ref::<GeometryNode>().is_some() {
                /* Displacement along the normal goes back into the space of the object; that is no reason. */
                let along = |to: &InputRef| {
                    let node = self.node(to.parent);
                    node.class.downcast_ref::<DisplacementNode>().is_some() && *node.inputs[to.index].name() == *"Normal"
                };
                let mut normal = node.outputs.iter().filter(|output| *output.name() == *"Normal").flat_map(|output| &output.links);
                reads.place |= ["Position", "Tangent", "True Normal", "Incoming"].iter().any(|name| node.is_used(name))
                    || !normal.all(along);
            } else if let Some(class) = class.downcast_ref::<DisplacementNode>() {
                reads.place |= class.space != NODE_NORMAL_MAP_OBJECT;
            } else if let Some(class) = class.downcast_ref::<VectorDisplacementNode>() {
                reads.place |= class.space == NODE_NORMAL_MAP_WORLD;
            } else if let Some(class) = class.downcast_ref::<VectorTransformNode>() {
                let spaces = [class.convert_from, class.convert_to];
                reads.camera |= spaces.contains(&NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA);
                reads.place |= spaces[0] != spaces[1];
            } else if class.downcast_ref::<CameraNode>().is_some() {
                reads.camera = true;
                reads.place = true;
            } else if class.downcast_ref::<ObjectInfoNode>().is_some() {
                reads.object = true;
                reads.place |= node.is_used("Location");
            } else if class.downcast_ref::<ParticleInfoNode>().is_some() {
                reads.object = true;
                reads.particles = true;
            } else if class.downcast_ref::<AttributeNode>().is_some() {
                reads.object = true;
            } else if class.downcast_ref::<NormalMapNode>().is_some()
                || class.downcast_ref::<TangentNode>().is_some()
                || class.downcast_ref::<WireframeNode>().is_some()
            {
                /* What they give, or the size of their lines, is in the space of the world. */
                reads.place = true;
            }
        }
        reads
    }
}
