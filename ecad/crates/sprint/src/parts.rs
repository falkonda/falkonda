//! What belongs together as a part. Those with a designator say so themselves. Of the others, a group
//! with pads and a drawing or several pads is taken for one.

use crate::board::Drawn;
use crate::read::{Design, Kind, Thing};
use crate::{PROGRAM, layer, pads, place, texts};
use ecad_geom::{Angle, Pt, Rect, pt};
use ecad_import::board::*;
use ecad_import::{Level, Library, Models, Report, map_geometry};
use std::collections::{BTreeMap, BTreeSet};

/// Which things are one part, and those that are none.
#[derive(Debug, Default)]
pub struct Sorted {
    pub parts: Vec<Vec<usize>>,
    pub free: Vec<usize>,
}

fn is_pad(t: &Thing) -> bool {
    matches!(t.kind, Kind::Pad | Kind::Flat)
}

fn is_copper(t: &Thing) -> bool {
    matches!(t.layer, 1 | 3 | 5 | 6)
}

fn is_print(t: &Thing) -> bool {
    matches!(t.layer, 2 | 4)
}

pub fn sort(d: &Design) -> Sorted {
    let mut parts: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    let mut groups: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, t) in d.things.iter().enumerate() {
        if t.part != 0 {
            parts.entry(t.part).or_default().push(i);
        }
        t.groups.iter().for_each(|g| groups.entry(*g).or_default().push(i));
    }
    let mut out = Sorted::default();
    let mut done: BTreeSet<usize> = BTreeSet::new();
    for (_, own) in parts {
        // A number without pads and without a designator is only a leftover.
        if own.iter().any(|i| is_pad(&d.things[*i]) || d.things[*i].shape == 1 && d.things[*i].kind == Kind::Text) {
            done.extend(&own);
            out.parts.push(own);
        }
    }
    // The smallest ones first: a group can be in a larger one.
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    groups.sort_by_key(|g| (g.len(), g[0]));
    for own in groups {
        let things = || own.iter().map(|i| &d.things[*i]);
        let pads = things().filter(|t| is_pad(t)).count();
        let is_part = pads > 0
            && (pads > 1 || things().any(is_print))
            && own.iter().all(|i| !done.contains(i))
            // Tracks and areas between the pads: a piece of the board, not a part.
            && !things().any(|t| is_copper(t) && matches!(t.kind, Kind::Track | Kind::Area));
        if is_part {
            done.extend(&own);
            out.parts.push(own);
        }
    }
    out.free = (0..d.things.len()).filter(|i| !done.contains(i)).collect();
    out
}

/// Whether a text is a designator, such as `R12`.
fn is_name(text: &str) -> bool {
    let letters = text.chars().take_while(char::is_ascii_uppercase).count();
    (1..=3).contains(&letters) && text.len() > letters && text[letters..].chars().all(|c| c.is_ascii_digit())
}

