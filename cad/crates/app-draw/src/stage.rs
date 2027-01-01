//! The 3D picture: shadow, dark corners, faces, cuts, edges, see-through things. See `stage.wgsl`.
use crate::list::List;
use crate::room::{Room, Spot};
use crate::{Gpu, Size};
use app_stage::{EdgeLine, FAR, Item, Mesh, Mode, Print, Scene, corner};
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use wgpu::*;

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth24PlusStencil8;
const DEEP: TextureFormat = TextureFormat::Depth32Float;
const SHADOW: Size = Size { w: 256, h: 256 };

/// A shape on the graphics card.
struct Solid { own: Shape, /** The simpler ones, and which of them were asked for. */ far: [Option<Shape>; 2], asked: [bool; 2], /** How the first one of its kind is moved to come where this one was made. */ from: Transform }
struct Shape { v: Spot, i: Spot, small: bool, count: u32, /** Without them if there was no room. */ e: Option<Spot>, edges: u32 }
impl Solid {
    /// 0 is the shape itself, then the simpler ones. Where one is missing, the next finer one.
    fn at(&self, level: u8) -> &Shape { (0..level as usize).rev().find_map(|k| self.far[k].as_ref()).unwrap_or(&self.own) }
}
/// What was found out about the colours of an item, so that it is not looked for in every frame.
#[derive(Clone, Copy, Default, PartialEq)]
struct Slot { turn: (u64, u64, u64, u64, u64), faces: bool, edges: bool }
/// How an item is drawn in this frame.
struct Way { /** Its shape on the card, or none for the box around it. */ kin: Option<u64>, /** Neither outside of the picture nor too small to be seen. */ seen: bool, /** Large enough for lines. */ lines: bool, /** Where in the picture it can be at most: from and how much. */ at: [u32; 4], bent: bool, /** See [`Solid::at`]. */ level: u8, /** See [`Item::parts`]. */ parts: Option<Vec<std::ops::Range<u32>>> }
struct Views { size: Size, color: TextureView, depth: TextureView, out: TextureView, normal: TextureView, deep: TextureView, a: TextureView, b: TextureView, dark: BindGroup, blur_a: BindGroup, blur_b: BindGroup, mesh: BindGroup }
/// Equal shapes that are drawn at once: one of them, and where their numbers are in `order`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lot { one: usize, level: u8, from: u32, n: u32 }
/// The programs for the card, first those that every part needs. Old cards take a tenth of a second and more for each,
/// so each is made when it is needed first, or while nobody waits: see [`Stage::warm`].
#[derive(Clone, Copy, Debug)]
enum Pipe { Back, Solid, Edge, Low, SpreadX, SpreadY, Floor, Deep, Dark, BlurX, BlurY, Free, FreeTop, Sheet, SheetTop, GlassBack, GlassFront, OnlyDepth, Hidden, Skin, Cap, Wipe }
const PIPES: [Pipe; 22] = { use Pipe::*; [Back, Solid, Edge, Low, SpreadX, SpreadY, Floor, Deep, Dark, BlurX, BlurY, Free, FreeTop, Sheet, SheetTop, GlassBack, GlassFront, OnlyDepth, Hidden, Skin, Cap, Wipe] };
struct Pipes { d: Device, m: ShaderModule, old: bool, layouts: [PipelineLayout; 5], made: [OnceCell<RenderPipeline>; PIPES.len()] }

pub struct Stage {
    p: Pipes, item_l: BindGroupLayout, pic_l: BindGroupLayout, frame: Buffer, frame_g: BindGroup,
    solids: HashMap<u64, Solid>, corners: Room, triangles: Room, lines: Room, block: Option<Solid>,
    /// Shapes the card has no room for.
    left: HashSet<u64>, short: usize,
    slots: Vec<Slot>, ways: Vec<Way>, items: List, /** What is in `items` now. */ told: Vec<[f32; 4]>, paint: List, shifts: List, group: Option<BindGroup>,
    /// First the number of each item, then those that are drawn together, see [`Lot`].
    order: Option<Buffer>, lines_l: BindGroupLayout, lines_g: Vec<Option<BindGroup>>, /** Only for old cards: the numbers again, each `step` from the next. */ one_g: Option<BindGroup>, ones: Option<Buffer>, step: u32,
    views: Option<Views>, free: Option<Buffer>, one: TextureView, prints: HashMap<u64, BindGroup>, sheet_at: Option<Buffer>,
    shadow: [TextureView; 2], shadow_g: [BindGroup; 2], shadow_depth: TextureView, shadow_of: Vec<(u64, [f32; 16], bool)>,
}

