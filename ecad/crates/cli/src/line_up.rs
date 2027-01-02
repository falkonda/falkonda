use crate::around::texts;
use crate::track::{point, save};
use ecad_board::Board;
use ecad_even::{FINE, Move, Thing, Way, bumps, make_way, move_all, offsets, order, place_of, within};
use ecad_geom::{Pt, Rect, format_mm, parse_mm};
use ecad_route::Settings;
use ecad_schematic::Design;
use ecad_sexpr::NodeId;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

/// How long the router may look for each part.
const PATIENCE: Duration = Duration::from_secs(4);
/// The grid of schematics.
const GRID: i32 = 1_270_000;
/// The grid that parts of a board go to if none is named.
const USUAL: i32 = 500_000;

/// `ecad line-up BOARD|SCHEMATIC HOW PART...|all [--grid MM] [--leave-tracks] [--try] [--anyway]`. HOW is left, column,
/// right, top, row, bottom, across, down or grid.
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let is_page = file.ends_with(".kicad_sch");
    let (mut words, mut grid) = (words.to_vec(), None);
    if let Some(i) = words.iter().position(|w| *w == "--grid") {
        let step = words.get(i + 1).and_then(|w| parse_mm(w)).filter(|g| *g > 0);
        grid = Some(step.ok_or("--grid needs a step in mm, such as 0.5")?);
        words.drain(i..i + 2);
    }
    let (options, mut words): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| w.starts_with("--"));
    if let Some(other) = options.iter().find(|o| !["--leave-tracks", "--try", "--anyway"].contains(o)) {
        return Err(format!("unknown option {other}").into());
    }
    let all = Way::ALL.map(Way::word).join(", ");
    let way = words.first().and_then(|w| Way::parse(w)).ok_or(format!("expected how: {all}"))?;
    words.remove(0);
    if words.len() < way.least() {
        return Err(format!("this needs at least {} parts", way.least()).into());
    }
    if grid.is_some() && way != Way::Grid {
        return Err("--grid goes with grid only, as in: ecad line-up BOARD grid R1 --grid 0.5".into());
    }
    // Wires only join on the grid of schematics.
    let step = grid.unwrap_or(if is_page { GRID } else { USUAL });
    if is_page && step % GRID != 0 {
        return Err("wires of a schematic meet on 1.27 mm, so its grid is that or a multiple of it".into());
    }
    let step = if way == Way::Grid || is_page { step } else { FINE };
    let (follow, write) = (!options.contains(&"--leave-tracks"), !options.contains(&"--try"));
    if is_page { on_page(file, way, &words, follow, write, step) } else { on_board(file, way, &words, follow, write, options.contains(&"--anyway"), step) }
}

/// Which way each goes, and in which order.
fn plan(names: &[&str], nodes: &[NodeId], things: &[Thing], way: Way, grid: i32) -> Result<Vec<Move>, String> {
    let by = offsets(things, way, grid).map_err(|e| e.to_string())?;
    let order = order(things, &by);
    if order.is_empty() {
        println!("nothing to do: they are that way already");
    }
    for (name, by) in names.iter().zip(&by).filter(|(_, by)| **by != Pt::default()) {
        println!("{name}: by {}, {} mm", format_mm(by.x), format_mm(by.y));
    }
    Ok(order.into_iter().map(|i| Move { node: nodes[i], by: by[i] }).collect())
}

fn on_board(
    file: &str,
    way: Way,
    names: &[&str],
    follow: bool,
    write: bool,
    anyway: bool,
    step: i32,
) -> crate::Outcome {
    let label = way.label();
    let old = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let free = || old.footprints.iter().filter(|f| !f.locked && !f.reference().is_empty()).map(|f| f.reference());
    let names = if names == ["all"] { free().collect() } else { names.to_vec() };
    let mut found = Vec::new();
    for name in &names {
        let f = old.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name));
        found.push(f.ok_or(format!("there is no part {name} on the board"))?);
    }
    let nodes: Vec<NodeId> = found.iter().map(|f| f.node).collect();
    let things: Vec<Thing> = found.iter().map(|f| place_of(f)).collect();
    let moves = plan(&names, &nodes, &things, way, step)?;
    if moves.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let settings = Settings::default();
    let done = move_all(&old, &moves, label, follow.then_some(&settings), PATIENCE, false)?;
    let open = done.open.iter().map(|(net, at)| format!("no way for a track of {} at {}", old.nets[net.0 as usize], point(*at)));
    let bumps = bumps(&old, &done.board, &nodes).into_iter().map(|(a, b)| format!("{a} would lie on {b}"));
    let trouble: Vec<String> = open.chain(bumps).collect();
    if !trouble.is_empty() && write && !anyway {
        return Err(format!("this can't be done without trouble:\n  {}\n--anyway takes that", trouble.join("\n  ")).into());
    }
    trouble.iter().for_each(|t| println!("{t}"));
    let mut board = done.board;
    ecad_draft::Follow::new(&old).go(&mut board, label)?;
    if write { save(&mut board, file) } else { Ok(ExitCode::SUCCESS) }
}

