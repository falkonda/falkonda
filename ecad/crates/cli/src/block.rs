use crate::Outcome;
use crate::around::texts;
use ecad_board::Board;
use ecad_blocks::ready::{self, Offer, Ready, Supply, UsbC, Wish};
use ecad_blocks::{Shelf, make, put};
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;

/// `ecad block SCHEMATIC make NAME PART...`, `again NAME`, `keep NAME [--replace]` or `put NAME`,
/// `ready usb-c [--power-only]`,
/// `ready supply "12 V battery, 5 V at 3 A, quiet"` or `ready supply --in LOW[-HIGH] --out VOLTS --current AMPS [--air DEGREES]
/// [--wish quiet|cool|small|cheap]`, both with `[--chip NAME]`, and
/// `ecad block list`. `--try` with `ready` only shows what would be added: of a supply all that are offered, side by side.
pub fn run(words: &[&str]) -> Outcome {
    let shelf = Shelf::usual().ok_or("there is no folder for blocks: HOME is not set")?;
    let (top, words) = match words {
        ["list"] => {
            for k in shelf.list() {
                let with = if k.layout.is_some() { " (with a finished layout)" } else { "" };
                println!("{}{with}{}{}", k.name, if k.description.is_empty() { "" } else { ": " }, k.description);
            }
            eprintln!("from {}", shelf.folder().display());
            return Ok(ExitCode::SUCCESS);
        }
        [top, words @ ..] => (*top, words),
        [] => return Err("which schematic?".into()),
    };
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let old = texts(&design);
    let block = |design: &Design, name: &str| {
        let own = |s: &ecad_schematic::Sheet| s.parent.is_some() && s.own_name.eq_ignore_ascii_case(name);
        design.sheets.iter().position(own).ok_or(format!("there is no block '{name}'"))
    };
    match *words {
        ["make", name, ref parts @ ..] => {
            let mut sheet = None;
            let mut chosen = Vec::new();
            for reference in parts {
                let mut found = design.parts.iter().filter(|p| p.reference == **reference).peekable();
                let first = found.peek().ok_or(format!("there is no part '{reference}'"))?.sheet;
                if *sheet.get_or_insert(first) != first {
                    return Err(format!("{reference} is on another page than the others").into());
                }
                chosen.extend(found.filter(|p| p.sheet == first).map(|p| design.symbol(p).node));
            }
            let made = make(&mut design, sheet.ok_or("which parts?")?, &chosen, name)?;
            match made.pins.is_empty() {
                true => println!("made {name}, which needs no pins: only supplies go in and out"),
                false => println!("made {name} with the pins {}", made.pins.join(", ")),
            }
            if !made.shared.is_empty() {
                println!("all uses of it share {}", made.shared.join(", "));
            }
        }
        ["again", name] => {
            let sheet = block(&design, name)?;
            let (page, above) = (design.sheets[sheet].page, design.sheets[sheet].parent);
            let new = put(&mut design, above.map_or(0, |a| a.0), page, name, None)?;
            println!("added {}", new.parts.join(", "));
        }
        ["keep", name, ref options @ ..] if options.iter().all(|o| *o == "--replace") => {
            let sheet = block(&design, name)?;
            let file = Path::new(top).with_extension("kicad_pcb");
            let board = file.is_file().then(|| Board::open(&file)).transpose().map_err(|e| format!("{}: {e}", file.display()))?;
            let kept = shelf.keep(&design, sheet, name, "", !options.is_empty(), board.as_ref())?;
            let with = match (&kept.layout, &board) {
                (Some(_), _) => ", with its finished layout",
                (None, Some(_)) => ", without a layout, as it has no tracks on the board",
                (None, None) => ", without a layout, as there is no board beside the schematic",
            };
            println!("kept in {}{with}", kept.file.parent().unwrap_or(&kept.file).display());
        }
        ["put", name] => {
            let kept = shelf.find(name).ok_or(format!("no block '{name}' was kept"))?;
            let new = shelf.put(&mut design, 0, &kept, None)?;
            println!("added {}", new.parts.join(", "));
            if kept.layout.is_some() {
                println!("it brings its layout to the board: `ecad update` or `ecad make`");
            }
        }
        ["ready", ref ask @ ..] => {
            let tries = ask.contains(&"--try");
            let block = match ask.first() {
                Some(&"supply") => {
                    let all = supplies(&ask[1..])?;
                    side_by_side(&all);
                    all.into_iter().next().ok_or("no supply")?.ready
                }
                _ => ready_block(ask)?,
            };
            println!("{}", block.summary.english());
            let notes = match tries {
                true => block.notes.clone(),
                false => ready::add(&mut design, 0, &block, None)?.1,
            };
            for n in &notes {
                let part = format!("{} {}", n.reference, n.value);
                println!("  {:<22} {}: {}", part.trim(), n.role, n.why.english());
            }
            println!("to check:");
            block.check.iter().for_each(|c| println!("  {}", c.english()));
        }
        _ => return Err("make NAME PART..., again NAME, keep NAME or put NAME or ready usb-c|supply?".into()),
    }
    let new = texts(&design);
    crate::files::keep_pages(&design);
    let is_new = |i: &usize| design.is_used(*i) && old.get(*i) != Some(&new[*i]);
    let files: Vec<_> = (0..new.len()).filter(is_new).map(|i| (&design.pages[i].0, &new[i])).collect();
    ecad_save::write_all(&files)?;
    files.iter().for_each(|(path, _)| eprintln!("saved {}", path.display()));
    Ok(ExitCode::SUCCESS)
}

