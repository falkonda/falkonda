//! Swaps what does the same: gates of a chip, lines through a buffer, inputs of a gate, resistors in one case, and
//! free pins of an FPGA. The tracks get shorter and cross less, and the schematic says so too.
//!
//! Only what surely does the same changes places. What the names of parts and pins don't tell, the engineer can
//! say.

mod choose;
mod code;
mod find;
mod kinds;

pub use choose::{Lines, Reach};
pub use code::Code;
pub use find::{Group, KEPT, Member, ROUTED, What};

use choose::{Field, MANY, State};
use ecad_board::{Board, Layer, NetId, Pad};
use ecad_edit::EditError;
use ecad_geom::Nm;
use ecad_pins::{Spot, Spots, exchange};
use ecad_roles::NetKind;
use ecad_rules::{NoShapes, Rules, Size};
use ecad_schematic::{Design, Item, Nets};
use ecad_sexpr::NodeId;
use ecad_shape::Shape;
use find::Found;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What the undo list calls it.
const LABEL: &str = "Swap gates and pins";

/// What the engineer decided.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Wish {
    /// Nothing changes on these parts.
    pub keep: BTreeSet<String>,
    /// Pins that do the same although nothing here knows it: a part and their numbers.
    pub told: Vec<(String, BTreeSet<String>)>,
    /// Nets that have tracks already can move too. Their tracks have to go then.
    pub routed_too: bool,
}

/// Something that takes the place of something else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Swap {
    pub what: What,
    /// The part, or several with a comma.
    pub part: String,
    /// `U3A`, or `line 4 of U5`.
    pub from: String,
    pub to: String,
    /// The other one comes back in its place.
    pub is_mutual: bool,
    /// What it brings along, without the paths in front.
    pub nets: Vec<String>,
}

impl Swap {
    pub fn words(&self) -> String {
        match self.is_mutual {
            true => {
                let words = format!("{} and {} change places", self.from, self.to);
                words[..1].to_uppercase() + &words[1..]
            }
            false => format!("What was on {} is on {}", self.from, self.to),
        }
    }
}

