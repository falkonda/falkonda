//! The 3D picture: shadow, dark corners, faces, cuts, edges, see-through things. See `stage.wgsl`.
use crate::{Gpu, Size};
use app_stage::{Item, Mode, Scene};
use kern_math::{Aabb3, Point3, Vec3};
use std::collections::HashMap;
use wgpu::*;

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth24PlusStencil8;
const DEEP: TextureFormat = TextureFormat::Depth32Float;
const SHADOW: Size = Size { w: 256, h: 256 };

/// A mesh on the graphics card.
struct Solid { v: Buffer, i: Buffer, count: u32, e: Buffer, edges: u32 }
/// What an item needs besides its mesh.
struct Slot { faces: Option<Buffer>, edges: Option<Buffer>, bent: Option<Buffer>, turn: (u64, u64, u64, u64), group: Option<BindGroup>, data: Buffer }
struct Views { size: Size, color: TextureView, depth: TextureView, out: TextureView, normal: TextureView, deep: TextureView, a: TextureView, b: TextureView, dark: BindGroup, blur_a: BindGroup, blur_b: BindGroup, mesh: BindGroup }
struct Pipes { deep: RenderPipeline, dark: RenderPipeline, blur_x: RenderPipeline, blur_y: RenderPipeline, low: RenderPipeline, spread_x: RenderPipeline, spread_y: RenderPipeline, back: RenderPipeline, floor: RenderPipeline, solid: RenderPipeline, skin: RenderPipeline, cap: RenderPipeline, wipe: RenderPipeline, edge: RenderPipeline, hidden: RenderPipeline, glass_back: RenderPipeline, glass_front: RenderPipeline, only_depth: RenderPipeline, free: RenderPipeline, free_top: RenderPipeline }

pub struct Stage {
    p: Pipes, item_l: BindGroupLayout, pic_l: BindGroupLayout, sampler: Sampler, frame: Buffer, frame_g: BindGroup,
    solids: HashMap<u64, Solid>, slots: Vec<Slot>, views: Option<Views>, free: Option<Buffer>,
    shadow: [TextureView; 2], shadow_g: [BindGroup; 2], shadow_depth: TextureView, shadow_of: Vec<(u64, [f32; 16], bool)>,
}

