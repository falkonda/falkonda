//! The words of `ecad product` about cables: that branch, that run in one bundle, their colours, and their drawings.

use crate::Outcome;
use crate::product::{end, joined, line};
use ecad_product::cables::{Foot, Harness, harnesses};
use ecad_product::{By, Cable, Color, End, Member, Node, Product, Shield, Warmth, Way, Whole, branch, family, judge, plan, wires, workshop};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

type Boards = Vec<Option<Arc<Member>>>;

/// The one link at a plug. Where a cable branches, the plugs at the other ends tell them apart.
pub fn link(product: &Product, plug: &str) -> Result<usize, String> {
    let end = end(plug)?;
    let all: Vec<usize> = (0..product.links.len()).filter(|l| product.links[*l].has(&end)).collect();
    match all[..] {
        [] => Err(format!("{plug} is not joined to anything")),
        [one] => Ok(one),
        _ => {
            let others: Vec<String> = all.iter().flat_map(|l| &product.links[*l].ends).filter(|e| **e != end).map(End::to_string).collect();
            Err(format!("{plug} has a cable that branches. Name one of the other ends: {}", others.join(", ")))
        }
    }
}

/// A bundle by its name, or by a plug that it goes to.
fn bundle(product: &Product, text: &str) -> Result<usize, String> {
    let plug = End::parse(text);
    let is_it = |b: &ecad_product::Bundle| b.name.eq_ignore_ascii_case(text) || plug.as_ref().is_some_and(|p| b.has_plug(p));
    product.bundles.iter().position(is_it).ok_or_else(|| {
        let names: Vec<&str> = product.bundles.iter().map(|b| &*b.name).collect();
        if names.is_empty() { "there is no bundle yet: ecad product FILE bundle PLUG PLUG".to_owned() } else { format!("there is no bundle {text}, but {}", names.join(", ")) }
    })
}

fn length(text: &str) -> Result<f64, String> {
    text.parse().ok().filter(|v: &f64| *v >= ecad_product::SHORTEST && v.is_finite()).ok_or(format!("{text} is no length in mm, of at least {} mm", ecad_product::SHORTEST))
}

/// `Main.J3:A=150,A:Eye.J1=50`.
fn ways(text: &str) -> Result<Vec<Way>, String> {
    let one = |t: &str| {
        let (nodes, mm) = t.split_once('=')?;
        let (a, b) = nodes.split_once(':')?;
        Some(Way::new(Node::parse(a)?, Node::parse(b)?, length(mm.trim()).ok()?))
    };
    text.split(',').map(|t| one(t).ok_or(format!("{t} is no way such as Main.J3:A=150"))).collect()
}

