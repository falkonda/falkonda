/* SPDX-License-Identifier: Apache-2.0 */

//! Pictures on a body: logos, stickers, scales, name plates.

use std::sync::Arc;

use render_scene::scene::image::MemoryFile;

use crate::error::{Error, Result, finite, within};
use crate::place::{Vec3, cross, dot, unit};

/// Largest side of a picture for a label.
const MOST: u32 = 16384;

/// The points of a label.
pub struct LabelPicture {
    width: u32,
    height: u32,
    pub(crate) file: MemoryFile,
}

impl LabelPicture {
    /// `rgba`: four bytes for each pixel, sRGB, the first row is the upper one, the colours not multiplied with alpha. Where
    /// alpha is 0 one sees the body.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Arc<Self>> {
        within("the width of a label's picture", width.into(), 1.0, MOST.into())?;
        within("the height of a label's picture", height.into(), 1.0, MOST.into())?;
        if rgba.len() as u64 != 4 * u64::from(width) * u64::from(height) {
            return Err(Error::Number(format!("{} bytes are not a picture of {width} x {height}", rgba.len())));
        }
        let file = MemoryFile::new(crate::png::write(width as usize, height as usize, 4, 8, &rgba));
        Ok(Arc::new(LabelPicture { width, height, file }))
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

impl std::fmt::Debug for LabelPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LabelPicture({}x{})", self.width, self.height)
    }
}

/// A picture that lies on a body, on top of all its materials, and moves with it. It is laid on straight from the front, as by a
/// projector. All places and lengths are those of the shape.
#[derive(Clone, Debug)]
pub struct Label {
    pub picture: Arc<LabelPicture>,
    /// Its middle.
    pub at: Vec3,
    /// From the left edge to the right one: a direction, and as long as the label is wide.
    pub right: Vec3,
    /// From the lower edge to the upper one, as long as the label is high. Seen from the front, with `right` to the right and
    /// `up` upwards, one looks at the surface.
    pub up: Vec3,
    /// Only what lies at most so far in front of or behind `at` gets it, and only what faces the front.
    pub depth: f64,
    /// 0 is a mirror, 1 is chalk.
    pub roughness: f64,
    /// 0 for print and paper, 1 for metal foil.
    pub metal: f64,
}

/// The same picture means the same one in memory.
impl PartialEq for Label {
    fn eq(&self, other: &Self) -> bool {
        let numbers = |l: &Label| (l.at, l.right, l.up, l.depth, l.roughness, l.metal);
        Arc::ptr_eq(&self.picture, &other.picture) && numbers(self) == numbers(other)
    }
}

impl Label {
    /// Printed, half matt, on whatever lies within half of its smaller side.
    pub fn new(picture: Arc<LabelPicture>, at: Vec3, right: Vec3, up: Vec3) -> Self {
        let depth = 0.5 * dot(right, right).min(dot(up, up)).sqrt();
        Label { picture, at, right, up, depth, roughness: 0.4, metal: 0.0 }
    }

    /// Where it is seen from.
    pub(crate) fn front(&self) -> Option<Vec3> {
        let (right, up) = (unit(self.right)?, unit(self.up)?);
        let front = cross(right, up);
        /* Nearly along each other: there is no surface between them. */
        if dot(front, front) > 1e-8 { unit(front) } else { None }
    }

    pub(crate) fn check(&self) -> Result<()> {
        finite("the place of a label", &self.at)?;
        finite("the size of a label", &self.right)?;
        finite("the size of a label", &self.up)?;
        within("the depth of a label", self.depth, 0.0, 1e12)?;
        within("the roughness of a label", self.roughness, 0.0, 1.0)?;
        within("the metal of a label", self.metal, 0.0, 1.0)?;
        match self.front() {
            Some(_) => Ok(()),
            None => Err(Error::Number("a label needs a width and a height in two directions".into())),
        }
    }
}
