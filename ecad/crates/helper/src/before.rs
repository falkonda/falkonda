//! Draws a filter, or a circuit that protects, between a plug and what it feeds. The pins of the plug get a net of their own, the wires that led to
//! them go away as far as they led nowhere else, and the filter joins the two.

use crate::place::{At, DOWN, Drawer, LEFT, Plan, RIGHT, Thing, Tip, UP, carry_out, steps, width_of};
use crate::room::{Room, STEP, Shape, on};
use ecad_edit::EditError;
use ecad_geom::{Pt, Rect, pt};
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
    /// A transistor in the supply, in place of the coil, that closes when it comes the wrong way round.
    Back,
    /// One behind it that closes when it gets too high.
    Over,
    /// From their gates to ground, and a diode that holds the gates.
    Gate,
    GateZener,
    /// Closes the second transistor, with the resistor at its base, its diode to ground, and the resistor before that.
    Off,
    OffZener,
    OffBase,
    OffLine,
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
    pub left: Option<String>,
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

/// What goes before one net of a plug.
#[derive(Clone, PartialEq, Debug)]
pub struct Job {
    /// The numbers of its pins.
    pub pins: Vec<String>,
    /// What the net behind is called if nobody gave it a name.
    pub name: String,
    /// What the name of the net at the plug has behind it: `_IN`.
    pub mark: &'static str,
    pub pieces: Vec<Piece>,
}

/// Draws a filter before a part that power comes in through. `title` is what undoing it is called, `supply` and
/// `ground` are the numbers of its pins.
pub fn before(
    design: &mut Design,
    title: &str,
    plug: &str,
    supply: &[String],
    ground: &[String],
    pieces: &[Piece],
) -> Result<Put, EditError> {
    before_all(design, title, plug, ground, &[Job { pins: supply.to_vec(), name: "VIN".to_owned(), mark: "_IN", pieces: pieces.to_vec() }])
}

/// The same for several nets of a plug, in one step that can be undone. A plug without ground gets that of the board.
pub fn before_all(design: &mut Design, title: &str, plug: &str, ground: &[String], jobs: &[Job]) -> Result<Put, EditError> {
    let nets = Nets::new(design);
    let left = |why: String| Ok(Put { left: Some(why), ..Put::default() });
    let supplies: Vec<Vec<At>> = jobs.iter().map(|j| pins(design, &nets, plug, &j.pins)).collect();
    let ground = pins(design, &nets, plug, ground);
    let needs_low = jobs.iter().flat_map(|j| &j.pieces).any(|p| p.spot == Spot::Choke);
    if supplies.is_empty() || supplies.iter().any(Vec::is_empty) || needs_low && ground.is_empty() {
        return left(format!("{plug} isn't in the schematic with these pins. Bring the board and the schematic together first"));
    }
    let low = ground.first().copied();
    let sheet = design.parts[supplies[0][0].part].sheet;
    if supplies.iter().flatten().chain(&ground).any(|p| design.parts[p.part].sheet != sheet) {
        return left(format!("the pins of {plug} are on more than one page"));
    }
    if supplies.iter().any(|s| s[0].net.is_none()) || low.is_some_and(|l| l.net.is_none()) {
        return left(format!("the pins of {plug} aren't connected in the schematic"));
    }
    let low_net = low.and_then(|l| l.net);
    let is_other = |(i, s): (usize, &Vec<At>)| {
        let own = s[0].net;
        s.iter().any(|p| p.net != own) || own == low_net || supplies[..i].iter().any(|o| o[0].net == own)
    };
    if supplies.iter().enumerate().any(is_other) {
        return left(format!("the pins of {plug} are connected in another way in the schematic than on the board"));
    }
    let ground: Vec<At> = ground.into_iter().filter(|p| p.net == low_net).collect();
    let mut drawer = Drawer::new(design, &nets);
    let mut room = Room::new(design, sheet);

    let owns: Option<Vec<Cut>> = supplies.iter().map(|s| cut(design, &nets, s[0].net?, sheet, s)).collect();
    let lower = if needs_low { low_net.and_then(|n| cut(design, &nets, n, sheet, &ground)) } else { Some(Cut::default()) };
    let (Some(owns), Some(lower)) = (owns, lower) else {
        return left(format!("another part sits right on a pin of {plug}. Draw a wire between them first"));
    };
    let gone: Vec<NodeId> = owns.iter().chain([&lower]).flat_map(|c| &c.erased).copied().collect();
    room.free(design, sheet, &gone);
    drawer.rooms.insert(sheet, room);
    drawer.things.extend(gone.iter().map(|n| Thing::Erase(*n)));
    drawer.things.extend(owns.iter().chain([&lower]).flat_map(|c| &c.wires).map(|w| Thing::Wire(w.clone())));

    let mut splits = Vec::new();
    let places = |pins: &[At]| pins.iter().map(|p| (p.part, p.index)).collect::<Vec<_>>();
    let mut called = None;
    for ((job, supply), own) in jobs.iter().zip(&supplies).zip(&owns) {
        let has_choke = job.pieces.iter().any(|p| p.spot == Spot::Choke);
        let low = low.filter(|_| has_choke).map(|l| (l, &ground[..], &lower));
        splits.push(places(supply));
        splits.extend(has_choke.then(|| places(&ground)));
        let tip = low_tip(&drawer, ground.first().copied());
        match draw(&mut drawer, plug, sheet, supply, own, low, tip, job) {
            Ok(name) => _ = called.get_or_insert(name),
            Err(why) => return left(why),
        }
    }
    let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, splits, names: drawer.names };
    let parts = carry_out(design, title, &nets, &[plan])?;
    Ok(Put { parts, name: called.unwrap_or_default(), left: None })
}

