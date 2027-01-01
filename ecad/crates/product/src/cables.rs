//! What a workshop needs to make the cables of a product: which wire goes from where to where, in which colour and how
//! long, where wires are joined, and what to order. One [`Harness`] is one cable, or a bundle of them that branches.

use crate::bundle::{Bundle, Node, Way};
use crate::color::{Color, fitting};
use crate::family::{WIRES, across, family, wire_name};
use crate::file::End;
use crate::member::Net;
use crate::names::{Job, job};
use crate::whole::{At, Seen, Whole, Wire};
use crate::wires::used;
use ecad_roles::NetKind;
use std::collections::BTreeMap;

/// Where a wire ends.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Foot {
    Pin(End, String),
    /// Several wires are joined there: a place in [`Harness::splices`].
    Splice(usize),
}

/// One wire as it is cut.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    /// As it is counted in its cable.
    pub number: usize,
    /// The links that it is part of. Several share it on the way to a splice.
    pub links: Vec<usize>,
    pub feet: [Foot; 2],
    /// What the net is called on either side, empty where a pin is open.
    pub nets: [String; 2],
    pub color: Color,
    pub wire_mm2: Option<f64>,
    pub length_mm: f64,
    /// The ways of the bundle that it goes through.
    pub ways: Vec<usize>,
    /// The number of the wire that it is to be twisted with.
    pub twisted: Option<usize>,
    /// What flows through it at most, if that is known.
    pub amps: f64,
}

/// Where wires are joined with each other, and not in a plug.
#[derive(Clone, PartialEq, Debug)]
pub struct Splice {
    pub name: String,
    pub at: Node,
}

/// One plug of a cable.
#[derive(Clone, PartialEq, Debug)]
pub struct Plug {
    pub end: End,
    /// What it is.
    pub kind: String,
    /// Housing and contact, if they are known.
    pub order: Option<[String; 2]>,
    /// How many contacts get a wire.
    pub contacts: usize,
}

/// What runs through one way of a bundle.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Trunk {
    pub wires: usize,
    /// About so thick are they together, in millimetres.
    pub thick: f64,
    /// The sleeve that fits over it.
    pub sleeve: Option<f64>,
}

/// A cable that is made in one piece.
#[derive(Clone, PartialEq, Debug)]
pub struct Harness {
    /// `W1`, as the cables of a product are counted, or the name of its bundle.
    pub name: String,
    pub links: Vec<usize>,
    /// Its ways, one for a plain cable.
    pub tree: Bundle,
    pub runs: Vec<Run>,
    pub splices: Vec<Splice>,
    pub plugs: Vec<Plug>,
    /// For each way of the tree.
    pub trunks: Vec<Trunk>,
}

/// The sleeves that one can buy, by what fits in, in millimetres.
const SLEEVES: [f64; 12] = [2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 25.0, 30.0, 40.0];

/// A wire of a link before it is known where it is joined with others.
struct Strand {
    link: usize,
    wire: usize,
    feet: [(End, String); 2],
    nets: [Option<At>; 2],
    /// The nodes from one end to the other, and the ways between them.
    nodes: Vec<Node>,
    ways: Vec<usize>,
    mm2: Option<f64>,
    amps: f64,
}

impl Harness {
    pub fn plug(&self, end: &End) -> Option<&Plug> {
        self.plugs.iter().find(|p| p.end == *end)
    }

    /// Where a wire ends, in words.
    pub fn foot(&self, foot: &Foot) -> String {
        match foot {
            Foot::Pin(end, pin) => format!("{end} pin {pin}"),
            Foot::Splice(i) => self.splices[*i].name.clone(),
        }
    }

    /// The wires at a plug by its pins: the pin, the wire, and which end of it is there.
    pub fn at(&self, end: &End) -> Vec<(&str, &Run, usize)> {
        let one = |r| (0..2).filter_map(move |k| {
            let r: &Run = r;
            matches!(&r.feet[k], Foot::Pin(e, _) if e == end).then_some((r, k))
        });
        let mut out: Vec<(&str, &Run, usize)> = self
            .runs
            .iter()
            .flat_map(one)
            .filter_map(|(r, k)| if let Foot::Pin(_, pin) = &r.feet[k] { Some((&**pin, r, k)) } else { None })
            .collect();
        out.sort_by(|a, b| ecad_schematic::natural_order(a.0, b.0));
        out
    }

    /// Whether it parts on its way, or is tied together from several cables.
    pub fn is_bundle(&self) -> bool {
        self.links.len() > 1
    }
}

