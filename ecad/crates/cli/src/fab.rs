use crate::Outcome;
use ecad_fab::{ExcellonOptions, GerberOptions, Job, Stamp, assembly, excellon, gerbers, origin, test_points};
use ecad_finish::Doubt;
use ecad_geom::Pt;
use ecad_schematic::{Design, Nets};
use std::path::Path;
use std::process::ExitCode;

/// Writes everything a board house needs into `folder`.
pub fn run(board: &str, folder: &str, options: &[&str]) -> Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let path = Path::new(board);
    let mut from_origin = false;
    let mut rest = options.iter();
    while let Some(o) = rest.next() {
        match *o {
            "--drill-origin" => from_origin = true,
            "--columns" => {
                let names = rest.next().ok_or("--columns needs names of fields, such as MPN,Tolerance, or none")?;
                let all: Vec<String> = names.split(',').map(|n| n.trim().to_owned()).filter(|n| !n.is_empty() && n != "none").collect();
                let known = ecad_finish::field_names(&crate::variants::board(path, variant)?);
                if let Some(n) = all.iter().find(|n| !known.contains(n)) {
                    return Err(format!("no part has a field {n}. There are: {}", known.join(", ")).into());
                }
                ecad_finish::set_columns(path, &all)?;
            }
            _ => return Err(format!("unknown option: {o}").into()),
        }
    }
    let mut board = crate::variants::board(path, variant)?;
    ecad_connect::settle_nets(&mut board);
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let stamp = Stamp::now();
    let job = Job { board: &board, name: &name, stamp: &stamp };
    let origin = if from_origin { origin(&board) } else { Pt::default() };

    let mut files = gerbers(&job, &GerberOptions { origin, ..GerberOptions::default() });
    files.extend(excellon(&job, &ExcellonOptions { origin, ..ExcellonOptions::default() }));
    files.push(test_points(&job, origin));
    files.push(ecad_exchange::ipc2581(&job));
    let put_on = assembly(&job, origin, &ecad_finish::columns(&board));
    let jlc = put_on.iter().find_map(|a| a.jlc.clone());
    files.extend(put_on.into_iter().flat_map(|a| {
        let both = a.jlc.into_iter().flat_map(|j| [j.parts, j.places]);
        [a.places, a.parts].into_iter().chain(both)
    }));
    std::fs::create_dir_all(folder)?;
    for f in &files {
        ecad_save::write(Path::new(folder).join(&f.name), &f.text)?;
        println!("{}", f.name);
    }
    let zip = ecad_finish::archive(&job, origin);
    ecad_save::write(Path::new(folder).join(&zip.name), zip.bytes)?;
    println!("{}  <- all that a board house wants, to upload", zip.name);
    let (odb, bytes) = ecad_exchange::odb(&job);
    ecad_save::write(Path::new(folder).join(&odb), bytes)?;
    println!("{odb}");
    if let Some(map) = ecad_paper::drill_map(&board, &name) {
        let file = format!("{name}-drill-map.pdf");
        ecad_save::write(Path::new(folder).join(&file), map)?;
        println!("{file}");
    }
    let drawings = ecad_drawing::drawings(&board, &name, stamp.time.split('T').next().unwrap_or(""));
    let file = format!("{name}-drawing.pdf");
    ecad_save::write(Path::new(folder).join(&file), ecad_drawing::as_pdf(&drawings))?;
    println!("{file}");
    if let Some(says) = ecad_stackup::Pressing::of(&board).says_with_price() {
        println!("{}", says.english());
    }
    if let Some(jlc) = jlc {
        tell_jlcpcb(&jlc);
    }
    let doubts = ecad_finish::doubts(&board, false);
    tell(&doubts);
    if variant.is_none() {
        tell_behind(path, &board);
    }
    tell_unordered(&board);
    Ok(if doubts.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Says what is not finished, so that nobody orders such a board without knowing.
pub fn tell(doubts: &[Doubt]) {
    for (i, d) in doubts.iter().enumerate() {
        eprintln!("{}{}", if i == 0 { "Not finished: " } else { "              " }, d.text.english());
    }
}

/// Says where the schematic beside the board has changed since. The files are of the board as it is.
fn tell_behind(path: &Path, board: &ecad_board::Board) {
    use ecad_guide::{Level, Path as Way, Stage};
    let page = path.with_extension("kicad_sch");
    let Some(design) = page.exists().then(|| Design::load(&page).ok()).flatten() else { return };
    let nets = Nets::new(&design);
    let way = Way::of(Some((&design, &nets)), Some(board));
    for tip in way.step(Stage::Parts).tips.iter().filter(|t| t.level == Level::Problem) {
        // Parts without a footprint are told one by one, the rest in a sentence.
        let what = if tip.key == "behind" { &tip.says } else { &tip.title };
        eprintln!("In the schematic: {}", what.english());
    }
}

/// Says which parts nobody can order yet. The board can be made all the same.
pub fn tell_unordered(board: &ecad_board::Board) {
    const SHOWN: usize = 12;
    let all = ecad_fab::without_order_number(board);
    if all.is_empty() {
        return;
    }
    let more = all.len().saturating_sub(SHOWN);
    let names = all[..all.len() - more].join(", ");
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    eprintln!("No order number in the list of parts: {names}{more}. The field MPN is the place for it");
}

/// What to look at when JLCPCB puts the parts on.
fn tell_jlcpcb(jlc: &ecad_fab::Jlc) {
    println!("For JLCPCB: upload {} and {}", jlc.parts.name, jlc.places.name);
    if !jlc.nameless.is_empty() {
        println!("  No LCSC number, so JLCPCB asks which part it is: {}", jlc.nameless.join(", "));
        println!("  Give it in a field \"LCSC\" of the part, such as C1525");
    }
    if !jlc.unsure.is_empty() {
        println!("  Look in its preview how these lie: {}", jlc.unsure.join(", "));
        println!("  If one lies wrongly, say by how much in a field \"JLCPCB Rotation Offset\", such as 180");
    }
}
