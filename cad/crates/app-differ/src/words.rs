//! Differences in words that a person would use.
use crate::node::{Leaf, leaves, open, paired, strayed};
use crate::rows::{Rows, SKETCH, pieces, unquote};
use app_doc::steps::{Does, Kind, Step};
use app_doc::sums::{number, plain};
use app_doc::tree::{Node, Save};
use app_doc::{Body, Face, Part, Side};
use app_sketch::ConKind;
use ecad_say::{Said, say};

/// "Height 10 → 12 mm", "X had none", "Seat taken out".
pub(crate) fn turned(what: impl Into<Said>, old: &Said, new: &Said) -> Said {
    let what = what.into();
    match (old.is_empty(), new.is_empty()) { (true, false) => say!("{what} {new}, had none"), (false, true) => say!("{what} {old} taken out"), _ => say!("{what} {old} → {new}") }
}
/// A number or a sum, with the sign before it and the unit behind it.
pub(crate) fn size(v: &str, sign: &str, kind: Kind) -> Said {
    if !plain(v) { return Said::name(v.trim().to_string()); }
    let v = v.trim().parse::<f64>().map_or_else(|_| v.trim().to_string(), number);
    Said::measure(format!("{sign}{v}{}", match kind { Kind::Length => " mm", Kind::Angle => "°", Kind::Percent => " %", Kind::Count | Kind::Plain => "" }))
}
pub(crate) fn cited(s: &str) -> Said { let short: String = s.chars().take(48).collect(); Said::name(format!("“{short}{}”", if s.chars().count() > 48 { "…" } else { "" })) }
/// The same, and nothing where there is nothing.
pub(crate) fn cited_if(s: &str) -> Said { if s.is_empty() { Said::default() } else { cited(s) } }
fn step_name(p: &Part, id: u32) -> Said { p.step(id).map_or_else(|| say!("a step that is gone"), |s| cited(&s.name)) }
/// "side of “Plate”"
pub(crate) fn face_name(p: &Part, f: &Face) -> Said {
    let step = step_name(p, f.step);
    match f.side {
        Side::Start(_) => say!("start of {step}"), Side::End(_) => say!("end of {step}"),
        Side::Wall(_) => say!("side of {step}"), Side::Bore => say!("bore of {step}"),
        Side::Tip => say!("drill point of {step}"), Side::Seat => say!("seat of {step}"),
        Side::SeatFloor => say!("floor of the seat of {step}"), Side::Sink => say!("countersink of {step}"),
        Side::Edge(_) | Side::Corner(_) => say!("rounding of {step}"), Side::Inside(_) => say!("inside of {step}"),
        Side::Cut(_) => say!("cut of {step}"), Side::Beside(_) => say!("edge face of {step}"), Side::Piece(_) => say!("face of {step}"),
    }
}
/// What a body is called, here and in the list of bodies as far as the name is a given one.
pub(crate) fn body_name(p: &Part, b: Body) -> Said { match p.look(b).name { n if n.is_empty() => say!("Body of {}", step_name(p, b.step)), n => Said::name(n) } }