/// `ecad push-aside BOARD PART... [--leave-tracks] [--try]`: what lies on these parts goes to the nearest free place.
pub fn push(file: &str, words: &[&str]) -> crate::Outcome {
    let (options, names): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| w.starts_with("--"));
    if let Some(other) = options.iter().find(|o| !["--leave-tracks", "--try"].contains(o)) {
        return Err(format!("unknown option {other}").into());
    }
    let old = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let node = |name: &&str| {
        let f = old.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name));
        f.map(|f| f.node).ok_or(format!("there is no part {name} on the board"))
    };
    let nodes: Vec<NodeId> = names.iter().map(node).collect::<Result<_, _>>()?;
    let pushed = make_way(None, &old, &nodes, within(&old));
    for m in &pushed.moves {
        let name = old.footprints.iter().find(|f| f.node == m.node).map_or("", |f| f.reference());
        println!("{name}: by {}, {} mm", format_mm(m.by.x), format_mm(m.by.y));
    }
    pushed.stuck.iter().for_each(|name| println!("{name} is locked or has no free place near it"));
    if pushed.moves.is_empty() {
        println!("nothing to do");
        return Ok(ExitCode::SUCCESS);
    }
    let settings = Settings::default();
    let follow = !options.contains(&"--leave-tracks");
    let done = move_all(&old, &pushed.moves, "Push aside", follow.then_some(&settings), PATIENCE, false)?;
    for (net, at) in &done.open {
        println!("no way for a track of {} at {}", old.nets[net.0 as usize], point(*at));
    }
    let mut board = done.board;
    ecad_draft::Follow::new(&old).go(&mut board, "Push aside")?;
    if options.contains(&"--try") { Ok(ExitCode::SUCCESS) } else { save(&mut board, file) }
}

/// What moves on one page.
#[derive(Default)]
struct Page {
    names: Vec<String>,
    nodes: Vec<NodeId>,
    things: Vec<Thing>,
}

fn on_page(file: &str, way: Way, names: &[&str], follow: bool, write: bool, step: i32) -> crate::Outcome {
    let label = way.label();
    let mut design = Design::load(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let is_all = names == ["all"];
    let found: Vec<&ecad_schematic::Part> = if is_all {
        // A sheet that is used twice has its parts once.
        let mut seen = HashSet::new();
        design.parts.iter().filter(|p| seen.insert((design.sheets[p.sheet].page, design.symbol(p).node))).collect()
    } else {
        let find = |name: &&str| {
            let part = design.parts.iter().find(|p| p.reference.eq_ignore_ascii_case(name));
            part.ok_or(format!("there is no part {name}"))
        };
        names.iter().map(find).collect::<Result<_, _>>()?
    };
    let mut pages: BTreeMap<usize, Page> = BTreeMap::new();
    for part in found {
        let page = design.sheets[part.sheet].page;
        if !is_all && !pages.is_empty() && !pages.contains_key(&page) {
            return Err(format!("{} is on another sheet than {}", part.reference, names[0]).into());
        }
        let to = pages.entry(page).or_default();
        let symbol = design.symbol(part);
        let face = Rect::of(design.pins(part).map(|p| p.at).chain([symbol.at]));
        to.names.push(part.reference.clone());
        to.nodes.push(symbol.node);
        to.things.push(Thing { face, room: face.grown(GRID), sides: [true, false], is_fixed: false, anchor: symbol.at });
    }
    let old = texts(&design);
    let mut is_changed = false;
    for (page, Page { names, nodes, things }) in pages {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let moves = plan(&names, &nodes, &things, way, step)?;
        if moves.is_empty() {
            continue;
        }
        is_changed = true;
        design.edit(page, label, |e| {
            for m in &moves {
                if follow { e.drag(&[m.node], m.by)? } else { e.translate(&[m.node], m.by)? }
            }
            e.tidy()
        })?;
    }
    if write && is_changed {
        crate::around::save(&design, &old)?;
    }
    Ok(ExitCode::SUCCESS)
}
