//! One more cable at a plug that has one already: which of its pins it takes.

use crate::file::{By, Cable, End, Link, Product, Shield};
use crate::member::{Member, Net};
use crate::names::plain;
use crate::whole::Whole;
use crate::wires::{by_name, may_be_same_supply};
use ecad_roles::NetKind;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Whether two nets are meant to be one.
fn belong(a: &Net, b: &Net) -> bool {
    match (a.kind, b.kind) {
        (NetKind::Ground, NetKind::Ground) => true,
        (NetKind::Supply, NetKind::Supply) => may_be_same_supply(a, b),
        (NetKind::Signal, NetKind::Signal) => a.own_name().is_some_and(|a| b.own_name().is_some_and(|b| plain(&a) == plain(&b))),
        _ => false,
    }
}

/// The cable that joins two plugs, one of which may have cables already. Pins that others use are taken only where the
/// nets are the same, such as a supply, its ground, or a bus. All others stay free.
fn branched(whole: &Whole, ends: [End; 2], length_mm: f64) -> Link {
    let product = whole.product;
    let mut link = Link::new(ends[0].clone(), ends[1].clone(), By::Cable(Cable { length_mm, wire_mm2: None, shield: Shield::None }));
    let taken: [BTreeSet<&str>; 2] = [0, 1].map(|k| {
        let others = product.links.iter().zip(&whole.links).filter(|(l, _)| l.has(&ends[k]) && !l.ends.iter().all(|e| ends.contains(e)));
        let side = |l: &Link| usize::from(l.ends[1] == ends[k]);
        others.map(|(l, s)| (side(l), s)).flat_map(|(side, s)| s.wires.iter().map(move |w| &*w.numbers[side])).collect()
    });
    let seen = whole.see(&link);
    link.pins = by_name(whole, &seen);
    if taken.iter().all(BTreeSet::is_empty) {
        return link;
    }
    let seen = whole.see(&link);
    let pins: Vec<[String; 2]> = seen
        .wires
        .iter()
        .filter(|w| {
            let is_shared = (0..2).any(|k| taken[k].contains(&*w.numbers[k]));
            let nets = whole.nets_of(&seen, w).map(|n| n.and_then(|n| whole.net(n)));
            match nets {
                [Some(a), Some(b)] => belong(a, b) || !is_shared,
                _ => false,
            }
        })
        .map(|w| w.numbers.clone())
        .collect();
    link.pins = Some(pins);
    link
}

/// Joins two plugs by one more cable, and leaves the cables that are at them already: together they are one cable that
/// branches. Its pins are found by the names of the nets if nobody says them. A pin that led nowhere in another cable goes
/// to this one. Gives the place of the link.
pub fn branch(product: &mut Product, boards: &[Option<Arc<Member>>], ends: [End; 2], length_mm: f64, pins: Option<Vec<[String; 2]>>) -> Result<usize, String> {
    let whole = Whole::new(product, boards.to_vec());
    for e in &ends {
        whole.plug(e)?;
    }
    let mut link = branched(&whole, ends.clone(), length_mm);
    link.pins = pins.or(link.pins);
    if link.pins.as_ref().is_some_and(Vec::is_empty) {
        return Err(format!("nothing at {} belongs to {}, by the names of the nets", ends[0], ends[1]));
    }
    let new = whole.see(&link);
    let mut freed: Vec<(usize, Vec<[String; 2]>)> = Vec::new();
    for (i, (l, seen)) in product.links.iter().zip(&whole.links).enumerate().filter(|(_, (l, _))| l.cable().is_some()) {
        let Some((k, own)) = (0..2).find_map(|k| Some((k, (0..2).find(|n| l.ends[k] == ends[*n])?))) else { continue };
        let leads_on = |w: &crate::Wire| {
            let nets = whole.nets_of(seen, w).map(|n| n.and_then(|n| whole.net(n)));
            matches!(nets, [Some(a), Some(b)] if belong(a, b))
        };
        let is_needed = |w: &crate::Wire| new.wires.iter().any(|n| n.numbers[own] == w.numbers[k]);
        let kept: Vec<[String; 2]> = seen.wires.iter().filter(|w| leads_on(w) || !is_needed(w)).map(|w| w.numbers.clone()).collect();
        if kept.len() < seen.wires.len() && !kept.is_empty() {
            freed.push((i, kept));
        }
    }
    let mut next = product.clone();
    for (i, pins) in freed {
        next.links[i].pins = Some(pins);
    }
    let at = next.lay_branch(link)?;
    *product = next;
    Ok(at)
}
