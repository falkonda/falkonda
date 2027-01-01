//! Reads and writes the files of WireViz, an open format for harnesses in YAML. Written from the description of the format
//! (`docs/syntax.md` of WireViz 0.4), with nothing of its program.

use crate::bundle::Node;
use crate::cables::{Foot, Harness};
use crate::color::Color;
use crate::file::End;
use crate::loose::{Loose, LoosePlug, LooseShield, LooseWire, Tip};
use crate::table::of_gauge;
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The usual colours of the wires in bought cables.
const DIN: &str = "WH BN GN YE GY PK BU RD BK VT GYPK RDBU WHGN BNGN WHYE YEBN WHGY GYBN WHPK PKBN WHBU BNBU WHRD BNRD WHBK BNBK GYGN YEGY PKGN YEPK GNBU YEBU GNRD YERD GNBK YEBK GYBU PKBU GYRD PKRD GYBK PKBK BUBK RDBK WHBNBK YEGNBK GYPKBK RDBUBK WHGNBK BNGNBK WHYEBK YEBNBK WHGYBK GYBNBK WHPKBK PKBNBK WHBUBK BNBUBK WHRDBK BNRDBK";
const IEC: &str = "BN RD OG YE GN BU VT GY WH BK";
const TEL: &str = "BUWH WHBU OGWH WHOG GNWH WHGN BNWH WHBN SLWH WHSL BURD RDBU OGRD RDOG GNRD RDGN BNRD RDBN SLRD RDSL BUBK BKBU OGBK BKOG GNBK BKGN BNBK BKBN SLBK BKSL BUYE YEBU OGYE YEOG GNYE YEGN BNYE YEBN SLYE YESL BUVT VTBU OGVT VTOG GNVT VTGN BNVT VTBN SLVT VTSL";
const TELALT: &str = "WHBU BU WHOG OG WHGN GN WHBN BN WHSL SL RDBU BURD RDOG OGRD RDGN GNRD RDBN BNRD RDSL SLRD BKBU BUBK BKOG OGBK BKGN GNBK BKBN BNBK BKSL SLBK YEBU BUYE YEOG OGYE YEGN GNYE YEBN BNYE YESL SLYE VTBU BUVT VTOG OGVT VTGN GNVT VTBN BNVT VTSL SLVT";
const T568A: &str = "WHGN GN WHOG BU WHBU OG WHBN BN";
const T568B: &str = "WHOG OG WHGN BU WHBU GN WHBN BN";
const BW: &str = "BK WH";

fn code(name: &str) -> Option<&'static str> {
    [("DIN", DIN), ("IEC", IEC), ("TEL", TEL), ("TELALT", TELALT), ("T568A", T568A), ("T568B", T568B), ("BW", BW)].into_iter().find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.1)
}

/// A number or a text as a text.
fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn texts(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Sequence(all)) => all.iter().map(|v| text(v).unwrap_or_default()).collect(),
        Some(v) => text(v).into_iter().collect(),
        None => Vec::new(),
    }
}

/// `1-4` is 1, 2, 3, 4, and `4-1` the same backwards.
fn spread(all: &[String]) -> Vec<String> {
    let one = |t: &String| {
        let range = t.split_once('-').and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)));
        match range {
            Some((a, b)) if (a - b).abs() < 1000 && a <= b => (a..=b).map(|i| i.to_string()).collect(),
            Some((a, b)) if (a - b).abs() < 1000 => (b..=a).rev().map(|i| i.to_string()).collect(),
            _ => vec![t.clone()],
        }
    };
    all.iter().flat_map(one).collect()
}

/// `<<: *name` takes the keys of another one in. The same key may stand there several times, which YAML itself does not
/// allow, so each gets a name of its own before it is read.
fn named_merges(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text;
    let mut n = 0;
    while let Some(at) = rest.find("<<:") {
        let is_key = rest[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || c == '{' || c == ',');
        out += &rest[..at];
        if is_key {
            _ = write!(out, "\"<<{n}\":");
            n += 1;
        } else {
            out += "<<:";
        }
        rest = &rest[at + 3..];
    }
    out + rest
}