fn low_tip(drawer: &Drawer, low: Option<At>) -> Tip {
    low.and_then(|l| drawer.given(l)).unwrap_or_else(|| Tip::Power(drawer.ground.clone()))
}

/// Draws one of them. `low` is there if it parts ground too: its first pin, all of them, and what was taken off. Gives
/// the name of the net at the plug, or says why not.
#[allow(clippy::too_many_arguments)]
fn draw(
    drawer: &mut Drawer,
    plug: &str,
    sheet: usize,
    supply: &[At],
    own: &Cut,
    low: Option<(At, &[At], &Cut)>,
    low_tip: Tip,
    job: &Job,
) -> Result<String, String> {
    let (first, pieces) = (supply[0], &job.pieces[..]);
    // How the rest of the net is reached. If nobody gave it a name, it gets one where the wire came in.
    let mut goes_on = |at: At, cut: &Cut, name: &str| {
        drawer.given(at).or_else(|| {
            let &(end, out) = cut.ends.first()?;
            let tip = Tip::Label(LabelKind::Local, free_name(drawer, name));
            drawer.things.push(Thing::Tip { tip: tip.clone(), at: end, out, ground: false });
            Some(tip)
        })
    };
    let to = goes_on(first, own, &job.name);
    let low_tip = match low {
        Some((at, _, cut)) => goes_on(at, cut, "GND"),
        None => Some(low_tip),
    };
    let (Some(to), Some(low_tip)) = (to, low_tip) else {
        return Err(format!("the net at {plug} has no name on this page. Put a label on it first"));
    };

    // The pins of the plug get names of their own.
    let mut name_pins = |pins: &[At], tip: &Tip| {
        let (Tip::Power(base) | Tip::Label(_, base)) = tip;
        let own = Tip::Label(LabelKind::Local, free_name(drawer, &format!("{base}{}", job.mark)));
        drawer.name_pins(pins, &own);
        own
    };
    let from = name_pins(supply, &to);
    let low_from = low.map(|l| name_pins(l.1, &low_tip));

    let words = pieces.iter().filter(|p| !matches!(p.spot, Spot::Choke | Spot::Coil)).map(|p| p.value.chars().count());
    let pitch = (words.max().unwrap_or(4) as i32 + 7) / 2 * 2;
    let lead = |tip: &Tip| (width_of(tip) / STEP + 2) / 2 * 2;
    let left_side = lead(&from).max(low_from.as_ref().map_or(0, lead));
    let has = |spot: Spot| pieces.iter().filter(|p| p.spot == spot).count() as i32;
    let across = has(Spot::First) + has(Spot::Behind);
    let long = left_side + 12 * has(Spot::Choke) + 10 * has(Spot::Coil) + pitch * across + 4 + lead(&to);
    let switches = switches(pieces);
    let long = long + switches.as_ref().map_or(0, |s| s.long);
    let low_end = match &switches {
        Some(s) => s.high,
        None if has(Spot::Resistor) > 0 => 13,
        None => 7,
    };
    let size = pt(long * STEP, (7 + low_end + 5) * STEP);
    let near = first.tip + steps(first.out, 8 + left_side) + pt(first.out.x * size.x / 2, first.out.y * size.y / 2);
    let Some(corner) = drawer.rooms[&sheet].place(size, near, first.tip) else {
        return Err("there is no room for it on the page. Take a larger page, or move something".to_owned());
    };
    if let Some(room) = drawer.rooms.get_mut(&sheet) {
        room.take(&Shape { boxes: vec![Rect { min: corner, max: corner + size }], ..Shape::default() });
    }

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
        things.push(part(p, at(x, 3), if is_diode(p) { 3 } else { 0 }));
        things.push(lowest(at(x, 6)));
        x += pitch;
    }
    if let Some(p) = of(Spot::Coil).next() {
        // Not farther from the last capacitor than it has to be.
        things.push(Thing::Wire(vec![at(start, 0), at(x, 0)]));
        things.push(part(p, at(x + 3, 0), if is_diode(p) { 2 } else { 1 }));
        (start, x) = (x + 6, x + 8);
    }
    if let Some(s) = switches {
        things.extend(s.parts.into_iter().map(|(p, x, y, quarters)| part(p, at(start + x, y), quarters)));
        things.extend(s.wires.into_iter().map(|w| Thing::Wire(w.into_iter().map(|(x, y)| at(start + x, y)).collect())));
        things.extend(s.lows.into_iter().map(|(x, y)| lowest(at(start + x, y))));
        (start, x) = (start + s.long, start + s.long + 2);
    }
    let resistor = of(Spot::Resistor).next();
    let behind = has(Spot::Behind);
    for (i, p) in of(Spot::Behind).enumerate() {
        things.push(part(p, at(x, 3), if is_diode(p) { 3 } else { 0 }));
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

    let (Tip::Power(name) | Tip::Label(_, name)) = from;
    Ok(name)
}

