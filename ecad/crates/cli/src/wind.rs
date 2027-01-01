//! `ecad coil`: coils and flat transformers made of tracks.

use ecad_board::{Board, Edit, EditError, Footprint};
use ecad_geom::{Pt, parse_mm};
use ecad_sexpr::NodeId;
use ecad_winding::{Form, Found, KEPT, Offer, Place, Wound, answer, ask, free_name, middle, no_board, own_place, put, put_for};
use std::path::Path;
use std::process::ExitCode;

const LABEL: &str = "Coil";

/// `ecad coil WORDS [BOARD]`, `ecad coil BOARD`, `ecad coil BOARD L1 [changes]`
pub fn run(words: &[&str]) -> crate::Outcome {
    let is_board = |w: &str| w.ends_with(".kicad_pcb");
    match words {
        [file, rest @ ..] if is_board(file) => on_board(file, rest),
        [asked, file, rest @ ..] if is_board(file) => find(asked, Some(file), rest),
        [asked, rest @ ..] => find(asked, None, rest),
        [] => Err(ask::HINT.into()),
    }
}

fn open(file: &str) -> Result<Board, String> {
    Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))
}

fn numbers<const N: usize>(word: &str, what: &str) -> Result<[f64; N], String> {
    let all: Option<Vec<f64>> = word.split([',', 'x']).map(|v| parse_mm(v.trim()).map(|v| f64::from(v) * 1e-6)).collect();
    all.and_then(|v| v.try_into().ok()).ok_or_else(|| format!("{word}: write {what}"))
}

fn point([x, y]: [f64; 2]) -> Pt {
    Pt { x: (x * 1e6).round() as i32, y: (y * 1e6).round() as i32 }
}

fn find(asked: &str, file: Option<&str>, options: &[&str]) -> crate::Outcome {
    let mut take: Option<usize> = None;
    let (mut name, mut nets, mut at, mut out, mut library) = (None, Vec::new(), None, file, None);
    let mut words = options.iter().copied().peekable();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "--put" => take = Some(words.next_if(|w: &&str| w.parse::<usize>().is_ok()).map_or(1, |n| n.parse().unwrap_or(1))),
            "--as" => name = Some(value()?.to_owned()),
            "--nets" => nets = value()?.split(',').map(|n| n.trim().to_owned()).collect(),
            "--at" => at = Some(point(numbers(value()?, "X,Y in mm")?)),
            "--into" => library = Some(value()?),
            "-o" => out = Some(value()?),
            _ => return Err(format!("`{word}`: `ecad help` lists what `ecad coil` takes").into()),
        }
    }
    let mut board = file.map(open).transpose()?;
    let place = board.as_ref().map_or_else(|| no_board(asked), Place::of);
    let found = answer(asked, &place).ok_or_else(|| ask::HINT.to_owned())??;
    show(&found);
    let take = take.or((name.is_some() || library.is_some() || at.is_some() || !nets.is_empty()).then_some(1));
    let Some(take) = take else {
        println!("\nWorked out from the copper, not measured. {}", if board.is_some() { "--put 1 puts the first one on the board." } else { "Name a board and --put 1, or --into FILE.kicad_mod." });
        return Ok(ExitCode::SUCCESS);
    };
    let wound = take.checked_sub(1).and_then(|i| found.wound(i)).ok_or_else(|| format!("there is no number {take}"))?;
    if let Some(into) = library {
        let stem = Path::new(into).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let text = wound.footprint_named(&stem, asked).ok_or("there is no room for these turns")?;
        ecad_save::write(into, text).map_err(|e| format!("{into}: {e}"))?;
        println!("\nWrote {into}");
    }
    let (Some(board), Some(out)) = (&mut board, out) else {
        if library.is_none() {
            return Err("name the board that it goes on, or a file with --into FILE.kicad_mod".into());
        }
        return Ok(ExitCode::SUCCESS);
    };
    if library.is_some() && at.is_none() && name.is_none() && nets.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let own = match &wound {
        Wound::Coil(c) => own_place(board, c),
        Wound::Transformer(_) => None,
    };
    let old = name.as_ref().and_then(|n| board.footprints.iter().find(|f| f.reference() == *n)).map(|f| f.node);
    let letter = if matches!(wound, Wound::Coil(_)) { "L" } else { "T" };
    let reference = name.unwrap_or_else(|| free_name(board, letter));
    let to = at.or(own);
    change(board, |e| match old {
        Some(old) => put_for(e, old, &wound, asked, to),
        None => {
            let middle = middle(e.board());
            put(e, &wound, asked, &reference, to.unwrap_or(middle), &nets)
        }
    })?;
    crate::files::save(board, out)?;
    println!("\nPut {reference} on {out}{}", if old.is_some() { ", in the place of what was there. Its pads kept their nets" } else { "" });
    println!("`ecad fill` pours the copper areas around it anew, `ecad drc` checks the board");
    Ok(ExitCode::SUCCESS)
}

