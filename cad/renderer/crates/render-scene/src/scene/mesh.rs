/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/mesh.h` and `scene/mesh.cpp`.
//!
//! Subdivision surfaces are not there: a mesh that asks for them is refused.

use std::collections::BTreeSet;

use render_kernel::types::*;
use render_math::*;

use super::attribute::*;
use super::geometry::{AttributeNeeds, Geometry};
use super::node_list::{NodeId, NodeList};
use super::scene::SceneError;
use super::shader::{Shader, ShaderManager};
use crate::graph::{Node, UString, node_define, node_enum};
use crate::util::mikktspace::{self, Corner, gen_tang_space};

pub type SubdivisionType = i32;
pub const SUBDIVISION_NONE: SubdivisionType = 0;
pub const SUBDIVISION_LINEAR: SubdivisionType = 1;
pub const SUBDIVISION_CATMULL_CLARK: SubdivisionType = 2;

node_enum! {
    static SUBDIVISION_TYPE_ENUM:
        "none" => SUBDIVISION_NONE,
        "linear" => SUBDIVISION_LINEAR,
        "catmull_clark" => SUBDIVISION_CATMULL_CLARK,
}

node_define! {
    /// Mesh
    pub struct Mesh: "mesh" {
        BASE(geometry: Geometry);

        SOCKET_INT_ARRAY(triangles, "Triangles", Vec::new());
        SOCKET_INT_ARRAY(shader, "Shader", Vec::new());
        SOCKET_BOOLEAN_ARRAY(smooth, "Smooth", Vec::new());

        SOCKET_ENUM(subdivision_type, "Subdivision Type", SUBDIVISION_TYPE_ENUM, SUBDIVISION_NONE);
    }
    fields {
        /// What displacement has changed, as it was before. (Not in the original.)
        before_displacement: Option<Box<BeforeDisplacement>> = None,
        /// Names of the tangents that were computed here and not given with the mesh. (Not in the original.)
        own_tangents: Vec<UString> = Vec::new(),
    }
}

/// Displacement moves the points in place. The original counts on the program that changes the scene to give points and
/// normals again whenever the mesh or one of its shaders changes; otherwise it displaces what is displaced already. Here the mesh
/// remembers them, see [`Mesh::restore_undisplaced`].
#[derive(Clone, Debug)]
pub struct BeforeDisplacement {
    /// Position and normals.
    given: Vec<Attribute>,
    /// Attributes that were made for displacement: copies of the position and normal before it.
    added: Vec<AttributeStandard>,
}

/// `Mesh::Triangle::compute_normal`
pub fn triangle_compute_normal(v: &[i32; 3], verts: &[PackedFloat3]) -> Float3 {
    let [v0, v1, v2] = v.map(|v| Float3::from(verts[v as usize]));
    let norm = cross(v1 - v0, v2 - v0);
    let normlen = len(norm);
    if normlen == 0.0 {
        return make_float3(1.0, 0.0, 0.0);
    }
    norm / normlen
}

impl Mesh {
    /// An empty mesh. In place of the constructor of the original, as `Default` cannot know the kind of geometry.
    pub fn new() -> Self {
        let mut mesh = Mesh { geometry: Geometry::new(GeometryType::MESH, Mesh::get_node_type()), ..Default::default() };
        mesh.add_builtin_attributes();
        mesh
    }

    fn add_builtin_attributes(&mut self) {
        self.geometry.attributes.add(ATTR_STD_POSITION, &ElementSizes::default());
    }

    pub fn num_verts(&self) -> usize {
        self.geometry.attributes.find(ATTR_STD_POSITION).map_or(0, |attr| attr.size)
    }

    pub fn num_triangles(&self) -> usize {
        self.triangles.len() / 3
    }

    pub fn get_triangle(&self, i: usize) -> [i32; 3] {
        self.get_triangles_v()[i]
    }

    /// The corners of all triangles.
    pub fn get_triangles_v(&self) -> &[[i32; 3]] {
        self.triangles.as_chunks().0
    }

    /// The shader of a triangle, `None` if its number is not among those of the mesh: then it is the default one.
    pub fn triangle_shader(&self, prim: usize) -> Option<&NodeId<Shader>> {
        self.geometry.used_shaders.get(usize::try_from(self.shader[prim]).ok()?)
    }

    /// `get_position`. After an update of the scene these are the displaced points, if a shader displaces the mesh;
    /// [`restore_undisplaced`](Mesh::restore_undisplaced) brings back those that were given.
    pub fn get_position(&self) -> &[PackedFloat3] {
        self.geometry.attributes.find(ATTR_STD_POSITION).map_or(&[], |attr| attr.data(0))
    }

    /// Replaces the vertices. Their number may change. Normals and other attributes stay as they are: give new ones as well,
    /// or remove `ATTR_STD_VERTEX_NORMAL` and `ATTR_STD_GENERATED`, and the next update makes them from the new vertices.
    pub fn set_position(&mut self, position: Vec<PackedFloat3>) {
        self.restore_undisplaced();
        let sizes = ElementSizes { vertices: position.len(), ..self.element_sizes() };
        self.geometry.attributes.add(ATTR_STD_POSITION, &sizes).resize(position.len());
        self.geometry.attributes.resize(&sizes);
        self.position_mut().set_data(0, position);
        self.tag_position_modified();
    }

    /// `get_position_for_write`. The points as they were given, not the displaced ones.
    pub fn get_position_for_write(&mut self) -> &mut [PackedFloat3] {
        self.restore_undisplaced();
        self.position_mut().data_for_write(0)
    }

    fn position_mut(&mut self) -> &mut Attribute {
        self.geometry.attributes.find_mut(ATTR_STD_POSITION).expect("every mesh has positions")
    }

    pub fn tag_position_modified(&mut self) {
        self.position_mut().modified = true;
        self.geometry.tag_modified();
    }

    pub fn element_sizes(&self) -> ElementSizes {
        ElementSizes {
            vertices: self.num_verts(),
            faces: self.num_triangles(),
            corners: self.triangles.len(),
            motion_steps: self.geometry.motion_steps,
        }
    }

    pub fn resize_mesh(&mut self, numverts: usize, numtris: usize) {
        self.restore_undisplaced();
        self.triangles.resize(numtris * 3, 0);
        self.shader.resize(numtris, 0);
        self.smooth.resize(numtris, false);
        let sizes = ElementSizes { vertices: numverts, ..self.element_sizes() };
        self.geometry.attributes.add(ATTR_STD_POSITION, &sizes).resize(numverts);
        self.geometry.attributes.resize(&sizes);
        self.geometry.tag_modified();
    }

    pub fn clear(&mut self, preserve_shaders: bool) {
        /* clear all verts and triangles */
        self.triangles.clear();
        self.shader.clear();
        self.smooth.clear();
        self.geometry.attributes.clear(false);
        self.before_displacement = None;
        self.own_tangents.clear();
        self.add_builtin_attributes();
        self.subdivision_type = SUBDIVISION_NONE;
        self.geometry.clear(preserve_shaders);
    }

    /// Refuses what cannot be drawn. The original reads outside of its arrays then.
    pub fn check(&self, shaders: &NodeList<Shader>) -> Result<(), SceneError> {
        let name = self.geometry.name();
        if self.subdivision_type != SUBDIVISION_NONE {
            return Err(SceneError::unsupported(format!("mesh \"{name}\": subdivision surfaces")));
        }
        let bad = |what: &str| Err(SceneError::new(format!("mesh \"{name}\": {what}")));
        if !self.triangles.len().is_multiple_of(3) {
            return bad("a triangle has three corners");
        }
        let num_triangles = self.num_triangles();
        if self.smooth.len() != num_triangles || self.shader.len() != num_triangles {
            return bad("every triangle needs a shader and must be flat or smooth");
        }
        let num_verts = self.num_verts();
        if self.triangles.iter().any(|v| usize::try_from(*v).map_or(true, |v| v >= num_verts)) {
            return bad("a triangle has a corner that is not among the vertices");
        }
        if self.geometry.used_shaders.iter().any(|shader| shaders.get(*shader).is_none()) {
            return bad("a shader is no longer in the scene");
        }
        let sizes = self.element_sizes();
        for attr in &self.geometry.attributes.attributes {
            if attr.element & ATTR_ELEMENT_VOXEL == 0 && attr.size != Attribute::element_size(&sizes, attr.element) {
                return bad(&format!("the attribute \"{}\" has a wrong number of values", attr.name));
            }
            if attr.has_motion() && attr.num_motion_steps() != sizes.motion_steps as usize {
                return bad(&format!("the attribute \"{}\" has a wrong number of steps in time", attr.name));
            }
        }
        Ok(())
    }

    /// Remembers the points and normals, because displacement is about to change them.
    pub(super) fn keep_undisplaced(&mut self) {
        let attributes = &self.geometry.attributes;
        let given = [ATTR_STD_POSITION, ATTR_STD_VERTEX_NORMAL, ATTR_STD_CORNER_NORMAL];
        let added = [ATTR_STD_POSITION_UNDISPLACED, ATTR_STD_NORMAL_UNDISPLACED];
        self.before_displacement = Some(Box::new(BeforeDisplacement {
            given: given.iter().filter_map(|std| attributes.find(*std)).cloned().collect(),
            added: added.into_iter().filter(|std| attributes.find(*std).is_none()).collect(),
        }));
    }

    /// Whether the points are not those that were given.
    pub(super) fn is_displaced(&self) -> bool {
        self.before_displacement.is_some()
    }

    /// After displacement: what is marked as modified from here on was changed by somebody else.
    pub(super) fn displacement_done(&mut self) {
        let Some(before) = &self.before_displacement else { return };
        for std in before.given.iter().map(|attr| attr.std).chain(before.added.iter().copied()) {
            if let Some(attr) = self.geometry.attributes.find_mut(std) {
                attr.modified = false;
            }
        }
    }

    /// Takes displacement back: the points and normals are those that were given, except where somebody has given new
    /// ones since. Every update of a mesh that changed begins with this, so that displacement never adds up. Call it before
    /// changing single steps in time of the position or the normals, or before adding motion to them: the other steps would
    /// stay displaced.
    pub fn restore_undisplaced(&mut self) {
        let Some(before) = self.before_displacement.take() else { return };
        /* The arrays of the device still have the displaced points: the next update has to go through this mesh. */
        self.geometry.tag_modified();
        self.remove_own_tangents();
        let attributes = &mut self.geometry.attributes;
        for given in before.given {
            if let Some(attr) = attributes.find_mut(given.std)
                && !attr.modified
                && attr.size == given.size
            {
                *attr = Attribute { modified: true, ..given };
            }
        }
        for std in before.added {
            if attributes.find(std).is_some_and(|attr| !attr.modified) {
                attributes.remove(std);
            }
        }
    }

    /// Tangents depend on the points, the normals, and which triangles are smooth. Those that were given stay.
    pub(super) fn remove_own_tangents(&mut self) {
        for name in std::mem::take(&mut self.own_tangents) {
            if self.geometry.attributes.find_name(&name).is_some_and(|attr| !attr.modified) {
                self.geometry.attributes.remove_name(&name);
            }
        }
    }

    pub fn copy_center_to_motion_step(&mut self, motion_step: usize) {
        self.restore_undisplaced();
        let attr_step = motion_step + 1;
        let attributes = &mut self.geometry.attributes;
        if let Some(attr_P) = attributes.find_mut(ATTR_STD_POSITION).filter(|attr| attr.has_motion()) {
            let P = attr_P.data::<PackedFloat3>(0).to_vec();
            attr_P.data_for_write::<PackedFloat3>(attr_step).copy_from_slice(&P);
        }
        for std in [ATTR_STD_VERTEX_NORMAL, ATTR_STD_CORNER_NORMAL] {
            if let Some(attr_N) = attributes.find_mut(std).filter(|attr| attr.has_motion()) {
                let N = attr_N.data::<PackedNormal>(0).to_vec();
                attr_N.data_for_write::<PackedNormal>(attr_step).copy_from_slice(&N);
            }
        }
    }

    pub fn get_uv_tiles(&self, map: &UString, tiles: &mut BTreeSet<i32>) {
        let attributes = &self.geometry.attributes;
        let attr = if map.empty() { attributes.find(ATTR_STD_UV) } else { attributes.find_name(map) };
        if let Some(attr) = attr {
            attr.get_uv_tiles(tiles);
        }
    }

    pub fn compute_bounds(&mut self) {
        let mut bnds = BoundBox::empty();

        if let Some(attr_P) = self.geometry.attributes.find(ATTR_STD_POSITION) {
            let steps =
                if self.geometry.use_motion_blur && attr_P.has_motion() { attr_P.num_motion_steps() } else { 1 };
            for step in 0..steps {
                for vert in attr_P.data::<PackedFloat3>(step) {
                    bnds.grow((*vert).into());
                }
            }

            if attr_P.size > 0 && !bnds.valid() {
                bnds = BoundBox::empty();

                /* skip nan or inf coordinates */
                for step in 0..steps {
                    for vert in attr_P.data::<PackedFloat3>(step) {
                        bnds.grow_safe((*vert).into());
                    }
                }
            }
        }

        if !bnds.valid() {
            /* empty mesh */
            bnds.grow(zero_float3());
        }

        self.geometry.bounds = bnds;
    }

    pub fn apply_transform(&mut self, tfm: &Transform, apply_to_motion: bool) {
        let ntfm = transform_transposed_inverse(tfm);
        self.geometry.transform_normal = ntfm;

        /* apply to mesh vertices */
        for attr in &mut self.geometry.attributes.attributes {
            let steps = if apply_to_motion { attr.num_motion_steps() } else { 1 };
            match attr.std {
                ATTR_STD_POSITION => {
                    for step in 0..steps {
                        for vert in attr.data_for_write::<PackedFloat3>(step) {
                            *vert = transform_point(tfm, Float3::from(*vert)).into();
                        }
                    }
                }
                ATTR_STD_VERTEX_NORMAL | ATTR_STD_CORNER_NORMAL => {
                    for step in 0..steps {
                        for normal in attr.data_for_write::<PackedNormal>(step) {
                            *normal = normalize(transform_direction(&ntfm, normal.decode())).into();
                        }
                    }
                }
                ATTR_STD_NORMAL_UNDISPLACED => {
                    for normal in attr.data_for_write::<PackedNormal>(0) {
                        *normal = normalize(transform_direction(&ntfm, normal.decode())).into();
                    }
                }
                _ => {}
            }
        }

        self.tag_position_modified();
    }

    /// The normals of the vertices at one step in time.
    fn compute_vertex_normals(&self, verts: &[PackedFloat3]) -> Vec<PackedNormal> {
        /* compute vertex normals */
        let mut vN_float = vec![zero_float3(); verts.len()];
        for tri in self.get_triangles_v() {
            let fN = triangle_compute_normal(tri, verts);
            for v in tri {
                vN_float[*v as usize] += fN;
            }
        }

        if self.geometry.transform_negative_scaled {
            vN_float.iter().map(|N| (-normalize(*N)).into()).collect()
        } else {
            vN_float.iter().map(|N| normalize(*N).into()).collect()
        }
    }

    /// To be called after [`set_position`](Mesh::set_position) for a mesh that was in use before: throws away the normals, tangents
    /// and generated coordinates of the old points, so that the next update makes them from the new ones. Those that did not
    /// come from the points have to be given again.
    pub fn remove_derived_attributes(&mut self) {
        let derived = |attr: &Attribute| {
            matches!(
                attr.std,
                ATTR_STD_VERTEX_NORMAL
                    | ATTR_STD_CORNER_NORMAL
                    | ATTR_STD_GENERATED
                    | ATTR_STD_UV_TANGENT
                    | ATTR_STD_UV_TANGENT_SIGN
                    | ATTR_STD_UV_TANGENT_UNDISPLACED
                    | ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED
            ) || [".tangent", ".tangent_sign", ".undisplaced_tangent", ".undisplaced_tangent_sign"]
                .iter()
                .any(|postfix| attr.name.ends_with(postfix))
        };
        while let Some(i) = self.geometry.attributes.attributes.iter().position(derived) {
            self.geometry.attributes.remove_at(i);
        }
        self.own_tangents.clear();
    }

    pub fn add_vertex_normals(&mut self) {
        let has_motion_blur = self.geometry.has_motion_blur();
        if let Some(attr_cN) = self.geometry.attributes.find(ATTR_STD_CORNER_NORMAL) {
            /* Not needed if we already have corner normals overriding these.
             * If there is motion blur without motion corner normals we can't
             * render correctly, discard corner normals. */
            if has_motion_blur && !attr_cN.has_motion() {
                self.geometry.attributes.remove(ATTR_STD_CORNER_NORMAL);
            } else {
                return;
            }
        }

        if self.num_triangles() == 0 {
            return;
        }
        let sizes = self.element_sizes();

        /* static vertex normals */
        if self.geometry.attributes.find(ATTR_STD_VERTEX_NORMAL).is_none() {
            let vN = self.compute_vertex_normals(self.get_position());
            self.geometry.attributes.add(ATTR_STD_VERTEX_NORMAL, &sizes).set_data(0, vN);
        }

        /* motion vertex normals */
        let attr_N = self.geometry.attributes.find(ATTR_STD_VERTEX_NORMAL);
        if has_motion_blur && !attr_N.is_some_and(Attribute::has_motion) {
            let steps = self.geometry.attributes.find(ATTR_STD_POSITION).map_or(1, Attribute::num_motion_steps);
            let normals: Vec<Vec<PackedNormal>> = (1..steps)
                .filter_map(|step| Some(self.geometry.attributes.find(ATTR_STD_POSITION)?.data(step)))
                .map(|mP| self.compute_vertex_normals(mP))
                .collect();

            let attr_N = self.geometry.attributes.add(ATTR_STD_VERTEX_NORMAL, &sizes);
            attr_N.add_motion(sizes.motion_steps);
            for (i, mN) in normals.into_iter().enumerate() {
                attr_N.set_data(i + 1, mN);
            }
        }
    }

    pub fn add_undisplaced(&mut self, needs: &AttributeNeeds) {
        let sizes = self.element_sizes();
        let need = |mesh: &Mesh, std| {
            needs.need_attribute(&mesh.geometry, std) && mesh.geometry.attributes.find(std).is_none()
        };

        if need(self, ATTR_STD_POSITION_UNDISPLACED) {
            /* Copy position to attribute. */
            let position = self.get_position().to_vec();
            self.geometry.attributes.add(ATTR_STD_POSITION_UNDISPLACED, &sizes).set_data(0, position);
        }

        if need(self, ATTR_STD_NORMAL_UNDISPLACED) {
            /* Copy corner or vertex normal to attribute, using the matching element type
             * so the kernel reads and interpolates it correctly. */
            let attributes = &mut self.geometry.attributes;
            let attr_N = attributes.find(ATTR_STD_CORNER_NORMAL).or(attributes.find(ATTR_STD_VERTEX_NORMAL));
            if let Some(attr_N) = attr_N {
                let normals = attr_N.data::<PackedNormal>(0).to_vec();
                let element = attr_N.element;
                let name = UString::from(Attribute::standard_name(ATTR_STD_NORMAL_UNDISPLACED));
                let attr = attributes.add_name(&name, TypeNormal, element, &sizes);
                attr.std = ATTR_STD_NORMAL_UNDISPLACED;
                attr.set_data(0, normals);
            }
        }
    }

    pub fn update_generated(&mut self, needs: &AttributeNeeds) {
        if self.num_triangles() == 0 {
            return;
        }

        /* apply generated attributes if needed or missing */
        if needs.need_attribute(&self.geometry, ATTR_STD_GENERATED)
            && self.geometry.attributes.find(ATTR_STD_GENERATED).is_none()
        {
            let sizes = self.element_sizes();
            let generated = self.get_position().to_vec();
            self.geometry.attributes.add(ATTR_STD_GENERATED, &sizes).set_data(0, generated);
        }
    }

    pub fn update_tangents(&mut self, needs: &AttributeNeeds, undisplaced: bool) {
        if self.num_triangles() == 0 {
            return;
        }

        let (tangent_std, tangent_sign_std, tangent_postfix, tangent_sign_postfix) = if undisplaced {
            (
                ATTR_STD_UV_TANGENT_UNDISPLACED,
                ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED,
                ".undisplaced_tangent",
                ".undisplaced_tangent_sign",
            )
        } else {
            (ATTR_STD_UV_TANGENT, ATTR_STD_UV_TANGENT_SIGN, ".tangent", ".tangent_sign")
        };

        /* Standard UVs. */
        let need = |mesh: &Mesh, std| needs.need_attribute(&mesh.geometry, std);
        if (need(self, tangent_std) || need(self, tangent_sign_std))
            && self.geometry.attributes.find(tangent_std).is_none()
        {
            let uv = self.geometry.attributes.find(ATTR_STD_UV);
            let names = uv.map(|uv| (uv.name.clone(), true));
            self.compute_tangents(names, tangent_std, tangent_sign_std, tangent_postfix, tangent_sign_postfix);
        }

        /* now generate for any other UVs requested */
        let uvs: Vec<(UString, bool)> = self
            .geometry
            .attributes
            .attributes
            .iter()
            .filter(|attr| {
                attr.type_ == TypeFloat2 && (attr.element == ATTR_ELEMENT_CORNER || attr.element == ATTR_ELEMENT_VERTEX)
            })
            .map(|attr| (attr.name.clone(), attr.std == ATTR_STD_UV))
            .collect();
        for uv in uvs {
            let tangent_name = format!("{}{tangent_postfix}", uv.0);
            let tangent_sign_name = format!("{}{tangent_sign_postfix}", uv.0);
            if (needs.need_attribute_name(&self.geometry, &tangent_name)
                || needs.need_attribute_name(&self.geometry, &tangent_sign_name))
                && self.geometry.attributes.find_name(&tangent_name).is_none()
            {
                self.compute_tangents(Some(uv), tangent_std, tangent_sign_std, tangent_postfix, tangent_sign_postfix);
            }
        }
    }

    /// `mikk_compute_tangents`. `uv` is the name of the UV map, and if it is the standard one.
    fn compute_tangents(
        &mut self,
        uv: Option<(UString, bool)>,
        tangent_std: AttributeStandard,
        tangent_sign_std: AttributeStandard,
        tangent_postfix: &str,
        tangent_sign_postfix: &str,
    ) {
        let attributes = &self.geometry.attributes;
        let attr_vN = attributes.find(ATTR_STD_VERTEX_NORMAL).map(|attr| attr.data::<PackedNormal>(0));
        let attr_cN = attributes.find(ATTR_STD_CORNER_NORMAL).map(|attr| attr.data::<PackedNormal>(0));
        if attr_vN.is_none() && attr_cN.is_none() {
            /* no normals */
            return;
        }

        let attr_uv = uv.as_ref().and_then(|uv| attributes.find_name(&uv.0));
        let uv_per_vertex = attr_uv.is_some_and(|attr| attr.element == ATTR_ELEMENT_VERTEX);
        let uv_per_corner = attr_uv.is_some_and(|attr| attr.element == ATTR_ELEMENT_CORNER);
        let uv_values = attr_uv.filter(|_| uv_per_vertex || uv_per_corner).map(|attr| attr.data::<Float2>(0));

        let position = self.get_position();
        let vec = |v: Float3| mikktspace::float3(v.x, v.y, v.z);
        let corner = |corner_index: usize| {
            let face = corner_index / 3;
            let vertex_index = self.triangles[corner_index] as usize;
            let vP = Float3::from(position[vertex_index]);
            let uv = match uv_values {
                Some(uv) => uv[if uv_per_vertex { vertex_index } else { corner_index }],
                /* revert to vertex position */
                None => map_to_sphere(vP),
            };
            let vN = if !self.smooth[face] {
                triangle_compute_normal(&self.get_triangle(face), position)
            } else if let Some(cN) = attr_cN {
                cN[corner_index].decode()
            } else {
                attr_vN.expect("there are normals")[vertex_index].decode()
            };
            Corner { position: vec(vP), normal: vec(vN), tex_coord: mikktspace::float3(uv.x, uv.y, 1.0) }
        };
        let corners: Vec<Corner> = (0..self.triangles.len()).map(corner).collect();

        /* Compute tangents. */
        let t_spaces = gen_tang_space(&corners);
        let tangent: Vec<PackedFloat3> =
            t_spaces.iter().map(|t| make_float3(t.tangent.x, t.tangent.y, t.tangent.z).into()).collect();
        let tangent_sign: Vec<f32> = t_spaces.iter().map(|t| if t.orient_preserving { 1.0 } else { -1.0 }).collect();

        /* Create tangent and bitangent sign attributes. */
        let sizes = self.element_sizes();
        let attributes = &mut self.geometry.attributes;
        let (name, name_sign) = match &uv {
            Some((name, _)) => (format!("{name}{tangent_postfix}"), format!("{name}{tangent_sign_postfix}")),
            None => (
                Attribute::standard_name(tangent_std).to_string(),
                Attribute::standard_name(tangent_sign_std).to_string(),
            ),
        };
        let attr = if uv.as_ref().is_none_or(|(_, is_std)| *is_std) {
            attributes.add_std(tangent_std, &name, &sizes)
        } else {
            attributes.add_name(&name.as_str().into(), TypeVector, ATTR_ELEMENT_CORNER, &sizes)
        };
        attr.set_data(0, tangent);
        attr.modified = false;
        self.own_tangents.push(attr.name.clone());
        let attr = if uv.is_none_or(|(_, is_std)| is_std) {
            attributes.add_std(tangent_sign_std, &name_sign, &sizes)
        } else {
            attributes.add_name(&name_sign.as_str().into(), TypeFloat, ATTR_ELEMENT_CORNER, &sizes)
        };
        attr.set_data(0, tangent_sign);
        attr.modified = false;
        self.own_tangents.push(attr.name.clone());
    }

    pub fn pack_shaders(&self, shaders: &NodeList<Shader>, default_surface: NodeId<Shader>, tri_shader: &mut [u32]) {
        /* Corner normals override the smooth flag, as the flatness is already
         * encoded in the corner normals and we always interpolate them. */
        let use_corner_normals = self.geometry.attributes.find(ATTR_STD_CORNER_NORMAL).is_some();

        let mut last = None;
        let mut shader_id = 0;
        for ((new_shader, smooth), packed) in self.shader.iter().zip(&self.smooth).zip(tri_shader) {
            let new_smooth = use_corner_normals || *smooth;
            if last != Some((*new_shader, new_smooth)) {
                last = Some((*new_shader, new_smooth));
                let shader = usize::try_from(*new_shader).ok().and_then(|i| self.geometry.used_shaders.get(i));
                shader_id = ShaderManager::get_shader_id(&shaders[*shader.unwrap_or(&default_surface)], new_smooth);
            }
            *packed = shader_id;
        }
    }

    pub fn pack_triangles(&self, tri_vindex: &mut [PackedUint3]) {
        for (packed, v) in tri_vindex.iter_mut().zip(self.get_triangles_v()) {
            *packed = make_uint3(v[0] as u32, v[1] as u32, v[2] as u32);
        }
    }

    pub fn primitive_type(&self) -> PrimitiveType {
        if self.geometry.has_motion_blur() { PRIMITIVE_MOTION_TRIANGLE } else { PRIMITIVE_TRIANGLE }
    }
}
