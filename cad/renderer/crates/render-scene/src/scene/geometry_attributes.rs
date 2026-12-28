/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/geometry_attributes.cpp`: puts the attributes of all geometry into one array for each type, and makes the
//! table where the kernel looks them up. What asks if attributes are needed is in [`super::geometry::AttributeNeeds`].

use std::collections::HashMap;

use render_kernel::pod::cast_slice;
use render_kernel::svm::types::*;
use render_kernel::types::*;

use super::attribute::*;
use super::devicescene::{DeviceScene, DeviceVector};
use super::geometry::{AttributeNeeds, GeometryManager};
use super::object::ObjectManager;
use super::pass::Pass;
use super::scene::{MotionType, Scene, SceneError};
use super::shader::ShaderManager;
use crate::graph::Node;

/// Generate a normal attribute map entry from an attribute descriptor.
fn emit_attribute_map_entry(entry: &mut AttributeMap, id: u64, req: &AttributeRequest) {
    entry.id = id;
    entry.element = req.desc.element as u16;
    entry.offset = req.desc.offset;
    entry.type_ = match req.type_ {
        TypeFloat => NODE_ATTR_FLOAT,
        TypeMatrix => NODE_ATTR_MATRIX,
        TypeFloat2 => NODE_ATTR_FLOAT2,
        TypeFloat4 => NODE_ATTR_FLOAT4,
        TypeRGBA => NODE_ATTR_RGBA,
        _ => NODE_ATTR_FLOAT3,
    };
}

/// Generate an attribute map end marker, optionally including a link to another map.
/// Links are used to connect object attribute maps to mesh attribute maps.
fn emit_attribute_map_terminator(attr_map: &mut [AttributeMap], chain_link: Option<usize>) {
    for (j, entry) in attr_map.iter_mut().enumerate().take(ATTR_PRIM_TYPES as usize) {
        entry.id = ATTR_STD_NONE as u64;
        entry.element = chain_link.is_some() as u16; /* link is valid flag */
        entry.offset = chain_link.map_or(0, |link| (link + j) as i32); /* link to the correct sub-entry */
        entry.type_ = 0;
    }
}

/// How many values of each type there are.
#[derive(Default)]
struct AttributeTableSizes {
    float: usize,
    float2: usize,
    float3: usize,
    float4: usize,
    uchar4: usize,
    normal: usize,
    tri_verts: usize,
}

impl AttributeTableSizes {
    fn reserve(&mut self, mattr: &Attribute) {
        let size = mattr.size * mattr.num_motion_steps();
        match &mattr.center {
            AttributeBuffer::Voxel(_) => {}
            AttributeBuffer::Uchar4(_) => self.uchar4 += size,
            AttributeBuffer::Normal(_) => self.normal += size,
            AttributeBuffer::Float(_) => self.float += size,
            AttributeBuffer::Float2(_) => self.float2 += size,
            AttributeBuffer::Transform(_) => self.float4 += size * 3,
            AttributeBuffer::Float4(_) => self.float4 += size,
            /* Positions in dedicated arrays, gives better BVH2 performance. */
            AttributeBuffer::Float3(_) if mattr.std == ATTR_STD_POSITION => self.tri_verts += size,
            AttributeBuffer::Float3(_) => self.float3 += size,
        }
    }

    fn alloc(self, dscene: &mut DeviceScene) {
        dscene.attributes_float.alloc(self.float);
        dscene.attributes_float2.alloc(self.float2);
        dscene.attributes_float3.alloc(self.float3);
        dscene.attributes_float4.alloc(self.float4);
        dscene.attributes_uchar4.alloc(self.uchar4);
        dscene.attributes_normal.alloc(self.normal);
        dscene.tri_verts.alloc(self.tri_verts);
    }
}

/// `AttributeTableBuilder`: fills the arrays from the beginning.
#[derive(Default)]
struct AttributeTableBuilder {
    /// What is filled so far.
    at: AttributeTableSizes,
}

fn add<T: Copy>(table: &mut DeviceVector<T>, offset: &mut usize, values: &[T]) {
    table[*offset..*offset + values.len()].copy_from_slice(values);
    *offset += values.len();
}

impl AttributeTableBuilder {
    fn add(
        &mut self,
        dscene: &mut DeviceScene,
        prim_offset: usize,
        is_mesh: bool,
        mattr: Option<&Attribute>,
        req: &mut AttributeRequest,
    ) {
        let Some(mattr) = mattr else {
            /* attribute not found */
            req.desc.element = ATTR_ELEMENT_NONE;
            req.desc.offset = 0;
            return;
        };

        /* Store element and type. */
        req.desc.element = mattr.element;
        req.type_ = mattr.type_;

        /* Store attribute data in arrays, including possible motion steps. */
        let at = &mut self.at;
        let mut offset = 0;
        for (step, buffer) in std::iter::once(&mattr.center).chain(&mattr.motion).enumerate() {
            let start = match buffer {
                /* store slot in offset value */
                AttributeBuffer::Voxel(handle) => {
                    offset = handle.kernel_id();
                    break;
                }
                AttributeBuffer::Uchar4(_) => at.uchar4,
                AttributeBuffer::Normal(_) => at.normal,
                AttributeBuffer::Float(_) => at.float,
                AttributeBuffer::Float2(_) => at.float2,
                AttributeBuffer::Transform(_) | AttributeBuffer::Float4(_) => at.float4,
                AttributeBuffer::Float3(_) if mattr.std == ATTR_STD_POSITION => at.tri_verts,
                AttributeBuffer::Float3(_) => at.float3,
            };
            if step == 0 {
                offset = start as i32;
            }
            match buffer {
                AttributeBuffer::Voxel(_) => {}
                AttributeBuffer::Uchar4(v) => add(&mut dscene.attributes_uchar4, &mut at.uchar4, v),
                AttributeBuffer::Normal(v) => add(&mut dscene.attributes_normal, &mut at.normal, v),
                AttributeBuffer::Float(v) => add(&mut dscene.attributes_float, &mut at.float, v),
                AttributeBuffer::Float2(v) => add(&mut dscene.attributes_float2, &mut at.float2, v),
                AttributeBuffer::Transform(v) => add(&mut dscene.attributes_float4, &mut at.float4, cast_slice(v)),
                AttributeBuffer::Float4(v) => add(&mut dscene.attributes_float4, &mut at.float4, v),
                AttributeBuffer::Float3(v) if mattr.std == ATTR_STD_POSITION => {
                    add(&mut dscene.tri_verts, &mut at.tri_verts, v)
                }
                AttributeBuffer::Float3(v) => add(&mut dscene.attributes_float3, &mut at.float3, v),
            }
        }

        /* Primitive index is global, not per object, so we sneak a correction
         * for that in here. Vertex index is per object. */
        if is_mesh {
            if mattr.element & ATTR_ELEMENT_FACE != 0 {
                offset -= prim_offset as i32;
            } else if mattr.element & ATTR_ELEMENT_CORNER != 0 {
                offset -= 3 * prim_offset as i32;
            }
        }
        req.desc.offset = offset;
    }

    /// Adds all that is requested. What is requested in different ways is stored once.
    fn add_set(
        &mut self,
        dscene: &mut DeviceScene,
        prim_offset: usize,
        is_mesh: bool,
        values: &AttributeSet,
        requests: &mut AttributeRequestSet,
    ) {
        let mut added: HashMap<usize, AttributeRequest> = HashMap::new();
        for req in &mut requests.requests {
            let found = values.find_request(req);
            if let Some(same) = found.and_then(|i| added.get(&i)) {
                req.type_ = same.type_;
                req.desc = same.desc;
                continue;
            }
            self.add(dscene, prim_offset, is_mesh, found.map(|i| &values.attributes[i]), req);
            if let Some(i) = found {
                added.insert(i, req.clone());
            }
        }
    }
}

impl GeometryManager {
    fn update_svm_attributes(
        scene: &mut Scene,
        geom_attributes: &[AttributeRequestSet],
        object_attributes: &[AttributeRequestSet],
    ) {
        /* for SVM, the attributes_map table is used to lookup the offset of an
         * attribute, based on a unique shader attribute id. */
        const STRIDE: usize = ATTR_PRIM_TYPES as usize;

        /* compute array stride */
        let mut attr_map_size = 0;
        for (geom, attributes) in scene.geometry.iter_mut().zip(geom_attributes) {
            geom.attr_map_offset = attr_map_size;
            attr_map_size += (attributes.size() + 1) * STRIDE;
        }
        for (object, attributes) in scene.objects.iter_mut().zip(object_attributes) {
            /* only allocate a table for the object if it actually has attributes */
            if attributes.size() == 0 {
                object.attr_map_offset = 0;
            } else {
                object.attr_map_offset = attr_map_size;
                attr_map_size += (attributes.size() + 1) * STRIDE;
            }
        }
        if attr_map_size == 0 {
            return;
        }

        /* create attribute map */
        let attr_map = scene.dscene.attributes_map.alloc(attr_map_size);
        attr_map.fill(AttributeMap::default());

        let shader_manager = &mut scene.shader_manager;
        let mut emit = |attr_map: &mut [AttributeMap], attributes: &AttributeRequestSet, chain_link| {
            let mut index = 0;
            for req in &attributes.requests {
                let id = if req.std == ATTR_STD_NONE {
                    shader_manager.get_attribute_id_name(&req.name)
                } else {
                    ShaderManager::get_attribute_id(req.std)
                };
                emit_attribute_map_entry(&mut attr_map[index], id, req);
                index += STRIDE;
            }
            emit_attribute_map_terminator(&mut attr_map[index..], chain_link);
        };

        for (geom, attributes) in scene.geometry.iter().zip(geom_attributes) {
            /* set geometry attributes */
            emit(&mut attr_map[geom.attr_map_offset..], attributes, None);
        }
        for (object, attributes) in scene.objects.iter().zip(object_attributes) {
            /* set object attributes */
            if attributes.size() > 0 {
                let link = scene.geometry[object.geometry_id()].attr_map_offset;
                emit(&mut attr_map[object.attr_map_offset..], attributes, Some(link));
            }
        }
    }

    pub(super) fn device_update_attributes(scene: &mut Scene) -> Result<(), SceneError> {
        /* gather per mesh requested attributes. as meshes may have multiple
         * shaders assigned, this merges the requested attributes that have
         * been set per shader by the shader manager */
        let mut global_attributes = AttributeRequestSet::new();
        let needs = AttributeNeeds {
            shaders: &scene.shaders,
            uv_pass: Pass::contains(&scene.passes, PASS_UV),
            motion: scene.need_motion() != MotionType::MOTION_NONE,
        };
        needs.need_global_attributes(&mut global_attributes);

        let mut geom_attributes = Vec::with_capacity(scene.geometry.len());
        for (i, geom) in scene.geometry.iter_mut().enumerate() {
            geom.index = i;

            let mut requests = AttributeRequestSet::new();
            requests.add_set(&global_attributes);
            for shader in &geom.used_shaders {
                requests.add_set(&scene.shaders[*shader].attributes);
            }

            for attr in &geom.attributes.attributes {
                if matches!(
                    attr.std,
                    ATTR_STD_POSITION
                        | ATTR_STD_VERTEX_NORMAL
                        | ATTR_STD_CORNER_NORMAL
                        | ATTR_STD_SHADOW_TRANSPARENCY
                ) {
                    requests.add(attr.std);
                }
            }
            geom_attributes.push(requests);
        }

        /* convert object attributes to use the same data structures as geometry ones */
        let mut object_attributes = Vec::with_capacity(scene.objects.len());
        let mut object_attribute_values = Vec::with_capacity(scene.objects.len());
        for object in scene.objects.iter() {
            let geom = &scene.geometry[object.geometry_id()];
            let geom_requests = &geom_attributes[geom.index];
            let mut attributes = AttributeRequestSet::new();
            let mut values = AttributeSet::new(geom.geometry_type, ATTR_PRIM_GEOMETRY);

            for param in &object.attributes {
                /* add attributes that are requested and not already handled by the mesh */
                if geom_requests.find_name(&param.name) && geom.attributes.find_name(&param.name).is_none() {
                    attributes.add_name(&param.name);

                    let attr = values.add_name(
                        &param.name,
                        param.type_,
                        ATTR_ELEMENT_OBJECT,
                        &ElementSizes { motion_steps: 1, ..Default::default() },
                    );
                    attr.set_value(&param.data).map_err(|_| {
                        SceneError::new(format!(
                            "object \"{}\": the attribute \"{}\" has a wrong number of values",
                            Node::name(object), param.name
                        ))
                    })?;
                }
            }
            object_attributes.push(attributes);
            object_attribute_values.push(values);
        }

        /* mesh attribute are stored in a single array per data type. here we fill
         * those arrays, and set the offset and element type to create attribute
         * maps next */

        /* Pre-allocate attributes to avoid arrays re-allocation which would
         * take 2x of overall attribute memory usage. */
        let mut sizes = AttributeTableSizes::default();
        for (geom, requests) in scene.geometry.iter().zip(&geom_attributes) {
            let mut reserved: Vec<usize> =
                requests.requests.iter().filter_map(|req| geom.attributes.find_request(req)).collect();
            reserved.sort_unstable();
            /* Store attribute requested in different ways once. */
            reserved.dedup();
            for i in reserved {
                sizes.reserve(&geom.attributes.attributes[i]);
            }
        }
        for attr in object_attribute_values.iter().flat_map(|values| &values.attributes) {
            sizes.reserve(attr);
        }

        let dscene = &mut scene.dscene;
        sizes.alloc(dscene);
        let mut builder = AttributeTableBuilder::default();

        /* Fill in attributes. */
        for (geom, requests) in scene.geometry.iter().zip(&mut geom_attributes) {
            builder.add_set(dscene, geom.prim_offset, geom.is_mesh(), &geom.attributes, requests);
        }
        for ((object, values), requests) in
            scene.objects.iter().zip(&object_attribute_values).zip(&mut object_attributes)
        {
            let geom = &scene.geometry[object.geometry_id()];
            builder.add_set(dscene, geom.prim_offset, geom.is_mesh(), values, requests);
        }

        /* create attribute lookup maps */
        Self::update_svm_attributes(scene, &geom_attributes, &object_attributes);

        /* After mesh attributes and patch tables have been copied to device memory,
         * we need to update offsets in the objects. */
        ObjectManager::device_update_geom_offsets(scene);
        Ok(())
    }
}
