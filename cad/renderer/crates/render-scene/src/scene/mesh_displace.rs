/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/mesh_displace.cpp`: moves the vertices of a mesh as its shaders say.

use render_kernel::bake::bake::kernel_displace_evaluate;
use render_kernel::globals::KernelGlobals;
use render_kernel::types::*;
use render_math::*;

use super::attribute::*;
use super::geometry::{AttributeNeeds, GeometryId, GeometryManager, GeometryNode};
use super::mesh::{Mesh, triangle_compute_normal};
use super::node_list::{NodeId, NodeList};
use super::pass::Pass;
use super::scene::{MotionType, Scene, SceneError};
use super::shader::{DISPLACE_BUMP, DISPLACE_TRUE, Shader};
use crate::util::task::parallel_map;

/// Whether the shader of every triangle moves the vertices, in one of the ways that `method` accepts.
fn displaced_triangles(
    mesh: &Mesh,
    shaders: &NodeList<Shader>,
    default_surface: NodeId<Shader>,
    method: impl Fn(&Shader) -> bool,
) -> Vec<bool> {
    (0..mesh.num_triangles())
        .map(|i| {
            let shader = &shaders[*mesh.triangle_shader(i).unwrap_or(&default_surface)];
            shader.has_displacement && method(shader)
        })
        .collect()
}

/// The vertices of the triangles that are displaced, each once, with the triangle and the corner where it comes first.
fn displaced_vertices(mesh: &Mesh, displaced: &[bool]) -> Vec<(usize, usize, usize)> {
    let mut done = vec![false; mesh.num_verts()];
    let mut vertices = Vec::new();
    for (i, t) in mesh.get_triangles_v().iter().enumerate().filter(|(i, _)| displaced[*i]) {
        for (j, v) in t.iter().enumerate() {
            let v = *v as usize;
            if !std::mem::replace(&mut done[v], true) {
                vertices.push((v, i, j));
            }
        }
    }
    vertices
}

/// Fill in coordinates for mesh displacement shader evaluation, and evaluate.
fn evaluate(kg: &KernelGlobals, object: usize, prim_offset: usize, vertices: &[(usize, usize, usize)]) -> Vec<Float3> {
    const PER_TASK: usize = 256;
    let chunks: Vec<_> = vertices.chunks(PER_TASK).collect();
    let output = parallel_map(chunks.len(), |chunk| {
        let input: Vec<KernelShaderEvalInput> = chunks[chunk]
            .iter()
            .map(|(_, triangle, corner)| KernelShaderEvalInput {
                /* set up object, primitive and barycentric coordinates */
                object: object as i32,
                prim: (prim_offset + triangle) as i32,
                u: if *corner == 1 { 1.0 } else { 0.0 },
                v: if *corner == 2 { 1.0 } else { 0.0 },
            })
            .collect();
        let mut output = vec![0.0; input.len() * 3];
        for i in 0..input.len() {
            kernel_displace_evaluate(kg, &input, &mut output, i as i32);
        }
        output
    });
    output.concat().chunks_exact(3).map(|p| make_float3(p[0], p[1], p[2])).collect()
}

/// Read back mesh displacement shader output.
fn read_shader_output(mesh: &mut Mesh, vertices: &[(usize, usize, usize)], output: &[Float3]) {
    let steps = mesh.geometry.attributes.find(ATTR_STD_POSITION).map_or(1, Attribute::num_motion_steps);
    mesh.tag_position_modified();
    if let Some(attr_P) = mesh.geometry.attributes.find_mut(ATTR_STD_POSITION) {
        for step in 0..steps {
            let P = attr_P.data_for_write::<PackedFloat3>(step);
            for ((v, _, _), off) in vertices.iter().zip(output) {
                /* Avoid illegal vertex coordinates. */
                P[*v] = (Float3::from(P[*v]) + ensure_finite(*off)).into();
            }
        }
    }
}

/// Compute unnormalized vertex normals by accumulating face normals from the
/// specified triangles. Vertices not touched by any included triangle are left
/// at zero.
fn compute_vertex_normals(mesh: &Mesh, verts: &[PackedFloat3], tri_recompute: &[bool]) -> Vec<Float3> {
    let mut vN = vec![zero_float3(); mesh.num_verts()];
    for (triangle, _) in mesh.get_triangles_v().iter().zip(tri_recompute).filter(|(_, recompute)| **recompute) {
        let fN = triangle_compute_normal(triangle, verts);
        for v in triangle {
            vN[*v as usize] += fN;
        }
    }
    vN
}

fn flipped(N: Float3, flip: bool) -> Float3 {
    if flip { -N } else { N }
}

/// Store normalized vertex normals, applying flip for negative-scaled transforms. Only vertices of included triangles
/// are written.
fn store_vertex_normals(
    triangles: &[[i32; 3]],
    vN_float: &[Float3],
    tri_recompute: &[bool],
    flip: bool,
    vN: &mut [PackedNormal],
) {
    for (triangle, _) in triangles.iter().zip(tri_recompute).filter(|(_, recompute)| **recompute) {
        for vert in triangle.map(|v| v as usize) {
            vN[vert] = flipped(safe_normalize(vN_float[vert]), flip).into();
        }
    }
}

/// Apply vertex normal delta from displacement to a set of corner normals.
/// For flat shaded triangles, use the new face normal directly.
fn corner_normals_with_delta(
    mesh: &Mesh,
    step: usize,
    pre_vN: &[Float3],
    tri_recompute: &[bool],
    flip: bool,
) -> Option<Vec<PackedNormal>> {
    let attributes = &mesh.geometry.attributes;
    let verts = attributes.find(ATTR_STD_POSITION)?.data::<PackedFloat3>(step);
    let mut cN = attributes.find(ATTR_STD_CORNER_NORMAL)?.data::<PackedNormal>(step).to_vec();
    let post_vN = compute_vertex_normals(mesh, verts, tri_recompute);

    for (i, triangle) in mesh.get_triangles_v().iter().enumerate().filter(|(i, _)| tri_recompute[*i]) {
        let cN = &mut cN[i * 3..i * 3 + 3];
        if mesh.smooth[i] {
            for (cN, vert) in cN.iter_mut().zip(triangle) {
                let vert = *vert as usize;
                let post = flipped(safe_normalize(post_vN[vert]), flip);
                let delta = post - pre_vN[vert];
                *cN = safe_normalize(cN.decode() + delta).into();
            }
        } else {
            cN.fill(flipped(triangle_compute_normal(triangle, verts), flip).into());
        }
    }
    Some(cN)
}

/// The steps in time that have normals of their own, besides the first.
fn normal_steps(mesh: &Mesh, std: AttributeStandard) -> std::ops::Range<usize> {
    let attributes = &mesh.geometry.attributes;
    let has_motion = |std| attributes.find(std).is_some_and(Attribute::has_motion);
    if mesh.geometry.has_motion_blur() && has_motion(ATTR_STD_POSITION) && has_motion(std) {
        1..mesh.geometry.motion_steps as usize
    } else {
        1..1
    }
}

impl GeometryManager {
    /// Displaces one mesh. Says whether there was something to do.
    pub(super) fn displace(scene: &mut Scene, id: GeometryId) -> Result<bool, SceneError> {
        let default_surface = scene.default_surface;
        let motion = scene.need_motion() != MotionType::MOTION_NONE;
        let uv_pass = Pass::contains(&scene.passes, PASS_UV);

        /* find object index. todo: is arbitrary */
        let object = scene.objects.iter().position(|object| object.geometry == Some(id));

        let needs = AttributeNeeds { shaders: &scene.shaders, uv_pass, motion };
        let GeometryNode::Mesh(mesh) = &mut scene.geometry[id] else { return Ok(false) };

        /* verify if we have a displacement shader */
        if !mesh.geometry.has_true_displacement(&scene.shaders) || mesh.num_triangles() == 0 {
            return Ok(false);
        }

        /* Corner normals for sharp edges and faces should be preserved, but we can not
         * individually displace corners as the mesh would break apart. Instead we
         * compute the delta between vertex normals before and after displacement and
         * apply the delta to corner normals. */
        mesh.keep_undisplaced();
        let flip = mesh.geometry.transform_negative_scaled;
        let has_corner_normals = mesh.geometry.attributes.find(ATTR_STD_CORNER_NORMAL).is_some();
        let mut pre_displace_vN: Vec<Vec<Float3>> = Vec::new();
        if has_corner_normals {
            let all_tris = vec![true; mesh.num_triangles()];
            let attr_P = mesh.geometry.attributes.find(ATTR_STD_POSITION);
            for step in std::iter::once(0).chain(normal_steps(mesh, ATTR_STD_CORNER_NORMAL)) {
                let verts = attr_P.map_or(&[][..], |attr| attr.data::<PackedFloat3>(step));
                let vN = compute_vertex_normals(mesh, verts, &all_tris);
                pre_displace_vN.push(vN.into_iter().map(|N| flipped(safe_normalize(N), flip)).collect());
            }
        }

        /* Add undisplaced attributes right before doing displacement. */
        mesh.add_undisplaced(&needs);

        /* Evaluate shader. A mesh that no object uses has nothing the shader could look at. */
        if let Some(object) = object {
            let displaced = displaced_triangles(mesh, &scene.shaders, default_surface, |shader| {
                shader.displacement_method != DISPLACE_BUMP
            });
            let vertices = displaced_vertices(mesh, &displaced);
            let images = scene.dscene.image_bytes();
            let kg = scene.dscene.kernel_globals(&images);
            let output = evaluate(&kg, object, mesh.geometry.prim_offset, &vertices);
            read_shader_output(mesh, &vertices, &output);
        }

        /* For displacement method both, we don't need to recompute the vertex normals
         * as bump mapping in the shader will already alter the vertex normal, so we start
         * from the non-displaced vertex normals to avoid applying the perturbation twice. */
        let is_true = |shader: &Shader| shader.has_displacement && shader.displacement_method == DISPLACE_TRUE;

        if has_corner_normals {
            let tri_recompute = vec![true; mesh.num_triangles()];
            for (step, pre_vN) in pre_displace_vN.iter().enumerate() {
                let cN = corner_normals_with_delta(mesh, step, pre_vN, &tri_recompute, flip);
                if let (Some(attr_cN), Some(cN)) = (mesh.geometry.attributes.find_mut(ATTR_STD_CORNER_NORMAL), cN) {
                    attr_cN.set_data(step, cN);
                }
            }
        } else if mesh.geometry.used_shaders.iter().any(|shader| is_true(&scene.shaders[*shader])) {
            let tri_recompute = displaced_triangles(mesh, &scene.shaders, default_surface, is_true);
            for step in std::iter::once(0).chain(normal_steps(mesh, ATTR_STD_VERTEX_NORMAL)) {
                let attr_P = mesh.geometry.attributes.find(ATTR_STD_POSITION);
                let verts = attr_P.map_or(&[][..], |attr| attr.data::<PackedFloat3>(step));
                let vN_float = compute_vertex_normals(mesh, verts, &tri_recompute);
                let triangles = mesh.triangles.as_chunks().0;
                if let Some(attr_vN) = mesh.geometry.attributes.find_mut(ATTR_STD_VERTEX_NORMAL) {
                    let vN = attr_vN.data_for_write::<PackedNormal>(step);
                    store_vertex_normals(triangles, &vN_float, &tri_recompute, flip, vN);
                }
            }
        }

        mesh.update_tangents(&needs, false);
        mesh.displacement_done();
        Ok(true)
    }
}
