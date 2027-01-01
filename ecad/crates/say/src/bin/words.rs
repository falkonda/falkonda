//! Keeps the words of the window. From the folder of the workspace:
//!
//!     words crates/app/src                      what is forgotten: English written straight into the code
//!     words --wrap crates/app/src/make.rs       puts say! around it
//!     words --terms languages/terms/de.txt languages/de.txt     where a translation does not use the word of the checked list
//!     words --into languages crates             brings every file in `languages` up to date, and says how far each is
//!     words --list languages/de.txt 1 200       its texts with their numbers, those without a translation
//!     words --fill languages/de.txt by.txt      puts translations in by these numbers: `12 Datei`, and `+ ` for search words
use ecad_say::{source, table};
use std::path::{Path, PathBuf};

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut into = None;
    if let Some(i) = args.iter().position(|a| a == "--into") {
        args.remove(i);
        into = Some(PathBuf::from(if i < args.len() { args.remove(i) } else { return Err("--into wants a folder".to_owned()) }));
    }
    if let Some(i) = args.iter().position(|a| a == "--terms") {
        args.remove(i);
        let [terms, file] = args.as_slice() else { return Err("--terms wants the list of words and the file of the language".to_owned()) };
        let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
        let except = std::fs::read_to_string(format!("{}-except.txt", terms.trim_end_matches(".txt"))).unwrap_or_default();
        let off = table::off_the_list(&read(terms)?, &table::OF_BOARDS, &except, &read(file)?);
        off.iter().for_each(|o| println!("{o}"));
        println!("{} words are not those of the list", off.len());
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--list") {
        args.remove(i);
        let [file, from, to] = args.as_slice() else { return Err("--list wants a file of a language, the first number and the last".to_owned()) };
        let number = |n: &str| n.parse::<usize>().map_err(|e| format!("{n}: {e}"));
        let file = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        print!("{}", table::listed(&file, number(from)?..=number(to)?));
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--fill") {
        args.remove(i);
        let [path, by] = args.as_slice() else { return Err("--fill wants a file of a language and one with numbers and translations".to_owned()) };
        let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
        let (new, faults) = table::filled(&read(path)?, &read(by)?);
        std::fs::write(path, new).map_err(|e| format!("{path}: {e}"))?;
        faults.iter().for_each(|f| println!("{f}"));
        return Ok(());
    }
    let wrap = args.iter().position(|a| a == "--wrap").map(|i| args.remove(i)).is_some();
    let folders: Vec<&Path> = args.iter().map(Path::new).collect();
    if folders.is_empty() {
        return Err("which folder or file?".to_owned());
    }
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let write = |p: &Path, text: &str| std::fs::write(p, text).map_err(|e| format!("{}: {e}", p.display()));
    if let Some(into) = into {
        let texts = table::gather(&folders)?;
        println!("{} texts", texts.len());
        let mut all: Vec<PathBuf> = std::fs::read_dir(&into).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        all.sort();
        for path in all.iter().filter(|p| p.extension().is_some_and(|e| e == "txt")) {
            let file = read(path)?;
            let state = table::state(&texts, &file);
            write(path, &table::renewed(&texts, &file))?;
            println!("{}: {} missing, {} old, {} double", path.display(), state.missing.len(), state.old.len(), state.double.len());
            state.faults.iter().for_each(|f| println!("  {f}"));
        }
        return Ok(());
    }
    let mut sum = 0;
    for path in folders.iter().flat_map(|f| source::files(f)) {
        let text = read(&path)?;
        let at = |e| format!("{}: {e}", path.display());
        if wrap {
            write(&path, &source::wrapped(&text).map_err(at)?)?;
            continue;
        }
        for f in source::look(&text).map_err(at)?.forgotten {
            println!("{}:{}: {:?}", path.display(), f.line, f.text);
            sum += 1;
        }
    }
    if !wrap {
        println!("{sum} forgotten");
    }
    Ok(())
}
