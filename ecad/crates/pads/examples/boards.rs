//! Compares boards that PADS Layout saved (`.pcb`) with the same ones as text (`.asc`), which lie
//! beside them: `boards [-v WHAT] FILE.pcb…`. Says how many things of each sort are the same.

use ecad_pads::design::*;
use ecad_pads::{binary, text};
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut only = None;
    if args.first().is_some_and(|a| a == "-v") {
        only = Some(args.remove(1));
        args.remove(0);
    }
    for path in args {
        let data = std::fs::read(&path).expect("the file can be read");
        let Some(own) = binary::read(&data) else {
            println!("{path}: {}", binary::trouble(&data).unwrap_or_default().english());
            continue;
        };
        let twin = std::fs::read(path.replace(".pcb", ".asc")).ok().and_then(|t| text::read(&t));
        let Some(twin) = twin else {
            println!("{path}: no twin; {:?}", own.skipped);
            continue;
        };
        println!("{path} {} {:?}", own.version, own.skipped);
        let (own, twin) = (things(&own), things(&twin));
        for (what, theirs) in &twin {
            let empty = BTreeMap::new();
            let ours = own.get(what).unwrap_or(&empty);
            let same: usize = theirs.iter().map(|(k, n)| *n.min(ours.get(k).unwrap_or(&0))).sum();
            let count = |m: &BTreeMap<String, usize>| m.values().sum::<usize>();
            println!("  {what}: {same} the same of {} / {}", count(ours), count(theirs));
            if only.as_ref().is_some_and(|o| o == what) {
                let left = |a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>, mark| {
                    let miss = a.iter().filter(|(k, n)| b.get(*k).unwrap_or(&0) < *n);
                    miss.take(if std::env::var("ALL").is_ok() { 100_000 } else { 12 }).for_each(|(k, n)| println!("    {mark} {k} x{n}"));
                };
                left(ours, theirs, "ours");
                left(theirs, ours, "text");
            }
        }
    }
}

type Things = BTreeMap<&'static str, BTreeMap<String, usize>>;

fn um(v: f64) -> String {
    // Texts in mil are rounded: `COARSE=1` compares those.
    let step = if std::env::var("COARSE").is_ok() { 2000.0 } else { 100.0 };
    format!("{:.1}", (v / step).round() * step / 1000.0 + 0.0)
}

fn at(v: ecad_geom::Vec2) -> String {
    format!("{} {}", um(v.x), um(v.y))
}

fn shape(s: &Shape) -> String {
    match s {
        Shape::Circle { center, radius } => format!("circle {} r{}", at(*center), um(*radius)),
        Shape::Path { corners, closed } => {
            let one = |c: &Corner| match c.arc {
                Some(a) => format!("{} arc {} {:.0}", at(c.at), at(a.center), a.sweep),
                None => at(c.at),
            };
            format!("{closed} {}", corners.iter().map(one).collect::<Vec<_>>().join(", "))
        }
    }
}

fn piece(p: &Piece) -> String {
    let keepout = p.kind == PieceKind::Keepout;
    let width = if keepout { String::new() } else { um(p.width) };
    let limits = if keepout { format!("{:?}", p.limits) } else { String::new() };
    format!("{:?} w{width} s{} l{} {limits} pin {:?} {}", p.kind, p.style, p.layer, p.pin, shape(&p.shape))
}

fn text_of(t: &Text) -> String {
    format!(
        "{:?} at {} a{:.2} l{} {}x{} m{} {:?} {:?} font {:?}{}{}",
        t.text, at(t.at), t.angle, t.layer, um(t.height), um(t.width), t.mirrored, t.across, t.up, t.font,
        if t.bold { " bold" } else { "" }, if t.italic { " italic" } else { "" }
    )
}

fn label(l: &Label) -> String {
    format!("{:?} {} {}", l.show, l.upright, text_of(&l.look))
}

fn stack(s: &Stack) -> String {
    let row = |c: &Copper| format!("{} {} {:?}", c.layer, um(c.size), c.form);
    format!("drill {} {} {:?} {}", um(s.drill), s.plated || s.drill == 0.0, s.slot, s.rows.iter().map(row).collect::<Vec<_>>().join("; "))
}

