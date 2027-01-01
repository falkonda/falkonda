//! Draws the connector that power comes in through, for supplies that nothing feeds.

use ecad_say::{Said, say, word};
use crate::place::{At, DOWN, Drawer, LEFT, Plan, Thing, RIGHT, Tip, UP, carry_out, steps, width_of};
use crate::room::{Room, STEP, Shape};
use ecad_edit::EditError;
use ecad_geom::{Nm, Pt, Rect, pt};
use crate::ports::{Port, join_supplies, port_of};
use crate::rail::Runs;
use ecad_roles::NetKind;
use ecad_roles::supply::source;
use ecad_schematic::{Design, Item, Nets};

/// Supplies that one connector brings in. What is left waits for the next one.
const MOST: usize = 7;
/// What was drawn.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Fed {
    /// The connector.
    pub part: Option<String>,
    /// Open ground pins were joined to ground.
    pub is_grounded: bool,
    /// Why there is no connector.
    pub left: Option<&'static str>,
    /// Chips that a regulator feeds now, so that they need no pin of the connector.
    pub runs: Vec<Runs>,
    /// Why others don't run from a regulator that is there, in whole sentences without a full stop.
    pub notes: Vec<Said>,
    /// Where it was drawn.
    pub sheet: usize,
}
/// From its pins to the end of its body, with its name beside it.
const BODY: i32 = 14;

/// An even number of steps that is at least as long.
fn even(long: Nm) -> i32 {
    (long + 2 * STEP - 1) / (2 * STEP) * 2
}

/// Draws a connector for the supplies of these pins, each a sheet and the end of a pin there, and for ground.
/// Open pins get a name for their supply, or the symbol of ground. Only what is on the sheet of the first pin
/// is drawn. What is inside of a block gets its power at the pin of its box. What can run from a supply that is
/// there does.
pub fn feed(design: &mut Design, pins: &[(usize, Pt)]) -> Result<Fed, EditError> {
    design.as_one(word!("Connect the power"), |design| {
        let Some(&(first, at)) = pins.first() else { return Ok(Fed::default()) };
        let nets = Nets::new(design);
        let above = design.sheets[first].parent.map(|p| p.0);
        let is_it = |(_, i): &(usize, Item)| {
            let Item::Pin { part, pin } = *i else { return false };
            let part = &design.parts[part as usize];
            part.sheet == first && design.pins(part).any(|p| p.index == pin as usize && p.at == at)
        };
        let net = nets.all.iter().position(|n| n.items.iter().any(is_it));
        let sheet = above.filter(|s| net.is_some_and(|n| port_of(design, &nets, n, *s).is_some())).unwrap_or(first);
        drop(nets);
        let runs = join_supplies(design, sheet)?;
        let mut fed = feed_on(design, sheet, pins)?;
        fed.runs.splice(0..0, runs);
        fed.sheet = sheet;
        Ok(fed)
    })
}

