//! Takes vias that were [led out](crate::fanout) away again where they shut others in.

use crate::task::Task;
use crate::{Copper, Router};
use ecad_board::Board;
use ecad_compute::Watch;
use ecad_geom::{Pt, Vec2};
use std::collections::HashSet;

/// Takes vias away again that shut others in, until every net can be connected that could be without them. A supply without a
/// plane is often too wide to pass between two of them. `planned` gives a board with them, and its task.
pub fn without_walls(before: &Task, copper: &mut Copper, planned: impl Fn(&Copper) -> Option<(Board, Task)>) -> Option<(Board, Task)> {
    /// So often it takes more of them away, each time further around.
    const ROUNDS: usize = 4;
    let watch = Watch::default();
    let chips: HashSet<u32> = before.pins.iter().filter(|p| p.is_pad && before.sites.iter().any(|s| (s.at - p.center).length() < 0.8 * s.pitch)).map(|p| p.net).collect();
    // By number of the net on the board, as tasks count pairs in their own way.
    let wanted: Vec<u32> = (1..before.nets.len() as u32).filter(|&n| chips.contains(&n) && before.nets[n as usize].planes.is_empty() && before.nets[n as usize].pins.len() > 1).collect();
    let shut_in = |task: &Task, nets: &[u32]| {
        let all: Vec<u32> = (1..task.nets.len() as u32).filter(|&n| nets.contains(&task.on_board(n))).collect();
        let free: HashSet<u32> = Router::new(task, task.grid_step(), &watch).can_connect(&all).into_iter().collect();
        all.into_iter().filter(|n| !free.contains(n)).map(|n| task.on_board(n)).collect::<Vec<u32>>()
    };
    let mut nets: Vec<u32> = wanted.iter().map(|&n| before.on_board(n)).collect();
    let mut never: Option<Vec<u32>> = None;
    for round in 1..=ROUNDS {
        let (board, task) = planned(copper)?;
        nets = shut_in(&task, &nets);
        if !nets.is_empty() {
            let never = never.get_or_insert_with(|| shut_in(before, &nets));
            nets.retain(|n| !never.contains(n));
        }
        if nets.is_empty() || round == ROUNDS {
            return Some((board, task));
        }
        let pins: Vec<(u32, Vec2)> = before.pins.iter().filter(|p| p.is_pad).map(|p| (before.on_board(p.net), p.center)).filter(|p| nets.contains(&p.0)).collect();
        let near = |at: Pt, net: u32| {
            let site = before.sites.iter().min_by(|a, b| (a.at - at.vec()).length().total_cmp(&(b.at - at.vec()).length()));
            site.is_some_and(|s| pins.iter().any(|p| p.0 != net && (p.1 - at.vec()).length() < (0.3 + round as f64) * s.pitch))
        };
        let gone: Vec<Pt> = copper.vias.iter().filter(|v| near(v.at, v.net.0)).map(|v| v.at).collect();
        copper.vias.retain(|v| !gone.contains(&v.at));
        copper.tracks.retain(|t| !gone.contains(&t.a) && !gone.contains(&t.b));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewVia;
    use ecad_rules::{Rules, Settings};
    use ecad_shape::Places;

    #[test]
    fn a_ball_between_the_vias_of_others_gets_out_again() {
        // Ten rows of ten balls, and no track passes between two of them. A is far inside.
        let ball = |i: usize| {
            let (x, y) = (i % 10, i / 10);
            let net = if (x, y) == (4, 4) { "A".into() } else { format!("N{i}") };
            format!(r#"(pad "{i}" smd circle (at {} {}) (size 0.5 0.5) (layers "F.Cu") (net "{net}") (uuid "u{i}"))"#, x as f64 * 0.8, y as f64 * 0.8)
        };
        let chip: String = (0..100).map(ball).collect();
        let board = Board::parse(format!(
            r#"(kicad_pcb (version 20260710) (generator "x")
            (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts"))
            (footprint "U" (layer "F.Cu") (uuid "u") (at 5 5) {chip})
            (footprint "R" (layer "F.Cu") (uuid "r") (at 18 18) (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A") (uuid "r1"))))"#
        ))
        .unwrap();
        let project = serde_json::json!({"board": {"design_settings": {"rules": {"min_hole_clearance": 0.1, "min_via_diameter": 0.4, "min_through_hole_diameter": 0.2, "min_clearance": 0.1, "min_track_width": 0.1}}}, "net_settings": {"classes": [
            {"name": "Default", "clearance": 0.112, "track_width": 0.12, "via_diameter": 0.4, "via_drill": 0.2}
        ], "meta": {"version": 3}}});
        let places = Places::new(&board);
        let rules = Rules::new(&board, Settings::new(&board, &project), None, &places);
        let task = Task::new(&board, &rules, &places);
        let via = |x: f64, y: f64, net: &str| NewVia {
            at: Vec2::new((5.0 + 0.8 * x) * 1e6, (5.0 + 0.8 * y) * 1e6).round(),
            width: 400_000,
            drill: 200_000,
            net: ecad_board::NetId(board.nets.iter().position(|n| n == net).unwrap() as u32),
            in_pad: None,
            short: None,
        };
        let around = [via(3.5, 3.5, "N33"), via(4.5, 3.5, "N35"), via(3.5, 4.5, "N53"), via(4.5, 4.5, "N55")];
        let far = via(0.5, 0.5, "N0");
        let mut copper = Copper { vias: around.into_iter().chain([far.clone()]).collect(), ..Copper::default() };
        without_walls(&task, &mut copper, |copper| {
            let mut with = board.clone();
            copper.add_to(&mut with).ok()?;
            let task = Task::new(&with, &rules, &Places::new(&with));
            Some((with, task))
        })
        .unwrap();
        assert_eq!(copper.vias, [far]);
    }
}
