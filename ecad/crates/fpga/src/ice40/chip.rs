//! What is where in a chip: tiles, wires, switches and pins. The files in `data` are written by the example
//! `describe`.

use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::io::Read;

/// Bits that choose what drives a wire, and for each of their values the wire that it is.
#[derive(Debug)]
pub struct Switch {
    pub to: u16,
    /// Row times 64 and column, the highest first.
    pub bits: Vec<u16>,
    pub from: Vec<(u16, u16)>,
}

/// A kind of tile.
#[derive(Debug)]
pub struct Kind {
    pub name: String,
    pub columns: usize,
    /// The names of its wires, sorted.
    pub wires: Vec<String>,
    /// What other bits are for.
    pub bits: HashMap<String, Vec<u16>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tile {
    /// None for the corners.
    pub kind: Option<u8>,
    pub switches: u16,
    /// Where its wires begin in [`Chip::wires`].
    first: u32,
}

#[derive(Debug)]
pub struct Chip {
    pub width: usize,
    pub height: usize,
    pub kinds: Vec<Kind>,
    /// Column by column.
    pub tiles: Vec<Tile>,
    /// The net of each wire of each tile.
    wires: Vec<u32>,
    pub nets: usize,
    pub switches: Vec<Vec<Switch>>,
    /// Pins by package, cells that are there once, and what else the description lists.
    lists: HashMap<String, Vec<Vec<String>>>,
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn number(&mut self) -> Option<usize> {
        let (mut out, mut by) = (0usize, 0);
        loop {
            let (first, rest) = self.0.split_first()?;
            self.0 = rest;
            out |= usize::from(first & 127).checked_shl(by)?;
            by += 7;
            if first & 128 == 0 {
                return Some(out);
            }
        }
    }

    fn short(&mut self) -> Option<u16> {
        self.number()?.try_into().ok()
    }

    fn text(&mut self) -> Option<String> {
        let n = self.number()?;
        let own = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(String::from_utf8_lossy(own).into_owned())
    }

    fn many<T>(&mut self, mut each: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.number()?;
        (0..n).map(|_| each(self)).collect()
    }
}

impl Chip {
    /// Reads a packed description.
    pub fn read(packed: &[u8]) -> Option<Chip> {
        let mut bytes = Vec::new();
        GzDecoder::new(packed).read_to_end(&mut bytes).ok()?;
        let mut from = In(&bytes);
        let (width, height) = (from.number()?, from.number()?);
        let kinds = from.many(|f| {
            let (name, columns) = (f.text()?, f.number()?);
            let wires = f.many(In::text)?;
            let bits = f.many(|f| Some((f.text()?, f.many(In::short)?)))?;
            Some(Kind { name, columns, wires, bits: bits.into_iter().collect() })
        })?;
        let joins = from.many(|f| {
            let n = f.number()?;
            let mut parts = [Vec::new(), Vec::new(), Vec::new()];
            for part in &mut parts {
                *part = (0..n).map(|_| f.number()).collect::<Option<Vec<usize>>>()?;
            }
            Some(parts)
        })?;
        let switches = from.many(|f| {
            f.many(|f| {
                let (to, bits) = (f.short()?, f.many(In::short)?);
                let values = f.many(In::short)?;
                let from = values.into_iter().map(|v| Some((v, f.short()?))).collect::<Option<_>>()?;
                Some(Switch { to, bits, from })
            })
        })?;
        let mut chip = Chip { width, height, kinds, tiles: Vec::new(), wires: Vec::new(), nets: 0, switches, lists: HashMap::new() };
        for x in 0..width {
            for y in 0..height {
                let (kind, join, switches) = (from.number()?, from.number()?, from.short()?);
                let first = chip.wires.len() as u32;
                let tile = Tile { kind: kind.checked_sub(1).filter(|k| *k < chip.kinds.len()).map(|k| k as u8), switches, first };
                chip.tiles.push(tile);
                if tile.kind.is_none() {
                    continue;
                }
                let [left, up, wire] = joins.get(join)?;
                // Those that are new, or the same as in another tile, come before those that are the same here.
                let begin = chip.wires.len();
                chip.wires.resize(begin + wire.len(), u32::MAX);
                for is_here in [false, true] {
                    for k in 0..wire.len() {
                        if (left[k] == 1 && up[k] == 512) != is_here {
                            continue;
                        }
                        let net = if left[k] == 0 && up[k] == 1 {
                            u32::MAX
                        } else if left[k] == 0 {
                            chip.nets += 1;
                            chip.nets as u32 - 1
                        } else {
                            let (x, y) = ((x + 1).checked_sub(left[k])?, (y + up[k]).checked_sub(512)?);
                            let tile = chip.tiles.get(x * height + y)?;
                            *chip.wires.get(tile.first as usize + wire[k])?
                        };
                        chip.wires[begin + k] = net;
                    }
                }
            }
        }
        chip.lists = from.many(|f| Some((f.text()?, f.many(|f| f.many(In::text))?)))?.into_iter().collect();
        Some(chip)
    }

    pub fn tile(&self, x: usize, y: usize) -> Option<&Tile> {
        self.tiles.get(x * self.height + y).filter(|_| y < self.height)
    }

    pub fn kind(&self, x: usize, y: usize) -> Option<&Kind> {
        self.kinds.get(usize::from(self.tile(x, y)?.kind?))
    }

    /// The net of a wire, by its place among those of its tile.
    pub fn net_of(&self, tile: &Tile, wire: u16) -> u32 {
        self.wires[tile.first as usize + usize::from(wire)]
    }

    /// The net of a wire by its name. Not all tiles of a kind have all of its wires.
    pub fn net(&self, x: usize, y: usize, name: &str) -> Option<u32> {
        let tile = self.tile(x, y)?;
        let kind = self.kinds.get(usize::from(tile.kind?))?;
        let wire = kind.wires.binary_search_by(|w| w.as_str().cmp(name)).ok()?;
        Some(self.net_of(tile, wire as u16)).filter(|n| *n != u32::MAX)
    }

    pub fn list(&self, name: &str) -> &[Vec<String>] {
        self.lists.get(name).map_or(&[], Vec::as_slice)
    }

    /// The names of all lists that begin so.
    pub fn lists(&self, begin: &str) -> impl Iterator<Item = &str> {
        self.lists.keys().filter(move |k| k.starts_with(begin)).map(String::as_str)
    }
}

impl Chip {
    /// The description of one of the chips. It is read once.
    pub fn of(die: super::Die) -> &'static Chip {
        use super::Die::*;
        use std::sync::OnceLock;
        static ALL: [OnceLock<Chip>; 6] = [const { OnceLock::new() }; 6];
        let (at, packed): (usize, &[u8]) = match die {
            D384 => (0, include_bytes!("../../data/ice40-384.gz")),
            D1k => (1, include_bytes!("../../data/ice40-1k.gz")),
            D8k => (2, include_bytes!("../../data/ice40-8k.gz")),
            D5k => (3, include_bytes!("../../data/ice40-5k.gz")),
            U4k => (4, include_bytes!("../../data/ice40-u4k.gz")),
            Lm4k => (5, include_bytes!("../../data/ice40-lm4k.gz")),
        };
        ALL[at].get_or_init(|| Chip::read(packed).expect("a description that fits"))
    }
}