fn feed_on(design: &mut Design, sheet: usize, pins: &[(usize, Pt)]) -> Result<Fed, EditError> {
    let nets = Nets::new(design);
    let mut drawer = Drawer::new(design, &nets);
    let chips: Vec<(usize, String)> = drawer
        .view
        .chips
        .iter()
        .flat_map(|c| c.pins.iter().map(|p| (c.part, p.number.clone())))
        .collect();
    let all: Vec<At> = chips.iter().filter_map(|(part, n)| drawer.pin_of(*part, n)).collect();
    let is_ground = |at: &At| {
        // The current of a motor goes on to ground at pins that have other names.
        [at.net, at.group].into_iter().flatten().any(|n| drawer.view.kinds.get(n) == Some(&NetKind::Ground))
    };
    let mut takers: Vec<At> = Vec::new();
    let mut ground: Option<At> = None;
    let mut open: Vec<At> = Vec::new();
    let mut ports: Vec<(Port, At)> = Vec::new();
    for (own, at) in pins {
        let Some(pin) = all.iter().find(|p| design.parts[p.part].sheet == *own && p.tip == *at) else {
            continue;
        };
        if pin.net.is_some_and(|n| !is_ground(pin) && drawer.is_fed(n)) {
            continue;
        }
        if *own != sheet {
            let port = pin.net.and_then(|n| port_of(design, &nets, n, sheet)).filter(|p| p.is_open);
            if let Some(port) = port.filter(|p| !is_ground(pin) && !ports.iter().any(|o| o.0.net == p.net)) {
                ports.push((port, *pin));
            }
            continue;
        }
        // Several pins of one chip can lie on each other, and are as open as one.
        let is_own = |(_, i): &(usize, Item)| matches!(i, Item::Pin { part, .. } if *part as usize == pin.part);
        let is_open = pin.net.is_none_or(|n| nets.all[n].items.iter().all(is_own));
        if is_ground(pin) && is_open {
            open.push(*pin);
        } else if is_ground(pin) {
            ground = ground.or(Some(*pin));
        } else if !takers.iter().any(|t| t.net == pin.net || t.group.is_some() && t.group == pin.group) {
            takers.push(*pin);
        }
    }
    if takers.is_empty() && ground.is_none() && open.is_empty() && ports.is_empty() {
        return Ok(Fed::default());
    }
    drawer.rooms.insert(sheet, Room::new(design, sheet));
    let mut chips: Vec<usize> = open.iter().map(|p| drawer.first_of(p.part)).collect();
    chips.dedup();
    for chip in chips {
        drawer.ground_pins(chip);
    }
    let is_grounded = !drawer.things.is_empty();
    takers.retain(|t| !drawer.runs_from(*t));
    let mut notes: Vec<Said> = Vec::new();
    // Such a chip gets no pin of the connector, as it is clear where its power comes from.
    takers.retain(|t| {
        let Some((chip, rail)) = drawer.fits(*t) else { return true };
        notes.push(say!(
            "{chip} can run from {} ({} V), but there is no room to draw that. Move them apart, or draw a wire",
            rail.reference, rail.volts
        ));
        false
    });
    takers.truncate(MOST);
    ports.truncate(MOST - takers.len());
    let mut names: Vec<Tip> = Vec::new();
    ports.retain(|(port, pin)| {
        let own = design.pins(&design.parts[pin.part]).find(|p| p.index == pin.index).map_or("", |p| p.name);
        let own = crate::rules::short(own);
        let is_free = |n: &String| !drawer.is_taken(n) && !names.contains(&Tip::Power(n.clone()));
        let name = std::iter::once(own.clone()).chain((2..20).map(|k| format!("{own}_{k}"))).find(is_free);
        let Some(tip) = name.map(Tip::Power) else { return false };
        let is_there = drawer.stand_at(sheet, *port, &tip);
        names.extend(is_there.then_some(tip));
        is_there
    });
    let runs = std::mem::take(&mut drawer.runs);
    for t in &takers {
        let net = t.group.or(t.net);
        for c in &drawer.view.chips {
            let own = c.pins.iter().filter(|p| net.is_some() && p.net == net);
            notes.extend(own.map(|p| source(design, &nets, c.part, &p.name)).find_map(|s| s.why_not(&c.reference)));
        }
    }
    let near = takers.first().map(|first| {
        let ends = design.pins(&design.parts[first.part]).map(|p| p.at);
        (Rect::of(ends.collect::<Vec<_>>()), first.tip)
    });
    let Some((body, grid)) = near.or(ports.first().map(|p| (Rect::of([p.0.at]), p.0.at))) else {
        // Ground alone brings no power in.
        if is_grounded || !runs.is_empty() {
            let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, splits: Vec::new(), names: drawer.names };
            let title = if runs.is_empty() { word!("Connect to ground") } else { word!("Connect the power") };
            carry_out(design, title, &nets, &[plan])?;
        }
        let left = match (is_grounded, open.is_empty()) {
            (true, _) => None,
            _ if !runs.is_empty() || !notes.is_empty() => None,
            (false, false) => Some(word!("there is no room for ground beside the pin")),
            (false, true) => Some(word!("ground has to reach the place where the power comes in")),
        };
        return Ok(Fed { is_grounded, left, runs, notes, ..Fed::default() });
    };
    let mut tips: Vec<Tip> = takers.iter().map(|t| drawer.tip(*t)).collect();
    tips.extend(names);
    tips.dedup();
    // Symbols of supplies stand above, labels below them, so that no wire goes through a word.
    tips.sort_by_key(|t| matches!(t, Tip::Label(..)));
    let ground = ground.map_or(Tip::Power(drawer.ground.clone()), |g| drawer.tip(g));

    // To the left of the part, as power comes from the left on most pages.
    let near = |size: Pt| pt(body.min.x - size.x / 2 - 6 * STEP, body.min.y / 2 + body.max.y / 2);
    if !drawer.draw_plug(sheet, "Power", tips, Some(ground), near, grid) {
        return Ok(Fed { left: Some(word!("there is no room on the page")), ..Fed::default() });
    }
    let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, splits: Vec::new(), names: drawer.names };
    let parts = carry_out(design, word!("Add a connector for the power"), &nets, &[plan])?;
    Ok(Fed { part: parts.into_iter().next(), is_grounded, left: None, runs, notes, sheet })
}

