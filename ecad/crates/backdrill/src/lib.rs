//! Drilling back: which plated holes go on beyond the last layer that needs them, how much of that a fast signal
//! stands, and a second, wider drill from outside that takes the rest away.

use ecad_say::{Said, say};
use ecad_advice::Advisor;
use ecad_board::{Board, Edit, EditError, Layer, NetId, Via, ViaKind};
use ecad_channel::{Eyes, Talk, Traffic, is_worth};
use ecad_connect::Network;
use ecad_geom::{Nm, Pt, Rect, format_mm};
use ecad_intent::Bus;
use ecad_rules::Rules;
use ecad_shape::item::{Outlines, hole};
use ecad_shape::{Places, Shape, Stack};
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// What the undo list calls it.
pub const LABEL: &str = "Drill holes back";
const ERROR: Nm = 5_000;
/// The two holes of a pair are no farther apart than this.
const NEAR: f64 = 5e6;
/// The longest end of a hole that a signal of 1 Gbit/s stands: 0.3 inches. At twice the speed it is half of that.
const STANDS: f64 = 7.62e6;
/// The first files that know holes that are drilled back.
const KNOWS: u32 = 20_251_101;
/// What each side is called in the file.
const SIDES: [(Layer, &str); 2] = [(Layer::B_CU, "backdrill"), (Layer::F_CU, "tertiary_drill")];

/// What a person may want.
#[derive(Clone, PartialEq, Debug)]
pub struct Wish {
    /// Holes of these nets, by name. Else those of fast signals whose ends are too long.
    pub nets: Option<HashSet<String>>,
    /// Bits per second of the named nets, or else of all quick serial lines, instead of what is usual for their
    /// kind.
    pub speed: Option<f64>,
    /// The same for single kinds, by [`Kind::name`].
    pub speeds: Vec<(&'static str, f64)>,
    /// How much wider the second drill is than the first.
    pub wider: Nm,
    /// From the second drill to copper that stays.
    pub apart: Nm,
    /// Between the end of the drill and the layer that must not be touched, as it never stops exactly.
    pub spare: Nm,
    /// Only where the signal at the receiver, as it is calculated, gets better by it.
    pub only_gains: bool,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { nets: None, speed: None, speeds: Vec::new(), wider: 200_000, apart: 200_000, spare: 150_000, only_gains: true }
    }
}

impl Wish {
    /// Whether the person says which holes, and not the speed of the signals.
    fn is_told(&self) -> bool {
        self.nets.is_some() && self.speed.is_none()
    }
}

/// Whether an end is drilled out.
#[derive(Clone, PartialEq, Debug)]
pub enum Verdict {
    Drill,
    /// The signal does not mind it.
    Short,
    /// The rule of thumb says that it is too long. But what the receiver sees was calculated, and gets no better
    /// without it: how high the eye is now and would be then, in volts, without the noise of its neighbours.
    NoGain(f64, f64),
    /// The other line of the pair, of this net, can't be drilled at the same place. Lines that are not alike do
    /// more harm than two ends.
    Pair(String),
    /// This copper is too close to the wider drill on a layer.
    NoRoom(Layer, Said),
    /// The next layer is so close to the one that has to stay that a drill can't stop between them.
    NoDepth,
}

/// The end of a hole that nothing needs.
#[derive(Clone, PartialEq, Debug)]
pub struct Stub {
    /// Its place in `Board::vias`.
    pub via: usize,
    pub net: NetId,
    pub at: Pt,
    /// Where the drill begins, and the last layer that it takes.
    pub from: Layer,
    pub to: Layer,
    /// The layer that has to stay.
    pub keep: Layer,
    /// How long it is, and at most after drilling.
    pub long: Nm,
    pub rest: Nm,
    /// Of the wider drill.
    pub size: Nm,
    /// Of the signal, in bits per second, if it is known.
    pub speed: Option<f64>,
    pub verdict: Verdict,
}

impl Stub {
    /// How long an end this signal stands.
    pub fn stands(&self) -> Option<Nm> {
        self.speed.map(stands)
    }
}

/// How long the end of a hole may be for so many bits per second.
pub fn stands(speed: f64) -> Nm {
    (STANDS * 1e9 / speed).min(1e9) as Nm
}

/// A kind of signal on the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Kind {
    pub name: &'static str,
    /// In bits per second.
    pub speed: f64,
    pub nets: usize,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    /// The fastest first.
    pub kinds: Vec<Kind>,
    /// Those of fast signals or wanted nets, the longest first.
    pub stubs: Vec<Stub>,
    /// Holes on the board that are drilled back already.
    pub now: usize,
    /// The file has to become one of KiCad 10, as older ones don't know such holes.
    pub raises: bool,
}

