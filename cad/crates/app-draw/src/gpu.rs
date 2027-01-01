//! The graphics card: finding it, and small helpers around it.
use crate::Size;
use std::cell::Cell;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll, Waker};

/// Which card to take on a computer with two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power { /** The faster one. */ #[default] Fast, /** The one that uses less power. */ Thrifty }

#[derive(Clone, Debug)]
pub struct Card { pub name: String, pub kind: String, pub driver: String }

/// What went wrong on the card without anybody waiting for it.
#[derive(Default)]
struct Trouble { full: AtomicBool, lost: AtomicBool }

pub struct Gpu {
    pub device: wgpu::Device, pub queue: wgpu::Queue, pub adapter: wgpu::Adapter, pub card: Card,
    trouble: Arc<Trouble>,
    /// Bytes on their way to the card since the last wait.
    sent: Cell<u64>,
    /// For trying what happens on a small card: no more than this many bytes for shapes.
    most: u64, held: AtomicU64,
    bare: bool,
}

/// Waits for something that is ready at once or after the card's own thread has worked.
fn wait<T>(f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop { if let Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } std::thread::yield_now(); }
}

/// WGPU_BACKEND asks for another way to the card, where the usual one does not work.
fn backends() -> wgpu::Backends { wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY) }

/// A way to the graphics cards, with the window they are to draw in.
pub type Way = (wgpu::Instance, Option<wgpu::Surface<'static>>);
/// A window that can be drawn in.
pub trait Shows: wgpu::WindowHandle + wgpu::wgt::WgpuHasDisplayHandle + Clone + 'static {}
impl<W: wgpu::WindowHandle + wgpu::wgt::WgpuHasDisplayHandle + Clone + 'static> Shows for W {}
type Found = (wgpu::Instance, Option<wgpu::Surface<'static>>, Gpu);

fn find(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>, power: Power) -> Result<wgpu::Adapter, String> {
    let pref = if power == Power::Fast { wgpu::PowerPreference::HighPerformance } else { wgpu::PowerPreference::LowPower };
    let ask = |fallback| wait(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: pref, compatible_surface: surface, force_fallback_adapter: fallback, ..Default::default() }));
    ask(false).or_else(|_| ask(true)).map_err(|e| format!("no graphics card can be used: {e}"))
}

impl Gpu {
    /// A card for a program without a window.
    pub fn alone(power: Power) -> Result<Self, String> {
        let way = |b| { let d = wgpu::InstanceDescriptor { backends: b, ..wgpu::InstanceDescriptor::new_without_display_handle() }; Ok((wgpu::Instance::new(d), None)) };
        Self::first(way(backends()), power, way).map(|w| w.2)
    }

