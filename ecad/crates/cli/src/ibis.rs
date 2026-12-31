//! `ecad ibis`: which files of chip makers belong to the chips of a board, and what is in such a file.

use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_channel::{Because, Choices, Models, PinModel, Takes, Why, corner_of, word_of};
use ecad_ibis::{Buffer, Corner, Side};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Files that count for every board of this person.
pub fn shared() -> Vec<PathBuf> {
    let own = ecad_library::own_folder().and_then(|f| Some(f.parent()?.join("ibis")));
    own.into_iter().filter(|f| f.is_dir()).collect()
}

/// The files for a board, with what could not be read told at once.
pub fn models(advisor: &Advisor, board: &Board, path: &Path) -> Models {
    let models = Models::find(advisor, board, path, &shared());
    models.problems.iter().for_each(|p| eprintln!("{p}"));
    models
}

/// `ecad ibis BOARD [--all] [--take REF=FILE[:CHIP]] [--usual REF] [--pin REF.PAD=MODEL] [--chips usual|slow|fast]` and
/// `ecad ibis FILE [MODEL]`
pub fn run(path: &str, options: &[&str]) -> crate::Outcome {
    let path = Path::new(path);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("kicad_pcb")) {
        return about(path, options);
    }
    let board = Board::open(path)?;
    let rules = Rules::load(&board, &Places::new(&board));
    let advisor = Advisor::new(&board, &rules);
    let mut choices = Choices::load(path)?;
    let old = choices.clone();
    let (mut all, mut set) = (false, Vec::new());
    let mut options = options.iter();
    let is_part = |name: &str| advisor.roles.parts.iter().any(|p| p.reference == name);
    while let Some(&o) = options.next() {
        if o == "--all" {
            all = true;
            continue;
        }
        let value = *options.next().ok_or(format!("{o} needs something behind it"))?;
        let pair = value.split_once('=').map(|(a, b)| (a.trim(), b.trim()));
        match (o, pair) {
            ("--usual", _) if is_part(value) => {
                choices.parts.insert(value.to_owned(), Takes::Usual);
            }
            ("--again", _) if is_part(value) => {
                choices.parts.remove(value);
                let begins = format!("{value}.");
                choices.pins.retain(|p, _| !p.starts_with(&begins));
            }
            ("--take", Some((part, file))) if is_part(part) => {
                let (file, component) = file.rsplit_once(':').filter(|f| f.0.contains('.')).unwrap_or((file, ""));
                take(&mut choices, path, part, file, component)?;
                set.push(part.to_owned());
            }
            ("--pin", Some((pin, model))) if pin.split_once('.').is_some_and(|p| is_part(p.0)) => {
                choices.pins.insert(pin.to_owned(), model.to_owned());
            }
            ("--chips", _) => {
                choices.corner = corner_of(value).ok_or("--chips takes usual, slow or fast")?;
            }
            ("--usual" | "--again" | "--take" | "--pin", _) => {
                return Err(format!("{o} {value}: no such part, or not in the form that `ecad help` shows").into());
            }
            _ => return Err(format!("unknown option {o}").into()),
        }
    }
    let models = Models::with(&advisor, &board, path, &shared(), choices.clone());
    models.problems.iter().for_each(|p| eprintln!("{p}"));
    for part in set {
        let at = advisor.roles.parts.iter().position(|p| p.reference == part).unwrap_or(0) as u32;
        if !models.fits.contains_key(&at) {
            return Err(format!("{part}: this file or this chip in it was not found").into());
        }
    }
    for (pin, model) in choices.pins.iter().filter(|p| old.pins.get(p.0) != Some(p.1)) {
        let part = pin.split_once('.').map_or("", |p| p.0);
        let at = advisor.roles.parts.iter().position(|p| p.reference == part).unwrap_or(0) as u32;
        if models.file_of(at).is_none_or(|f| f.0.file.model(model).is_none()) {
            return Err(format!("{pin}: the file of {part} has no model {model}").into());
        }
    }
    if choices != old {
        choices.save(path)?;
    }
    if choices.corner != Corner::Typical {
        println!("All chips are taken as {} ones", word_of(choices.corner));
    }
    let chips = models.chips(&advisor, &board);
    if chips.is_empty() {
        println!("No chip with a fast signal is known on this board");
        return Ok(ExitCode::SUCCESS);
    }
    let known = chips.iter().filter(|c| models.fits.contains_key(&c.part)).count();
    println!("{known} of {} chips with fast signals have a file of their maker", chips.len());
    for chip in &chips {
        let reference = &advisor.roles.parts[chip.part as usize].reference;
        let name = chip.names.first().map_or("", |n| n);
        let Some((found, component, fit)) = models.file_of(chip.part) else {
            let why = if choices.parts.get(reference) == Some(&Takes::Usual) { ", as you said" } else { "" };
            println!("  {reference} {name}: usual values{why}");
            let order = chip.names.iter().rev().filter_map(|n| n.split_whitespace().next()).find(|n| ecad_parts::sheet::is_order(n));
            if let Some(order) = order.filter(|_| why.is_empty()) {
                println!("    Its maker may have a file: {}", ecad_parts::sheet::model_page(order));
            }
            continue;
        };
        let why = match fit.why {
            Why::Said => "as you said",
            Why::Name => "by its name",
            Why::Pins => "by its pins",
        };
        println!("  {reference} {name}: {} in {}, {why}", component.name, found.path.display());
        if fit.is_list {
            println!("    The file has a list of settings and no pins. The nearest to the usual one is taken; --pin says it for sure");
        }
        // Pins with the same model in one row.
        type Row<'a> = (&'a str, Option<PinModel>, Option<PinModel>);
        let mut rows: BTreeMap<String, (Row, Vec<String>)> = BTreeMap::new();
        for p in &chip.pins {
            let row: Row = (p.bus.needs().name, p.sends.clone(), p.hears.clone());
            let key = format!("{row:?}");
            let net = board.nets[p.net.0 as usize].trim_start_matches('/');
            rows.entry(key).or_insert((row, Vec::new())).1.push(format!("{net} ({})", advisor.roles.pad(p.pad).number));
        }
        for ((bus, sends, hears), nets) in rows.into_values() {
            let shown = if all { nets.len() } else { nets.len().min(3) };
            let more = if nets.len() > shown { format!(" and {} more", nets.len() - shown) } else { String::new() };
            println!("    {bus}: {}{more}", nets[..shown].join(", "));
            if sends.is_none() && hears.is_none() {
                println!("      nothing in the file is like this line, so usual values");
            }
            if let Some(m) = &sends {
                println!(
                    "      sends as {}{}: {:.0} ohms, {:.2} V, {:.2} ns steep",
                    m.model, because(m.because), m.ohms, m.volts, m.edge * 1e9
                );
            }
            if let Some(m) = &hears {
                let end = m.end.map_or("ends nothing".to_owned(), |e| format!("ends the line with {e:.0} ohms"));
                println!("      listens as {}{}: {end}, holds {:.1} pF", m.model, because(m.because), m.holds * 1e12);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn because(b: Because) -> &'static str {
    match b {
        Because::Only => "",
        Because::Said => " (as you said)",
        Because::First => " (the first setting that its maker names)",
        Because::Nearest => " (the nearest to what is usual)",
    }
}

/// Gives a part a file. One from elsewhere is only pointed to.
fn take(choices: &mut Choices, board: &Path, part: &str, file: &str, component: &str) -> Result<(), String> {
    let path = Path::new(file);
    let inner = if path.is_file() {
        let opened = ecad_ibis::open(path).map_err(|e| format!("{file}: {e}"))?;
        let first = opened.files.iter().find(|f| component.is_empty() || f.components.iter().any(|c| c.name.eq_ignore_ascii_case(component)));
        let first = first.ok_or(format!("{file}: there is no IBIS file with this chip in it"))?;
        let folder = board.parent().unwrap_or(Path::new(""));
        let (real, home) = (path.canonicalize(), if folder.as_os_str().is_empty() { Path::new(".") } else { folder }.canonicalize());
        let (real, home) = (real.map_err(|e| e.to_string())?, home.map_err(|e| e.to_string())?);
        let said = real.strip_prefix(&home).unwrap_or(&real).to_string_lossy().replace('\\', "/");
        if !choices.files.contains(&said) {
            choices.files.push(said);
        }
        first.name.clone()
    } else {
        file.to_owned()
    };
    choices.parts.insert(part.to_owned(), Takes::From { file: inner, component: component.to_owned() });
    Ok(())
}

/// What is in a file.
fn about(path: &Path, models: &[&str]) -> crate::Outcome {
    let opened = ecad_ibis::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    opened.failed.iter().for_each(|f| eprintln!("{f} is no IBIS file"));
    if opened.files.is_empty() {
        return Err(format!("{}: there is no IBIS file in it", path.display()).into());
    }
    for f in opened.files.into_iter().map(std::sync::Arc::new) {
        println!("{}, IBIS {}, revision {} of {}", f.name, f.version, f.revision, f.date);
        for c in &f.components {
            let signals = c.pins.iter().filter(|p| p.is_signal()).count();
            println!("  {} of {}: {} pins, {signals} with signals, {} pairs", c.name, c.manufacturer, c.pins.len(), c.pairs.len());
        }
        for s in f.selectors.iter().filter(|_| models.is_empty()) {
            println!("  Pins called {} can be:", s.name);
            for c in &s.choices {
                println!("    {:<24} {}", c.model, c.says);
            }
        }
        for m in f.models.iter().filter(|m| models.is_empty() || models.contains(&&*m.name)) {
            println!("  {}", ecad_channel::in_words(&f, m, Corner::Typical));
            if models.is_empty() || !m.kind.sends() {
                continue;
            }
            for corner in [Corner::Typical, Corner::Slow, Corner::Fast] {
                match Buffer::new(&f, m, corner, Side::Sends) {
                    Ok(b) => println!(
                        "    {:<6} {:.2} V, {:.0} ohms up and {:.0} down; its tables are {:.1} % apart",
                        word_of(corner), b.supply, b.ohms(true), b.ohms(false), b.contradicts * 100.0
                    ),
                    Err(e) => println!("    {:<6} {e}", word_of(corner)),
                }
            }
        }
        for p in f.problems.iter().take(20) {
            println!("  line {}: {}", p.line, p.what);
        }
        if f.problems.len() > 20 {
            println!("  and {} more remarks", f.problems.len() - 20);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Who tells how both chips of a way behave.
pub fn who(models: &[Option<ecad_channel::Named>; 2]) -> String {
    let one = |m: &Option<ecad_channel::Named>| m.as_ref().map(|m| format!("{} of {}{}", m.model, m.file, because(m.because)));
    match models.each_ref().map(one) {
        [None, None] => "usual values for both chips".to_owned(),
        [sends, hears] => {
            let word = |m: Option<String>| m.unwrap_or("usual values".to_owned());
            format!("sent by {}, heard by {}", word(sends), word(hears))
        }
    }
}
