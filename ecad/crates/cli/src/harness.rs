//! `ecad harness`: cables for a workshop, out of a product, a table of wires, or a file of WireViz.

use crate::Outcome;
use crate::cable;
use ecad_product::cables::{Harness, harnesses, orders, orders_csv, wires_csv};
use ecad_product::{Product, Whole, lay, members, plan, trial, wireviz, workshop};
use std::path::Path;
use std::process::ExitCode;

/// The cables of a file with the name that stands on their drawings.
fn read(file: &Path) -> Result<(String, Vec<Harness>), String> {
    if ecad_product::is_product(file) {
        let product = Product::open(file)?;
        let boards = members(&product, file).into_iter().map(|m| m.map_err(|e| eprintln!("{e}")).ok()).collect();
        return Ok((product.name.clone(), harnesses(&Whole::new(&product, boards))));
    }
    if !workshop::is_cables(file) {
        return Err(format!("{}: cables are read from .yml (WireViz), .csv and .{}", file.display(), ecad_product::ENDING));
    }
    Ok((file.file_stem().unwrap_or_default().to_string_lossy().into_owned(), workshop::open(file)?))
}

fn ends_in(out: &Path, all: &[&str]) -> Result<(), String> {
    let is_fine = out.extension().is_some_and(|x| all.iter().any(|e| x.eq_ignore_ascii_case(e)));
    if is_fine { Ok(()) } else { Err(format!("the file to write has to end in .{}", all.join(" or ."))) }
}

pub fn run(file: &str, words: &[&str]) -> Outcome {
    let (name, all) = read(Path::new(file))?;
    if all.is_empty() {
        return Err("no cable joins these boards".into());
    }
    let mut doubts: Vec<String> = all.iter().flat_map(|h| h.doubts.clone()).collect();
    let text = |out: &str, ending: &str, text: String| -> Result<(), Box<dyn std::error::Error>> {
        if out == "-" {
            print!("{text}");
            return Ok(());
        }
        ends_in(Path::new(out), &[ending])?;
        ecad_save::write(Path::new(out), text)?;
        println!("wrote {out}");
        Ok(())
    };
    match words {
        [] => show(&all),
        ["make", folder] => {
            let made = workshop::files(&name, &all, &plan::today());
            std::fs::create_dir_all(folder)?;
            for (name, bytes) in &made.all {
                ecad_save::write(&Path::new(folder).join(name), bytes)?;
                println!("wrote {}", Path::new(folder).join(name).display());
            }
            doubts = made.doubts;
        }
        ["drawing", out, which @ ..] => return cable::draw(&name, &all, Path::new(out), which),
        ["board", out, options @ ..] => doubts.extend(board(&name, &all, Path::new(out), options)?),
        ["table", out] => text(out, "csv", wires_csv(&all))?,
        ["parts", out] => text(out, "csv", orders_csv(&all))?,
        ["test", out] => text(out, "csv", trial::csv(&all))?,
        ["wireviz", out] => text(out, "yml", wireviz::write(&all))?,
        _ => return Err(format!("ecad harness can't do: {}. See ecad help", words.join(" ")).into()),
    }
    doubts.sort();
    doubts.dedup();
    doubts.iter().for_each(|d| eprintln!("look: {d}"));
    Ok(ExitCode::SUCCESS)
}

/// The board to lay cables on, in 1:1.
fn board(name: &str, all: &[Harness], out: &Path, options: &[&str]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    ends_in(out, &["pdf"])?;
    let (mut paper, mut wide) = (ecad_drawing::PAPERS[0], lay::WIDE);
    let mut options = options.iter();
    while let Some(o) = options.next() {
        let value = options.next().ok_or(format!("{o} needs a value"))?;
        match *o {
            "--paper" => paper = ecad_drawing::paper_of(&value.to_uppercase()).ok_or(format!("there is no paper {value}, but A4, A3, A2, A1 and A0"))?,
            "--wide" => wide = value.parse().ok().filter(|w: &f64| *w >= 200.0 && w.is_finite()).ok_or(format!("{value} is no width of a board in mm, of at least 200 mm"))?,
            _ => return Err(format!("unknown option {o}").into()),
        }
    }
    let (pages, why) = workshop::board(name, all, paper, wide, &plan::today());
    if pages.is_empty() {
        return Err(why.join("\n").into());
    }
    ecad_save::write(out, ecad_drawing::as_pdf(&pages))?;
    println!("wrote {}: {} pages of {}. Print them in 1:1, without “fit to page”", out.display(), pages.len(), paper.0);
    Ok(why)
}

fn show(all: &[Harness]) {
    for h in all {
        println!("cable {}", h.name);
        for p in &h.plugs {
            let [housing, contact] = p.order.clone().unwrap_or_default();
            println!("plug {}  {}", p.end, [&*p.kind, &*housing, &*contact].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  "));
        }
        cable::wires(h);
        for j in &h.jackets {
            let to = match &j.shield {
                None => "no shield".to_owned(),
                Some(f) if f.is_empty() => "shield open at both ends".to_owned(),
                Some(f) => format!("shield to {}", f.iter().map(|f| h.foot(f)).collect::<Vec<_>>().join(" and ")),
            };
            println!("{}  {} wires in one skin, {} mm, {to}", j.name, j.runs.len(), j.length_mm);
        }
        println!();
    }
    for o in orders(all) {
        println!("{} {}  {}  {}", o.count, o.unit, o.what, o.number);
    }
}
