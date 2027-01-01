//! Draws a filter between a plug and what it feeds. The pins of the plug get a net of their own, the wires that led to
//! them go away as far as they led nowhere else, and the filter joins the two.

use ecad_say::{Said, say, word};
use crate::place::{At, DOWN, Drawer, LEFT, Plan, RIGHT, Thing, Tip, UP, carry_out, steps, width_of};
use crate::room::{Room, STEP, on};
use ecad_edit::EditError;
use ecad_geom::{Pt, pt};
use ecad_schematic::{Design, Item, LabelKind, Nets, Power};
use ecad_sexpr::NodeId;
use std::collections::{BTreeMap, BTreeSet};

/// Where a part of a filter goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// In both wires, right at the plug.
    Choke,
    /// From the supply to ground, before the coil.
    First,
    /// In the supply.
    Coil,
    /// From the supply to ground, behind the coil.
    Behind,
    /// Between the capacitors behind the coil and ground.
    Resistor,
}

/// A part of a filter.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub spot: Spot,
    /// Such as `Device:C`.
    pub symbol: String,
    pub value: String,
    pub footprint: String,
}

/// What was drawn.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Put {
    /// The references of the new parts.
    pub parts: Vec<String>,
    /// What the net at the plug is called now.
    pub name: String,
    /// Why nothing was drawn.
    pub left: Option<Said>,
}

/// What is taken off a page to free some pins.
#[derive(Default)]
struct Cut {
    erased: Vec<NodeId>,
    /// What stays of wires that lose a piece.
    wires: Vec<Vec<Pt>>,
    /// Where the way ends that was taken off, and where it went from there.
    ends: Vec<(Pt, Pt)>,
}

/// What a net has at a point.
enum Held {
    /// Something that needs the net.
    Kept,
    /// Only a name of it.
    Name(NodeId),
}