/// A field as it is called in the window.
fn label(k: &str) -> Said {
    match k {
        "on" => say!("Lies on"), "of" | "through" => say!("Sketch"), "to" => say!("Reaches"), "result" => say!("Result"), "thin" => say!("Wall"), "stands" => say!("Side of the wall"), "circle" => say!("Bolt circle"), "vary" => say!("Radius along the edge"), "ends" => say!("Stops at the chosen edges"), "flip" => say!("Other way around"),
        "h" => say!("Depth"), "taper" => say!("Taper"), "other" => say!("Other side"), "r" => say!("Radius"), "d" => say!("Diameter"), "d2" => say!("Second diameter"), "len" => say!("Length"), "wide" => say!("Width"), "deep" => say!("Depth"), "high" => say!("Height"), "dots" => say!("Points"), "how" | "form" => say!("Kind"), "counted" => say!("Given by its turns"), "left" => say!("Left-handed"),
        "v" => say!("Value"), "what" => say!("Steps"), "about" | "a" | "b" | "axis" | "dir" => say!("Direction"), "along" => say!("Path"), "each" => say!("Each direction on its own"), "copy" => say!("Keeps the first"), "keep" => say!("Keeps the tools"), "by" | "with" => say!("Cut by"), "one" => say!("Only one side stays"), "data" => say!("File"), "clear" => say!("Lets through"), "over" => say!("In front of the part"),
        "stuff" => say!("Material"), "asks" => say!("Question"), "holds" => say!("Held faces"), "cases" => say!("Load cases"), "warms" => say!("Warm faces"), "air" => say!("Air in °C"), "wind" => say!("Wind in m/s"), "want" => say!("Safety wanted"), "finely" => say!("Fineness"), "both" => say!("Heat bends it, too"), "dull" => say!("Dark surface"), "way" => say!("Direction"), "push" => say!("Kind of load"), "even" => say!("Pulls all around"), "weight" => say!("Own weight"),
        "infill" => say!("Filling in %"), "inside" => say!("Filling"), "layer" => say!("Layer in mm"), "walls" => say!("Walls"), "support" => say!("Supports"), "brim" => say!("Brim in mm"), "holes" => say!("Holes made wider"), "grow" => say!("Holes wider by"), "lay" => say!("Side that lies down"), "tabs" => say!("Tabs"), "only" => say!("Only these tools"), "leave" => say!("Left for the last pass"), "zero" => say!("Zero point"), "hurry" => say!("Feeds in %"),
        "secs" => say!("Seconds"), "at" => say!("Places"), "elbows" => say!("With elbows"), "mm2" => say!("mm²"), "rubs" => say!("Friction"), "down" => say!("Weight pulls"), "touch" => say!("Parts touch"), "loose" => say!("Loose parts"), "pic" => say!("Picture"), "no" => say!("Number"), "k" => say!("K factor"), "rule" => say!("Sheet metal"), "hide" => say!("Hidden"), "only_body" => say!("Only the body"), "row" => say!("Variant"), "coat" => say!("Surface"), "color" => say!("Colour"), "seen" => say!("Names read"),
        "spots" => say!("Places"), "faces" => say!("Faces"), "open" => say!("Open faces"), "onto" => say!("Faces"), "edges" => say!("Edges"), "bodies" => say!("Bodies"), "lines" => say!("Lines"), "shapes" => say!("Shapes"), "skip" => say!("Places left out"), "stops" => say!("Points"), "tools" => say!("Tools"), "ties" => say!("Edges taken along"), "wires" => say!("Wires"),
        "x" | "y" | "z" => Said::name(k.to_uppercase()), "w" => say!("Width"), "text" => say!("Text"), "name" => say!("Name"), "font" => say!("Typeface"), "angle" => say!("Angle"), "size" => say!("Size"), "scale" => say!("Scale"), "side" => say!("Side"), "turn" => say!("Turn"), "note" => say!("Note"),
        "hold" => say!("Held by"), "bands" => say!("Layers at some heights"), "seam" => say!("Seam"), "iron" => say!("Smooth tops"), "mates" => say!("Bodies on the plate"), "copies" => say!("Copies"), "changes" => say!("Changes"), "swaps" => say!("Printer changes the filament"), "apart" => say!("Apart"),
        "own" => say!("Seams only where they were chosen"), "cuts" => say!("Drawn seams"), "sharp" => say!("Sharp edges are seams"), "thick" => say!("Thickness"), "give" => say!("May stretch"), "lean" => say!("Threads may lean"), "thread" => say!("Thread"), "allow" => say!("Seam allowance"), "hem" => say!("Hem"), "marks" => say!("From mark to mark"), "paper" => say!("Paper"),
        k => Said::known(crate::words_upper(k)),
    }
}
/// A word of a file as it is called in the window.
fn word(w: &str) -> Said {
    match w {
        "yes" => say!("on", as "switch"), "no" => say!("off", as "switch"), "top" => say!("top plane"), "front" => say!("front plane"), "right" => say!("right plane"), "join" => say!("joined"), "cut" => say!("cut away"), "common" => say!("what both share"), "new" => say!("new body"), "surface" => say!("only a surface"), "far" => say!("one side"), "both" => say!("both sides"), "through" => say!("through all"),
        "clear" => say!("screw hole"), "insert" => say!("insert"), "pipe" => say!("pipe thread"), "sunk" => say!("head sunk in"), "cone" => say!("countersunk"), "ground" => say!("ground"), "none" => say!("none"), "x" => Said::same("X"), "y" => Said::same("Y"), "z" => Said::same("Z"), w => Said::known(w.to_string()),
    }
}
fn load<T: Save>(n: &Node) -> Option<T> { T::load(&n.bare()).ok() }