pub struct Plan {
    /// All that could change places.
    pub groups: Vec<Group>,
    pub swaps: Vec<Swap>,
    /// What stays although it could move, and why.
    pub stays: Vec<(String, &'static str)>,
    pub before: Reach,
    pub after: Reach,
    pub lines: Vec<Lines>,
    found: Found,
    origin: Vec<usize>,
    is_signal: HashSet<NetId>,
}

/// The name of a net as people say it.
fn short(name: &str) -> String {
    let name = ecad_sexpr::markup::unescape(name.rsplit('/').next().unwrap_or(name));
    let inner = name.strip_prefix("Net-(").and_then(|n| n.strip_suffix(')'));
    inner.map_or(name.clone(), str::to_owned)
}

/// Looks for the best swaps on a board whose parts are placed.
pub fn plan(design: &Design, board: &Board, wish: &Wish) -> Plan {
    let nets = Nets::new(design);
    let is_signal = signals(board);
    let found = find::find(design, &nets, board, wish, &is_signal);
    let field = Field::new(&found, board, |n| is_signal.contains(&n));
    let (before, after) = (field.start(), field.best());
    Plan::new(&nets, &found, &field, &before, &after, is_signal.clone())
}

/// Swaps two things by hand: gates such as `U3A` and `U3C`, or pins such as `U5.3` and `U5.4`. With pins go the
/// others of their lines.
pub fn by_hand(design: &Design, board: &Board, a: &str, b: &str, wish: &Wish) -> Result<Plan, String> {
    let nets = Nets::new(design);
    let is_signal = signals(board);
    let found = find::find(design, &nets, board, wish, &is_signal);
    let same = |x: &str, y: &str| x.eq_ignore_ascii_case(y);
    let member = |g: &Group, name: &str| {
        g.members.iter().position(|m| {
            let has = |(part, pin): (&str, &str)| {
                m.pins.iter().any(|&i| same(&found.pins[i].reference, part) && found.pins[i].spot.number == pin)
            };
            same(&m.name, name) || (g.what != What::Units && name.split_once('.').is_some_and(has))
        })
    };
    // The smallest thing that has both, so that the ends of a resistor come before two resistors.
    let mut fits: Vec<(&Group, usize, usize)> = (found.groups.iter())
        .filter_map(|g| Some((g, member(g, a)?, member(g, b)?)))
        .filter(|(_, a, b)| a != b)
        .collect();
    fits.sort_by_key(|(g, a, _)| (g.what != What::Told, g.members[*a].pins.len()));
    let Some((group, i, j)) = fits.first() else {
        let part = |n: &str| n.split('.').next().unwrap_or(n).trim_end_matches(|c: char| c.is_ascii_alphabetic()).to_owned();
        let about = |s: &&(String, &str)| s.0.contains(&part(a)) || s.0.contains(&part(b));
        let why = found.stays.iter().find(about).map(|s| format!(". {}: {}", s.0, s.1));
        return Err(format!("nothing says that {a} and {b} do the same{}", why.unwrap_or_default()));
    };
    let field = Field::new(&found, board, |n| is_signal.contains(&n));
    let before = field.start();
    let mut origin = before.origin.clone();
    for (&p, &q) in group.members[*i].pins.iter().zip(&group.members[*j].pins) {
        origin.swap(p, q);
    }
    let after = field.state(origin);
    Ok(Plan::new(&nets, &found, &field, &before, &after, is_signal.clone()))
}

/// The nets of the board that a swap may lay anew: all but grounds and supplies with many pads, whose tracks and
/// areas serve many others.
fn signals(board: &Board) -> HashSet<NetId> {
    let mut count = vec![0usize; board.nets.len()];
    board.footprints.iter().flat_map(|f| &f.pads).for_each(|p| count[p.net.0 as usize] += 1);
    let is_it = |n: &NetId| {
        let pads = count[n.0 as usize];
        (1..=MANY).contains(&pads) && NetKind::of_name(&board.nets[n.0 as usize]) != Some(NetKind::Ground)
    };
    (1..board.nets.len() as u32).map(NetId).filter(is_it).collect()
}

impl Plan {
    fn new(nets: &Nets, found: &Found, field: &Field, before: &State, after: &State, is_signal: HashSet<NetId>) -> Plan {
        let origin = &after.origin;
        let mut swaps: Vec<Swap> = Vec::new();
        let mut tell = |group: &Group, from: &Member, to: &Member| {
            let mut brought: Vec<String> = Vec::new();
            for net in from.pins.iter().filter_map(|p| found.pins[*p].spot.net) {
                let name = short(&nets.all[net].name);
                if !brought.contains(&name) && nets.all[net].nodes.len() > 1 {
                    brought.push(name);
                }
            }
            if let Some(back) = swaps.iter_mut().find(|s| s.from == to.name && s.to == from.name) {
                back.is_mutual = true;
                if back.from > back.to {
                    std::mem::swap(&mut back.from, &mut back.to);
                }
                brought.retain(|n| !back.nets.contains(n));
                back.nets.extend(brought);
                return;
            }
            swaps.push(Swap {
                what: group.what,
                part: group.part.clone(),
                from: from.name.clone(),
                to: to.name.clone(),
                is_mutual: false,
                nets: brought,
            });
        };
        // Whole gates first. What then still is on another pin than it was came there by a smaller swap.
        for (g, from, to) in lettered(found, origin) {
            tell(g, from, to);
        }
        let drawn = drawn(found, origin);
        let mut told: HashSet<usize> = (0..origin.len()).filter(|p| drawn[*p] == origin[*p]).collect();
        let mut groups: Vec<&Group> = found.groups.iter().filter(|g| g.what != What::Units).collect();
        groups.sort_by_key(|g| std::cmp::Reverse(g.members[0].pins.len()));
        for g in &groups {
            for to in &g.members {
                if to.pins.iter().all(|p| told.contains(p)) {
                    continue;
                }
                let set: BTreeSet<usize> = to.pins.iter().map(|p| origin[*p]).collect();
                let is_it = |m: &&Member| m.pins.len() == set.len() && m.pins.iter().all(|p| set.contains(p));
                let from = groups.iter().filter(|o| o.what == g.what).flat_map(|g| &g.members).find(is_it);
                if let Some(from) = from.filter(|f| *f != to) {
                    tell(g, from, to);
                    told.extend(&to.pins);
                }
            }
        }
        Plan {
            groups: found.groups.clone(),
            swaps,
            stays: found.stays.iter().cloned().collect(),
            before: field.reach(before),
            after: field.reach(after),
            lines: field.lines(before, after),
            found: Found {
                pins: found.pins.clone(),
                groups: found.groups.clone(),
                stays: found.stays.clone(),
                fpgas: found.fpgas.clone(),
            },
            origin: origin.clone(),
            is_signal,
        }
    }