impl Stage {
    pub fn new(g: &Gpu) -> Self {
        let d = &g.device;
        let plain = g.plain();
        let buffer = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let list = |binding| BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty: List::kind(g), count: None };
        let frame_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("frame"), entries: &[buffer(0, BufferBindingType::Uniform), BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None }] });
        let item_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("item"), entries: &[list(0), list(1), list(2)] });
        let lines_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("lines"), entries: &[if g.bare() { BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::VERTEX, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None }, count: None } } else { BindGroupLayoutEntry { visibility: ShaderStages::VERTEX, ..list(0) } }] });
        let tex = |binding, sample_type| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let float = TextureSampleType::Float { filterable: true };
        let pic_l = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("pictures"), entries: &[tex(0, float), tex(1, if plain { float } else { TextureSampleType::Depth }), tex(2, float)] });
        let mut look = include_str!("stage.wgsl").to_string();
        if plain { look = look.replace("var deep: texture_depth_2d", "var deep: texture_2d<f32>").replace("textureLoad(deep, p, 0)", "textureLoad(deep, p, 0).r"); }
        // what an old card does not know stays away from it
        if g.bare() { look = List::as_rows(&look); look = look.lines().filter(|l| !l.contains("> places:")).collect::<Vec<_>>().join("\n"); if let (Some(a), Some(b)) = (look.find("@vertex fn edge_vs("), look.find("// Old cards cannot")) { look.replace_range(a..b, ""); } }
        let m = d.create_shader_module(ShaderModuleDescriptor { label: Some("stage"), source: ShaderSource::Wgsl(look.into()) });
        // a pass only has to bring what its shader reads
        let layout = |item: bool, pic: bool| d.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("stage"), bind_group_layouts: &[Some(&frame_l), item.then_some(&item_l), pic.then_some(&pic_l)], immediate_size: 0 });
        let edges = d.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("edges"), bind_group_layouts: &[Some(&frame_l), Some(&item_l), Some(&lines_l)], immediate_size: 0 });
        let p = Pipes { d: d.clone(), m, old: g.bare(), layouts: [layout(false, false), layout(true, false), layout(false, true), layout(true, true), edges], made: Default::default() };
        let sampler = d.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, anisotropy_clamp: 8, ..Default::default() });
        let uniform = |label, size| d.create_buffer(&BufferDescriptor { label: Some(label), size, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let frame = uniform("frame", FRAME as u64 * 4);
        let frame_g = d.create_bind_group(&BindGroupDescriptor { label: Some("frame"), layout: &frame_l, entries: &[BindGroupEntry { binding: 0, resource: frame.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&sampler) }] });
        let both = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let shadow = [0, 1].map(|_| g.texture("shadow", SHADOW, 1, COLOR, both).create_view(&Default::default()));
        let shadow_depth = g.texture("shadow depth", SHADOW, 1, DEEP, both).create_view(&Default::default());
        let one = g.texture("one", Size { w: 1, h: 1 }, 1, DEEP, both).create_view(&Default::default());
        let shadow_g = [0, 1].map(|i| pictures(g, &pic_l, &shadow[i], &one, &shadow[i]));
        Self { p, item_l, pic_l, frame, frame_g, solids: HashMap::new(), corners: Room::new("corners", BufferUsages::VERTEX), triangles: Room::new("triangles", BufferUsages::INDEX), lines: Room::new("lines", if g.bare() { BufferUsages::VERTEX } else { BufferUsages::STORAGE }), block: None, left: HashSet::new(), short: 0, slots: vec![], ways: vec![], items: List::new(g, "things"), told: vec![], order: None, lines_l, lines_g: vec![], one_g: None, ones: None, paint: List::new(g, "colours"), shifts: List::new(g, "bending"), group: None, step: (ITEM as u32 * 4).next_multiple_of(d.limits().min_uniform_buffer_offset_alignment), views: None, free: None, one, prints: HashMap::new(), sheet_at: None, shadow, shadow_g, shadow_depth, shadow_of: vec![] }
    }

    /// Makes the next program for the card that no picture has needed yet. False if all are there.
    pub fn warm(&self) -> bool { PIPES.into_iter().find(|p| self.p.made[*p as usize].get().is_none()).inspect(|p| { self.p.get(*p); }).is_some() }

    pub fn picture(&self) -> Option<&TextureView> { self.views.as_ref().map(|v| &v.out) }
    /// Only these shapes are still needed: the first numbers of [`Mesh::kin`].
    pub fn forget(&mut self, keep: &HashSet<u64>) {
        let gone: Vec<u64> = self.solids.keys().filter(|k| !keep.contains(k)).copied().collect();
        // whoever found no room may find some now
        if !gone.is_empty() { self.left.clear(); }
        for k in gone { self.drop(k); }
    }
    fn drop(&mut self, k: u64) {
        let Some(s) = self.solids.remove(&k) else { return };
        self.give(s);
    }
    fn give(&mut self, s: Solid) {
        for s in std::iter::once(s.own).chain(s.far.into_iter().flatten()) {
            self.corners.back(s.v);
            self.triangles.back(s.i);
            if let Some(e) = s.e { self.lines.back(e); }
        }
    }
    /// How many things the last picture shows without all they have, because the card is full.
    pub fn short(&self) -> usize { self.short }
    /// Bytes the shapes take on the card.
    pub fn held(&self) -> u64 { self.corners.held() + self.triangles.held() + self.lines.held() }

    /// True if the picture is new and empty.
    pub fn resize(&mut self, g: &Gpu, s: Size) -> bool {
        if self.views.as_ref().is_some_and(|v| v.size == s) { return false; }
        self.views = None;
        if !self.pictures(g, s) {
            // the picture itself comes first; the shapes come back as far as there is room
            self.forget(&HashSet::new());
            if !self.pictures(g, s) { self.views = None; }
        }
        true
    }
    /// Makes the pictures that are drawn into. False if there was no room.
    fn pictures(&mut self, g: &Gpu, s: Size) -> bool {
        g.was_full();
        let both = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let half = Size { w: (s.w / 2).max(1), h: (s.h / 2).max(1) };
        let v = |l: &str, s, n, f, u| g.texture(l, s, n, f, u).create_view(&Default::default());
        let (color, depth, out) = (v("color", s, 4, COLOR, TextureUsages::RENDER_ATTACHMENT), v("depth", s, 4, DEPTH, TextureUsages::RENDER_ATTACHMENT), v("stage", s, 1, COLOR, both));
        let (normal, deep, a, b) = (v("normal", half, 1, COLOR, both), v("deep", half, 1, DEEP, both), v("dark", half, 1, TextureFormat::R8Unorm, both), v("dark 2", half, 1, TextureFormat::R8Unorm, both));
        let dark = pictures(g, &self.pic_l, &normal, &deep, &normal);
        let (blur_a, blur_b) = (pictures(g, &self.pic_l, &a, &deep, &normal), pictures(g, &self.pic_l, &b, &deep, &normal));
        let mesh = blur_a.clone();
        self.views = Some(Views { size: s, color, depth, out, normal, deep, a, b, dark, blur_a, blur_b, mesh });
        !g.was_full()
    }

    /// Brings to the card what the scene needs, the largest things first: what finds no room is small then.
    fn shapes(&mut self, g: &Gpu, list: &[&Item]) {
        if self.block.is_none() { self.block = self.solid(g, &block()); }
        // simpler ones come when they are ready, a few in each picture
        let mut far = 0;
        for i in list {
            let Some(s) = self.solids.get(&i.mesh.kin.0) else { continue };
            let ready = [0, 1].map(|k| !s.asked[k] && i.mesh.far[k].get().is_some());
            if ready == [false; 2] { continue; }
            let from = s.from;
            for k in (0..2).filter(|k| ready[*k]) {
                let Some(m) = i.mesh.far[k].get() else { continue };
                let new = if m.tri.is_empty() { None } else if from == Transform::IDENTITY { self.make(g, m) } else { self.make(g, &m.moved(&from)) };
                if let Some(s) = self.solids.get_mut(&i.mesh.kin.0) { (s.asked[k], s.far[k]) = (true, new); }
            }
            far += 1;
            if far >= 64 { break; }
        }
        let mut seen = HashSet::new();
        let mut new: Vec<&Mesh> = list.iter().map(|i| &*i.mesh).filter(|m| !self.solids.contains_key(&m.kin.0) && !self.left.contains(&m.kin.0) && seen.insert(m.kin.0)).collect();
        if new.is_empty() { return; }
        new.sort_by(|a, b| b.bounds.size().norm2().total_cmp(&a.bounds.size().norm2()));
        let (mut tidy, mut misses) = (false, 0);
        for m in new {
            // after so many in a row nothing fits any more, and asking takes time
            if misses > 8 { self.left.insert(m.kin.0); continue; }
            let mut got = self.solid(g, m);
            if got.as_ref().is_none_or(|s| s.own.e.is_none() && s.own.edges > 0) && !std::mem::replace(&mut tidy, true) {
                // what only other pictures show makes room; it comes back when it is needed
                let here: HashSet<u64> = list.iter().map(|i| i.mesh.kin.0).collect();
                let gone: Vec<u64> = self.solids.keys().filter(|k| !here.contains(k)).copied().collect();
                if !gone.is_empty() {
                    if let Some(s) = got.take() { self.solids.insert(m.kin.0, s); self.drop(m.kin.0); }
                    for k in gone { self.drop(k); }
                    got = self.solid(g, m);
                }
            }
            match got { Some(s) => { misses = 0; self.solids.insert(m.kin.0, s); } None => { misses += 1; self.left.insert(m.kin.0); } }
        }
        g.holding(self.held());
    }

    fn solid(&mut self, g: &Gpu, m: &Mesh) -> Option<Solid> { Some(Solid { own: self.make(g, m)?, far: [None, None], asked: [false; 2], from: m.kin.1 }) }
    fn make(&mut self, g: &Gpu, m: &Mesh) -> Option<Shape> {
        g.holding(self.held());
        let v: Vec<[u32; 5]> = m.v.iter().map(|c| [c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), packed([c[3], c[4], c[5]]), c[6].to_bits()]).collect();
        let v = self.corners.put(g, bytemuck::cast_slice(&v))?;
        g.holding(self.held());
        let small = m.v.len() <= 1 << 16;
        let i = if small { self.triangles.put(g, bytemuck::cast_slice(&m.tri.iter().map(|t| t.map(|i| i as u16)).collect::<Vec<_>>())) } else { self.triangles.put(g, bytemuck::cast_slice(&m.tri)) };
        let Some(i) = i else { self.corners.back(v); return None };
        g.holding(self.held());
        let l = lines(&m.edges);
        // (what the card cannot look up at once is left out)
        let fits = g.bare() || l.len() as u64 * PLACE <= g.device.limits().max_storage_buffer_binding_size as u64;
        let e = if fits { self.lines.put(g, bytemuck::cast_slice(&l)) } else { None };
        Some(Shape { v, i, small, count: m.tri.len() as u32 * 3, e, edges: (l.len() as u32).saturating_sub(3) })
    }

    /// Decides how each item is drawn, and brings its numbers to the card. False if there was no room for them.
    fn numbers(&mut self, g: &Gpu, list: &[&Item], s: &Scene, eye: &[f32; 16], size: Size) -> bool {
        self.ways.clear();
        self.short = 0;
        let mut data: Vec<[f32; 4]> = Vec::with_capacity((list.len() * ITEM).max(1));
        self.slots.resize(list.len(), Slot::default());
        let mut paint: Vec<[f32; 4]> = vec![[0.0; 4]];
        let mut shifts: Vec<[f32; 4]> = vec![[0.0; 4]];
        let mut fresh = self.paint.is_empty() || self.shifts.is_empty();
        let mut cuts = 0;
        for (n, i) in list.iter().enumerate() {
            let solid = self.solids.get(&i.mesh.kin.0);
            if solid.is_none_or(|s| s.own.e.is_none() && s.own.edges > 0) { self.short += 1; }
            let bent = i.bent.as_ref().filter(|_| solid.is_some());
            let turn = (i.mesh.id, i.faces.turn, i.edges.turn, bent.map_or(0, |b| b.id), i.skins.as_ref().map_or(0, |s| s.id));
            let any = |p: &[[f32; 4]]| p.iter().any(|c| c[3] > 0.0);
            if self.slots[n].turn != turn {
                let was = self.slots[n];
                self.slots[n] = Slot { turn, faces: i.skins.is_some() || any(&i.faces.now), edges: any(&i.edges.now) };
                let now = self.slots[n];
                // most things have no colours of their own, and had none before
                fresh |= was.faces || was.edges || now.faces || now.edges || was.turn.3 != turn.3;
            }
            let slot = self.slots[n];
            let mut at = [0u32; 4];
            if slot.faces { at[0] = paint.len() as u32; paint.extend(&i.faces.now); }
            // surfaces of single faces come after the colours that lie over them: colour and metal, then roughness and whether there is one
            if let Some(s) = &i.skins { paint.extend((0..i.faces.now.len()).flat_map(|f| s.of.get(f).copied().flatten().map_or([[0.0; 4]; 2], |q| [[q.color[0], q.color[1], q.color[2], q.metal], [q.rough, 1.0, 0.0, 0.0]]))); }
            if slot.edges { at[1] = paint.len() as u32; paint.extend(&i.edges.now); }
            // from the shape on the card to this one
            let rel = solid.map_or(Transform::IDENTITY, |s| if s.from == i.mesh.kin.1 { Transform::IDENTITY } else { s.from.inverse().then(&i.mesh.kin.1) });
            if let Some(b) = bent {
                let back = rel.inverse();
                let turned = |c: &[f32; 4]| if rel == Transform::IDENTITY { *c } else { let v = back.direction(Vec3::new(c[1] as f64, c[2] as f64, c[3] as f64)); [c[0], v.x as f32, v.y as f32, v.z as f32] };
                at[2] = shifts.len() as u32;
                shifts.extend(b.v.iter().map(turned));
                at[3] = shifts.len() as u32;
                shifts.extend(along(&i.mesh.edges).map(|p| p.and_then(|(first, k, ..)| b.lines.get(first + k)).map_or([0.0; 4], turned)));
            }
            let m = match solid { Some(_) => matrix(&rel.then(&i.place)), None => boxed(i) };
            let (wide, place) = in_sight(eye, i.bounds(), size);
            // what bends or is not drawn whole counts the corners of its own shape
            let level = if bent.is_some() || i.parts.is_some() { 0 } else { FAR.iter().filter(|f| wide < **f).count() as u8 };
            self.ways.push(Way { kin: solid.map(|_| i.mesh.kin.0), seen: wide > 0.5, lines: wide > 4.0, at: place, level, bent: bent.is_some(), parts: i.parts.clone().filter(|_| solid.is_some()) });
            data.extend(item(i, s, m, cuts, at, solid.and_then(|s| s.at(level).e.as_ref()).map_or(0, |e| e.at / PLACE)));
            if i.cut && i.cap { cuts += 1; }
        }
        // what is too much for the card at once goes without its colours
        let most = List::most(g);
        if paint.len() > most { paint.truncate(1); }
        if shifts.len() > most { shifts.truncate(1); }
        // while only the camera moves nothing about them is new
        let mut new = false;
        if data.is_empty() { data.push([0.0; 4]); }
        if self.items.is_empty() || data != self.told { new = self.items.fill(g, &data); self.told = data; }
        if g.bare() {
            let have = self.ones.as_ref().map_or(0, |b| b.size() / self.step as u64) as usize;
            if have < list.len() {
                let mut all = vec![0u8; list.len().next_power_of_two() * self.step as usize];
                for (n, b) in all.chunks_mut(self.step as usize).enumerate() { b[..4].copy_from_slice(&(n as u32).to_ne_bytes()); }
                g.fill(&mut self.ones, "ones", BufferUsages::UNIFORM, &all);
                self.one_g = self.ones.as_ref().map(|b| g.device.create_bind_group(&BindGroupDescriptor { label: Some("one"), layout: &self.lines_l, entries: &[BindGroupEntry { binding: 1, resource: BindingResource::Buffer(BufferBinding { buffer: b, offset: 0, size: BufferSize::new(16) }) }] }));
            }
        } else {
            let most = g.device.limits().max_storage_buffer_binding_size as u64;
            self.lines_g = self.lines.pages().map(|b| b.map(|b| g.device.create_bind_group(&BindGroupDescriptor { label: Some("lines"), layout: &self.lines_l, entries: &[BindGroupEntry { binding: 0, resource: BindingResource::Buffer(BufferBinding { buffer: b, offset: 0, size: BufferSize::new(b.size().min(most) / 16 * 16) }) }] }))).collect();
        }
        if fresh {
            new |= self.paint.fill(g, &paint);
            new |= self.shifts.fill(g, &shifts);
        }
        if g.was_full() { return false; }
        if (new || self.group.is_none()) && let (Some(i), Some(p), Some(s)) = (self.items.bound(), self.paint.bound(), self.shifts.bound()) {
            self.group = Some(g.device.create_bind_group(&BindGroupDescriptor { label: Some("item"), layout: &self.item_l, entries: &[BindGroupEntry { binding: 0, resource: i }, BindGroupEntry { binding: 1, resource: p }, BindGroupEntry { binding: 2, resource: s }] }));
        }
        true
    }

    /// Those of equal shape become one lot, in the order in which the first of each comes.
    fn lots(&self, which: impl Iterator<Item = usize>, simple: bool, order: &mut Vec<u32>) -> Vec<Lot> {
        let level = |w: &Way| if simple && !w.bent && w.parts.is_none() { 2 } else { w.level };
        let mut at: HashMap<(Option<u64>, u8), usize> = HashMap::new();
        let mut all: Vec<Vec<u32>> = vec![];
        for n in which {
            let w = &self.ways[n];
            // what bends or is not drawn whole stays alone
            if w.bent || w.parts.is_some() { all.push(vec![n as u32]); continue; }
            let k = *at.entry((w.kin, level(w))).or_insert_with(|| { all.push(vec![]); all.len() - 1 });
            all[k].push(n as u32);
        }
        all.into_iter().map(|l| { let from = order.len() as u32; order.extend(&l); Lot { one: l[0] as usize, level: level(&self.ways[l[0] as usize]), from, n: l.len() as u32 } }).collect()
    }
    fn alone(&self, n: usize) -> Lot { Lot { one: n, level: self.ways[n].level, from: n as u32, n: 1 } }

    pub fn draw(&mut self, g: &Gpu, enc: &mut CommandEncoder, s: &Scene) {
        let Some(size) = self.views.as_ref().map(|v| v.size) else { return };
        let list: Vec<&Item> = s.items.iter().filter(|i| i.visible && !i.veil && i.alpha > 0.004 && !(i.mesh.tri.is_empty() && i.mesh.edges.is_empty())).collect();
        let e = s.eye(size.w as f64, size.h as f64);
        self.shapes(g, &list);
        if !self.numbers(g, &list, s, &e.matrix(), size) {
            // not even that: only boxes from now on, until something is closed
            self.group = None;
            self.items.clear();
            self.told.clear();
            self.paint.clear();
            self.shifts.clear();
            for k in self.solids.keys().copied().collect::<Vec<_>>() { self.drop(k); self.left.insert(k); }
            self.short = list.len();
            return;
        }
        let (skins, wires): (Vec<usize>, Vec<usize>) = (0..list.len()).partition(|n| !list[*n].mesh.tri.is_empty());
        let (solid, glass): (Vec<usize>, Vec<usize>) = skins.into_iter().partition(|n| list[*n].solid(s.mode));
        let mut order: Vec<u32> = (0..list.len() as u32).collect();
        let faces = self.lots(solid.iter().copied().filter(|n| self.ways[*n].seen), false, &mut order);
        let mut lined = |l: &[usize]| [true, false].map(|hidden| self.lots(l.iter().copied().filter(|n| { let (i, w) = (list[*n], &self.ways[*n]); s.edges && w.seen && w.lines && i.show_edges && (!hidden || s.mode == Mode::Glass || i.hidden > 0.0) }), false, &mut order));
        let (solid_edges, wire_edges, glass_edges) = (lined(&solid), lined(&wires), lined(&glass));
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
        o.extend([(e.tan * e.w / e.high) as f32, e.tan as f32, s.lamps as f32, s.lines as f32]);
        o.extend(v4(e.x, 0.0));
        o.extend(v4(e.y, 0.0));
        o.extend(v4(e.cam.t - n * (e.cam.t.dot(n) - cut[3]), e.reach * 2.0));
        o.extend(v4(cu, 0.0));
        o.extend(v4(n.cross(cu), 0.0));
        g.queue.write_buffer(&self.frame, 0, bytemuck::cast_slice(&o));
        let free: Vec<[f32; 7]> = s.tris.iter().filter(|t| !t.top).chain(s.tris.iter().filter(|t| t.top)).flat_map(|t| t.v.iter().copied()).collect();
        let below = s.tris.iter().filter(|t| !t.top).map(|t| t.v.len() as u32).sum::<u32>();
        g.fill(&mut self.free, "free", BufferUsages::VERTEX, bytemuck::cast_slice(&free));

        self.prints.retain(|k, _| s.sheets.iter().any(|q| q.print.id == *k));
        for q in &s.sheets { if !self.prints.contains_key(&q.print.id) && let Some(v) = print(g, &q.print) { let b = pictures(g, &self.pic_l, &v, &self.one, &v); self.prints.insert(q.print.id, b); } }
        let corners: Vec<[f32; 6]> = s.sheets.iter().flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| { let (p, uv) = (f3(q.at[i]), [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]][i]); [p[0], p[1], p[2], uv[0], uv[1], q.alpha] })).collect();
        g.fill(&mut self.sheet_at, "sheets", BufferUsages::VERTEX, bytemuck::cast_slice(&corners));

        // the shadow stays the same while only the camera moves
        let of: Vec<(u64, [f32; 16], bool)> = throws.iter().map(|n| (list[*n].mesh.id, matrix(&list[*n].place), s.cut.is_some())).collect();
        let darker = floor && (s.cut.is_some() || of != self.shadow_of);
        let shade = if darker { self.lots(throws.iter().copied(), true, &mut order) } else { vec![] };
        g.fill(&mut self.order, "order", BufferUsages::VERTEX, bytemuck::cast_slice(&order));
        if darker {
            {
                let mut p = pass(enc, "shadow", &self.shadow[0], None, Some(Color::BLACK), Some((&self.shadow_depth, false)));
                p.set_bind_group(0, &self.frame_g, &[]);
                p.set_pipeline(self.p.get(Pipe::Low));
                let mut h = Held::default();
                for l in &shade { self.mesh(&mut p, &mut h, *l); }
            }
            for (to, pipe) in [(1, self.p.get(Pipe::SpreadX)), (0, self.p.get(Pipe::SpreadY))] {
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
            p.set_pipeline(self.p.get(Pipe::Deep));
            let mut h = Held::default();
            for l in &faces { self.mesh(&mut p, &mut h, *l); }
        }
        for (to, from, pipe) in [(&v.a, &v.dark, self.p.get(Pipe::Dark)), (&v.b, &v.blur_a, self.p.get(Pipe::BlurX)), (&v.a, &v.blur_b, self.p.get(Pipe::BlurY))] {
            let mut p = pass(enc, "dark corners", to, None, Some(Color::WHITE), None);
            p.set_bind_group(0, &self.frame_g, &[]);
            p.set_bind_group(2, from, &[]);
            if !g.plain() { p.set_pipeline(pipe); p.draw(0..3, 0..1); }
        }
        let mut p = pass(enc, "stage", &v.color, Some(&v.out), Some(Color::BLACK), Some((&v.depth, true)));
        p.set_bind_group(0, &self.frame_g, &[]);
        p.set_pipeline(self.p.get(Pipe::Back));
        p.draw(0..3, 0..1);
        if floor && up > 0.01 { p.set_bind_group(2, &self.shadow_g[0], &[]); p.set_pipeline(self.p.get(Pipe::Floor)); p.draw(0..4, 0..1); }
        p.set_bind_group(2, &v.mesh, &[]);
        p.set_pipeline(self.p.get(Pipe::Solid));
        let mut h = Held::default();
        for l in &faces { self.mesh(&mut p, &mut h, *l); }
        if let Some(c) = s.cut {
            p.set_stencil_reference(0);
            // only what the cut goes through shows its inside, and only there has the card to look
            let through = |i: &Item| { let b = i.bounds(); let (m, r) = (b.center().dot(c.n) - c.d, (b.size().x * c.n.x.abs() + b.size().y * c.n.y.abs() + b.size().z * c.n.z.abs()) / 2.0); m.abs() <= r + 1e-3 };
            for n in solid.iter().filter(|n| list[**n].cut && list[**n].cap && self.ways[**n].seen && through(list[**n])) {
                let [x, y, w, h_] = self.ways[*n].at;
                if w == 0 || h_ == 0 { continue; }
                p.set_scissor_rect(x, y, w, h_);
                p.set_pipeline(self.p.get(Pipe::Skin));
                self.mesh(&mut p, &mut h, self.alone(*n));
                p.set_pipeline(self.p.get(Pipe::Cap));
                p.draw(0..4, 0..1);
                p.set_pipeline(self.p.get(Pipe::Wipe));
                p.draw(0..3, 0..1);
            }
            p.set_scissor_rect(0, 0, size.w, size.h);
        }
        self.edges(&mut p, &solid_edges, &order);
        self.edges(&mut p, &wire_edges, &order);
        p.set_bind_group(2, &v.mesh, &[]);
        self.sheets(&mut p, s, false);
        if below > 0 && let Some(b) = &self.free { p.set_pipeline(self.p.get(Pipe::Free)); p.set_vertex_buffer(0, b.slice(..)); p.draw(0..below, 0..1); }
        let mut h = Held::default();
        for n in glass.iter().filter(|n| self.ways[**n].seen) {
            let i = list[*n];
            let through = i.mode == Mode::Glass || s.mode == Mode::Glass;
            p.set_pipeline(if through { self.p.get(Pipe::GlassBack) } else { self.p.get(Pipe::OnlyDepth) });
            self.mesh(&mut p, &mut h, self.alone(*n));
            p.set_pipeline(self.p.get(Pipe::GlassFront));
            self.mesh(&mut p, &mut h, self.alone(*n));
        }
        self.edges(&mut p, &glass_edges, &order);
        self.sheets(&mut p, s, true);
        if free.len() as u32 > below && let Some(b) = &self.free { p.set_pipeline(self.p.get(Pipe::FreeTop)); p.set_vertex_buffer(0, b.slice(..)); p.draw(below..free.len() as u32, 0..1); }
    }

    /// Those behind what stands before them, or those above all.
    fn sheets(&self, p: &mut RenderPass<'_>, s: &Scene, over: bool) {
        let Some(b) = &self.sheet_at else { return };
        for (n, q) in s.sheets.iter().enumerate().filter(|q| q.1.over == over) {
            let Some(pic) = self.prints.get(&q.print.id) else { continue };
            p.set_bind_group(2, pic, &[]);
            p.set_pipeline(if over { self.p.get(Pipe::SheetTop) } else { self.p.get(Pipe::Sheet) });
            p.set_vertex_buffer(0, b.slice(..));
            p.draw(n as u32 * 6..n as u32 * 6 + 6, 0..1);
        }
        if let Some(v) = &self.views { p.set_bind_group(2, &v.mesh, &[]); }
    }
    fn mesh(&self, p: &mut RenderPass<'_>, held: &mut Held, l: Lot) {
        let (Some(w), Some(o)) = (self.ways.get(l.one), &self.order) else { return };
        let Some(s) = w.kin.map_or(self.block.as_ref(), |k| self.solids.get(&k)).map(|s| s.at(l.level)) else { return };
        let (Some(v), Some(i)) = (self.corners.page_of(&s.v), self.triangles.page_of(&s.i)) else { return };
        if !std::mem::replace(&mut held.group, true) { p.set_bind_group(1, &self.group, &[]); }
        p.set_vertex_buffer(1, o.slice(l.from as u64 * 4..(l.from + l.n) as u64 * 4));
        let mut base = (s.v.at / CORNER) as i32;
        // how a thing bends is counted from its own first corner
        if w.bent { p.set_vertex_buffer(0, v.slice(s.v.at..s.v.at + s.v.len)); base = 0; held.v = None; }
        else if held.v != Some(s.v.page) { p.set_vertex_buffer(0, v.slice(..)); held.v = Some(s.v.page); }
        if held.i != Some((s.i.page, s.small)) { p.set_index_buffer(i.slice(..), if s.small { IndexFormat::Uint16 } else { IndexFormat::Uint32 }); held.i = Some((s.i.page, s.small)); }
        let from = (s.i.at / if s.small { 2 } else { 4 }) as u32;
        match &w.parts { None => p.draw_indexed(from..from + s.count, base, 0..l.n), Some(l) => for r in l { p.draw_indexed(from + r.start.min(s.count)..from + r.end.min(s.count), base, 0..1); } }
    }
    /// First those that shine through, then the others.
    fn edges(&self, p: &mut RenderPass<'_>, lots: &[Vec<Lot>; 2], order: &[u32]) {
        let Some(o) = &self.order else { return };
        p.set_bind_group(1, &self.group, &[]);
        for (lots, pipe) in lots.iter().zip([Pipe::Hidden, Pipe::Edge]) {
            if lots.is_empty() { continue; }
            p.set_pipeline(self.p.get(pipe));
            let mut page = None;
            for l in lots {
                let Some(m) = self.ways[l.one].kin.and_then(|k| self.solids.get(&k)).map(|s| s.at(l.level)) else { continue };
                let Some(e) = m.e.as_ref().filter(|_| m.edges > 0) else { continue };
                if let Some(one) = &self.one_g {
                    let Some(b) = self.lines.slice(e) else { continue };
                    // a piece of a line needs four places: its own two, and those before and after
                    for k in 0..4 { p.set_vertex_buffer(k, b.slice(k as u64 * PLACE..)); }
                    for n in l.from..l.from + l.n { p.set_bind_group(2, one, &[order[n as usize] * self.step]); p.draw(0..4, 0..m.edges); }
                    continue;
                }
                let Some(Some(g)) = self.lines_g.get(e.page) else { continue };
                if page.replace(e.page) != Some(e.page) { p.set_bind_group(2, g, &[]); }
                p.set_vertex_buffer(1, o.slice(l.from as u64 * 4..(l.from + l.n) as u64 * 4));
                p.draw(0..m.edges * 6, 0..l.n);
            }
        }
    }
}

