//! Labels for the open pins of parts, each on a short wire, so that a chip with many pins is connected by names.
//!
//! No two pins get one name: what nobody asked for is not joined. Supplies are left alone, as two chips may call
//! different voltages VDD.

use crate::place::{Drawer, Plan, Thing, Tip, carry_out, steps, tip_box};
use crate::room::{Room, Shape};
use ecad_edit::EditError;
use ecad_geom::Pt;
use ecad_schematic::{Design, Item, LabelKind, Nets, PinKind};
use std::collections::HashSet;

/// What became of the pins, by their names, or their numbers where the name says nothing.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Named {
    /// The labels, as they are on the page.
    pub labels: Vec<String>,
    /// Pins that take or give a supply.
    pub supplies: Vec<String>,
    /// Pins with something in the way.
    pub crowded: Vec<String>,
}

/// What a pin is called on its net. Nothing if its name says nothing.
fn word(name: &str) -> Option<String> {
    let says = |n: &str| n.contains(|c: char| c.is_alphabetic());
    // A pin with several uses is called by the first: `PA5/SCK`.
    let first = name.split('/').find(|n| !n.is_empty())?;
    if let Some(low) = first.strip_prefix("~{").and_then(|n| n.strip_suffix('}')).filter(|n| !n.contains(['{', '}'])) {
        return says(low).then(|| format!("~{{{low}}}"));
    }
    let clean: String = first.chars().map(|c| if c.is_alphanumeric() || "+-_.".contains(c) { c } else { '_' }).collect();
    let clean = clean.trim_matches('_');
    (says(clean) && !clean.starts_with("Pin_")).then(|| clean.to_owned())
}

/// Puts a label on each open pin of these parts, which are places in `Design::parts`, all on one sheet.
pub fn name_pins(design: &mut Design, sheet: usize, parts: &[usize]) -> Result<Named, EditError> {
    let nets = Nets::new(design);
    let mut drawer = Drawer::new(design, &nets);
    let mut room = Room::new(design, sheet);
    let mut out = Named::default();
    // Who connects to nothing but itself.
    let mut open = HashSet::new();
    for net in &nets.all {
        if let [(_, Item::Pin { part, pin })] = net.items[..] {
            open.insert((part as usize, pin as usize));
        }
    }
    let mut pins = Vec::new();
    for &part in parts.iter().filter(|p| design.parts[**p].sheet == sheet) {
        let p = &design.parts[part];
        let turn = design.symbol(p).turn;
        for placed in design.pins(p) {
            if !open.contains(&(part, placed.index)) || placed.kind == PinKind::NoConnect {
                continue;
            }
            let called = word(placed.name);
            let told = called.clone().unwrap_or_else(|| placed.pin.number.clone());
            if matches!(placed.kind, PinKind::PowerIn | PinKind::PowerOut) {
                out.supplies.push(told);
                continue;
            }
            let (x, y) = [(-1, 0), (0, 1), (1, 0), (0, -1)][usize::from(placed.pin.angle / 90 % 4)];
            let way = turn.apply(Pt { x, y });
            room.exit(placed.at, way);
            pins.push((p.reference.trim_end_matches('?').to_owned(), placed.pin.number.clone(), called, told, placed.at, way));
        }
    }
    let mut count = std::collections::HashMap::new();
    for name in pins.iter().filter_map(|p| p.2.as_ref()) {
        *count.entry(name.clone()).or_insert(0) += 1;
    }
    for (i, (reference, number, called, told, at, way)) in pins.iter().enumerate() {
        // The name alone if it is the only one, else with the part, and with the number if that is not enough.
        let alone = called.as_ref().filter(|n| count[*n] == 1).cloned();
        let with_part = called.as_ref().map(|n| format!("{reference}_{n}"));
        let with_number = format!("{reference}_{number}");
        let name = [alone, with_part, Some(with_number)].into_iter().flatten().find(|n| !drawer.is_taken(n));
        let Some(name) = name else {
            out.crowded.push(told.clone());
            continue;
        };
        let tip = Tip::Label(LabelKind::Local, name.clone());
        // On a short wire if there is room, else right at the pin.
        let fits = [2, 0].into_iter().find_map(|long| {
            let end = *at + steps(*way, long);
            let lines = if long > 0 { vec![[*at, end]] } else { Vec::new() };
            let shape = Shape { boxes: vec![tip_box(&tip, end, *way)], lines, anchors: vec![*at, end] };
            room.cost(&shape).map(|_| (end, shape))
        });
        let Some((end, shape)) = fits else {
            out.crowded.push(told.clone());
            continue;
        };
        room.take(&shape);
        if end != *at {
            drawer.things.push(Thing::Wire(vec![*at, end]));
        }
        drawer.things.push(Thing::Tip { tip: tip.clone(), at: end, out: *way, ground: false });
        drawer.made.insert((usize::MAX, i, 0), tip);
        out.labels.push(name);
    }
    let things = drawer.things;
    if !things.is_empty() {
        let plan = Plan { sheet, things, joins: Vec::new(), splits: Vec::new(), names: Default::default() };
        carry_out(design, "Label pins", &nets, &[plan])?;
    }
    Ok(out)
}
