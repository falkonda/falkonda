//! Parts as rectangles that can be put anywhere.

use crate::maze::Shape;
use ecad_board::{Board, Layer, NetId, PadKind};
use ecad_geom::{Angle, MM, Pt, Rect, Vec2};
use ecad_poly::PolySet;
use ecad_shape::closed::courtyard;

pub fn mm(p: Pt) -> Vec2 {
    p.vec().scaled(1.0 / f64::from(MM))
}

#[derive(Clone, Debug)]
pub struct Pin {
    /// 0 without a net.
    pub net: u32,
    at: Vec2,
    half: [f64; 2],
    turned: f64,
    /// So much room is around it besides what all copper keeps, as for the head of a screw on metal.
    room: f64,
}

/// A part that is not turned, seen from its origin.
#[derive(Clone, Debug)]
pub struct Body {
    pub pins: Vec<Pin>,
    /// The room it needs: from its origin to the middle of that, and half its sides.
    middle: Vec2,
    half: [f64; 2],
}

/// Where a part is: its origin and its angle in degrees, as KiCad counts it.
pub type Pose = (Vec2, f64);

pub fn turned(v: Vec2, angle: f64) -> Vec2 {
    v.rotated(Angle(angle))
}

impl Body {
    pub fn of(board: &Board, i: usize) -> Body {
        let f = &board.footprints[i];
        let own = f.transform.rotate.0;
        let local = |p: Pt| mm(f.transform.invert(p));
        let pads = f.pads.iter().filter(|p| p.layers.contains(Layer::F_CU) || p.kind == PadKind::Mechanical);
        let on_metal = ecad_board::is_on_metal(&board.doc);
        let room = |p: &ecad_board::Pad| {
            let hole = p.drill.as_ref().filter(|_| on_metal && p.kind == PadKind::Mechanical)?;
            Some(ecad_board::metal_hole_room(f64::from(hole.size.x.min(hole.size.y)) / f64::from(MM)))
        };
        let pins: Vec<Pin> = pads.map(|p| {
            let copper = p.stack.on(Layer::F_CU);
            let half = mm(copper.size).scaled(0.5);
            Pin { net: p.net.0, at: local(ecad_shape::item::pad_center(p, copper)), half: [half.x, half.y], turned: p.angle.0 - own, room: room(p).unwrap_or(0.0) }
        }).collect();
        let yard = courtyard(f, if f.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD }).area;
        let corners: Vec<Pt> = yard.rings().flatten().map(|p| f.transform.invert(*p)).collect();
        let r = if corners.is_empty() {
            let far = |p: &Pin| (p.half[0].hypot(p.half[1]) * f64::from(MM)) as i32;
            pins.iter().fold(Rect::EMPTY, |r, p| r.union(Rect::of([p.at.scaled(f64::from(MM)).round()]).grown(far(p))))
        } else {
            Rect::of(corners)
        };
        if r.is_empty() {
            return Body { pins, middle: Vec2::default(), half: [0.0; 2] };
        }
        let (min, max) = (mm(r.min), mm(r.max));
        Body { pins, middle: (min + max).scaled(0.5), half: [(max.x - min.x) / 2.0, (max.y - min.y) / 2.0] }
    }

    pub fn pose(board: &Board, i: usize) -> Pose {
        let t = &board.footprints[i].transform;
        (mm(t.translate), t.rotate.0)
    }

    /// Where its origin has to be for its room to have this middle.
    pub fn around(&self, middle: Vec2, angle: f64) -> Pose {
        (middle - turned(self.middle, angle), angle)
    }

    pub fn pads(&self, (at, angle): Pose) -> impl Iterator<Item = (u32, Shape)> + '_ {
        self.pins.iter().map(move |p| {
            let way = turned(Vec2::new(1.0, 0.0), angle + p.turned);
            (p.net, Shape::Box { at: at + turned(p.at, angle), half: p.half, way })
        })
    }

    pub fn size(&self) -> f64 {
        4.0 * self.half[0] * self.half[1]
    }

    pub fn longest(&self) -> f64 {
        2.0 * self.half[0].max(self.half[1])
    }

    /// Places around its holes that copper does not come to, if it keeps this far from everything by itself.
    pub fn heads(&self, (at, angle): Pose, clearance: f64) -> impl Iterator<Item = Shape> + '_ {
        self.pins.iter().filter(|p| p.room > 0.0).map(move |p| {
            let a = at + turned(p.at, angle);
            Shape::Line { a, b: a, half: p.half[0].max(p.half[1]) + (p.room - clearance).max(0.0) }
        })
    }

    /// The middle of a light, and the way from its first pad to the others in degrees.
    pub fn way(&self, pose: Pose) -> Option<(Vec2, f64)> {
        let mut pads = self.pads(pose);
        let first = pads.next()?;
        let to = pads.find(|p| p.0 != first.0)?.1.middle() - first.1.middle();
        Some((self.yard(pose, 0.0).into_iter().fold(Vec2::default(), |a, b| a + b.scaled(0.25)), (-to.y).atan2(to.x).to_degrees()))
    }

    /// The corners of its room, and so much more on each side.
    pub fn yard(&self, (at, angle): Pose, more: f64) -> [Vec2; 4] {
        let [x, y] = self.half.map(|h| h + more);
        [[-x, -y], [x, -y], [x, y], [-x, y]].map(|[x, y]| at + turned(self.middle + Vec2::new(x, y), angle))
    }
}

