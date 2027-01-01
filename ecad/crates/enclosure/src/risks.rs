//! What a case may do wrong besides openings: let a finger touch the mains, and keep radio in.

use ecad_say::{Said, say};
use crate::case::Case;
use crate::fitted::{Fitted, Seat};
use crate::grid::{Air, Grid};
use crate::look::{About, Finding};
use crate::meet::Level;
use crate::tree::{P, Tree, Triangle, along, length, sub};
use crate::want::mm;
use ecad_board::PadKind;
use ecad_geom::MM;
use std::collections::VecDeque;

/// The test finger of IEC 61032: half as thick and as long as it is, in millimetres.
const FINGER: f64 = 6.0;
const LONG: f64 = 80.0;

/// Everything of the board in the coordinates of the case.
pub(crate) fn things(fitted: &Fitted, seat: &Seat) -> Vec<Triangle> {
    let mut out: Vec<Triangle> = Vec::new();
    for p in &fitted.parts {
        out.extend(p.tree.triangles.iter().map(|t| Triangle { corners: t.corners.map(|c| seat.point(c)), of: p.footprint as u32 }));
    }
    let face = &fitted.space.body.face;
    for z in [fitted.half, -fitted.half] {
        let corner = |i: u32| seat.point([f64::from(face.points[i as usize][0]), f64::from(face.points[i as usize][1]), z]);
        out.extend(face.triangles.iter().map(|t| Triangle { corners: t.map(corner), of: u32::MAX }));
    }
    out
}

/// Whether a finger gets to pads that carry the mains.
pub(crate) fn fingers(case: &Case, fitted: &Fitted, seat: &Seat) -> Vec<Finding> {
    let circuits = ecad_isolation::circuits(fitted.board, fitted.roles);
    struct Live {
        footprint: usize,
        name: Said,
        at: [f64; 2],
        radius: f64,
        sides: [bool; 2],
    }
    let zero = fitted.space.origin;
    let away = |a: i32, b: i32| (f64::from(a) - f64::from(b)) / f64::from(MM);
    let mut live: Vec<Live> = Vec::new();
    for (i, f) in fitted.board.footprints.iter().enumerate() {
        for p in f.pads.iter().filter(|p| circuits.is_mains(p.net)) {
            let size = p.stack.on(f.side).size;
            let is_through = p.kind == PadKind::ThroughHole;
            let is_front = !Fitted::is_behind(f);
            live.push(Live {
                footprint: i,
                name: say!("{} pad {}", f.reference(), p.number),
                at: [away(p.position.x, zero.x), away(zero.y, p.position.y)],
                radius: f64::from(size.x.min(size.y)) / f64::from(MM) / 2.0,
                sides: [is_through || is_front, is_through || !is_front],
            });
        }
    }
    if live.is_empty() {
        return Vec::new();
    }
    let mut all = case.tree.triangles.clone();
    // Numbers of parts go on after those of pieces, as each body is closed by itself.
    let pieces = case.pieces.len() as u32;
    all.extend(things(fitted, seat).into_iter().map(|t| Triangle { of: if t.of == u32::MAX { t.of } else { t.of + pieces }, ..t }));
    let grid = Grid::new(&Tree::new(all), &[]);
    // Cubes are known to half their size.
    let fits = |i: usize| f64::from(grid.free[i]) >= FINGER - 0.5 * grid.step;
    let mut deep = vec![u32::MAX; grid.air.len()];
    let mut open: VecDeque<usize> = (0..deep.len()).filter(|&i| grid.air[i] == Air::Outside && fits(i)).collect();
    open.iter().for_each(|&i| deep[i] = 0);
    let most = (LONG / grid.step) as u32;
    while let Some(i) = open.pop_front() {
        for j in grid.around(i).into_iter().flatten() {
            if deep[j] == u32::MAX && deep[i] < most && fits(j) {
                deep[j] = deep[i] + 1;
                open.push_back(j);
            }
        }
    }
    let mut touched: Vec<(&Live, P, f64)> = Vec::new();
    for l in &live {
        // Legs and solder stand up from the board.
        let reach = FINGER + 1.2 * grid.step + if l.sides == [true; 2] { 1.5 } else { 0.5 };
        let around = ((reach + l.radius) / grid.step).ceil() as i32;
        let mut best: Option<(P, f64)> = None;
        for (side, _) in l.sides.iter().enumerate().filter(|s| *s.1) {
            let at = seat.point([l.at[0], l.at[1], if side == 0 { fitted.half } else { -fitted.half }]);
            let own = |k: i32, d: i32| at[k as usize] + f64::from(d) * grid.step;
            for n in 0..(2 * around + 1).pow(3) {
                let w = 2 * around + 1;
                let [dx, dy, dz] = [n % w - around, n / w % w - around, n / w / w - around];
                let Some(i) = grid.at([own(0, dx), own(1, dy), own(2, dz)]).filter(|&i| deep[i] != u32::MAX) else { continue };
                let [x, y, z] = seat.back(grid.middle(i));
                let flat = ((x - l.at[0]).hypot(y - l.at[1]) - l.radius).max(0.0);
                let high = if side == 0 { z - fitted.half } else { -z - fitted.half };
                let long = f64::from(deep[i]) * grid.step;
                if high > 0.0 && flat.hypot(high) <= reach && best.is_none_or(|b| long < b.1) {
                    best = Some((at, long));
                }
            }
        }
        touched.extend(best.map(|(at, long)| (l, at, long)));
    }
    touched.sort_by(|a, b| a.2.total_cmp(&b.2));
    let Some(&(first, at, long)) = touched.first() else {
        return vec![Finding {
            about: About::Finger,
            level: Level::Note,
            title: say!("A finger doesn't get to the mains"),
            help: say!("Only a finger 12 mm thick and 80 mm long was tried. Wires, tools, small fingers and the thickness of walls were not: somebody qualified has to check a device on the mains"),
            footprint: Some(live[0].footprint),
            at: seat.point([live[0].at[0], live[0].at[1], 0.0]),
            meeting: None,
        }];
    };
    let mut names: Vec<Said> = touched.iter().map(|t| t.0.name.clone()).collect();
    let more = names.len().saturating_sub(4);
    names.truncate(4);
    let names = Said::join(names, ", ");
    let title = if long < 1.0 { say!("The mains lies open: {} has no case over it", first.name) } else { say!("A finger gets to the mains: {}", first.name) };
    vec![Finding {
        about: About::Finger,
        level: Level::Wrong,
        title,
        help: match more {
            0 => say!("Make openings near it narrower than 12 mm, put a wall between, or move it further in. Within reach: {names}"),
            more => say!("Make openings near it narrower than 12 mm, put a wall between, or move it further in. Within reach: {names} and {more} more"),
        },
        footprint: Some(first.footprint),
        at,
        meeting: None,
    }]
}

