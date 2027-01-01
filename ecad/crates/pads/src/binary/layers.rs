//! Layers: what they are for and what they are made of.

use ecad_say::word;
use super::file::{Record, list};
use super::{Reader, length};
use crate::design::*;

const NAME: usize = 12;
const LONGEST: usize = 36;
/// The layers of each kind that belong to one of copper, by the words with their numbers.
const OTHERS: [(usize, LayerKind); 4] = [
    (12, LayerKind::Silk),
    (13, LayerKind::Paste),
    (14, LayerKind::Mask),
    (15, LayerKind::Assembly),
];
/// What is known of the flags: parts can stand on it, areas of nets are poured on it.
const PARTS: i32 = 0x40;
const POURED: i32 = 0x20;
/// Seen everywhere, or only about what the screen shows.
const HARMLESS: i32 = 0x8000_008f_u32 as i32;
/// The layers on which a net has areas of its own, one bit for each.
const NET_ON: usize = 32;

impl Reader<'_> {
    pub fn layers(&mut self) {
        let all: Vec<Record> = self.file.all(list::LAYERS).collect();
        let name = |r: &Record| r.text(NAME, LONGEST);
        for (i, r) in all.iter().enumerate() {
            let flags = r.int(0);
            if flags & !(PARTS | POURED | HARMLESS) != 0 {
                self.skip(word!("layers with a mark that is not known, perhaps planes shown as negatives"));
            }
            let kind = match r.int(2) {
                0 => LayerKind::Unknown,
                1 => LayerKind::Copper,
                2 => LayerKind::Drill,
                3 => LayerKind::Silk,
                4 => LayerKind::Paste,
                5 => LayerKind::Mask,
                6 => LayerKind::Assembly,
                _ => LayerKind::Document,
            };
            let others = OTHERS.iter().filter_map(|(word, kind)| {
                all.get(r.index(*word)?).map(|other| (*kind, name(other)))
            });
            let own = |n: &Record| (1..=64).contains(&i) && n.int(NET_ON + (i - 1) / 32) >> ((i - 1) % 32) & 1 != 0;
            let nets = self.file.all(list::NETS).filter(own);
            let info = LayerInfo {
                // The first one stands for all of them.
                name: if i == 0 { String::new() } else { name(r) },
                kind,
                plane: if flags & POURED != 0 { Plane::Split } else { Plane::No },
                nets: nets.map(super::net_name).collect(),
                others: others.collect(),
                part_side: flags & PARTS != 0,
                thickness: Some(length(r.int(16))),
                copper: (i > 0).then(|| length(r.int(17))),
                epsilon: Some(r.float(18)),
            };
            self.design.layers.insert(i as i32, info);
        }
    }
}