/// Draws a filter before a part that power comes in through. `supply` and `ground` are the numbers of its pins.
pub fn before(
    design: &mut Design,
    plug: &str,
    supply: &[String],
    ground: &[String],
    pieces: &[Piece],
) -> Result<Put, EditError> {
    let nets = Nets::new(design);
    let left = |why: Said| Ok(Put { left: Some(why), ..Put::default() });
    let found = [supply, ground].map(|numbers| pins(design, &nets, plug, numbers));
    let [supply, ground] = found;
    let (Some(first), Some(low)) = (supply.first().copied(), ground.first().copied()) else {
        return left(say!("{plug} isn't in the schematic with these pins. Bring the board and the schematic together first"));
    };
    let sheet = design.parts[first.part].sheet;
    if supply.iter().chain(&ground).any(|p| design.parts[p.part].sheet != sheet) {
        return left(say!("the pins of {plug} are on more than one page"));
    }
    let (Some(net), Some(low_net)) = (first.net, low.net) else {
        return left(say!("the pins of {plug} aren't connected in the schematic"));
    };
    if supply.iter().any(|p| p.net != first.net) || net == low_net {
        return left(say!("the pins of {plug} are connected in another way in the schematic than on the board"));
    }
    let has_choke = pieces.iter().any(|p| p.spot == Spot::Choke);
    let ground: Vec<At> = ground.into_iter().filter(|p| p.net == low.net).collect();
    let mut drawer = Drawer::new(design, &nets);
    let mut room = Room::new(design, sheet);

    let cuts = [(net, &supply, true), (low_net, &ground, has_choke)].map(|(net, pins, is_cut)| match is_cut {
        true => cut(design, &nets, net, sheet, pins),
        false => Some(Cut::default()),
    });
    let [Some(own), Some(lower)] = cuts else {
        return left(say!("another part sits right on a pin of {plug}. Draw a wire between them first"));
    };
    let gone: Vec<NodeId> = own.erased.iter().chain(&lower.erased).copied().collect();
    room.free(design, sheet, &gone);
    drawer.rooms.insert(sheet, room);
    drawer.things.extend(gone.iter().map(|n| Thing::Erase(*n)));
    drawer.things.extend(own.wires.iter().chain(&lower.wires).map(|w| Thing::Wire(w.clone())));

    // How the rest of the net is reached. If nobody gave it a name, it gets one where the wire came in.
    let mut goes_on = |at: At, cut: &Cut, name: &str| {
        drawer.given(at).or_else(|| {
            let &(end, out) = cut.ends.first()?;
            let tip = Tip::Label(LabelKind::Local, free_name(&drawer, name));
            drawer.things.push(Thing::Tip { tip: tip.clone(), at: end, out, ground: false });
            Some(tip)
        })
    };
    let to = goes_on(first, &own, "VIN");
    let low_tip = match has_choke {
        true => goes_on(low, &lower, "GND"),
        false => drawer.given(low).or(Some(Tip::Power(drawer.ground.clone()))),
    };
    let (Some(to), Some(low_tip)) = (to, low_tip) else {
        return left(say!("the net at {plug} has no name on this page. Put a label on it first"));
    };

    // The pins of the plug get names of their own.
    let mut name_pins = |pins: &[At], tip: &Tip| {
        let (Tip::Power(base) | Tip::Label(_, base)) = tip;
        let own = Tip::Label(LabelKind::Local, free_name(&drawer, &format!("{base}_IN")));
        drawer.name_pins(pins, &own);
        own
    };
    let from = name_pins(&supply, &to);
    let low_from = has_choke.then(|| name_pins(&ground, &low_tip));

    let words = pieces.iter().filter(|p| !matches!(p.spot, Spot::Choke | Spot::Coil)).map(|p| p.value.chars().count());
    let pitch = (words.max().unwrap_or(4) as i32 + 7) / 2 * 2;
    let lead = |tip: &Tip| (width_of(tip) / STEP + 2) / 2 * 2;
    let left_side = lead(&from).max(low_from.as_ref().map_or(0, lead));
    let has = |spot: Spot| pieces.iter().filter(|p| p.spot == spot).count() as i32;
    let across = has(Spot::First) + has(Spot::Behind);
    let long = left_side + 12 * has(Spot::Choke) + 10 * has(Spot::Coil) + pitch * across + 4 + lead(&to);
    let low_end = if has(Spot::Resistor) > 0 { 13 } else { 7 };
    let size = pt(long * STEP, (7 + low_end + 5) * STEP);
    let near = first.tip + steps(first.out, 8 + left_side) + pt(first.out.x * size.x / 2, first.out.y * size.y / 2);
    let Some(corner) = drawer.rooms[&sheet].place(size, near, first.tip) else {
        return left(say!("there is no room for it on the page. Take a larger page, or move something"));
    };

    let rail = corner + steps(DOWN, 7) + steps(RIGHT, left_side);
    let mut x = 0;
    let at = |x: i32, y: i32| rail + steps(RIGHT, x) + steps(DOWN, y);
    let mut things: Vec<Thing> = vec![Thing::Tip { tip: from.clone(), at: rail, out: LEFT, ground: false }];
    let part = |p: &Piece, at: Pt, quarters: u32| Thing::Part {
        lib: p.symbol.clone(),
        at,
        quarters,
        value: p.value.clone(),
        footprint: p.footprint.clone(),
    };
    let lowest = |at: Pt| match &low_tip {
        tip @ Tip::Power(_) => Thing::Tip { tip: tip.clone(), at, out: DOWN, ground: true },
        tip => Thing::Tip { tip: tip.clone(), at, out: DOWN, ground: false },
    };
    // Where the wire began that goes on now.
    let mut start = 0;
    let of = |spot: Spot| pieces.iter().filter(move |p| p.spot == spot);
    if let (Some(choke), Some(low)) = (of(Spot::Choke).next(), &low_from) {
        things.push(Thing::Wire(vec![at(0, 0), at(2, 0)]));
        things.push(part(choke, at(6, 2), 0));
        things.push(Thing::Wire(vec![at(0, 4), at(2, 4)]));
        things.push(Thing::Tip { tip: low.clone(), at: at(0, 4), out: LEFT, ground: false });
        things.push(Thing::Wire(vec![at(10, 4), at(10, 6)]));
        things.push(lowest(at(10, 6)));
        (start, x) = (10, 10);
    }
    x += 2;
    for p in of(Spot::First) {
        things.push(part(p, at(x, 3), 0));
        things.push(lowest(at(x, 6)));
        x += pitch;
    }
    if let Some(p) = of(Spot::Coil).next() {
        // Not farther from the last capacitor than it has to be.
        things.push(Thing::Wire(vec![at(start, 0), at(x, 0)]));
        things.push(part(p, at(x + 3, 0), 1));
        (start, x) = (x + 6, x + 8);
    }
    let resistor = of(Spot::Resistor).next();
    let behind = has(Spot::Behind);
    for (i, p) in of(Spot::Behind).enumerate() {
        things.push(part(p, at(x, 3), 0));
        if resistor.is_none() {
            things.push(lowest(at(x, 6)));
        } else if i > 0 {
            things.push(Thing::Wire(vec![at(x - pitch, 6), at(x, 6)]));
        }
        x += pitch;
    }
    if let Some(p) = resistor {
        let x = x - pitch * behind;
        things.push(part(p, at(x, 9), 0));
        things.push(lowest(at(x, 12)));
    }
    let end = if behind > 0 { x - pitch + 4 } else { x };
    things.push(Thing::Wire(vec![at(start, 0), at(end, 0)]));
    let out = if let Tip::Power(_) = to { UP } else { RIGHT };
    things.push(Thing::Tip { tip: to, at: at(end, 0), out, ground: false });
    drawer.things.extend(things);

    let places = |pins: &[At]| pins.iter().map(|p| (p.part, p.index)).collect::<Vec<_>>();
    let mut splits = vec![places(&supply)];
    splits.extend(has_choke.then(|| places(&ground)));
    let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, splits, names: drawer.names };
    let parts = carry_out(design, word!("Add an EMI filter"), &nets, &[plan])?;
    let (Tip::Power(name) | Tip::Label(_, name)) = from;
    Ok(Put { parts, name, left: None })
}

