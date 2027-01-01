//! Pads: their copper, their holes, and how a plane reaches them.

use crate::read::{Kind, Thing};
use crate::{far, place};
use ecad_geom::{Angle, Nm, Pt, Rect, pt};
use ecad_import::board::*;

/// How far off places are, as the file has them with few digits.
const LOOSE: f64 = 1_000.0;

/// The direction from one place to another. Those along the axes are meant to be so.
pub fn along(a: Pt, b: Pt) -> Angle {
    let turn = f64::from(a.y - b.y).atan2(f64::from(b.x - a.x)).to_degrees().rem_euclid(180.0);
    let straight = (turn / 45.0).round() * 45.0;
    Angle(if (turn - straight).abs() < 0.1 { straight } else { (turn * 100.0).round() / 100.0 } % 180.0)
}

/// The copper of a pad, how it is turned, and where its middle is.
pub fn copper(t: &Thing) -> (Copper, Angle, Pt) {
    let corners: Vec<Pt> = t.points.iter().map(|p| place(*p)).collect();
    // The sizes in the file are exact, the places are not.
    let known = if t.kind == Kind::Pad { [far(t.outer) * 2, far(t.outer) * 4] } else { [far(t.outer), far(t.inner)] };
    let exact = |v: f64| known.into_iter().find(|k| (f64::from(*k) - v).abs() < LOOSE).unwrap_or(v.round() as Nm);
    let made = |shape, size| Copper { shape, size, offset: Pt::default() };
    let at = if t.kind == Kind::Pad { place((t.x, t.y)) } else { middle(&corners) };
    let across = far(t.outer) * 2;
    match corners[..] {
        [a, b] if t.shape > 3 => (made(PadShape::Oval, pt(exact(a.distance(b)) + across, across)), along(a, b), at),
        [a, b, c, _] => (made(PadShape::Rect, pt(exact(a.distance(b)), exact(b.distance(c)))), along(a, b), middle(&corners)),
        // Every other side is one of the cut-off corners.
        [_, b, c, ..] if corners.len() == 8 => {
            let turn = along(b, c);
            let (w, h) = Rect::of(corners.iter().map(|p| (*p - at).rotated(-turn))).size();
            let size = pt(exact(w as f64), exact(h as f64));
            let cut = (f64::from(size.x) - b.distance(c)) / 2.0 / f64::from(size.x.min(size.y).max(1));
            let all = ecad_import::board::Corners { top_left: true, top_right: true, bottom_left: true, bottom_right: true };
            (made(PadShape::Chamfered { radius: 0.0, chamfer: cut.clamp(0.0, 0.5), corners: all }, size), turn, at)
        }
        _ => (made(PadShape::Circle, pt(across, across)), Angle::ZERO, at),
    }
}

fn middle(all: &[Pt]) -> Pt {
    let sum = all.iter().fold((0i64, 0i64), |s, p| (s.0 + i64::from(p.x), s.1 + i64::from(p.y)));
    let n = all.len().max(1) as i64;
    pt((sum.0 / n) as Nm, (sum.1 / n) as Nm)
}

/// The directions of the spokes on a layer, in steps of 45 degrees.
pub fn spokes(t: &Thing, layer: usize) -> impl Iterator<Item = f64> + use<> {
    let all = t.spokes[if t.kind == Kind::Pad { layer.min(3) } else { 0 }];
    (0..8).filter(move |i| all >> i & 1 == 1).map(|i| f64::from(i) * 45.0)
}

/// A pad in its place on the board. `copper_layers` are those the board has.
pub fn pad(t: &Thing, number: &str, copper_layers: &LayerSet) -> Pad {
    let (copper, angle, position) = copper(t);
    let own = crate::layer(t.layer).filter(|l| l.is_copper()).unwrap_or(Layer::F_CU);
    let is_back = own == Layer::B_CU;
    let (mask, paste) = if is_back { (Layer::B_MASK, Layer::B_PASTE) } else { (Layer::F_MASK, Layer::F_PASTE) };
    let mut layers: Vec<Layer> = vec![own];
    let least = copper.size.x.min(copper.size.y);
    let mut out = Pad { copper: Stack::Same(copper), angle, ..Pad::smd(number, position, Pt::default(), LayerSet::default()) };
    let hole = far(t.inner) * 2;
    if t.kind == Kind::Pad && hole > 0 {
        out.hole = Some(Hole { size: pt(hole, hole), slot: false });
        out.kind = PadKind::ThroughHole;
        if hole >= least {
            // Nothing is left of the copper.
            out.kind = PadKind::Mechanical;
            out.number = String::new();
            out.copper = Stack::Same(Copper { shape: PadShape::Circle, size: pt(hole, hole), offset: Pt::default() });
            layers.clear();
        }
        if t.is_plated || out.kind == PadKind::Mechanical {
            layers.extend(copper_layers.iter());
        }
        if t.is_open {
            layers.extend([Layer::F_MASK, Layer::B_MASK]);
        }
    } else {
        // What has no hole in the round kind is a place for a wire or a probe, without paste.
        layers.extend([mask].into_iter().filter(|_| t.is_open));
        layers.extend([paste].into_iter().filter(|_| t.kind == Kind::Flat && t.is_open));
    }
    out.layers = layers.into_iter().collect();
    if t.first {
        let first = spokes(t, usize::from(is_back)).next().unwrap_or(0.0);
        out.connect = Some(Connect::Thermal);
        out.thermal = Some(Thermal { gap: far(f64::from(t.apart)), spoke: far(f64::from(t.width)).max(100_000), angle: Angle(first % 90.0) });
    }
    out
}