impl Plan {
    pub fn drilled(&self) -> impl Iterator<Item = &Stub> {
        self.stubs.iter().filter(|s| s.verdict == Verdict::Drill)
    }

    /// Each kind of drilling: from where, to where, how wide and how many. The factory sets up its machine for
    /// each depth.
    pub fn runs(&self) -> Vec<(Layer, Layer, Nm, usize)> {
        let mut out: Vec<(Layer, Layer, Nm, usize)> = Vec::new();
        for s in self.drilled() {
            match out.iter_mut().find(|r| (r.0, r.1, r.2) == (s.from, s.to, s.size)) {
                Some(r) => r.3 += 1,
                None => out.push((s.from, s.to, s.size, 1)),
            }
        }
        out.sort_by_key(|r| (r.0.copper_depth(), r.1.copper_depth(), r.2));
        out
    }
}

fn is_drilled(board: &Board, via: &Via) -> bool {
    SIDES.iter().any(|(_, name)| board.doc.find(via.node, name).is_some())
}

/// Looks at the holes of all fast signals. Those that are drilled back already are looked at as if they were whole.
pub fn plan(board: &Board, wish: &Wish) -> Plan {
    let now = board.vias.iter().filter(|v| is_drilled(board, v)).count();
    let mut plan = Plan { now, raises: board.version < KNOWS, ..Plan::default() };
    let mut whole = Cow::Borrowed(board);
    if now > 0 {
        // If they can't be taken away, they are looked at as they are.
        _ = whole.to_mut().edit(LABEL, clear);
    }
    let board = &*whole;
    let places = Places::new(board);
    let rules = Rules::load(board, &places);
    let advisor = Advisor::new(board, &rules);
    let mut speeds: HashMap<NetId, f64> = HashMap::new();
    for talk in Talk::all(&advisor, board, |net, duty| Traffic::of(advisor.intent.net(net).bus, duty)) {
        let bus = advisor.intent.net(talk.nets()[0]).bus;
        let name = bus.needs().name;
        let own = wish.speeds.iter().find(|s| s.0 == name).map(|s| s.1);
        let is_meant = match &wish.nets {
            Some(nets) => talk.nets().iter().any(|n| nets.contains(&board.nets[n.0 as usize])),
            None => is_serial(bus),
        };
        let speed = own.or(wish.speed.filter(|_| is_meant)).unwrap_or(talk.traffic().speed);
        for &net in talk.nets() {
            let s = speeds.entry(net).or_insert(speed);
            *s = s.max(speed);
        }
        match plan.kinds.iter_mut().find(|k| k.name == name) {
            // Commands of a memory are slower than its data.
            Some(k) => (k.speed, k.nets) = (k.speed.max(speed), k.nets + talk.nets().len()),
            None => plan.kinds.push(Kind { name, speed, nets: talk.nets().len() }),
        }
    }
    plan.kinds.sort_by(|a, b| b.speed.total_cmp(&a.speed).then(a.name.cmp(b.name)));
    let is_wanted = |net: NetId| match &wish.nets {
        Some(nets) => net != NetId::NONE && nets.contains(&board.nets[net.0 as usize]),
        None => speeds.contains_key(&net),
    };
    let stack = Stack::new(board);
    let layers: Vec<Layer> = stack.copper().collect();
    if layers.len() < 3 {
        // Both layers are needed, or the hole is not.
        return plan;
    }
    let outlines = Outlines::without_rules(board, ERROR);
    let network = Network::new(&outlines);
    // The board's own rule holds too.
    let apart = wish.apart.max(rules.settings.setup.hole_clearance);
    let looker = Looker { board, wish, apart, stack: &stack, layers: &layers, network: &network };
    let vias: HashMap<_, _> = board.vias.iter().enumerate().map(|(i, v)| (v.node, i)).collect();
    for (item, c) in network.contacts.items.iter().enumerate() {
        let ecad_rules::Item::Via(v) = c.item else { continue };
        if v.kind != ViaKind::Through || !is_wanted(v.net) {
            continue;
        }
        let used = looker.used(item);
        let (Some(first), Some(last)) = (used.iter().position(|u| *u), used.iter().rposition(|u| *u)) else { continue };
        // Joined on one layer only: the whole hole leads nowhere, which is another fault.
        if first == last {
            continue;
        }
        let speed = speeds.get(&v.net).copied().or(wish.speed);
        for (keep, is_back) in [(last, true), (first, false)] {
            plan.stubs.extend(looker.stub(item, vias[&v.node], v, keep, is_back, speed));
        }
    }
    pair(&mut plan.stubs, &advisor, board);
    if wish.only_gains && !wish.is_told() {
        spare(&mut plan.stubs, &advisor, board, &speeds);
    }
    plan.stubs.sort_by(|a, b| b.long.cmp(&a.long).then(a.net.cmp(&b.net)).then(a.via.cmp(&b.via)));
    plan
}

