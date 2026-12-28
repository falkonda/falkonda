//! The flat part: all quads of the window in one call.
use crate::{Gpu, Size};
use app_ui::scene::{Atlas, PIC, Quad};
use wgpu::*;

pub struct Quads { pipe: RenderPipeline, layout: BindGroupLayout, globals: Buffer, list: Option<Buffer>, atlas: Texture, group: Option<(BindGroup, TextureView)>, none: TextureView, pics: Texture, photo: Texture, smooth: Sampler }

/// Halves of halves, so that a small picture stays calm.
const MIPS: u32 = 4;

impl Quads {
    pub fn new(g: &Gpu, format: TextureFormat) -> Self {
        let d = &g.device;
        let tex = |binding| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("quads"), entries: &[
            BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }, tex(1), tex(2),
            BindGroupLayoutEntry { binding: 3, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2Array, multisampled: false }, count: None },
            BindGroupLayoutEntry { binding: 4, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None }, tex(5)] });
        let m = d.create_shader_module(include_wgsl!("quads.wgsl"));
        let seven = vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
        let pipe = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("quads"),
            layout: Some(&d.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 })),
            vertex: VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(VertexBufferLayout { array_stride: 112, step_mode: VertexStepMode::Instance, attributes: &seven })] },
            fragment: Some(FragmentState { module: &m, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format, blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: ColorWrites::ALL })] }),
            primitive: PrimitiveState { topology: PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        let globals = d.create_buffer(&BufferDescriptor { label: Some("globals"), size: 16, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let atlas = g.texture("atlas", Size { w: 2048, h: 2048 }, 1, TextureFormat::R8Unorm, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let none = g.texture("no stage", Size { w: 1, h: 1 }, 1, TextureFormat::Rgba8Unorm, TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
        let smooth = d.create_sampler(&SamplerDescriptor { label: Some("pictures"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..Default::default() });
        // one empty pixel until there is a first picture
        let pics = shelf(g, 1, 1, 1, 1, true);
        let photo = shelf(g, 1, 1, 1, 1, false);
        Self { pipe, layout, globals, list: None, atlas, group: None, none, pics, photo, smooth }
    }

    /// The photo on the stage, as large as it is.
    fn photo(&mut self, g: &Gpu, atlas: &mut Atlas) {
        if !std::mem::take(&mut atlas.pics.new_photo) { return; }
        let Some(p) = atlas.pics.photo() else { return };
        let most = g.device.limits().max_texture_dimension_2d;
        if p.w > most || p.h > most { return; }
        if (self.photo.width(), self.photo.height()) != (p.w, p.h) { self.photo = shelf(g, p.w, p.h, 1, 1, false); self.group = None; }
        g.queue.write_texture(TexelCopyTextureInfo { texture: &self.photo, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All }, &p.px, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(p.w * 4), rows_per_image: None }, Extent3d { width: p.w, height: p.h, depth_or_array_layers: 1 });
    }

    /// Hands new pictures to the graphics card. The old ones move along when more room is needed.
    fn pictures(&mut self, g: &Gpu, atlas: &mut Atlas) {
        if atlas.pics.fresh.is_empty() { return; }
        let (w, h) = (PIC.0 as u32, PIC.1 as u32);
        let n = atlas.pics.count().max(1);
        let old = &self.pics;
        if old.width() != w || old.depth_or_array_layers() < n {
            let new = shelf(g, w, h, n.next_multiple_of(8), MIPS, true);
            if old.width() == w {
                let mut e = g.device.create_command_encoder(&Default::default());
                for m in 0..MIPS { let at = |t| TexelCopyTextureInfo { texture: t, mip_level: m, origin: Origin3d::ZERO, aspect: TextureAspect::All }; e.copy_texture_to_texture(at(old), at(&new), Extent3d { width: w >> m, height: h >> m, depth_or_array_layers: old.depth_or_array_layers() }); }
                g.queue.submit([e.finish()]);
            }
            self.pics = new;
            self.group = None;
        }
        for (i, px) in atlas.pics.fresh.drain(..) {
            let (mut px, mut w, mut h) = (px, w as usize, h as usize);
            for m in 0..MIPS {
                g.queue.write_texture(TexelCopyTextureInfo { texture: &self.pics, mip_level: m, origin: Origin3d { x: 0, y: 0, z: i }, aspect: TextureAspect::All }, &px, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w as u32 * 4), rows_per_image: None }, Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 });
                let (a, b) = (w / 2, h / 2);
                let mut next = vec![0u8; a * b * 4];
                for y in 0..b { for x in 0..a { for c in 0..4 { let q = |x: usize, y: usize| px[(y * w + x) * 4 + c] as u32; next[(y * a + x) * 4 + c] = ((q(2 * x, 2 * y) + q(2 * x + 1, 2 * y) + q(2 * x, 2 * y + 1) + q(2 * x + 1, 2 * y + 1) + 2) / 4) as u8; } } }
                (px, w, h) = (next, a, b);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, g: &Gpu, enc: &mut CommandEncoder, target: &TextureView, size: Size, quads: &[Quad], atlas: &mut Atlas, stage: Option<&TextureView>) {
        self.pictures(g, atlas);
        self.photo(g, atlas);
        if let Some((a, b)) = atlas.changed.take() {
            let n = atlas.size;
            g.queue.write_texture(TexelCopyTextureInfo { texture: &self.atlas, mip_level: 0, origin: Origin3d { x: 0, y: a as u32, z: 0 }, aspect: TextureAspect::All }, &atlas.px[a * n..b * n], TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n as u32), rows_per_image: None }, Extent3d { width: n as u32, height: (b - a) as u32, depth_or_array_layers: 1 });
        }
        g.queue.write_buffer(&self.globals, 0, bytemuck::cast_slice(&[size.w as f32, size.h as f32, 0.0, 0.0]));
        g.fill(&mut self.list, "quads", BufferUsages::VERTEX, bytemuck::cast_slice(quads));
        let stage = stage.unwrap_or(&self.none);
        if self.group.as_ref().is_none_or(|(_, v)| v != stage) {
            let group = g.device.create_bind_group(&BindGroupDescriptor { label: Some("quads"), layout: &self.layout, entries: &[
                BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&self.atlas.create_view(&Default::default())) },
                BindGroupEntry { binding: 2, resource: BindingResource::TextureView(stage) },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&self.pics.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() })) },
                BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&self.smooth) },
                BindGroupEntry { binding: 5, resource: BindingResource::TextureView(&self.photo.create_view(&Default::default())) }] });
            self.group = Some((group, stage.clone()));
        }
        let mut p = enc.begin_render_pass(&RenderPassDescriptor { label: Some("quads"), color_attachments: &[Some(RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store } })], ..Default::default() });
        if let (Some(l), Some((b, _))) = (&self.list, &self.group) && !quads.is_empty() {
            p.set_pipeline(&self.pipe);
            p.set_bind_group(0, b, &[]);
            p.set_vertex_buffer(0, l.slice(..));
            p.draw(0..4, 0..quads.len() as u32);
        }
    }
}

fn shelf(g: &Gpu, w: u32, h: u32, n: u32, mips: u32, list: bool) -> Texture {
    g.device.create_texture(&TextureDescriptor { label: Some("pictures"), size: Extent3d { width: w, height: h, depth_or_array_layers: n }, mip_level_count: mips, sample_count: 1, dimension: TextureDimension::D2, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC, view_formats: &[], // OpenGL has to know at once that it is a list, also of a single picture
        texture_binding_view_dimension: list.then_some(TextureViewDimension::D2Array) })
}
