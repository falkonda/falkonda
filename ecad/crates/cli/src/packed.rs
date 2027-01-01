//! `ecad case PRODUCT.ecad_product [CASE.step]`: all boards of a product in one case.

use crate::bench::{Options, known, table};
use crate::case::{ABOUT, Said, as_json, mark, of, padded, parts, setup, warm_json};
use ecad_bench::{amps, degrees, three};
use ecad_compute::{Choice, Compute};
use ecad_enclosure::{Case, Fitted, Level, Packed, Seat, Setup, Shared, Told, Works, mm, turned};
use ecad_intent::Intent;
use ecad_product::{Product, Whole, members};
use ecad_roles::Roles;
use ecad_together::bodies;
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let path = Path::new(file);
    let mut options = options.to_vec();
    let case = options.first().copied().filter(|o| !o.starts_with('-'));
    if case.is_some() {
        options.remove(0);
    }
    let product = Product::open(path).map_err(String::from)?;
    let mut setup = setup(file, case)?;
    let said = Said::read(options, &mut setup)?;
    let simulated = Options::read(&said.rest)?;
    let number = |name: &str| product.place_of(name).ok_or_else(|| crate::product::no_board(&product, name));
    for name in said.inside.iter().chain(&said.outside) {
        number(name)?;
        setup.outside.retain(|o| o != name);
    }
    setup.outside.extend(said.outside.iter().map(|o| (*o).to_owned()));
    let which = match said.board {
        Some(name) => number(name)?,
        None if product.boards.len() == 1 => 0,
        None if said.at.is_some() || said.turn != 0.0 || said.flip || said.by != [0.0; 3] => {
            let names: Vec<&str> = product.boards.iter().map(|b| &*b.name).collect();
            return Err(format!("which board? Say --board and one of {}", names.join(", ")).into());
        }
        None => 0,
    };
    if said.find {
        // Of one board, or of all.
        setup.boards.retain(|b| said.board.is_some_and(|name| b.0 != name));
    }

    let boards = members(&product, path).into_iter().map(|m| m.map_err(|e| eprintln!("{}", e.english())).ok()).collect();
    let whole = Whole::new(&product, boards);
    let is_cold = said.cold;
    // Copper areas carry most of the warmth, so they are filled where they are not yet.
    let open = |p: &Path| {
        let board = ecad_together::open(p)?;
        if is_cold { Ok(board) } else { ecad_bench::filled((*board).clone()).map(Arc::new).map_err(Into::into) }
    };
    let read = bodies(&product, path, &mut Vec::new(), open, None, &Compute::new(Choice::default()));
    let bodies: Vec<_> = read.into_iter().map(|b| b.map_err(|e| eprintln!("{}", e.english())).ok()).collect();
    let about: Vec<Option<(Roles, Intent)>> = product
        .boards
        .iter()
        .zip(&bodies)
        .map(|(used, b)| Some(known(&Product::project_of(path, used).with_extension("kicad_pcb").to_string_lossy(), &b.as_ref()?.board)))
        .collect();
    let fitted: Vec<Option<Fitted>> = bodies.iter().zip(&about).map(|(b, a)| Some(Fitted::new(&b.as_ref()?.board, &a.as_ref()?.0, &b.as_ref()?.space, &b.as_ref()?.shelf))).collect();
    let case = Case::open(&setup.case_path(path))?;
    let look = |setup: &Setup| Packed::new(case.clone(), &whole, &bodies, &fitted, setup);

    if let Some(origin) = said.at {
        let was = setup.boards.iter().find(|b| b.0 == product.boards[which].name).map(|b| b.1);
        let seat = match was {
            Some(s) => Seat { origin, ..s },
            None => Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin },
        };
        look(&setup).map_err(String::from)?.say_seat(&mut setup, which, seat);
    }
    if said.place.is_some() {
        setup.boards.clear();
    }
    let mut packed = look(&setup).map_err(String::from)?;
    if said.is_moved() {
        let name = &product.boards[which].name;
        let put = packed.boards[which].as_ref().ok_or_else(|| format!("{name} is not in the case"))?;
        let mut seat = put.seat;
        if let Some(n) = said.place.filter(|n| *n > 1) {
            let first = packed.boards.iter().position(|b| b.as_ref().is_some_and(|b| b.group == put.group)).unwrap_or(which);
            let others = packed.others.iter().find(|o| o.0 == first).map_or(&[][..], |o| &o.1);
            let other = others.get(n - 2).ok_or_else(|| format!("there {} for {name}", if others.is_empty() { "is only one place".to_owned() } else { format!("are only {} places", others.len() + 1) }))?;
            // All that is plugged together moves as one.
            let was = packed.boards[first].as_ref().map_or(*other, |b| b.seat);
            seat = other.after(&was.inverse().after(&seat));
        }
        if let Some(f) = &fitted[which] {
            seat = turned(&seat, ecad_enclosure::middle(f.plate), said.turn, said.flip).moved(said.by);
        }
        packed.say_seat(&mut setup, which, seat);
        packed = look(&setup).map_err(String::from)?;
    }

    let heat = match said.cold {
        true => None,
        false => {
            simulated.are_of(&product)?;
            let mut works: Vec<Option<Works>> = Vec::new();
            for (b, used) in product.boards.iter().enumerate() {
                let (Some(f), Some((_, intent)), Some(_)) = (&fitted[b], &about[b], &packed.boards[b]) else {
                    works.push(None);
                    continue;
                };
                let settings = simulated.of_board(&used.name, product.boards.len() == 1).settings(f.board, f.roles)?;
                works.push(Some(Works { fitted: f, intent, settings }));
            }
            Some(Shared::new(&packed, &whole, &works, &setup).map_err(String::from))
        }
    };
    let mut findings = packed.findings.clone();
    if let Some(Ok(heat)) = &heat {
        findings.extend(heat.all_findings());
        findings.sort_by(|a, b| b.finding.level.cmp(&a.finding.level));
    }
    let is_wrong = findings.iter().any(|f| f.finding.level == Level::Wrong);
    if said.as_json {
        println!("{}", serde_json::to_string_pretty(&told(&packed, &whole, &fitted, &setup, &findings, &heat))?);
    } else {
        print(file, &packed, &whole, &fitted, &setup, &findings, &heat, said.all);
    }
    if said.keep {
        setup.save(path).map_err(String::from)?;
        if !said.as_json {
            println!("\nKept in {}. From now on `ecad case {file}` is enough.", Setup::path(path).display());
        }
    }
    Ok(if is_wrong { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// The name of the board before what is said about it, unless the words say it already.
fn line(packed: &Packed, f: &Told) -> String {
    match f.board.map(|b| &packed.name[b]) {
        Some(name) if !f.finding.title.contains(name.as_str()) => format!("{name}: {}", f.finding.title.english()),
        _ => f.finding.title.english().to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn print(file: &str, packed: &Packed, whole: &Whole, fitted: &[Option<Fitted>], setup: &Setup, findings: &[Told], heat: &Option<Result<Shared, String>>, all: bool) {
    let own = packed.own();
    let of_case: Vec<usize> = (0..packed.case.pieces.len()).filter(|i| !own.contains(i)).collect();
    let wide = ecad_enclosure::size(packed.case.room).map(|v| three(v));
    let there = packed.boards.iter().flatten().count();
    println!("{file} in {}: {there} board{}, {} pieces, {} mm", setup.file, if there == 1 { "" } else { "s" }, of_case.len(), wide.join(" × "));
    for (b, put) in packed.boards.iter().enumerate() {
        let Some(put) = put else { continue };
        println!("  {:<16} {}", packed.name[b], put.how.says(&packed.case).english());
        let others = packed.others.iter().find(|o| o.0 == b).map_or(0, |o| o.1.len());
        if others > 0 && (all || !put.is_sure) {
            println!("  {:<16} {} more: --board {} --place 2{}", "", if others == 1 { "one place".to_owned() } else { format!("{others} places") }, packed.name[b], if others > 1 { format!(" to {}", others + 1) } else { String::new() });
        }
    }
    if all {
        for &i in &of_case {
            let p = &packed.case.pieces[i];
            println!("  {}: {}{}", p.name, p.matter.name, if p.is_guess { " (a guess)" } else { "" });
        }
    }
    packed.case.warnings.iter().for_each(|w| println!("  {w}"));
    println!();
    let (good, shown): (Vec<&Told>, Vec<&Told>) = findings.iter().partition(|f| f.finding.level == Level::Good);
    for f in &shown {
        println!("{:<6} {}", mark(f.finding.level), line(packed, f));
        if !f.finding.help.is_empty() {
            println!("       {}", f.finding.help.english());
        }
    }
    for f in good.iter().take(if all { good.len() } else { 12 }) {
        println!("{:<6} {}", mark(f.finding.level), line(packed, f));
    }
    if good.len() > 12 && !all {
        println!("       and {} more that are good: --all", good.len() - 12);
    }
    if !packed.runs.is_empty() {
        println!("\nCables, on the shortest way that is free");
        table(&packed.runs.iter().map(|r| vec![whole.product.links[r.link].title(), mm(r.long.ceil()).into(), format!("about {} thick", mm((r.thick * 10.0).round() / 10.0).english())]).collect::<Vec<_>>());
    }
    match heat {
        None => {}
        Some(Err(why)) => println!("\nHow warm it gets can't be told: {why}. Say what gets warm, such as --load {}.U1=2W", packed.name[0]),
        Some(Ok(h)) => {
            println!("\nWarmth of all boards together, with {} W", three(h.watts));
            println!("  The air inside gets {} warm, and the outside of the case {} at its warmest place", degrees(h.air).english(), degrees(h.touch().around.touch).english());
            println!("  {}", h.says().english());
            for f in &h.feeds {
                println!("  {} gives {} {} V and {} on {}", packed.name[f.from], packed.name[f.to], three(f.volts), amps(f.amps), f.name);
            }
            for &b in &h.idle {
                println!("  Nothing feeds {}, as far as is known, so it only takes on the warmth of the others. Say it: --supply {}.NET=5", packed.name[b], packed.name[b]);
            }
            for (b, w) in h.boards.iter().enumerate() {
                let (Some(w), Some(f)) = (w, &fitted[b]) else { continue };
                println!("\n{} with {} W, {}", packed.name[b], three(w.watts), of(w));
                let own = format!("{}.", packed.name[b]);
                let pads: Vec<String> = setup.pads.iter().filter_map(|p| p.strip_prefix(&own).map(str::to_owned)).collect();
                parts(w, f, Vec::new(), all);
                padded(w, f, &pads);
            }
        }
    }
    println!("\n{ABOUT}\n{MORE}");
}

const MORE: &str = "\
With several boards: how the boards stand to each other and how far a cable plug sticks out go by usual sizes, unless the
product says it. For the warmth of one board, the others are plates and boxes. Cables carry no warmth.";

fn told(packed: &Packed, whole: &Whole, fitted: &[Option<Fitted>], setup: &Setup, findings: &[Told], heat: &Option<Result<Shared, String>>) -> Value {
    let short = |v: f64| (v * 1000.0).round() / 1000.0;
    let name = |b: usize, part: usize| fitted[b].as_ref().map_or("", |f| f.board.footprints[part].reference());
    let all = findings.iter().map(|f| {
        let mut out = as_json(&f.finding, f.board.and_then(|b| packed.meetings[b].get(f.finding.meeting?)), |i| name(f.board.unwrap_or(0), i));
        if let Some(b) = f.board {
            out["board"] = json!(packed.name[b]);
        }
        out
    });
    let boards = packed.boards.iter().enumerate().map(|(b, put)| match put {
        None => json!({ "name": packed.name[b], "is_in": false }),
        Some(p) => json!({
            "name": packed.name[b], "is_in": true, "at": p.seat.origin.map(short), "x": p.seat.axes[0], "z": p.seat.axes[2],
            "found": p.how.says(&packed.case).english(), "is_sure": p.is_sure,
        }),
    });
    let cables = packed.runs.iter().map(|r| {
        json!({ "ends": whole.product.links[r.link].ends.each_ref().map(|e| e.to_string()), "way": r.way.iter().map(|p| p.map(short)).collect::<Vec<_>>(), "way_mm": short(r.long), "thick_mm": short(r.thick) })
    });
    let mut out = json!({
        "case": setup.file,
        "boards": boards.collect::<Vec<_>>(),
        "cables": cables.collect::<Vec<_>>(),
        "findings": all.collect::<Vec<_>>(),
    });
    match heat {
        None => {}
        Some(Err(why)) => out["warmth"] = json!({ "unknown": why }),
        Some(Ok(h)) => {
            let feeds = h.feeds.iter().map(|f| json!({ "from": packed.name[f.from], "to": packed.name[f.to], "net": f.name, "volts": short(f.volts), "amperes": short(f.amps) }));
            let boards = h.boards.iter().enumerate().filter_map(|(b, w)| {
                let mut one = warm_json(w.as_ref()?, |i| name(b, i));
                one["name"] = json!(packed.name[b]);
                one["is_fed"] = json!(!h.idle.contains(&b));
                Some(one)
            });
            out["warmth"] = json!({ "watts": short(h.watts), "air": short(h.air), "feeds": feeds.collect::<Vec<_>>(), "boards": boards.collect::<Vec<_>>() });
        }
    }
    out
}
