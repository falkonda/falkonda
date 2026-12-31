//! Lamps that shine and displays that show something, on the board in 3D.

use super::glass::up_of;
use super::glows;
use crate::app::App;
use crate::document::Document;
use ecad_bench::Screen;
use ecad_board::Layer;
use ecad_render3d::{Coat, Glass, Lamp, Renderer};
use ecad_space::{Part, Shelf};
use std::collections::HashMap;

/// How much of a part its display covers if its model does not tell, and how much of a lamp shines.
const COVERS: f32 = 0.84;
const WINDOW: f32 = 0.7;
/// Glass without light, and what is as dark as glass.
const GLASS: [u8; 3] = [5, 5, 6];
const DARK: f32 = 0.35;
/// A surface that has less of its part than that is no display.
const LARGE: f32 = 0.25;

/// A flat surface that looks away from the board, in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Face {
    min: [f32; 2],
    max: [f32; 2],
    z: f32,
}

impl Face {
    const NONE: Face = Face { min: [f32::MAX; 2], max: [f32::MIN; 2], z: f32::MIN };

    fn take(&mut self, p: [f32; 3], up: f32) {
        for i in 0..2 {
            self.min[i] = self.min[i].min(p[i]);
            self.max[i] = self.max[i].max(p[i]);
        }
        self.z = if self.z == f32::MIN { p[2] } else { up * (up * self.z).max(up * p[2]) };
    }

    fn size(&self) -> [f32; 2] {
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }

    fn area(&self) -> f32 {
        let [w, h] = self.size();
        w.max(0.0) * h.max(0.0)
    }
}

/// What the models of a part have at their top: all of it, and the glass of a display if there is one.
fn faces_of<'a>(parts: impl Iterator<Item = &'a Part>, shelf: &Shelf, up: f32) -> Option<[Face; 2]> {
    let mut all = Face::NONE;
    // By colour and height.
    let mut flat: HashMap<([u8; 3], i32), (Face, f32)> = HashMap::new();
    for part in parts {
        let Some(solid) = part.source.as_ref().and_then(|s| shelf.get(s)).flatten() else {
            for i in 0..8 {
                let pick = |bit: usize| if i >> bit & 1 == 0 { part.room.min[bit] } else { part.room.max[bit] };
                all.take(part.room.place.point([pick(0), pick(1), pick(2)]), up);
            }
            continue;
        };
        for piece in &solid.pieces {
            let points: Vec<[f32; 3]> = piece.points.iter().map(|p| part.place.point(*p)).collect();
            points.iter().for_each(|p| all.take(*p, up));
            let color = piece.material.color.map(|c| (c * 255.0) as u8);
            for t in &piece.triangles {
                let [a, b, c] = t.map(|i| points[i as usize]);
                let side = |p: [f32; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
                let (u, v) = (side(b), side(c));
                let across = (u[0] * v[1] - u[1] * v[0]).abs();
                if (a[2] - b[2]).abs().max((a[2] - c[2]).abs()) > 0.02 || across < 1e-6 {
                    continue;
                }
                let own = flat.entry((color, (a[2] * 20.0).round() as i32)).or_insert((Face::NONE, 0.0));
                [a, b, c].into_iter().for_each(|p| own.0.take(p, up));
                own.1 += across / 2.0;
            }
        }
    }
    if all.z == f32::MIN {
        return None;
    }
    // The highest one that is large and dark.
    let is_dark = |c: [u8; 3]| c.iter().map(|v| f32::from(*v) / 765.0).sum::<f32>() < DARK;
    let glass = flat
        .into_iter()
        .filter(|((color, _), (face, area))| is_dark(*color) && *area > LARGE * all.area() && *area > 0.5 * face.area())
        .map(|(_, (face, _))| face)
        .max_by(|a, b| (up * a.z).total_cmp(&(up * b.z)));
    let [w, h] = all.size().map(|v| v * (1.0 - COVERS) / 2.0);
    let inner = Face { min: [all.min[0] + w, all.min[1] + h], max: [all.max[0] - w, all.max[1] - h], ..all };
    Some([all, glass.unwrap_or(inner)])
}

/// What shines on the board in 3D now.
#[derive(Clone, PartialEq, Default)]
pub(crate) struct Shining {
    lamps: Vec<Lamp>,
    /// Upright pictures and their corners.
    glasses: Vec<([[f32; 3]; 4], Screen)>,
}

impl Shining {
    pub fn put(&self, renderer: &mut Renderer) {
        let dots: Vec<Vec<u8>> = self
            .glasses
            .iter()
            .map(|(_, s)| {
                let dot = |d: &[u8; 3]| [d[0].max(GLASS[0]), d[1].max(GLASS[1]), d[2].max(GLASS[2]), 255];
                s.dots.iter().flat_map(dot).collect()
            })
            .collect();
        let glasses: Vec<Glass> = (self.glasses.iter().zip(&dots))
            .map(|((corners, s), dots)| Glass {
                corners: *corners,
                picture: Coat { width: s.width as u32, height: s.height as u32, dots },
            })
            .collect();
        renderer.shine(0, &self.lamps, &glasses);
    }
}

impl App {
    /// The lamps that shine and the displays that show something. `known` keeps the tops of parts.
    pub(crate) fn shining(&self, doc: &Document, parts: &[Part], shelf: &Shelf, known: &mut HashMap<u32, Option<[Face; 2]>>) -> Shining {
        let mut out = Shining::default();
        if !self.shows_live() {
            return out;
        }
        let shown = &self.live.shown;
        let up_at = |part: u32| {
            let is_back = doc.board.footprints.get(part as usize)?.side == Layer::B_CU;
            Some(if is_back { -1.0 } else { 1.0 })
        };
        let mut faces = |part: u32, up: f32| {
            *known.entry(part).or_insert_with(|| faces_of(parts.iter().filter(|p| p.footprint == part), shelf, up))
        };
        for (part, color, bright) in glows(&shown.lights) {
            let Some(up) = up_at(part) else { continue };
            let Some([all, _]) = faces(part, up) else { continue };
            let [w, h] = all.size();
            let [r, g, b, _] = color.rgba();
            out.lamps.push(Lamp {
                at: [(all.min[0] + all.max[0]) / 2.0, (all.min[1] + all.max[1]) / 2.0, all.z],
                up,
                radius: w.min(h) / 2.0 * WINDOW,
                color: [r, g, b],
                bright,
            });
        }
        for (part, screen) in &shown.screens {
            let Some(up) = up_at(*part) else { continue };
            let Some([_, glass]) = faces(*part, up) else { continue };
            let screen = screen.turned(up_of(doc, *part, up < 0.0, screen));
            // The largest box of its shape in the middle.
            let [w, h] = glass.size();
            let k = (w / screen.width as f32).min(h / screen.height as f32) / 2.0;
            let (w, h) = (k * screen.width as f32 * up, k * screen.height as f32);
            let [x, y] = [0, 1].map(|i| (glass.min[i] + glass.max[i]) / 2.0);
            let corner = |a: f32, b: f32| [x + a * w, y + b * h, glass.z];
            out.glasses.push(([corner(-1.0, 1.0), corner(1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0)], screen));
        }
        out
    }
}