impl Stage {
    pub fn new(g: &Gpu) -> Self {
        let d = &g.device;
        let plain = g.plain();
        let buffer = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let read = BufferBindingType::Storage { read_only: true };
        let frame_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("frame"), entries: &[buffer(0, BufferBindingType::Uniform), BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None }] });
        let item_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("item"), entries: &[buffer(0, BufferBindingType::Uniform), buffer(1, read), buffer(2, read), buffer(3, read)] });
        let tex = |binding, sample_type| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let float = TextureSampleType::Float { filterable: true };
        let pic_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("pictures"), entries: &[tex(0, float), tex(1, if plain { float } else { TextureSampleType::Depth }), tex(2, float)] });
        let mut look = include_str!("stage.wgsl").to_string();
        if plain { look = look.replace("var deep: texture_depth_2d", "var deep: texture_2d<f32>").replace("textureLoad(deep, p, 0)", "textureLoad(deep, p, 0).r"); }
        let m = d.create_shader_module(ShaderModuleDescriptor { label: Some("stage"), source: ShaderSource::Wgsl(look.into()) });
        // a pass only has to bring what its shader reads
        let layout = |item: bool, pic: bool| d.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("stage"), bind_group_layouts: &[Some(&frame_l), item.then_some(&item_l), pic.then_some(&pic_l)], immediate_size: 0 });
        let p = pipes(d, &m, &[layout(false, false), layout(true, false), layout(false, true), layout(true, true)]);
        let sampler = d.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() });
        let uniform = |label, size| d.create_buffer(&BufferDescriptor { label: Some(label), size, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let frame = uniform("frame", FRAME as u64 * 4);
        let frame_g = d.create_bind_group(&BindGroupDescriptor { label: Some("frame"), layout: &frame_l, entries: &[BindGroupEntry { binding: 0, resource: frame.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&sampler) }] });
        let both = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let shadow = [0, 1].map(|_| g.texture("shadow", SHADOW, 1, COLOR, both).create_view(&Default::default()));
        let shadow_depth = g.texture("shadow depth", SHADOW, 1, DEEP, both).create_view(&Default::default());
        let one = g.texture("one", Size { w: 1, h: 1 }, 1, DEEP, both).create_view(&Default::default());
        let shadow_g = [0, 1].map(|i| pictures(g, &pic_l, &shadow[i], &one, &shadow[i]));
        Self { p, item_l, pic_l, sampler, frame, frame_g, solids: HashMap::new(), slots: vec![], views: None, free: None, shadow, shadow_g, shadow_depth, shadow_of: vec![] }
    }

    pub fn picture(&self) -> Option<&TextureView> { self.views.as_ref().map(|v| &v.out) }
    pub fn forget(&mut self, keep: &[u64]) { self.solids.retain(|k, _| keep.contains(k)); }

    /// True if the picture is new and empty.
    pub fn resize(&mut self, g: &Gpu, s: Size) -> bool {
        if self.views.as_ref().is_some_and(|v| v.size == s) { return false; }
        let both = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let half = Size { w: (s.w / 2).max(1), h: (s.h / 2).max(1) };
        let v = |l: &str, s, n, f, u| g.texture(l, s, n, f, u).create_view(&Default::default());
        let (color, depth, out) = (v("color", s, 4, COLOR, TextureUsages::RENDER_ATTACHMENT), v("depth", s, 4, DEPTH, TextureUsages::RENDER_ATTACHMENT), v("stage", s, 1, COLOR, both));
        let (normal, deep, a, b) = (v("normal", half, 1, COLOR, both), v("deep", half, 1, DEEP, both), v("dark", half, 1, TextureFormat::R8Unorm, both), v("dark 2", half, 1, TextureFormat::R8Unorm, both));
        let dark = pictures(g, &self.pic_l, &normal, &deep, &normal);
        let (blur_a, blur_b) = (pictures(g, &self.pic_l, &a, &deep, &normal), pictures(g, &self.pic_l, &b, &deep, &normal));
        let mesh = blur_a.clone();
        self.views = Some(Views { size: s, color, depth, out, normal, deep, a, b, dark, blur_a, blur_b, mesh });
        true
    }

    fn solid(&mut self, g: &Gpu, i: &Item) {
        let m = &i.mesh;
        if self.solids.contains_key(&m.id) { return; }
        let make = |label, usage, data: &[u8]| { let mut b = None; g.fill(&mut b, label, usage, data); b };
        let mut segs: Vec<[f32; 19]> = vec![];
        // the number of the first place of this line among those of all lines
        let mut first = 0;
        for (n, e) in m.edges.iter().enumerate() {
            let mut run = 0.0;
            let k = e.pts.len();
            // a round edge has a neighbour at both ends too
            let ring = k > 3 && e.pts[0].dist(e.pts[k - 1]) < 1e-6;
            for (i, w) in e.pts.windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                let before = if i > 0 { e.pts[i - 1] } else if ring { e.pts[k - 2] } else { a };
                let after = if i + 2 < k { e.pts[i + 2] } else if ring { e.pts[1] } else { b };
                let no = [i, i + 1, if i > 0 { i - 1 } else if ring { k - 2 } else { i }, if i + 2 < k { i + 2 } else if ring { 1 } else { i + 1 }].map(|n| f32::from_bits((first + n) as u32));
                let ([a0, a1, a2], [b0, b1, b2], [c0, c1, c2], [d0, d1, d2]) = (f3(a), f3(b), f3(before), f3(after));
                segs.push([a0, a1, a2, b0, b1, b2, f32::from_bits(n as u32), if e.sharp { 1.0 } else { 0.0 }, run, c0, c1, c2, d0, d1, d2, no[0], no[1], no[2], no[3]]);
                run += a.dist(b) as f32;
            }
            first += k;
        }
        if let (Some(v), Some(i), Some(e)) = (make("corners", BufferUsages::VERTEX, bytemuck::cast_slice(&m.v)), make("triangles", BufferUsages::INDEX, bytemuck::cast_slice(&m.tri)), make("edges", BufferUsages::VERTEX, bytemuck::cast_slice(&segs))) {
            self.solids.insert(m.id, Solid { v, i, count: m.tri.len() as u32 * 3, e, edges: segs.len() as u32 });
        }
    }

    /// Brings one item's numbers to the card.
    fn slot(&mut self, g: &Gpu, n: usize, i: &Item, s: &Scene, cuts: usize) {
        if self.slots.len() <= n { self.slots.push(Slot { faces: None, edges: None, bent: None, turn: (0, 0, 0, 0), group: None, data: g.device.create_buffer(&BufferDescriptor { label: Some("item"), size: ITEM as u64 * 4, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false }) }); }
        let slot = &mut self.slots[n];
        let turn = (i.mesh.id, i.faces.turn, i.edges.turn, i.bent.as_ref().map_or(0, |b| b.id));
        if slot.turn != turn || slot.group.is_none() {
            let a = g.fill(&mut slot.faces, "face colours", BufferUsages::STORAGE, bytemuck::cast_slice(&i.faces.now));
            let b = g.fill(&mut slot.edges, "edge colours", BufferUsages::STORAGE, bytemuck::cast_slice(&i.edges.now));
            let c = slot.bent.is_none() || slot.turn.3 != turn.3;
            let c = c && { let l = i.bent.as_ref().map_or(vec![[0.0; 4]], |b| b.v.iter().chain(&b.lines).copied().collect()); g.fill(&mut slot.bent, "bending", BufferUsages::STORAGE, bytemuck::cast_slice(&l)) };
            slot.turn = turn;
            if (a || b || c || slot.group.is_none()) && let (Some(f), Some(e), Some(s)) = (&slot.faces, &slot.edges, &slot.bent) {
                slot.group = Some(g.device.create_bind_group(&BindGroupDescriptor { label: Some("item"), layout: &self.item_l, entries: &[BindGroupEntry { binding: 0, resource: slot.data.as_entire_binding() }, BindGroupEntry { binding: 1, resource: f.as_entire_binding() }, BindGroupEntry { binding: 2, resource: e.as_entire_binding() }, BindGroupEntry { binding: 3, resource: s.as_entire_binding() }] }));
            }
        }
        let (c, look) = (i.surface, &s.look);
        let mode = if s.mode != Mode::Normal { s.mode } else { i.mode };
        let solid = i.solid(s.mode);
        let glass = if solid { 1.0 } else { (i.alpha * 1.6).min(1.0) };
        let ink = i.ink.unwrap_or(look.ink);
        let hidden = if s.mode == Mode::Glass { 0.28 } else { i.hidden };
        let mut o = Vec::with_capacity(ITEM);
        o.extend(matrix(i));
        o.extend([c.color[0], c.color[1], c.color[2], c.metal]);
        o.extend([c.rough, i.alpha, 0.72, 0.0]);
        o.extend(i.tint);
        o.extend([mode as u32 as f32, if solid { 1.0 } else { 0.0 }, if s.cut.is_some() && i.cut { 1.0 } else { 0.0 }, 0.0]);
        o.extend([i.width * s.scale as f32, 0.8, i.edge_alpha * glass, 0.0]);
        o.extend(ink);
        o.extend([look.cap[0], look.cap[1], look.cap[2], hidden * i.edge_alpha * glass]);
        o.extend([look.cap_line[0], look.cap_line[1], look.cap_line[2], (6.5 + (cuts % 3) as f32 * 1.5) * s.scale as f32 * if cuts % 2 == 1 { -1.0 } else { 1.0 }]);
        o.extend([i.swell, i.mesh.v.len() as f32, 1.0 / (i.top - i.low).max(1e-12), i.low]);
        g.queue.write_buffer(&slot.data, 0, bytemuck::cast_slice(&o));
    }

    pub fn draw(&mut self, g: &Gpu, enc: &mut CommandEncoder, s: &Scene) {
        let Some(size) = self.views.as_ref().map(|v| v.size) else { return };
        let list: Vec<&Item> = s.items.iter().filter(|i| i.visible && !i.veil && i.alpha > 0.004 && !(i.mesh.tri.is_empty() && i.mesh.edges.is_empty())).collect();
        let mut cuts = 0;
        for (n, i) in list.iter().enumerate() { self.solid(g, i); self.slot(g, n, i, s, cuts); if i.cut && i.cap { cuts += 1; } }
        let e = s.eye(size.w as f64, size.h as f64);
        let (skins, wires): (Vec<usize>, Vec<usize>) = (0..list.len()).partition(|n| !list[*n].mesh.tri.is_empty());
        let (solid, glass): (Vec<usize>, Vec<usize>) = skins.into_iter().partition(|n| list[*n].solid(s.mode));
        // the shadow lies under everything that throws one
        let throws: Vec<usize> = solid.iter().copied().filter(|n| list[*n].shadow).collect();
        let b = throws.iter().fold(Aabb3::from_points([]), |b, n| b.union(list[*n].bounds()));
        let floor = s.floor && !b.is_empty();
        let ground = if b.is_empty() { 0.0 } else { b.min.z };
        let side = (b.max.x - b.min.x).max(b.max.y - b.min.y);
        let r = if floor { side / 2.0 + side * 0.55 + 10.0 } else { 1.0 };
        let c = if floor { b.center() } else { Point3::ZERO };
        let high = if floor { (b.max.z - ground).max(1.0) } else { 1.0 };
        let reach = side.max(high);
        let flat = [1.0 / r, 0.0, 0.0, 0.0, 0.0, 1.0 / r, 0.0, 0.0, 0.0, 0.0, 1.0 / (high + 2.0), 0.0, -c.x / r, -c.y / r, -(ground - 1.0) / (high + 2.0), 1.0].map(|v| v as f32);
        let up = ((e.at.z - ground) / (e.dist * 0.06)).clamp(0.0, 1.0);
        let cut = s.cut.map_or([0.0, 0.0, 0.0, 1e9], |c| [c.n.x, c.n.y, c.n.z, c.d]);
        let v4 = |v: Vec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let n = Vec3::new(cut[0], cut[1], cut[2]);
        let cu = (if n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).cross(n).normalized().unwrap_or(Vec3::X);
        let l = &s.look;
        let mut o: Vec<f32> = Vec::with_capacity(FRAME);
        o.extend(e.matrix());
        o.extend(flat);
        o.extend(v4(e.at, 1.0));
        o.extend(v4(e.z, 0.0));
        o.extend([e.cam.yaw.cos() as f32, e.cam.yaw.sin() as f32, l.dark, (2.0 * e.cam.h / size.h as f64) as f32]);
        o.extend([size.w as f32, size.h as f32, (size.w / 2).max(1) as f32, (size.h / 2).max(1) as f32]);
        o.extend([e.near as f32, e.far as f32, e.reach as f32, (e.cam.h * 0.16).min(26.0) as f32]);
        o.extend(v4(s.pull, 0.0));
        o.extend(cut.map(|v| v as f32));
        o.extend(l.ink);
        o.extend([l.mid[0], l.mid[1], l.mid[2], 0.0, l.rim[0], l.rim[1], l.rim[2], 0.0]);
        o.extend(l.shade);
        o.extend([c.x - r, c.y - r, c.x + r, c.y + r].map(|v| v as f32));
        o.extend([ground, reach * 0.05 + 1.0, reach * 0.22 + 4.0, up].map(|v| v as f32));
        o.extend([(e.tan * e.w / e.high) as f32, e.tan as f32, 0.0, 0.0]);
        o.extend(v4(e.x, 0.0));
        o.extend(v4(e.y, 0.0));
        o.extend(v4(e.cam.t - n * (e.cam.t.dot(n) - cut[3]), e.reach * 2.0));
        o.extend(v4(cu, 0.0));
        o.extend(v4(n.cross(cu), 0.0));
        g.queue.write_buffer(&self.frame, 0, bytemuck::cast_slice(&o));
        let free: Vec<[f32; 7]> = s.tris.iter().filter(|t| !t.top).chain(s.tris.iter().filter(|t| t.top)).flat_map(|t| t.v.iter().copied()).collect();
        let below = s.tris.iter().filter(|t| !t.top).map(|t| t.v.len() as u32).sum::<u32>();
        g.fill(&mut self.free, "free", BufferUsages::VERTEX, bytemuck::cast_slice(&free));

        // the shadow stays the same while only the camera moves
        let of: Vec<(u64, [f32; 16], bool)> = throws.iter().map(|n| (list[*n].mesh.id, matrix(list[*n]), s.cut.is_some())).collect();
        if floor && (s.cut.is_some() || of != self.shadow_of) {
            {
                let mut p = pass(enc, "shadow", &self.shadow[0], None, Some(Color::BLACK), Some((&self.shadow_depth, false)));
                p.set_bind_group(0, &self.frame_g, &[]);
                p.set_pipeline(&self.p.low);
                for n in &throws { self.mesh(&mut p, *n, list[*n]); }
            }
            for (to, pipe) in [(1, &self.p.spread_x), (0, &self.p.spread_y)] {
                let mut p = pass(enc, "spread", &self.shadow[to], None, Some(Color::BLACK), None);
                p.set_bind_group(0, &self.frame_g, &[]);
                p.set_bind_group(2, &self.shadow_g[1 - to], &[]);
                p.set_pipeline(pipe);
                p.draw(0..3, 0..1);
            }
            self.shadow_of = of;
        }
        let Some(v) = &self.views else { return };
        {
            let mut p = pass(enc, "deep", &v.normal, None, Some(Color { r: 0.5, g: 0.5, b: 1.0, a: 1.0 }), Some((&v.deep, false)));
            p.set_bind_group(0, &self.frame_g, &[]);
            p.set_pipeline(&self.p.deep);
            for n in &solid { self.mesh(&mut p, *n, list[*n]); }
        }
        for (to, from, pipe) in [(&v.a, &v.dark, &self.p.dark), (&v.b, &v.blur_a, &self.p.blur_x), (&v.a, &v.blur_b, &self.p.blur_y)] {
            let mut p = pass(enc, "dark corners", to, None, Some(Color::WHITE), None);
            p.set_bind_group(0, &self.frame_g, &[]);
            p.set_bind_group(2, from, &[]);
            if !g.plain() { p.set_pipeline(pipe); p.draw(0..3, 0..1); }
        }
        let mut p = pass(enc, "stage", &v.color, Some(&v.out), Some(Color::BLACK), Some((&v.depth, true)));
        p.set_bind_group(0, &self.frame_g, &[]);
        p.set_pipeline(&self.p.back);
        p.draw(0..3, 0..1);
        if floor && up > 0.01 { p.set_bind_group(2, &self.shadow_g[0], &[]); p.set_pipeline(&self.p.floor); p.draw(0..4, 0..1); }
        p.set_bind_group(2, &v.mesh, &[]);
        p.set_pipeline(&self.p.solid);
        for n in &solid { self.mesh(&mut p, *n, list[*n]); }
        if s.cut.is_some() {
            p.set_stencil_reference(0);
            for n in solid.iter().filter(|n| list[**n].cut && list[**n].cap) {
                p.set_pipeline(&self.p.skin);
                self.mesh(&mut p, *n, list[*n]);
                p.set_pipeline(&self.p.cap);
                p.draw(0..4, 0..1);
                p.set_pipeline(&self.p.wipe);
                p.draw(0..3, 0..1);
            }
        }
        if s.edges { self.edges(&mut p, &solid, &list, s); self.edges(&mut p, &wires, &list, s); }
        if below > 0 && let Some(b) = &self.free { p.set_pipeline(&self.p.free); p.set_vertex_buffer(0, b.slice(..)); p.draw(0..below, 0..1); }
        for n in &glass {
            let i = list[*n];
            let through = i.mode == Mode::Glass || s.mode == Mode::Glass;
            p.set_pipeline(if through { &self.p.glass_back } else { &self.p.only_depth });
            self.mesh(&mut p, *n, i);
            p.set_pipeline(&self.p.glass_front);
            self.mesh(&mut p, *n, i);
        }
        if s.edges { self.edges(&mut p, &glass, &list, s); }
        if free.len() as u32 > below && let Some(b) = &self.free { p.set_pipeline(&self.p.free_top); p.set_vertex_buffer(0, b.slice(..)); p.draw(below..free.len() as u32, 0..1); }
    }

    fn mesh(&self, p: &mut RenderPass<'_>, n: usize, i: &Item) {
        let (Some(s), Some(slot)) = (self.solids.get(&i.mesh.id), self.slots.get(n)) else { return };
        p.set_bind_group(1, &slot.group, &[]);
        p.set_vertex_buffer(0, s.v.slice(..));
        p.set_index_buffer(s.i.slice(..), IndexFormat::Uint32);
        p.draw_indexed(0..s.count, 0, 0..1);
    }
    fn edges(&self, p: &mut RenderPass<'_>, which: &[usize], list: &[&Item], s: &Scene) {
        for n in which {
            let i = list[*n];
            let (Some(m), Some(slot)) = (self.solids.get(&i.mesh.id), self.slots.get(*n)) else { continue };
            if !i.show_edges || m.edges == 0 { continue; }
            p.set_bind_group(1, &slot.group, &[]);
            p.set_vertex_buffer(0, m.e.slice(..));
            if s.mode == Mode::Glass || i.hidden > 0.0 { p.set_pipeline(&self.p.hidden); p.draw(0..4, 0..m.edges); }
            p.set_pipeline(&self.p.edge);
            p.draw(0..4, 0..m.edges);
        }
    }
    #[allow(dead_code)]
    pub fn sampler(&self) -> &Sampler { &self.sampler }
}

