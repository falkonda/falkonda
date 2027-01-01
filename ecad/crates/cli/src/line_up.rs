use crate::around::texts;
use crate::track::{point, save};
use ecad_board::Board;
use ecad_even::array::{Pattern, usual_circle, usual_grid};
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
    Ok(order.into_iter().map(|i| Move::to(nodes[i], by[i])).collect())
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
    finish(&old, &moves, label, file, [follow, write, anyway])
}

/// Moves them, if nothing lies on anything afterwards, and writes the board.
pub(crate) fn finish(old: &Board, moves: &[Move], label: &str, file: &str, [follow, write, anyway]: [bool; 3]) -> crate::Outcome {
    let nodes: Vec<NodeId> = moves.iter().map(|m| m.node).collect();
    let settings = Settings::default();
    let done = move_all(old, moves, label, follow.then_some(&settings), PATIENCE, false)?;
    let open = done.open.iter().map(|(net, at)| format!("no way for a track of {} at {}", old.nets[net.0 as usize], point(*at)));
    let bumps = bumps(old, &done.board, &nodes).into_iter().map(|(a, b)| format!("{a} would lie on {b}"));
    let trouble: Vec<String> = open.chain(bumps).collect();
    if !trouble.is_empty() && write && !anyway {
        return Err(format!("this can't be done without trouble:\n  {}\n--anyway takes that", trouble.join("\n  ")).into());
    }
    trouble.iter().for_each(|t| println!("{t}"));
    let mut board = done.board;
    ecad_draft::Follow::new(old).go(&mut board, label)?;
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

/// `ecad array BOARD circle|grid PART... [--radius MM] [--center X Y] [--first DEGREES] [--over DEGREES] [--upright]
/// [--columns N] [--step X [Y]] [--leave-tracks] [--try] [--anyway]`. `D1-D12` are all parts from the one to the other.
pub fn array(file: &str, how: &str, words: &[&str]) -> crate::Outcome {
    let old = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut names, mut options): (Vec<String>, Vec<(&str, Vec<f64>)>) = Default::default();
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        if !word.starts_with("--") {
            names.extend(all_of(word));
            continue;
        }
        let count = match *word {
            "--radius" | "--first" | "--over" | "--columns" => 1,
            "--center" | "--step" => 2,
            "--upright" | "--leave-tracks" | "--try" | "--anyway" => 0,
            _ => return Err(format!("unknown option {word}").into()),
        };
        let mut numbers: Vec<f64> = (0..count).filter_map(|_| words.next_if(|w| w.parse::<f64>().is_ok())?.parse().ok()).filter(|v: &f64| v.is_finite()).collect();
        // Rows as far apart as columns.
        if *word == "--step" && numbers.len() == 1 {
            numbers.push(numbers[0]);
        }
        if numbers.len() < count {
            return Err(format!("expected {count} number{} after {word}", if count == 1 { "" } else { "s" }).into());
        }
        options.push((word, numbers));
    }
    let has = |name: &str| options.iter().any(|o| o.0 == name);
    let number = |name: &str| options.iter().find(|o| o.0 == name).map(|o| o.1.as_slice());
    let mm = |v: f64| ecad_geom::round(v * 1e6);
    let parts = ecad_even::array::named(&old, &names.iter().map(String::as_str).collect::<Vec<_>>())?;
    if parts.len() < 2 {
        return Err("this needs at least two parts, such as D1-D12".into());
    }
    let pattern = match how {
        "circle" => {
            let Pattern::Circle { mut center, mut radius, mut first, mut whole, turns } = usual_circle(&parts) else { unreachable!() };
            if let Some([x, y]) = number("--center") {
                center = Pt { x: mm(*x), y: mm(*y) };
            }
            number("--radius").iter().for_each(|v| radius = mm(v[0].abs()));
            number("--first").iter().for_each(|v| first = v[0]);
            number("--over").iter().for_each(|v| whole = v[0]);
            println!("a circle of {} mm radius around {}", format_mm(radius), point(center));
            Pattern::Circle { center, radius, first, whole, turns: turns && !has("--upright") }
        }
        "grid" => {
            let Pattern::Grid { mut columns, mut step } = usual_grid(&parts) else { unreachable!() };
            number("--columns").iter().for_each(|v| columns = (v[0] as usize).max(1));
            if let Some([x, y]) = number("--step") {
                step = [mm(*x), mm(*y)];
            }
            println!("{columns} in a row, {} and {} mm from one to the next", format_mm(step[0]), format_mm(step[1]));
            Pattern::Grid { columns, step }
        }
        _ => return Err("expected circle or grid after the board".into()),
    };
    let moves = ecad_even::array::moves(&parts, &pattern);
    if moves.is_empty() {
        println!("nothing to do: they are there already");
        return Ok(ExitCode::SUCCESS);
    }
    finish(&old, &moves, "Array of parts", file, [!has("--leave-tracks"), !has("--try"), has("--anyway")])
}

/// `D3-D6` is D3, D4, D5 and D6. Anything else is one name.
fn all_of(word: &str) -> Vec<String> {
    let split = |w: &str| {
        let at = w.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        Some((w[..at].to_owned(), w[at..].parse::<u32>().ok()?))
    };
    if let Some((a, b)) = word.split_once('-')
        && let (Some((name, from)), Some((other, to))) = (split(a), split(b))
        && name.eq_ignore_ascii_case(&other)
        && from <= to
        && to - from < 10_000
    {
        return (from..=to).map(|n| format!("{name}{n}")).collect();
    }
    vec![word.to_owned()]
}
