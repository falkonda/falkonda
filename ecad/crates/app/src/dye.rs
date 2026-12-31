//! What "Power and heat" found, in colours on the board in 3D: the board with its warmth or the voltage that a
//! supply loses, and each part in the colour of what it gets itself.

use ecad_say::{Said, say};
use crate::app::App;
use crate::plot::volts;
use crate::power::{View, degrees};
use ecad_bench::{Report, color_of_loss};
use ecad_board::{Layer, NetId};
use ecad_geom::{Rect, pt};
use ecad_heat::Picture;
use ecad_render3d::{Coat, Hit, Renderer};
use ecad_space::Space;

/// Dots along the longer side of the board. Warmth has no sharp edges, and copper has.
const WARM_DOTS: usize = 600;
const LOSS_DOTS: usize = 2000;
/// Parts and board about which nothing is known, and the board beside the copper that is looked at.
const PLAIN: [f32; 3] = [0.42, 0.43, 0.45];
const BESIDE: [f64; 3] = [0.14, 0.16, 0.19];
/// How much of the looks of the parts the colours hide.
const COVER: f32 = 0.94;

/// What the board in 3D has on it now.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Dyed {
    /// The number of the report.
    report: usize,
    view: View,
    lost: Option<(NetId, Option<Layer>)>,
}

/// Colours that are not on the graphics card yet.
pub(crate) struct Dye {
    area: Rect,
    sides: [Picture; 2],
    parts: Vec<[f32; 4]>,
}

/// From the air to what is warmest, parts included, as they get warmer inside than the board.
pub(crate) fn scale_of_parts(report: &Report) -> (f64, f64) {
    let warmest = report.inside.iter().flatten().fold(report.scale.1, |a, b| a.max(*b));
    (report.scale.0, warmest)
}

fn covering(color: [f64; 3]) -> [f32; 4] {
    let [r, g, b] = color.map(|v| v as f32);
    [r, g, b, COVER]
}

impl Dye {
    /// Puts it on the boards that show it, with the space of each.
    pub fn put(self, renderer: &mut Renderer, boards: &[(usize, &Space)]) {
        let [front, back] = self.sides.each_ref().map(|p| Coat {
            width: p.width as u32,
            height: p.height as u32,
            dots: &p.dots,
        });
        let places: Vec<_> =
            boards.iter().map(|(i, s)| (*i, [s.at(self.area.min), s.at(self.area.max)])).collect();
        renderer.coat(Some([front, back]), &places);
        renderer.tint(0, Some(self.parts));
    }
}

impl App {
    /// What the board in 3D is to show in place of its own look.
    fn wanted_dye(&self) -> Option<Dyed> {
        let _ = self.power.report().filter(|_| self.in_space() && self.shows_power())?;
        let (report, view) = (self.power.answers, self.power.view);
        let lost = match view {
            View::Warmth => None,
            View::Lost => Some((self.shown_loss()?.net, self.power.layer)),
        };
        Some(Dyed { report, view, lost })
    }

    /// New colours for the board in 3D: `Some(None)` takes them away, and `None` leaves it as it is.
    pub(crate) fn new_dye(&self, before: Option<&Dyed>) -> Option<(Option<Dyed>, Option<Dye>)> {
        let wanted = self.wanted_dye();
        if wanted.as_ref() == before {
            return None;
        }
        let dye = wanted.as_ref().and_then(|w| match w.view {
            View::Warmth => self.dye_of_warmth(),
            View::Lost => self.dye_of_loss(),
        });
        Some((wanted, dye))
    }

    fn dye_of_warmth(&self) -> Option<Dye> {
        let report = self.power.report()?;
        let (low, high) = scale_of_parts(report);
        let part = |celsius: &Option<f64>| match celsius {
            Some(c) => covering(ecad_heat::color((c - low) / (high - low).max(1e-9))),
            None => covering(PLAIN.map(f64::from)),
        };
        Some(Dye {
            area: report.maps[0].area,
            sides: report.maps.each_ref().map(|m| m.colors(WARM_DOTS, low, high)),
            parts: report.inside.iter().map(part).collect(),
        })
    }

    fn dye_of_loss(&self) -> Option<Dye> {
        let (report, lost) = (self.power.report()?, self.shown_loss()?);
        let area = report.maps[0].area;
        let mut found = area;
        let sides = [false, true].map(|is_back| {
            let (own, mut picture) = lost.paint(&self.layers_of_loss(lost, is_back), area, LOSS_DOTS);
            found = own;
            for dot in picture.dots.as_chunks_mut::<4>().0 {
                let part = f64::from(dot[3]) / 255.0;
                for (channel, beside) in dot.iter_mut().zip(BESIDE) {
                    *channel = (f64::from(*channel) * part + 255.0 * beside * (1.0 - part)).round() as u8;
                }
                dot[3] = 255;
            }
            picture
        });
        let mut parts = vec![covering(PLAIN.map(f64::from)); report.inside.len()];
        if let Some(part) = parts.get_mut(lost.from as usize) {
            *part = covering(color_of_loss(0.0));
        }
        for r in &lost.to {
            if let Some(part) = parts.get_mut(r.part as usize) {
                *part = covering(color_of_loss(r.volts.abs() / lost.most.max(1e-12)));
            }
        }
        Some(Dye { area: found, sides, parts })
    }

    /// What is under the pointer in 3D: its place on the scale, if it has one, and words.
    pub fn felt_in_space(&mut self) -> Option<(Option<f64>, Said)> {
        self.wanted_dye()?;
        let p = self.pointer.filter(|_| !self.over_ui())?;
        let hit = self.meets(p)?;
        let [x, y] = self.under_pointer_at(hit)?;
        let at = pt(x as i32, y as i32);
        let (report, doc) = (self.power.report()?, self.doc.as_ref()?);
        let name = |part: u32| doc.board.footprints.get(part as usize).map(|f| f.reference());
        match (self.power.view, hit) {
            (View::Warmth, Hit::Part { footprint, .. }) => {
                let celsius = report.inside.get(footprint as usize).copied().flatten();
                let words = celsius.map_or(say!("not known"), |c| say!("{} inside", degrees(c)));
                Some((celsius, say!("{}: {words}", name(footprint)?)))
            }
            (View::Warmth, Hit::Board { is_back, .. }) => {
                let celsius = report.maps[usize::from(is_back)].at(at)?;
                Some((Some(celsius), say!("{} here", degrees(celsius))))
            }
            (View::Lost, Hit::Part { footprint, .. }) => {
                let lost = self.shown_loss()?;
                let volt = lost.to.iter().find(|r| r.part == footprint)?.volts.abs();
                let name = name(footprint)?;
                let words = if lost.volts == 0.0 { say!("{name}: {} more", volts(volt)) } else { say!("{name}: {} less", volts(volt)) };
                Some((Some(volt), words))
            }
            (View::Lost, Hit::Board { is_back, .. }) => {
                let lost = self.shown_loss()?;
                let volt = lost.at(at, &self.layers_of_loss(lost, is_back))?;
                let (at, words) = crate::lost::said(lost, volt);
                Some((at, words.into()))
            }
        }
    }
}
