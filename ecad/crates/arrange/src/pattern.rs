//! Equal parts that are spread evenly, such as the LEDs of a lamp: their places are worked out before the search for
//! all others begins, and the search leaves them where they are. How they are spread is worked out by [`ecad_pattern`].

use crate::Options;
use crate::frame::{Form, Outline};
use crate::problem::Part;
use crate::wish::{Spot as At, Wish, wish};
use ecad_board::{Board, Footprint, Layer};
use ecad_geom::{Angle, MM, Pt, Rect, Vec2};
use ecad_pattern::{Ask, Even, Group, Kind as How, Pattern, Spot, groups, lay, size};
use ecad_poly::PolySet;
use ecad_roles::{Kind, Roles};
use ecad_shape::closed::{board_area, courtyard};
use ecad_sexpr::NodeId;
use std::collections::{HashMap, HashSet};

/// Equal parts that got their places together.
#[derive(Clone, Debug)]
pub struct Spread {
    /// One string after the other.
    pub parts: Vec<NodeId>,
    /// How many are in each string.
    pub strings: Vec<usize>,
    /// Everything about it that a person left open is said here.
    pub pattern: Pattern,
    pub even: Even,
    /// Where they are, counted from the upper left corner of the board, and which way the string runs.
    pub spots: Vec<Spot>,
    /// A person asked for it. Otherwise the board looked like a lamp.
    pub is_asked: bool,
}

impl Spread {
    /// Where the parts of a group are now.
    pub(crate) fn as_it_is(board: &Board, group: &Group) -> Spread {
        let spot = |&i: &usize| {
            let f = &board.footprints[i];
            let pads = Rect::of(f.pads.iter().map(|p| p.position));
            let at = if f.pads.is_empty() { f.transform.translate } else { crate::state::middle(&pads) };
            Spot { at: at.vec().scaled(1.0 / f64::from(MM)), way: f.transform.rotate.0 + group.own.unwrap_or(0.0) }
        };
        let spots: Vec<Spot> = group.parts.iter().map(spot).collect();
        let even = Even::of(&spots.iter().map(|s| s.at).collect::<Vec<_>>());
        let parts = group.parts.iter().map(|&i| board.footprints[i].node).collect();
        Spread { parts, strings: group.strings.clone(), pattern: group.pattern.clone(), even, spots, is_asked: group.is_asked }
    }

    /// Why its parts are where they are, as the rest of a sentence.
    pub fn reason(&self) -> String {
        let how = match &self.pattern.kind {
            How::Rings(n) if n.len() > 1 => "in rings".to_owned(),
            How::Rings(_) => "in a ring".to_owned(),
            How::Grid { size: Some([c, r]), .. } => format!("in a grid of {c} x {r}"),
            How::Grid { .. } => "in a grid".to_owned(),
            How::Edge(_) => "along the edge".to_owned(),
            How::Row => "in a row".to_owned(),
            _ => "in equal shares of the board".to_owned(),
        };
        let [near, far] = self.even.next;
        let next = if far - near < 0.05 { format!("{near:.1} mm") } else { format!("{near:.1} to {far:.1} mm") };
        format!("{how} with {} others, {next} from the next, so that they are spread evenly", self.parts.len() - 1)
    }
}

/// How far a part of a pattern keeps from the edge at least, in millimetres: a track fits in between.
const MARGIN: f64 = 1.0;
/// On a new board, equal parts are so many times as far apart as they are long, and at least this much more.
const APART: (f64, f64) = (3.0, 5.0);
/// The same on a board that has to be small.
const CLOSE: (f64, f64) = (1.3, 1.0);

/// A group and how large its parts are.
pub(crate) struct Wanted {
    group: Group,
    /// Along the string and across it.
    size: [f64; 2],
    /// From a part's origin to the middle of its pads, before it is turned.
    middle: Pt,
}

fn mm(v: i64) -> f64 {
    v as f64 / f64::from(MM)
}

/// The patterns of a board, with only such parts that may move.
pub(crate) fn wanted(board: &Board, roles: &Roles, options: &Options, stays: &[bool]) -> Vec<Wanted> {
    if options.keep_angles || options.keeps_patterns {
        return Vec::new();
    }
    let fixed: std::collections::HashSet<NodeId> = board.footprints.iter().zip(stays).filter(|(_, s)| **s).map(|(f, _)| f.node).collect();
    let mut all = groups(board, roles, &|f| fixed.contains(&f.node) || has_place(f));
    // Whoever moves only some of them does not want the others to move.
    if let Some(only) = &options.only {
        all.retain(|g| g.parts.iter().all(|&i| only.contains(&board.footprints[i].node)));
    }
    all.into_iter().map(|group| wanted_of(board, group)).collect()
}

