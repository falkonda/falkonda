//! Supplies that reach over a page into a block: what a block makes gets the symbol of its voltage at the pin of
//! the box, and a USB plug feeds what can run from its 5 V.

use ecad_say::word;
use crate::place::{At, Drawer, LEFT, Plan, RIGHT, Thing, Tip, UP, carry_out, steps, symbol, tip_box};
use crate::rail::Runs;
use crate::room::{Room, Shape};
use ecad_edit::EditError;
use ecad_geom::Pt;
use ecad_roles::NetKind;
use ecad_roles::supply::{Range, Rail, Source, needs, rails, source};
use ecad_schematic::{Design, DrawingKind, Item, Nets, Page, PinKind};

/// What comes out of a USB plug without asking for more.
const USB: f64 = 5.0;

/// What the page of a ready supply says about itself in its first line: the voltage it makes and those it was made
/// for, such as `3.3 V, 500 mA from 9 to 15 V, linear`.
fn made_for(page: &Page) -> Option<(f64, Range)> {
    let line = page.drawings.iter().find_map(|d| match &d.kind {
        DrawingKind::Note(n) => n.text.lines().next(),
        _ => None,
    }.filter(|l| l.contains(" V") && l.contains(" from ")))?;
    let output = line.split_once(" V")?.0.parse().ok()?;
    let from = line.split_once(" from ")?.1.split_once(" V")?.0;
    let (least, most) = from.split_once(" to ").unwrap_or((from, from));
    Some((output, Range { least: least.parse().ok()?, most: most.parse().ok()?, when: "" }))
}

/// A net that ends at a pin of a box on the page.
#[derive(Clone, Copy)]
pub(crate) struct Port {
    pub net: usize,
    pub at: Pt,
    pub out: Pt,
    /// Nothing is connected to it on this page.
    pub is_open: bool,
}

/// Where a net goes into a block, as seen from one sheet.
pub(crate) fn port_of(design: &Design, nets: &Nets, net: usize, sheet: usize) -> Option<Port> {
    let items = &nets.all.get(net)?.items;
    items.iter().find_map(|(s, item)| {
        let Item::SheetPin { sheet: b, pin } = *item else { return None };
        let block = design.page(*s).sheets.get(b as usize).filter(|_| *s == sheet)?;
        let at = block.pins.get(pin as usize).filter(|p| !p.vertical)?.at;
        let out = if at.x <= block.at.x { LEFT } else { RIGHT };
        let is_open = items.iter().filter(|(s, _)| *s == sheet).count() == 1;
        Some(Port { net, at, out, is_open })
    })
}

/// A plug that brings 5 V, and the net it is on in the end: behind its fuse, or the small resistor that takes the
/// jump away.
fn plugs(design: &Design, nets: &Nets) -> Vec<(String, usize)> {
    let stem = |r: &str, stems: &[&str]| stems.contains(&crate::view::letters(r));
    let mut out = Vec::new();
    for part in &design.parts {
        if !design.symbol(part).lib_id.starts_with("Connector:USB_") || part.reference.ends_with('?') {
            continue;
        }
        let on = |net: &usize| nets.all[*net].nodes.iter().any(|n| n.reference == part.reference && n.name == "VBUS");
        let Some(mut net) = (0..nets.all.len()).find(on) else { continue };
        let mut seen = vec![net];
        while let Some(next) = nets.all[net].nodes.iter().find_map(|n| {
            let value = design.parts.iter().find(|p| p.reference == n.reference).map_or("", |p| &p.value);
            let is_small = || ecad_roles::value::number(value.split(' ').next().unwrap_or("")).is_some_and(|v| v <= 1.0);
            let goes_on = stem(&n.reference, &["F", "FB"]) || stem(&n.reference, &["R"]) && is_small();
            let is_far = |m: &usize| {
                !seen.contains(m) && nets.all[*m].nodes.iter().any(|o| o.reference == n.reference && o.pin != n.pin)
            };
            goes_on.then(|| (0..nets.all.len()).find(is_far)).flatten()
        }) {
            net = next;
            seen.push(net);
        }
        out.push((part.reference.clone(), net));
    }
    out
}

/// A supply pin of a regulator or a chip that gets nothing yet, and where to reach it on the page.
struct Taker {
    pin: At,
    port: Option<Port>,
    range: Range,
    chip: String,
}

