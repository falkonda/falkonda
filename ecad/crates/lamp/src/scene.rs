//! All that a way on a board of lights has to know: pads, edges, and the order in which nets are laid.

use crate::bands::Crowd;
use crate::body::{Body, Pose, gap, is_net, mm};
use crate::grid::{Frame, Grid};
use crate::maze::{Shape, Task};
use ecad_board::{Board, NetId};
use ecad_geom::{MM, Vec2};
use ecad_poly::PolySet;
use ecad_roles::{NetKind, Roles};
use ecad_rules::{Rules, Size};
use ecad_shape::Places;
use std::collections::BTreeMap;

/// Distances of a board in millimetres.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub clearance: f64,
    pub width: f64,
    pub edge: f64,
}

impl Rule {
    pub fn of(board: &Board) -> Rule {
        let rules = Rules::load(board, &Places::new(board));
        let setup = &rules.settings.setup;
        let mm = |v: i32| f64::from(v) / f64::from(MM);
        let all = |size: Size, least: i32| (0..board.nets.len()).filter_map(|n| rules.net_class(NetId(n as u32)).get(size)).fold(least, i32::max);
        // As the rules for boards on metal have it, which are written to their file later.
        let least = if ecad_board::is_on_metal(&board.doc) { (ecad_board::METAL_EDGE * f64::from(MM)).round() as i32 } else { 0 };
        // Copper areas keep a little more away from each other, and tracks are to lie in their own.
        Rule { clearance: mm(all(Size::Clearance, setup.clearance.max(200_000))), width: mm(all(Size::TrackWidth, setup.track_width.max(200_000)).min(400_000)), edge: mm(setup.edge_clearance.max(least)) }
    }
}

/// A part and where it is.
pub struct Item<'a> {
    pub body: &'a Body,
    pub pose: Pose,
    /// One of the lights of the pattern.
    pub is_light: bool,
}

/// What is to be joined on a board with these parts. With `ground` that is joined on this layer, too.
pub fn task(items: &[Item], area: &PolySet, frame: Frame, rule: Rule, roles: &Roles, ground: bool, step: f64) -> Task {
    let (mut pins, mut blocks) = (Vec::new(), Vec::new());
    // How many pads of lights and of other parts each net has.
    let mut nets: BTreeMap<u32, [usize; 2]> = BTreeMap::new();
    for item in items {
        for (net, shape) in item.body.pads(item.pose) {
            if is_net(net) {
                nets.entry(net).or_default()[usize::from(!item.is_light)] += 1;
                pins.push((net, shape));
            } else {
                blocks.push(shape);
            }
        }
        blocks.extend(item.body.heads(item.pose, rule.clearance));
        blocks.extend(gap(item.body, item.pose).filter(|_| item.is_light));
    }
    for e in area.rings().flat_map(|r| ecad_poly::edges(r)) {
        blocks.push(Shape::Line { a: mm(e.a), b: mm(e.b), half: (rule.edge - rule.clearance).max(0.0) });
    }
    let kind = |n: u32| roles.kind(NetId(n));
    nets.retain(|n, c| c[0] + c[1] > 1 && (ground || kind(*n) != NetKind::Ground));
    let count = |n: &u32| nets[n][0] + nets[n][1];
    // From one light to the next first: these are arcs and straight lines that everything else goes around.
    let mut order: Vec<u32> = nets.keys().copied().collect();
    let rank = |n: &u32| match (nets[n], kind(*n)) {
        ([_, 0], NetKind::Signal | NetKind::None) => 0,
        (_, NetKind::Signal | NetKind::None) => 1,
        (_, NetKind::Ground) => 2,
        (_, NetKind::Supply) => 3,
    };
    order.sort_by_key(|n| (rank(n), count(n), *n));
    let firm = order.iter().filter(|n| rank(n) == 0).count();
    let b = area.bounds();
    let grid = Grid::new(frame, mm(b.min), mm(b.max), step);
    let ways = items.iter().filter(|i| i.is_light).filter_map(|i| i.body.way(i.pose));
    let crowd = Crowd::of(frame, &ways.collect::<Vec<_>>());
    let price = (0..grid.len()).map(|i| crowd.price(grid.at(i))).collect();
    Task { grid, pins, blocks, clearance: rule.clearance, width: rule.width, nets: order, firm, price }
}

/// How the lights lie: around the middle of a round board, or along its sides. `None` if neither says enough.
pub fn frame_of(area: &PolySet, lights: &[(Vec2, f64)]) -> Option<Frame> {
    let off = |a: f64, by: f64| {
        let r = a.rem_euclid(by);
        r.min(by - r)
    };
    let most = |n: usize| 10 * n >= 9 * lights.len();
    if let [p] = &area.polygons[..] && let Some((_, middle)) = ecad_pattern::round(&p.outline) {
        let is_around = |(at, way): &&(Vec2, f64)| {
            let d = *at - middle;
            d.length() < 1.0 || off((-d.y).atan2(d.x).to_degrees() - way + 90.0, 180.0) < 5.0
        };
        if most(lights.iter().filter(is_around).count()) {
            return Some(Frame::Round(middle));
        }
    }
    most(lights.iter().filter(|l| off(l.1, 90.0) < 1.0).count()).then_some(Frame::Flat)
}