/// How large the parts of a group are.
pub(crate) fn wanted_of(board: &Board, group: Group) -> Wanted {
        let f = &board.footprints[group.parts[0]];
        let own = Angle(-group.own.unwrap_or(0.0));
        let local = |p: Pt| f.transform.invert(p);
        let side = if f.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD };
        let yard = courtyard(f, side).area;
        let corners: Vec<Pt> = yard.rings().flatten().copied().map(local).collect();
        let corners = if corners.is_empty() { f.pads.iter().map(|p| local(p.position)).collect() } else { corners };
        let (long, wide) = Rect::of(corners.into_iter().map(|p| p.rotated(own))).size();
        let pads = Rect::of(f.pads.iter().map(|p| local(p.position)));
        Wanted { size: [mm(long).max(0.5), mm(wide).max(0.5)], middle: crate::state::middle(&pads), group }
}

impl Wanted {
    pub(crate) fn parts(&self) -> &[usize] {
        &self.group.parts
    }
}

/// What the parts that are not in a pattern need, in millimetres.
#[derive(Clone, Copy, Default)]
pub(crate) struct Others {
    area: f64,
    /// The longest side of the largest one.
    longest: f64,
    /// So much room holes for screws need in the corners.
    corner: f64,
}

/// The room that the other parts of a finished board take, as [`others`] says it.
pub(crate) fn others_on(board: &Board, roles: &Roles, members: &std::collections::HashSet<usize>) -> Others {
    let own = (0..board.footprints.len()).filter(|i| !members.contains(i) && !roles.parts[*i].kind.is_mechanical());
    let (area, longest) = own.fold((0.0, 0.0f64), |(area, long), i| {
        let f = &board.footprints[i];
        let side = if f.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD };
        let (w, h) = courtyard(f, side).area.bounds().size();
        (area + mm(w) * mm(h), long.max(mm(w.max(h))))
    });
    Others { area, longest, corner: 0.0 }
}

/// The places of one pattern on a board that is there already, and where each of its parts goes with its origin.
pub(crate) fn spread_one(board: &Board, w: &Wanted, area: &PolySet, others: Others) -> Option<(Spread, Vec<(Pt, Angle)>)> {
    let laid = lay(&w.group.pattern, &ask(w, area, others, &Options::default(), 0.0))?;
    let place = |(s, &i): (&Spot, &usize)| {
        let turned = w.group.own.map_or(board.footprints[i].transform.rotate.0, |own| fine(s.way - own, 100.0).rem_euclid(360.0));
        let to = s.at.scaled(f64::from(MM)) - w.middle.rotated(Angle(turned)).vec();
        let round = |v: f64| ((v / 1000.0).round() * 1000.0) as i32;
        (Pt { x: round(to.x), y: round(to.y) }, Angle(turned))
    };
    let places = laid.spots.iter().zip(&w.group.parts).map(place).collect();
    let parts = w.group.parts.iter().map(|&i| board.footprints[i].node).collect();
    let (strings, is_asked) = (w.group.strings.clone(), w.group.is_asked);
    Some((Spread { parts, strings, pattern: laid.pattern, even: laid.even, spots: laid.spots, is_asked }, places))
}

/// The place is up to a person.
pub(crate) fn has_place(f: &Footprint) -> bool {
    wish(f).is_some_and(|w| w.is_ok_and(|w| w.spot.is_some()))
}

/// The parts that are not in a pattern. Holes stand at the edge.
fn others(parts: &[Part], all: &[Wanted]) -> Others {
    let is_other = |i: &usize| parts[*i].kind != Kind::MountingHole && !all.iter().any(|w| w.group.parts.contains(i));
    let own = (0..parts.len()).filter(is_other).filter(|&i| !parts[i].is_fixed && parts[i].ride.is_none());
    let (area, longest) = own.fold((0.0, 0.0f64), |(area, long), i| {
        let (w, h) = parts[i].shapes[0].extent.size();
        (area + parts[i].area, long.max(mm(w.max(h))))
    });
    let holes = parts.iter().filter(|p| p.kind == Kind::MountingHole && !p.is_fixed && p.wish.is_none());
    let corner = holes.map(|p| mm(p.shapes[0].extent.size().0) + 1.0).fold(0.0, f64::max);
    Others { area, longest, corner }
}

