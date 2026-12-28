/* SPDX-License-Identifier: Apache-2.0 */

//! Reads picture files: PNG, JPEG, Radiance HDR and OpenEXR. In place of OpenImageIO, with its choices: how many
//! channels, which type of number, no change of alpha or colour. Other kinds of files are refused by name.
//!
//! Everything here must stand broken files: an error, never a panic or an endless loop, and no memory for sizes the file
//! only claims (`MAX_BYTES`).

mod exr;
mod exr_piz;
mod hdr;
pub mod inflate;
mod jpeg;
mod png;

use render_math::half::Half;

pub use inflate::inflate_zlib;

/// Refuse pictures larger than this in memory: 16384 x 16384 with four floats.
const MAX_BYTES: u64 = 1 << 32;

/// What went wrong, for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// A kind of file, or something in it, that this program does not read.
    Unsupported(String),
    /// The file is broken.
    Broken(String),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ImageError::Unsupported(what) => write!(f, "{what} not supported"),
            ImageError::Broken(what) => write!(f, "the file is damaged: {what}"),
        }
    }
}

impl std::error::Error for ImageError {}

pub type Result<T> = std::result::Result<T, ImageError>;

fn broken<T>(what: impl Into<String>) -> Result<T> {
    Err(ImageError::Broken(what.into()))
}

fn unsupported<T>(what: impl Into<String>) -> Result<T> {
    Err(ImageError::Unsupported(what.into()))
}

/// Type of the numbers in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    UINT8,
    USHORT,
    HALF,
    FLOAT,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageSpec {
    pub width: usize,
    pub height: usize,
    pub nchannels: usize,
    pub format: Format,
    /// Which channel is alpha.
    pub alpha_channel: Option<usize>,
    /// `oiio:UnassociatedAlpha`: colours are not multiplied by alpha.
    pub unassociated_alpha: bool,
    /// `oiio:ColorSpace`; empty when the file does not say it.
    pub colorspace: &'static str,
    /// `png`, `jpeg`, `hdr`, `openexr`
    pub format_name: &'static str,
    /// The file has tiles (only EXR here).
    pub tiled: bool,
}

/// Rows from the top, channels next to each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Pixels {
    Byte(Vec<u8>),
    Ushort(Vec<u16>),
    Half(Vec<Half>),
    Float(Vec<f32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Png,
    Jpeg,
    Hdr,
    Exr,
}

/// By the first bytes, not by the name: files often have a wrong ending.
fn kind(data: &[u8]) -> Result<Kind> {
    let starts = |magic: &[u8]| data.starts_with(magic);
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Ok(Kind::Png);
    }
    if starts(&[0xff, 0xd8]) {
        return Ok(Kind::Jpeg);
    }
    if starts(b"#?RADIANCE") || starts(b"#?RGBE") {
        return Ok(Kind::Hdr);
    }
    if starts(&[0x76, 0x2f, 0x31, 0x01]) {
        return Ok(Kind::Exr);
    }
    let name = if starts(b"II*\0") || starts(b"MM\0*") || starts(b"II+\0") || starts(b"MM\0+") {
        "TIFF pictures are"
    } else if starts(b"BM") {
        "BMP pictures are"
    } else if starts(b"GIF8") {
        "GIF pictures are"
    } else if starts(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "WebP pictures are"
    } else if starts(b"DDS ") {
        "DDS pictures are"
    } else if starts(b"8BPS") {
        "Photoshop files are"
    } else if starts(b"\0\0\0\x0cjP  ") || starts(&[0xff, 0x4f, 0xff, 0x51]) {
        "JPEG 2000 pictures are"
    } else if data.get(4..8) == Some(b"ftyp") {
        "HEIF and AVIF pictures are"
    } else {
        "this kind of picture file is"
    };
    unsupported(format!("{name}: use PNG, JPEG, HDR or EXR,"))
}

/// Size and kind of a picture, from the head of the file.
pub fn read_spec(data: &[u8]) -> Result<ImageSpec> {
    let spec = match kind(data)? {
        Kind::Png => png::read_spec(data)?,
        Kind::Jpeg => jpeg::read_spec(data)?,
        Kind::Hdr => hdr::read_spec(data)?,
        Kind::Exr => exr::read_spec(data)?,
    };
    check_size(&spec)?;
    Ok(spec)
}

fn check_size(spec: &ImageSpec) -> Result<()> {
    if spec.width == 0 || spec.height == 0 || spec.nchannels == 0 {
        return broken("it has no pixels");
    }
    let size = match spec.format {
        Format::UINT8 => 1,
        Format::USHORT | Format::HALF => 2,
        Format::FLOAT => 4,
    };
    let bytes = [spec.width, spec.height, spec.nchannels.max(4), size]
        .into_iter()
        .try_fold(1u64, |product, n| product.checked_mul(n as u64));
    if bytes.is_none_or(|bytes| bytes > MAX_BYTES) {
        return unsupported(format!("a picture of {} x {} pixels is", spec.width, spec.height));
    }
    Ok(())
}

pub fn read_pixels(data: &[u8]) -> Result<(ImageSpec, Pixels)> {
    let spec = read_spec(data)?;
    let pixels = match kind(data)? {
        Kind::Png => png::read_pixels(data)?,
        Kind::Jpeg => jpeg::read_pixels(data)?,
        Kind::Hdr => hdr::read_pixels(data)?,
        Kind::Exr => exr::read_pixels(data)?,
    };
    Ok((spec, pixels))
}

/// Reads numbers one after the other; `None` at the end of the data.
#[derive(Clone)]
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, at: 0 }
    }

    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let bytes = self.data.get(self.at..end)?;
        self.at = end;
        Some(bytes)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|b| b[0])
    }

    fn u16_be(&mut self) -> Option<u16> {
        self.array().map(u16::from_be_bytes)
    }

    fn u32_be(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    fn u16_le(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn i32_le(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    fn u64_le(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
}
