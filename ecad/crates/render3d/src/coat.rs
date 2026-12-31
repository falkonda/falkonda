//! Numbers in colours on the board and its parts, such as how warm they are, in place of their own looks.

use crate::{Renderer, linear};

/// A picture that lies on one side of a board.
pub struct Coat<'a> {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and opacity as on a screen, row by row.
    pub dots: &'a [u8],
}

/// The pictures of both sides of a board, on the graphics card.
pub(crate) struct Laid {
    pub binds: [wgpu::BindGroup; 2],
    /// From the place on the board to that in the picture: where it starts, and one through its size.
    pub place: [f32; 4],
}

pub(crate) fn lay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    coat: &Coat,
) -> wgpu::BindGroup {
    let size = wgpu::Extent3d { width: coat.width, height: coat.height, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("coat"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let rows = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * coat.width),
        rows_per_image: None,
    };
    queue.write_texture(texture.as_image_copy(), coat.dots, rows, size);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("coat"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let view = texture.create_view(&Default::default());
    let entries = [
        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
    ];
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("coat"),
        layout,
        entries: &entries,
    })
}

impl Renderer {
    /// Lays pictures on the front and the back of boards, each of `members` with the corners of the pictures in
    /// its own millimetres: that of the first dot, and the opposite one. All others show their own look, and
    /// all of them without pictures.
    pub fn coat(&mut self, coats: Option<[Coat; 2]>, members: &[(usize, [[f32; 2]; 2])]) {
        if coats.is_none() && self.members.iter().all(|m| m.coat.is_none()) {
            return;
        }
        let laid = coats.map(|c| c.map(|c| lay(&self.device, &self.queue, &self.layouts.coat, &c)));
        for (i, m) in self.members.iter_mut().enumerate() {
            let own = members.iter().find(|m| m.0 == i);
            m.coat = laid.as_ref().zip(own).map(|(binds, (_, [[x, y], [far_x, far_y]]))| Laid {
                binds: binds.clone(),
                place: [*x, *y, 1.0 / (far_x - x), 1.0 / (far_y - y)],
            });
        }
        self.round = 0;
    }

    /// Gives the parts of one of the boards colours of a screen, by footprint. The last number tells how
    /// much of their own look they hide. `None` shows all as they are.
    pub fn tint(&mut self, member: usize, tints: Option<Vec<[f32; 4]>>) {
        let tints = tints.map(|t| t.into_iter().map(linear).collect());
        if self.members[member].tints != tints {
            self.members[member].tints = tints;
            self.round = 0;
        }
    }
}