impl Drawer<'_> {
    /// A short wire out of a box, and a symbol above its end.
    pub(crate) fn stand_at(&mut self, sheet: usize, port: Port, tip: &Tip) -> bool {
        let Some(room) = self.rooms.get_mut(&sheet).filter(|_| port.is_open) else { return false };
        for (far, up) in [(2, 1), (3, 1), (4, 1), (2, 2), (4, 2), (6, 1), (6, 2), (8, 2), (4, 4), (8, 4)] {
            let side = port.at + steps(port.out, far);
            let end = side + steps(UP, up);
            let shape = Shape {
                boxes: vec![tip_box(tip, end, UP)],
                // At its own end it touches the box.
                lines: vec![[port.at + steps(port.out, 1), side], [side, end]],
                anchors: vec![port.at],
            };
            if room.cost(&shape).is_some() {
                room.take(&shape);
                self.things.push(Thing::Wire(vec![port.at, side, end]));
                self.things.push(Thing::Tip { tip: tip.clone(), at: end, out: UP, ground: false });
                return true;
            }
        }
        false
    }

    /// Any pin on a net, to say that it is joined.
    fn some_pin(&self, net: usize) -> Option<(usize, usize)> {
        self.nets.all[net].items.iter().find_map(|(_, i)| match *i {
            Item::Pin { part, pin } => Some((part as usize, pin as usize)),
            _ => None,
        })
    }

    /// The name of a net that everybody can use on any page, or a new one for its voltage. Nothing if another
    /// supply has that already.
    fn supply_name(&self, net: usize, volts: f64) -> Option<(String, bool, Vec<usize>)> {
        if let Some(name) = crate::place::power_name(self.design, self.nets, net) {
            return Some((name, false, Vec::new()));
        }
        let rail = Rail { part: 0, reference: String::new(), pin: String::new(), volts };
        let name = rail.name();
        symbol("power", &name)?;
        let same: Vec<usize> = (0..self.nets.all.len())
            .filter(|n| *n != net && self.nets.all[*n].name.rsplit('/').next() == Some(&name))
            .collect();
        let is_free = |n: &usize| !self.is_fed(*n) && crate::place::power_name(self.design, self.nets, *n).is_some();
        let is_new = self.made.values().any(|t| matches!(t, Tip::Power(n) | Tip::Label(_, n) if *n == name));
        (!is_new && same.iter().all(is_free)).then_some((name, true, same))
    }

    /// The supply pins on a page that get nothing, also those inside of its blocks.
    fn takers(&self, sheet: usize) -> Vec<Taker> {
        let mut out: Vec<Taker> = Vec::new();
        for chip in &self.view.chips {
            for p in chip.pins.iter().filter(|p| p.kind == PinKind::PowerIn && !p.crossed && !p.is_ground()) {
                let Some(pin) = self.pin_of(chip.part, &p.number) else { continue };
                let Some(net) = pin.group.or(pin.net) else { continue };
                let is_known = out.iter().any(|t| t.pin.key() == pin.key());
                if is_known || self.fed.contains(&net) || net < self.nets.all.len() && self.is_fed(net) {
                    continue;
                }
                let is_here = self.design.parts[pin.part].sheet == sheet;
                let port = port_of(self.design, self.nets, net, sheet).filter(|_| !is_here);
                if !is_here && port.is_none() {
                    continue;
                }
                let is_input = matches!(p.name.as_str(), "VI" | "VIN" | "IN");
                let asked = (is_input && ecad_roles::supply::is_regulator(&chip.library)).then(|| made_for(self.design.page(self.design.parts[pin.part].sheet))).flatten();
                let Some(range) = asked.map(|a| a.1).or_else(|| needs(self.design, pin.part, &p.name)) else { continue };
                out.push(Taker { pin, port, range, chip: chip.reference.clone() });
            }
        }
        out
    }
}

/// Gives the supplies that come out of blocks on a page the symbols of their voltages, and connects what can run
/// from them. One step to undo; nothing is drawn where it is not clear what belongs together.
pub fn join_supplies(design: &mut Design, sheet: usize) -> Result<Vec<Runs>, EditError> {
    design.as_one(word!("Connect the supplies"), |design| {
        let mut runs = name_ports(design, sheet)?;
        // What gives is known by its name from here on.
        let nets = Nets::new(design);
        let mut drawer = Drawer::new(design, &nets);
        drawer.rooms.insert(sheet, Room::new(design, sheet));
        for t in drawer.takers(sheet).into_iter().filter(|t| t.port.is_none()) {
            drawer.runs_from(t.pin);
        }
        if !drawer.things.is_empty() {
            runs.append(&mut drawer.runs);
            let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, names: drawer.names, splits: Vec::new() };
            carry_out(design, word!("Connect the supplies"), &nets, &[plan])?;
        }
        Ok(runs)
    })
}

