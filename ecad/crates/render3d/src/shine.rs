//! What shines on a board that runs: lamps, which light up what is around them, and displays with their pictures.

use crate::coat::Coat;
use crate::{Renderer, linear};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::mem::size_of;

/// So many lamps light up their surroundings. All others only shine themselves.
pub(crate) const LAMPS: usize = 32;
/// How far above a lamp its light seems to come from, so that it also falls on the flat board, in millimetres.
const LIFT: f32 = 2.5;
/// Pictures lie so far above what they are on.
const GAP: f32 = 0.04;
/// The light that seems to be around a lamp is so many times wider than the lamp.
const HALO: f32 = 5.0;
/// Dots of the picture of a lamp.
const DOTS: usize = 64;

/// A lamp that is lit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lamp {
    /// The middle of the surface that shines, and where that looks: 1 for up and -1 for down.
    pub at: [f32; 3],
    pub up: f32,
    /// Half the width of that surface.
    pub radius: f32,
    /// As on a screen.
    pub color: [f32; 3],
    /// Up to 1.
    pub bright: f32,
}

/// The picture of a display. All of it hides what is below.
pub struct Glass<'a> {
    /// Upper left, upper right, lower left and lower right.
    pub corners: [[f32; 3]; 4],
    pub picture: Coat<'a>,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct GpuLamp {
    /// The last number tells whether there is one.
    at: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Corner {
    pub at: [f32; 3],
    pub on: [f32; 2],
    pub color: [f32; 4],
    /// Half the width of the light around a lamp, whose corners all lie in its middle. 0 for all else.
    pub halo: f32,
}

/// Pictures that are drawn together: their corners, and what is on them.
pub(crate) struct Shining {
    pub corners: wgpu::Buffer,
    /// How many of the corners each picture has, one after the other.
    pub sheets: Vec<(u32, wgpu::BindGroup)>,
}

/// White, so clear at each distance from the middle.
fn disc(clear: impl Fn(f32) -> [f32; 2]) -> Vec<u8> {
    let dot = |i: usize| {
        let place = |v: usize| (v as f32 + 0.5) / DOTS as f32 * 2.0 - 1.0;
        let [light, hides] = clear(place(i % DOTS).hypot(place(i / DOTS)));
        [light, light, light, hides].map(|v| (v * 255.0) as u8)
    };
    (0..DOTS * DOTS).flat_map(dot).collect()
}

fn square(corners: [[f32; 3]; 4], color: [f32; 4]) -> [Corner; 6] {
    let on = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    [0, 1, 2, 2, 1, 3].map(|i| Corner { at: corners[i], on: on[i], color, halo: 0.0 })
}

impl Renderer {
    /// Lights up lamps and displays of one of the boards, in its own coordinates. Without any it is dark.
    pub fn shine(&mut self, member: usize, lamps: &[Lamp], glasses: &[Glass]) {
        let mut near = lamps.to_vec();
        near.sort_by(|a, b| b.bright.total_cmp(&a.bright));
        let mut lit = [GpuLamp::zeroed(); LAMPS];
        for (to, l) in lit.iter_mut().zip(&near) {
            let [r, g, b, _] = linear([l.color[0], l.color[1], l.color[2], 1.0]);
            // Light grows with the surface, and an eye sees dark lamps brighter than they are.
            let power = 24.0 * l.radius * l.radius * l.bright * l.bright;
            *to = GpuLamp {
                at: [l.at[0], l.at[1], l.at[2] + l.up * LIFT, 1.0],
                color: [r * power, g * power, b * power, l.up],
            };
        }
        let mut corners: Vec<Corner> = Vec::new();
        for l in lamps {
            // Nearly white where it is brightest, as a camera sees it.
            let white = 0.45 * l.bright;
            let [r, g, b] = l.color.map(|c| (c + (1.0 - c) * white) * l.bright);
            let z = l.at[2] + l.up * GAP;
            let corner = |x: f32, y: f32| [l.at[0] + x * l.radius, l.at[1] + y * l.radius, z];
            let own = [corner(-1.0, 1.0), corner(1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0)];
            corners.extend(square(own, [r, g, b, l.bright]));
        }
        for l in lamps {
            let [r, g, b] = l.color.map(|c| c * l.bright);
            let around = square([l.at; 4], [r, g, b, 0.0]);
            corners.extend(around.map(|c| Corner { halo: HALO * l.radius, ..c }));
        }
        let mut sheets = Vec::new();
        if !lamps.is_empty() {
            let surface = |far: f32| [((1.0 - far) / 0.12).clamp(0.0, 1.0); 2];
            // Light is added and hides nothing.
            let around = |far: f32| [0.55 * (1.0 - far).clamp(0.0, 1.0).powf(2.6), 0.0];
            for dots in [disc(surface), disc(around)] {
                let coat = Coat { width: DOTS as u32, height: DOTS as u32, dots: &dots };
                sheets.push((6 * lamps.len() as u32, crate::coat::lay(&self.device, &self.queue, &self.layouts.coat, &coat)));
            }
        }
        for g in glasses {
            let [a, b, c, _] = g.corners.map(Vec3::from_array);
            let up = (c - a).cross(b - a).normalize_or_zero() * GAP;
            corners.extend(square(g.corners.map(|p| (Vec3::from_array(p) + up).to_array()), [1.0; 4]));
            sheets.push((6, crate::coat::lay(&self.device, &self.queue, &self.layouts.coat, &g.picture)));
        }
        let was_dark = self.members[member].shining.is_none();
        self.members[member].lamps = lit;
        self.members[member].shining = (!sheets.is_empty()).then(|| Shining {
            corners: self.vertex_buffer(bytemuck::cast_slice(&corners), wgpu::BufferUsages::VERTEX),
            sheets,
        });
        if !(was_dark && self.members[member].shining.is_none()) {
            self.round = 0;
        }
    }

    pub(crate) fn put_shining(&self, p: &mut wgpu::RenderPass, own: usize) {
        for m in &self.members {
            let Some(s) = &m.shining else { continue };
            p.set_pipeline(&self.pipes.shine);
            p.set_bind_group(0, &m.scenes[own], &[]);
            p.set_vertex_buffer(0, s.corners.slice(..));
            let mut from = 0;
            for (count, picture) in &s.sheets {
                p.set_bind_group(1, picture, &[]);
                p.draw(from..from + count, 0..1);
                from += count;
            }
        }
    }
}

pub(crate) const CORNER: u64 = size_of::<Corner>() as u64;