pub fn change(product: &mut Product, boards: Boards, what: &str, words: &[&str]) -> Result<(), String> {
    match (what, words) {
        ("branch", [a, b, options @ ..]) => {
            let ends = [end(a)?, end(b)?];
            if ends[0] == ends[1] {
                return Err("a plug can't go into itself".to_owned());
            }
            let near = product.links.iter().filter(|l| ends.iter().any(|e| l.has(e))).find_map(|l| Some(l.cable()?.length_mm));
            let mut mm = near.unwrap_or(ecad_product::USUAL_LENGTH);
            let mut chosen = None;
            let mut options = options.iter();
            while let Some(o) = options.next() {
                let mut next = || options.next().copied().ok_or(format!("{o} needs a value"));
                match *o {
                    "--cable" => mm = length(next()?)?,
                    "--pins" => chosen = Some(crate::product::pairs(next()?)?),
                    _ => return Err(format!("unknown option {o}")),
                }
            }
            let at = branch(product, &boards, ends, mm, chosen).map_err(|e| if e.starts_with("nothing") { format!("{e}. Say which pins: --pins 1=1,2=2") } else { e })?;
            joined(&product.links[at..=at]);
            let whole = Whole::new(product, boards);
            judge(&whole).iter().filter(|f| f.link == Some(at)).for_each(|f| println!("{}", line(f)));
            bundles(&whole);
        }
        ("bundle", words) if !words.is_empty() => {
            let (mut plugs, mut name, mut bare, mut wanted) = (Vec::new(), None, None, None);
            let mut words = words.iter();
            while let Some(w) = words.next() {
                match *w {
                    "--name" => name = Some(*words.next().ok_or("--name needs a name")?),
                    "--ways" => wanted = Some(ways(words.next().ok_or("--ways needs ways such as Main.J3:A=150")?)?),
                    "--bare" => bare = Some(true),
                    "--sleeve" => bare = Some(false),
                    o if o.starts_with("--") => return Err(format!("unknown option {o}")),
                    plug => plugs.push(plug),
                }
            }
            let mut links = Vec::new();
            for p in &plugs {
                match End::parse(p) {
                    Some(end) => {
                        let own = (0..product.links.len()).filter(|l| product.links[*l].has(&end));
                        let before = links.len();
                        links.extend(own);
                        if links.len() == before {
                            return Err(format!("{p} is not joined to anything"));
                        }
                    }
                    None => links.extend(product.cables_of(bundle(product, p)?)),
                }
            }
            links.sort_unstable();
            links.dedup();
            let at = product.tie(&links)?;
            let at = bundle(product, &at)?;
            if let Some(ways) = wanted {
                product.set_ways(at, ways)?;
            }
            if let Some(name) = name {
                if product.bundles.iter().enumerate().any(|(i, b)| i != at && b.name.eq_ignore_ascii_case(name)) || name.trim().is_empty() || name.contains('.') {
                    return Err(format!("{name} can't be the name of this bundle"));
                }
                name.trim().clone_into(&mut product.bundles[at].name);
            }
            if let Some(bare) = bare {
                product.bundles[at].is_bare = bare;
            }
            bundles(&Whole::new(product, boards));
        }
        ("unbundle", [name]) => {
            let is_whole = product.bundles.iter().any(|b| b.name.eq_ignore_ascii_case(name));
            if is_whole {
                let at = bundle(product, name)?;
                product.untie(at);
            } else {
                let link = link(product, name)?;
                product.take_out(link)?;
            }
            bundles(&Whole::new(product, boards));
        }
        ("way", [a, b, mm]) => {
            let nodes = [a, b].map(|n| Node::parse(n));
            let [Some(x), Some(y)] = nodes else { return Err("a way goes from a plug or a branch to another one: way Main.J3 A 150".to_owned()) };
            let mm = length(mm)?;
            let mut found = product.bundles.iter().enumerate().flat_map(|(i, b)| b.ways.iter().enumerate().map(move |(k, w)| (i, k, w)));
            let mut hits = found.by_ref().filter(|(_, _, w)| w.has(&x) && w.has(&y) && x != y).map(|(i, k, _)| (i, k));
            let (Some((i, k)), more) = (hits.next(), hits.next()) else { return Err(format!("no bundle has a way from {a} to {b}")) };
            if more.is_some() {
                return Err(format!("several bundles have a way from {a} to {b}. Write them with bundle NAME --ways"));
            }
            product.set_way(i, k, mm);
            bundles(&Whole::new(product, boards));
        }
        ("length", [plug, mm]) => {
            let link = link(product, plug)?;
            product.set_length(link, length(mm)?)?;
            println!("{}  {} mm", product.links[link].title(), product.links[link].cable().map_or(0.0, |c| c.length_mm));
        }
        ("colour" | "color", [plug, pin, color]) => {
            let end = end(plug)?;
            let chosen = match *color {
                "auto" => None,
                c => Some(Color::parse(c).ok_or_else(|| {
                    let all: Vec<String> = Color::all().map(|c| format!("{c} {}", c.name())).collect();
                    format!("{c} is no colour of a wire. There are {}, and two together such as WHBK for white with a black stripe", all.join(", "))
                })?),
            };
            let whole = Whole::new(product, boards);
            let mut done = Vec::new();
            for (l, seen) in product.links.iter().zip(&whole.links).enumerate().filter(|(_, (l, _))| l.has(&end) && l.cable().is_some()).map(|(i, (_, s))| (i, s)) {
                let k = usize::from(product.links[l].ends[1] == end);
                done.extend(seen.wires.iter().filter(|w| w.numbers[k] == *pin).map(|w| (l, w.numbers[0].clone())));
            }
            if done.is_empty() {
                return Err(format!("no cable has a wire at pin {pin} of {plug}"));
            }
            for (l, first) in done {
                match chosen {
                    Some(c) => _ = product.links[l].colors.insert(first, c),
                    None => _ = product.links[l].colors.remove(&first),
                }
            }
        }
        ("wire", [plug, mm2]) => {
            let at = link(product, plug)?;
            let chosen = match *mm2 {
                "auto" => None,
                w => Some(w.parse().ok().filter(|w: &f64| *w > 0.0 && *w <= 100.0).ok_or(format!("{w} is no copper of a wire in mm²"))?),
            };
            cable_of(product, at)?.wire_mm2 = chosen;
            about(&Whole::new(product, boards), at);
        }
        ("warmth", [around, most]) => {
            let number = |t: &str| t.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("{t} is no number of °C"));
            let asked = Warmth { around: number(around)?, most: number(most)? };
            product.warmth = asked.tidy();
            if product.warmth != asked {
                return Err(format!("the copper has to be at least a little warmer than the air, and both between −40 and 200 °C: {} and {} would do", product.warmth.around, product.warmth.most));
            }
            let whole = Whole::new(product, boards);
            (0..product.links.len()).filter(|l| product.links[*l].cable().is_some()).for_each(|l| about(&whole, l));
        }
        ("shield", [plug, to]) => {
            let at = link(product, plug)?;
            let is_second = product.links[at].ends[1] == end(plug)?;
            let shield = match (*to, is_second) {
                ("none", _) => Shield::None,
                ("both", _) => Shield::Both,
                ("here", false) | ("there", true) => Shield::First,
                ("here", true) | ("there", false) => Shield::Second,
                _ => return Err(format!("a shield goes to the ground here, there, or at both ends, not {to}")),
            };
            cable_of(product, at)?.shield = shield;
            let whole = Whole::new(product, boards);
            judge(&whole).iter().filter(|f| f.link == Some(at)).for_each(|f| println!("{}", line(f)));
        }
        ("twist", [plug, pairs]) => {
            let at = link(product, plug)?;
            let k = usize::from(product.links[at].ends[1] == end(plug)?);
            let twists = match *pairs {
                "auto" => None,
                "none" => Some(Vec::new()),
                text => {
                    let whole = Whole::new(product, boards);
                    let first = |pin: &str| {
                        let wire = whole.links[at].wires.iter().find(|w| w.numbers[k] == pin.trim());
                        wire.map(|w| w.numbers[0].clone()).ok_or(format!("the cable has no wire at pin {pin} of {plug}"))
                    };
                    let mut all: Vec<[String; 2]> = Vec::new();
                    for p in text.split(',') {
                        let (a, b) = p.split_once('+').ok_or(format!("{p} is no pair such as 1+2"))?;
                        let pair = [first(a)?, first(b)?];
                        if pair[0] == pair[1] || all.iter().flatten().any(|p| pair.contains(p)) {
                            return Err(format!("{p}: a wire is twisted with one other wire"));
                        }
                        all.push(pair);
                    }
                    Some(all)
                }
            };
            cable_of(product, at)?;
            product.links[at].twists = twists;
        }
        ("plug", [plug, options @ ..]) => {
            let end = end(plug)?;
            if !product.links.iter().any(|l| l.has(&end) && l.cable().is_some()) {
                return Err(format!("no cable goes to {plug}"));
            }
            let own = product.plugs.entry(end.clone()).or_default();
            for pair in options.chunks(2) {
                let [option, value] = pair else { return Err(format!("{} needs an order number, or none", pair[0])) };
                let to = match *option {
                    "--housing" => &mut own.housing,
                    "--contact" => &mut own.contact,
                    "--seal" => &mut own.seal,
                    "--blank" => &mut own.blank,
                    _ => return Err(format!("unknown option {option}")),
                };
                *to = if *value == "none" { String::new() } else { value.trim().to_owned() };
            }
            product.plugs.retain(|_, m| !m.is_empty());
            let whole = Whole::new(product, boards);
            if let Some(p) = harnesses(&whole).iter().find_map(|h| h.plug(&end)) {
                let [housing, contact] = p.order.clone().unwrap_or_default();
                let all = [("housing", &housing), ("contact", &contact), ("seal", &p.seal), ("blank", &p.blank)];
                println!("{end}  {}", all.iter().filter(|t| !t.1.is_empty()).map(|(k, t)| format!("{k} {t}")).collect::<Vec<_>>().join(", "));
            }
        }
        ("take", [file]) => {
            let made = workshop::open(Path::new(file))?;
            let (at, doubts) = product.take(&boards, &made)?;
            at.iter().for_each(|i| joined(std::slice::from_ref(&product.links[*i])));
            let whole = Whole::new(product, boards);
            bundles(&whole);
            doubts.iter().for_each(|d| println!("look: {d}"));
            judge(&whole).iter().filter(|f| f.link.is_some_and(|l| at.contains(&l))).for_each(|f| println!("{}", line(f)));
        }
        _ => return Err(format!("ecad product can't do: {what} {}. See ecad help", words.join(" "))),
    }
    Ok(())
}