    /// Each part with what is alike in it: `4 gates, 4 times 2 inputs of a gate`.
    pub fn alike(&self) -> BTreeMap<&str, String> {
        let mut parts: BTreeMap<&str, Vec<(String, usize)>> = BTreeMap::new();
        let mut groups: Vec<&Group> = self.groups.iter().collect();
        groups.sort_by_key(|g| g.what);
        for g in groups {
            let words = format!("{} {}", g.members.len(), g.what.word());
            for part in g.part.split(", ") {
                let all = parts.entry(part).or_default();
                match all.iter_mut().find(|a| a.0 == words) {
                    Some(a) => a.1 += 1,
                    None => all.push((words.clone(), 1)),
                }
            }
        }
        let say = |(words, count): (String, usize)| if count == 1 { words } else { format!("{count} times {words}") };
        parts.into_iter().map(|(part, all)| (part, all.into_iter().map(say).collect::<Vec<_>>().join(", "))).collect()
    }

    /// Tells the schematic, as one step that can be undone. Gates get the letters of each other, and nets go to
    /// other pins. If anything else would change with it, nothing does. The board follows with the next update from
    /// the schematic.
    pub fn apply(&self, design: &mut Design) -> Result<(), EditError> {
        let pins = &self.found.pins;
        let root = design.pages[0].1.doc.root();
        // What belongs together afterwards.
        let to: BTreeMap<(&str, &str), (&str, &str)> = (self.origin.iter().enumerate())
            .map(|(p, &o)| (spot(pins, o), spot(pins, p)))
            .collect();
        let joined = |design: &Design, turned: bool| -> BTreeSet<Vec<(String, String)>> {
            let nets = Nets::new(design);
            let of = |n: &ecad_schematic::Net| {
                let turn = |r: &str, p: &str| {
                    let (r, p) = to.get(&(r, p)).copied().filter(|_| turned).unwrap_or((r, p));
                    (r.to_owned(), p.to_owned())
                };
                let mut all: Vec<_> = n.nodes.iter().map(|n| turn(&n.reference, &n.pin)).collect();
                all.sort();
                all.dedup();
                all
            };
            nets.all.iter().map(of).filter(|n| n.len() > 1).collect()
        };
        let wanted = joined(design, true);
        // Where each pin is drawn. Its gate may get another letter after that.
        let drawn = drawn(&self.found, &self.origin);
        let letters: Vec<(usize, usize)> =
            lettered(&self.found, &self.origin).iter().map(|(_, from, to)| (from.pins[0], to.pins[0])).collect();
        // Which pins lose a net, and which get it. Two pins on one net are as good as each other, and what stays on its
        // net stays as it is drawn.
        // A pin with nothing but a cross has a net of its own, which goes nowhere.
        let all = Nets::new(design);
        let goes = |n: &usize| all.all[*n].nodes.len() > 1 || all.all[*n].items.iter().any(|i| matches!(i.1, Item::Label(_)));
        let mut nets: BTreeMap<(&str, usize), [Vec<usize>; 2]> = BTreeMap::new();
        for (p, &o) in self.origin.iter().enumerate() {
            let at = drawn[p];
            let (old, new) = (pins[at].spot.net, pins[o].spot.net);
            if old != new {
                let own = pins[at].reference.as_str();
                old.into_iter().filter(goes).for_each(|n| nets.entry((own, n)).or_default()[0].push(at));
                new.into_iter().filter(goes).for_each(|n| nets.entry((own, n)).or_default()[1].push(at));
            }
        }
        let mut moves: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
        for ((reference, _), [from, to]) in nets {
            moves.entry(reference).or_default().extend(from.into_iter().zip(to));
        }
        design.as_one(LABEL, |design| {
            for (reference, moves) in moves {
                let own: Vec<usize> = (0..pins.len()).filter(|i| pins[*i].reference == reference).collect();
                let place = |i: usize| own.iter().position(|o| *o == i).unwrap_or_default();
                // The nets have other numbers after each change.
                let nets = Nets::new(design);
                let net = |s: &Spot| nets.all.iter().position(|n| {
                    n.nodes.iter().any(|n| n.reference == reference && n.pin == s.pad)
                });
                let of = |i: &usize| Spot { net: net(&pins[*i].spot), ..pins[*i].spot.clone() };
                let spots = Spots { reference: reference.to_owned(), pins: own.iter().map(of).collect() };
                let moves: Vec<_> = moves.into_iter().map(|(a, b)| (place(a), place(b))).collect();
                exchange(design, &spots, &moves, &BTreeMap::new(), LABEL)?;
            }
            design.edit_all(LABEL, |all| {
                let mut jobs = Vec::new();
                for &(from, to) in &letters {
                    let design = all.design();
                    let [old, new] = [from, to].map(|i| &design.parts[pins[i].spot.part]);
                    let sheet = &design.sheets[old.sheet];
                    jobs.push((
                        sheet.page,
                        design.symbol(old).node,
                        sheet.path.clone(),
                        (new.reference != old.reference).then(|| (new.reference.clone(), design.symbol(new).uuid.clone())),
                        new.unit,
                    ));
                }
                for (page, symbol, path, other, unit) in jobs {
                    let mut e = all.page(page);
                    e.set_unit(symbol, &path, unit)?;
                    if let Some((reference, uuid)) = other {
                        e.set_reference(symbol, &path, &reference)?;
                        // The board knows its parts by the ids of their symbols, so these go with the names.
                        e.change(symbol, |doc| {
                            let own = doc.find(symbol, "uuid").and_then(|u| doc.arg(u, 0));
                            own.into_iter().for_each(|a| doc.set_str(a, &uuid));
                        })?;
                    }
                }
                Ok(())
            })?;
            match joined(design, false) == wanted {
                true => Ok(()),
                false => Err(EditError::Unsupported(root, "this would change other nets too")),
            }
        })
    }