    /// The usual way to the cards from this window. Windows and macOS only let the thread of the window make it.
    pub fn way<W: Shows>(window: &W) -> Result<Way, String> { Self::way_by(window, backends()) }
    fn way_by<W: Shows>(window: &W, b: wgpu::Backends) -> Result<Way, String> {
        let i = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: b, ..wgpu::InstanceDescriptor::new_with_display_handle(Box::new(window.clone())) });
        let s = i.create_surface(window.clone()).map_err(|e| format!("nothing can be drawn in the window: {e}"))?;
        Ok((i, Some(s)))
    }
    /// A card for this window, from what [`Gpu::way`] gave, and the way that led to it. Any thread can do this.
    pub fn for_window<W: Shows>(usual: Result<Way, String>, window: &W, power: Power) -> Result<(wgpu::Instance, wgpu::Surface<'static>, Self), String> {
        let (i, s, g) = Self::first(usual, power, |b| Self::way_by(window, b))?;
        Ok((i, s.ok_or("the window is gone")?, g))
    }

    /// The usual way first. Cards from before about 2012 only know OpenGL: there Vulkan finds no card at all, or lets the processor draw,
    /// which is far slower. OpenGL is only looked at then, as that takes time and could wake a sleeping card.
    fn first(usual: Result<Way, String>, power: Power, other: impl Fn(wgpu::Backends) -> Result<Way, String>) -> Result<Found, String> {
        let look = |way: Result<Way, String>| { let (i, s) = way?; let a = find(&i, s.as_ref(), power)?; let real = a.get_info().device_type != wgpu::DeviceType::Cpu; Ok::<_, String>((i, s, a, real)) };
        let usual = look(usual);
        // Windows always has DirectX, and lets no other thread make a way to the window
        if cfg!(target_os = "linux") && wgpu::Backends::from_env().is_none() && !matches!(&usual, Ok(u) if u.3) && let Ok((i, s, a, real)) = look(other(wgpu::Backends::GL)) && (real || usual.is_err()) {
            match Self::of(a) { Ok(g) => return Ok((i, s, g)), Err(e) if usual.is_err() => return Err(e), Err(_) => {} }
        }
        let (i, s, a, _) = usual?;
        Ok((i, s, Self::of(a)?))
    }

    /// `surface` is the window it has to be able to draw to.
    pub fn new(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>, power: Power) -> Result<Self, String> {
        Self::of(find(instance, surface, power)?)
    }
    fn of(adapter: wgpu::Adapter) -> Result<Self, String> {
        let info = adapter.get_info();
        // never more than the card has: one with OpenGL 3.3 has no compute shaders, and needs none here
        let have = adapter.limits();
        let desc = wgpu::DeviceDescriptor { label: Some("app"), required_limits: wgpu::Limits { max_buffer_size: have.max_buffer_size, ..wgpu::Limits::default().using_resolution(have.clone()) }.or_worse_values_from(&have), memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default() };
        let (device, queue) = wait(adapter.request_device(&desc)).map_err(|e| format!("{}: {e}", info.name))?;
        let card = Card { name: info.name, kind: format!("{:?}", info.device_type), driver: format!("{} {}", info.driver, info.driver_info) };
        let trouble = Arc::new(Trouble::default());
        let t = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| match e {
            wgpu::Error::OutOfMemory { .. } => t.full.store(true, Ordering::SeqCst),
            // what could not be made cannot be used either: that is no news
            _ if t.full.load(Ordering::SeqCst) || t.lost.load(Ordering::SeqCst) => {}
            e => panic!("wgpu error: {e}"),
        }));
        let t = trouble.clone();
        device.set_device_lost_callback(move |why, _| if why != wgpu::DeviceLostReason::Destroyed { t.lost.store(true, Ordering::SeqCst) });
        let most = std::env::var("CAD_CARD_MB").ok().and_then(|v| v.parse::<u64>().ok()).map_or(u64::MAX, |m| m << 20);
        let bare = device.limits().max_storage_buffers_per_shader_stage < 2 || !adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE);
        Ok(Self { device, queue, adapter, card, trouble, sent: Cell::new(0), most, held: AtomicU64::new(0), bare })
    }

    /// No room was left on the card since the last question.
    pub fn was_full(&self) -> bool { self.trouble.full.swap(false, Ordering::SeqCst) }
    /// The card is gone: its driver was renewed or gave up. Everything has to be made anew on another [`Gpu`].
    pub fn lost(&self) -> bool { self.trouble.lost.load(Ordering::SeqCst) }
    /// Tries a smaller card: no more than this many bytes for shapes.
    pub fn at_most(mut self, bytes: u64) -> Self { self.most = bytes; self }
    /// How much the shapes hold now.
    pub(crate) fn holding(&self, bytes: u64) { self.held.store(bytes, Ordering::Relaxed); }

    /// `None` if there is no room for it.
    pub fn buffer(&self, d: &wgpu::BufferDescriptor<'_>) -> Option<wgpu::Buffer> {
        if self.held.load(Ordering::Relaxed).saturating_add(d.size) > self.most { return None; }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let b = self.device.create_buffer(d);
        wait(scope.pop()).is_none().then_some(b)
    }

    /// Brings bytes to the card, not too many at once: they need room twice until they have arrived. False if there was none.
    pub fn send(&self, b: &wgpu::Buffer, at: u64, data: &[u8]) -> bool {
        const ONCE: usize = 16 << 20;
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        for (k, part) in data.chunks(ONCE).enumerate() {
            // (an odd number of triangles with small numbers does not fill the last four bytes)
            let whole = part.len() / 4 * 4;
            if whole > 0 { self.queue.write_buffer(b, at + (k * ONCE) as u64, &part[..whole]); }
            if whole < part.len() { let mut end = [0; 4]; end[..part.len() - whole].copy_from_slice(&part[whole..]); self.queue.write_buffer(b, at + (k * ONCE + whole) as u64, &end); }
            self.sent.set(self.sent.get() + part.len() as u64);
            if self.sent.get() >= 4 * ONCE as u64 { self.sent.set(0); self.queue.submit([]); let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }); }
        }
        wait(scope.pop()).is_none()
    }

    /// OpenGL cannot read how far away things are, so corners stay as light as everything else.
    pub fn plain(&self) -> bool { self.adapter.get_info().backend == wgpu::Backend::Gl }

    /// The shaders of this card cannot read long lists from buffers, as with OpenGL 3.3 or 4.1. They are pictures there, see `list.rs`.
    pub fn bare(&self) -> bool { self.bare }
    /// Tries that on a card that could.
    pub fn as_bare(mut self) -> Self { self.bare = true; self }

    pub fn texture(&self, label: &str, s: Size, samples: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: s.w.max(1), height: s.h.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[], texture_binding_view_dimension: None })
    }

    /// A buffer that grows when needed. True if it is a new one.
    pub fn fill(&self, b: &mut Option<wgpu::Buffer>, label: &str, usage: wgpu::BufferUsages, data: &[u8]) -> bool {
        let need = (data.len() as u64).max(16).next_multiple_of(16);
        let fresh = b.as_ref().is_none_or(|b| b.size() < need);
        if fresh { *b = None; *b = Some(self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: need.next_power_of_two(), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })); }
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
        let mut out = Vec::with_capacity((s.w * s.h * 4) as usize);
        for r in data.chunks_exact(row as usize) { out.extend_from_slice(&r[..(s.w * 4) as usize]); }
        Ok(out)
    }
}
