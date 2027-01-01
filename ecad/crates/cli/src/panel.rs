use ecad_board::Board;
use ecad_panel::{Cut, List};
use rayon::prelude::*;
use std::path::Path;
use std::process::ExitCode;

/// `ecad panel BOARD FOLDER [--across N] [--down N] [--count N] [--turned | --upright] [--with BOARD]...
/// [--score | --tabs | --uncut] [--rails | --no-rails]`
pub fn run(file: &str, folder: &str, words: &[&str]) -> crate::Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let path = Path::new(file);
    // What was chosen in the window holds here too, unless something else is asked for.
    let kept = List::read(path).map_err(String::from)?;
    let is_kept = words.is_empty() && kept != List::default();
    let mut list = if is_kept { kept } else { List::default() };
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        let mut number = || -> Result<Option<usize>, String> {
            let n = words.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0);
            n.map(Some).ok_or_else(|| format!("{word} needs a number"))
        };
        match word {
            "--across" => list.wish.across = number()?,
            "--down" => list.wish.down = number()?,
            "--score" => list.wish.cut = Some(Cut::Score),
            "--tabs" => list.wish.cut = Some(Cut::Tabs),
            "--uncut" => list.wish.cut = Some(Cut::Uncut),
            "--rails" => list.wish.rails = Some(true),
            "--no-rails" => list.wish.rails = Some(false),
            "--with" => {
                let other = words.next().ok_or("--with needs another board")?;
                if !Path::new(other).is_file() {
                    return Err(format!("there is no board {other}").into());
                }
                list.add(path, other.as_ref()).map_err(|e| format!("{other}: {}", e.english()))?;
            }
            // These are about the board that was named last.
            "--count" => {
                let n = number()?;
                *list.others.last_mut().map_or(&mut list.count, |o| &mut o.count) = n;
            }
            "--turned" | "--upright" => {
                *list.others.last_mut().map_or(&mut list.turned, |o| &mut o.turned) = Some(word == "--turned");
            }
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let first = crate::variants::board(path, variant)?;
    let others: Result<Vec<Board>, String> =
        list.paths(path).par_iter().map(|p| Board::open(p).map_err(|e| format!("{}: {e}", p.display()))).collect();
    let mut boards: Vec<Board> = std::iter::once(first).chain(others?).collect();
    boards.par_iter_mut().for_each(ecad_connect::settle_nets);
    let boards: Vec<&Board> = boards.iter().collect();
    let names = list.names(path);
    let panel = list.lay(&boards, &names).map_err(String::from)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder)?;
    let files = ecad_finish::panel_files(&list.designs(&boards, &names), &panel, &name);
    for f in &files {
        ecad_save::write(folder.join(&f.name), &f.bytes)?;
    }
    println!("wrote {} files to {}", files.len(), folder.display());
    if is_kept {
        println!("  As chosen in {}. Options here would take its place", List::file(path).display());
    }
    panel.says.iter().for_each(|l| println!("  {}", l.english()));
    Ok(ExitCode::SUCCESS)
}