/// Whether a part is a diode, which lies with its cathode to the left.
fn is_diode(p: &Piece) -> bool {
    p.symbol.starts_with("Device:D_")
}

/// Transistors in a line with what they need, in steps from where the line begins.
struct Switches<'a> {
    /// Each with its middle and how it is turned.
    parts: Vec<(&'a Piece, i32, i32, u32)>,
    wires: Vec<Vec<(i32, i32)>>,
    /// Where ground goes.
    lows: Vec<(i32, i32)>,
    /// How far the line goes on, and how deep it gets.
    long: i32,
    high: i32,
}

/// Lays out the transistors: both have their sources in the middle, and one line under them joins their gates.
fn switches(pieces: &[Piece]) -> Option<Switches<'_>> {
    let of = |spot: Spot| pieces.iter().find(|p| p.spot == spot);
    let (back, over) = (of(Spot::Back), of(Spot::Over));
    if back.is_none() && over.is_none() {
        return None;
    }
    let mut out = Switches { parts: Vec::new(), wires: Vec::new(), lows: Vec::new(), long: 0, high: 0 };
    /// How deep the line of the gates lies.
    const LINE: i32 = 10;
    /// Room for the name of a part beside it.
    const NAME: i32 = 12;
    let mut x = 0;
    let mut gates = Vec::new();
    if let Some(p) = back {
        out.parts.push((p, 4, 2, 1));
        gates.push(4);
        x = 8;
    }
    let middle = x;
    if let Some(p) = of(Spot::GateZener) {
        x += 6;
        out.parts.push((p, x, 3, 3));
        out.wires.push(vec![(x, 6), (x, LINE)]);
        gates.push(x);
        x += NAME - 4;
    }
    if let (Some(off), Some(zener), Some(base), Some(line)) = (of(Spot::Off), of(Spot::OffZener), of(Spot::OffBase), of(Spot::OffLine)) {
        // Its emitter on top, its base to the right.
        x += 6;
        out.parts.push((off, x, 6, 2));
        out.wires.extend([vec![(x - 2, 0), (x - 2, 2)], vec![(x + 4, 6), (x + NAME, 6), (x + NAME, LINE + 2)]]);
        gates.push(x - 2);
        x += NAME;
        out.parts.extend([(base, x, 3, 0), (line, x, LINE + 5, 0), (zener, x, LINE + 11, 3)]);
        out.lows.push((x, LINE + 14));
        out.high = LINE + 15;
        x += 6;
    }
    if let Some(p) = over {
        let center = x + 4;
        out.wires.push(vec![(middle, 0), (x, 0)]);
        out.parts.push((p, center, 2, 7));
        gates.push(center);
        x += 8;
    } else if x > middle {
        out.wires.push(vec![(middle, 0), (x, 0)]);
    }
    for g in back.map(|_| 4).into_iter().chain(over.map(|_| x - 4)) {
        out.wires.push(vec![(g, 6), (g, LINE)]);
    }
    gates.sort();
    if let Some(first) = gates.first() {
        out.wires.extend(gates.windows(2).map(|w| vec![(w[0], LINE), (w[1], LINE)]));
        if let Some(p) = of(Spot::Gate) {
            out.parts.push((p, *first, LINE + 3, 0));
            out.lows.push((*first, LINE + 6));
            out.high = out.high.max(LINE + 7);
        }
    }
    out.long = x;
    Some(out)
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