fn cable_of(product: &mut Product, link: usize) -> Result<&mut Cable, String> {
    let title = product.links[link].title();
    match &mut product.links[link].by {
        By::Cable(c) => Ok(c),
        By::Plugged => Err(format!("{title} is no cable")),
    }
}

/// The size of the wires of a cable, and why.
fn about(whole: &Whole, link: usize) {
    let title = whole.product.links[link].title();
    let Some(used) = wires::used(whole, link) else { return };
    let long = whole.product.links[link].cable().map_or(0.0, |c| c.length_mm);
    let size = used.wire.map(family::wire_name).unwrap_or_default();
    let why = used.why(long, used.each());
    println!("{title}  wires of {size}{}", if why.is_empty() { String::new() } else { format!(": {why}") });
}

/// What there is of bundles, with their ways.
pub fn bundles(whole: &Whole) {
    for h in harnesses(whole).iter().filter(|h| h.is_bundle()) {
        println!("bundle {}", h.name);
        for (i, w) in h.tree.ways.iter().enumerate() {
            let [long, about] = plan::at_way(h, i);
            println!("  {:<28} {long:>9}  {about}", w.title());
        }
    }
}

/// The wires of a cable as they are cut.
pub fn wires(h: &Harness) {
    for r in &h.runs {
        let foot = |f: &Foot| h.foot(f);
        let net = r.nets.iter().find(|n| !n.is_empty()).map_or("", |n| n);
        let twisted = r.twisted.map(|t| format!(", twisted with {t}")).unwrap_or_default();
        println!("wire {:<3} {:<5} {:<20} {:<20} {:>7} mm  {net}{twisted}", r.number, r.color.code(), foot(&r.feet[0]), foot(&r.feet[1]), r.length_mm);
    }
}