/// The keys of a part with those it takes in. What stands there itself counts more, and then what was named last.
fn merged(v: &Value) -> Mapping {
    let Value::Mapping(m) = v else { return Mapping::new() };
    let mut out = Mapping::new();
    let is_merge = |k: &Value| k.as_str().is_some_and(|k| k.starts_with("<<"));
    for (_, from) in m.iter().filter(|(k, _)| is_merge(k)) {
        match from {
            Value::Sequence(all) => all.iter().rev().for_each(|v| out.extend(merged(v))),
            v => out.extend(merged(v)),
        }
    }
    out.extend(m.iter().filter(|(k, _)| !is_merge(k)).map(|(k, v)| (k.clone(), v.clone())));
    out
}

fn section(all: &Mapping, name: &str) -> Vec<(String, Mapping)> {
    let Some(Value::Mapping(m)) = all.get(name) else { return Vec::new() };
    m.iter().filter_map(|(k, v)| Some((text(k)?, merged(v)))).collect()
}

/// A plug as it stands in the file.
#[derive(Clone, Default)]
struct Connector {
    about: LoosePlug,
    is_simple: bool,
    is_splice: bool,
}

#[derive(Clone, Default)]
struct Wires {
    /// Without a skin around them all.
    is_bundle: bool,
    colors: Vec<Color>,
    labels: Vec<String>,
    mm2: Option<f64>,
    length_mm: f64,
    has_shield: bool,
    twists: Vec<[usize; 2]>,
}

fn connector(m: &Mapping) -> Connector {
    let word = |key: &str| m.get(key).and_then(text).unwrap_or_default();
    let kind = [word("type"), word("subtype")].join(" ").trim().to_owned();
    let labels = texts(m.get("pinlabels"));
    let count = m.get("pincount").and_then(Value::as_u64).map(|c| c.min(2000) as usize);
    let mut pins = texts(m.get("pins"));
    let is_simple = word("style") == "simple";
    let many = count.unwrap_or(labels.len().max(pins.len())).max(1);
    if pins.is_empty() {
        pins = (1..=many).map(|i| i.to_string()).collect();
    }
    let mut about = LoosePlug { housing: word("mpn"), pins: pins.into_iter().enumerate().map(|(i, p)| (p, labels.get(i).cloned().unwrap_or_default())).collect(), ..LoosePlug::default() };
    for c in m.get("additional_components").and_then(Value::as_sequence).into_iter().flatten() {
        let c = merged(c);
        let word = |key: &str| c.get(key).and_then(text).unwrap_or_default();
        let kind = [word("type"), word("subtype")].join(" ").to_lowercase();
        let number = [word("mpn"), word("pn")].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
        let to = match () {
            () if ["crimp", "contact", "terminal"].iter().any(|w| kind.contains(w)) => &mut about.contact,
            () if kind.contains("empty") || kind.contains("plug") || kind.contains("blank") => &mut about.blank,
            () if kind.contains("seal") => &mut about.seal,
            () => continue,
        };
        if to.is_empty() {
            *to = number;
        }
    }
    let is_splice = kind.to_lowercase().contains("splice");
    about.kind = kind;
    Connector { about, is_simple, is_splice }
}

fn millimetres(v: Option<&Value>) -> Result<f64, String> {
    let Some(t) = v.and_then(text) else { return Ok(0.0) };
    let digits = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let number: f64 = t[..digits].parse().map_err(|_| format!("{t} is no length"))?;
    let per = match t[digits..].trim().to_lowercase().as_str() {
        "" | "m" => 1000.0,
        "cm" => 10.0,
        "mm" => 1.0,
        "in" | "inch" | "\"" => 25.4,
        "ft" | "feet" | "'" => 304.8,
        other => return Err(format!("{other} is no unit of a length")),
    };
    Ok((number * per * 10.0).round() / 10.0)
}

fn copper(v: Option<&Value>) -> Option<f64> {
    let t = v.and_then(text)?.to_lowercase();
    let digits: String = t.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let number: f64 = digits.parse().ok().filter(|n| *n > 0.0)?;
    Some(if t.contains("awg") { of_gauge(number) } else { number })
}

