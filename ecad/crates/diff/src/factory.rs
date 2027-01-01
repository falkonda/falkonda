//! A board beside the files that a factory gets: what is not the same, as areas that can be drawn.

use crate::{Change, Did, Kind, Place};
use ecad_board::Board;
use ecad_geom::{MM, Nm, Pt, Rect};
use ecad_gerber::compare::{Difference, FINE, compare, of_board};
use ecad_gerber::set::Set;
use ecad_say::{Said, say};
use ecad_poly::{PolySet, Polygon};
use std::fmt::Write;

/// So many places of a layer are named one by one. The rest is one line.
const PLACES: usize = 40;

fn mm(n: i64) -> f64 {
    n as f64 / MM as f64
}

fn area(all: &[Polygon]) -> f64 {
    all.iter().map(Polygon::area).sum::<f64>().abs() / (MM as f64 * MM as f64)
}

/// The areas are on `board`, which has nothing else on it: `old` of a change names those that only the
/// files have, and `new` those that only the board has.
pub struct Beside {
    pub board: Board,
    pub changes: Vec<Change>,
}

fn line(changes: &mut Vec<Change>, kind: Kind, name: Said, both: [&[Polygon]; 2], words: Said) -> usize {
    let did = match both {
        [_, []] => Did::Added,
        [[], _] => Did::Removed,
        _ => Did::Changed,
    };
    changes.push(Change { count: 1, ..Change::new(kind, did, name, words) });
    changes.len() - 1
}

/// Compares what would be made of a board with files.
pub fn beside(board: &Board, name: &str, files: &Set) -> Result<Beside, Said> {
    let home = ecad_fab::origin(board);
    let own = of_board(board, name);
    let mut changes = Vec::new();
    let mut text = String::from("(kicad_pcb (version 20241229) (generator \"ecad\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)");
    for (i, n) in [(17, "Dwgs.User"), (25, "Edge.Cuts")] {
        _ = write!(text, " ({i} \"{n}\" user)");
    }
    text += ") (setup) (net 0 \"\")";
    // Of each area, the change and whether only the board has it.
    let mut owners: Vec<(usize, bool)> = Vec::new();
    for d in compare(&own, files, FINE).iter().filter(|d| !d.is_none()) {
        let kind = match d.layer {
            Some(l) if l.is_copper() => Kind::Copper,
            Some(l) if l.name().contains("SilkS") => Kind::Drawings,
            _ => Kind::Build,
        };
        if d.missing != [false; 2] {
            let (did, words) = match d.missing {
                [true, _] => (Did::Removed, say!("Only the files have this layer")),
                _ => (Did::Added, say!("There is no file for this layer")),
            };
            changes.push(Change::new(kind, did, Said::name(d.name.clone()), words));
            continue;
        }
        for (name, both) in places(d, home) {
            let words = if d.layer.is_none() {
                match [both[0].len(), both[1].len()] {
                    [_, 0] => say!("The files don't have this hole"),
                    [0, _] => say!("Only the files have this hole"),
                    _ => say!("Another size or place in the files"),
                }
            } else {
                let size = |all: &[Polygon]| Said::measure(format!("{:.3} mm²", area(all)));
                let own = if both[0].is_empty() { Said::default() } else { say!("{area} only on yours", area = size(&both[0])) };
                let theirs = if both[1].is_empty() { Said::default() } else { say!("{area} only in the files", area = size(&both[1])) };
                Said::join([own, theirs], ", ")
            };
            let i = line(&mut changes, kind, name, [&both[0], &both[1]], words);
            for (side, all) in both.into_iter().enumerate() {
                let mut set = PolySet { polygons: all };
                set.fracture();
                for p in set.polygons.iter().filter(|p| p.outline.len() > 2) {
                    text += "(gr_poly (pts";
                    p.outline.iter().for_each(|p| _ = write!(text, " (xy {} {})", mm(i64::from(p.x + home.x)), mm(i64::from(p.y + home.y))));
                    text += ") (stroke (width 0) (type solid)) (fill yes) (layer \"Dwgs.User\"))";
                    owners.push((i, side == 0));
                }
            }
        }
    }
    text += ")";
    let board = Board::parse(text).map_err(|e| Said::from(e.to_string()))?;
    for (shape, (i, is_own)) in board.shapes.iter().zip(owners) {
        let place = Place { sheet: 0, node: shape.node };
        if is_own { changes[i].new.push(place) } else { changes[i].old.push(place) }
    }
    Ok(Beside { board, changes: crate::in_order(changes) })
}

/// The areas of a layer by place: only on the board, and only in the files.
fn places(d: &Difference, home: Pt) -> Vec<(Said, [Vec<Polygon>; 2])> {
    let mut all: Vec<(Rect, [Vec<Polygon>; 2])> = d.places().into_iter().map(|r| (r, Default::default())).collect();
    for (side, set) in d.only.iter().enumerate() {
        for p in &set.polygons {
            let Some(q) = p.outline.first() else { continue };
            if let Some(place) = all.iter_mut().find(|a| a.0.contains(*q)) {
                place.1[side].push(p.clone());
            }
        }
    }
    all.retain(|a| a.1.iter().any(|s| !s.is_empty()));
    all.sort_by(|a, b| {
        let size = |a: &(Rect, [Vec<Polygon>; 2])| area(&a.1[0]) + area(&a.1[1]);
        size(b).total_cmp(&size(a))
    });
    let rest = all.split_off(all.len().min(PLACES));
    let at = |a: Nm, b: Nm, home: Nm| mm((i64::from(a) + i64::from(b)) / 2 + i64::from(home));
    let mut out: Vec<_> = all
        .into_iter()
        .map(|(r, both)| (say!("{layer} at {place} mm", layer = Said::name(d.name.clone()), place = Said::measure(format!("{:.2}, {:.2}", at(r.min.x, r.max.x, home.x), at(r.min.y, r.max.y, home.y)))), both))
        .collect();
    if !rest.is_empty() {
        let name = say!("{layer}: {n} smaller places", layer = Said::name(d.name.clone()), n = rest.len());
        let mut both: [Vec<Polygon>; 2] = Default::default();
        for (_, own) in rest {
            own.into_iter().zip(&mut both).for_each(|(o, b)| b.extend(o));
        }
        out.push((name, both));
    }
    out
}
