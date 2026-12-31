//! A picture of the finished board as a file, for a shop, a web page or a guide.

use crate::{Model, View, draw, draw_clear, points};

/// How the picture is taken.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    /// Turned to the left, in degrees.
    pub turn: f32,
    /// How far above the board one stands: 90 is straight from above, -90 looks at its back.
    pub tilt: f32,
    /// Points across. The height follows from the board.
    pub width: usize,
    /// Red, green and blue behind it. `None` leaves it clear.
    pub ground: Option<[f32; 3]>,
}

impl Shot {
    pub const FRONT: Shot = Shot { turn: 0.0, tilt: 90.0, width: 2000, ground: None };
    pub const BACK: Shot = Shot { tilt: -90.0, ..Shot::FRONT };
    pub const ANGLE: Shot = Shot { turn: 25.0, tilt: 50.0, ..Shot::FRONT };
}

/// The picture as a PNG file, and its size.
pub fn photo(model: &Model, shot: &Shot) -> Result<(Vec<u8>, [usize; 2]), png::EncodingError> {
    let (points, room) = points(model);
    let (view, wide) = View::from(&points, room, shot.turn, shot.tilt);
    let (width, height) = (shot.width.max(16), ((shot.width as f32 / wide) as usize).max(16));
    let (kind, data) = match shot.ground {
        Some(ground) => (png::ColorType::Rgb, draw(model, &view, width, height, ground).rgb),
        None => (png::ColorType::Rgba, draw_clear(model, &view, width, height)),
    };
    let mut out = Vec::new();
    let mut file = png::Encoder::new(&mut out, width as u32, height as u32);
    file.set_color(kind);
    file.set_depth(png::BitDepth::Eight);
    file.add_text_chunk("Software".to_owned(), "Falkonda".to_owned())?;
    file.write_header()?.write_image_data(&data)?;
    Ok((out, [width, height]))
}
