//! Compares what the design rule check finds with what an unchanged KiCad says of the same board: which
//! kinds a project wants to hear of, how bad each is, the limits, and the findings themselves.
//!
//! `ecad-compare --plain-drc BOARD...` needs nothing but `KICAD_CLI`, so it can be a
//! KiCad as it is installed. `--drc` looks closer, at places and layers too, but needs the probe.

use crate::probe::{Failure, Tallies, copy_board, count};
use ecad_board::{Board};
use ecad_drc::{Decisions, Finding, Kind, Severity};
use ecad_rules::Item;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// What one side says of the same things: how bad it is, the limits, and how far it really is.
type Said = [Vec<(String, String, f64)>; 2];

pub fn compare(file: &Path) -> Result<Tallies, Failure> {
    let theirs = ask(file)?;
    let board = Board::open(file)?;
    let mut all = Tallies::new();
    compare_kinds(&board, &theirs, &mut all);

    let known = known_ids(&board);
    let zones = Item::all(&board).filter(|i| matches!(i, Item::Zone(..)));
    let zones: HashSet<String> = zones.filter_map(|i| Some(i.id(&board)?.to_ascii_lowercase())).collect();
    let mut found: BTreeMap<(Kind, String), Said> = BTreeMap::new();
    let mut add = |side: usize, kind: Kind, ids: Vec<&str>, severity: &str, message: &str| {
        // Its report names two things, even where more belong to it.
        let ids = ids.into_iter().take(2).map(str::to_ascii_lowercase);
        let mut ids: Vec<String> = ids.map(|i| if known.contains(&i) { i } else { "?".to_owned() }).collect();
        // Of an outline's lines KiCad tells the first that is too close, we the closest.
        if matches!(kind, Kind::CopperEdgeClearance | Kind::SilkEdgeClearance | Kind::CopperOutsideBoard) && ids.len() > 1 {
            ids.remove(0);
        }
        ids.sort_unstable();
        ids.dedup();
        let (limit, actual) = numbers(message);
        found.entry((kind, ids.join(","))).or_default()[side].push((severity.to_owned(), limit, actual));
    };
    let mut times: BTreeMap<Kind, usize> = BTreeMap::new();
    let ours = ecad_drc::check(board.clone(), false);
    for f in &ours.findings {
        let severity = if f.excluded.is_some() { "accepted" } else { f.severity.name() };
        let Finding { kind, items, message, .. } = f;
        add(0, *kind, items.iter().map(|i| i.uuid.as_str()).collect(), severity, message.english());
    }
    for f in ["violations", "unconnected_items"].iter().filter_map(|list| theirs[list].as_array()).flatten() {
        let Some(kind) = f["type"].as_str().and_then(Kind::parse) else {
            count(&mut all, "unknown kinds", "", &f["type"].to_string(), String::new);
            continue;
        };
        *times.entry(kind).or_default() += 1;
        let items = f["items"].as_array().into_iter().flatten().filter_map(|i| i["uuid"].as_str());
        let severity = if f["excluded"] == true { "accepted" } else { f["severity"].as_str().unwrap_or("") };
        add(1, kind, items.collect(), severity, f["description"].as_str().unwrap_or(""));
    }
    for ((kind, ids), [mut ours, mut theirs]) in found {
        let is_of_zones = ids.split(',').filter(|i| zones.contains(*i)).count() == 2;
        let order = |a: &(String, String, f64), b: &(String, String, f64)| (&a.0, &a.1).cmp(&(&b.0, &b.1)).then(a.2.total_cmp(&b.2));
        ours.sort_by(order);
        theirs.sort_by(order);
        let has = |n: usize| if n == 0 { "nothing".to_owned() } else { format!("found {n}") };
        // KiCad stops after so many of one kind, and then doesn't look for its neighbours any more. We tell all.
        // What overlaps silkscreen on a mask comes as silk over copper once the first kind is full.
        let is_full = |k: &Kind| times.get(k).is_some_and(|n| *n >= if *k == Kind::Clearance { 499 } else { 199 });
        if (theirs.is_empty() || ours.is_empty() && kind == Kind::SilkOverCopper) && together(kind).iter().chain([&kind]).any(is_full) {
            count(&mut all, format!("KiCad stopped: {}", kind.key()), "", "", String::new);
            continue;
        }
        // How often is a matter of places, which only `--drc` can tell.
        let [n, m] = [&ours, &theirs].map(|all| usize::from(!all.is_empty()));
        let first = ours.first().or(theirs.first()).map(|f| f.1.clone()).unwrap_or_default();
        count(&mut all, format!("found: {}", kind.key()), &has(n), &has(m), || format!("{ids} {first}"));
        if n * m == 0 {
            continue;
        }
        let set = |all: &[(String, String, f64)], i: usize| {
            all.iter().map(|f| if i == 0 { f.0.clone() } else { f.1.clone() }).collect::<BTreeSet<_>>()
        };
        let what = || format!("{} {ids}", kind.key());
        count(&mut all, "severities", &format!("{:?}", set(&ours, 0)), &format!("{:?}", set(&theirs, 0)), what);
        count(&mut all, "limits", &format!("{:?}", set(&ours, 1)), &format!("{:?}", set(&theirs, 1)), what);
        let least = |all: &[(String, String, f64)]| all.iter().map(|f| f.2).fold(f64::INFINITY, f64::min);
        let (a, b) = (least(&ours), least(&theirs));
        // Of two zones KiCad tells any place where they are too close, we the closest.
        if a.is_finite() && b.is_finite() && !(is_of_zones && a <= b) {
            let theirs = if (a - b).abs() < 0.00015 { a } else { b };
            count(&mut all, "sizes", &a.to_string(), &theirs.to_string(), what);
        }
    }
    Ok(all)
}

