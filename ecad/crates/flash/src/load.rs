//! What goes onto the chip: the same bytes that the simulated one runs, each with its place in the flash.

use crate::link::Piece;
use crate::trouble::{Done, Trouble};
use ecad_mcu::{Chip, Esp, Firmware};
use std::path::{Path, PathBuf};

/// A program, ready for a chip.
#[derive(Clone, Debug)]
pub struct Load {
    pub chip: Chip,
    /// The file it is from.
    pub path: PathBuf,
    /// In ascending order, none of them over another.
    pub pieces: Vec<Piece>,
}

impl Load {
    /// Reads a program and looks if it is one for this chip.
    pub fn open(path: &Path, chip: &Chip) -> Done<Load> {
        let firmware = ecad_mcu::open(path).map_err(|e| Trouble::Program(e.0))?;
        Load::new(&firmware, path, chip)
    }

    pub fn new(firmware: &Firmware, path: &Path, chip: &Chip) -> Done<Load> {
        // Whoever can't start here won't start there either, and says why in the same words.
        chip.start(firmware, None).map_err(Trouble::Program)?;
        let pieces = match chip {
            Chip::Esp(kind) => Esp::for_flash(firmware, *kind).map_err(Trouble::Program)?,
            _ => {
                let (from, room) = chip.flash().unwrap_or((0, 0));
                if firmware.is_plain {
                    vec![(from, firmware.image(0, room as usize))]
                } else {
                    let whole = firmware.pieces.iter().filter(|p| p.0 >= from && p.0 - from < room).cloned().collect();
                    joined(whole)
                }
            }
        };
        Ok(Load { chip: *chip, path: path.to_owned(), pieces })
    }

    /// What was read from a chip before, to put it back.
    pub fn back(pieces: Vec<Piece>, path: &Path, chip: &Chip) -> Load {
        Load { chip: *chip, path: path.to_owned(), pieces: joined(pieces) }
    }

    /// How many bytes that are.
    pub fn len(&self) -> usize {
        self.pieces.iter().map(|p| p.1.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The name of its file without the folders.
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// What belongs into a part of the flash. Where the program says nothing it is empty.
    pub(crate) fn part(&self, from: u32, to: u32) -> Option<Vec<u8>> {
        let mut out = vec![0xFF; (to - from) as usize];
        let mut is_there = false;
        for (at, bytes) in &self.pieces {
            let end = at + bytes.len() as u32;
            let (first, last) = ((*at).max(from), end.min(to));
            if first < last {
                is_there = true;
                out[(first - from) as usize..(last - from) as usize].copy_from_slice(&bytes[(first - at) as usize..(last - at) as usize]);
            }
        }
        is_there.then_some(out)
    }
}

/// Puts pieces in order, and those together that touch or nearly do. Later ones win over earlier ones.
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut order: Vec<Piece> = pieces.into_iter().filter(|p| !p.1.is_empty()).collect();
    order.sort_by_key(|p| p.0);
    let mut out: Vec<Piece> = Vec::new();
    for (at, bytes) in order {
        if let Some((from, last)) = out.last_mut() {
            let end = *from + last.len() as u32;
            if at <= end.saturating_add(256) {
                let k = (at - *from) as usize;
                if last.len() < k + bytes.len() {
                    last.resize(k + bytes.len(), 0xFF);
                }
                last[k..k + bytes.len()].copy_from_slice(&bytes);
                continue;
            }
        }
        out.push((at, bytes));
    }
    out
}

/// Writes what was on a chip into a file: plain bytes if it is one piece from the begin on and was asked for so, else as
/// Intel HEX, which says where each byte belongs.
pub fn save(path: &Path, pieces: &[Piece]) -> Done<()> {
    let wrong = |e: std::io::Error| Trouble::File { path: path.display().to_string(), why: e.to_string() };
    let is_plain = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin"));
    let bytes = match pieces {
        [(_, bytes)] if is_plain => bytes.clone(),
        _ => hex(pieces).into_bytes(),
    };
    // First beside it, so that a full disk leaves no half file under the name.
    let beside = path.with_extension("part");
    std::fs::write(&beside, bytes).map_err(wrong)?;
    std::fs::rename(&beside, path).map_err(wrong)
}

/// The same back again. Plain bytes belong to the begin of the flash.
pub fn kept(path: &Path, chip: &Chip) -> Done<Load> {
    let firmware = ecad_mcu::open(path).map_err(|e| Trouble::Program(e.0))?;
    let from = chip.flash().map_or(0, |f| f.0);
    let pieces = if firmware.is_plain { vec![(from, firmware.image(0, usize::MAX >> 8))] } else { firmware.pieces };
    Ok(Load::back(pieces, path, chip))
}

fn hex(pieces: &[Piece]) -> String {
    let mut out = String::new();
    let mut line = |kind: u8, at: u16, bytes: &[u8]| {
        let [high, low] = at.to_be_bytes();
        let all: Vec<u8> = [bytes.len() as u8, high, low, kind].into_iter().chain(bytes.iter().copied()).collect();
        let sum = all.iter().fold(0u8, |s, b| s.wrapping_sub(*b));
        out.push(':');
        all.iter().chain([&sum]).for_each(|b| out.push_str(&format!("{b:02X}")));
        out.push('\n');
    };
    let mut high = 0;
    for (at, bytes) in pieces {
        let mut k = 0;
        while k < bytes.len() {
            let here = at + k as u32;
            if here >> 16 != high {
                high = here >> 16;
                line(4, 0, &(high as u16).to_be_bytes());
            }
            let count = (16 - (here as usize & 15)).min(bytes.len() - k);
            line(0, here as u16, &bytes[k..k + count]);
            k += count;
        }
    }
    line(1, 0, &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_kept_comes_back() {
        let pill = Chip::of("STM32F103C8T6").unwrap();
        let old = vec![(0x0800_0003, (0..200u8).collect::<Vec<_>>()), (0x0800_FFF8, vec![7; 32])];
        let path = std::env::temp_dir().join(format!("falkonda-kept-{}.hex", std::process::id()));
        save(&path, &old).unwrap();
        assert_eq!(kept(&path, &pill).unwrap().pieces, old);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn pieces_join() {
        assert_eq!(joined(vec![(8, vec![1, 2]), (0, vec![9; 4])]), [(0, vec![9, 9, 9, 9, 255, 255, 255, 255, 1, 2])]);
        assert_eq!(joined(vec![(0, vec![1; 4]), (2, vec![2; 1]), (9000, vec![3])]), [(0, vec![1, 1, 2, 1]), (9000, vec![3])]);
    }
}