fn wires(name: &str, m: &Mapping, doubts: &mut Vec<String>) -> Result<Wires, String> {
    let word = |key: &str| m.get(key).and_then(text).unwrap_or_default();
    let mut all = texts(m.get("colors"));
    let count = m.get("wirecount").and_then(Value::as_u64).map(|c| c.min(2000) as usize);
    if all.is_empty() && !word("color_code").is_empty() {
        match code(&word("color_code")) {
            Some(c) => all = c.split(' ').map(str::to_owned).collect(),
            None => doubts.push(format!("Cable {name}: the colour code {} is not known.", word("color_code"))),
        }
    }
    let count = count.unwrap_or(all.len());
    let mut color = |c: &String| {
        Color::parse(c).unwrap_or_else(|| {
            if !c.is_empty() {
                let words = format!("Cable {name}: the colour {c} is not known.");
                if !doubts.contains(&words) {
                    doubts.push(words);
                }
            }
            Color::ANY
        })
    };
    let colors = (0..count).map(|i| if all.is_empty() { Color::ANY } else { color(&all[i % all.len()]) }).collect();
    // Nothing in the format says it, so it stands in the notes: `twisted: 1+2, 3+4`.
    let notes = word("notes");
    let twists = notes.lines().filter_map(|l| l.trim().strip_prefix("twisted:").map(str::to_owned)).flat_map(|l| {
        let pair = |p: &str| p.split_once('+').and_then(|(a, b)| Some([a.trim().parse().ok()?, b.trim().parse().ok()?]));
        l.split(',').filter_map(pair).collect::<Vec<[usize; 2]>>()
    });
    Ok(Wires {
        is_bundle: word("category") == "bundle",
        colors,
        labels: texts(m.get("wirelabels")),
        mm2: copper(m.get("gauge")),
        length_mm: millimetres(m.get("length")).map_err(|e| format!("cable {name}: {e}"))?,
        has_shield: !matches!(m.get("shield"), None | Some(Value::Bool(false) | Value::Null)),
        twists: twists.collect(),
    })
}

/// One thing in a row of a connection: what it is called, and its pins or wires.
struct Item {
    name: String,
    at: Option<Vec<String>>,
}

fn is_arrow(t: &str) -> bool {
    t.len() >= 2 && t.chars().all(|c| "<>-=".contains(c))
}

/// Everything that one row of a connection runs through, one list for each thing.
enum Link {
    Arrow,
    Plug(Vec<(End, String)>),
    Cable(Vec<(String, Strand)>),
}

#[derive(Clone, PartialEq)]
enum Strand {
    Wire(usize),
    Braid,
}

struct Reader {
    mark: String,
    connectors: BTreeMap<String, Connector>,
    cables: BTreeMap<String, Wires>,
    /// What was made of them, by the names in the harness.
    made: BTreeMap<String, Connector>,
    laid: BTreeMap<String, Wires>,
    count: BTreeMap<String, usize>,
}

impl Reader {
    /// The name of a thing and its pattern: `W.W1` makes `W1` like `W`, and `F.` one without a name.
    fn resolve(&mut self, name: &str) -> Result<String, String> {
        let (pattern, own) = match name.split_once(&*self.mark) {
            Some((p, own)) => (p, Some(own)),
            None => (name, None),
        };
        let own = match own {
            Some("") => {
                let n = self.count.entry(pattern.to_owned()).or_insert(0);
                loop {
                    *n += 1;
                    let name = format!("{pattern}_{n}");
                    if !self.made.contains_key(&name) && !self.laid.contains_key(&name) && !self.connectors.contains_key(&name) && !self.cables.contains_key(&name) {
                        break name;
                    }
                }
            }
            Some(own) => own.to_owned(),
            None => pattern.to_owned(),
        };
        if self.made.contains_key(&own) || self.laid.contains_key(&own) {
            return Ok(own);
        }
        if let Some(c) = self.connectors.get(pattern) {
            self.made.insert(own.clone(), c.clone());
        } else if let Some(w) = self.cables.get(pattern) {
            self.laid.insert(own.clone(), w.clone());
        } else {
            return Err(format!("there is no connector or cable {pattern}"));
        }
        Ok(own)
    }