/// Kinds that KiCad looks for in one go.
fn together(kind: Kind) -> &'static [Kind] {
    const COPPER: &[Kind] = &[Kind::Clearance, Kind::HoleClearance, Kind::ShortingItems, Kind::TracksCrossing];
    const SILK: &[Kind] = &[Kind::SilkOverlap, Kind::SilkOverCopper, Kind::SilkEdgeClearance];
    [COPPER, SILK].into_iter().find(|all| all.contains(&kind)).unwrap_or(&[])
}

/// The kinds that a project does not want to hear of.
fn compare_kinds(board: &Board, theirs: &Value, all: &mut Tallies) {
    let decisions = Decisions::of(board);
    let list = theirs["ignored_checks"].as_array().into_iter().flatten();
    let ignored: HashSet<&str> = list.filter_map(|c| c["key"].as_str()).collect();
    let says = |is_ignored: bool| if is_ignored { "ignored" } else { "checked" };
    for kind in Kind::ALL.iter().copied() {
        let own = decisions.severity(kind) == Severity::Ignore;
        let what = || kind.key().to_owned();
        count(all, "kinds of checks", says(own), says(ignored.contains(kind.key())), what);
    }
}

/// The limits in a message, without zeros at their ends, and what it really is.
fn numbers(message: &str) -> (String, f64) {
    let short = |word: &str| {
        let bare = word.trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
        bare.parse::<f64>().map_or_else(|_| word.to_owned(), |n| word.replace(bare, &n.to_string()))
    };
    let (start, actual) = message.split_once("actual ").map_or((message, ""), |(s, a)| (s, a));
    let actual = actual.split(' ').next().and_then(|w| w.parse().ok()).unwrap_or(f64::INFINITY);
    (start.split_whitespace().map(short).collect::<Vec<_>>().join(" "), actual)
}

/// The ids that name one thing only. KiCad makes up new ones for the others.
fn known_ids(board: &Board) -> HashSet<String> {
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    for id in Item::all(board).filter_map(|i| i.id(board)) {
        *times.entry(id.to_ascii_lowercase()).or_default() += 1;
    }
    times.into_iter().filter(|t| t.1 == 1 && t.0.len() == 36).map(|t| t.0).collect()
}

fn ask(file: &Path) -> Result<Value, Failure> {
    let unique = file.to_string_lossy().bytes().fold(0u64, |h, b| h.wrapping_mul(31) + b as u64);
    let work = std::env::temp_dir().join(format!("ecad-plain-{}-{unique:x}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let own = copy_board(file, &work)?;
    let out = work.join("report.json");
    let mut command = crate::kicad();
    command.args(["pcb", "drc", "--severity-all", "--all-track-errors", "--format", "json", "-o"]).arg(&out);
    let output = command.arg(own).output()?;
    let text = std::fs::read(&out);
    std::fs::remove_dir_all(&work)?;
    let said = || format!("KiCad gave no answer: {}", String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or(""));
    Ok(serde_json::from_slice(&text.map_err(|_| said())?)?)
}