impl Drawer<'_> {
    /// Draws a connector with one pin for each of these, from the top, and ground at the last one. `near` says
    /// where its middle should be for a size. Gives `false` if there is no room.
    pub(crate) fn draw_plug(
        &mut self,
        sheet: usize,
        value: &str,
        tips: Vec<Tip>,
        ground: Option<Tip>,
        near: impl Fn(Pt) -> Pt,
        grid: Pt,
    ) -> bool {
        // How far to the left the wire of each symbol goes, by its place.
        let mut outs: Vec<i32> = Vec::new();
        let mut wide = 2 * STEP;
        for (i, t) in tips.iter().enumerate() {
            if let Tip::Power(_) = t {
                let half = width_of(t) / 2;
                let before = i.checked_sub(1).map_or(0, |b| outs[b] * STEP + width_of(&tips[b]) / 2);
                let free = if i == 0 { 2 * STEP } else { before + half + STEP };
                let out = even(free);
                outs.push(out);
                wide = wide.max(out * STEP + half);
            } else {
                wide = wide.max(width_of(t));
            }
        }
        let beside = ground.as_ref().map_or(0, |g| 2 * STEP + width_of(g) / 2);
        let wide = even(wide.max(beside)) * STEP;
        let count = tips.len() as i32 + i32::from(ground.is_some());
        let size = pt(wide + BODY * STEP, (6 + 2 * count + 6) * STEP);
        let Some(room) = self.rooms.get_mut(&sheet) else { return false };
        let Some(corner) = room.place(size, near(size), grid) else { return false };
        room.take(&Shape { boxes: vec![Rect { min: corner, max: corner + size }], ..Shape::default() });
        let pin = |i: i32| corner + pt(wide, (6 + 2 * i) * STEP);

        // The symbol of the library has its pins around its middle.
        let middle = pin((count - 1) / 2) + steps(RIGHT, 4);
        self.things.push(Thing::Part {
            lib: format!("Connector_Generic:Conn_01x{count:02}"),
            at: middle,
            quarters: 0,
            value: value.to_owned(),
            footprint: String::new(),
        });
        for (i, tip) in tips.into_iter().enumerate() {
            let from = pin(i as i32);
            if let Tip::Label(..) = tip {
                self.things.push(Thing::Tip { tip, at: from, out: LEFT, ground: false });
                continue;
            }
            let side = from + steps(LEFT, outs[i]);
            let end = pt(side.x, pin(0).y) + steps(UP, 2);
            self.things.push(Thing::Wire(vec![from, side, end]));
            self.things.push(Thing::Tip { tip, at: end, out: UP, ground: false });
        }
        let from = pin(count - 1);
        match ground {
            Some(tip @ Tip::Label(..)) => self.things.push(Thing::Tip { tip, at: from, out: LEFT, ground: false }),
            Some(tip) => {
                let side = from + steps(LEFT, 2);
                let end = side + steps(DOWN, 2);
                self.things.push(Thing::Wire(vec![from, side, end]));
                self.things.push(Thing::Tip { tip, at: end, out: DOWN, ground: true });
            }
            None => {}
        }
        true
    }
}