    fn pin(&self, name: &str, wanted: &str) -> Result<String, String> {
        let pins = &self.made[name].about.pins;
        if pins.iter().any(|p| p.0 == wanted) {
            return Ok(wanted.to_owned());
        }
        let mut called = pins.iter().filter(|p| p.1 == wanted);
        match (called.next(), called.next()) {
            (Some(p), None) => Ok(p.0.clone()),
            (Some(_), Some(_)) => Err(format!("{name} has several pins called {wanted}")),
            _ => Err(format!("{name} has no pin {wanted}")),
        }
    }

    fn strand(&self, name: &str, wanted: &str) -> Result<Strand, String> {
        let cable = &self.laid[name];
        if wanted.eq_ignore_ascii_case("s") && !cable.labels.iter().any(|l| l == wanted) {
            return if cable.has_shield { Ok(Strand::Braid) } else { Err(format!("{name} has no shield")) };
        }
        if let Some(i) = wanted.parse::<usize>().ok().filter(|i| (1..=cable.colors.len()).contains(i)) {
            return Ok(Strand::Wire(i));
        }
        let color = Color::parse(wanted);
        let by_label = (0..cable.colors.len()).filter(|i| cable.labels.get(*i).is_some_and(|l| l == wanted));
        let by_color = (0..cable.colors.len()).filter(|i| color == Some(cable.colors[*i]));
        let all: Vec<usize> = by_label.chain(by_color).collect();
        match all[..] {
            [i] => Ok(Strand::Wire(i + 1)),
            [] => Err(format!("{name} has no wire {wanted}")),
            _ => Err(format!("{name} has several wires {wanted}")),
        }
    }

    /// What stands at one place of a row.
    fn items(v: &Value) -> Vec<Item> {
        match v {
            Value::Mapping(m) => m.iter().filter_map(|(k, v)| Some(Item { name: text(k)?, at: Some(spread(&texts(Some(v)))) })).collect(),
            Value::Sequence(all) => all.iter().flat_map(Reader::items).collect(),
            v => text(v).map(|name| Item { name, at: None }).into_iter().collect(),
        }
    }
}