/// The pins of a part with these numbers, and what is hidden below them.
fn pins(design: &Design, nets: &Nets, reference: &str, numbers: &[String]) -> Vec<At> {
    let mut out = Vec::new();
    for (part, p) in design.parts.iter().enumerate().filter(|(_, p)| p.reference == reference) {
        let turn = design.symbol(p).turn;
        for placed in design.pins(p).filter(|q| numbers.iter().any(|n| *n == q.pin.number)) {
            let is_it = |i: &Item| matches!(*i, Item::Pin { part: a, pin: b } if (a as usize, b as usize) == (part, placed.index));
            let net = nets.all.iter().position(|n| n.items.iter().any(|(_, i)| is_it(i)));
            let (x, y) = [(-1, 0), (0, 1), (1, 0), (0, -1)][usize::from(placed.pin.angle / 90 % 4)];
            out.push(At { part, index: placed.index, net, group: None, tip: placed.at, out: turn.apply(pt(x, y)) });
        }
    }
    out
}

/// This name, or with a number behind it if there is one like it.
fn free_name(drawer: &Drawer, name: &str) -> String {
    let all = std::iter::once(name.to_owned()).chain((2..).map(|k| format!("{name}{k}")));
    let is_made = |n: &String| {
        let is_it = |t: &Thing| matches!(t, Thing::Tip { tip: Tip::Power(m) | Tip::Label(_, m), .. } if m == n);
        drawer.things.iter().any(is_it)
    };
    all.into_iter().find(|n| !drawer.is_taken(n) && !is_made(n)).unwrap_or_default()
}