/// The wires of a link that are made, with their places in it: those that are open at both ends are not.
fn made<'s>(whole: &Whole, seen: &'s Seen) -> Vec<(usize, &'s Wire, [Option<At>; 2])> {
    let there = seen.wires.iter().enumerate().filter(|(_, w)| w.pins.iter().all(Option::is_some));
    there.map(|(i, w)| (i, w, whole.nets_of(seen, w))).filter(|(.., nets)| nets.iter().any(Option::is_some)).collect()
}

/// The links that are made in one piece, with the name of each piece. A bundle stands where its first cable does.
fn pieces(whole: &Whole) -> Vec<(String, Vec<usize>, Option<usize>)> {
    let mut out: Vec<(String, Vec<usize>, Option<usize>)> = Vec::new();
    let links = whole.product.links.iter().enumerate().filter(|(_, l)| l.cable().is_some());
    for (n, (i, _)) in links.enumerate() {
        match whole.product.bundle_of(i) {
            None => out.push((format!("W{}", n + 1), vec![i], None)),
            Some(b) => match out.iter_mut().find(|p| p.2 == Some(b)) {
                Some(p) => p.1.push(i),
                None => out.push((whole.product.bundles[b].name.clone(), vec![i], Some(b))),
            },
        }
    }
    out
}

/// The colour of each wire of each link. Within one bundle a net has the same one everywhere, and no two have the same
/// as long as there are enough.
pub fn colors(whole: &Whole) -> Vec<Vec<Option<Color>>> {
    let mut out: Vec<Vec<Option<Color>>> = whole.links.iter().map(|s| vec![None; s.wires.len()]).collect();
    for (_, links, _) in pieces(whole) {
        // What a person chose is taken before anything else is given.
        let mut known: BTreeMap<At, Color> = BTreeMap::new();
        let mut used: Vec<Color> = links.iter().flat_map(|l| whole.product.links[*l].colors.values().copied()).collect();
        let kinds = [Some(NetKind::Ground), Some(NetKind::Supply), None];
        for kind in kinds {
            for &l in &links {
                for (i, wire, nets) in made(whole, &whole.links[l]) {
                    let of = |k: NetKind| nets.iter().flatten().filter_map(|n| whole.net(*n)).find(|n| n.kind == k);
                    let net: Option<&Net> = of(NetKind::Ground).or_else(|| of(NetKind::Supply));
                    if net.map(|n| n.kind) != kind {
                        continue;
                    }
                    let Some(key) = nets.iter().flatten().flat_map(|n| whole.one_with(*n)).min() else { continue };
                    out[l][i] = Some(whole.product.links[l].colors.get(&wire.numbers[0]).copied().unwrap_or_else(|| {
                        *known.entry(key).or_insert_with(|| {
                            let color = fitting(net, &used);
                            used.push(color);
                            color
                        })
                    }));
                }
            }
        }
    }
    out
}

/// All cables of a product in the order of its links.
pub fn harnesses(whole: &Whole) -> Vec<Harness> {
    let colors = colors(whole);
    pieces(whole).into_iter().filter_map(|(name, links, bundle)| harness(whole, &colors, name, links, bundle)).collect()
}