/// Quick serial lines come in several speeds, which neither names nor parts tell.
fn is_serial(bus: Bus) -> bool {
    matches!(bus, Bus::Usb3 | Bus::Pcie | Bus::Sata | Bus::DisplayPort | Bus::Hdmi | Bus::Serial | Bus::Mipi)
}

/// The two lines of a pair are drilled at the same place, or neither is.
fn pair(stubs: &mut [Stub], advisor: &Advisor, board: &Board) {
    let is_left = |s: &Stub| {
        let partner = advisor.intent.net(s.net).partner?;
        let mut others: Vec<&Stub> = stubs.iter().filter(|o| o.net == partner).collect();
        others.retain(|o| (o.from, o.keep) == (s.from, s.keep) && o.at.distance(s.at) < NEAR);
        let other = others.into_iter().min_by(|a, b| a.at.distance(s.at).total_cmp(&b.at.distance(s.at)))?;
        (other.verdict != Verdict::Drill).then(|| board.nets[partner.0 as usize].to_string())
    };
    let left: Vec<Option<String>> =
        stubs.iter().map(|s| (s.verdict == Verdict::Drill).then(|| is_left(s)).flatten()).collect();
    for (s, other) in stubs.iter_mut().zip(left) {
        if let Some(other) = other {
            s.verdict = Verdict::Pair(other);
        }
    }
}

/// Leaves out those that would gain nothing.
fn spare(stubs: &mut [Stub], advisor: &Advisor, board: &Board, speeds: &HashMap<NetId, f64>) {
    let nets: HashSet<NetId> = stubs.iter().filter(|s| s.verdict == Verdict::Drill).map(|s| s.net).collect();
    if nets.is_empty() {
        return;
    }
    let eyes = Eyes::alone(advisor, board, |net| speeds.get(&net).copied(), &nets);
    let sights = eyes.sights(|_| true);
    let each = |s: &ecad_channel::Sight| {
        let height = eyes.drilled(board, s)?;
        Some((s.nets.clone(), is_worth(s, height), s.height(), height))
    };
    let found: Vec<_> = sights.par_iter().filter_map(each).collect();
    // A signal may have several receivers. One that gains is enough.
    let mut by_net: HashMap<NetId, (bool, f64, f64)> = HashMap::new();
    for (nets, is_worth, now, then) in found {
        for n in nets {
            let own = by_net.entry(n).or_insert((is_worth, now, then));
            if (is_worth, then - now) > (own.0, own.2 - own.1) {
                *own = (is_worth, now, then);
            }
        }
    }
    for s in stubs.iter_mut().filter(|s| s.verdict == Verdict::Drill) {
        if let Some((false, now, then)) = by_net.get(&s.net) {
            s.verdict = Verdict::NoGain(*now, *then);
        }
    }
}

struct Looker<'a> {
    board: &'a Board,
    wish: &'a Wish,
    apart: Nm,
    stack: &'a Stack,
    /// From the front to the back.
    layers: &'a [Layer],
    network: &'a Network<'a>,
}