fn ask<'a>(w: &'a Wanted, area: &'a PolySet, others: Others, options: &Options, gap: f64) -> Ask<'a> {
    let margin = MARGIN.max(gap);
    Ask { area, strings: &w.group.strings, size: w.size, margin, others: others.area, longest: others.longest, corner: others.corner, round: options.pattern_round }
}

/// Which form a new board gets for its patterns, and its width and height in millimetres.
pub(crate) fn new_board(all: &[Wanted], parts: &[Part], options: &Options) -> Option<(Form, [f64; 2])> {
    let main = all.iter().max_by_key(|w| w.group.parts.len())?;
    let form = match main.group.pattern.kind {
        How::Rings(_) => Form::Round,
        How::Row | How::Grid { .. } => Form::Rectangle,
        _ => options.form,
    };
    let (times, more) = if options.tight { CLOSE } else { APART };
    let long = main.size[0].max(main.size[1]);
    // Every other try gives all of it more room.
    let pitch = (long * times).max(long + more) * (options.room / Options::default().room).sqrt();
    let none = PolySet::default();
    let ask = ask(main, &none, others(parts, all), options, 0.0);
    let mut own = size(&main.group.pattern, &ask, form == Form::Round, pitch);
    if let Some(area) = options.area {
        let full = Outline::sized((form, own)).area();
        own = own.map(|v| (v * (area / full).sqrt() * 2.0).ceil() / 2.0);
    }
    Some((form, own))
}

/// Works out the places on a board of a given shape. The second is what each part is to do.
pub(crate) fn spread(board: &Board, all: &[Wanted], parts: &[Part], area: &PolySet, options: &Options, gap: f64) -> (Vec<Spread>, HashMap<usize, Wish>) {
    let others = others(parts, all);
    let (mut out, mut places) = (Vec::new(), HashMap::new());
    let corner = area.bounds().min.vec().scaled(1.0 / f64::from(MM));
    for w in all {
        let Some(mut laid) = lay(&w.group.pattern, &ask(w, area, others, options, gap)) else { continue };
        for (s, &i) in laid.spots.iter_mut().zip(&w.group.parts) {
            s.at = s.at - corner;
            let f = &board.footprints[i];
            // Without a way through it, a part stays as straight as it is.
            let turned = w.group.own.map_or(f.transform.rotate.0, |own| fine(s.way - own, 100.0).rem_euclid(360.0));
            let to = s.at - w.middle.rotated(Angle(turned)).vec().scaled(1.0 / f64::from(MM));
            let spot = At::At(fine(to.x, 1000.0), fine(to.y, 1000.0));
            places.insert(i, Wish { spot: Some(spot), side: None, turned: Some(turned) });
        }
        out.push(Spread {
            parts: w.group.parts.iter().map(|&i| board.footprints[i].node).collect(),
            strings: w.group.strings.clone(),
            pattern: laid.pattern,
            even: laid.even,
            spots: laid.spots,
            is_asked: w.group.is_asked,
        });
    }
    if let ([w], 1) = (all, out.len()) {
        places.extend(companions(board, w, &places, parts, area, corner, options));
    }
    (out, places)
}