/// What stands somewhere, in a few words.
pub(crate) fn told(n: &Node, p: Option<&Part>) -> Said {
    let (w, l) = open(n);
    let step = |n: Option<&Node>| n.and_then(|n| n.str().ok()?.parse().ok()).map_or_else(Said::default, |id: u32| if id == 0 { say!("none") } else { p.map_or_else(|| say!("number {}", id.to_string()), |p| step_name(p, id)) });
    match (n, w) {
        (Node::Word(w), _) => w.parse::<f64>().map_or_else(|_| word(w), |v| Said::measure(number(v))),
        (Node::Text(t), _) => if t.len() > 200 { say!("another one") } else { cited_if(t) },
        (_, "#one") => l.first().map_or_else(Said::default, |n| told(n, p)),
        (_, "#face") => load::<Face>(n).map_or_else(Said::default, |f| p.map_or_else(|| say!("a face"), |p| face_name(p, &f))),
        (_, "#edge") => say!("an edge"),
        (_, "#body") => load::<Body>(n).map_or_else(Said::default, |b| p.map_or_else(|| say!("a body"), |p| { let n = p.look(b).name; if n.is_empty() { say!("body of {}", step_name(p, b.step)) } else { cited(&n) } })),
        (_, "#kind") => match l { [Node::Word(k), x] => match k.as_str() { "plane" | "step" | "part" | "assembly" => step(Some(x)), "line" => say!("a line of {}", step(open(x).1.first())), "two" => say!("both sides, {} on the other", told(x, p)), "face" | "edge" => told(x, p), "ring" => say!("in a circle"), "grid" => say!("in rows"), k => word(k) }, _ => Said::default() },
        (_, "#row") => Said::join(l.iter().map(|n| told(n, p)), " "),
        (_, "#list" | "#map") => say!("one|{n} of them", n = l.len() / if w == "#map" { 2 } else { 1 }),
        _ => say!("set"),
    }
}
/// "3 edges": so many of what such a list holds.
fn things(key: &str, n: usize) -> Option<Said> {
    Some(match key {
        "spots" => say!("{n} place|{n} places"), "at" => say!("{n} edge or face|{n} edges or faces"), "faces" | "open" | "onto" => say!("{n} face|{n} faces"), "edges" => say!("{n} edge|{n} edges"), "bodies" => say!("{n} body|{n} bodies"),
        "lines" | "dots" => say!("{n} line or point|{n} lines or points"), "shapes" => say!("{n} shape|{n} shapes"), "what" => say!("{n} step|{n} steps"), "skip" => say!("{n} place left out|{n} places left out"), "stops" => say!("{n} point|{n} points"),
        "tools" => say!("{n} tool|{n} tools"), "ties" => say!("{n} edge taken along|{n} edges taken along"), "wires" => say!("{n} wire|{n} wires"), _ => return None,
    })
}

/// One difference of a record. `p` and `q` are the parts before and after, for the names of their steps.
pub(crate) fn said(l: &Leaf, p: Option<&Part>, q: Option<&Part>) -> Said {
    let key = l.path.iter().rev().find(|k| k.parse::<f64>().is_err() && !k.starts_with('(') && !k.contains(' ')).map_or("", |k| &**k);
    // which one of several
    let no = l.path.iter().rev().take_while(|k| *k != key).last().filter(|k| k.parse::<u32>().is_ok());
    // along an edge it is a radius, in a print a switch
    let what = if key == "vary" && matches!(l.old.as_ref().or(l.new.as_ref()), Some(Node::Word(w)) if matches!(w.as_str(), "yes" | "no")) { say!("Thinner where it leans") } else { label(key) };
    if let (Some(a), Some(b)) = (&l.old, &l.new) && open(a).0 == "#list" && open(b).0 == "#list" {
        let (a, b) = (open(a).1, open(b).1);
        let kept = paired(a, b).iter().flatten().count();
        let (gone, came) = (a.len() - kept, b.len() - kept);
        if (gone, came) == (0, 0) { return say!("{what} in another order"); }
        let n = if came > 0 { came } else { gone };
        let (n, more) = (things(key, n).unwrap_or_else(|| say!("{what}: {n}")), gone.to_string());
        return match (came, gone) { (_, 0) => say!("{n} more"), (0, _) => say!("{n} fewer"), _ => say!("{n} more, {more} fewer") };
    }
    let what = match no { Some(no) => say!("{what} {no}"), None => what };
    if let (Some(Node::Word(a)), Some(Node::Word(b))) = (&l.old, &l.new) && matches!((a.as_str(), b.as_str()), ("yes", "no") | ("no", "yes")) { return if key == "flip" { say!("Turned around") } else { say!("{what} {}", word(b)) }; }
    let (a, b) = (l.old.as_ref().map_or_else(Said::default, |n| told(n, p)), l.new.as_ref().map_or_else(Said::default, |n| told(n, q)));
    if a == b { return say!("{what} changed"); }
    turned(what, &a, &b)
}