impl Looker<'_> {
    /// The layers where something is joined to a via.
    fn used(&self, item: usize) -> Vec<bool> {
        let contacts = &self.network.contacts;
        let own = &contacts.items[item];
        let on = |layer: Layer| {
            let mut linked = contacts.links[item].iter().map(|&j| &contacts.items[j as usize]);
            let mut areas = self.network.around[item].iter().map(|&p| &self.network.pieces[p as usize]);
            linked.any(|c| c.net == own.net && c.has_layer(layer) && contacts.touch_on(own.item, c.item, layer))
                || areas.any(|p| p.layer == layer)
        };
        self.layers.iter().map(|l| on(*l)).collect()
    }

    fn stub(&self, item: usize, via: usize, v: &Via, keep: usize, is_back: bool, speed: Option<f64>) -> Option<Stub> {
        // What lies beyond the layer that stays, the nearest first.
        let beyond: Vec<Layer> = match is_back {
            true => self.layers[keep + 1..].to_vec(),
            false => self.layers[..keep].iter().rev().copied().collect(),
        };
        let from = *beyond.last()?;
        let keep = self.layers[keep];
        let long = self.stack.distance(keep, from);
        let size = v.drill + self.wish.wider;
        let new = |to: Layer, verdict| Stub {
            via,
            net: v.net,
            at: v.position,
            from,
            to,
            keep,
            long,
            rest: self.stack.between(keep, to),
            size,
            speed,
            verdict,
        };
        // Those that somebody named without a speed are drilled, whatever they carry.
        if !self.wish.is_told() && speed.is_none_or(|s| long <= stands(s)) {
            return Some(new(from, Verdict::Short));
        }
        // The outside alone is no gain: the ring there is not what harms.
        let deep = |l: &&Layer| **l != from && self.stack.between(keep, **l) >= self.wish.spare;
        let Some(&to) = beyond.iter().find(deep) else { return Some(new(from, Verdict::NoDepth)) };
        let taken: Vec<Layer> = beyond.iter().skip_while(|l| **l != to).copied().collect();
        let drill = Shape::Circle { center: v.position, radius: size / 2 };
        for l in taken {
            if let Some(what) = self.in_the_way(item, &drill, l) {
                return Some(new(to, Verdict::NoRoom(l, what)));
            }
        }
        Some(new(to, Verdict::Drill))
    }

    /// Copper or a hole that the wider drill would come too close to. Poured areas make room by themselves.
    fn in_the_way(&self, own: usize, drill: &Shape, layer: Layer) -> Option<Said> {
        let contacts = &self.network.contacts;
        let outlines = contacts.outlines;
        let near = drill.bounds().grown(self.apart);
        for i in contacts.near(&near).filter(|i| *i != own) {
            let c = &contacts.items[i];
            // Pads and vias may have only their hole on a layer.
            let may_lack = matches!(c.item, ecad_rules::Item::Pad(..) | ecad_rules::Item::Via(_));
            let has_copper = c.has_layer(layer) && (!may_lack || outlines.has_copper(c.item, layer));
            let copper = has_copper.then(|| outlines.shape_with(c.item, layer, true));
            let hole = hole(c.item).map(|(line, wide)| Shape::track(line.a, line.b, wide));
            if copper.into_iter().chain(hole).any(|s| s.touches(drill, self.apart)) {
                return Some(self.name(c.item, c.net));
            }
        }
        None
    }

    fn name(&self, item: ecad_rules::Item<'_>, net: NetId) -> Said {
        let of = |what: Said| match net {
            NetId::NONE => what,
            n => say!("{what} of {}", self.board.nets[n.0 as usize]),
        };
        match item {
            ecad_rules::Item::Pad(f, p) => say!("pad {} of {}", p.number, f.reference()),
            ecad_rules::Item::Via(_) => of(say!("a via")),
            ecad_rules::Item::Track(_) => of(say!("a track")),
            _ => of(say!("copper")),
        }
    }
}

/// Takes the second drilling away from all vias, as a part of a step. Says from how many.
pub fn clear(e: &mut Edit) -> Result<usize, EditError> {
    let board = e.board();
    let old: Vec<_> = board.vias.iter().filter(|v| is_drilled(board, v)).map(|v| v.node).collect();
    for &node in &old {
        e.change(node, |doc| {
            doc.remove_where(node, |doc, n| SIDES.iter().any(|(_, name)| doc.head(n) == Some(name)));
        })?;
    }
    Ok(old.len())
}

/// Writes the drilling of a plan to the vias, instead of what was there. The areas have to be poured then.
pub fn put(e: &mut Edit, plan: &Plan) -> Result<(), EditError> {
    clear(e)?;
    if plan.drilled().next().is_none() {
        return Ok(());
    }
    e.raise()?;
    for s in plan.drilled() {
        let node = e.board().vias[s.via].node;
        let name = SIDES.iter().find(|x| x.0 == s.from).map_or("backdrill", |x| x.1);
        let [from, to] = [s.from, s.to].map(|l| e.layer_name(l));
        let text = format!("({name} (size {}) (layers \"{from}\" \"{to}\"))", format_mm(s.size));
        e.change(node, |doc| {
            let new = doc.new_from_text(&text)?;
            // Behind the drill, where KiCad writes it.
            match doc.find(node, "drill") {
                Some(drill) => doc.insert_after(drill, new),
                None => doc.append(node, new),
            }
            Ok::<_, EditError>(())
        })??;
    }
    Ok(())
}

/// The part of the board where something is drilled.
pub fn bounds(plan: &Plan) -> Rect {
    Rect::of(plan.stubs.iter().map(|s| s.at))
}