/// What a pass has at hand, so that it is not handed over again for each of thousands of parts.
#[derive(Default)]
struct Held { v: Option<usize>, i: Option<(usize, bool)>, group: bool }

const FRAME: usize = 16 * 2 + 4 * 19;
/// So many times four numbers has an item.
const ITEM: usize = 14;
/// Bytes of a corner and of a place on a line.
const CORNER: u64 = 20;
const PLACE: u64 = 16;
/// Beside the number of a line: drawn strongly, only there to show where a round line goes on, no line at all.
const SHARP: u32 = 1 << 31;
const BEYOND: u32 = 1 << 30;
const NONE: u32 = BEYOND - 1;

/// All places of the lines in the order they lie on the card: where the line begins among all places, which place it is,
/// the number of the line, and whether it only shows where a round line goes on. `None` is a gap before the first and after the last.
fn along(l: &[EdgeLine]) -> impl Iterator<Item = Option<(usize, usize, usize, bool)>> + '_ {
    let mut first = 0;
    let all = l.iter().enumerate().flat_map(move |(n, e)| {
        let (k, at) = (e.pts.len(), first);
        first += k;
        // a round edge has a neighbour at both ends too
        let ring = k > 3 && e.pts[0].dist(e.pts[k - 1]) < 1e-6;
        let ends = [ring.then_some((at, k.wrapping_sub(2), n, true)), ring.then_some((at, 1, n, true))];
        ends[0].into_iter().chain((0..k).map(move |j| (at, j, n, false))).chain(ends[1])
    });
    std::iter::once(None).chain(all.map(Some)).chain(std::iter::once(None))
}