fn name_ports(design: &mut Design, sheet: usize) -> Result<Vec<Runs>, EditError> {
    let nets = Nets::new(design);
    let mut drawer = Drawer::new(design, &nets);
    drawer.rooms.insert(sheet, Room::new(design, sheet));
    let blocks = 0..design.page(sheet).sheets.len();
    let made = blocks.filter_map(|block| {
        let volts = made_for(design.page(design.below(sheet, block)?))?.0;
        let pin = design.page(sheet).sheets[block].pins.iter().position(|p| p.name == "VOUT")?;
        let item = Item::SheetPin { sheet: block as u32, pin: pin as u32 };
        let net = nets.all.iter().find(|n| n.items.contains(&(sheet, item)))?;
        let (part, pin) = net.items.iter().find_map(|(_, i)| match *i {
            Item::Pin { part, pin } => Some((part as usize, pin as usize)),
            _ => None,
        })?;
        let pin = design.pin(&design.parts[part], pin)?.pin.number.clone();
        Some(Rail { part, reference: design.parts[part].reference.clone(), pin, volts })
    });
    for rail in rails(design).into_iter().chain(made.collect::<Vec<_>>()) {
        let Some(out) = drawer.pin_of(rail.part, &rail.pin).filter(|o| !drawer.made.contains_key(&o.key())) else { continue };
        let Some(port) = out.net.and_then(|n| port_of(design, &nets, n, sheet)) else { continue };
        if design.parts[out.part].sheet == sheet {
            continue;
        }
        let Some((name, is_new, same)) = drawer.supply_name(port.net, rail.volts) else { continue };
        let tip = Tip::Power(name);
        if is_new && !drawer.stand_at(sheet, port, &tip) {
            continue;
        }
        let joined = same.iter().filter_map(|n| drawer.some_pin(*n)).chain([(out.part, out.index)]).collect();
        drawer.joins.push(joined);
        for net in same {
            drawer.fed.insert(net);
        }
        drawer.made.insert(out.key(), tip);
    }
    for (plug, net) in plugs(design, &nets) {
        let port = port_of(design, &nets, net, sheet);
        let own = design.parts.iter().find(|p| p.reference == plug && p.sheet == sheet);
        if port.is_none() && own.is_none() {
            continue;
        }
        let Some((name, is_new, same)) = drawer.supply_name(net, USB) else { continue };
        let tip = Tip::Power(name);
        let Some(source_pin) = drawer.some_pin(net) else { continue };
        let fits = |t: &Taker| {
            let of = source(design, &nets, t.pin.part, pin_name(design, t.pin));
            t.range.fits(USB) && !matches!(of, Source::From(..))
        };
        let takers: Vec<Taker> = drawer.takers(sheet).into_iter().filter(fits).collect();
        if is_new {
            let is_named = match port {
                Some(port) => drawer.stand_at(sheet, port, &tip),
                // A plug on the page itself keeps its pin as it is until something runs from it.
                None => !takers.is_empty() && drawer.stand_on(net, sheet, &tip),
            };
            if !is_named {
                continue;
            }
        }
        let mut join = vec![source_pin];
        join.extend(same.iter().filter_map(|n| drawer.some_pin(*n)));
        for t in takers {
            let places = drawer.mates(t.pin);
            let is_done = match t.port {
                Some(port) => port.is_open && drawer.stand_at(sheet, port, &tip),
                None => drawer.reach(&places, &tip),
            };
            if !is_done {
                continue;
            }
            join.extend(places.iter().map(|p| (p.part, p.index)));
            drawer.fed.extend(t.pin.group.or(t.pin.net));
            drawer.made.insert(t.pin.key(), tip.clone());
            drawer.runs.push(Runs { chip: t.chip, from: plug.clone(), volts: USB, or: Vec::new() });
        }
        drawer.joins.push(join);
    }
    if drawer.things.is_empty() {
        return Ok(Vec::new());
    }
    let runs = std::mem::take(&mut drawer.runs);
    let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, names: drawer.names, splits: Vec::new() };
    carry_out(design, word!("Connect the supplies"), &nets, &[plan])?;
    Ok(runs)
}

fn pin_name(design: &Design, at: At) -> &str {
    design.pins(&design.parts[at.part]).find(|p| p.index == at.index).map_or("", |p| p.name)
}

impl Drawer<'_> {
    /// Puts a symbol at a plug on the page.
    fn stand_on(&mut self, net: usize, sheet: usize, tip: &Tip) -> bool {
        let of = |c: &crate::view::Chip| {
            let pin = c.pins.iter().find(|p| p.net == Some(net) && self.view.kinds[net] != NetKind::Ground)?;
            self.pin_of(c.part, &pin.number).filter(|at| self.design.parts[at.part].sheet == sheet)
        };
        let Some(at) = self.view.chips.iter().find_map(of) else { return false };
        self.stand(at, tip)
    }
}
