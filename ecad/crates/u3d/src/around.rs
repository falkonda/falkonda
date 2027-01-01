//! The board as it turns once around, as a moving picture (GIF) for a page, a mail or a README. It needs no graphics card.

use crate::file::Model;
use crate::view::View;
use crate::{Options, Written, draw, points};
use color_quant::NeuQuant;
use ecad_board::Board;
use ecad_paper::Picture;
use ecad_space::vector::V;
use ecad_space::{Shelf, Space};
use gif::{DisposalMethod, Encoder, Frame, Repeat};
use rayon::prelude::*;

/// In every such file that is from here.
pub const MARK: &str = "Falkonda turning picture";
/// One of the 256 colours stands for "as in the picture before".
const AS_BEFORE: u8 = 255;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Turn {
    pub size: [usize; 2],
    /// How long once around takes.
    pub seconds: f64,
    /// Pictures in each second.
    pub rate: f64,
    /// From where one looks, in degrees: 0 from above, 90 from the side, 180 from below.
    pub tilt: f32,
    /// Turns it over, so that one sees both sides, and not around as on a plate.
    pub over: bool,
    pub ground: [f32; 3],
}

impl Default for Turn {
    fn default() -> Turn {
        Turn { size: [640, 480], seconds: 6.0, rate: 12.5, tilt: 47.0, over: false, ground: [1.0; 3] }
    }
}

impl Turn {
    /// What is wrong with it, for people.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.size.iter().any(|s| !(16..=2000).contains(s)) {
            return Err("a side has 16 to 2000 points");
        }
        if !(0.5..=60.0).contains(&self.seconds) {
            return Err("once around takes 0.5 to 60 seconds");
        }
        if !(0.0..=180.0).contains(&self.tilt) {
            return Err("the tilt goes from 0, from above, to 180, from below");
        }
        // Programs show anything faster much slower.
        if !(1.0..=50.0).contains(&self.rate) {
            return Err("there are 1 to 50 pictures in a second");
        }
        Ok(())
    }

    /// Hundredths of a second for each picture, as the format counts, and how many pictures.
    fn steps(&self) -> (u16, usize) {
        let each = (100.0 / self.rate).round().max(2.0);
        (each as u16, (self.seconds * 100.0 / each).round().max(2.0) as usize)
    }

    fn views(&self, model: &Model) -> Vec<View> {
        let (points, room) = points(model);
        let shape = self.size.map(|v| v as f32);
        let count = self.steps().1;
        let (far, down) = self.tilt.to_radians().sin_cos();
        let look = |i: usize| -> (V, V) {
            let (sin, cos) = (std::f32::consts::TAU * i as f32 / count as f32).sin_cos();
            if self.over {
                // A little from above, so that it is never only a line.
                ([-sin, 0.35, -cos], [0.0, 1.0, 0.0])
            } else {
                ([far * sin, far * cos, -down], [down * sin, down * cos, far])
            }
        };
        let mut all: Vec<View> = (0..count)
            .into_par_iter()
            .map(|i| {
                let (ahead, up) = look(i);
                View::looking("", &points, room, shape, ahead, up)
            })
            .collect();
        // It must not come nearer and go away again.
        let far = all.iter().map(|v| v.distance).fold(0.0, f32::max);
        all.iter_mut().for_each(|v| v.distance = far);
        all
    }
}

/// The GIF of a model.
pub fn gif(model: &Model, turn: &Turn) -> Vec<u8> {
    let [width, height] = turn.size;
    let pictures: Vec<Picture> =
        turn.views(model).par_iter().map(|v| draw(model, v, width, height, turn.ground)).collect();

    // The same colours for all pictures, or plain areas would flicker.
    let every = (pictures.len() * width * height / 400_000).max(1) | 1;
    let some: Vec<u8> = pictures.iter().flat_map(|p| p.rgb.chunks_exact(3)).step_by(every).flat_map(|c| [c[0], c[1], c[2], 255]).collect();
    let colors = NeuQuant::new(3, usize::from(AS_BEFORE), &some);
    let mut palette = colors.color_map_rgb();
    palette.resize(256 * 3, 0);
    // The ground is exactly as wished.
    let ground = turn.ground.map(|c| (c * 255.0).round() as u8);
    let own = colors.index_of(&[ground[0], ground[1], ground[2], 255]);
    palette[own * 3..][..3].copy_from_slice(&ground);

    let near: Vec<u8> = (0..1usize << 18)
        .into_par_iter()
        .map(|i| {
            let c = [i >> 12, i >> 6, i].map(|v| ((v & 63) * 255 / 63) as u8);
            colors.index_of(&[c[0], c[1], c[2], 255]) as u8
        })
        .collect();
    let numbers: Vec<Vec<u8>> = pictures
        .par_iter()
        .map(|p| {
            let number = |c: &[u8]| {
                let [r, g, b] = [c[0], c[1], c[2]].map(|v| (usize::from(v) * 63 + 127) / 255);
                if c == ground { own as u8 } else { near[r << 12 | g << 6 | b] }
            };
            p.rgb.chunks_exact(3).map(number).collect()
        })
        .collect();

    let delay = turn.steps().0;
    let frames: Vec<Frame> = (0..numbers.len())
        .into_par_iter()
        .map(|i| {
            let mut points = numbers[i].clone();
            if i > 0 {
                let same = points.iter_mut().zip(&numbers[i - 1]).filter(|(now, before)| *now == *before);
                same.for_each(|(now, _)| *now = AS_BEFORE);
            }
            let mut f = Frame { width: width as u16, height: height as u16, delay, buffer: points.into(), ..Frame::default() };
            (f.dispose, f.transparent) = (DisposalMethod::Keep, (i > 0).then_some(AS_BEFORE));
            f.make_lzw_pre_encoded();
            f
        })
        .collect();

    let mut out = Vec::new();
    let mut all = Encoder::new(&mut out, width as u16, height as u16, &palette).expect("memory takes all");
    all.set_repeat(Repeat::Infinite).expect("memory takes all");
    all.write_raw_extension(gif::Extension::Comment.into(), &[MARK.as_bytes()]).expect("memory takes all");
    for f in &frames {
        all.write_lzw_pre_encoded_frame(f).expect("memory takes all");
    }
    drop(all);
    out
}

/// The board with its parts as a GIF. `shelf` has to be done with fetching the models of `space`.
pub fn turning(board: &Board, space: &Space, shelf: &Shelf, o: Options, turn: &Turn) -> (Vec<u8>, Written) {
    let mut out = Written::default();
    let model = crate::model(board, space, shelf, o, &mut out);
    out.triangles = model.triangle_count();
    (gif(&model, turn), out)
}
