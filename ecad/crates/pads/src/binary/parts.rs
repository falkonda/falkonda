//! Pads, footprints, part types and parts.

use super::file::{Record, list};
use super::{Reader, angle, length, offset};
use crate::design::*;
use ecad_geom::Vec2;

/// Footprints that are vias say so here.
const IS_VIA: usize = 23;
/// How many footprints a part type can have.
const DECALS: std::ops::Range<usize> = 14..45;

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
        let form = self.form(packed[1], length(r.int(2)), length(r.int(3)), corner, turned);
        Copper { layer: i32::from(packed[0] as i8), size: length(r.int(0)), form }
    }

    fn copper_row(&mut self, r: Record, packed: [u8; 4]) -> Copper {
        let old = usize::from(r.0.len() < 24);
        let corner = if old == 0 { length(r.int(3)) } else { 0.0 };
        let form = self.form(
            packed[1],
            length(r.int(1)),
            length(r.int(2)),
            corner,
            angle(r.int(4 - old)),
        );
        Copper { layer: i32::from(packed[0] as i8), size: length(r.int(0)), form }
    }

    fn form(&mut self, code: u8, long: f64, offset: f64, corner: f64, angle: f64) -> Form {
        match code {
            1 => Form::Finger { round: false, angle, length: long, offset, corner },
            2 => Form::Round,
            3 => Form::Square { corner },
            other => {
                self.skip(&format!("pads of the shape {other}"));
                Form::Odd
            }
        }
    }

    /// The stacks of a footprint, by the pin they are for.
    fn stacks(&mut self, r: Record) -> Vec<(usize, Stack)> {
        let rows = self.file.some(list::PIN_STACKS, r.index(11), r.index(22));
        let rows: Vec<_> = rows.filter_map(|r| r.index(0).zip(r.index(1))).collect();
        rows.into_iter().filter_map(|(pin, at)| Some((pin, self.stack(at)?))).collect()
    }

    pub fn vias(&mut self) {
        for r in self.file.all(list::DECALS).filter(|r| r.int(IS_VIA) == 1) {
            let Some((_, stack)) = self.stacks(r).into_iter().next() else { continue };
            let via = ViaType { name: r.text(0, 40), stack, from: 0, to: 0 };
            self.design.vias.push(via);
        }
    }

    pub fn decals(&mut self) {
        for r in self.file.all(list::DECALS).filter(|r| r.int(IS_VIA) != 1) {
            let mut out = Decal { name: r.text(0, 40), ..Decal::default() };
            if let Some(drawing) = self.file.of(list::DRAWINGS, r, 19) {
                out.pieces = self.pieces(drawing, Vec2::default());
                let texts = self.file.some(list::TEXTS, drawing.index(21), drawing.index(22));
                out.texts = texts.map(|t| self.text(t, Vec2::default())).collect();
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
        for r in self.file.all(list::TYPES) {
            let mut out = PartType { name: r.text(0, 40), ..PartType::default() };
            for i in DECALS.map_while(|i| r.index(i)) {
                if let Some(name) = self.decal_name(i).filter(|n| !out.decals.contains(n)) {
                    out.decals.push(name);
                }
            }
            out.family = r.text(4 * 49 + 1, 3);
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
                cluster: r.index(23).map(|c| c as i64),
                labels: self.labels(r.int(13)),
                reuse: None,
            };
            self.design.parts.push(part);
        }
    }
}

fn gate_pin(r: Record) -> GatePin {
    let kind = match r.byte(1) {
        0 => 'U',
        k => char::from(k),
    };
    GatePin { number: r.text(2, 8), swap: i32::from(r.byte(0)), kind, name: r.text(18, 40) }
}