fn change(board: &mut Board, what: impl FnOnce(&mut Edit) -> Result<NodeId, EditError>) -> Result<NodeId, EditError> {
    board.edit(LABEL, what)
}

fn show(found: &Found) {
    let line = |name: &str, cells: &[String]| {
        let cells: String = cells.iter().map(|c| format!("{c:<28}")).collect();
        println!("  {name:<18}{}", cells.trim_end());
    };
    let titles: Vec<(String, String)> = (0..found.len()).map(|i| found.title(i)).collect();
    line("", &titles.iter().enumerate().map(|(i, t)| format!("{}. {}", i + 1, t.0)).collect::<Vec<_>>());
    line("", &titles.iter().map(|t| format!("   {}", t.1)).collect::<Vec<_>>());
    for (name, cells) in found.table() {
        line(name, &cells);
    }
    for i in 0..found.len() {
        for note in found.notes(i) {
            println!("  {}. {note}", i + 1);
        }
    }
}

fn no_room(coil: &ecad_winding::Coil) -> String {
    let fits = (1..coil.turns).rev().find(|&turns| ecad_winding::draw(&ecad_winding::Coil { turns, ..coil.clone() }).is_some());
    fits.map_or("there is no room for a single turn".into(), |n| format!("{} turns find no room there. {n} do: --turns {n}", coil.turns))
}

/// What is there, or one of them changed.
fn on_board(file: &str, options: &[&str]) -> crate::Outcome {
    let mut board = open(file)?;
    let stack = Place::of(&board).stack;
    let one = |f: &Footprint| -> Result<Offer, String> {
        Offer::on(&board, f, &stack).ok_or_else(|| format!("{}: its copper is no longer as it was drawn. `ecad vna` measures coils of any form", f.reference()))
    };
    let Some((name, options)) = options.split_first() else {
        let coils: Vec<&Footprint> = board.footprints.iter().filter(|f| f.field(KEPT).is_some()).collect();
        if coils.is_empty() {
            println!("No coil of tracks is on this board. {}", ask::HINT);
        }
        for f in coils {
            println!("{}", f.reference());
            match one(f) {
                Ok(offer) => show(&Found::Coils(vec![offer])),
                Err(why) => println!("  {why}"),
            }
        }
        return Ok(ExitCode::SUCCESS);
    };
    let f = board.footprints.iter().find(|f| f.reference() == *name && f.field(KEPT).is_some()).ok_or_else(|| format!("there is no coil {name} on this board"))?;
    let old = one(f)?;
    let (node, at) = (f.node, f.transform.translate);
    let about = ecad_winding::asked(&board, f);
    let mut coil = old.coil.clone();
    let mut out = file;
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        let value = words.next().ok_or(format!("expected something after {word}"))?;
        let above = |v: f64| if v > 0.0 { Ok(v) } else { Err(format!("{value} is too small")) };
        match word {
            "--size" => {
                let size: [f64; 2] = numbers(value, "a size such as 25x20, in mm").or_else(|_| numbers::<1>(value, "a size such as 25x20, in mm").map(|[v]| [v; 2]))?;
                let is = coil.form.size();
                coil = match coil.form {
                    Form::Round(_) => coil.pulled(1, size[0].min(size[1]) - is[0]).0,
                    Form::Sides(_) => coil.pulled(1, size[0] - is[0]).0.pulled(3, size[1] - is[1]).0,
                };
            }
            "--turns" => coil.turns = value.parse().ok().filter(|n| (1..=500).contains(n)).ok_or_else(|| format!("{value} is no number of turns"))?,
            "--track" => coil.width = above(numbers::<1>(value, "a width in mm")?[0])?,
            "--gap" => coil.gap = above(numbers::<1>(value, "a gap in mm")?[0])?,
            "-o" => out = value,
            _ => return Err(format!("`{word}`: `ecad help` lists what `ecad coil` takes").into()),
        }
    }
    let changed = coil != old.coil;
    let new = if changed { old.changed(coil.clone(), false).ok_or_else(|| no_room(&coil))? } else { old.clone() };
    show(&Found::Coils(if changed { vec![old, new.clone()] } else { vec![old] }));
    if changed {
        change(&mut board, |e| put_for(e, node, &Wound::Coil(&new.coil), &about, Some(at)))?;
        crate::files::save(&board, out)?;
        println!("\nWrote {out}. Tracks that led to its pads may have to follow");
    }
    Ok(ExitCode::SUCCESS)
}