pub(crate) fn rule_name(k: &ConKind) -> Said {
    match k { ConKind::Len(_) => say!("Length"), ConKind::Dist { along: None, .. } => say!("Distance"), ConKind::Dist { along: Some(app_sketch::Axis::X), .. } => say!("Width"), ConKind::Dist { .. } => say!("Height"), ConKind::Gap(..) | ConKind::Apart(..) => say!("Distance"), ConKind::Dia(_) => say!("Diameter"), ConKind::Rad(_) => say!("Radius"), ConKind::Angle(..) => say!("Angle"), _ => say!("Rule") }
}
fn rule_sign(k: &ConKind) -> (&'static str, Kind) { match k { ConKind::Dia(_) => ("⌀", Kind::Length), ConKind::Rad(_) => ("R", Kind::Length), ConKind::Angle(..) => ("", Kind::Angle), _ => ("", Kind::Length) } }

/// What a sketch looks like once the sizes of another version of it are put into it: what only followed has not been changed by anybody.
pub(crate) fn follows(old: &app_sketch::Sketch, new: &app_sketch::Sketch) -> app_sketch::Sketch {
    let mut s = old.clone();
    let list: Vec<_> = new.constraints().iter().filter(|c| c.kind.is_size() && !c.driven && c.leader.is_none()).filter(|c| old.constraint(c.id).is_some_and(|o| o.kind == c.kind && !o.driven && o.leader.is_none() && (o.value - c.value).abs() > 1e-9)).map(|c| (c.id, c.value)).collect();
    if !list.is_empty() { s.set_all(&list).ok(); }
    s
}
/// The points of a sketch that somebody moved, and the circles that got another radius without a size that says so.
pub(crate) fn moved(old: &app_sketch::Sketch, new: &app_sketch::Sketch) -> (Vec<u32>, Vec<u32>) {
    const OFF: f64 = 2e-3;
    let was = follows(old, new);
    let used = new.used();
    let pts = used.into_iter().filter(|p| matches!((was.point(*p), new.point(*p)), (Some(a), Some(b)) if a.dist(b) > OFF)).map(|p| p.number()).collect();
    let round = new.entities().iter().filter(|e| matches!(e.what, app_sketch::Entity::Circle { .. }) && matches!((was.radius(e.id), new.radius(e.id)), (Some(a), Some(b)) if (a - b).abs() > OFF)).map(|e| e.id.number()).collect();
    (pts, round)
}

fn sketch(a: &app_sketch::Sketch, b: &app_sketch::Sketch, out: &mut Vec<Said>) {
    let text = |c: &app_sketch::Constraint| c.text.clone().unwrap_or_else(|| number(c.value));
    let name = |c: &app_sketch::Constraint| c.name.clone().map_or_else(|| rule_name(&c.kind), Said::name);
    let (mut came, mut gone) = (0, 0);
    for c in b.constraints() {
        let (sign, kind) = rule_sign(&c.kind);
        let Some(o) = a.constraint(c.id).filter(|o| o.kind == c.kind) else {
            if c.kind.is_size() && !c.driven { out.push(say!("Size added: {name} {size}", name = name(c), size = size(&text(c), sign, kind))); } else { came += 1; }
            continue;
        };
        if !c.kind.is_size() { if c.side != o.side { out.push(say!("A rule holds on the other side")); } continue; }
        if o.name != c.name { out.push(turned(say!("Name of a size"), &Said::name(o.name.clone().unwrap_or_default()), &Said::name(c.name.clone().unwrap_or_default()))); }
        if o.driven != c.driven { out.push(if c.driven { say!("{} only measures now", name(c)) } else { say!("{} holds now", name(c)) }); continue; }
        if c.driven { continue; }
        // what a sum gives follows from the numbers in it
        if text(o) != text(c) && !(o.text.is_none() && c.text.is_none() && (o.value - c.value).abs() < 1e-6) && !(c.leader.is_some() && c.leader == o.leader) { out.push(turned(name(c), &size(&text(o), sign, kind), &size(&text(c), sign, kind))); }
        if c.side != o.side { out.push(say!("{} on the other side", name(c))); }
        if c.leader != o.leader { out.push(if c.leader.is_some() { say!("{} goes by another size now", name(c)) } else { say!("{} is a size of its own now", name(c)) }); }
    }
    // how an angle turns stands only in the text
    let (x, y) = (Rows::read(&a.to_text(), &SKETCH), Rows::read(&b.to_text(), &SKETCH));
    for (k, r) in &y.of { if k.0 == 2 && let Some(o) = x.of.get(k) { for w in ["turned", "quiet"] { let has = |l: &str| pieces(l, &SKETCH).iter().any(|p| p.0 == w); if has(r) != has(o) { out.push(if w == "turned" { say!("An angle turns the other way") } else { say!("A rule shows or hides") }); } } } }
    for c in a.constraints() {
        if b.constraint(c.id).is_some_and(|o| o.kind == c.kind) { continue; }
        let (sign, kind) = rule_sign(&c.kind);
        if c.kind.is_size() && !c.driven { out.push(say!("Size taken out: {name} {size}", name = name(c), size = size(&text(c), sign, kind))); } else { gone += 1; }
    }
    if came > 0 { out.push(say!("{n} rule more|{n} rules more", n = came)); }
    if gone > 0 { out.push(say!("{n} rule fewer|{n} rules fewer", n = gone)); }
    let of = |e: &app_sketch::Entity| match e { app_sketch::Entity::Line { .. } | app_sketch::Entity::Axis(_) => 0, app_sketch::Entity::Circle { .. } => 1, app_sketch::Entity::Arc { .. } => 2, app_sketch::Entity::Dot { .. } => 3, _ => 4 };
    let rest = |x: &app_sketch::Sketch, y: &app_sketch::Sketch| { let mut n = [0; 5]; for e in x.entities() { if y.entity(e.id).is_none_or(|o| of(&o) != of(&e.what)) { n[of(&e.what)] += 1; } } n };
    for (i, n) in rest(b, a).into_iter().enumerate().filter(|n| n.1 > 0) { out.push(match i { 0 => say!("{n} line more|{n} lines more"), 1 => say!("{n} circle more|{n} circles more"), 2 => say!("{n} arc more|{n} arcs more"), 3 => say!("{n} point more|{n} points more"), _ => say!("{n} curve more|{n} curves more") }); }
    for (i, n) in rest(a, b).into_iter().enumerate().filter(|n| n.1 > 0) { out.push(match i { 0 => say!("{n} line fewer|{n} lines fewer"), 1 => say!("{n} circle fewer|{n} circles fewer"), 2 => say!("{n} arc fewer|{n} arcs fewer"), 3 => say!("{n} point fewer|{n} points fewer"), _ => say!("{n} curve fewer|{n} curves fewer") }); }
    let (mut other, mut help) = (0, [0; 2]);
    for e in b.entities() { if let Some(o) = a.drawn(e.id) {
        if o.help != e.help { help[usize::from(e.help)] += 1; }
        let plain = |x: &app_sketch::Entity| if let app_sketch::Entity::Circle { c, .. } = x { app_sketch::Entity::Circle { c: *c, r: 1.0 } } else { x.clone() };
        if of(&o.what) == of(&e.what) && plain(&o.what) != plain(&e.what) { other += 1; }
    } }
    if other > 0 { out.push(say!("{n} line goes to other points|{n} lines go to other points", n = other)); }
    if help[1] > 0 { out.push(say!("{n} line only for help now|{n} lines only for help now", n = help[1])); }
    if help[0] > 0 { out.push(say!("{n} line no longer only for help|{n} lines no longer only for help", n = help[0])); }
    if a.fixed() != b.fixed() { out.push(say!("Other points hold still")); }
    let (pts, round) = moved(a, b);
    let before = out.iter().any(|o| !o.english().contains('→'));
    for r in round { let r = app_sketch::EntityId::new(r); if let (Some(x), Some(y)) = (a.radius(r), b.radius(r)) && (x - y).abs() > 1e-9 && !before { out.push(turned(say!("Circle"), &size(&number(2.0 * x), "⌀", Kind::Length), &size(&number(2.0 * y), "⌀", Kind::Length))); } }
    // new rules move what is there, and were said already
    if !pts.is_empty() && !before { out.push(say!("{n} point moved|{n} points moved", n = pts.len())); }
}

/// What differs between two steps that are the same one, and whether only the places of its edges do.
pub(crate) fn steps(a: &Step, b: &Step, p: &Part, q: &Part) -> (Vec<Said>, bool) {
    let mut out = vec![];
    if a.name != b.name { out.push(turned(say!("Name"), &cited(&a.name), &cited(&b.name))); }
    if a.off != b.off { out.push(if b.off { say!("Switched off") } else { say!("Switched on") }); }
    if a.note != b.note { out.push(turned(say!("Note"), &cited_if(&a.note), &cited_if(&b.note))); }
    let mut rest = a.clone();
    (rest.name, rest.off, rest.note, rest.id) = (b.name.clone(), b.off, b.note.clone(), b.id);
    let counted = |s: &Step| s.numbers().iter().fold(std::collections::BTreeMap::new(), |mut m: std::collections::BTreeMap<&str, usize>, n| { *m.entry(n.0.0).or_default() += 1; m });
    let (ca, cb) = (counted(a), counted(b));
    for (k, n) in b.numbers() {
        // where there are more or fewer of them now, nobody knows which is which
        if ca.get(k.0) != cb.get(k.0) { continue; }
        let Some((_, o)) = rest.numbers_mut().into_iter().find(|o| o.0 == k) else { continue };
        if *o == *n { continue; }
        let same = plain(&o.0) && plain(&n.0) && matches!((o.0.trim().parse::<f64>(), n.0.trim().parse::<f64>()), (Ok(x), Ok(y)) if x == y);
        let (what, sign, kind) = b.about(k);
        let what = if cb.get(k.0).is_some_and(|n| *n > 1) && !matches!(b.does, Does::Sketch(_)) { say!("{what} of {no}", no = (k.1 + 1).to_string()) } else { what };
        if !same { out.push(turned(what, &size(&o.0, sign, kind), &size(&n.0, sign, kind))); }
        *o = n.clone();
    }
    if let (Some(x), Some(y)) = (a.sketch(), b.sketch()) {
        sketch(x, y, &mut out);
        let (y, r) = (y.clone(), rest.sketch_mut());
        if let Some(r) = r { *r = y; }
    }
    let (x, y) = (rest.does.whole(), b.does.whole());
    let mut looks = vec![];
    for l in leaves(&x, &y) { if l.path.iter().any(|k| k == "puts") { looks.push(()); } else { let s = said(&l, Some(p), Some(q)); if !out.contains(&s) { out.push(s); } } }
    let only = out.is_empty() && (!looks.is_empty() || strayed(&x, &y));
    (out, only)
}

/// What a line of a joint or a drawing is called: the first text in quotes, if it has one.
pub(crate) fn quoted(line: &str) -> Option<String> { crate::rows::tokens(line).into_iter().find(|t| t.starts_with('"')).map(unquote).filter(|n| !n.is_empty()) }
/// What a field of a record is called, for somebody who does not know the record.
pub(crate) fn field_name(path: &[String]) -> Said {
    let key = path.iter().rev().find(|k| k.parse::<f64>().is_err() && !k.starts_with('(') && !k.contains(' ')).map_or("", |k| &**k);
    label(key)
}
/// What a kind of joint is called, as the files write it.
pub(crate) fn joint(k: &str) -> Said {
    match k {
        "rigid" => say!("rigid joint"), "turning" => say!("turning joint"), "sliding" => say!("sliding joint"), "cylinder" => say!("cylinder joint"), "flat" => say!("flat joint"), "ball" => say!("ball joint"), "screw" => say!("screw joint"), "slot" => say!("slot joint"),
        k => Said::name(k.to_string()),
    }
}
