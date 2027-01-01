//! `ecad cost`: what makes a board and its assembly dearer than they need to be, and changes that do no harm.

use crate::around::{save, texts};
use crate::{Outcome, files};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_finish::FACTORIES;
use ecad_schematic::Design;
use ecad_thrift::{Done, Found, Hint, Kind, Prices, look, prove};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `ecad cost BOARD [--factory NAME] [--price WORD=AMOUNT] [--save-prices] [--change WORD] [--keep PART] [--write] [-o FILE]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let (mut factory, mut own, mut keep) = (FACTORIES[0], String::new(), Vec::new());
    let (mut wanted, mut write, mut both, mut out, mut keep_prices) = (Vec::new(), false, false, file, false);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "--write" => (write, both) = (true, true),
            "-o" => (out, write) = (value()?, true),
            "--save-prices" => keep_prices = true,
            "--price" => own += &format!("{}\n", value()?),
            "--keep" => keep.extend(value()?.split(',').map(|n| n.trim().to_owned())),
            "--factory" => {
                let name = value()?.to_lowercase();
                let all: Vec<&str> = FACTORIES.iter().map(|f| f.name).collect();
                let one = FACTORIES.iter().find(|f| f.name.to_lowercase().starts_with(&name));
                factory = *one.ok_or(format!("{name} is not known. There are {}", all.join(", ")))?;
            }
            "--change" => match value()? {
                "all" => wanted.extend(Kind::ALL),
                word => {
                    let one = Kind::ALL.into_iter().find(|k| k.word() == word);
                    let all: Vec<&str> = Kind::ALL.iter().map(|k| k.word()).collect();
                    wanted.push(one.ok_or(format!("{word} can't be changed. There are all, {}", all.join(", ")))?);
                }
            },
            _ => return Err(format!("what is {word}?").into()),
        }
    }
    if write && wanted.is_empty() {
        return Err("--write needs --change and what to change".into());
    }
    let kept = Prices::file();
    let mut prices = match &kept {
        Some(file) => Prices::with_own(&factory, file)?,
        None => Prices::of(&factory),
    };
    prices.read(&own)?;
    if keep_prices {
        let file = kept.ok_or("there is no folder for settings")?;
        prices.save(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("prices kept in {}", file.display());
    }

    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let drawn = drawn(Path::new(file));
    let mut design = drawn.as_ref().and_then(|p| Design::load(p).ok());
    let old = design.clone();
    let found = look(&board, design.as_ref(), &factory, &prices)?;
    tell(&found, &prices, factory.name, factory.read);
    if wanted.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }

    let (mut done, mut is_bad) = (0, false);
    println!();
    for kind in wanted.iter().copied() {
        // What was changed before may have changed this too.
        let found = look(&board, design.as_ref(), &factory, &prices)?;
        let Some(mut hint) = found.hints.into_iter().find(|h| h.kind == kind) else { continue };
        hint.joins.retain(|j| !j.names.iter().any(|n| keep.contains(n)));
        if !hint.can_change() {
            if wanted.len() == 1 {
                println!("{}: this can only be changed by hand", kind.word());
            }
            continue;
        }
        match prove(&board, design.as_ref(), &hint, &Settings::default()) {
            Ok(Done { board: new, design: changes, words, notes }) => {
                println!("{}: {}", kind.word(), words.english());
                notes.iter().for_each(|n| println!("  {}", n.english()));
                board = new;
                if let Some(design) = design.as_mut() {
                    ecad_table::apply(design, &changes)?;
                }
                done += 1;
            }
            Err(no) => {
                is_bad = true;
                println!("{}: nothing changed. {}", kind.word(), no.words.english());
                let at = no.nodes.iter().filter_map(|n| board.vias.iter().find(|v| v.node == *n));
                let at: Vec<String> = at.map(|v| format!("{},{}", ecad_geom::format_mm(v.position.x), ecad_geom::format_mm(v.position.y))).collect();
                if !at.is_empty() {
                    let more = if at.len() > 12 { format!(" and {} more", at.len() - 12) } else { String::new() };
                    println!("  at {}{more}", at[..at.len().min(12)].join("  "));
                }
            }
        }
    }
    match (done, write) {
        (0, _) => println!("nothing was changed"),
        (_, false) => println!("--write changes the files"),
        _ => {
            files::save(&mut board, out)?;
            println!("wrote {out}");
            match (&design, &old) {
                (Some(design), Some(old)) if both => {
                    save(design, &texts(old))?;
                    println!("wrote the schematic");
                }
                (Some(design), Some(old)) if texts(design) != texts(old) => println!("the schematic stays as it was: --write changes it too"),
                _ => {}
            }
        }
    }
    Ok(if done == 0 && is_bad { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// The schematic beside a board.
fn drawn(board: &Path) -> Option<PathBuf> {
    ["kicad_sch", "sch"].map(|end| board.with_extension(end)).into_iter().find(|p| p.is_file())
}

fn tell(found: &Found, prices: &Prices, factory: &str, read: &str) {
    for no in &found.cannot {
        println!("{factory} can't make this: {}", no.english());
    }
    if found.hints.is_empty() {
        println!("nothing makes this board dearer than it has to be at {factory}, as far as this can tell");
    }
    for h in &found.hints {
        line(h, prices);
    }
    println!();
    println!("{} kinds of parts to buy. Limits as {factory} told them on {read}", found.kinds);
    if let Some((page, day)) = prices.told() {
        println!("Amounts for one order as {page} told them on {day}. They change: --price side=40 puts in your own");
    }
}

fn line(h: &Hint, prices: &Prices) {
    let saves = h.saves.map_or(String::new(), |s| format!("  (about {} an order)", prices.words(s).english()));
    let way = if h.can_change() { format!("  [--change {}]", h.kind.word()) } else { String::new() };
    println!("- {}{saves}{way}", h.title.english());
    println!("    {}", h.text.english());
    if let Some(s) = &h.step {
        println!("    This is {}: {}", s.stage().words(), s.scale().english());
    }
    h.rows.iter().for_each(|r| println!("    {}", r.english()));
    for j in &h.joins {
        println!("    {}", j.words().english());
    }
}