fn harness(whole: &Whole, colors: &[Vec<Option<Color>>], name: String, links: Vec<usize>, bundle: Option<usize>) -> Option<Harness> {
    let product = whole.product;
    let links: Vec<usize> = links.into_iter().filter(|l| whole.links[*l].ends.is_some()).collect();
    let first = &product.links[*links.first()?];
    let tree = bundle.map_or_else(
        || Bundle { ways: vec![Way::new(Node::Plug(first.ends[0].clone()), Node::Plug(first.ends[1].clone()), first.cable().map_or(0.0, |c| c.length_mm))], is_bare: true, ..Bundle::default() },
        |b| product.bundles[b].clone(),
    );
    let mut strands: Vec<Strand> = Vec::new();
    for &l in &links {
        let (link, seen) = (&product.links[l], &whole.links[l]);
        let ends = link.ends.clone().map(Node::Plug);
        let Some(ways) = tree.path(&ends[0], &ends[1]) else { continue };
        let mut nodes = vec![ends[0].clone()];
        for w in &ways {
            nodes.push(tree.ways[*w].other(&nodes[nodes.len() - 1]).clone());
        }
        let load = used(whole, l);
        for (wire, w, nets) in made(whole, seen) {
            let is = |k: NetKind| nets.iter().all(|n| n.and_then(|n| whole.net(n)).is_some_and(|n| n.kind == k));
            let amps = load.as_ref().map_or(0.0, |u| match () {
                () if is(NetKind::Supply) => nets.iter().flatten().filter_map(|n| whole.net(*n)?.amps).reduce(f64::min).unwrap_or(0.0) / u.supply_wires.max(1) as f64,
                () if is(NetKind::Ground) => u.back / u.ground_wires.max(1) as f64,
                () => 0.0,
            });
            let feet = [0, 1].map(|k| (link.ends[k].clone(), w.numbers[k].clone()));
            strands.push(Strand { link: l, wire, feet, nets, nodes: nodes.clone(), ways: ways.clone(), mm2: load.as_ref().and_then(|u| u.wire), amps });
        }
    }
    let (runs, splices) = cut(whole, &tree, &strands, colors);
    let mut plugs: Vec<Plug> = Vec::new();
    for (l, k) in links.iter().flat_map(|l| [(l, 0), (l, 1)]) {
        let end = &product.links[*l].ends[k];
        if plugs.iter().any(|p| p.end == *end) {
            continue;
        }
        let part = whole.links[*l].ends.and_then(|e| whole.part(e[k]));
        let kind = part.and_then(family);
        let mut pins: Vec<&String> = strands.iter().flat_map(|s| &s.feet).filter(|f| f.0 == *end).map(|f| &f.1).collect();
        pins.sort_unstable();
        pins.dedup();
        plugs.push(Plug {
            end: end.clone(),
            kind: kind.map(|f| f.name.to_owned()).or(part.map(|p| p.value.clone())).unwrap_or_default(),
            order: part.and_then(|p| kind?.parts(p.contacts().count())),
            contacts: pins.len(),
        });
    }
    let trunk = |w: usize| {
        let mut thick: Vec<f64> = runs.iter().filter(|r| r.ways.contains(&w)).map(|r| across(r.wire_mm2.unwrap_or(WIRES[1].0))).collect();
        thick.sort_by(|a, b| b.total_cmp(a));
        // Round things leave room between them. Two lie beside each other.
        let round = 1.2 * thick.iter().map(|d| d * d).sum::<f64>().sqrt();
        let round = if thick.len() < 2 { round / 1.2 } else { round.max(thick[0] + thick[1]) };
        let sleeve = SLEEVES.into_iter().find(|s| *s >= round).filter(|_| thick.len() > 1 && !tree.is_bare);
        Trunk { wires: thick.len(), thick: (round * 10.0).round() / 10.0, sleeve }
    };
    let trunks = (0..tree.ways.len()).map(trunk).collect();
    Some(Harness { name, links, tree, runs, splices, plugs, trunks })
}