fn lines(l: &[EdgeLine]) -> Vec<[u32; 4]> {
    if l.is_empty() { return vec![]; }
    along(l).map(|p| match p {
        Some((_, k, n, beyond)) => { let [x, y, z] = f3(l[n].pts[k]).map(f32::to_bits); [x, y, z, n as u32 | if l[n].sharp { SHARP } else { 0 } | if beyond { BEYOND } else { 0 }] }
        None => [0, 0, 0, NONE],
    }).collect()
}

/// A direction in 4 bytes: the ball folded onto a square. `unpacked` in the shader opens it again.
fn packed(n: [f32; 3]) -> u32 {
    let s = n[0].abs() + n[1].abs() + n[2].abs();
    if s <= 0.0 || !s.is_finite() { return 0; }
    let (mut x, mut y) = (n[0] / s, n[1] / s);
    if n[2] < 0.0 { (x, y) = ((1.0 - y.abs()) * 1f32.copysign(x), (1.0 - x.abs()) * 1f32.copysign(y)); }
    let q = |v: f32| (v * 32767.0).round() as i16 as u16 as u32;
    q(x) | q(y) << 16
}

/// A block from 0 to 1, for things that have to do with the box around them.
fn block() -> Mesh {
    let (mut v, mut tri) = (vec![], vec![]);
    for (f, (n, a, b)) in [(-Vec3::X, Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Y, Vec3::Z), (-Vec3::Y, Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z, Vec3::X), (-Vec3::Z, Vec3::Y, Vec3::X), (Vec3::Z, Vec3::X, Vec3::Y)].into_iter().enumerate() {
        let i = v.len() as u32;
        v.extend([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(s, t)| corner(a * s + b * t + if f % 2 == 1 { n } else { Vec3::ZERO }, n, 0)));
        tri.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
    }
    Mesh::new(v, tri, 1, vec![])
}
/// Where [`block`] goes to stand for an item.
fn boxed(i: &Item) -> [f32; 16] {
    let (b, mut m) = (i.mesh.bounds, matrix(&i.place));
    let o = i.place.point(b.min);
    for (k, s) in [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z].into_iter().enumerate() { for c in &mut m[k * 4..k * 4 + 3] { *c *= s.max(1e-6) as f32; } }
    (m[12], m[13], m[14]) = (o.x as f32, o.y as f32, o.z as f32);
    m
}