/// Draws all cables, or those at some plugs, as one PDF or as a picture for each sheet.
pub fn drawing(whole: &Whole, out: &Path, which: &[&str]) -> Outcome {
    draw(&whole.product.name, &harnesses(whole), out, which)
}

/// The same for cables that are in no product.
pub fn draw(name: &str, all: &[Harness], out: &Path, which: &[&str]) -> Outcome {
    let mut wanted: Vec<&Harness> = Vec::new();
    for w in which {
        let plug = ecad_product::table::plug(w);
        let is_it = |h: &&Harness| h.name.eq_ignore_ascii_case(w) || h.plug(&plug).is_some();
        let Some(found) = all.iter().find(is_it) else { return Err(format!("there is no cable at {w}").into()) };
        if !wanted.iter().any(|h| h.name == found.name) {
            wanted.push(found);
        }
    }
    if which.is_empty() {
        wanted.extend(all);
    }
    if wanted.is_empty() {
        return Err("no cable joins these boards".into());
    }
    let sheets: Vec<_> = wanted.iter().flat_map(|h| plan::sheets(name, h, &plan::today())).collect();
    let is = |e: &str| out.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if is("pdf") {
        ecad_save::write(out, ecad_drawing::as_pdf(&sheets))?;
        println!("wrote {}: {} cables on {} sheets", out.display(), wanted.len(), sheets.len());
    } else if is("svg") {
        for (i, s) in sheets.iter().enumerate() {
            let stem = out.file_stem().unwrap_or_default().to_string_lossy();
            let file = if sheets.len() == 1 { out.to_owned() } else { out.with_file_name(format!("{stem}-{}.svg", i + 1)) };
            ecad_save::write(&file, s.svg())?;
            println!("wrote {}", file.display());
        }
    } else {
        return Err("the file to write has to end in .pdf or .svg".into());
    }
    Ok(ExitCode::SUCCESS)
}