/// Cuts the strands where several share a pin: one wire goes to that pin, and where their ways part it is joined with the
/// others.
fn cut(whole: &Whole, tree: &Bundle, strands: &[Strand], colors: &[Vec<Option<Color>>]) -> (Vec<Run>, Vec<Splice>) {
    // For either end of each strand, the splice, and how many nodes away it is.
    let mut joined: Vec<[Option<(usize, usize)>; 2]> = vec![[None; 2]; strands.len()];
    let mut splices: Vec<(Node, Vec<(usize, usize)>)> = Vec::new();
    let mut pins: BTreeMap<&(End, String), Vec<(usize, usize)>> = BTreeMap::new();
    for (s, strand) in strands.iter().enumerate() {
        (0..2).for_each(|k| pins.entry(&strand.feet[k]).or_default().push((s, k)));
    }
    let node = |s: usize, k: usize, i: usize| {
        let nodes = &strands[s].nodes;
        nodes.get(if k == 0 { Some(i) } else { nodes.len().checked_sub(1 + i) }?)
    };
    for all in pins.values().filter(|a| a.len() > 1) {
        let (s, k) = all[0];
        let same = (0..strands[s].nodes.len()).take_while(|i| all.iter().all(|(t, l)| node(*t, *l, *i) == node(s, k, *i))).count();
        // Two that go all the way together sit in one contact.
        let Some(at) = same.checked_sub(1).filter(|i| *i > 0).and_then(|i| Some((i, node(s, k, i)?))).filter(|(_, n)| n.plug().is_none()) else { continue };
        splices.push((at.1.clone(), all.clone()));
        all.iter().for_each(|(s, k)| joined[*s][*k] = Some((splices.len() - 1, at.0)));
    }
    // Two splices at one place with a wire between them are one.
    for s in 0..strands.len() {
        if let [Some((a, _)), Some((b, _))] = joined[s]
            && a != b
            && splices[a].0 == splices[b].0
        {
            joined.iter_mut().flatten().flatten().filter(|j| j.0 == b).for_each(|j| j.0 = a);
            let more = std::mem::take(&mut splices[b].1);
            splices[a].1.extend(more);
        }
    }
    let kept: Vec<usize> = (0..splices.len()).filter(|i| !splices[*i].1.is_empty()).collect();
    let place = |i: usize| kept.iter().position(|k| *k == i).unwrap_or(0);
    let title = |at: Option<At>| at.map(|n| whole.title(n).english().to_owned()).unwrap_or_default();
    let long = |ways: &[usize]| (ways.iter().map(|w| tree.ways[*w].length_mm).sum::<f64>() * 10.0).round() / 10.0;
    let color = |s: &Strand| colors[s.link][s.wire].or(Color::parse("WH")).unwrap_or_else(|| fitting(None, &[]));
    let mut runs: Vec<Run> = Vec::new();
    let mut led: Vec<&(End, String)> = Vec::new();
    for (i, s) in strands.iter().enumerate() {
        // A piece to a splice is made once, for all that share it.
        for k in 0..2 {
            let Some((splice, steps)) = joined[i][k] else { continue };
            if led.contains(&&s.feet[k]) {
                continue;
            }
            led.push(&s.feet[k]);
            let all: Vec<&Strand> = pins[&s.feet[k]].iter().map(|(t, _)| &strands[*t]).collect();
            let ways = if k == 0 { s.ways[..steps].to_vec() } else { s.ways[s.ways.len() - steps..].to_vec() };
            let amps: f64 = all.iter().map(|t| t.amps).sum();
            let most = all.iter().filter_map(|t| t.mm2).reduce(f64::max);
            let wire_mm2 = most.map(|m| WIRES.iter().find(|w| w.0 >= m && w.2 >= amps).map_or(m, |w| w.0));
            let mut links: Vec<usize> = all.iter().map(|t| t.link).collect();
            links.dedup();
            runs.push(Run {
                number: 0,
                links,
                feet: [Foot::Pin(s.feet[k].0.clone(), s.feet[k].1.clone()), Foot::Splice(place(splice))],
                nets: [title(s.nets[k]), String::new()],
                color: color(all[0]),
                wire_mm2,
                length_mm: long(&ways),
                ways,
                twisted: None,
                amps,
            });
        }
        let foot = |k: usize| joined[i][k].map_or_else(|| Foot::Pin(s.feet[k].0.clone(), s.feet[k].1.clone()), |j| Foot::Splice(place(j.0)));
        let (from, to) = (joined[i][0].map_or(0, |j| j.1), s.ways.len() - joined[i][1].map_or(0, |j| j.1));
        let feet = [foot(0), foot(1)];
        if from >= to || feet[0] == feet[1] {
            continue;
        }
        let ways = s.ways[from..to].to_vec();
        // All that hang on one splice are one net, so they look alike.
        let like = (0..2).find_map(|k| joined[i][k]).map_or(s, |j| &strands[splices[j.0].1[0].0]);
        runs.push(Run { number: 0, links: vec![s.link], feet, nets: s.nets.map(title), color: color(like), wire_mm2: s.mm2, length_mm: long(&ways), ways, twisted: None, amps: s.amps });
    }
    let key = |r: &Run| {
        let of = |f: &Foot| match f {
            Foot::Pin(e, pin) => (0, strands.iter().position(|s| s.feet.iter().any(|x| x.0 == *e)).unwrap_or(0), e.clone(), pin.parse::<u32>().unwrap_or(u32::MAX), pin.clone()),
            Foot::Splice(i) => (1, *i, End::new("", ""), 0, String::new()),
        };
        [of(&r.feet[0]), of(&r.feet[1])]
    };
    runs.sort_by_cached_key(key);
    runs.iter_mut().enumerate().for_each(|(i, r)| r.number = i + 1);
    twist(&mut runs);
    let splices = kept.iter().enumerate().map(|(i, k)| Splice { name: format!("S{}", i + 1), at: splices[*k].0.clone() }).collect();
    (runs, splices)
}

/// The two lines of a pair, by the names of their nets: `CANH` and `CANL`, `D+` and `D-`, `TX_P` and `TX_N`.
fn is_pair(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_uppercase(), b.to_uppercase());
    let same = |ends: [&str; 2]| a.strip_suffix(ends[0]).is_some_and(|x| b.strip_suffix(ends[1]) == Some(x));
    matches!((job(&a), job(&b)), (Some(Job::CanHigh), Some(Job::CanLow)) | (Some(Job::Positive), Some(Job::Negative))) && a.len() == b.len()
        || [["+", "-"], ["_P", "_N"]].into_iter().any(same)
}

