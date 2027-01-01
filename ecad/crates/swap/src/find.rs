//! What on a board can change places without anybody noticing.

use ecad_say::{Said, say, word};
use crate::Wish;
use crate::kinds::{self, Channels, Fpga, Free};
use ecad_board::{Board, NetId};
use ecad_geom::Pt;
use ecad_helper::view::View;
use ecad_pins::Spot;
use ecad_roles::NetKind;
use ecad_schematic::{Design, Item, Nets, PinKind, Power};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Why something stays that would have to be routed again.
pub const ROUTED: &str = word!("has tracks already");
/// Why something stays that the engineer wants so.
pub const KEPT: &str = word!("you keep it");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum What {
    /// Gates, amplifiers and the like, each drawn on its own.
    Units,
    /// Lines through a chip, with all pins of each.
    Channels,
    /// Inputs of one gate.
    Inputs,
    /// Resistors in one case.
    Resistors,
    /// Both ends of one of them.
    Ends,
    /// Pins of an FPGA in one bank.
    Pins,
    /// Pairs of them.
    Pairs,
    /// What the engineer says.
    Told,
}

impl What {
    /// `4 gates`. There are always several.
    pub fn many(self, n: usize) -> Said {
        match self {
            What::Units => say!("{n} gates"),
            What::Channels => say!("{n} channels"),
            What::Inputs => say!("{n} inputs of a gate"),
            What::Resistors => say!("{n} resistors in one case"),
            What::Ends => say!("{n} ends of a resistor"),
            What::Pins => say!("{n} pins of an FPGA"),
            What::Pairs => say!("{n} pairs of an FPGA"),
            What::Told => say!("{n} pins that you named"),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub reference: String,
    pub spot: Spot,
    pub name: String,
    pub kind: PinKind,
    pub at: Option<Pt>,
    /// The net on the board.
    pub net: NetId,
    /// A line of a pair, which only moves together with the other one.
    pub paired: bool,
}

/// One of several that can change places, with its pins in the same order as the others.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// `U3C`, `line 4 of U5`.
    pub name: Said,
    pub(crate) pins: Vec<usize>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Group {
    pub what: What,
    /// The part, or several with a comma.
    pub part: String,
    pub members: Vec<Member>,
}

#[derive(Default)]
pub(crate) struct Found {
    pub pins: Vec<Pin>,
    pub groups: Vec<Group>,
    /// What stays although it could change places, and why.
    pub stays: BTreeSet<(Said, &'static str)>,
    pub fpgas: BTreeMap<String, Fpga>,
}

/// Pins of plugs stand for what is on the other end of the cable.
fn is_plug(reference: &str, library: &str) -> bool {
    let letters = reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    let letters = letters.trim_end_matches(|c: char| c.is_ascii_digit());
    ["J", "JP", "P", "CN", "CON", "X", "XS", "XP", "SW", "S", "TP"].contains(&letters) || library.starts_with("Connector")
}

pub(crate) fn find(
    design: &Design,
    nets: &Nets,
    board: &Board,
    wish: &Wish,
    is_signal: &HashSet<NetId>,
) -> Found {
    let view = View::of(design, nets);
    let mut found = Found::default();
    let mut net_of: HashMap<(usize, usize), usize> = HashMap::new();
    for (n, net) in nets.all.iter().enumerate() {
        for (_, item) in &net.items {
            if let Item::Pin { part, pin } = *item {
                net_of.insert((part as usize, pin as usize), n);
            }
        }
    }
    let feet: HashMap<&str, usize> = board.footprints.iter().enumerate().map(|(i, f)| (f.reference(), i)).collect();
    let mut parts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut uses: HashMap<usize, usize> = HashMap::new();
    design.sheets.iter().for_each(|s| *uses.entry(s.page).or_default() += 1);
    for (i, p) in design.parts.iter().enumerate() {
        let lib = design.page(p.sheet).lib(design.symbol(p));
        if lib.is_some_and(|l| l.power == Power::No) && feet.contains_key(p.reference.as_str()) {
            parts.entry(&p.reference).or_default().push(i);
        }
    }

    // Gates of all parts that are alike, by what they have in common.
    let mut units: BTreeMap<String, Vec<Member>> = BTreeMap::new();
    for (reference, drawn) in parts {
        let first = &design.parts[drawn[0]];
        let Some(lib) = design.page(first.sheet).lib(design.symbol(first)) else { continue };
        if is_plug(reference, &design.symbol(first).lib_id) && !wish.told.iter().any(|t| t.0 == reference) {
            continue;
        }
        let start = found.pins.len();
        let foot = &board.footprints[feet[reference]];
        for &part in &drawn {
            let p = &design.parts[part];
            for q in design.pins(p) {
                let pad = design.pad(p, &q.pin.number);
                let mut pads = foot.pads.iter().filter(|p| p.number == pad);
                let on = pads.next().filter(|_| pads.next().is_none());
                let net = net_of.get(&(part, q.index)).copied();
                found.pins.push(Pin {
                    reference: reference.to_owned(),
                    name: q.pin.name.clone(),
                    kind: q.pin.kind,
                    at: on.map(|p| p.position),
                    net: on.map_or(NetId::NONE, |p| p.net),
                    paired: false,
                    spot: Spot {
                        part,
                        index: q.index,
                        sheet: p.sheet,
                        number: q.pin.number.clone(),
                        pad,
                        net,
                        crossed: net.is_some_and(|n| view.crossed[n]),
                    },
                });
            }
        }
        // A pin that is drawn on each unit is on one pad.
        let mut count: HashMap<&str, usize> = HashMap::new();
        found.pins[start..].iter().for_each(|p| *count.entry(&p.spot.pad).or_default() += 1);
        let shared: HashSet<String> = count.iter().filter(|c| *c.1 > 1).map(|c| (*c.0).to_owned()).collect();
        let is_supply = |p: &Pin| matches!(p.kind, PinKind::PowerIn | PinKind::PowerOut);
        let usable: Vec<usize> = (start..found.pins.len())
            .filter(|&i| {
                let p = &found.pins[i];
                p.at.is_some() && !shared.contains(&p.spot.pad) && !is_supply(p) && p.kind != PinKind::NoConnect
            })
            .collect();
        let known = [first.value.as_str(), lib.name.rsplit(':').next().unwrap_or("")].map(str::to_owned);
        let is_twice = drawn.iter().any(|d| uses[&design.sheets[design.parts[*d].sheet].page] > 1);
        let group = |what, members: Vec<Member>| Group { what, part: reference.to_owned(), members };
        let mut own: Vec<Group> = Vec::new();

        for (_, wanted) in wish.told.iter().filter(|t| t.0 == reference) {
            let is_it = |i: &usize| wanted.contains(&found.pins[*i].spot.number);
            let all = usable.iter().copied().filter(is_it);
            own.push(group(What::Told, all.map(|i| single(&found.pins, i)).collect()));
        }
        // What differs between units is where they are drawn, and the numbers in the names of the pins.
        if lib.units > 1 && !is_locked(design, first) {
            let rails: BTreeSet<(&str, Option<usize>)> = (found.pins[start..].iter())
                .filter(|p| is_supply(p) || shared.contains(&p.spot.pad))
                .map(|p| (p.spot.pad.as_str(), p.spot.net))
                .collect();
            for &part in &drawn {
                let p = &design.parts[part];
                let symbol = design.symbol(p);
                let pins = &lib.pins;
                let is_own = |i: &usize| {
                    let spot = &found.pins[*i].spot;
                    spot.part == part && pins.get(spot.index).is_some_and(|q| q.unit == p.unit)
                };
                let drawn_on = |i: usize| &pins[found.pins[i].spot.index];
                let mut all: Vec<usize> = (start..found.pins.len()).filter(is_own).collect();
                if all.is_empty() || all.iter().any(|i| !usable.contains(i)) {
                    continue;
                }
                all.sort_by_key(|&i| (drawn_on(i).at.x, drawn_on(i).at.y));
                let look: Vec<_> = (all.iter().map(|&i| drawn_on(i)))
                    .map(|q| (q.at, q.kind, q.shape, q.name.chars().filter(|c| !c.is_ascii_digit()).collect::<String>()))
                    .collect();
                // Symbols keep their ids when their numbers change, which works within a sheet only.
                let key = format!(
                    "{} {} {:?} {} {look:?} {rails:?} {} {}",
                    symbol.lib_id,
                    p.value,
                    symbol.field("Footprint"),
                    symbol.dnp,
                    p.sheet,
                    // On a page that is used twice, the id of a symbol is there twice.
                    if uses[&design.sheets[p.sheet].page] > 1 { reference } else { "" },
                );
                let name = Said::name(design.reference_with_unit(p));
                units.entry(key).or_default().push(Member { name, pins: all });
            }
        }
        own.extend(inside(&found.pins, &usable, reference, &known));
        if let Some(fpga) = known.iter().find_map(|n| Fpga::of(n)) {
            found.fpgas.insert(reference.to_owned(), fpga);
            own.extend(banks(&mut found.pins, &usable, reference, fpga, &view, nets));
        }
        // Nets go to another pin of the same drawing, which would be so on every sheet that shows it.
        if is_twice && !own.is_empty() {
            found.stays.insert((Said::name(reference.to_owned()), word!("its page is used more than once")));
            own.clear();
        }
        found.groups.extend(own);
    }
    for members in units.into_values().filter(|m| m.len() > 1) {
        let parts: BTreeSet<&str> = members.iter().map(|m| found.pins[m.pins[0]].reference.as_str()).collect();
        let part = parts.into_iter().collect::<Vec<_>>().join(", ");
        found.groups.push(Group { what: What::Units, part, members });
    }
    choose(&mut found, design, nets, board, wish, is_signal);
    found
}

/// Takes out what has to stay.
fn choose(
    found: &mut Found,
    design: &Design,
    nets: &Nets,
    board: &Board,
    wish: &Wish,
    is_signal: &HashSet<NetId>,
) {
    let routed: HashSet<NetId> =
        board.tracks.iter().map(|t| t.net).chain(board.vias.iter().map(|v| v.net)).collect();
    let mut single: Vec<usize> = Vec::new();
    for g in found.groups.iter().filter(|g| g.what != What::Units) {
        single.extend(g.members.iter().flat_map(|m| &m.pins));
    }
    single.sort_unstable();
    single.dedup();
    let spots: Vec<Spot> = single.iter().map(|i| found.pins[*i].spot.clone()).collect();
    let can_go: HashMap<usize, bool> = single.iter().copied().zip(ecad_pins::can_go(design, &spots)).collect();
    let Found { pins, groups, stays, .. } = found;
    let has_track = |p: &Pin| {
        // Ground is routed everywhere. That comes along.
        is_signal.contains(&p.net) && routed.contains(&p.net)
    };
    // A wire or a name without anything else on it.
    let is_loose = |p: &Pin| {
        let alone = |n: usize| nets.all[n].nodes.iter().all(|o| o.reference == p.reference) && nets.all[n].items.len() > 1;
        !p.spot.crossed && p.spot.net.is_some_and(alone)
    };
    for g in groups.iter_mut() {
        let what = g.what;
        g.members.retain(|m| {
            let mut all = m.pins.iter().map(|i| &pins[*i]);
            let first = &pins[m.pins[0]];
            let why = if wish.keep.contains(&first.reference) {
                KEPT
            } else if !wish.routed_too && all.clone().any(has_track) {
                ROUTED
            } else if what != What::Units && m.pins.iter().any(|i| !can_go[i]) {
                word!("another part touches one of its pins in the schematic")
            } else if what != What::Units && all.any(is_loose) {
                word!("nothing else is on its wire yet")
            } else {
                return true;
            };
            stays.insert((m.name.clone(), why));
            false
        });
        // Nothing can come of parts that nothing goes to.
        if g.members.iter().all(|m| m.pins.iter().all(|i| pins[*i].spot.net.is_none())) {
            g.members.clear();
        }
    }
    groups.retain(|g| g.members.len() > 1);
}

fn single(pins: &[Pin], i: usize) -> Member {
    let p = &pins[i];
    let name = match p.name.as_str() {
        "" | "~" => say!("pin {} of {}", p.spot.number, p.reference),
        n => say!("pin {} ({}) of {}", p.spot.number, n.replace("~{", "/").replace('}', ""), p.reference),
    };
    Member { name, pins: vec![i] }
}

/// Whether the library says that the units of a part are not alike.
fn is_locked(design: &Design, part: &ecad_schematic::Part) -> bool {
    let page = design.page(part.sheet);
    let Some(lib) = page.lib(design.symbol(part)) else { return false };
    let doc = &page.doc;
    let is_it = |n| doc.arg(n, 0).is_some_and(|a| doc.text(a) == "ki_locked");
    doc.find_all(lib.node, "property").any(is_it)
}

/// What can change places within a part, or within one of its units.
fn inside(pins: &[Pin], usable: &[usize], reference: &str, known: &[String]) -> Vec<Group> {
    let group = |what, members: Vec<Member>| Group { what, part: reference.to_owned(), members };
    let mut out = Vec::new();
    let is_array = reference.starts_with('R') && usable.len() > 3 && usable.iter().all(|i| pins[*i].kind == PinKind::Passive);
    if is_array {
        // `R3.1` and `R3.2` are the ends of one, or there is one pin for each, and one for all.
        let mut each: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for &i in usable {
            let name = pins[i].name.to_uppercase();
            if let Some(n) = name.strip_prefix('R')
                && let Some((n, end)) = n.split_once('.').or(Some((n, "")))
                && n.parse::<u32>().is_ok()
                && ["", "1", "2"].contains(&end)
            {
                each.entry(n.to_owned()).or_default().push(i);
            }
        }
        let count = each.values().next().map_or(0, Vec::len);
        if (1..=2).contains(&count) && each.values().all(|e| e.len() == count) && each.len() * count + 1 >= usable.len() {
            let mut members = Vec::new();
            for (n, mut e) in each {
                e.sort_by_key(|i| pins[*i].name.clone());
                if count == 2 {
                    out.push(group(What::Ends, e.iter().map(|i| single(pins, *i)).collect()));
                }
                members.push(Member { name: say!("resistor {n} in {reference}"), pins: e });
            }
            out.push(group(What::Resistors, members));
        }
        return out;
    }
    let units: BTreeSet<usize> = usable.iter().map(|i| pins[*i].spot.part).collect();
    let is_one = units.len() == 1;
    let names: HashMap<usize, kinds::Named> = usable.iter().map(|&i| (i, kinds::named(&pins[i].name))).collect();
    if known.iter().any(|n| kinds::has_equal_inputs(n)) {
        // Each unit is a gate, or all are drawn in one piece and the names tell which pins belong together.
        let mut gates: BTreeMap<(usize, Option<u32>), Vec<usize>> = BTreeMap::new();
        for &i in usable.iter().filter(|i| pins[**i].kind == PinKind::Input) {
            gates.entry((pins[i].spot.part, names[&i].line.filter(|_| is_one))).or_default().push(i);
        }
        let outputs = usable.iter().filter(|i| matches!(pins[**i].kind, PinKind::Output | PinKind::OpenCollector | PinKind::TriState));
        // In one piece, inputs without a number are only those of a single gate.
        let is_single = outputs.count() == units.len();
        for ((_, line), all) in gates {
            if (line.is_some() || is_single) && (2..=8).contains(&all.len()) {
                out.push(group(What::Inputs, all.into_iter().map(|i| single(pins, i)).collect()));
            }
        }
    }
    let how = known.iter().map(|n| kinds::channels(n)).find(|c| *c != Channels::No).unwrap_or(Channels::No);
    if how == Channels::No || !is_one {
        return out;
    }
    let mut lines: BTreeMap<(Option<u32>, u32), Vec<usize>> = BTreeMap::new();
    for &i in usable {
        if let Some(line) = names[&i].line {
            lines.entry((names[&i].block, line)).or_default().push(i);
        }
    }
    lines.values_mut().for_each(|l| l.sort_by(|a, b| (&names[a].stem, a).cmp(&(&names[b].stem, b))));
    // Two lines that switch the halves, as `1OE` and `2OE`, are no channels.
    let look = |l: &[usize]| -> Vec<(String, PinKind)> { l.iter().map(|i| (names[i].stem.clone(), pins[*i].kind)).collect() };
    let mut looks: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    for l in lines.values() {
        *looks.entry(look(l).into_iter().map(|l| l.0).collect()).or_default() += 1;
    }
    let Some(usual) = looks.into_iter().filter(|l| l.0.len() > 1).max_by_key(|l| l.1).map(|l| l.0) else { return out };
    let has_blocks = lines.keys().any(|k| k.0.is_some());
    let of_kind: Vec<_> = lines
        .iter()
        .filter(|(_, l)| look(l).iter().map(|l| &l.0).eq(&usual))
        .map(|(k, l)| (*k, l.clone()))
        .collect();
    let half = of_kind.len() / 2;
    let mut blocks: BTreeMap<(usize, Vec<String>), Vec<Member>> = BTreeMap::new();
    for (n, ((block, line), l)) in of_kind.into_iter().enumerate() {
        let block = match how {
            Channels::Block | Channels::Half if has_blocks => block.unwrap_or(0) as usize,
            Channels::Half => usize::from(n >= half),
            Channels::Block => continue,
            _ => 0,
        };
        let kinds = look(&l).iter().map(|l| l.1.name().to_owned()).collect();
        let name = match has_blocks {
            true => say!("line {line} in block {block} of {reference}"),
            false => say!("line {line} of {reference}"),
        };
        blocks.entry((block, kinds)).or_default().push(Member { name, pins: l });
    }
    out.extend(blocks.into_values().map(|m| group(What::Channels, m)));
    out
}

/// The pins of an FPGA that are free to choose, bank by bank.
fn banks(pins: &mut [Pin], usable: &[usize], reference: &str, fpga: Fpga, view: &View, nets: &Nets) -> Vec<Group> {
    // The lines of memories follow rules of their own.
    const MEMORY: &[&str] = &["DQ", "DQS", "DM", "DBI", "LDQS", "UDQS", "LDM", "UDM", "CKE", "ODT", "BA", "BG", "RAS", "CAS", "ACT"];
    let is_memory = |net: usize| {
        nets.all[net].nodes.iter().filter(|n| n.reference != reference).any(|n| {
            let name = n.name.replace(['~', '{', '}', '#', '_'], "").to_uppercase();
            MEMORY.contains(&name.trim_end_matches(|c: char| c.is_ascii_digit() || "TCPN".contains(c)))
        })
    };
    let mut free: Vec<(usize, Free)> = Vec::new();
    for &i in usable {
        let net = pins[i].spot.net;
        if net.is_some_and(|n| view.kinds[n] != NetKind::Signal || is_memory(n)) {
            continue;
        }
        free.extend(fpga.free(&pins[i].name).map(|f| (i, f)));
    }
    let mut pairs: BTreeMap<(&str, &str), [Option<usize>; 2]> = BTreeMap::new();
    for (i, f) in &free {
        if let Some((pair, side)) = &f.pair {
            pairs.entry((&f.bank, pair)).or_default()[usize::from(!side)] = Some(*i);
        }
    }
    let group = |what, members: Vec<Member>| Group { what, part: reference.to_owned(), members };
    let (mut whole, mut alone): (BTreeMap<&str, Vec<Member>>, BTreeMap<&str, Vec<Member>>) = Default::default();
    for (&(bank, pair), ends) in &pairs {
        let &[Some(p), Some(n)] = ends else { continue };
        let names = [p, n].map(|i| pins[i].spot.net.map(|n| view.names[n].as_str()));
        let is_pair = names[0].zip(names[1]).is_some_and(|(a, b)| is_pair(a, b));
        let is_open = |i: usize| pins[i].spot.net.is_none_or(|n| nets.all[n].nodes.len() < 2);
        if is_pair || (is_open(p) && is_open(n)) {
            let name = say!("pair {pair} in bank {bank} of {reference}");
            whole.entry(bank).or_default().push(Member { name, pins: vec![p, n] });
        }
        if is_pair {
            pins[p].paired = true;
            pins[n].paired = true;
        }
    }
    for (i, f) in &free {
        if !pins[*i].paired {
            alone.entry(&f.bank).or_default().push(single(pins, *i));
        }
    }
    let whole = whole.into_values().map(|m| group(What::Pairs, m));
    whole.chain(alone.into_values().map(|m| group(What::Pins, m))).collect()
}

/// `CLK_P` and `CLK_N`, `D+` and `D-`: names that differ in one letter which says so.
fn is_pair(a: &str, b: &str) -> bool {
    let differ: Vec<_> = a.chars().zip(b.chars()).filter(|(a, b)| a != b).collect();
    a.len() == b.len() && matches!(differ[..], [('P', 'N') | ('N', 'P') | ('+', '-') | ('-', '+')])
}
