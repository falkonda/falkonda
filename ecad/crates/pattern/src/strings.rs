//! Which parts belong to one pattern, and in which order the current or the data runs through them.

use crate::words::{FIELD, Kind as How, Pattern};
use ecad_board::{Board, Footprint, NetId};
use ecad_geom::{Pt, Vec2};
use ecad_roles::{Kind, NetKind, Roles};
use std::collections::HashMap;

/// Equal parts that are to be spread together.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    /// As places in the list of footprints, one string after the other, each from its first to its last.
    pub parts: Vec<usize>,
    /// How many parts are in each string. All are 1 if nothing runs from one to the next.
    pub strings: Vec<usize>,
    /// The way from where a string comes in to where it goes out, within a part that is not turned, in degrees
    /// counterclockwise from the right.
    pub own: Option<f64>,
    pub pattern: Pattern,
    /// A person said so. Otherwise we saw by ourselves that it is a lamp.
    pub is_asked: bool,
}

/// So many equal LEDs make a lamp, if they are in strings and at least this share of all parts.
const LAMP: usize = 6;
const SHARE: f64 = 0.35;
/// On average so many are in a string: a lamp on a panel has its own resistor, and stands where people look for it.
const LONG: f64 = 2.0;

/// What a part does with a string: the pads where it comes in and goes out.
#[derive(Clone, Copy)]
struct Ends {
    come: usize,
    go: usize,
}

fn ends(roles: &Roles, i: usize) -> Option<Ends> {
    let part = &roles.parts[i];
    let find = |names: &[&str]| {
        let is = |p: &ecad_roles::Pad| names.contains(&p.function.to_uppercase().as_str());
        let mut all = (0..part.pads.len()).filter(|&k| is(&part.pads[k]));
        let first = all.next()?;
        Some(first)
    };
    let data = || Some(Ends { come: find(&["DIN", "DI", "SDI", "IN", "DATAIN", "DATA_IN"])?, go: find(&["DOUT", "DO", "SDO", "OUT", "DATAOUT", "DATA_OUT"])? });
    let light = || Some(Ends { come: find(&["A", "ANODE", "+"])?, go: find(&["K", "C", "CATHODE", "-"])? });
    // KiCad's own LEDs have the cathode at pin 1.
    let usual = || {
        let number = |n: &str| part.pads.iter().position(|p| p.number == n);
        (part.kind == Kind::Led && part.pads.iter().filter(|p| !p.number.is_empty()).count() <= 3).then_some(())?;
        Some(Ends { come: number("2").or_else(|| number("A"))?, go: number("1").or_else(|| number("K"))? })
    };
    data().or_else(light).or_else(usual)
}

/// Finds the strings among some parts: each net that joins the end of one with the start of another.
fn strings(board: &Board, roles: &Roles, parts: &[usize]) -> Vec<Vec<usize>> {
    let mut come: HashMap<NetId, Vec<usize>> = HashMap::new();
    let mut go: HashMap<NetId, Vec<usize>> = HashMap::new();
    for &i in parts {
        let Some(e) = ends(roles, i) else { continue };
        let net = |k: usize| roles.parts[i].pads[k].net;
        come.entry(net(e.come)).or_default().push(i);
        go.entry(net(e.go)).or_default().push(i);
    }
    let mut next: HashMap<usize, usize> = HashMap::new();
    for (net, from) in &go {
        if *net == NetId::NONE || matches!(roles.kind(*net), NetKind::Ground) {
            continue;
        }
        let Some(to) = come.get(net).filter(|to| to.len() == from.len()) else { continue };
        // Several side by side in one string go on in the order of their names.
        next.extend(from.iter().copied().zip(to.iter().copied()));
    }
    let has_before: std::collections::HashSet<usize> = next.values().copied().collect();
    let mut left: Vec<usize> = parts.to_vec();
    left.sort_by_key(|&i| (natural(board.footprints[i].reference()), i));
    let mut seen = vec![false; board.footprints.len()];
    let mut out = Vec::new();
    // First what has nothing before it, and then rings, which begin anywhere.
    for begins in [true, false] {
        for &first in &left {
            if seen[first] || begins && has_before.contains(&first) {
                continue;
            }
            let mut string = Vec::new();
            let mut at = Some(first);
            while let Some(i) = at.filter(|&i| !seen[i]) {
                seen[i] = true;
                string.push(i);
                at = next.get(&i).copied().filter(|n| parts.contains(n));
            }
            out.push(string);
        }
    }
    out
}

