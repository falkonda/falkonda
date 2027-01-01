//! Pads, footprints, part types and parts.

use ecad_say::{say, word};
use super::file::{Record, list};
use super::{Reader, angle, length, offset};
use crate::design::*;
use ecad_geom::Vec2;

/// The word of a footprint that says if it is a via, in its lowest bit.
const KIND: usize = 23;
/// The footprints of a part type. Each one is there twice.
const DECALS: std::ops::Range<usize> = 14..45;

/// In the marks of a hole that is longer than wide.
const SLOT: i32 = 8;

/// The shape of a pad by its number.
pub fn form(code: u8, [long, second]: [i32; 2], corner: f64, angle: f64) -> Option<Form> {
    let (long, offset) = (length(long), length(second));
    Some(match code {
        0 | 1 => Form::Finger { round: code == 0, angle, length: long, offset, corner },
        2 => Form::Round,
        3 => Form::Square { corner },
        6 | 7 => Form::Thermal {
            round: code == 6,
            angle,
            outer: long,
            spoke: length(second & 0x00ff_ffff),
            spokes: (second >> 24) as u32 & 0xff,
        },
        8 => Form::Anti { round: true },
        _ => return None,
    })
}

impl Reader<'_> {
    /// The pads on each layer, and the hole.
    fn stack(&mut self, i: usize) -> Option<Stack> {
        let r = self.file.get(list::STACKS, i)?;
        // The oldest version does not know rounded corners, so its words lie one earlier.
        let old = usize::from(r.0.len() < 56);
        let mut out = Stack {
            drill: length(r.int(1)),
            plated: r.int(9 - old) & 2 == 0,
            ..Stack::default()
        };
        let mark = 9 - old;
        if r.int(mark) & SLOT != 0 {
            out.slot = Some(Slot {
                length: length(r.int(mark + 2)),
                angle: angle(r.int(mark + 3)),
                offset: length(r.int(mark + 4)),
            });
        }
        let packed = r.int(7 - old).to_le_bytes();
        let turn = |r: Record, old: usize| angle(r.int(5 - old));
        let first = self.copper(r, packed, old, turn(r, old));
        out.rows.push(first);
        for p in self.file.some(list::PADS, r.index(6 - old), Some(packed[2] as usize)).collect::<Vec<_>>() {
            let last = p.0.len() / 4 - 1;
            let packed = p.int(last).to_le_bytes();
            let row = self.copper_row(p, packed);
            out.rows.push(row);
        }
        Some(out)
    }

    fn copper(&mut self, r: Record, packed: [u8; 4], old: usize, turned: f64) -> Copper {
        let corner = if old == 0 { length(r.int(4)) } else { 0.0 };
        let form = self.form(packed[1], [r.int(2), r.int(3)], corner, turned);
        Copper { layer: i32::from(packed[0] as i8), size: length(r.int(0)), form }
    }

    fn copper_row(&mut self, r: Record, packed: [u8; 4]) -> Copper {
        let old = usize::from(r.0.len() < 24);
        let corner = if old == 0 { length(r.int(3)) } else { 0.0 };
        let form = self.form(
            packed[1],
            [r.int(1), r.int(2)],
            corner,
            angle(r.int(4 - old)),
        );
        Copper { layer: i32::from(packed[0] as i8), size: length(r.int(0)), form }
    }

    fn form(&mut self, code: u8, words: [i32; 2], corner: f64, angle: f64) -> Form {
        form(code, words, corner, angle).unwrap_or_else(|| {
            self.skip(say!("pads of the shape {code}"));
            Form::Odd
        })
    }

    /// The stacks of a footprint, by the pin they are for.
    fn stacks(&mut self, r: Record) -> Vec<(usize, Stack)> {
        let rows = self.file.some(list::PIN_STACKS, r.index(11), r.index(22));
        let rows: Vec<_> = rows.filter_map(|r| r.index(0).zip(r.index(1))).collect();
        rows.into_iter().filter_map(|(pin, at)| Some((pin, self.stack(at)?))).collect()
    }

    pub fn vias(&mut self) {
        for r in self.file.all(list::DECALS).filter(is_via) {
            let Some((_, stack)) = self.stacks(r).into_iter().next() else { continue };
            let via = ViaType { name: r.text(0, 40), stack, from: 0, to: 0 };
            self.design.vias.push(via);
        }
    }

    pub fn decals(&mut self) {
        for r in self.file.all(list::DECALS).filter(|r| !is_via(r)) {
            let mut out = Decal { name: r.text(0, 40), ..Decal::default() };
            if let Some(drawing) = self.file.of(list::DRAWINGS, r, 19) {
                out.pieces = self.pieces(drawing, Vec2::default());
                out.texts = self.texts_of(drawing, Vec2::default());
            }
            out.labels = self.labels(r.int(20));
            for p in self.file.some(list::PINS, r.index(17), r.index(18)) {
                let name = p.text(20, 16);
                let name = if name.is_empty() { (out.pins.len() + 1).to_string() } else { name };
                out.pins.push(Pin { name, at: offset(p, 0) });
            }
            out.stacks = self.stacks(r).into_iter().collect();
            self.design.decals.push(out);
        }
    }

    fn decal_name(&self, i: usize) -> Option<String> {
        self.file.get(list::DECALS, i).map(|r| r.text(0, 40))
    }

    pub fn types(&mut self) {
        if self.file.count(list::NET_PINS) > 0 {
            self.skip(word!("lists of pins that always have the same net"));
        }
        for r in self.file.all(list::TYPES) {
            let mut out = PartType { name: r.text(0, 40), ..PartType::default() };
            for i in DECALS.step_by(2).map_while(|i| r.index(i)) {
                out.decals.extend(self.decal_name(i));
            }
            out.family = r.text(4 * 49 + 1, 3);
            out.names = self.pin_names(r).collect();
            let mut pin = r.index(46).unwrap_or(usize::MAX);
            for g in self.file.some(list::GATES, r.index(45), r.index(50)) {
                let count = usize::from(u16::from_le_bytes([g.byte(0), g.byte(1)]));
                let pins = self.file.some(list::GATE_PINS, Some(pin), Some(count));
                out.gates.push(pins.map(gate_pin).collect());
                pin = pin.saturating_add(count);
            }
            self.design.types.insert(out.name.clone(), out);
        }
    }

    /// What a part type calls its pins, if it has names for them.
    pub fn pin_names(&self, kind: Record) -> impl Iterator<Item = String> + '_ {
        self.file.some(list::PIN_NAMES, kind.index(48), kind.index(11)).map(|n| n.text(0, 16))
    }

    /// Groups of parts, numbered from one.
    pub fn clusters(&mut self) {
        for (i, r) in self.file.all(list::CLUSTERS).enumerate() {
            self.design.clusters.push((r.text(4, 16), i as i64 + 1));
        }
    }

    pub fn parts(&mut self) {
        for r in self.file.all(list::PARTS) {
            let kind = self.file.of(list::TYPES, r, 18);
            let name = kind.map(|k| k.text(0, 40)).unwrap_or_default();
            let decal = r.index(19).and_then(|i| self.decal_name(i));
            let of_type = self.design.types.get(&name).map_or(&[][..], |t| &t.decals);
            let alternate = decal.as_ref().and_then(|d| of_type.iter().position(|o| o == d));
            let part = Part {
                name: r.text(0, 16),
                kind: name,
                decal: decal.filter(|_| alternate.is_none()),
                alternate: alternate.unwrap_or_default(),
                at: self.place(r.int(4), r.int(5)),
                angle: angle(r.int(6)),
                fixed: r.int(21) & 1 != 0,
                back: r.int(7) & 1 != 0,
                cluster: r.index(16).filter(|c| *c > 0).map(|c| c as i64),
                labels: self.labels(r.int(13)),
                reuse: None,
            };
            self.design.parts.push(part);
        }
    }
}

fn is_via(r: &Record) -> bool {
    r.int(KIND) & 1 != 0
}

fn gate_pin(r: Record) -> GatePin {
    let kind = match r.byte(1) {
        0 => 'U',
        k => char::from(k),
    };
    GatePin { number: r.text(2, 8), swap: i32::from(r.byte(0)), kind, name: r.text(18, 40) }
}
