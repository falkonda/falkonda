use ecad_blocks::list::{self, CHOICES, Drawn, Group};
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;

/// `ecad new FOLDER/NAME`,
/// `ecad new FOLDER/NAME --with "ESP32, battery with charger, temperature, two buttons" [--cell MAH] [--make] [--no-program]` and
/// `ecad new --blocks`
pub fn run(path: &str, options: &[&str]) -> crate::Outcome {
    if path == "--blocks" && options.is_empty() {
        blocks();
        return Ok(ExitCode::SUCCESS);
    }
    let (mut words, mut cell, mut make, mut program) = (None, None, false, true);
    let mut options = options.iter();
    while let Some(o) = options.next() {
        let mut next = || options.next().ok_or(format!("expected something after {o}"));
        match *o {
            "--with" => words = Some(*next()?),
            "--cell" => cell = Some(next()?.parse::<f64>().ok().filter(|c| (100.0..=20_000.0).contains(c)).ok_or("--cell takes mAh, from 100 to 20000")?),
            "--make" => make = true,
            "--no-program" => program = false,
            _ => return Err(format!("unknown option {o}").into()),
        }
    }
    let Some(words) = words else {
        if make || cell.is_some() {
            return Err("--make and --cell go with --with \"...\"".into());
        }
        let schematic = ecad_finish::create(Path::new(path))?;
        println!("made {} with an empty page, and an empty board beside it", schematic.display());
        return Ok(ExitCode::SUCCESS);
    };
    // All that can go wrong with the list goes wrong before there are files.
    let mut wanted = list::read(words)?;
    wanted.cell = cell.unwrap_or(wanted.cell);
    let said = wanted.complete()?;
    list::attempt(&wanted)?;

    let schematic = ecad_finish::create(Path::new(path))?;
    let mut design = Design::load(&schematic)?;
    let drawn = list::draw(&mut design, &wanted)?;
    crate::files::keep_pages(&design);
    for (i, (path, page)) in design.pages.iter().enumerate() {
        if design.is_used(i) {
            ecad_save::write(path, page.doc.write(Default::default()))?;
        }
    }
    println!("made {} with {} blocks: {}", schematic.display(), drawn.blocks.len(), wanted.text());
    said.iter().for_each(|s| println!("  {s}"));
    tell(&drawn);
    if program {
        let file = schematic.with_file_name("main.py");
        ecad_save::write(&file, list::program(&wanted, &drawn))?;
        println!("{} tries everything on the board: `ecad live BOARD` runs it", file.display());
    }
    if make {
        return crate::make::run(&schematic.to_string_lossy(), &[]);
    }
    println!("next: ecad make {}", schematic.display());
    Ok(ExitCode::SUCCESS)
}

fn tell(drawn: &Drawn) {
    for (title, summary, notes) in &drawn.blocks {
        println!("{title}: {summary}");
        for n in notes {
            println!("  {:<22} {}: {}", format!("{} {}", n.reference, n.value).trim(), n.role, n.why);
        }
    }
    println!("pins of the {}:", drawn.processor);
    drawn.pins.iter().for_each(|p| println!("  {:<12} {}", p.net, p.gpio));
    println!("to check:");
    drawn.check.iter().for_each(|c| println!("  {c}"));
}

fn blocks() {
    println!("What can be on a list, such as \"ESP32, USB-C, battery with charger, temperature, small display, two buttons\":");
    for group in Group::ALL {
        println!("\n{}", group.title());
        for c in CHOICES.iter().filter(|c| c.group == group) {
            let many = if c.most > 1 { format!(" Up to {}.", c.most) } else { String::new() };
            println!("  {:<26} {}.{many}", c.title, c.help);
            println!("  {:<26} from: {}", "", c.source);
        }
    }
}

/// `ecad copy PROJECT FOLDER/NAME`, as "Save as" in the window.
pub fn copy(from: &str, to: &str) -> crate::Outcome {
    let mut from = Path::new(from).to_owned();
    if from.is_dir() {
        let all = std::fs::read_dir(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        let mut all: Vec<_> = all.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "kicad_pro")).collect();
        from = match (all.pop(), all.len()) {
            (Some(one), 0) => one,
            (None, _) => return Err(format!("{}: there is no project in it", from.display()).into()),
            _ => return Err(format!("{}: there are several projects in it, so name one", from.display()).into()),
        };
    }
    let new = ecad_finish::copy(&from, Path::new(to), &[])?;
    println!("made {}, with {} files", new.file.display(), new.files);
    for path in &new.outside {
        println!("  {} is outside of the project, and the copy uses it there", path.display());
    }
    Ok(ExitCode::SUCCESS)
}