fn twist(runs: &mut [Run]) {
    for i in 0..runs.len() {
        if runs[i].twisted.is_some() {
            continue;
        }
        let is_other = |r: &Run| r.twisted.is_none() && r.ways == runs[i].ways && r.nets.iter().zip(&runs[i].nets).any(|(n, m)| is_pair(m, n));
        if let Some(j) = (0..runs.len()).find(|j| *j != i && is_other(&runs[*j])) {
            (runs[i].twisted, runs[j].twisted) = (Some(runs[j].number), Some(runs[i].number));
        }
    }
}

/// A thing to order for the cables.
#[derive(Clone, PartialEq, Debug)]
pub struct Order {
    pub what: String,
    pub number: String,
    pub count: usize,
    pub unit: &'static str,
}

/// The same things together. Wire and sleeve are in metres, rounded up, with a tenth more for cutting.
pub fn orders(all: &[Harness]) -> Vec<Order> {
    let mut out: Vec<Order> = Vec::new();
    let mut add = |what: &str, number: &str, count: usize| match out.iter_mut().find(|o| o.what == what && o.number == number) {
        Some(o) => o.count += count,
        None => out.push(Order { what: what.to_owned(), number: number.to_owned(), count, unit: "pcs" }),
    };
    let mut metres: Vec<(String, f64)> = Vec::new();
    let mut long = |what: String, mm: f64| match metres.iter_mut().find(|m| m.0 == what) {
        Some(m) => m.1 += mm,
        None => metres.push((what, mm)),
    };
    for h in all {
        for p in &h.plugs {
            match &p.order {
                Some([housing, contact]) => {
                    add(&format!("{} housing", p.kind), housing, 1);
                    add(&format!("{} contact", p.kind), contact, p.contacts);
                }
                None => add(&format!("plug for {}", p.kind), "", 1),
            }
        }
        if !h.splices.is_empty() {
            add("splice with sleeve", "", h.splices.len());
        }
        for r in &h.runs {
            if let Some(w) = r.wire_mm2 {
                long(format!("wire {} {}", wire_name(w), r.color.name().english()), r.length_mm);
            }
        }
        for (t, w) in h.trunks.iter().zip(&h.tree.ways) {
            if let Some(s) = t.sleeve {
                long(format!("sleeve {s} mm"), w.length_mm);
            }
        }
    }
    metres.sort_by_key(|m| m.0.starts_with("sleeve"));
    out.extend(metres.into_iter().map(|(what, mm)| Order { what, number: String::new(), count: (mm * 1.1 / 1000.0).ceil() as usize, unit: "m" }));
    out
}

fn cell(text: &str) -> String {
    let is_plain = !text.contains(['"', ',', '\n', ';']);
    if is_plain { text.to_owned() } else { format!("\"{}\"", text.replace('"', "\"\"")) }
}

pub(crate) fn row(cells: &[String]) -> String {
    let mut out = cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    out.push('\n');
    out
}

/// One line for each wire.
pub fn wires_csv(all: &[Harness]) -> String {
    let mut out = "Cable,From,Pin,Net,To,Pin,Net,Wire mm2,Length mm,Wire,Colour,Twisted with\n".to_owned();
    for h in all {
        for r in &h.runs {
            let foot = |k: usize| match &r.feet[k] {
                Foot::Pin(end, pin) => [end.to_string(), pin.clone(), r.nets[k].clone()],
                Foot::Splice(i) => [h.splices[*i].name.clone(), String::new(), String::new()],
            };
            let mut cells = vec![h.name.clone()];
            cells.extend(foot(0));
            cells.extend(foot(1));
            cells.push(r.wire_mm2.map(|w| w.to_string()).unwrap_or_default());
            cells.push(r.length_mm.to_string());
            cells.push(r.number.to_string());
            cells.push(r.color.code());
            cells.push(r.twisted.map(|t| t.to_string()).unwrap_or_default());
            out += &row(&cells);
        }
    }
    out
}

pub fn orders_csv(all: &[Harness]) -> String {
    let mut out = "What,Number,Count,Unit\n".to_owned();
    for o in orders(all) {
        out += &row(&[o.what, o.number, o.count.to_string(), o.unit.to_owned()]);
    }
    out
}
