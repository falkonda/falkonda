use ecad_compute::{Choice, Compute};
use ecad_space::{Finder, Shelf, Space};
use ecad_u3d::Options;
use std::path::Path;
use std::process::ExitCode;

/// `ecad pdf3d BOARD OUT.pdf [--no-parts] [--all-parts] [--flat] [--fold PERCENT]`
pub fn run(file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let mut o = Options::default();
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        match word {
            "--no-parts" => o.parts = false,
            "--all-parts" => o.left_out = true,
            "--flat" => o.fold = 0.0,
            "--fold" => o.fold = crate::step::fold(words.next())?,
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let out = Path::new(out);
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return Err("the file to write has to end in .pdf".into());
    }
    let board = crate::variants::board(file.as_ref(), variant)?;
    let folder = Path::new(file).parent().unwrap_or(Path::new("."));
    let mut finder = Finder::new(ecad_library::Places::of_user(folder));
    let space = Space::new(&board, &mut finder);
    let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
    if o.parts {
        shelf.fetch(&board, &space);
        shelf.finish();
    }
    let name = Path::new(file).file_stem().unwrap_or_default().to_string_lossy();
    let done = ecad_u3d::write(&board, &space, &shelf, &name, &ecad_fab::Stamp::now().time[..10], o);
    ecad_save::write(out, &done.pdf)?;
    let size = done.pdf.len() as f64 / 1e6;
    println!("wrote {}: the board and {} parts, {} triangles, {size:.1} MB", out.display(), done.parts, done.triangles);
    println!("  To turn it, open it in Adobe Acrobat Reader and click the picture. Other programs show a still picture");
    done.says().iter().for_each(|l| println!("  {}", l.english()));
    Ok(ExitCode::SUCCESS)
}