const FRAME: usize = 16 * 2 + 4 * 19;
const ITEM: usize = 16 + 4 * 9;

/// Column by column, as the card takes it.
fn matrix(i: &Item) -> [f32; 16] {
    let (x, y, z, t) = (i.place.vector(Vec3::X), i.place.vector(Vec3::Y), i.place.vector(Vec3::Z), i.place.point(Point3::ZERO));
    [x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, t.x, t.y, t.z, 1.0].map(|v| v as f32)
}

fn pictures(g: &Gpu, layout: &BindGroupLayout, pic: &TextureView, deep: &TextureView, normal: &TextureView) -> BindGroup {
    let deep = if g.plain() { pic } else { deep };
    g.device.create_bind_group(&BindGroupDescriptor { label: Some("pictures"), layout, entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(pic) }, BindGroupEntry { binding: 1, resource: BindingResource::TextureView(deep) }, BindGroupEntry { binding: 2, resource: BindingResource::TextureView(normal) }] })
}

fn pass<'e>(enc: &'e mut CommandEncoder, label: &str, view: &TextureView, resolve: Option<&TextureView>, clear: Option<Color>, depth: Option<(&TextureView, bool)>) -> RenderPass<'e> {
    let load = clear.map_or(LoadOp::Load, LoadOp::Clear);
    enc.begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: resolve, ops: Operations { load, store: if resolve.is_some() { StoreOp::Discard } else { StoreOp::Store } } })],
        depth_stencil_attachment: depth.map(|(view, stencil)| RenderPassDepthStencilAttachment { view, depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: if stencil { StoreOp::Discard } else { StoreOp::Store } }), stencil_ops: stencil.then_some(Operations { load: LoadOp::Clear(0), store: StoreOp::Discard }) }),
        ..Default::default()
    })
}

