//! `ecad pinout`: a picture of the board with a label at each pin of its plugs.

use ecad_compute::{Choice, Compute};
use ecad_space::{Finder, Shelf, Space};
use ecad_u3d::{Flat, Options, Written};
use std::path::Path;
use std::process::ExitCode;

/// `ecad pinout BOARD OUT.png|OUT.svg [PART...] [--back] [--width POINTS] [--on COLOR] [--no-parts]`
pub fn run(file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let (mut o, mut is_back, mut width, mut ground, mut parts) = (Options { fold: 0.0, ..Options::default() }, false, 1600, None, Vec::new());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--back" => is_back = true,
            "--no-parts" => o.parts = false,
            "--width" => {
                let said = words.next().and_then(|w| w.parse::<usize>().ok());
                width = said.ok_or("expected a number of points after --width")?.clamp(200, 8000);
            }
            "--on" => ground = Some(crate::pdf3d::ground(words.next())?),
            _ if word.starts_with('-') => return Err(format!("unknown option {word}").into()),
            _ => parts.push(word.to_owned()),
        }
    }
    let out = Path::new(out);
    let is = |ending: &str| out.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending));
    if !is("png") && !is("svg") {
        return Err("the file to write has to end in .png or .svg".into());
    }
    let board = crate::variants::board(file.as_ref(), None)?;
    if parts.is_empty() {
        parts = ecad_pinout::plugs(&board);
    }
    if parts.is_empty() {
        return Err("there is no plug on this board. Name the parts that get labels".into());
    }
    let labels = ecad_pinout::labels(&board, &parts).map_err(|p| format!("there is no {p} on the board"))?;
    let mut finder = Finder::new(ecad_library::Places::of_user(Path::new(file).parent().unwrap_or(Path::new("."))));
    let space = Space::new(&board, &mut finder);
    let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
    if o.parts {
        shelf.fetch(&board, &space);
        shelf.finish();
    }
    let flat = Flat::new(&ecad_u3d::model(&board, &space, &shelf, o, &mut Written::default()), width, is_back);
    let seen = ecad_pinout::Seen { rgba: &flat.rgba, size: flat.size, at: &|p| flat.at(&space, p) };
    let drawing = ecad_pinout::draw(&labels, &seen);
    let name = Path::new(file).file_stem().unwrap_or_default().to_string_lossy();
    if is("svg") {
        ecad_save::write(out, ecad_pinout::svg(&drawing, &seen, &format!("{name}: pins"))?)?;
    } else {
        ecad_save::write(out, ecad_pinout::png(&drawing, &seen, ground)?)?;
    }
    println!("wrote {}: {} pins of {}, {} × {} points", out.display(), labels.len(), parts.join(", "), drawing.size[0], drawing.size[1]);
    Ok(ExitCode::SUCCESS)
}