    /// Tracks and vias that would lead to the wrong pin. To be asked before the board is brought up to date.
    pub fn old_tracks(&self, board: &Board) -> Vec<NodeId> {
        let pins = &self.found.pins;
        let changed = || self.origin.iter().enumerate().filter(|(p, o)| pins[*p].net != pins[**o].net);
        let nets: HashSet<NetId> = changed()
            .flat_map(|(p, o)| [pins[p].net, pins[*o].net])
            .filter(|n| *n != NetId::NONE && self.is_signal.contains(n))
            .collect();
        // A ground or a supply keeps its tracks, but for those at the pads that it leaves.
        let rules = Rules::load(board, &NoShapes);
        let mut left: HashMap<NetId, Vec<Near>> = HashMap::new();
        for (p, &o) in changed() {
            let pin = &pins[p];
            let pad = board.footprint(&pin.reference).and_then(|f| f.pads.iter().find(|q| q.number == pin.spot.pad));
            if let Some(pad) = pad.filter(|_| pin.net != NetId::NONE && !nets.contains(&pin.net)) {
                let gap = [pin.net, pins[o].net].map(|n| rules.net_class(n).get(Size::Clearance).unwrap_or(200_000));
                let side = if pad.layers.contains(Layer::B_CU) { Layer::B_CU } else { Layer::F_CU };
                let shapes = ecad_shape::item::pad_copper(pad, pad.stack.on(side), 5_000);
                left.entry(pin.net).or_default().push(Near { pad, shapes, gap: gap[0].max(gap[1]) });
            }
        }
        let is_near = |net: NetId, shape: &Shape, layer: Option<Layer>| {
            let is_it = |n: &Near| {
                layer.is_none_or(|l| n.pad.layers.contains(l)) && n.shapes.iter().any(|s| s.touches(shape, n.gap))
            };
            left.get(&net).is_some_and(|all| all.iter().any(is_it))
        };
        let tracks = board.tracks.iter().filter(|t| {
            nets.contains(&t.net) || is_near(t.net, &Shape::track(t.start, t.end, t.width), Some(t.layer))
        });
        let vias = board.vias.iter().filter(|v| {
            let shape = || Shape::Circle { center: v.position, radius: v.size_on(v.top) / 2 };
            nets.contains(&v.net) || is_near(v.net, &shape(), None)
        });
        let drops = board.zones.iter().filter(|z| z.teardrop.is_some() && nets.contains(&z.net));
        tracks.map(|t| t.node).chain(vias.map(|v| v.node)).chain(drops.map(|z| z.node)).collect()
    }

    /// The pins of each FPGA as its program needs them.
    pub fn code(&self, nets: &Nets) -> Vec<Code> {
        code::code(&self.found, &self.origin, nets)
    }
}

/// A pad that goes to another net, and how far the old one has to keep away.
struct Near<'a> {
    pad: &'a Pad,
    shapes: Vec<Shape>,
    gap: Nm,
}

/// The gates that get the letters of others: what was on the first is on the second now.
fn lettered<'a>(found: &'a Found, origin: &[usize]) -> Vec<(&'a Group, &'a Member, &'a Member)> {
    let mut out = Vec::new();
    for g in found.groups.iter().filter(|g| g.what == What::Units) {
        for to in &g.members {
            let from = g.members.iter().find(|m| m.pins.contains(&origin[to.pins[0]]));
            out.extend(from.filter(|f| *f != to).map(|f| (g, f, to)));
        }
    }
    out
}

/// The pin whose place on the page each pin gets when gates change their letters.
fn drawn(found: &Found, origin: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = (0..origin.len()).collect();
    for (_, from, to) in lettered(found, origin) {
        for (p, q) in to.pins.iter().zip(&from.pins) {
            out[*p] = *q;
        }
    }
    out
}

fn spot(pins: &[find::Pin], i: usize) -> (&str, &str) {
    (&pins[i].reference, &pins[i].spot.pad)
}