/// How wide a box is in the picture, in points, and which part of the picture it is in. 0 if it is outside.
fn in_sight(m: &[f32; 16], b: Aabb3, size: Size) -> (f64, [u32; 4]) {
    let (mut lo, mut hi, mut out) = ([f64::MAX; 2], [f64::MIN; 2], [0; 4]);
    let mut near = false;
    for k in 0..8 {
        let p = [if k & 1 == 0 { b.min.x } else { b.max.x }, if k & 2 == 0 { b.min.y } else { b.max.y }, if k & 4 == 0 { b.min.z } else { b.max.z }];
        let c = |r: usize| m[r] as f64 * p[0] + m[4 + r] as f64 * p[1] + m[8 + r] as f64 * p[2] + m[12 + r] as f64;
        let (x, y, w) = (c(0), c(1), c(3));
        for (n, past) in [x < -w, x > w, y < -w, y > w].into_iter().enumerate() { if past { out[n] += 1; } }
        if w <= 1e-9 { near = true; continue; }
        for (j, v) in [x / w * size.w as f64 / 2.0, y / w * size.h as f64 / 2.0].into_iter().enumerate() { lo[j] = lo[j].min(v); hi[j] = hi[j].max(v); }
    }
    if out.contains(&8) { return (0.0, [0; 4]); }
    let wide = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    // from the middle of the picture upwards to from its upper left corner downwards
    let (w, h) = (size.w as f64, size.h as f64);
    let (x0, x1) = ((lo[0] + w / 2.0 - 2.0).clamp(0.0, w).floor(), (hi[0] + w / 2.0 + 2.0).clamp(0.0, w).ceil());
    let (y0, y1) = ((h / 2.0 - hi[1] - 2.0).clamp(0.0, h).floor(), (h / 2.0 - lo[1] + 2.0).clamp(0.0, h).ceil());
    if near { (f64::INFINITY, [0, 0, size.w, size.h]) } else { (wide, [x0, y0, x1 - x0, y1 - y0].map(|v| v as u32)) }
}

