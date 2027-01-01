//! Nets with their pins, tracks and vias.
//!
//! A joint is a pin, a via or a place where tracks meet. The ends of the tracks at a joint are a
//! chain, and each end knows the other end of its track. The shapes of the tracks lie in the order
//! of the first ends.

use ecad_say::word;
use super::Reader;
use super::drawings::target;
use super::file::{Record, list};
use crate::design::*;
use ecad_geom::Vec2;
use std::collections::{BTreeSet, HashMap};

/// In the flags of a track.
// Whether a drop at an end is left out.
const NO_DROP_AT_START: i32 = 0x200;
const NO_DROP_AT_END: i32 = 0x400;
const NO_TRACK: i32 = 0x1000;
const ARC: i32 = 0x100;
/// How the angle of an arc is stored.
const WHOLE: f64 = 648_000_000.0;

/// What a joint is, in the lowest bits of its flags. Others can be set too, such as 0x20 on some pins and vias.
const KIND: u8 = 7;
const PIN: u8 = 1;
const VIA: u8 = 2;
/// Ends in one joint, and joints in one place. A damaged list can go in a circle.
const MOST_ENDS: usize = 200;
/// So many pairs of ends are tried for one track.
const MOST_PAIRS: usize = 100_000;

impl Reader<'_> {
    /// A pin of a part by its number, as it is called in lists of nets.
    pub fn pin_name(&self, part: usize, number: usize) -> Option<(String, String)> {
        let r = self.file.get(list::PARTS, part)?;
        let decal = self.file.of(list::DECALS, r, 19)?;
        let pin = decal.index(17)?.checked_add(number.checked_sub(1)?)?;
        let own = self.file.get(list::PINS, pin).map(|p| p.text(20, 16)).unwrap_or_default();
        let of_type = self.file.of(list::TYPES, r, 18);
        let of_type = of_type.and_then(|t| self.pin_names(t).nth(number - 1));
        let own = of_type.filter(|n| !n.is_empty()).unwrap_or(own);
        let name = if own.is_empty() { number.to_string() } else { own };
        Some((r.text(0, 16), name))
    }

    pub fn nets(&mut self) {
        let all = self.file.all(list::NETS);
        for r in all {
            let mut net = Net { name: super::net_name(r), ..Net::default() };
            let mut seen = BTreeSet::new();
            let mut next = r.index(7);
            let most = self.file.count(list::LINKS);
            for _ in 0..r.index(4).unwrap_or_default().min(most) {
                let Some(link) = next.and_then(|i| self.file.get(list::LINKS, i)) else { break };
                for (part, pin) in [(6, 8), (7, 9)] {
                    let place = link.index(part).zip(link.index(pin));
                    let Some((part, pin)) = place.filter(|p| seen.insert(*p)) else { continue };
                    net.pins.extend(self.pin_name(part, pin));
                }
                next = link.index(12);
            }
            self.design.nets.push(net);
        }
    }

    pub fn tracks(&mut self) {
        // The ends are known by where they lay in memory, in rising order.
        let mut places = BTreeSet::new();
        let mut layers = HashMap::new();
        let mut at = 0;
        for (i, r) in self.file.all(list::LAYER_ENDS).enumerate() {
            let count = r.index(0).unwrap_or_default();
            for e in self.file.some(list::ENDS_ON_LAYERS, Some(at), Some(count)) {
                places.insert(e.int(0));
                layers.insert(e.int(0), i as i32 + 1);
            }
            at = at.saturating_add(count);
        }
        let ends = self.file.count(list::ENDS);
        places.extend(self.file.all(list::JOINTS).map(|j| j.int(2)));
        places.extend(self.file.all(list::ENDS).flat_map(|e| [e.int(0), e.int(1)]));
        places.remove(&0);
        let mut places: Vec<i32> = places.into_iter().collect();
        // An end that nobody names leaves a gap of twice the usual step.
        let step = places.windows(2).map(|w| w[1].wrapping_sub(w[0])).min().unwrap_or(1);
        let mut i = 1;
        while places.len() < ends && i < places.len() {
            if places[i].wrapping_sub(places[i - 1]) == 2 * step {
                places.insert(i, places[i - 1].wrapping_add(step));
            }
            i += 1;
        }
        let numbers: HashMap<i32, usize> = places.iter().enumerate().map(|(i, p)| (*p, i)).collect();

        // Which joints lie at a place, and the ends there.
        let nets = self.nets_of_pins();
        let mut joints: HashMap<(i32, i32), Vec<Joint>> = HashMap::new();
        for r in self.file.all(list::JOINTS) {
            let kind = r.byte(32) & KIND;
            let (of, index) = target(r.int(if kind == PIN { 6 } else { 7 }));
            let net = match (kind, of) {
                (PIN, list::PARTS) => r.index(7).and_then(|p| nets.get(&(index, p))).copied(),
                (_, list::NETS) => Some(index),
                _ => None,
            };
            let mut ends = Vec::new();
            let mut next = r.int(2);
            while let Some(i) = numbers.get(&next).filter(|_| ends.len() < MOST_ENDS) {
                let Some(e) = self.file.get(list::ENDS, *i) else { break };
                let far = numbers.get(&e.int(1)).copied();
                ends.push(End { number: *i, far, layer: layers.get(&next).copied() });
                next = e.int(0);
            }
            let here = joints.entry((r.int(0), r.int(1))).or_default();
            if here.len() < MOST_ENDS {
                here.push(Joint { net, ends });
            }
            if let (VIA, Some(net)) = (kind, net) {
                let (_, decal) = target(r.int(6));
                let via = self.file.get(list::DECALS, decal).map(|d| d.text(0, 40));
                let at = self.place(r.int(0), r.int(1));
                if let Some(net) = self.design.nets.get_mut(net) {
                    net.routes.push(vec![Point { via, ..point(at, LAST, 0.0) }]);
                }
            }
        }

        let mut at = 0_usize;
        let mut used = BTreeSet::new();
        for t in self.file.all(list::TRACKS) {
            let count = t.index(5).unwrap_or_default();
            let rows: Vec<Record> = self.file.some(list::TRACK_POINTS, Some(at), Some(count)).collect();
            at = at.saturating_add(count);
            let flags = t.int(4);
            if flags & NO_TRACK != 0 || rows.is_empty() {
                continue;
            }
            // The two ways that the rows can be meant: along x or along y.
            let found = [false, true].into_iter().find_map(|turned| {
                let turn = |(a, b): (i32, i32)| if turned { (b, a) } else { (a, b) };
                let start = turn((rows[0].int(1), rows[0].int(0)));
                let last = rows[rows.len() - 1];
                let end = turn((last.int(1), last.int(2)));
                let (one, two) = (joints.get(&start)?, joints.get(&end)?);
                let (net, layer, number) = one
                    .iter()
                    .flat_map(|a| two.iter().map(move |b| (a, b)))
                    .filter(|(a, b)| a.net == b.net || a.net.is_none() || b.net.is_none())
                    .flat_map(|(a, b)| {
                        a.ends.iter().flat_map(move |e| b.ends.iter().map(move |f| (a, b, e, f)))
                    })
                    .take(MOST_PAIRS)
                    .filter(|(_, _, e, f)| {
                        e.number != f.number && e.layer.is_some() && e.layer == f.layer && e.meets(f)
                    })
                    .map(|(a, b, e, f)| (a.net.or(b.net), e.layer, e.number.min(f.number)))
                    .find(|(_, l, n)| !used.contains(&(*n, start, end, *l)))?;
                used.insert((number, start, end, layer));
                Some((turned, net?, layer?))
            });
            let Some((turned, net, layer)) = found else {
                self.skip(word!("tracks without a net"));
                continue;
            };
            // Half of the half.
            let width = super::length(t.int(1)) * 4.0;
            let place = |a: i32, b: i32| if turned { self.place(b, a) } else { self.place(a, b) };
            let mut points = Vec::new();
            if flags & ARC != 0 && rows.len() == 4 {
                let (low, high) = (rows[1], rows[2]);
                let (a, b) = (place(low.int(1), low.int(0)), place(high.int(1), high.int(0)));
                let center = (a + b).scaled(0.5);
                let from = place(rows[0].int(1), rows[0].int(0));
                let to = place(rows[3].int(1), rows[3].int(2));
                let sweep = f64::from(high.int(2)) / WHOLE * std::f64::consts::TAU;
                let turned = |by: f64| {
                    let (sin, cos) = by.sin_cos();
                    let d = from - center;
                    let at = Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
                    (center + at - to).length()
                };
                points.push(point(from, layer, width));
                let left = turned(sweep) <= turned(-sweep);
                let left = if left { sweep > 0.0 } else { sweep < 0.0 };
                points.push(Point { center: Some(left), ..point(center, layer, width) });
                points.push(point(to, layer, width));
            } else {
                for r in &rows {
                    for y in [r.int(0), r.int(2)] {
                        let at = place(r.int(1), y);
                        if points.last().is_none_or(|p: &Point| p.at != at) {
                            points.push(point(at, layer, width));
                        }
                    }
                }
            }
            let last = points.len() - 1;
            if flags & NO_DROP_AT_START == 0 {
                points[0].drops.1 = Some(drop(t.int(7)));
            }
            if flags & NO_DROP_AT_END == 0 {
                points[last].drops.0 = Some(drop(t.int(8)));
            }
            points[last].layer = LAST;
            if let Some(net) = self.design.nets.get_mut(net) {
                net.routes.push(points);
            }
        }
    }

    /// The net of each pin, by the part and the number.
    fn nets_of_pins(&self) -> HashMap<(usize, usize), usize> {
        let mut out = HashMap::new();
        for (i, r) in self.file.all(list::NETS).enumerate() {
            let mut next = r.index(7);
            for _ in 0..r.index(4).unwrap_or_default().min(self.file.count(list::LINKS)) {
                let Some(link) = next.and_then(|i| self.file.get(list::LINKS, i)) else { break };
                for (part, pin) in [(6, 8), (7, 9)] {
                    if let Some(place) = link.index(part).zip(link.index(pin)) {
                        out.insert(place, i);
                    }
                }
                next = link.index(12);
            }
        }
        out
    }
}

struct Joint {
    net: Option<usize>,
    ends: Vec<End>,
}

struct End {
    number: usize,
    /// The other end of the track, or of the row of tracks that this joint is in.
    far: Option<usize>,
    layer: Option<i32>,
}

impl End {
    fn meets(&self, o: &End) -> bool {
        self.far == Some(o.number) || o.far == Some(self.number) || self.far == o.far
    }
}

fn point(at: ecad_geom::Vec2, layer: i32, width: f64) -> Point {
    Point {
        at,
        layer,
        width,
        center: None,
        via: None,
        fixed: false,
        glued: false,
        drops: (None, None),
        jumper: None,
        reuse: None,
    }
}

/// Width and length in ten bits each.
fn drop(packed: i32) -> Drop {
    let part = |at: i32| f64::from(packed >> at & 0x1ff);
    Drop { width: part(0), length: part(10) }
}
