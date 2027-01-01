//! Drilled and milled holes, and the outline.

use crate::{ERROR, How, Run, Way};
use ecad_board::Board;
use ecad_geom::{Nm, Pt, format_mm};
use ecad_poly::{Corners, Fit, PolySet, circle};
use std::collections::BTreeMap;

/// How far a drill comes out below the board.
const THROUGH: f64 = 0.3;
/// How wide and how high a bridge is.
const TAB: [f64; 2] = [3.0, 0.6];
/// For the pins that hold a board that is turned over.
const PIN: Nm = 3_000_000;

/// Vias, and pads whose part can only be soldered on one side.
pub fn wires(board: &Board) -> usize {
    board.vias.iter().filter(|v| v.net != ecad_board::NetId::NONE).count()
}

pub fn runs(board: &Board, how: &How, area: &PolySet, pins: &[Pt], place: impl Fn(Pt) -> [f64; 2]) -> Vec<Run> {
    let thick = f64::from(board.thickness.max(100_000)) / 1e6;
    let bottom = -(thick + THROUGH);
    let (mut drills, mut wide): (BTreeMap<Nm, Vec<Way>>, Vec<PolySet>) = Default::default();
    let mut add = |diameter: Nm, from: Pt, to: Pt| {
        // Drills come in steps of a tenth of a millimetre.
        let drill = (diameter + 99_999) / 100_000 * 100_000;
        if drill > how.drill && diameter >= how.edge {
            let far = (diameter - how.edge) / 2;
            let ring = if from == to { circle(from, far.max(1), ERROR, Fit::Inside).into() } else { ecad_poly::oval(from, to, 2 * far.max(1), ERROR, Fit::Inside) };
            wide.push(ring);
            return;
        }
        let long = f64::from(to.x - from.x).hypot(f64::from(to.y - from.y));
        // A slot is a row of holes.
        let count = (long / (f64::from(drill) / 3.0)).ceil() as i32;
        for i in 0..=count {
            let part = if count == 0 { 0.0 } else { f64::from(i) / f64::from(count) };
            let at = |a: Nm, b: Nm| a + (f64::from(b - a) * part) as Nm;
            let [x, y] = place(ecad_geom::pt(at(from.x, to.x), at(from.y, to.y)));
            drills.entry(drill).or_default().push(vec![[x, y, bottom]]);
        }
    };
    // A back drill only takes copper away that plating would have left.
    for tool in ecad_fab::drill_runs(board).iter().filter(|r| !r.is_backdrill).flat_map(|r| &r.tools) {
        tool.holes.iter().for_each(|(a, b)| add(tool.diameter, *a, *b));
    }
    pins.iter().for_each(|p| add(PIN, *p, *p));
    let mut out: Vec<Run> = drills
        .into_iter()
        .map(|(d, ways)| Run { name: format!("drill-{}", format_mm(d)), tool: format!("drill of {} mm", format_mm(d)), ways })
        .collect();

    // From the inside outwards, so that nothing moves before it is done.
    let mut ways = Vec::new();
    let low = -(thick + 0.1);
    let steps = (-low * 1e6 / f64::from(how.step.max(50_000))).ceil().max(1.0) as usize;
    let depths: Vec<f64> = (1..=steps).map(|i| low * i as f64 / steps as f64).collect();
    for set in &wide {
        set.rings().for_each(|r| ways.push(round(r, &depths, 0, thick, how, &place)));
    }
    let half = how.edge / 2;
    let mut outside = area.clone();
    outside.inflate(half, Corners::RoundAll, ERROR);
    for p in &outside.polygons {
        // What is cut out of the middle of the board falls out.
        p.rings().skip(1).for_each(|r| ways.push(round(r, &depths, how.tabs.min(2), thick, how, &place)));
    }
    for p in &outside.polygons {
        p.rings().take(1).for_each(|r| ways.push(round(r, &depths, how.tabs, thick, how, &place)));
    }
    out.push(Run { name: "outline".to_owned(), tool: format!("end mill of {} mm", format_mm(how.edge)), ways });
    out
}

/// Around a ring again and again, deeper each time. Bridges stay where it goes through the board.
fn round(ring: &[Pt], depths: &[f64], tabs: usize, thick: f64, how: &How, place: &impl Fn(Pt) -> [f64; 2]) -> Way {
    let points: Vec<[f64; 2]> = ring.iter().chain(ring.first()).map(|p| place(*p)).collect();
    let far = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let long: f64 = points.windows(2).map(|w| far(w[0], w[1])).sum();
    let wide = TAB[0] + f64::from(how.edge) / 1e6;
    // A small hole has no place for them.
    let tabs = if long < 2.0 * wide * tabs as f64 { 0 } else { tabs };
    let spans: Vec<[f64; 2]> = (0..tabs).map(|i| long * (i as f64 + 0.5) / tabs as f64).map(|m| [m - wide / 2.0, m + wide / 2.0]).collect();
    let high = TAB[1].min(thick * 0.6) - thick;
    let mut out = Way::new();
    for &z in depths {
        let low_here = |s: f64| if spans.iter().any(|t| s > t[0] && s < t[1]) { z.max(high) } else { z };
        let mut done = 0.0;
        for w in points.windows(2) {
            let d = far(w[0], w[1]);
            let on = |s: f64| [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * ((s - done) / d.max(1e-9)));
            // Straight up and down at both ends of a bridge.
            let mut stops: Vec<f64> = spans.iter().flatten().copied().filter(|s| *s > done && *s < done + d).collect();
            stops.sort_by(f64::total_cmp);
            let mut from = done;
            for s in stops.into_iter().chain([done + d]) {
                let (height, [ax, ay], [bx, by]) = (low_here((from + s) / 2.0), on(from), on(s));
                for p in [[ax, ay, height], [bx, by, height]] {
                    if out.last() != Some(&p) {
                        out.push(p);
                    }
                }
                from = s;
            }
            done += d;
        }
    }
    out
}

