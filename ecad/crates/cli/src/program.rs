//! `ecad program`: the first program for a board, made from its schematic.

use ecad_schematic::{Design, Nets};
use ecad_starter::files::{Came, Language, does, folder, steps, write};
use ecad_starter::{Plan, brains, plan};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `ecad program SCHEMATIC [arduino] [micropython] [rust] [zephyr] [all] [--chip U1] [--out FOLDER]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let (mut chip, mut out, mut languages, mut is_all) = (None, None, Vec::new(), false);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--chip" => chip = Some(words.next().ok_or("--chip needs the name of a processor, such as U1")?.to_string()),
            "--out" => out = Some(PathBuf::from(words.next().ok_or("--out needs a folder")?)),
            "all" => is_all = true,
            _ => {
                let language = Language::ALL.into_iter().find(|l| l.folder() == word.to_lowercase() || word == "python" && *l == Language::MicroPython);
                languages.push(language.ok_or(format!("`{word}`: say arduino, micropython, rust, zephyr or all"))?);
            }
        }
    }
    let top = Path::new(file).with_extension("kicad_sch");
    let design = Design::load(&top).map_err(|e| format!("{}: {e}", top.display()))?;
    let nets = Nets::new(&design);
    let all = brains(&design, &nets);
    let chip = match (chip, &all[..]) {
        (Some(chip), _) => chip,
        (None, [one, ..]) => one.clone(),
        (None, []) => {
            return Err("there is no processor in this schematic for which programs can be written: STM32, RP2040, RP2350, ESP32, nRF52832, nRF52840 and ATmega328 are".into());
        }
    };
    let plan = plan(&design, &nets, &chip)?;
    if all.len() > 1 {
        println!("{} processors: {}. This is {chip}, --chip takes another one.\n", all.len(), all.join(", "));
    }
    show(&plan);
    let name = top.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let out = out.unwrap_or_else(|| folder(&top, &all, &chip));
    if languages.is_empty() && !is_all {
        println!("\nNothing is written yet. Say in which language:");
        for l in Language::ALL {
            println!("  {:<12} {}", l.folder(), l.refuses(&plan).unwrap_or_else(|| format!("{}.", l.about())));
        }
        return Ok(ExitCode::SUCCESS);
    }
    for l in Language::ALL {
        if !is_all && !languages.contains(&l) {
            continue;
        }
        match l.refuses(&plan) {
            Some(why) if is_all => println!("\n{}: {why}", l.name()),
            Some(why) => return Err(why.into()),
            None => {
                let done = write(&out, &plan, &name, l).map_err(|e| format!("{}: {e}", out.display()))?;
                println!("\n{}, in {}:", l.name(), out.join(l.folder()).display());
                for (path, came) in done {
                    println!("  {:<28} {}", path.strip_prefix(out.join(l.folder())).unwrap_or(&path).display(), told(&came));
                }
                for (k, step) in steps(&plan, &name, l).iter().enumerate() {
                    println!("  {}. {step}", k + 1);
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn told(came: &Came) -> String {
    match came {
        Came::New => "new".to_owned(),
        Came::Renewed => "made anew".to_owned(),
        Came::Same => "as it was".to_owned(),
        Came::Kept => "yours, left alone".to_owned(),
        Came::Old => "changed by you, left alone; it may no longer fit the schematic".to_owned(),
        Came::Aside(old) => {
            format!("made anew; what you changed in it is now in {}", old.file_name().unwrap_or_default().to_string_lossy())
        }
    }
}

fn show(plan: &Plan) {
    let brain = &plan.brain;
    println!("{} {}", brain.reference, brain.name);
    for u in &plan.uses {
        println!("  {:<16} {:<8} {:<20} {}", u.name, brain.call(u.pin), does(&u.job), u.to);
    }
    for d in &plan.devices {
        let at = d.address.map_or_else(|| "chosen by its own pin".to_owned(), |a| format!("address 0x{a:02X}"));
        println!("  {} {}: {at}", d.reference, d.value);
    }
    if !plan.troubles.is_empty() {
        println!("\nNot written, as it can't work so:");
        plan.troubles.iter().for_each(|t| println!("  {}: {}", t.at, t.text));
    }
}