fn f3(p: Point3) -> [f32; 3] { [p.x as f32, p.y as f32, p.z as f32] }

fn pipes(d: &Device, m: &ShaderModule, layouts: &[PipelineLayout; 4]) -> Pipes {
    let corner = vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32];
    let line = vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32, 3 => Float32, 4 => Float32, 5 => Float32x3, 6 => Float32x3, 7 => Uint32x4];
    let loose = vertex_attr_array![0 => Float32x3, 1 => Float32x4];
    let mesh = [Some(VertexBufferLayout { array_stride: 28, step_mode: VertexStepMode::Vertex, attributes: &corner })];
    let edge = [Some(VertexBufferLayout { array_stride: 76, step_mode: VertexStepMode::Instance, attributes: &line })];
    let free = [Some(VertexBufferLayout { array_stride: 28, step_mode: VertexStepMode::Vertex, attributes: &loose })];
    let over = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    let main = |write, compare| DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(compare), stencil: Default::default(), bias: Default::default() };
    let deep = Some(DepthStencilState { format: DEEP, depth_write_enabled: Some(true), depth_compare: Some(CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() });
    let face = |compare, op| StencilFaceState { compare, fail_op: op, depth_fail_op: op, pass_op: op };
    let stencil = |c, op, write, depth| DepthStencilState { stencil: StencilState { front: face(c, op), back: face(c, op), read_mask: 255, write_mask: 255 }, ..main(write, depth) };
    let make = |label: &str, vs: &str, fs: Option<&str>, buffers: &[Option<VertexBufferLayout<'_>>], topology, cull: Option<Face>, format: Option<TextureFormat>, blend: Option<BlendState>, mask, depth: Option<DepthStencilState>, samples| {
        let layout = &layouts[match label { "back" | "wipe" | "free" | "free top" => 0, "low" | "deep" | "skin" | "cap" | "edge" | "hidden" => 1, "solid" | "glass back" | "glass front" | "only depth" => 3, _ => 2 }];
        let target = [format.map(|format| ColorTargetState { format, blend, write_mask: mask })];
        d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(label), layout: Some(layout),
            vertex: VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers },
            fragment: fs.map(|fs| FragmentState { module: m, entry_point: Some(fs), compilation_options: Default::default(), targets: &target }),
            primitive: PrimitiveState { topology, cull_mode: cull, ..Default::default() },
            depth_stencil: depth, multisample: MultisampleState { count: samples, ..Default::default() }, multiview_mask: None, cache: None,
        })
    };
    use CompareFunction::{Always, Greater, LessEqual, NotEqual};
    use PrimitiveTopology::{TriangleList as List, TriangleStrip as Strip};
    let (all, none, r8) = (ColorWrites::ALL, ColorWrites::empty(), TextureFormat::R8Unorm);
    let full = |label: &str, fs: &str, format| make(label, "full_vs", Some(fs), &[], List, None, Some(format), None, all, None, 1);
    let lifted = DepthStencilState { bias: DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 }, ..main(true, LessEqual) };
    Pipes {
        deep: make("deep", "mesh_vs", Some("deep_fs"), &mesh, List, None, Some(COLOR), None, all, deep.clone(), 1),
        dark: full("dark", "dark_fs", r8), blur_x: full("blur x", "blur_x", r8), blur_y: full("blur y", "blur_y", r8),
        low: make("low", "low_vs", Some("low_fs"), &mesh, List, None, Some(COLOR), None, all, deep, 1),
        spread_x: full("spread x", "spread_x", COLOR), spread_y: full("spread y", "spread_y", COLOR),
        back: make("back", "full_vs", Some("back_fs"), &[], List, None, Some(COLOR), None, all, Some(main(false, Always)), 4),
        floor: make("floor", "floor_vs", Some("floor_fs"), &[], Strip, None, Some(COLOR), over, all, Some(main(false, Always)), 4),
        solid: make("solid", "mesh_vs", Some("mesh_fs"), &mesh, List, None, Some(COLOR), None, all, Some(lifted), 4),
        skin: make("skin", "mesh_vs", Some("skin_fs"), &mesh, List, None, Some(COLOR), None, none, Some(stencil(Always, StencilOperation::Invert, false, Always)), 4),
        cap: make("cap", "cap_vs", Some("cap_fs"), &[], Strip, None, Some(COLOR), None, all, Some(stencil(NotEqual, StencilOperation::Keep, true, LessEqual)), 4),
        wipe: make("wipe", "full_vs", Some("wipe_fs"), &[], List, None, Some(COLOR), None, none, Some(stencil(Always, StencilOperation::Zero, false, Always)), 4),
        edge: make("edge", "edge_vs", Some("edge_fs"), &edge, Strip, None, Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        hidden: make("hidden", "edge_vs", Some("hidden_fs"), &edge, Strip, None, Some(COLOR), over, all, Some(main(false, Greater)), 4),
        glass_back: make("glass back", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Front), Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        glass_front: make("glass front", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Back), Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        only_depth: make("only depth", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Back), Some(COLOR), over, none, Some(main(true, LessEqual)), 4),
        free: make("free", "free_vs", Some("free_fs"), &free, List, None, Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        free_top: make("free top", "free_vs", Some("free_fs"), &free, List, None, Some(COLOR), over, all, Some(main(false, Always)), 4),
    }
}