/// Reads all harnesses of a file. What the format has and a harness here has not is told in their doubts.
pub fn read(file: &str, name: &str) -> Result<Vec<Harness>, String> {
    let all: Value = serde_yaml_ng::from_str(&named_merges(file)).map_err(|e| format!("it can't be read as YAML: {e}"))?;
    let all = merged(&all);
    let options = all.get("options").map(merged).unwrap_or_default();
    let mut doubts = Vec::new();
    let mut cables = BTreeMap::new();
    for (n, m) in section(&all, "cables") {
        let w = wires(&n, &m, &mut doubts)?;
        cables.insert(n, w);
    }
    let mut r = Reader {
        mark: options.get("template_separator").and_then(text).filter(|m| !m.is_empty()).unwrap_or(".".to_owned()),
        connectors: section(&all, "connectors").into_iter().map(|(n, m)| (n, connector(&m))).collect(),
        cables,
        made: BTreeMap::new(),
        laid: BTreeMap::new(),
        count: BTreeMap::new(),
    };
    let Some(Value::Sequence(sets)) = all.get("connections") else { return Err("it has no connections, so it is not a file of WireViz".to_owned()) };
    // Which two tips each strand has.
    let mut tips: BTreeMap<(String, usize), [Option<(End, String)>; 2]> = BTreeMap::new();
    let mut order: Vec<(String, usize)> = Vec::new();
    let mut braids: BTreeMap<String, Vec<(End, String)>> = BTreeMap::new();
    for (i, set) in sets.iter().enumerate() {
        let at = |e: String| format!("connection {}: {e}", i + 1);
        let Value::Sequence(row) = set else { return Err(at("it is not a list".to_owned())) };
        let items: Vec<Vec<Item>> = row.iter().map(Reader::items).collect();
        // As many as the thing with the most of them.
        let many = items.iter().map(|all| all.iter().map(|i| i.at.as_ref().map_or(1, Vec::len)).sum::<usize>()).max().unwrap_or(0);
        let mut links: Vec<Link> = Vec::new();
        for all in items {
            if all.iter().all(|i| is_arrow(&i.name)) {
                links.push(Link::Arrow);
                continue;
            }
            // `F.` alone stands for one of its own for each wire.
            let is_alone = all.len() == 1 && all[0].at.is_none();
            let mut plugs = Vec::new();
            let mut strands = Vec::new();
            for item in all {
                let times = if is_alone && item.name.ends_with(&*r.mark) { many } else { 1 };
                for _ in 0..times {
                    let own = r.resolve(&item.name).map_err(at)?;
                    if r.made.contains_key(&own) {
                        let pins = item.at.clone().unwrap_or_else(|| vec![r.made[&own].about.pins[0].0.clone()]);
                        for p in pins {
                            plugs.push((End::new("", own.clone()), r.pin(&own, &p).map_err(at)?));
                        }
                    } else {
                        for w in item.at.clone().unwrap_or_else(|| (1..=r.laid[&own].colors.len()).map(|i| i.to_string()).collect()) {
                            strands.push((own.clone(), r.strand(&own, &w).map_err(at)?));
                        }
                    }
                }
            }
            links.push(if strands.is_empty() { Link::Plug(plugs) } else { Link::Cable(strands) });
        }
        for (k, link) in links.iter().enumerate() {
            match link {
                Link::Arrow => {
                    let names = [k.checked_sub(1), Some(k + 1)].map(|i| match i.and_then(|i| links.get(i)) {
                        Some(Link::Plug(p)) => {
                            let mut all: Vec<String> = p.iter().map(|p| p.0.to_string()).collect();
                            all.dedup();
                            all.join(", ")
                        }
                        _ => String::new(),
                    });
                    doubts.push(format!("{} goes into {}: that is no wire, so it is not in the lists.", names[0], names[1]));
                }
                Link::Plug(_) => {}
                Link::Cable(strands) => {
                    for (side, near) in [(0, k.checked_sub(1)), (1, Some(k + 1))] {
                        let Some(Link::Plug(pins)) = near.and_then(|n| links.get(n)) else { continue };
                        if pins.len() != strands.len() {
                            return Err(at(format!("{} pins stand beside {} wires", pins.len(), strands.len())));
                        }
                        for ((cable, strand), pin) in strands.iter().zip(pins) {
                            match strand {
                                Strand::Braid => braids.entry(cable.clone()).or_default().push(pin.clone()),
                                Strand::Wire(w) => {
                                    let key = (cable.clone(), *w);
                                    if !order.contains(&key) {
                                        order.push(key.clone());
                                    }
                                    let both = tips.entry(key).or_default();
                                    // Said from the other side in another row.
                                    let side = if both[side].is_some() && both[1 - side].is_none() && both[side].as_ref() != Some(pin) { 1 - side } else { side };
                                    if both[side].as_ref().is_some_and(|b| b != pin) {
                                        return Err(at(format!("wire {w} of {cable} has more than two ends")));
                                    }
                                    both[side] = Some(pin.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // A single thing where wires meet, or that says so itself, is a splice.
    let mut meets: BTreeMap<&End, usize> = BTreeMap::new();
    tips.values().flatten().flatten().for_each(|t| *meets.entry(&t.0).or_insert(0) += 1);
    let is_splice: BTreeSet<&str> = r.made.iter().filter(|(n, c)| c.is_splice || c.is_simple && meets.get(&End::new("", n.as_str())).is_some_and(|m| *m > 1)).map(|m| m.0.as_str()).collect();
    let tip = |(end, pin): &(End, String)| if is_splice.contains(&*end.plug) { Tip::Splice(end.plug.clone()) } else { Tip::Pin(crate::table::plug(&end.plug), pin.clone()) };
    let net = |(end, pin): &(End, String)| r.made[&end.plug].about.pins.iter().find(|p| p.0 == *pin).map(|p| p.1.clone()).filter(|_| !is_splice.contains(&*end.plug)).unwrap_or_default();
    let mut out = Loose { name: name.to_owned(), ..Loose::default() };
    let number = |key: &(String, usize)| order.iter().position(|o| o == key).map(|i| i + 1);
    for key in &order {
        let (cable, w) = key;
        let about = &r.laid[cable];
        let [Some(a), Some(b)] = &tips[key] else {
            doubts.push(format!("Wire {w} of {cable} ends open, so it is not in the lists."));
            continue;
        };
        let twisted = about.twists.iter().find_map(|[a, b]| if a == w { Some(*b) } else if b == w { Some(*a) } else { None });
        out.wires.push(LooseWire {
            tips: [tip(a), tip(b)],
            nets: [net(a), net(b)],
            color: about.colors[w - 1],
            wire_mm2: about.mm2,
            length_mm: about.length_mm,
            cut_mm: None,
            number: number(key),
            twisted: twisted.and_then(|t| number(&(cable.clone(), t))),
            inside: (!about.is_bundle).then(|| cable.clone()),
        });
    }
    for (cable, about) in r.laid.iter().filter(|(_, a)| a.has_shield) {
        let tips = braids.get(cable).into_iter().flatten().map(tip).collect();
        out.shields.push(LooseShield { inside: cable.clone(), tips, length_mm: about.length_mm });
    }
    out.plugs = r.made.iter().filter(|(n, _)| !is_splice.contains(n.as_str())).map(|(n, c)| (crate::table::plug(n), c.about.clone())).collect();
    out.doubts = doubts;
    if out.wires.is_empty() {
        return Err("it has no wire that goes from one place to another".to_owned());
    }
    Ok(out.harnesses())
}

/// A text that YAML takes for nothing else.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

fn list(all: impl Iterator<Item = String>) -> String {
    format!("[{}]", all.collect::<Vec<_>>().join(", "))
}

/// Writes harnesses as one file. Wires that go the same way and are alike stand together as a bundle.
pub fn write(all: &[Harness]) -> String {
    let mut out = "# Made with Falkonda. WireViz draws it: https://github.com/wireviz/WireViz\n".to_owned();
    // Names of plugs have a dot in them, which means something else there.
    out += "options:\n  template_separator: \"|\"\nconnectors:\n";
    let splice = |h: &Harness, i: usize| if all.len() > 1 { format!("{} {}", h.name, h.splices[i].name) } else { h.splices[i].name.clone() };
    let mut seen: Vec<&End> = Vec::new();
    for h in all {
        for p in &h.plugs {
            if seen.contains(&&p.end) {
                continue;
            }
            seen.push(&p.end);
            _ = writeln!(out, "  {}:", quoted(&p.end.to_string()));
            if !p.kind.is_empty() {
                _ = writeln!(out, "    type: {}", quoted(&p.kind));
            }
            let pins = || p.face.holes.iter().map(|o| &o.0);
            _ = writeln!(out, "    pins: {}", list(pins().map(|p| if p.parse::<u32>().is_ok_and(|n| n.to_string() == *p) { p.clone() } else { quoted(p) })));
            let at = h.at(&p.end);
            let label = |pin: &String| at.iter().find(|a| a.0 == pin).map(|a| a.1.nets[a.2].clone()).unwrap_or_default();
            if pins().any(|p| !label(p).is_empty()) {
                _ = writeln!(out, "    pinlabels: {}", list(pins().map(|p| quoted(&label(p)))));
            }
            let [housing, contact] = p.order.clone().unwrap_or_default();
            if !housing.is_empty() {
                _ = writeln!(out, "    mpn: {}", quoted(&housing));
            }
            let more = [("Crimp contact", &contact, "populated"), ("Seal for a wire", &p.seal, "populated"), ("Seal for an empty place", &p.blank, "unpopulated")];
            if more.iter().any(|m| !m.1.is_empty()) {
                out += "    additional_components:\n";
            }
            for (what, number, times) in more.into_iter().filter(|m| !m.1.is_empty()) {
                _ = writeln!(out, "      - type: {}\n        mpn: {}\n        qty_multiplier: {times}", quoted(what), quoted(number));
            }
        }
        for i in 0..h.splices.len() {
            _ = writeln!(out, "  {}:\n    type: Splice\n    style: simple", quoted(&splice(h, i)));
        }
    }
    out += "cables:\n";
    let mut sets = "connections:\n".to_owned();
    for h in all {
        // Those in one cable, and then those beside each other that are alike.
        let mut groups: Vec<(String, Vec<usize>, Option<&crate::cables::Jacket>)> = h.jackets.iter().map(|j| (j.name.clone(), (0..h.runs.len()).filter(|r| j.runs.contains(&h.runs[*r].number)).collect(), Some(j))).collect();
        // Splices that are beside each other are one place.
        let node = |f: &Foot| match f {
            Foot::Pin(e, _) => Node::Plug(e.clone()),
            Foot::Splice(s) => h.splices[*s].at.clone(),
        };
        let mut count = 0;
        for (i, r) in h.runs.iter().enumerate().filter(|(_, r)| !h.jackets.iter().any(|j| j.runs.contains(&r.number))) {
            let is_like = |o: &crate::cables::Run| o.feet.iter().map(node).eq(r.feet.iter().map(node)) && o.wire_mm2 == r.wire_mm2 && o.length_mm == r.length_mm;
            match groups.iter_mut().find(|g| g.2.is_none() && is_like(&h.runs[g.1[0]])) {
                Some(g) => g.1.push(i),
                None => {
                    count += 1;
                    groups.push((format!("{} bundle {count}", h.name), vec![i], None));
                }
            }
        }
        for (name, own, jacket) in &groups {
            let name = quoted(&if all.len() > 1 && jacket.is_some() { format!("{} {name}", h.name) } else { name.clone() });
            let runs: Vec<&crate::cables::Run> = own.iter().map(|i| &h.runs[*i]).collect();
            _ = writeln!(out, "  {name}:");
            if jacket.is_none() {
                out += "    category: bundle\n";
            }
            if let Some(w) = runs.iter().filter_map(|r| r.wire_mm2).reduce(f64::max) {
                _ = writeln!(out, "    gauge: {w} mm2");
            }
            _ = writeln!(out, "    length: {}", (runs.iter().map(|r| r.length_mm).fold(0.0, f64::max) * 10.0).round() / 10_000.0);
            if runs.iter().all(|r| r.color != Color::ANY) {
                _ = writeln!(out, "    colors: {}", list(runs.iter().map(|r| r.color.code())));
            } else {
                _ = writeln!(out, "    wirecount: {}", runs.len());
            }
            let pairs = runs.iter().enumerate().filter_map(|(i, r)| {
                let j = runs.iter().position(|o| Some(o.number) == r.twisted).filter(|j| *j > i)?;
                Some(format!("{}+{}", i + 1, j + 1))
            });
            let pairs: Vec<String> = pairs.collect();
            if !pairs.is_empty() {
                _ = writeln!(out, "    notes: {}", quoted(&format!("twisted: {}", pairs.join(", "))));
            }
            if jacket.is_some_and(|j| j.shield.is_some()) {
                out += "    shield: true\n";
            }
            for (i, r) in runs.iter().enumerate() {
                let place = |f: &Foot| match f {
                    Foot::Pin(e, pin) => format!("{}: {}", quoted(&e.to_string()), quoted(pin)),
                    Foot::Splice(s) => format!("{}: 1", quoted(&splice(h, *s))),
                };
                _ = writeln!(sets, "  -\n    - {}\n    - {name}: {}\n    - {}", place(&r.feet[0]), i + 1, place(&r.feet[1]));
            }
            for f in jacket.iter().flat_map(|j| j.shield.iter().flatten()) {
                if let Foot::Pin(e, pin) = f {
                    _ = writeln!(sets, "  -\n    - {}: {}\n    - {name}: s", quoted(&e.to_string()), quoted(pin));
                }
            }
        }
    }
    out + &sets
}
