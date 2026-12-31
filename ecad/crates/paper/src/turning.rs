//! A model in a page that can be turned: a 3D annotation (ISO 32000-1, 13.6) with a still picture for programs that
//! don't know such things.

/// Pixels row by row, red, green and blue.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// From where one looks at the model.
#[derive(Clone, PartialEq, Debug)]
pub struct Seen {
    pub name: String,
    /// To the left, up and ahead.
    pub axes: [[f32; 3]; 3],
    pub eye: [f32; 3],
    /// From the eye to what it turns around.
    pub distance: f32,
    /// In degrees across the shorter side.
    pub angle: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Turning {
    /// The model as a U3D file.
    pub u3d: Vec<u8>,
    /// Its corners on the paper, in millimetres from the upper left one.
    pub area: [[f64; 2]; 2],
    /// The first one is shown first.
    pub views: Vec<Seen>,
    pub ground: [f32; 3],
    /// The first view, not moving.
    pub still: Picture,
    pub title: String,
}