/// Works out `usb-c [--power-only]`.
fn ready_block(ask: &[&str]) -> Result<Ready, String> {
    let known = |o: &&str| ["--power-only", "--try"].contains(o);
    match ask {
        ["usb-c", options @ ..] if options.iter().all(known) => Ok(ready::usb_c(UsbC { data: !options.contains(&"--power-only") })),
        _ => Err("ready usb-c [--power-only], or ready supply \"12 V battery, 5 V at 3 A, quiet\" [--chip NAME] [--try]".into()),
    }
}

/// The supplies that are offered, the one to take first.
fn supplies(options: &[&str]) -> Result<Vec<Offer>, String> {
    let usage = "ready supply \"12 V battery, 5 V at 3 A, quiet\", or ready supply --in LOW[-HIGH] --out VOLTS --current AMPS \
                 [--air DEGREES] [--wish quiet|cool|small|cheap]; both with [--chip NAME] [--try]";
    let (mut said, mut chip, mut wish) = (None, None, None);
    let mut numbers = std::collections::HashMap::new();
    let mut options = options.iter();
    while let Some(&option) = options.next() {
        let mut next = || options.next().copied().ok_or(format!("{option} needs something after it"));
        match option {
            "--try" => {}
            "--chip" => chip = Some(next()?),
            "--wish" => {
                wish = Some(match next()? {
                    "quiet" => Wish::Quiet,
                    "cool" => Wish::Cool,
                    "small" => Wish::Small,
                    "cheap" => Wish::Cheap,
                    other => return Err(format!("'{other}' is not one of quiet, cool, small and cheap")),
                });
            }
            "--in" | "--out" | "--current" | "--air" => {
                let value = next()?;
                let number = |s: &str| {
                    let plain = s.trim_end_matches(['V', 'A', 'C']);
                    plain.parse::<f64>().map_err(|_| format!("'{value}' after {option} is not a number"))
                };
                let range = value.split_once('-').filter(|(low, _)| option == "--in" && !low.is_empty());
                let both = match range {
                    Some((low, high)) => (number(low)?, number(high)?),
                    None => (number(value)?, number(value)?),
                };
                numbers.insert(option, both);
            }
            words if !words.starts_with("--") && said.is_none() => said = Some(ready::read(words).ok_or(ready::HINT)??),
            _ => return Err(usage.into()),
        }
    }
    let get = |name: &str| numbers.get(name).copied().ok_or(format!("{name} is missing: {usage}"));
    let (mut ask, said_wish) = match said {
        Some(said) => said,
        None => (Supply { input: get("--in")?, output: get("--out")?.0, current: get("--current")?.0, ambient: 50.0 }, Wish::Balanced),
    };
    if let Some(air) = numbers.get("--air") {
        ask.ambient = air.0;
    }
    match chip {
        Some(chip) => ready::offer_with(ask, chip).map(|o| vec![o]).map_err(String::from),
        None => ready::offers(ask, wish.unwrap_or(said_wish)).map_err(String::from),
    }
}

fn side_by_side(all: &[Offer]) {
    let line = |name: &str, cells: &[String]| {
        let cells: Vec<String> = cells.iter().map(|c| format!("{c:<18}")).collect();
        println!("{name:<20}{}", cells.concat().trim_end());
    };
    line("", &all.iter().map(|o| o.chip.to_owned()).collect::<Vec<_>>());
    line("The one that is", &all.iter().map(|o| o.best.join(", ")).collect::<Vec<_>>());
    for (name, cells) in ready::table(all) {
        line(name, &cells.into_iter().map(String::from).collect::<Vec<_>>());
    }
    println!();
}
