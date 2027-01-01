//! Files of sound (WAV), which cheap instruments and sound cards write.

use ecad_say::{Said, say};
use crate::curve::{Channel, Curve, Measured, Times, Unit};

const PLAIN: u16 = 1;
const FLOAT: u16 = 3;
const MORE: u16 = 0xfffe;

pub fn read(data: &[u8]) -> Result<Measured, Said> {
    let ends = || say!("This file of sound ends too early.");
    if data.get(8..12) != Some(b"WAVE") {
        return Err(say!("This is no file of sound."));
    }
    let short = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(ends);
    let long = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(ends);
    let (mut at, mut form) = (12, None);
    while at + 8 <= data.len() {
        let (name, size) = (&data[at..at + 4], long(at + 4)? as usize);
        let own = at + 8;
        if name == b"fmt " {
            let mut kind = short(own)?;
            if kind == MORE {
                kind = short(own + 24)?;
            }
            form = Some((kind, usize::from(short(own + 2)?), long(own + 4)?, usize::from(short(own + 14)?)));
        } else if name == b"data" {
            let (kind, count, rate, bits) = form.ok_or_else(|| say!("This file of sound doesn't say how it is packed."))?;
            let of: fn(&[u8]) -> f32 = match (kind, bits) {
                (PLAIN, 8) => |b| (f32::from(b[0]) - 128.0) / 128.0,
                (PLAIN, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0,
                (PLAIN, 24) => |b| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0,
                (PLAIN, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                (FLOAT, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                (FLOAT, 64) => |b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
                _ => return Err(say!("The sound in this file is packed in a way that can't be read here. Save it as plain WAV with 16 bits.")),
            };
            if count == 0 || count > 64 || rate == 0 {
                return Err(say!("This file of sound has no channels or no pace."));
            }
            let (wide, end) = (bits / 8, own.saturating_add(size).min(data.len()));
            let frames = data[own..end].chunks_exact(wide * count);
            let times = Times::Even { start: 0.0, step: 1.0 / f64::from(rate) };
            let channel = |c: usize| {
                let own = |f: &[u8]| Some(of(&f[c * wide..])).filter(|v| v.is_finite()).unwrap_or(0.0);
                let name = match (count, c) {
                    (1, _) => "sound".to_owned(),
                    (2, 0) => "left".to_owned(),
                    (2, _) => "right".to_owned(),
                    _ => format!("channel {}", c + 1),
                };
                let curve = Curve { times: times.clone(), values: frames.clone().map(own).collect(), holds: false };
                Channel { name, unit: Unit::Unknown, curve }
            };
            let mut out = Measured { from: say!("a file of sound"), channels: (0..count).map(channel).collect(), remarks: Vec::new() };
            if own.saturating_add(size) > data.len() && size != u32::MAX as usize {
                out.remarks.push(say!("This file of sound ends too early."));
            }
            return Ok(out);
        }
        at = own.saturating_add(size).saturating_add(size % 2);
    }
    Err(say!("There is no sound in this file."))
}
