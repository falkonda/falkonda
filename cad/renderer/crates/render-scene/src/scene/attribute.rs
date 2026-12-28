/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/attribute.h` and `scene/attribute.cpp`: data on the vertices, corners and faces of a mesh.
//!
//! An attribute owns its data as a typed list; there is no sharing with an owner outside. What the original asks the
//! geometry for (how many vertices ..) is given to the functions as [`ElementSizes`], `mesh.element_sizes()`.
//! Attributes of hair, point clouds and splats are left out.

use std::collections::BTreeSet;

use render_kernel::pod::cast_slice_mut;
use render_kernel::svm::types::NODE_ATTR_FLOAT;
use render_kernel::types::*;
use render_math::*;

use super::image::ImageHandle;
use crate::graph::UString;

/// The kinds of values an attribute can have. In place of `TypeDesc` of OpenImageIO.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeDesc {
    TypeUnknown,
    TypeFloat,
    TypeColor,
    TypePoint,
    TypeVector,
    TypeNormal,
    TypeMatrix,
    TypeFloat2,
    TypeFloat4,
    TypeRGBA,
}
pub use TypeDesc::*;

/// A value with a name, for attributes of objects. In place of `ParamValue` of OpenImageIO.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamValue {
    pub name: UString,
    pub type_: TypeDesc,
    /// One value of the type. TypeMatrix has 12 numbers, row by row.
    pub data: Vec<f32>,
}

/// Which array of the kernel an attribute goes to. The values are also used as flags to detect changes in `AttributeSet`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrKernelDataType {
    FLOAT = 0,
    FLOAT2 = 1,
    FLOAT3 = 2,
    FLOAT4 = 3,
    UCHAR4 = 4,
    NORMAL = 5,
}
pub const ATTR_KERNEL_DATA_TYPE_NUM: usize = 6;

/// `Geometry::Type`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryType {
    MESH,
    VOLUME,
    AREA_LIGHT,
    BACKGROUND_LIGHT,
    POINT_LIGHT,
    SPOT_LIGHT,
    SUN_LIGHT,
}

/// How many elements a geometry has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ElementSizes {
    pub vertices: usize,
    pub faces: usize,
    pub corners: usize,
    /// `Geometry::motion_steps`
    pub motion_steps: u32,
}

/// The values of one step in time.
#[derive(Clone, Debug)]
pub enum AttributeBuffer {
    Float(Vec<f32>),
    Float2(Vec<Float2>),
    Float3(Vec<PackedFloat3>),
    Float4(Vec<Float4>),
    Uchar4(Vec<Uchar4>),
    Normal(Vec<PackedNormal>),
    Transform(Vec<Transform>),
    Voxel(ImageHandle),
}

/// A type that [`Attribute::data`] can give.
pub trait AttributeValue: Copy + 'static {
    fn values(buffer: &AttributeBuffer) -> &[Self];
    fn values_mut(buffer: &mut AttributeBuffer) -> &mut Vec<Self>;
}

macro_rules! attribute_values {
    ($($t:ty: $variant:ident;)+) => {$(
        impl AttributeValue for $t {
            fn values(buffer: &AttributeBuffer) -> &[Self] {
                match buffer {
                    AttributeBuffer::$variant(values) => values,
                    _ => panic!("the attribute has another type than {}", stringify!($t)),
                }
            }
            fn values_mut(buffer: &mut AttributeBuffer) -> &mut Vec<Self> {
                match buffer {
                    AttributeBuffer::$variant(values) => values,
                    _ => panic!("the attribute has another type than {}", stringify!($t)),
                }
            }
        }
    )+};
}
attribute_values! {
    f32: Float; Float2: Float2; PackedFloat3: Float3; Float4: Float4; Uchar4: Uchar4; PackedNormal: Normal;
    Transform: Transform;
}

impl AttributeBuffer {
    /// The kind of buffer for a type and element.
    fn new(type_: TypeDesc, element: AttributeElement) -> Self {
        if element & ATTR_ELEMENT_VOXEL != 0 {
            return AttributeBuffer::Voxel(ImageHandle::default());
        }
        if element & ATTR_ELEMENT_IS_BYTE != 0 {
            return AttributeBuffer::Uchar4(Vec::new());
        }
        if element & ATTR_ELEMENT_IS_NORMAL != 0 {
            return AttributeBuffer::Normal(Vec::new());
        }
        match type_ {
            TypeUnknown => panic!("an attribute needs a type"),
            TypeFloat => AttributeBuffer::Float(Vec::new()),
            TypeFloat2 => AttributeBuffer::Float2(Vec::new()),
            TypeMatrix => AttributeBuffer::Transform(Vec::new()),
            TypeFloat4 | TypeRGBA => AttributeBuffer::Float4(Vec::new()),
            TypeColor | TypePoint | TypeVector | TypeNormal => AttributeBuffer::Float3(Vec::new()),
        }
    }

    /// New elements are zero.
    fn resize(&mut self, size: usize) {
        match self {
            AttributeBuffer::Float(v) => v.resize(size, 0.0),
            AttributeBuffer::Float2(v) => v.resize(size, zero_float2()),
            AttributeBuffer::Float3(v) => v.resize(size, zero_float3().into()),
            AttributeBuffer::Float4(v) => v.resize(size, zero_float4()),
            AttributeBuffer::Uchar4(v) => v.resize(size, make_uchar4(0, 0, 0, 0)),
            AttributeBuffer::Normal(v) => v.resize(size, PackedNormal::default()),
            AttributeBuffer::Transform(v) => {
                v.resize(size, Transform { x: zero_float4(), y: zero_float4(), z: zero_float4() });
            }
            AttributeBuffer::Voxel(_) => {}
        }
    }

    /// `memcmp` of the original.
    fn same(&self, other: &Self) -> bool {
        fn bits4(v: &render_math::Float4) -> [u32; 4] {
            [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.w.to_bits()]
        }
        fn all<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        use AttributeBuffer::*;
        match (self, other) {
            (Float(a), Float(b)) => all(a, b, |a, b| a.to_bits() == b.to_bits()),
            (Float2(a), Float2(b)) => {
                all(a, b, |a, b| a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits())
            }
            (Float3(a), Float3(b)) => all(a, b, |a, b| {
                a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits() && a.z.to_bits() == b.z.to_bits()
            }),
            (Float4(a), Float4(b)) => all(a, b, |a, b| bits4(a) == bits4(b)),
            (Uchar4(a), Uchar4(b)) => all(a, b, |a, b| a == b),
            (Normal(a), Normal(b)) => all(a, b, |a, b| a == b),
            (Transform(a), Transform(b)) => all(a, b, |a, b| {
                bits4(&a.x) == bits4(&b.x) && bits4(&a.y) == bits4(&b.y) && bits4(&a.z) == bits4(&b.z)
            }),
            (Voxel(a), Voxel(b)) => a == b,
            _ => false,
        }
    }

    pub fn size_in_bytes(&self) -> usize {
        match self {
            AttributeBuffer::Float(v) => size_of_val(&v[..]),
            AttributeBuffer::Float2(v) => size_of_val(&v[..]),
            AttributeBuffer::Float3(v) => size_of_val(&v[..]),
            AttributeBuffer::Float4(v) => size_of_val(&v[..]),
            AttributeBuffer::Uchar4(v) => size_of_val(&v[..]),
            AttributeBuffer::Normal(v) => size_of_val(&v[..]),
            AttributeBuffer::Transform(v) => size_of_val(&v[..]),
            AttributeBuffer::Voxel(_) => 0,
        }
    }
}

/// Arbitrary data layers on meshes.
#[derive(Clone, Debug)]
pub struct Attribute {
    pub name: UString,
    pub std: AttributeStandard,

    pub type_: TypeDesc,
    /// Center motion step.
    pub center: AttributeBuffer,
    /// Other motion steps. Empty when the attribute has no motion.
    pub motion: Vec<AttributeBuffer>,
    pub size: usize,
    pub element: AttributeElement,
    pub flags: u32,

    pub modified: bool,
}

impl Attribute {
    pub fn new(
        name: UString,
        type_: TypeDesc,
        element: AttributeElement,
        sizes: &ElementSizes,
    ) -> Self {
        let mut attr = Attribute {
            name,
            std: ATTR_STD_NONE,
            type_,
            center: AttributeBuffer::new(type_, element),
            motion: Vec::new(),
            size: 0,
            element,
            flags: 0,
            modified: true,
        };
        if element & ATTR_ELEMENT_VOXEL != 0 {
            attr.size = Attribute::element_size(sizes, element);
        } else {
            attr.resize_for(sizes);
        }
        attr
    }

    /// `resize(geom, prim)`
    pub fn resize_for(&mut self, sizes: &ElementSizes) {
        if self.element & ATTR_ELEMENT_VOXEL == 0 {
            self.resize(Attribute::element_size(sizes, self.element));
        }
    }

    pub fn resize(&mut self, num_elements: usize) {
        if self.element & ATTR_ELEMENT_VOXEL != 0 || num_elements == self.size {
            return;
        }
        self.center.resize(num_elements);
        for step in &mut self.motion {
            step.resize(num_elements);
        }
        self.size = num_elements;
    }

    pub fn has_motion(&self) -> bool {
        !self.motion.is_empty()
    }

    /// Number of motion steps stored, including the center step.
    pub fn num_motion_steps(&self) -> usize {
        self.motion.len() + 1
    }

    /// Makes or frees motion steps, matching the geometry's motion_steps. New ones are zero.
    pub fn add_motion(&mut self, motion_steps: u32) {
        if motion_steps == 0 {
            return;
        }
        let motion_size = motion_steps as usize - 1;
        if motion_size == self.motion.len() {
            return;
        }
        let (type_, element, size) = (self.type_, self.element, self.size);
        self.motion.resize_with(motion_size, || {
            let mut buffer = AttributeBuffer::new(type_, element);
            buffer.resize(size);
            buffer
        });
        self.modified = true;
    }

    pub fn remove_motion(&mut self) {
        if !self.has_motion() {
            return;
        }
        self.motion.clear();
        self.modified = true;
    }

    /// Move motion steps from another attribute into this one.
    pub fn take_motion_from(&mut self, other: &mut Attribute) {
        debug_assert!(other.type_ == self.type_ && other.element == self.element && other.size == self.size);
        self.remove_motion();
        self.motion = std::mem::take(&mut other.motion);
        other.modified = true;
        self.modified = true;
    }

    /// The values. Steps are numbered with the center step at 0; without motion every step is the center.
    pub fn data<T: AttributeValue>(&self, step: usize) -> &[T] {
        if step == 0 || !self.has_motion() {
            return T::values(&self.center);
        }
        T::values(&self.motion[step - 1])
    }

    pub fn data_for_write<T: AttributeValue>(&mut self, step: usize) -> &mut [T] {
        if step == 0 {
            return T::values_mut(&mut self.center);
        }
        T::values_mut(&mut self.motion[step - 1])
    }

    /// Puts whole new data in place. In place of attributes that share their data with an owner outside.
    pub fn set_data<T: AttributeValue>(&mut self, step: usize, data: Vec<T>) {
        assert_eq!(data.len(), self.size, "the data of an attribute has the wrong size");
        let buffer = if step == 0 { &mut self.center } else { &mut self.motion[step - 1] };
        *T::values_mut(buffer) = data;
        self.modified = true;
    }

    /// Fills in a single value from plain numbers, for attributes of objects.
    pub fn set_value(&mut self, data: &[f32]) -> Result<(), super::scene::SceneError> {
        let words: &mut [f32] = match &mut self.center {
            AttributeBuffer::Float(v) => cast_slice_mut(v),
            AttributeBuffer::Float2(v) => cast_slice_mut(v),
            AttributeBuffer::Float3(v) => cast_slice_mut(v),
            AttributeBuffer::Float4(v) => cast_slice_mut(v),
            AttributeBuffer::Transform(v) => cast_slice_mut(v),
            _ => &mut [],
        };
        if words.len() != data.len() {
            return Err(super::scene::SceneError::new("a value has a wrong number of components".to_string()));
        }
        words.copy_from_slice(data);
        self.modified = true;
        Ok(())
    }

    /// From the time-ordered step, with the center step in the middle, to the attribute step with the center at 0.
    /// The number of time steps may be lower than the stored motion steps.
    pub fn time_step_to_attr_step(&self, step: usize, num_time_steps: usize) -> usize {
        let center = (num_time_steps - 1) / 2;
        match step.cmp(&center) {
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Less => step + 1,
            std::cmp::Ordering::Greater => step,
        }
    }

    pub fn data_at_time_step<T: AttributeValue>(&self, step: usize, num_time_steps: usize) -> &[T] {
        self.data(self.time_step_to_attr_step(step, num_time_steps))
    }

    pub fn data_voxel(&self) -> &ImageHandle {
        match &self.center {
            AttributeBuffer::Voxel(handle) => handle,
            _ => panic!("the attribute is not a grid of voxels"),
        }
    }

    pub fn data_voxel_for_write(&mut self) -> &mut ImageHandle {
        match &mut self.center {
            AttributeBuffer::Voxel(handle) => handle,
            _ => panic!("the attribute is not a grid of voxels"),
        }
    }

    pub fn set_data_from(&mut self, other: Attribute) {
        debug_assert!(other.type_ == self.type_ && other.element == self.element);

        self.flags = other.flags;

        /* If topology or motion steps differ, take all data. */
        if self.size != other.size || self.motion.len() != other.motion.len() {
            self.center = other.center;
            self.motion = other.motion;
            self.size = other.size;
            self.modified = true;
            return;
        }

        /* Compare each step independently. */
        if !self.center.same(&other.center) {
            self.center = other.center;
            self.modified = true;
        }
        for (step, other) in self.motion.iter_mut().zip(other.motion) {
            if !step.same(&other) {
                *step = other;
                self.modified = true;
            }
        }
    }

    /// How many values an attribute on this kind of element has.
    pub fn element_size(sizes: &ElementSizes, element: AttributeElement) -> usize {
        match element {
            ATTR_ELEMENT_OBJECT | ATTR_ELEMENT_MESH | ATTR_ELEMENT_VOXEL => 1,
            ATTR_ELEMENT_VERTEX | ATTR_ELEMENT_VERTEX_NORMAL => sizes.vertices,
            ATTR_ELEMENT_FACE => sizes.faces,
            ATTR_ELEMENT_CORNER | ATTR_ELEMENT_CORNER_BYTE | ATTR_ELEMENT_CORNER_NORMAL => sizes.corners,
            _ => 0,
        }
    }

    pub fn same_storage(a: TypeDesc, b: TypeDesc) -> bool {
        let packed_float3 = |t| matches!(t, TypeColor | TypePoint | TypeVector | TypeNormal);
        a == b || packed_float3(a) && packed_float3(b)
    }

    pub fn standard_name(std: AttributeStandard) -> &'static str {
        match std {
            ATTR_STD_POSITION => "P",
            ATTR_STD_RADIUS => "radius",
            ATTR_STD_VERTEX_NORMAL | ATTR_STD_CORNER_NORMAL => "N",
            ATTR_STD_UV => "uv",
            ATTR_STD_GENERATED => "generated",
            ATTR_STD_GENERATED_TRANSFORM => "generated_transform",
            ATTR_STD_UV_TANGENT => "tangent",
            ATTR_STD_UV_TANGENT_SIGN => "tangent_sign",
            ATTR_STD_UV_TANGENT_UNDISPLACED => "undisplaced_tangent",
            ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED => "undisplaced_tangent_sign",
            ATTR_STD_VERTEX_COLOR => "vertex_color",
            ATTR_STD_POSITION_UNDEFORMED => "undeformed",
            ATTR_STD_POSITION_UNDISPLACED => "undisplaced",
            ATTR_STD_NORMAL_UNDISPLACED => "undisplaced_N",
            ATTR_STD_PARTICLE => "particle",
            ATTR_STD_CURVE_INTERCEPT => "curve_intercept",
            ATTR_STD_CURVE_LENGTH => "curve_length",
            ATTR_STD_CURVE_RANDOM => "curve_random",
            ATTR_STD_POINT_RANDOM => "point_random",
            ATTR_STD_PTEX_FACE_ID => "ptex_face_id",
            ATTR_STD_PTEX_UV => "ptex_uv",
            ATTR_STD_VOLUME_DENSITY => "density",
            ATTR_STD_VOLUME_COLOR => "color",
            ATTR_STD_VOLUME_FLAME => "flame",
            ATTR_STD_VOLUME_HEAT => "heat",
            ATTR_STD_VOLUME_TEMPERATURE => "temperature",
            ATTR_STD_VOLUME_VELOCITY => "velocity",
            ATTR_STD_VOLUME_VELOCITY_X => "velocity_x",
            ATTR_STD_VOLUME_VELOCITY_Y => "velocity_y",
            ATTR_STD_VOLUME_VELOCITY_Z => "velocity_z",
            ATTR_STD_POINTINESS => "pointiness",
            ATTR_STD_RANDOM_PER_ISLAND => "random_per_island",
            ATTR_STD_SHADOW_TRANSPARENCY => "shadow_transparency",
            ATTR_STD_GSPLAT_RADIANCE_BASE => "radiance:base",
            ATTR_STD_GSPLAT_RADIANCE_SPHERICAL_HARMONICS_REST => "radiance:sh",
            ATTR_STD_GSPLAT_RADIANCE => "radiance",
            ATTR_STD_GSPLAT_SCALE => "scale",
            ATTR_STD_GSPLAT_ROTATION => "rotation",
            _ => "",
        }
    }

    pub fn name_standard(name: &str) -> AttributeStandard {
        if name.is_empty() {
            return ATTR_STD_NONE;
        }
        (ATTR_STD_NONE..ATTR_STD_NUM).find(|std| name == Attribute::standard_name(*std)).unwrap_or(ATTR_STD_NONE)
    }

    pub fn name_volume_standard(name: &str) -> AttributeStandard {
        const VOLUME_STDS: [AttributeStandard; 9] = [
            ATTR_STD_VOLUME_DENSITY,
            ATTR_STD_VOLUME_COLOR,
            ATTR_STD_VOLUME_FLAME,
            ATTR_STD_VOLUME_HEAT,
            ATTR_STD_VOLUME_TEMPERATURE,
            ATTR_STD_VOLUME_VELOCITY,
            ATTR_STD_VOLUME_VELOCITY_X,
            ATTR_STD_VOLUME_VELOCITY_Y,
            ATTR_STD_VOLUME_VELOCITY_Z,
        ];
        VOLUME_STDS.into_iter().find(|std| name == Attribute::standard_name(*std)).unwrap_or(ATTR_STD_NONE)
    }

    pub fn matches_standard(&self, geometry: GeometryType, std: AttributeStandard) -> bool {
        standard_type_element(geometry, std) == Some((self.type_, self.element))
    }

    pub fn kernel_type(&self) -> AttrKernelDataType {
        if self.element & ATTR_ELEMENT_IS_BYTE != 0 {
            return AttrKernelDataType::UCHAR4;
        }
        if self.element & ATTR_ELEMENT_IS_NORMAL != 0 {
            return AttrKernelDataType::NORMAL;
        }
        match self.type_ {
            TypeFloat => AttrKernelDataType::FLOAT,
            TypeFloat2 => AttrKernelDataType::FLOAT2,
            TypeFloat4 | TypeRGBA | TypeMatrix => AttrKernelDataType::FLOAT4,
            _ => AttrKernelDataType::FLOAT3,
        }
    }

    pub fn get_uv_tiles(&self, tiles: &mut BTreeSet<i32>) {
        if self.type_ != TypeFloat2 {
            return;
        }
        for uv in self.data::<Float2>(0) {
            let (u, v) = (uv.x, uv.y);
            let (mut x, mut y) = (float_to_int(u), float_to_int(v));

            if x < 0 || y < 0 || x >= 10 {
                continue;
            }

            /* Be conservative in corners - precisely touching the right or upper edge of a tile
             * should not load its right/upper neighbor as well. */
            if x > 0 && u < x as f32 + 1e-6 {
                x -= 1;
            }
            if y > 0 && v < y as f32 + 1e-6 {
                y -= 1;
            }

            tiles.insert(y.wrapping_mul(10).wrapping_add(1001 + x));
        }
    }
}

/// Type and domain that a standard attribute is required to have on the given geometry. `None` if the geometry type has no
/// such standard attribute.
pub fn standard_type_element(geometry: GeometryType, std: AttributeStandard) -> Option<(TypeDesc, AttributeElement)> {
    if geometry == GeometryType::MESH {
        Some(match std {
            ATTR_STD_POSITION
            | ATTR_STD_GENERATED
            | ATTR_STD_POSITION_UNDEFORMED
            | ATTR_STD_POSITION_UNDISPLACED => (TypePoint, ATTR_ELEMENT_VERTEX),
            ATTR_STD_VERTEX_NORMAL | ATTR_STD_NORMAL_UNDISPLACED => (TypeNormal, ATTR_ELEMENT_VERTEX_NORMAL),
            ATTR_STD_UV | ATTR_STD_PTEX_UV => (TypeFloat2, ATTR_ELEMENT_CORNER),
            ATTR_STD_UV_TANGENT | ATTR_STD_UV_TANGENT_UNDISPLACED => (TypeVector, ATTR_ELEMENT_CORNER),
            ATTR_STD_UV_TANGENT_SIGN | ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED => (TypeFloat, ATTR_ELEMENT_CORNER),
            ATTR_STD_VERTEX_COLOR => (TypeRGBA, ATTR_ELEMENT_CORNER_BYTE),
            ATTR_STD_CORNER_NORMAL => (TypeNormal, ATTR_ELEMENT_CORNER_NORMAL),
            ATTR_STD_PTEX_FACE_ID | ATTR_STD_RANDOM_PER_ISLAND => (TypeFloat, ATTR_ELEMENT_FACE),
            ATTR_STD_GENERATED_TRANSFORM => (TypeMatrix, ATTR_ELEMENT_MESH),
            ATTR_STD_POINTINESS => (TypeFloat, ATTR_ELEMENT_VERTEX),
            _ => return None,
        })
    } else if geometry == GeometryType::VOLUME {
        Some(match std {
            ATTR_STD_POSITION => (TypePoint, ATTR_ELEMENT_VERTEX),
            ATTR_STD_VERTEX_NORMAL => (TypeNormal, ATTR_ELEMENT_VERTEX_NORMAL),
            ATTR_STD_CORNER_NORMAL => (TypeNormal, ATTR_ELEMENT_CORNER_NORMAL),
            ATTR_STD_VOLUME_DENSITY
            | ATTR_STD_VOLUME_FLAME
            | ATTR_STD_VOLUME_HEAT
            | ATTR_STD_VOLUME_TEMPERATURE
            | ATTR_STD_VOLUME_VELOCITY_X
            | ATTR_STD_VOLUME_VELOCITY_Y
            | ATTR_STD_VOLUME_VELOCITY_Z => (TypeFloat, ATTR_ELEMENT_VOXEL),
            ATTR_STD_VOLUME_COLOR => (TypeColor, ATTR_ELEMENT_VOXEL),
            ATTR_STD_VOLUME_VELOCITY => (TypeVector, ATTR_ELEMENT_VOXEL),
            ATTR_STD_GENERATED_TRANSFORM => (TypeMatrix, ATTR_ELEMENT_MESH),
            _ => return None,
        })
    } else {
        None
    }
}

/// Set of attributes on a mesh.
#[derive(Clone, Debug)]
pub struct AttributeSet {
    modified_flag: u32,
    pub geometry_type: GeometryType,
    pub prim: AttributePrimitive,
    pub attributes: Vec<Attribute>,
}

impl AttributeSet {
    pub fn new(geometry_type: GeometryType, prim: AttributePrimitive) -> Self {
        AttributeSet { modified_flag: !0, geometry_type, prim, attributes: Vec::new() }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.attributes.iter().position(|attr| attr.name == *name)
    }

    fn position_std(&self, std: AttributeStandard) -> Option<usize> {
        self.attributes.iter().position(|attr| attr.std == std)
    }

    /// `add(name, type, element)`
    pub fn add_name(
        &mut self,
        name: &UString,
        type_: TypeDesc,
        element: AttributeElement,
        sizes: &ElementSizes,
    ) -> &mut Attribute {
        if let Some(i) = self.position(name) {
            /* return if same already exists */
            if self.attributes[i].type_ == type_ && self.attributes[i].element == element {
                return &mut self.attributes[i];
            }

            /* overwrite attribute with same name but different type/element */
            self.remove_at(i);
        }

        self.push(Attribute::new(name.clone(), type_, element, sizes))
    }

    fn push(&mut self, attr: Attribute) -> &mut Attribute {
        self.tag_modified(&attr);
        self.attributes.push(attr);
        self.attributes.last_mut().expect("just added")
    }

    pub fn add_from(&mut self, other: Attribute) -> &mut Attribute {
        if let Some(i) = self.position(&other.name) {
            let attr = &mut self.attributes[i];
            if attr.type_ == other.type_ && attr.element == other.element {
                attr.std = other.std;
                attr.set_data_from(other);
                return &mut self.attributes[i];
            }

            /* Overwrite attribute with the same name but different type/element. */
            self.remove_at(i);
        }

        self.push(other)
    }

    /// `find(name)`
    pub fn find_name(&self, name: &str) -> Option<&Attribute> {
        self.position(name).map(|i| &self.attributes[i])
    }

    pub fn find_name_mut(&mut self, name: &str) -> Option<&mut Attribute> {
        self.position(name).map(|i| &mut self.attributes[i])
    }

    /// `remove(name)`
    pub fn remove_name(&mut self, name: &str) {
        if let Some(i) = self.position(name) {
            self.remove_at(i);
        }
    }

    /// `add(std, name)`; an empty name becomes that of the standard. Panics if the geometry has no such attribute.
    pub fn add_std(&mut self, std: AttributeStandard, name: &str, sizes: &ElementSizes) -> &mut Attribute {
        let name = UString::from(if name.is_empty() { Attribute::standard_name(std) } else { name });
        let (type_, element) = standard_type_element(self.geometry_type, std).unwrap_or_else(|| {
            panic!("{:?} has no standard attribute {:?}", self.geometry_type, Attribute::standard_name(std))
        });
        let attr = self.add_name(&name, type_, element, sizes);
        attr.std = std;
        attr
    }

    /// `add(std)`
    pub fn add(&mut self, std: AttributeStandard, sizes: &ElementSizes) -> &mut Attribute {
        self.add_std(std, "", sizes)
    }

    pub fn copy(&mut self, attr: &Attribute, sizes: &ElementSizes) -> &mut Attribute {
        let motion_steps = sizes.motion_steps;
        let copy_attr = self.add_name(&attr.name, attr.type_, attr.element, sizes);
        copy_attr.std = attr.std;
        if attr.has_motion() {
            copy_attr.add_motion(motion_steps);
        }
        copy_attr
    }

    /// `find(std)`
    pub fn find(&self, std: AttributeStandard) -> Option<&Attribute> {
        self.position_std(std).map(|i| &self.attributes[i])
    }

    pub fn find_mut(&mut self, std: AttributeStandard) -> Option<&mut Attribute> {
        self.position_std(std).map(|i| &mut self.attributes[i])
    }

    pub fn find_matching(&self, other: &Attribute) -> Option<&Attribute> {
        self.attributes.iter().find(|attr| {
            attr.name == other.name && attr.std == other.std && attr.type_ == other.type_ && attr.element == other.element
        })
    }

    /// `remove(std)`
    pub fn remove(&mut self, std: AttributeStandard) {
        if let Some(i) = self.position_std(std) {
            self.remove_at(i);
        }
    }

    pub fn remove_at(&mut self, i: usize) {
        let attr = self.attributes.remove(i);
        self.tag_modified(&attr);
    }

    /// `find(req)`: the place in `attributes`.
    pub fn find_request(&self, req: &AttributeRequest) -> Option<usize> {
        if !req.name.empty() {
            /* Name has priority if requested. */
            if let Some(i) = self.position(&req.name) {
                return Some(i);
            }
        }

        if req.std != ATTR_STD_NONE {
            /* Next try standard attribute. */
            if let Some(i) = self.position_std(req.std) {
                return Some(i);
            }

            if req.name.empty() {
                /* Attribute not marked standard with matching name, data type and
                 * domain is accepted as well. */
                let i = self.position(Attribute::standard_name(req.std))?;
                if self.attributes[i].matches_standard(self.geometry_type, req.std) {
                    return Some(i);
                }
            }
        }

        None
    }

    pub fn resize(&mut self, sizes: &ElementSizes) {
        for attr in &mut self.attributes {
            attr.resize_for(sizes);
        }
    }

    pub fn clear(&mut self, preserve_voxel_data: bool) {
        self.attributes.retain(|attr| {
            preserve_voxel_data
                && (attr.element & ATTR_ELEMENT_VOXEL != 0 || attr.std == ATTR_STD_GENERATED_TRANSFORM)
        });
    }

    /// Update the attributes in this set with the ones from the new set, and remove any attribute not found on the new set.
    /// Says whether the place of the surface changed: then the caller has to tag the geometry as modified. The caller also
    /// has to set `transform_applied` of the geometry to false.
    pub fn update(&mut self, new_attributes: AttributeSet) -> bool {
        /* Remove any attributes not on new_attributes. */
        let mut i = 0;
        while i < self.attributes.len() {
            if new_attributes.find_matching(&self.attributes[i]).is_none() {
                self.remove_at(i);
                continue;
            }
            i += 1;
        }

        /* Add or update old_attributes based on the new_attributes. */
        let mut geometry_modified = false;
        for attr in new_attributes.attributes {
            let new_attr = self.add_from(attr);
            geometry_modified |=
                new_attr.modified && (new_attr.std == ATTR_STD_POSITION || new_attr.std == ATTR_STD_RADIUS);
        }
        geometry_modified
    }

    pub fn clear_modified(&mut self) {
        for attr in &mut self.attributes {
            attr.modified = false;
        }
        self.modified_flag = 0;
    }

    /// Whether attributes came, went or have other values.
    pub fn is_modified(&self) -> bool {
        self.modified_flag != 0 || self.attributes.iter().any(|attr| attr.modified)
    }

    /// Set the relevant modified flag for the attribute.
    fn tag_modified(&mut self, attr: &Attribute) {
        self.modified_flag |= 1 << attr.kernel_type() as u32;
    }

    /// Whether attributes of the given kernel_type were added to or removed from this set. This does not mean that the data
    /// of the remaining attributes were also modified. To check this, use `Attribute::modified`.
    pub fn modified(&self, kernel_type: AttrKernelDataType) -> bool {
        self.modified_flag & 1 << kernel_type as u32 != 0
    }
}

/// Request from a shader to use a certain attribute, so we can figure out which ones we need to store for the kernel.
///
/// The attribute is found by name, by standard attribute type, or by both.
#[derive(Clone, Debug)]
pub struct AttributeRequest {
    pub name: UString,
    pub std: AttributeStandard,

    /// Temporary variables used by GeometryManager.
    pub type_: TypeDesc,
    pub desc: AttributeDescriptor,
}

impl AttributeRequest {
    pub fn new(name: UString, std: AttributeStandard) -> Self {
        AttributeRequest {
            name,
            std,
            type_: TypeFloat,
            desc: AttributeDescriptor { element: ATTR_ELEMENT_NONE, type_: NODE_ATTR_FLOAT, _pad: [0; 3], offset: 0 },
        }
    }
}

/// Set of attributes requested by a shader.
#[derive(Clone, Debug, Default)]
pub struct AttributeRequestSet {
    pub requests: Vec<AttributeRequest>,
}

impl AttributeRequestSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn modified(&self, other: &AttributeRequestSet) -> bool {
        self.requests.len() != other.requests.len()
            || self.requests.iter().any(|a| !other.requests.iter().any(|b| a.name == b.name && a.std == b.std))
    }

    /// `add(name)`
    pub fn add_name(&mut self, name: &UString) {
        if self.requests.iter().any(|req| req.name == *name && req.std == ATTR_STD_NONE) {
            return;
        }
        self.requests.push(AttributeRequest::new(name.clone(), ATTR_STD_NONE));
    }

    /// `add(std)`
    pub fn add(&mut self, std: AttributeStandard) {
        if let Some(req) = self.requests.iter_mut().find(|req| req.std == std) {
            /* Clear the name so that std is preferred if available, and name
             * is only used as a last resort in #AttributeSet::find. */
            req.name = UString::new();
            return;
        }
        self.requests.push(AttributeRequest::new(UString::new(), std));
    }

    /// `add(reqs)`
    pub fn add_set(&mut self, reqs: &AttributeRequestSet) {
        for req in &reqs.requests {
            if req.name.empty() {
                self.add(req.std);
            } else if req.std == ATTR_STD_NONE {
                self.add_name(&req.name);
            } else {
                self.add_name_or_standard(&req.name);
            }
        }
    }

    /// Request the attribute with this name, or the standard attribute that this is the name of. This is used by e.g. the
    /// Attribute node, which accepts both even if this sometimes ambiguous. If both exist, the name has priority.
    pub fn add_name_or_standard(&mut self, name: &UString) {
        if name.empty() {
            return;
        }

        let std = Attribute::name_standard(name);

        if std == ATTR_STD_NONE {
            self.add_name(name);
        } else if !self.find(std) {
            self.requests.push(AttributeRequest::new(name.clone(), std));
        }

        /* Request the UV map that a tangent is computed from. */
        if matches!(
            std,
            ATTR_STD_UV_TANGENT
                | ATTR_STD_UV_TANGENT_SIGN
                | ATTR_STD_UV_TANGENT_UNDISPLACED
                | ATTR_STD_UV_TANGENT_SIGN_UNDISPLACED
        ) {
            self.add(ATTR_STD_UV);
        } else {
            for suffix in [".tangent_sign", ".tangent", ".undisplaced_tangent", ".undisplaced_tangent_sign"] {
                if let Some(name) = name.strip_suffix(suffix) {
                    self.add_name(&name.into());
                }
            }
        }
    }

    /// `find(name)`
    pub fn find_name(&self, name: &str) -> bool {
        self.requests.iter().any(|req| req.name == *name)
    }

    pub fn find(&self, std: AttributeStandard) -> bool {
        self.requests.iter().any(|req| req.std == std)
    }

    pub fn size(&self) -> usize {
        self.requests.len()
    }

    pub fn clear(&mut self) {
        self.requests.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles_of(u: f32, v: f32) -> Vec<i32> {
        let sizes = ElementSizes { vertices: 1, faces: 1, corners: 1, motion_steps: 0 };
        let mut attr = Attribute::new("uv".into(), TypeFloat2, ATTR_ELEMENT_CORNER, &sizes);
        attr.set_data(0, vec![make_float2(u, v)]);
        let mut tiles = BTreeSet::new();
        attr.get_uv_tiles(&mut tiles);
        tiles.into_iter().collect()
    }

    #[test]
    fn tiles_of_uvs() {
        assert_eq!(tiles_of(0.5, 0.5), [1001]);
        assert_eq!(tiles_of(3.5, 2.5), [1024]);
        /* On the edge the tile before it, and the numbers just below zero are still in the first one. */
        assert_eq!(tiles_of(1.0, 1.0), [1001]);
        assert_eq!(tiles_of(-0.5, 0.5), [1001]);
        /* Outside, and what the processor cannot make an integer of. */
        for (u, v) in [(-1.5, 0.5), (0.5, -1.5), (10.5, 0.5), (f32::NAN, 0.5), (0.5, f32::NAN), (0.5, 1e10), (f32::INFINITY, 0.5)] {
            assert!(tiles_of(u, v).is_empty(), "{u} {v}");
        }
    }
}
