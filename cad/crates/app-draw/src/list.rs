//! Long lists of numbers that every shader can read. A card with OpenGL 3.3 or 4.1 has no such buffers: there a list is
//! a picture, [`ROW`] places wide.
use crate::{Gpu, Size};
use wgpu::*;

/// Every card has pictures this wide. `stage.wgsl` gets the same number.
pub const ROW: usize = 1024;

pub struct List { label: &'static str, bare: bool, buffer: Option<Buffer>, rows: Option<(Texture, TextureView)> }

impl List {
    pub fn new(g: &Gpu, label: &'static str) -> Self { Self { label, bare: g.bare(), buffer: None, rows: None } }
    pub fn is_empty(&self) -> bool { self.buffer.is_none() && self.rows.is_none() }
    pub fn clear(&mut self) { (self.buffer, self.rows) = (None, None); }

    /// How many places a list can have.
    pub fn most(g: &Gpu) -> usize {
        let l = g.device.limits();
        if g.bare() { l.max_texture_dimension_2d as usize * ROW } else { l.max_storage_buffer_binding_size as usize / 32 }
    }

    /// What the shaders see it as.
    pub fn kind(g: &Gpu) -> BindingType {
        if g.bare() { BindingType::Texture { sample_type: TextureSampleType::Float { filterable: false }, view_dimension: TextureViewDimension::D2, multisampled: false } }
        else { BindingType::Buffer { ty: BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None } }
    }

    /// Grows when needed. True if it is a new one.
    pub fn fill(&mut self, g: &Gpu, data: &[[f32; 4]]) -> bool {
        if !self.bare { return g.fill(&mut self.buffer, self.label, BufferUsages::STORAGE, bytemuck::cast_slice(data)); }
        let need = data.len().div_ceil(ROW).max(1) as u32;
        let fresh = self.rows.as_ref().is_none_or(|(t, _)| t.height() < need);
        if fresh {
            self.rows = None;
            let h = need.next_power_of_two().min(g.device.limits().max_texture_dimension_2d);
            let t = g.texture(self.label, Size { w: ROW as u32, h }, 1, TextureFormat::Rgba32Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
            let v = t.create_view(&Default::default());
            self.rows = Some((t, v));
        }
        if let Some((t, _)) = &self.rows {
            // whole rows, then what is left of the last one
            let (whole, rest) = data.split_at(data.len() / ROW * ROW);
            for (y, w, part) in [(0, ROW, whole), (whole.len() / ROW, rest.len(), rest)] {
                if part.is_empty() { continue; }
                let (w, h) = (w as u32, part.len().div_ceil(ROW) as u32);
                g.queue.write_texture(TexelCopyTextureInfo { texture: t, mip_level: 0, origin: Origin3d { x: 0, y: y as u32, z: 0 }, aspect: TextureAspect::All }, bytemuck::cast_slice(part), TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 16), rows_per_image: None }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
            }
        }
        fresh
    }

    pub fn bound(&self) -> Option<BindingResource<'_>> { self.buffer.as_ref().map(|b| b.as_entire_binding()).or_else(|| self.rows.as_ref().map(|(_, v)| BindingResource::TextureView(v))) }

    /// The shaders for a card without such buffers.
    pub fn as_rows(look: &str) -> String {
        let mut look = look.to_string();
        for name in ["things", "paint", "shifts"] {
            look = look.replace(&format!("var<storage, read> {name}: array<vec4f>"), &format!("var {name}: texture_2d<f32>"))
                .replace(&format!("return {name}[min(first + i, arrayLength(&{name}) - 1u)];"), &format!("let n = first + i; let y = min(n / {ROW}u, textureDimensions({name}).y - 1u); return textureLoad({name}, vec2i(vec2u(n % {ROW}u, y)), 0);"));
        }
        look
    }
}
