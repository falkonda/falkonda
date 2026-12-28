//! Reads the archives that Open Image Denoise keeps its weights in (TZA, version 2).
//!
//! Layout, all numbers little-endian: magic number, version, place of the table, then the tensors. The table lists for each
//! tensor its name, its size, the order of its dimensions, the type of its numbers and its place.

/// A tensor of the archive, its numbers already as 32-bit floats.
#[derive(Clone, Debug, PartialEq)]
pub struct Tensor {
    pub name: String,
    pub dims: Vec<usize>,
    /// The order of the dimensions: `x` for bias, `oihw` for weights (output, input, height, width).
    pub layout: String,
    pub values: Vec<f32>,
}

/// The archive is damaged or of another kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Damaged(pub &'static str);

impl std::fmt::Display for Damaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the weights cannot be read: {}", self.0)
    }
}

impl std::error::Error for Damaged {}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Damaged> {
        let (head, rest) = self.0.split_at_checked(count).ok_or(Damaged("the file ends too early"))?;
        self.0 = rest;
        Ok(head)
    }

    fn number(&mut self, bytes: usize) -> Result<usize, Damaged> {
        let value = self.take(bytes)?.iter().rev().fold(0u64, |value, &byte| value << 8 | byte as u64);
        usize::try_from(value).map_err(|_| Damaged("a number is too large"))
    }

    fn text(&mut self, bytes: usize) -> Result<String, Damaged> {
        String::from_utf8(self.take(bytes)?.to_vec()).map_err(|_| Damaged("a name is not text"))
    }
}

/// All tensors of an archive.
pub fn read(archive: &[u8]) -> Result<Vec<Tensor>, Damaged> {
    let mut head = Reader(archive);
    if head.number(2)? != 0x41d7 {
        return Err(Damaged("this is not a tensor archive"));
    }
    if head.number(1)? != 2 {
        return Err(Damaged("unknown version"));
    }
    head.take(1)?;
    let table = head.number(8)?;
    let mut table = Reader(archive.get(table..).ok_or(Damaged("the file ends too early"))?);
    let count = table.number(4)?;
    let mut tensors = Vec::new();
    for _ in 0..count {
        let length = table.number(2)?;
        let name = table.text(length)?;
        let rank = table.number(1)?;
        let dims = (0..rank).map(|_| table.number(4)).collect::<Result<Vec<_>, _>>()?;
        let layout = table.text(rank)?;
        let kind = table.number(1)? as u8;
        let place = table.number(8)?;
        let size = match kind {
            b'h' => 2,
            b'f' => 4,
            _ => return Err(Damaged("unknown type of numbers")),
        };
        let bytes = dims
            .iter()
            .try_fold(size, |product: usize, &dim| product.checked_mul(dim))
            .and_then(|bytes| archive.get(place..place.checked_add(bytes)?))
            .ok_or(Damaged("the file ends too early"))?;
        let values = match kind {
            b'h' => bytes.chunks_exact(2).map(|b| half_to_float(u16::from_le_bytes([b[0], b[1]]))).collect(),
            _ => bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        };
        tensors.push(Tensor { name, dims, layout, values });
    }
    Ok(tensors)
}

/// A 16-bit float as a 32-bit one; every value fits exactly.
pub fn half_to_float(half: u16) -> f32 {
    let sign = (half as u32 & 0x8000) << 16;
    let exponent = half as u32 >> 10 & 31;
    let fraction = half as u32 & 1023;
    let magnitude = match exponent {
        /* Below the normal numbers: a multiple of 2^-24. */
        0 => (fraction as f32 * f32::from_bits((127 - 24) << 23)).to_bits(),
        31 => 0x7f80_0000 | fraction << 13,
        _ => (exponent + 112) << 23 | fraction << 13,
    };
    f32::from_bits(sign | magnitude)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves() {
        for (half, float) in [
            (0x0000, 0.0),
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x7bff, 65504.0),
            (0x3555, 0.333_251_95),
            (0x0400, 6.103_515_6e-5),
            (0x03ff, 6.097_555e-5),
            (0x0001, 5.960_464_5e-8),
            (0x7c00, f32::INFINITY),
        ] {
            assert_eq!(half_to_float(half), float, "{half:x}");
        }
        assert_eq!(half_to_float(0x8000).to_bits(), 0x8000_0000);
        assert!(half_to_float(0x7e00).is_nan());
    }

    #[test]
    fn damaged_archives_are_refused() {
        let whole = crate::weights::Weights::HdrSmall.archive();
        assert_eq!(read(whole).unwrap().len(), 32);
        assert!(read(&[]).is_err());
        assert!(read(&whole[1..]).is_err());
        for length in [1, 3, 11, 64, whole.len() / 2, whole.len() - 1] {
            assert!(read(&whole[..length]).is_err(), "{length}");
        }
    }
}