/// Takes the wires off the page that lead from these pins to the next thing on their net. Nothing if something sits
/// right on them.
fn cut(design: &Design, nets: &Nets, net: usize, sheet: usize, pins: &[At]) -> Option<Cut> {
    let page = design.page(sheet);
    let tips: BTreeSet<(i32, i32)> = pins.iter().map(|p| (p.tip.x, p.tip.y)).collect();
    let key = |p: Pt| (p.x, p.y);
    let mut held: BTreeMap<(i32, i32), Vec<Held>> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut spots: Vec<Pt> = pins.iter().map(|p| p.tip).collect();
    for (_, item) in nets.all[net].items.iter().filter(|i| i.0 == sheet) {
        let (at, what) = match *item {
            Item::Pin { part, pin } => {
                if pins.iter().any(|p| (p.part, p.index) == (part as usize, pin as usize)) {
                    continue;
                }
                let p = &design.parts[part as usize];
                let symbol = design.symbol(p);
                let is_name = page.lib(symbol).is_some_and(|l| l.power != Power::No) && p.value != "PWR_FLAG";
                let at = design.pins(p).find(|q| q.index == pin as usize)?.at;
                (at, if is_name { Held::Name(symbol.node) } else { Held::Kept })
            }
            Item::Label(l) => {
                let l = &page.labels[l as usize];
                let is_name = matches!(l.kind, LabelKind::Global | LabelKind::Local);
                (l.at, if is_name { Held::Name(l.node) } else { Held::Kept })
            }
            Item::SheetPin { sheet, pin } => (page.sheets[sheet as usize].pins[pin as usize].at, Held::Kept),
            Item::Directive(d) => (page.directives[d as usize].at, Held::Kept),
            Item::BusEntry(e) => {
                let e = &page.bus_entries[e as usize];
                held.entry(key(e.from)).or_default().push(Held::Kept);
                spots.push(e.from);
                (e.to, Held::Kept)
            }
            Item::NoConnect(m) => (page.no_connects[m as usize].at, Held::Kept),
            Item::Line(l) => {
                let l = &page.lines[l as usize];
                lines.push(l);
                spots.extend([l.from, l.to]);
                continue;
            }
            Item::Junction(_) => continue,
        };
        held.entry(key(at)).or_default().push(what);
        spots.push(at);
    }
    // All wires in pieces from one thing to the next.
    let mut pieces: Vec<(usize, [Pt; 2], bool)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let mut own: Vec<Pt> = spots.iter().copied().filter(|p| on([l.from, l.to], *p)).collect();
        own.sort_by_key(|p| ((p.x - l.from.x).abs().max((p.y - l.from.y).abs()), p.x, p.y));
        own.dedup();
        pieces.extend(own.windows(2).map(|w| (i, [w[0], w[1]], true)));
    }
    let mut out = Cut::default();
    let mut waiting: Vec<Pt> = Vec::new();
    for p in pins {
        for h in held.remove(&key(p.tip)).unwrap_or_default() {
            match h {
                Held::Kept => return None,
                Held::Name(node) => out.erased.push(node),
            }
        }
        waiting.push(p.tip);
    }
    while let Some(p) = waiting.pop() {
        for i in 0..pieces.len() {
            let (_, [a, b], is_there) = pieces[i];
            if !is_there || (a != p && b != p) {
                continue;
            }
            pieces[i].2 = false;
            let next = if a == p { b } else { a };
            if tips.contains(&key(next)) {
                continue;
            }
            let rest = pieces.iter().filter(|(_, ends, is_there)| *is_there && ends.contains(&next)).count();
            let own = held.get(&key(next));
            let is_name = own.is_some_and(|h| h.iter().all(|h| matches!(h, Held::Name(_))));
            if own.is_none() && rest == 1 {
                waiting.push(next);
            } else if is_name && rest == 0 {
                for h in held.remove(&key(next)).unwrap_or_default() {
                    if let Held::Name(node) = h {
                        out.erased.push(node);
                    }
                }
            } else if own.is_some() || rest > 0 {
                out.ends.push((next, pt((p.x - next.x).signum(), (p.y - next.y).signum())));
            }
        }
    }
    for (i, l) in lines.iter().enumerate() {
        let own = || pieces.iter().filter(|p| p.0 == i);
        if own().any(|p| !p.2) {
            out.erased.push(l.node);
            out.wires.extend(own().filter(|p| p.2).map(|p| p.1.to_vec()));
        }
    }
    out.erased.sort();
    out.erased.dedup();
    Some(out)
}