fn things(d: &Design) -> Things {
    let mut out: Things = BTreeMap::new();
    let mut add = |what: &'static str, line: String| {
        *out.entry(what).or_default().entry(line).or_default() += 1;
    };
    add("settings", format!("copper {}", d.copper));
    add("settings", format!("job {}", d.job));
    add("settings", format!("spokes {} {}", um(d.spokes.0), um(d.spokes.1)));
    add("settings", format!("oversize {} hatch {}", um(d.drill_oversize), um(d.hatch_grid)));
    for t in &d.texts {
        add("texts", text_of(t));
    }
    for i in &d.items {
        add("items", format!("{} {:?} {:?} {} pieces {} texts", i.name, i.kind, i.net, i.pieces.len(), i.texts.len()));
        i.pieces.iter().for_each(|p| add("pieces", format!("{} {}", i.name, piece(p))));
        i.texts.iter().for_each(|t| add("texts", format!("{} {}", i.name, text_of(t))));
    }
    for v in &d.vias {
        add("vias", format!("{} {} {} {}", v.name, v.from, v.to, stack(&v.stack)));
    }
    for c in &d.decals {
        c.pieces.iter().for_each(|p| add("decal pieces", format!("{} {}", c.name, piece(p))));
        c.texts.iter().for_each(|t| add("decal texts", format!("{} {}", c.name, text_of(t))));
        c.labels.iter().for_each(|t| add("decal labels", format!("{} {}", c.name, label(t))));
        c.pins.iter().for_each(|p| add("decal pins", format!("{} {} {}", c.name, p.name, at(p.at))));
        c.stacks.iter().for_each(|(i, s)| add("decal stacks", format!("{} {i} {}", c.name, stack(s))));
        c.values.iter().for_each(|v| add("decal values", format!("{} {v:?}", c.name)));
    }
    for t in d.types.values() {
        let family = &t.family;
        add("types", format!("{} {:?} {family} {:?} {:?}", t.name, t.decals, t.signals, t.names));
        t.gates.iter().for_each(|g| add("gates", format!("{} {g:?}", t.name)));
        t.values.iter().for_each(|v| add("type values", format!("{} {v:?}", t.name)));
    }
    for p in &d.parts {
        let (kind, decal, n) = (&p.kind, &p.decal, p.alternate);
        add("parts", format!("{} {kind} {decal:?} {n} at {} a{:.2} fixed {} back {} cluster {:?}", p.name, at(p.at), p.angle, p.fixed, p.back, p.cluster));
        p.labels.iter().for_each(|l| add("part labels", format!("{} {}", p.name, label(l))));
    }
    for n in &d.nets {
        let mut pins = n.pins.clone();
        pins.sort();
        add("nets", format!("{} {pins:?}", n.name));
        let (mut lines, mut vias) = (BTreeSet::new(), BTreeSet::new());
        for r in &n.routes {
            for p in r {
                if let Some(v) = &p.via {
                    vias.insert(format!("{} {} {v} glued {}", n.name, at(p.at), p.glued));
                }
            }
            let mut i = 0;
            while i + 1 < r.len() {
                let (a, mut b) = (&r[i], &r[i + 1]);
                let mut arc = None;
                if let Some(left) = b.center {
                    arc = Some((b.at, left));
                    i += 1;
                    let Some(next) = r.get(i + 1) else { break };
                    b = next;
                }
                i += 1;
                if a.layer == UNROUTED || a.layer == LAST || a.at == b.at {
                    continue;
                }
                let mut ends = [(at(a.at), a.drops.1), (at(b.at), b.drops.0)];
                if ends[0].0 > ends[1].0 {
                    ends.swap(0, 1);
                    arc = arc.map(|a| (a.0, !a.1));
                }
                let arc = arc.map(|a| format!("arc {} {}", at(a.0), a.1)).unwrap_or_default();
                lines.insert(format!("{} l{} w{} fixed {} {ends:?} {arc}", n.name, a.layer, um(a.width), a.fixed));
            }
        }
        lines.into_iter().for_each(|l| add("tracks", l));
        vias.into_iter().for_each(|l| add("placed vias", l));
    }
    let owner = |p: &Pour| {
        let mut p = p;
        for _ in 0..5 {
            if p.kind == PourKind::Border {
                break;
            }
            let Some(o) = p.owner.as_ref().and_then(|o| d.pours.iter().find(|q| q.name == *o)) else { break };
            p = o;
        }
        format!("{} {:?}", p.name, p.net)
    };
    for p in &d.pours {
        if p.kind == PourKind::Border {
            add("pours", format!("{} {:?} {} {} flags {}", p.name, p.net, um(p.grid), p.priority, p.flags));
        }
        for q in &p.pieces {
            add("pour pieces", format!("{:?} of {} l{} w{} {}", p.kind, owner(p), q.layer, um(q.width), shape(&q.shape)));
        }
    }
    d.tests.iter().for_each(|t| add("tests", format!("{t:?}")));
    d.jumpers.iter().for_each(|t| add("jumpers", format!("{t:?}")));
    d.clusters.iter().for_each(|t| add("clusters", format!("{t:?}")));
    d.classes.iter().for_each(|t| add("classes", format!("{t:?}")));
    d.groups.iter().for_each(|t| add("groups", format!("{t:?}")));
    d.twins.iter().for_each(|t| add("twins", format!("{:?} {:?}", BTreeSet::from([&t.nets.0, &t.nets.1]), t.layers)));
    d.values.iter().for_each(|t| add("values", format!("{t:?}")));
    d.layers.iter().for_each(|t| add("layers", format!("{t:?}")));
    d.films.iter().for_each(|t| add("films", format!("{t:?}")));
    for r in &d.rules {
        let one = |v: &Value| match v {
            Value::Number(n, _) if r.kind == RuleKind::Route => n.to_string(),
            Value::Number(_, nm) => um(*nm),
            Value::Word(w) => w.clone(),
        };
        // Not read from binary files: how to route, and nets to shield with.
        let known = |k: &str| {
            let route = ["VALID_LAYER", "ROUTE_PRIORITY"].contains(&k);
            if r.kind == RuleKind::Route { route } else { k != "SHIELD_NET" }
        };
        let mut values: Vec<String> =
            r.values.iter().filter(|v| known(&v.0)).map(|(k, v)| format!("{k} {}", one(v))).collect();
        values.sort();
        add("rules", format!("{:?} {:?} l{} {:?} {values:?}", r.of, r.against, r.layer, r.kind));
    }
    out
}
