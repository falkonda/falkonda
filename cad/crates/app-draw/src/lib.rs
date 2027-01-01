//! Draws with the graphics card: the 3D stage into a picture of its own, then everything flat above it in one call.
mod gpu;
mod list;
mod quads;
mod room;
mod stage;

pub use gpu::{Card, Gpu, Power};
use app_stage::Scene;
use app_ui::scene::{Atlas, Quad};

/// Where the 3D picture goes and how large it is, in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size { pub w: u32, pub h: u32 }

/// What shows through the hole that the flat things leave for the stage.
#[derive(Clone, Copy)]
pub enum Behind<'a> { Nothing, /** The 3D picture and its size. It is only made again when the last one says so. */ Scene(&'a Scene, Size, bool), /** A picture that is ready, as large as the hole. */ Ready(&'a wgpu::TextureView) }
impl<'a> Behind<'a> { pub fn of(s: Option<(&'a Scene, Size, bool)>) -> Self { s.map_or(Self::Nothing, |(s, size, changed)| Self::Scene(s, size, changed)) } }

pub struct Draw { pub gpu: Gpu, quads: quads::Quads, stage: stage::Stage, format: wgpu::TextureFormat }

impl Draw {
    pub fn new(gpu: Gpu, format: wgpu::TextureFormat) -> Self {
        let stage = stage::Stage::new(&gpu);
        let quads = quads::Quads::new(&gpu, format);
        Self { gpu, quads, stage, format }
    }

    /// Makes ready one more thing that the first 3D picture would have to wait for. False if there is nothing left.
    pub fn warm(&self) -> bool { self.stage.warm() }

    /// Milliseconds are for the program's own measuring.
    pub fn frame(&mut self, target: &wgpu::TextureView, size: Size, quads: &[Quad], atlas: &mut Atlas, behind: Behind<'_>) {
        let mut enc = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if let Behind::Scene(s, size, changed) = behind && size.w > 0 && size.h > 0 {
            let fresh = self.stage.resize(&self.gpu, size);
            if changed || fresh { self.stage.draw(&self.gpu, &mut enc, s); }
        }
        self.quads.draw(&self.gpu, &mut enc, target, size, quads, atlas, if let Behind::Ready(v) = behind { Some(v) } else { self.stage.picture() });
        self.gpu.queue.submit([enc.finish()]);
    }

    /// The same into a picture in memory: 4 bytes per pixel, red first.
    pub fn picture(&mut self, size: Size, quads: &[Quad], atlas: &mut Atlas, behind: Behind<'_>) -> Result<Vec<u8>, ecad_say::Said> {
        let t = self.gpu.texture("picture", size, 1, self.format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        self.frame(&t.create_view(&Default::default()), size, quads, atlas, behind);
        let mut px = self.gpu.read(&t, size)?;
        // most windows keep blue first, a picture has red first
        if matches!(self.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb) { for p in px.chunks_exact_mut(4) { p.swap(0, 2); } }
        Ok(px)
    }

    /// Only these shapes are still needed: the first numbers of `Mesh::kin`.
    pub fn forget(&mut self, keep: &std::collections::HashSet<u64>) { self.stage.forget(keep); }
    /// How many things the last picture shows simpler than they are, because the card is full.
    pub fn short(&self) -> usize { self.stage.short() }
    /// Bytes that shapes take on the card.
    pub fn held(&self) -> u64 { self.stage.held() }
}