/// Places for all parts besides the lights of a simple lamp. Nothing if it is none.
fn companions(board: &Board, w: &Wanted, places: &HashMap<usize, Wish>, parts: &[Part], area: &PolySet, corner: Vec2, options: &Options) -> Vec<(usize, Wish)> {
    let lights = &w.group.parts;
    if options.only.is_some() || options.both_sides || lights.iter().any(|i| parts[*i].kind != Kind::Led) {
        return Vec::new();
    }
    let pose = |i: &usize| match places.get(i) {
        Some(Wish { spot: Some(At::At(x, y)), turned: Some(turned), .. }) => Some((corner + Vec2::new(*x, *y), *turned)),
        _ => None,
    };
    let Some(poses) = lights.iter().map(pose).collect::<Option<Vec<_>>>() else { return Vec::new() };
    let others = (0..parts.len()).filter(|i| !lights.contains(i) && parts[*i].kind != Kind::MountingHole && !board.footprints[*i].pads.is_empty());
    let (fixed, free): (Vec<usize>, Vec<usize>) = others.partition(|&i| parts[i].is_fixed || parts[i].wish.is_some());
    let own = w.group.own.unwrap_or(0.0);
    let roles = Roles::of(board);
    let holes = (0..parts.len()).filter(|&i| parts[i].kind == Kind::MountingHole && !parts[i].is_fixed).count();
    let plugs = free.iter().filter(|i| parts[**i].kind == Kind::Connector);
    let plugs: Vec<(usize, Option<u8>)> = plugs.map(|&i| (i, crate::edge::facing(&board.footprints[i], Kind::Connector).map(|f| f.quarter))).collect();
    let ask = ecad_lamp::Companions { board, roles: &roles, lights, poses: &poses, strings: &w.group.strings, own, area, free: &free, fixed: &fixed, holes, plugs: &plugs };
    let found = ecad_lamp::companions(&ask).unwrap_or_default();
    found.into_iter().map(|(i, (at, turned))| {
        let to = at - corner;
        (i, Wish { spot: Some(At::At(fine(to.x, 1000.0), fine(to.y, 1000.0))), side: None, turned: Some(fine(turned, 100.0)) })
    }).collect()
}

/// New places for what drives the lights of a board that is there, once these have theirs. Nothing if it is no simple
/// lamp. Plugs stay where they are unless they are `in_way`, as a case or a cable may wait for them there.
pub(crate) fn drivers(board: &Board, lights: &HashSet<NodeId>, in_way: &[NodeId]) -> Vec<(NodeId, Pt, Angle)> {
    let roles = Roles::of(board);
    let all = groups(board, &roles, &|f| !lights.contains(&f.node));
    let ([group], area) = (&all[..], board_area(board, 10_000)) else { return Vec::new() };
    let is_lamp = group.parts.iter().all(|&i| roles.parts[i].kind == Kind::Led && board.footprints[i].side == Layer::F_CU);
    if !is_lamp || !area.is_good {
        return Vec::new();
    }
    let pose = |i: &usize| {
        let t = &board.footprints[*i].transform;
        (t.translate.vec().scaled(1.0 / f64::from(MM)), t.rotate.0)
    };
    let poses: Vec<_> = group.parts.iter().map(pose).collect();
    let others = (0..board.footprints.len()).filter(|i| !group.parts.contains(i) && !board.footprints[*i].pads.is_empty());
    let (fixed, free): (Vec<usize>, Vec<usize>) = others.partition(|&i| {
        let (f, kind) = (&board.footprints[i], roles.parts[i].kind);
        let stays = kind == Kind::MountingHole || kind == Kind::Connector && !in_way.contains(&f.node);
        stays || f.locked || has_place(f) || f.side != Layer::F_CU
    });
    let plugs = fixed.iter().chain(&free).filter(|i| roles.parts[**i].kind == Kind::Connector);
    let plugs: Vec<(usize, Option<u8>)> = plugs.map(|&i| (i, crate::edge::facing(&board.footprints[i], Kind::Connector).map(|f| f.quarter))).collect();
    let own = group.own.unwrap_or(0.0);
    let ask = ecad_lamp::Companions {
        board, roles: &roles, lights: &group.parts, poses: &poses, strings: &group.strings, own, area: &area.area, free: &free, fixed: &fixed, holes: 0, plugs: &plugs,
    };
    ecad_lamp::companions(&ask).unwrap_or_default().into_iter().map(|(i, (at, turned))| {
        (board.footprints[i].node, at.scaled(f64::from(MM)).round(), Angle(fine(turned, 100.0)))
    }).collect()
}

fn fine(v: f64, steps: f64) -> f64 {
    (v * steps).round() / steps
}

/// All parts of patterns, also those that a person locked. They are lights or keys, not single lamps with a meaning.
pub(crate) fn members(board: &Board, roles: &Roles) -> std::collections::HashSet<NodeId> {
    let all = groups(board, roles, &|_| false);
    all.into_iter().flat_map(|g| g.parts).map(|i| board.footprints[i].node).collect()
}

/// The middle and the radius of a board that is round all over.
pub(crate) fn round(area: &PolySet) -> Option<(Vec2, f64)> {
    let r = ecad_pattern::round(&area.polygons.first()?.outline)?;
    (area.polygons.len() == 1).then_some((r.1.scaled(f64::from(MM)), r.0 * f64::from(MM)))
}