/// D2 comes before D10.
fn natural(name: &str) -> (String, u64) {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (letters, number) = name.split_at(name.len() - digits);
    (letters.to_owned(), number.parse().unwrap_or(0))
}

/// The way through a part, from pad to pad, before it is turned.
fn own(f: &Footprint, roles: &Roles, i: usize) -> Option<f64> {
    let e = ends(roles, i)?;
    let at = |k: usize| -> Option<Pt> { f.pads.get(k).map(|p| f.transform.invert(p.position)) };
    let way = (at(e.go)? - at(e.come)?).vec();
    (way.length() > 1.0).then(|| angle_of(way))
}

/// In degrees counterclockwise from the right, as it is seen: y goes down.
pub(crate) fn angle_of(way: Vec2) -> f64 {
    (-way.y).atan2(way.x).to_degrees().rem_euclid(360.0)
}

fn group(board: &Board, roles: &Roles, parts: &[usize], pattern: Pattern, is_asked: bool) -> Group {
    let strings = strings(board, roles, parts);
    let first = strings[0][0];
    let turned = roles.parts[first].pads.len() > 1;
    Group {
        own: turned.then(|| own(&board.footprints[first], roles, first)).flatten(),
        strings: strings.iter().map(Vec::len).collect(),
        parts: strings.into_iter().flatten().collect(),
        pattern,
        is_asked,
    }
}

/// The patterns of a board, those that people asked for first. Parts with a place of their own are left out, and so are
/// locked ones.
pub fn groups(board: &Board, roles: &Roles, has_place: &dyn Fn(&Footprint) -> bool) -> Vec<Group> {
    let mut asked: Vec<((&str, &str), Pattern, Vec<usize>)> = Vec::new();
    let mut open: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    let mut counted = 0;
    for (i, f) in board.footprints.iter().enumerate() {
        counted += usize::from(!f.pads.is_empty() && !roles.parts[i].kind.is_mechanical());
        if f.locked || has_place(f) {
            continue;
        }
        let said = f.field(FIELD).filter(|t| !t.trim().is_empty()).and_then(|t| Some((t, t.parse::<Pattern>().ok()?)));
        match said {
            Some((_, p)) if p.kind == How::Free => {}
            Some((text, p)) => {
                let key = (text, f.lib_id.as_str());
                match asked.iter_mut().find(|a| a.0 == key) {
                    Some(a) => a.2.push(i),
                    None => asked.push((key, p, vec![i])),
                }
            }
            None if roles.parts[i].kind == Kind::Led => open.entry((f.lib_id.as_str(), f.value())).or_default().push(i),
            None => {}
        }
    }
    let mut out: Vec<Group> = asked.into_iter().map(|(_, p, parts)| group(board, roles, &parts, p, true)).collect();
    if out.is_empty() {
        // Only one at a time: with two kinds of light somebody has to say which goes where.
        let mut lamps: Vec<Group> = open.into_values().filter(|p| p.len() >= LAMP).map(|p| group(board, roles, &p, Pattern::default(), false)).collect();
        lamps.retain(|g| {
            let is_lamp = g.parts.len() as f64 / g.strings.len() as f64 >= LONG;
            is_lamp && g.parts.len() as f64 >= SHARE * counted as f64
        });
        if lamps.len() == 1 {
            out = lamps;
        }
    }
    out
}
