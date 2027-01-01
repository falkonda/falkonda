//! Lays the tracks of a board of lights whose parts have their places.

use crate::body::Body;
use crate::grid::{Frame, Grid};
use crate::maze::Way;
use crate::scene::{Item, Rule, frame_of, task};
use ecad_board::{Board, EditError, Layer, NetId, is_on_metal};
use ecad_geom::{MM, Pt, format_mm};
use ecad_roles::Roles;
use ecad_shape::closed::board_area;
use std::f64::consts::PI;

const FINE: f64 = 0.1;
/// On larger boards the steps are larger, so that there are no more places than this.
const MOST: f64 = 900_000.0;
/// Boards with more nets than this besides those from light to light are no simple lamps. Their other nets are left to the router.
const NETS: usize = 24;

/// What of a board was laid.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Laid {
    pub tracks: usize,
    /// Nets that found no way here.
    pub open: usize,
}

/// Lays tracks for lights that stand in rings, rows or a grid: true arcs and straight lines. Only on a board without tracks,
/// and only where the lights run in strings.
pub fn lay_lights(board: &mut Board, roles: &Roles) -> Result<Laid, EditError> {
    let groups = ecad_pattern::groups(board, roles, &|_| false);
    let Some(group) = groups.iter().max_by_key(|g| g.parts.len()).filter(|g| g.strings.iter().any(|s| *s > 1) && board.tracks.is_empty()) else {
        return Ok(Laid::default());
    };
    let closed = board_area(board, 10_000);
    if !closed.is_good || closed.area.is_empty() || group.parts.iter().any(|&i| board.footprints[i].side != Layer::F_CU) {
        return Ok(Laid::default());
    }
    let own = group.own.unwrap_or(0.0);
    let lights: Vec<_> = group.parts.iter().map(|&i| Body::pose(board, i)).map(|(at, angle)| (at, angle + own)).collect();
    let Some(frame) = frame_of(&closed.area, &lights) else { return Ok(Laid::default()) };
    let bodies: Vec<Body> = (0..board.footprints.len()).map(|i| Body::of(board, i)).collect();
    let items: Vec<Item> = bodies.iter().enumerate().map(|(i, body)| Item { body, pose: Body::pose(board, i), is_light: group.parts.contains(&i) }).collect();
    let size = closed.area.area().abs() / f64::from(MM).powi(2);
    let mut task = task(&items, &closed.area, frame, Rule::of(board), roles, is_on_metal(&board.doc), FINE.max((size / MOST).sqrt()));
    if task.nets.len() - task.firm > NETS {
        task.nets.truncate(task.firm);
    }
    let found = task.solve();
    let names = board.nets.clone();
    let mut tracks = 0;
    board.edit("Lay the tracks of the lights", |e| {
        for way in &found.ways {
            for text in texts(&task.grid, way) {
                let node = e.add(&text)?;
                e.set_net(node, &names[NetId(way.net).0 as usize])?;
                tracks += 1;
            }
        }
        Ok(())
    })?;
    Ok(Laid { tracks, open: found.open.len() })
}

/// A way as it stands in the file.
fn texts(grid: &Grid, way: &Way) -> Vec<String> {
    let nm = |p: [f64; 2]| grid.frame.at(p).scaled(f64::from(MM)).round();
    let xy = |p: Pt| format!("{} {}", format_mm(p.x), format_mm(p.y));
    let look = format!("(width {}) (layer \"F.Cu\")", format_mm((way.width * f64::from(MM)).round() as i32));
    let mut out = Vec::new();
    for w in way.points.windows(2) {
        let by = w[1][1] - w[0][1];
        if nm(w[0]) == nm(w[1]) {
            continue;
        }
        if matches!(grid.frame, Frame::Flat) || by.abs() < 1e-9 {
            out.push(format!("(segment (start {}) (end {}) {look})", xy(nm(w[0])), xy(nm(w[1]))));
            continue;
        }
        let n = (by.abs() / (PI / 2.0)).ceil().max(1.0);
        for k in 0..n as usize {
            let at = |t: f64| nm([w[0][0], w[0][1] + by * (k as f64 + t) / n]);
            out.push(format!("(arc (start {}) (mid {}) (end {}) {look})", xy(at(0.0)), xy(at(0.5)), xy(at(1.0))));
        }
    }
    out
}