/// Whether two rectangles share a place.
pub fn hits(a: &[Vec2; 4], b: &[Vec2; 4]) -> bool {
    let apart = |s: &[Vec2; 4], o: &[Vec2; 4]| (0..2).any(|k| {
        let way = s[k + 1] - s[k];
        let span = |q: &[Vec2; 4]| q.iter().map(|p| p.dot(way)).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        let ((a, b), (c, d)) = (span(s), span(o));
        b <= c || d <= a
    });
    !apart(a, b) && !apart(b, a)
}

/// Whether a rectangle lies on the board as a whole.
pub fn is_on(area: &PolySet, yard: &[Vec2; 4]) -> bool {
    let is_in = |p: Vec2| area.contains(p.scaled(f64::from(MM)).round());
    (0..4).all(|k| (0..8).all(|t| is_in(yard[k] + (yard[(k + 1) % 4] - yard[k]).scaled(f64::from(t) / 8.0))))
}

/// The gap between the two pads of a light, across the way of the current. No track of others goes through there.
pub fn gap(body: &Body, pose: Pose) -> Option<Shape> {
    let nets: std::collections::BTreeSet<u32> = body.pins.iter().map(|p| p.net).collect();
    (nets.len() > 1).then_some(())?;
    let pads: Vec<(u32, Shape)> = body.pads(pose).collect();
    let (first, last) = (pads.first()?, pads.iter().find(|p| p.0 != pads[0].0)?);
    let (a, b) = (first.1.middle(), last.1.middle());
    let way = (b - a).scaled(1.0 / (b - a).length().max(1e-6));
    let edge = |s: &Shape, to: Vec2| match *s {
        Shape::Box { at, half, way: w } => {
            let far = (half[0] * w.dot(to)).abs() + (half[1] * w.cross(to)).abs();
            at + to.scaled(far)
        }
        Shape::Line { a, .. } => a,
    };
    let middle = (edge(&first.1, way) + edge(&last.1, way.scaled(-1.0))).scaled(0.5);
    let across = Vec2::new(-way.y, way.x).scaled(body.half[0].min(body.half[1]));
    Some(Shape::Line { a: middle - across, b: middle + across, half: 0.0 })
}

pub fn is_net(net: u32) -> bool {
    net != NetId::NONE.0
}

/// The middle of the gap between the pads of a light on a board.
pub fn between(board: &Board, i: usize) -> Option<Vec2> {
    gap(&Body::of(board, i), Body::pose(board, i)).map(|s| s.middle())
}