/// A part, and which pad each of its things became. Its copper that is no pad is left over.
pub fn part(key: String, things: &[(usize, &Thing)], copper: &LayerSet) -> (Footprint, Vec<(usize, usize)>, Drawn) {
    let of = |shape: u8| things.iter().map(|t| t.1).find(|t| t.kind == Kind::Text && t.part != 0 && t.shape == shape);
    let named = of(1);
    let value = of(2);
    // Groups that never got a designator may have it as a plain text.
    let mut plain = things.iter().map(|t| t.1).filter(|t| t.kind == Kind::Text && is_name(t.text.trim()));
    let designator = named.or(match (plain.next(), plain.next()) {
        (Some(t), None) if things[0].1.part == 0 => Some(t),
        _ => None,
    });
    let said = named.and_then(|t| t.place.as_ref());
    let own = || things.iter().filter(|t| is_pad(t.1));
    let flat = |layer: u8| own().any(|t| t.1.kind == Kind::Flat && t.1.layer == layer);
    let back = match (flat(1), flat(3)) {
        (false, true) => true,
        (true, _) => false,
        // Holes go through, so only what is printed says it.
        _ => designator.or(value).or(things.iter().map(|t| t.1).find(|t| is_print(t))).is_some_and(|t| t.layer == 4),
    };
    let field = |name: &str, t: Option<&Thing>| {
        let text = match t {
            Some(t) if layer(t.layer).is_some_and(|l| l != Layer::EDGE) => texts::text(t, layer(t.layer).unwrap_or(Layer::F_SILK)),
            Some(t) => Text::hidden(t.text.clone(), back),
            None => Text::hidden("", back),
        };
        Field { name: name.to_owned(), text }
    };
    let mut f = Footprint {
        key,
        back,
        angle: Angle(said.map_or(0.0, |p| p.turn).rem_euclid(360.0)),
        fields: vec![field("Reference", designator), field("Value", value)],
        ..Footprint::default()
    };
    let mut spots = Vec::new();
    let mut left = Drawn::default();
    for (i, t) in things {
        match t.kind {
            Kind::Pad | Kind::Flat => {
                let number = (own().position(|o| o.0 == *i).unwrap_or(0) + 1).to_string();
                spots.push((*i, f.pads.len()));
                f.pads.push(pads::pad(t, &number, copper));
            }
            Kind::Text => {
                let is_field = [designator, value].iter().flatten().any(|o| std::ptr::eq(*o, *t));
                if !is_field && let Some(l) = layer(t.layer) {
                    f.texts.push(texts::text(t, if l == Layer::EDGE { Layer::CMTS } else { l }));
                }
            }
            _ => {
                let mut drawn = Drawn::default();
                drawn.add(t);
                let (own, others): (Vec<_>, Vec<_>) = drawn.drawings.into_iter().partition(|d| d.layers.iter().all(|l| !l.is_copper() && l != Layer::EDGE));
                f.drawings.extend(own);
                left.drawings.extend(others);
                left.tracks.extend(drawn.tracks);
            }
        }
    }
    let middles = Rect::of(f.pads.iter().map(|p| p.position));
    let around = if middles.is_empty() { Rect::of(f.texts.iter().chain(f.fields.iter().map(|f| &f.text)).map(|t| t.position)) } else { middles };
    f.position = if around.is_empty() { place((things[0].1.x, things[0].1.y)) } else { pt(around.min.x + (around.max.x - around.min.x) / 2, around.min.y + (around.max.y - around.min.y) / 2) };
    settle(&mut f);
    let letters: String = f.reference().chars().take_while(|c| c.is_alphabetic()).collect();
    let package = said.map_or("", |p| p.package.trim());
    f.name = match (package, letters.as_str()) {
        ("", "") => format!("Part-{}", f.pads.len()),
        ("", l) => format!("{l}-{}", f.pads.len()),
        (p, _) => p.to_owned(),
    };
    if let Some(about) = said.map(|p| p.comment.trim()).filter(|c| !c.is_empty()) {
        about.clone_into(&mut f.description);
        f.fields.push(Field { name: "Comment".to_owned(), text: Text::hidden(about, back) });
    }
    f.mounting = Mounting::of(&f.pads);
    (f, spots, left)
}

/// Measures the things of a part from its place. Until then they are where they are on the board.
fn settle(f: &mut Footprint) {
    let (at, turn) = (f.position, f.angle);
    let local = |p: Pt| (p - at).rotated(-turn);
    for p in &mut f.pads {
        p.position = local(p.position);
        p.angle = Angle((p.angle.0 - turn.0).rem_euclid(360.0));
    }
    f.drawings.iter_mut().for_each(|d| d.geometry = map_geometry(&d.geometry, &local));
    f.texts.iter_mut().chain(f.fields.iter_mut().map(|f| &mut f.text)).for_each(|t| t.position = local(t.position));
}

/// A part of the library.
pub fn library(name: &str, d: &Design) -> Option<Library> {
    let copper = LayerSet::of(&[Layer::F_CU, Layer::B_CU]);
    let things: Vec<(usize, &Thing)> = d.things.iter().enumerate().collect();
    if !things.iter().any(|t| is_pad(t.1)) {
        return None;
    }
    let mut report = Report::default();
    let (mut f, _, left) = part("part".to_owned(), &things, &copper);
    for mut d in left.drawings.into_iter().chain(left.tracks.iter().map(crate::board::drawn)) {
        d.geometry = map_geometry(&d.geometry, &|p| f.local(p));
        f.drawings.push(d);
    }
    f.join_copper();
    f.name = name.to_owned();
    if f.pads.len() > 1 {
        report.add(Level::Info, crate::board::NUMBERS);
    }
    let mut out = Library { source: PROGRAM.to_owned(), report, ..Library::default() };
    let board = Board { nets: vec![String::new()], layers: crate::board::layers(false), footprints: vec![f], thickness: 1_600_000, ..Board::default() };
    out.add_footprints(board, Models::default());
    Some(out)
}