/// Modules with an antenna on them, and antennas themselves.
const RADIO: [&str; 19] = [
    "WROOM", "WROVER", "ESP32-C3-MINI", "ESP32-S3-MINI", "ESP32-C6-MINI", "ESP32-MINI", "ESP-12", "ESP-07", "ESP-01", "RF_MODULE", "ANTENNA", "_IFA", "MIFA", "PIFA", "NINA-B", "RAYTAC",
    "HC-05", "BLUETOOTH_MODULE", "XBEE",
];
/// Those that go to an antenna outside by a cable.
const PLUGS: [&str; 9] = ["U.FL", "UFL", "IPEX", "MHF", "SMA", "COAX", "MMCX", "MCX", "BNC"];

/// Whether antennas on the board stand in metal.
pub(crate) fn radios(case: &Case, fitted: &Fitted, seat: &Seat) -> Vec<Finding> {
    if !case.pieces.iter().any(|p| p.matter.is_metal) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, f) in fitted.board.footprints.iter().enumerate() {
        let words = [f.lib_id.to_uppercase(), f.field("Value").unwrap_or_default().to_uppercase()];
        let has = |all: &[&str]| all.iter().any(|w| words.iter().any(|n| n.contains(w)));
        let name = f.reference();
        // `WROOM-1U` is the one with a socket for a cable.
        let is_cable = has(&PLUGS) || words.iter().any(|w| w.ends_with("1U") || w.ends_with("32U") || w.ends_with("32UE"));
        if !(name.starts_with("AE") || has(&RADIO)) || is_cable {
            continue;
        }
        let Some(part) = fitted.part(i) else { continue };
        let middle = crate::tree::middle(part.room);
        // Where copper is kept away the antenna is, else in the middle.
        let zero = fitted.space.origin;
        let mm_of = |a: i32, b: i32| (f64::from(a) - f64::from(b)) / f64::from(MM);
        let kept = f.zones.iter().filter(|z| z.keepout.is_some()).filter_map(|z| {
            let r = ecad_geom::Rect::of(z.outline.first()?.points().iter().copied());
            let c = [(r.min.x / 2 + r.max.x / 2), (r.min.y / 2 + r.max.y / 2)];
            Some([mm_of(c[0], zero.x), mm_of(zero.y, c[1])])
        });
        let on = kept.last().unwrap_or([middle[0], middle[1]]);
        let from = seat.point([on[0], on[1], middle[2]]);
        const RAYS: usize = 600;
        let (mut shut, mut near) = (0, f64::INFINITY);
        for n in 0..RAYS {
            let z = 1.0 - (2 * n + 1) as f64 / RAYS as f64;
            let a = n as f64 * 2.399_963;
            let r = (1.0 - z * z).sqrt();
            let way = [r * a.cos(), r * a.sin(), z];
            if let Some(h) = case.tree.all(from, way, f64::INFINITY).into_iter().find(|h| case.pieces[h.of as usize].matter.is_metal) {
                shut += 1;
                near = near.min(length(sub(along(from, way, h.far), from)));
            }
        }
        let part_shut = f64::from(shut) / RAYS as f64;
        let finding = |level, title: Said, help: Said| Finding { about: About::Radio, level, title, help, footprint: Some(i), at: from, meeting: None };
        let percent = (part_shut * 100.0).round();
        if part_shut > 0.9 {
            let title = say!("{name} has its antenna inside of metal: {percent} % of the directions are shut");
            out.push(finding(Level::Wrong, title, say!("Radio hardly gets out of metal, and small openings don't help. Make the part over the antenna of plastic, or take a module with a socket and an antenna outside")));
        } else if part_shut > 0.5 || near < 5.0 {
            let title = match near < 5.0 {
                true => say!("{name} has metal {} from its antenna", mm(near)),
                false => say!("Metal shuts {percent} % of the directions of the antenna of {name}"),
            };
            out.push(finding(Level::Doubt, title, say!("Metal near an antenna detunes it and takes reach. Keep it 10 mm away or more, or make that piece of plastic")));
        }
    }
    out
}