/// One item as the shader takes it. `at` says where its colours and its bending begin, 0 for none, `line` where its lines do.
fn item(i: &Item, s: &Scene, m: [f32; 16], cuts: usize, at: [u32; 4], line: u64) -> [[f32; 4]; ITEM] {
    let (c, look) = (i.surface, &s.look);
    let mode = if s.mode != Mode::Normal { s.mode } else { i.mode };
    let solid = i.solid(s.mode);
    let glass = if solid { 1.0 } else { (i.alpha * 1.6).min(1.0) };
    let ink = i.ink.unwrap_or(look.ink);
    let hidden = if s.mode == Mode::Glass { 0.28 } else { i.hidden };
    [
        [m[0], m[1], m[2], m[3]], [m[4], m[5], m[6], m[7]], [m[8], m[9], m[10], m[11]], [m[12], m[13], m[14], m[15]],
        [c.color[0], c.color[1], c.color[2], c.metal],
        [c.rough, i.alpha, 0.72, 0.0],
        i.tint,
        [mode as u32 as f32, if solid { 1.0 } else { 0.0 }, if s.cut.is_some() && i.cut { 1.0 } else { 0.0 }, 0.0],
        [i.width * s.scale as f32, 0.8, i.edge_alpha * glass, if i.skins.is_some() { i.faces.now.len() as f32 } else { 0.0 }],
        ink,
        [look.cap[0], look.cap[1], look.cap[2], hidden * i.edge_alpha * glass],
        [look.cap_line[0], look.cap_line[1], look.cap_line[2], (6.5 + (cuts % 3) as f32 * 1.5) * s.scale as f32 * if cuts % 2 == 1 { -1.0 } else { 1.0 }],
        [i.swell, line as f32, 1.0 / (i.top - i.low).max(1e-12), i.low],
        // (whole numbers up to 16 million stay exact)
        at.map(|v| v as f32),
    ]
}

