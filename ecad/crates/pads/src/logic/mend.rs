//! Pulsonix writes schematics in the format of PADS, but not always which of the drawings of a part
//! it shows and how that is turned. The wires tell, because each says where its pins are.

use super::design::*;
use ecad_geom::{Pt, pt};
use std::collections::BTreeMap;

/// Places are rounded, so they can be off by this many mils.
const NEAR: i32 = 2;

fn is_near(a: Pt, b: Pt) -> bool {
    (a.x - b.x).abs() <= NEAR && (a.y - b.y).abs() <= NEAR
}

/// Drawings of the same part upright and lying have names that end like this.
fn base(name: &str) -> &str {
    name.strip_suffix("-H").or(name.strip_suffix("-V")).unwrap_or(name)
}

pub fn mend(d: &mut Design) {
    for at in 0..d.sheets.len() {
        // Where wires end, by the part and by the place of the pin in its gate.
        let mut ends: BTreeMap<usize, Vec<(usize, Pt)>> = BTreeMap::new();
        let mut lines: Vec<(usize, usize, bool, usize, usize)> = Vec::new();
        for (n, net) in d.sheets[at].nets.iter().enumerate() {
            for (w, way) in net.ways.iter().enumerate() {
                for (end, first) in [(&way.ends[0], true), (&way.ends[1], false)] {
                    let place = if first { way.corners.first() } else { way.corners.last() };
                    let Some((part, number)) = d.find_part(&d.sheets[at], end) else { continue };
                    let Some((kind, gate)) = d.gate(&d.sheets[at].parts[part]) else { continue };
                    let pin = gate.pins.iter().position(|p| p.number == number);
                    let pin = if kind.role == Role::Connector { Some(0) } else { pin };
                    let Some((pin, place)) = pin.zip(place) else { continue };
                    ends.entry(part).or_default().push((pin, *place));
                    lines.push((n, w, first, part, pin));
                }
            }
        }
        for (part, ends) in &ends {
            let own = &d.sheets[at].parts[*part];
            let fits = |drawing: &Drawing, stand: Stand| {
                ends.iter().all(|(pin, place)| {
                    let t = drawing.pins.get(*pin);
                    t.is_some_and(|t| is_near(stand.apply(t.stand.at), *place))
                })
            };
            if d.drawing(own).is_some_and(|x| fits(x, own.stand)) {
                continue;
            }
            let Some((_, gate)) = d.gate(own) else { continue };
            let Some(variant) = gate.variants.get(own.variant) else { continue };
            let alike = |x: &&Drawing| {
                base(&x.name) == base(&variant.drawing) && x.pins.len() == gate.pins.len()
            };
            let mut found = None;
            // As little as possible is changed: the drawing, then how it is turned.
            let ways = [own.stand].into_iter().chain([0, 1, 2, 3].into_iter().flat_map(|mirror| {
                [0, 90].map(|angle| Stand { mirror, angle, ..own.stand })
            }));
            for stand in ways {
                for x in d.drawings.values().filter(alike) {
                    let Some(t) = x.pins.get(ends[0].0) else { continue };
                    let to = ends[0].1 - stand.turn(t.stand.at);
                    let kept = if is_near(to, stand.at) { stand.at } else { to };
                    let stand = Stand { at: kept, ..stand };
                    if found.is_none() && fits(x, stand) {
                        found = Some((x.name.clone(), stand));
                    }
                }
            }
            let Some((name, stand)) = found else { continue };
            let (kind, letters) = (own.kind.clone(), own.name.clone());
            let gate = d.gate_of(&kind, &letters);
            let Some(gate) = gate.and_then(|g| d.types.get_mut(&kind)?.gates.get_mut(g)) else {
                continue;
            };
            let variant = gate.variants.iter().position(|v| v.drawing == name);
            let variant = variant.unwrap_or_else(|| {
                gate.variants.push(Variant { drawing: name, ..Variant::default() });
                gate.variants.len() - 1
            });
            let own = &mut d.sheets[at].parts[*part];
            (own.variant, own.stand) = (variant, stand);
        }
        // Wires end exactly at their pins.
        for (net, way, first, part, pin) in lines {
            let own = &d.sheets[at].parts[part];
            let place = d.drawing(own).and_then(|x| x.pins.get(pin));
            let Some(to) = place.map(|t| own.stand.apply(t.stand.at)) else { continue };
            let corners = &mut d.sheets[at].nets[net].ways[way].corners;
            let count = corners.len();
            let (end, next) = if first { (0, 1) } else { (count - 1, count.wrapping_sub(2)) };
            let from = corners[end];
            if from == to || !is_near(from, to) {
                continue;
            }
            corners[end] = to;
            if count > 2 {
                // The line to it stays straight.
                let next = &mut corners[next];
                *next = match (next.x == from.x, next.y == from.y) {
                    (true, false) => pt(to.x, next.y),
                    (false, true) => pt(next.x, to.y),
                    _ => *next,
                };
            }
        }
    }
    // What is named but not there is a mistake of the other program if nothing is left that shows it.
    for t in d.types.values_mut() {
        for g in &mut t.gates {
            let there = |v: &Variant| d.drawings.contains_key(&v.drawing);
            if g.variants.len() > 1 && !there(&g.variants[0]) && g.variants.iter().skip(1).any(there) {
                let name = g.variants[1..].iter().find(|v| there(v)).map(|v| v.drawing.clone());
                g.variants[0].drawing = name.unwrap_or_default();
            }
        }
    }
}
