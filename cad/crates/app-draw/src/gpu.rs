//! The graphics card: finding it, and small helpers around it.
use crate::Size;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Which card to take on a computer with two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power { /** The faster one. */ #[default] Fast, /** The one that uses less power. */ Thrifty }

#[derive(Clone, Debug)]
pub struct Card { pub name: String, pub kind: String, pub driver: String }

pub struct Gpu { pub device: wgpu::Device, pub queue: wgpu::Queue, pub adapter: wgpu::Adapter, pub card: Card }

/// Waits for something that is ready at once or after the card's own thread has worked.
fn wait<T>(f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop { if let Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } std::thread::yield_now(); }
}

/// WGPU_BACKEND asks for another way to the card, where the usual one does not work.
fn backends() -> wgpu::Backends { wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY) }

impl Gpu {
    pub fn instance() -> wgpu::Instance {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        d.backends = backends();
        wgpu::Instance::new(d)
    }

    /// The same for a program with a window; the handle leads to its screen.
    pub fn instance_for(screen: Box<dyn wgpu::wgt::WgpuHasDisplayHandle>) -> wgpu::Instance {
        let mut d = wgpu::InstanceDescriptor::new_with_display_handle(screen);
        d.backends = backends();
        wgpu::Instance::new(d)
    }

    /// `surface` is the window it has to be able to draw to.
    pub fn new(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>, power: Power) -> Result<Self, String> {
        let pref = if power == Power::Fast { wgpu::PowerPreference::HighPerformance } else { wgpu::PowerPreference::LowPower };
        let ask = |fallback| wait(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: pref, compatible_surface: surface, force_fallback_adapter: fallback, ..Default::default() }));
        let adapter = ask(false).or_else(|_| ask(true)).map_err(|e| format!("no graphics card can be used: {e}"))?;
        let info = adapter.get_info();
        let desc = wgpu::DeviceDescriptor { label: Some("app"), required_limits: wgpu::Limits { max_buffer_size: adapter.limits().max_buffer_size, ..wgpu::Limits::default().using_resolution(adapter.limits()) }, memory_hints: wgpu::MemoryHints::Performance, ..Default::default() };
        let (device, queue) = wait(adapter.request_device(&desc)).map_err(|e| format!("{}: {e}", info.name))?;
        let card = Card { name: info.name, kind: format!("{:?}", info.device_type), driver: format!("{} {}", info.driver, info.driver_info) };
        Ok(Self { device, queue, adapter, card })
    }

    /// OpenGL cannot read how far away things are, so corners stay as light as everything else.
    pub fn plain(&self) -> bool { self.adapter.get_info().backend == wgpu::Backend::Gl }

    pub fn texture(&self, label: &str, s: Size, samples: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: s.w.max(1), height: s.h.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[], texture_binding_view_dimension: None })
    }

    /// A buffer that grows when needed. True if it is a new one.
    pub fn fill(&self, b: &mut Option<wgpu::Buffer>, label: &str, usage: wgpu::BufferUsages, data: &[u8]) -> bool {
        let need = (data.len() as u64).max(16).next_multiple_of(16);
        let fresh = b.as_ref().is_none_or(|b| b.size() < need);
        if fresh { *b = Some(self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: need.next_power_of_two(), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })); }
        if let Some(b) = b && !data.is_empty() { self.queue.write_buffer(b, 0, data); }
        fresh
    }

    pub(crate) fn read(&self, t: &wgpu::Texture, s: Size) -> Result<Vec<u8>, String> {
        let row = (s.w * 4).next_multiple_of(256);
        let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("read"), size: (row * s.h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, wgpu::Extent3d { width: s.w, height: s.h, depth_or_array_layers: 1 });
        self.queue.submit([enc.finish()]);
        b.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).map_err(|e| e.to_string())?;
        let data = b.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        Ok(data.chunks_exact(row as usize).flat_map(|r| r[..(s.w * 4) as usize].iter().copied()).collect())
    }
}