/// Column by column, as the card takes it.
fn matrix(t: &Transform) -> [f32; 16] {
    let (x, y, z, t) = (t.vector(Vec3::X), t.vector(Vec3::Y), t.vector(Vec3::Z), t.point(Point3::ZERO));
    [x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, t.x, t.y, t.z, 1.0].map(|v| v as f32)
}

/// A picture on the card. None if it is larger than the card takes.
fn print(g: &Gpu, q: &Print) -> Option<TextureView> {
    let most = g.device.limits().max_texture_dimension_2d;
    let l: Vec<_> = q.levels.iter().skip_while(|l| l.0.max(l.1) > most).collect();
    let (w, h, _) = l.first()?;
    // every level has half the points of the one before, rounded down, as the card counts
    let n = l.iter().enumerate().take_while(|(i, l)| (l.0, l.1) == ((w >> i).max(1), (h >> i).max(1)) && l.2.len() == (l.0 * l.1 * 4) as usize).count();
    if n == 0 { return None; }
    let t = g.device.create_texture(&TextureDescriptor { label: Some("print"), size: Extent3d { width: *w, height: *h, depth_or_array_layers: 1 }, mip_level_count: n as u32, sample_count: 1, dimension: TextureDimension::D2, format: COLOR, usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
    for (i, (w, h, px)) in l.into_iter().take(n).enumerate() {
        g.queue.write_texture(TexelCopyTextureInfo { texture: &t, mip_level: i as u32, origin: Origin3d::ZERO, aspect: TextureAspect::All }, px, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(*h) }, Extent3d { width: *w, height: *h, depth_or_array_layers: 1 });
    }
    Some(t.create_view(&Default::default()))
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

impl Pipes { fn get(&self, p: Pipe) -> &RenderPipeline { self.made[p as usize].get_or_init(|| pipe(p, &self.d, &self.m, self.old, &self.layouts)) } }

fn pipe(p: Pipe, d: &Device, m: &ShaderModule, old: bool, layouts: &[PipelineLayout; 5]) -> RenderPipeline {
    let corner = vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Uint32];
    // the same places four times, each time one further
    let places = [vertex_attr_array![0 => Float32x3, 1 => Uint32], vertex_attr_array![2 => Float32x3, 3 => Uint32], vertex_attr_array![4 => Float32x3, 5 => Uint32], vertex_attr_array![6 => Float32x3, 7 => Uint32]];
    let loose = vertex_attr_array![0 => Float32x3, 1 => Float32x4];
    let sheet_at = vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    let sheet = [Some(VertexBufferLayout { array_stride: 24, step_mode: VertexStepMode::Vertex, attributes: &sheet_at })];
    let who = vertex_attr_array![3 => Uint32];
    let who = Some(VertexBufferLayout { array_stride: 4, step_mode: VertexStepMode::Instance, attributes: &who });
    let mesh = [Some(VertexBufferLayout { array_stride: CORNER, step_mode: VertexStepMode::Vertex, attributes: &corner }), who.clone()];
    let cap = [None, who.clone()];
    let edge_new = [None, who];
    let edge_old = [0, 1, 2, 3].map(|k| Some(VertexBufferLayout { array_stride: PLACE, step_mode: VertexStepMode::Instance, attributes: &places[k] }));
    let (edge_vs, edge) = if old { ("edge_old_vs", &edge_old[..]) } else { ("edge_vs", &edge_new[..]) };
    let free = [Some(VertexBufferLayout { array_stride: 28, step_mode: VertexStepMode::Vertex, attributes: &loose })];
    let over = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    let main = |write, compare| DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(compare), stencil: Default::default(), bias: Default::default() };
    let deep = Some(DepthStencilState { format: DEEP, depth_write_enabled: Some(true), depth_compare: Some(CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() });
    let face = |compare, op| StencilFaceState { compare, fail_op: op, depth_fail_op: op, pass_op: op };
    let stencil = |c, op, write, depth| DepthStencilState { stencil: StencilState { front: face(c, op), back: face(c, op), read_mask: 255, write_mask: 255 }, ..main(write, depth) };
    let make = |label: &str, vs: &str, fs: Option<&str>, buffers: &[Option<VertexBufferLayout<'_>>], topology, cull: Option<Face>, format: Option<TextureFormat>, blend: Option<BlendState>, mask, depth: Option<DepthStencilState>, samples| {
        let layout = &layouts[match label { "back" | "wipe" | "free" | "free top" => 0, "low" | "deep" | "skin" | "cap" => 1, "edge" | "hidden" => 4, "solid" | "glass back" | "glass front" | "only depth" => 3, _ => 2 }];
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
    match p {
        Pipe::Deep => make("deep", "mesh_vs", Some("deep_fs"), &mesh, List, None, Some(COLOR), None, all, deep.clone(), 1),
        Pipe::Dark => full("dark", "dark_fs", r8), Pipe::BlurX => full("blur x", "blur_x", r8), Pipe::BlurY => full("blur y", "blur_y", r8),
        Pipe::Low => make("low", "low_vs", Some("low_fs"), &mesh, List, None, Some(COLOR), None, all, deep, 1),
        Pipe::SpreadX => full("spread x", "spread_x", COLOR), Pipe::SpreadY => full("spread y", "spread_y", COLOR),
        Pipe::Back => make("back", "full_vs", Some("back_fs"), &[], List, None, Some(COLOR), None, all, Some(main(false, Always)), 4),
        Pipe::Floor => make("floor", "floor_vs", Some("floor_fs"), &[], Strip, None, Some(COLOR), over, all, Some(main(false, Always)), 4),
        Pipe::Solid => make("solid", "mesh_vs", Some("mesh_fs"), &mesh, List, None, Some(COLOR), None, all, Some(lifted), 4),
        Pipe::Skin => make("skin", "mesh_vs", Some("skin_fs"), &mesh, List, None, Some(COLOR), None, none, Some(stencil(Always, StencilOperation::Invert, false, Always)), 4),
        Pipe::Cap => make("cap", "cap_vs", Some("cap_fs"), &cap, Strip, None, Some(COLOR), None, all, Some(stencil(NotEqual, StencilOperation::Keep, true, LessEqual)), 4),
        Pipe::Wipe => make("wipe", "full_vs", Some("wipe_fs"), &[], List, None, Some(COLOR), None, none, Some(stencil(Always, StencilOperation::Zero, false, Always)), 4),
        Pipe::Edge => make("edge", edge_vs, Some("edge_fs"), edge, if old { Strip } else { List }, None, Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        Pipe::Hidden => make("hidden", edge_vs, Some("hidden_fs"), edge, if old { Strip } else { List }, None, Some(COLOR), over, all, Some(main(false, Greater)), 4),
        Pipe::GlassBack => make("glass back", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Front), Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        Pipe::GlassFront => make("glass front", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Back), Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        Pipe::OnlyDepth => make("only depth", "mesh_vs", Some("mesh_fs"), &mesh, List, Some(Face::Back), Some(COLOR), over, none, Some(main(true, LessEqual)), 4),
        Pipe::Sheet => make("sheet", "sheet_vs", Some("sheet_fs"), &sheet, List, None, Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        Pipe::SheetTop => make("sheet top", "sheet_vs", Some("sheet_fs"), &sheet, List, None, Some(COLOR), over, all, Some(main(false, Always)), 4),
        Pipe::Free => make("free", "free_vs", Some("free_fs"), &free, List, None, Some(COLOR), over, all, Some(main(false, LessEqual)), 4),
        Pipe::FreeTop => make("free top", "free_vs", Some("free_fs"), &free, List, None, Some(COLOR), over, all, Some(main(false, Always)), 4),
    }
}
